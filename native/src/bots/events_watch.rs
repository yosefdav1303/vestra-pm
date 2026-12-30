//! OS file watchers for event routines. Each watcher blocks on the OS until something
//! changes or it is told to stop, so an idle watcher uses no CPU and no timer.

use super::{Change, FileEvent};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

type Queue = Arc<Mutex<Vec<FileEvent>>>;

pub struct Watcher {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
    #[cfg(windows)]
    wake: isize,
    #[cfg(target_os = "linux")]
    pipe: i32,
    #[cfg(target_os = "linux")]
    read_end: i32,
}

fn push(queue: &Queue, job: i64, name: String, change: Change) {
    if let Ok(mut q) = queue.lock() {
        q.push(FileEvent { job, name, change });
    }
    crate::pages::wake_windows();
}

#[cfg(target_os = "linux")]
mod imp {
    use super::*;
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;

    const MASK: u32 = libc::IN_CREATE | libc::IN_MODIFY | libc::IN_MOVED_TO | libc::IN_CLOSE_WRITE | libc::IN_DELETE_SELF | libc::IN_MOVE_SELF;

    pub fn start(job: i64, folder: &str, queue: Queue) -> Result<Watcher, ()> {
        if !std::path::Path::new(folder).is_dir() {
            return Err(());
        }
        let path = CString::new(std::path::Path::new(folder).as_os_str().as_bytes()).map_err(|_| ())?;
        let mut fds = [0; 2];
        unsafe {
            let fd = libc::inotify_init1(libc::IN_CLOEXEC);
            if fd < 0 {
                return Err(());
            }
            if libc::inotify_add_watch(fd, path.as_ptr(), MASK) < 0 || libc::pipe2(fds.as_mut_ptr(), libc::O_CLOEXEC) < 0 {
                libc::close(fd);
                return Err(());
            }
            let stop = Arc::new(AtomicBool::new(false));
            let flag = stop.clone();
            let read_end = fds[0];
            let thread = std::thread::Builder::new()
                .name("routine-watch".into())
                .spawn(move || {
                    let mut buf = [0u8; 4096];
                    'watch: loop {
                        let mut poll = [
                            libc::pollfd { fd, events: libc::POLLIN, revents: 0 },
                            libc::pollfd { fd: read_end, events: libc::POLLIN, revents: 0 },
                        ];
                        if libc::poll(poll.as_mut_ptr(), 2, -1) < 0 {
                            if std::io::Error::last_os_error().kind() == std::io::ErrorKind::Interrupted { continue; }
                            break;
                        }
                        if poll[1].revents != 0 || flag.load(Ordering::Relaxed) {
                            break;
                        }
                        if poll[0].revents == 0 {
                            continue;
                        }
                        let n = libc::read(fd, buf.as_mut_ptr().cast(), buf.len());
                        if n <= 0 {
                            break;
                        }
                        let mut at = 0usize;
                        let n = n as usize;
                        while at + 16 <= n {
                            let mask = u32::from_ne_bytes(buf[at + 4..at + 8].try_into().unwrap());
                            if mask & (libc::IN_IGNORED | libc::IN_DELETE_SELF | libc::IN_MOVE_SELF | libc::IN_Q_OVERFLOW) != 0 { break 'watch; }
                            let len = u32::from_ne_bytes(buf[at + 12..at + 16].try_into().unwrap()) as usize;
                            let name_bytes = &buf[at + 16..(at + 16 + len).min(n)];
                            let end = name_bytes.iter().position(|b| *b == 0).unwrap_or(name_bytes.len());
                            let name = String::from_utf8_lossy(&name_bytes[..end]).into_owned();
                            at += 16 + len;
                            if name.is_empty() || mask & libc::IN_ISDIR != 0 {
                                continue;
                            }
                            let change = if mask & libc::IN_CREATE != 0 {
                                Change::Created
                            } else if mask & libc::IN_MOVED_TO != 0 {
                                Change::Moved
                            } else {
                                Change::Modified
                            };
                            push(&queue, job, name, change);
                        }
                    }
                    libc::close(fd);
                    crate::pages::wake_windows();
                })
                .map_err(|_| {
                    libc::close(fd); libc::close(fds[0]); libc::close(fds[1]);
                })?;
            Ok(Watcher { stop, thread: Some(thread), pipe: fds[1], read_end })
        }
    }

    pub fn stop(w: &mut Watcher) {
        w.stop.store(true, Ordering::Relaxed);
        unsafe {
            libc::write(w.pipe, [1u8].as_ptr().cast(), 1);
        }
        if let Some(thread) = w.thread.take() {
            let _ = thread.join();
        }
        unsafe {
            libc::close(w.pipe);
            libc::close(w.read_end);
        }
    }
}

#[cfg(windows)]
mod imp {
    use super::*;
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE, WAIT_OBJECT_0};
    use windows_sys::Win32::Storage::FileSystem::{
        CreateFileW, ReadDirectoryChangesW, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OVERLAPPED, FILE_LIST_DIRECTORY,
        FILE_NOTIFY_CHANGE_FILE_NAME, FILE_NOTIFY_CHANGE_LAST_WRITE, FILE_NOTIFY_CHANGE_SIZE, FILE_SHARE_DELETE,
        FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
    };
    use windows_sys::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};
    use windows_sys::Win32::System::Threading::{CreateEventW, ResetEvent, SetEvent, WaitForMultipleObjects, INFINITE};

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    pub fn start(job: i64, folder: &str, queue: Queue) -> Result<Watcher, ()> {
        if !std::path::Path::new(folder).is_dir() {
            return Err(());
        }
        unsafe {
            let dir = CreateFileW(
                wide(folder).as_ptr(),
                FILE_LIST_DIRECTORY,
                FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                std::ptr::null(),
                OPEN_EXISTING,
                FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OVERLAPPED,
                std::ptr::null_mut(),
            );
            if dir == INVALID_HANDLE_VALUE {
                return Err(());
            }
            let changed = CreateEventW(std::ptr::null(), 1, 0, std::ptr::null());
            let stop_event = CreateEventW(std::ptr::null(), 1, 0, std::ptr::null());
            if changed.is_null() || stop_event.is_null() {
                CloseHandle(dir);
                if !changed.is_null() { CloseHandle(changed); }
                if !stop_event.is_null() { CloseHandle(stop_event); }
                return Err(());
            }
            let stop = Arc::new(AtomicBool::new(false));
            let (dir_raw, changed_raw, stop_raw) = (dir as isize, changed as isize, stop_event as isize);
            let thread = std::thread::Builder::new()
                .name("routine-watch".into())
                .spawn(move || {
                    let dir = dir_raw as HANDLE;
                    let changed = changed_raw as HANDLE;
                    let stop_event = stop_raw as HANDLE;
                    let mut buf = vec![0u8; 16 * 1024];
                    loop {
                        if stop_event.is_null() || ResetEvent(changed) == 0 { break; }
                        let mut ov: OVERLAPPED = std::mem::zeroed();
                        ov.hEvent = changed;
                        let filter = FILE_NOTIFY_CHANGE_FILE_NAME | FILE_NOTIFY_CHANGE_LAST_WRITE | FILE_NOTIFY_CHANGE_SIZE;
                        if ReadDirectoryChangesW(dir, buf.as_mut_ptr().cast(), buf.len() as u32, 0, filter, std::ptr::null_mut(), &mut ov, None) == 0 {
                            break;
                        }
                        let handles = [changed, stop_event];
                        let which = WaitForMultipleObjects(2, handles.as_ptr(), 0, INFINITE);
                        if which != WAIT_OBJECT_0 {
                            CancelIoEx(dir, &ov);
                            let mut n = 0;
                            GetOverlappedResult(dir, &ov, &mut n, 1);
                            break;
                        }
                        let mut n = 0u32;
                        if GetOverlappedResult(dir, &ov, &mut n, 0) == 0 || n == 0 {
                            break;
                        }
                        let mut at = 0usize;
                        let n = n as usize;
                        while n > 0 && at + 12 <= n {
                            let next = u32::from_le_bytes(buf[at..at + 4].try_into().unwrap()) as usize;
                            let action = u32::from_le_bytes(buf[at + 4..at + 8].try_into().unwrap());
                            let len = u32::from_le_bytes(buf[at + 8..at + 12].try_into().unwrap()) as usize / 2;
                            let mut name = Vec::with_capacity(len);
                            for i in 0..len {
                                let p = at + 12 + i * 2;
                                if p + 1 >= buf.len() {
                                    break;
                                }
                                name.push(u16::from_le_bytes([buf[p], buf[p + 1]]));
                            }
                            let name = String::from_utf16_lossy(&name);
                            // 1 added, 3 modified, 5 renamed to.
                            let change = match action {
                                1 => Some(Change::Created),
                                3 => Some(Change::Modified),
                                5 => Some(Change::Moved),
                                _ => None,
                            };
                            if let Some(change) = change {
                                push(&queue, job, name, change);
                            }
                            if next == 0 {
                                break;
                            }
                            at += next;
                        }
                    }
                    CloseHandle(dir);
                    CloseHandle(changed);
                    crate::pages::wake_windows();
                })
                .map_err(|_| { CloseHandle(dir); CloseHandle(changed); CloseHandle(stop_event); })?;
            Ok(Watcher { stop, thread: Some(thread), wake: stop_raw })
        }
    }

    pub fn stop(w: &mut Watcher) {
        w.stop.store(true, Ordering::Relaxed);
        unsafe {
            SetEvent(w.wake as HANDLE);
        }
        if let Some(thread) = w.thread.take() {
            let _ = thread.join();
        }
        unsafe { CloseHandle(w.wake as HANDLE); }
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
mod imp {
    use super::*;
    pub fn start(_job: i64, _folder: &str, _queue: Queue) -> Result<Watcher, ()> {
        Err(())
    }
    pub fn stop(w: &mut Watcher) {
        w.stop.store(true, Ordering::Relaxed);
    }
}

impl Watcher {
    pub fn start(job: i64, folder: &str, queue: Queue) -> Result<Self, ()> {
        imp::start(job, folder, queue)
    }

    pub fn alive(&self) -> bool {
        self.thread.as_ref().is_some_and(|thread| !thread.is_finished())
    }

    pub fn stop(&mut self) {
        if self.thread.is_some() {
            imp::stop(self);
        }
    }
}
