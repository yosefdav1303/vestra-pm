//! System tray icon and OS toast notifications on Windows.

use std::sync::atomic::{AtomicU8, Ordering};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Open,
    Quit,
    /// The notification about new bot reports was pressed.
    Reports,
}

static PENDING: AtomicU8 = AtomicU8::new(0);

fn queue(action: Action) {
    let code = match action {
        Action::Open => 1,
        Action::Quit => 2,
        Action::Reports => 3,
    };
    PENDING.store(code, Ordering::SeqCst);
    crate::pages::wake_windows();
}

pub fn take_action(allow_quit: bool) -> Option<Action> {
    let current = PENDING.load(Ordering::SeqCst);
    if current == 2 && !allow_quit {
        return None;
    }
    match PENDING.swap(0, Ordering::SeqCst) {
        1 => Some(Action::Open),
        2 => Some(Action::Quit),
        3 => Some(Action::Reports),
        _ => None,
    }
}

#[cfg(windows)]
mod imp {
    use std::ffi::c_void;
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering};

    use super::{Action, queue};

    const WM_DESTROY: u32 = 0x0002;
    const WM_COMMAND: u32 = 0x0111;
    const WM_LBUTTONUP: u32 = 0x0202;
    const WM_LBUTTONDBLCLK: u32 = 0x0203;
    const WM_RBUTTONUP: u32 = 0x0205;
    const NIN_BALLOONUSERCLICK: u32 = 0x0405;
    const WM_APP_TRAY: u32 = 0x8001;
    const WM_APP_NOTIFY: u32 = 0x8002;
    const WM_APP_STOP: u32 = 0x8003;

    const NIM_ADD: u32 = 0x0000_0000;
    const NIM_MODIFY: u32 = 0x0000_0001;
    const NIM_DELETE: u32 = 0x0000_0002;

    const NIF_MESSAGE: u32 = 0x0000_0001;
    const NIF_ICON: u32 = 0x0000_0002;
    const NIF_TIP: u32 = 0x0000_0004;
    const NIF_INFO: u32 = 0x0000_0010;
    const NIIF_INFO: u32 = 0x0000_0001;

    const MF_STRING: u32 = 0x0000_0000;
    const TPM_RIGHTBUTTON: u32 = 0x0002;
    const TPM_BOTTOMALIGN: u32 = 0x0020;

    const ID_OPEN: usize = 1001;
    const ID_QUIT: usize = 1002;
    const TRAY_ID: u32 = 1;

    static TRAY_HWND: AtomicIsize = AtomicIsize::new(0);
    static TASKBAR_CREATED: AtomicU32 = AtomicU32::new(0);
    struct Note {
        title: String,
        body: String,
        reports: bool,
    }

    static NOTES: Mutex<Vec<Note>> = Mutex::new(Vec::new());
    /// The notification on screen is about bot reports, so pressing it opens them.
    static REPORTS_SHOWN: AtomicBool = AtomicBool::new(false);

    #[repr(C)]
    struct Point {
        x: i32,
        y: i32,
    }

    #[repr(C)]
    struct Msg {
        hwnd: *mut c_void,
        message: u32,
        wparam: usize,
        lparam: isize,
        time: u32,
        pt: Point,
    }

    #[repr(C)]
    struct WndClassW {
        style: u32,
        lpfn_wnd_proc: unsafe extern "system" fn(*mut c_void, u32, usize, isize) -> isize,
        cb_cls_extra: i32,
        cb_wnd_extra: i32,
        h_instance: *mut c_void,
        h_icon: *mut c_void,
        h_cursor: *mut c_void,
        hbr_background: *mut c_void,
        lpsz_menu_name: *const u16,
        lpsz_class_name: *const u16,
    }

    #[repr(C)]
    struct NotifyIconDataW {
        cb_size: u32,
        h_wnd: *mut c_void,
        u_id: u32,
        u_flags: u32,
        u_callback_message: u32,
        h_icon: *mut c_void,
        sz_tip: [u16; 128],
        dw_state: u32,
        dw_state_mask: u32,
        sz_info: [u16; 256],
        u_version: u32,
        sz_info_title: [u16; 64],
        dw_info_flags: u32,
        guid_item: [u8; 16],
        h_balloon_icon: *mut c_void,
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetModuleHandleW(lpmodulename: *const u16) -> *mut c_void;
    }

    #[link(name = "user32")]
    unsafe extern "system" {
        fn RegisterWindowMessageW(lpstring: *const u16) -> u32;
        fn RegisterClassW(lpwndclass: *const WndClassW) -> u16;
        fn CreateWindowExW(
            dwexstyle: u32,
            lpclassname: *const u16,
            lpwindowname: *const u16,
            dwstyle: u32,
            x: i32,
            y: i32,
            nwidth: i32,
            nheight: i32,
            hwndparent: *mut c_void,
            hmenu: *mut c_void,
            hinstance: *mut c_void,
            lpparam: *mut c_void,
        ) -> *mut c_void;
        fn DefWindowProcW(hwnd: *mut c_void, msg: u32, wparam: usize, lparam: isize) -> isize;
        fn GetMessageW(
            lpmsg: *mut Msg,
            hwnd: *mut c_void,
            wmsgfiltermin: u32,
            wmsgfiltermax: u32,
        ) -> i32;
        fn TranslateMessage(lpmsg: *const Msg) -> i32;
        fn DispatchMessageW(lpmsg: *const Msg) -> isize;
        fn PostMessageW(hwnd: *mut c_void, msg: u32, wparam: usize, lparam: isize) -> i32;
        fn PostQuitMessage(nexitcode: i32);
        fn DestroyWindow(hwnd: *mut c_void) -> i32;
        fn LoadIconW(hinstance: *mut c_void, lpiconname: *const u16) -> *mut c_void;
        fn CreatePopupMenu() -> *mut c_void;
        fn AppendMenuW(
            hmenu: *mut c_void,
            uflags: u32,
            uidnewitem: usize,
            lpnewitem: *const u16,
        ) -> i32;
        fn TrackPopupMenu(
            hmenu: *mut c_void,
            uflags: u32,
            x: i32,
            y: i32,
            nreserved: i32,
            hwnd: *mut c_void,
            prcrect: *const c_void,
        ) -> i32;
        fn DestroyMenu(hmenu: *mut c_void) -> i32;
        fn SetForegroundWindow(hwnd: *mut c_void) -> i32;
        fn GetCursorPos(lppoint: *mut Point) -> i32;
    }

    #[link(name = "shell32")]
    unsafe extern "system" {
        fn Shell_NotifyIconW(dwmessage: u32, lpdata: *mut NotifyIconDataW) -> i32;
    }

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn copy_wide<const N: usize>(dst: &mut [u16; N], text: &str) {
        dst.fill(0);
        for (slot, unit) in dst
            .iter_mut()
            .take(N.saturating_sub(1))
            .zip(text.encode_utf16())
        {
            *slot = unit;
        }
    }

    fn blank_nid(hwnd: *mut c_void) -> NotifyIconDataW {
        NotifyIconDataW {
            cb_size: std::mem::size_of::<NotifyIconDataW>() as u32,
            h_wnd: hwnd,
            u_id: TRAY_ID,
            u_flags: 0,
            u_callback_message: WM_APP_TRAY,
            h_icon: std::ptr::null_mut(),
            sz_tip: [0; 128],
            dw_state: 0,
            dw_state_mask: 0,
            sz_info: [0; 256],
            u_version: 0,
            sz_info_title: [0; 64],
            dw_info_flags: 0,
            guid_item: [0; 16],
            h_balloon_icon: std::ptr::null_mut(),
        }
    }

    unsafe fn add_icon(hwnd: *mut c_void) {
        let hinst = unsafe { GetModuleHandleW(std::ptr::null()) };
        let mut icon = unsafe { LoadIconW(hinst, 1usize as *const u16) };
        if icon.is_null() {
            icon = unsafe { LoadIconW(std::ptr::null_mut(), 32512usize as *const u16) };
        }
        let mut nid = blank_nid(hwnd);
        nid.u_flags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
        nid.h_icon = icon;
        copy_wide(&mut nid.sz_tip, "Vestra");
        unsafe { Shell_NotifyIconW(NIM_ADD, &mut nid) };
    }

    unsafe fn show_menu(hwnd: *mut c_void) {
        let menu = unsafe { CreatePopupMenu() };
        if menu.is_null() {
            return;
        }
        let open = wide("Open Vestra");
        let quit = wide("Quit Vestra");
        unsafe {
            AppendMenuW(menu, MF_STRING, ID_OPEN, open.as_ptr());
            AppendMenuW(menu, MF_STRING, ID_QUIT, quit.as_ptr());
            let mut pt = Point { x: 0, y: 0 };
            GetCursorPos(&mut pt);
            SetForegroundWindow(hwnd);
            TrackPopupMenu(
                menu,
                TPM_RIGHTBUTTON | TPM_BOTTOMALIGN,
                pt.x,
                pt.y,
                0,
                hwnd,
                std::ptr::null(),
            );
            DestroyMenu(menu);
        }
    }

    unsafe extern "system" fn wnd_proc(
        hwnd: *mut c_void,
        msg: u32,
        wparam: usize,
        lparam: isize,
    ) -> isize {
        match msg {
            WM_APP_TRAY => {
                let event = (lparam as u32) & 0xFFFF;
                if matches!(event, WM_LBUTTONUP | WM_LBUTTONDBLCLK) {
                    queue(Action::Open);
                } else if event == NIN_BALLOONUSERCLICK {
                    // A click on a notification opens the reports it is about, and otherwise
                    // Vestra as a click on the icon does.
                    let reports = REPORTS_SHOWN.swap(false, Ordering::SeqCst);
                    queue(if reports { Action::Reports } else { Action::Open });
                } else if event == WM_RBUTTONUP {
                    unsafe { show_menu(hwnd) };
                }
                0
            }
            WM_COMMAND => {
                match wparam & 0xFFFF {
                    ID_OPEN => queue(Action::Open),
                    ID_QUIT => queue(Action::Quit),
                    _ => {}
                }
                0
            }
            WM_APP_NOTIFY => {
                let next = NOTES
                    .lock()
                    .ok()
                    .and_then(|mut held| (!held.is_empty()).then(|| held.remove(0)));
                if let Some(note) = next {
                    let mut nid = blank_nid(hwnd);
                    nid.u_flags = NIF_INFO;
                    nid.dw_info_flags = NIIF_INFO;
                    copy_wide(&mut nid.sz_info_title, &note.title);
                    copy_wide(&mut nid.sz_info, &note.body);
                    REPORTS_SHOWN.store(note.reports, Ordering::SeqCst);
                    unsafe { Shell_NotifyIconW(NIM_MODIFY, &mut nid) };
                }
                0
            }
            WM_APP_STOP => {
                let mut nid = blank_nid(hwnd);
                unsafe {
                    Shell_NotifyIconW(NIM_DELETE, &mut nid);
                    DestroyWindow(hwnd);
                }
                0
            }
            WM_DESTROY => {
                TRAY_HWND.store(0, Ordering::SeqCst);
                unsafe { PostQuitMessage(0) };
                0
            }
            m if m != 0 && m == TASKBAR_CREATED.load(Ordering::Relaxed) => {
                unsafe { add_icon(hwnd) };
                0
            }
            _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
        }
    }

    pub fn start() {
        if TRAY_HWND.load(Ordering::SeqCst) != 0 {
            return;
        }
        let _ = std::thread::Builder::new()
            .name("vestra-tray".into())
            .spawn(|| unsafe {
                let hinst = GetModuleHandleW(std::ptr::null());
                let class_name = wide("VestraTrayWindow");
                let wc = WndClassW {
                    style: 0,
                    lpfn_wnd_proc: wnd_proc,
                    cb_cls_extra: 0,
                    cb_wnd_extra: 0,
                    h_instance: hinst,
                    h_icon: std::ptr::null_mut(),
                    h_cursor: std::ptr::null_mut(),
                    hbr_background: std::ptr::null_mut(),
                    lpsz_menu_name: std::ptr::null(),
                    lpsz_class_name: class_name.as_ptr(),
                };
                RegisterClassW(&wc);
                let hwnd = CreateWindowExW(
                    0,
                    class_name.as_ptr(),
                    class_name.as_ptr(),
                    0,
                    0,
                    0,
                    0,
                    0,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    hinst,
                    std::ptr::null_mut(),
                );
                if hwnd.is_null() {
                    return;
                }
                TRAY_HWND.store(hwnd as isize, Ordering::SeqCst);
                let created = RegisterWindowMessageW(wide("TaskbarCreated").as_ptr());
                TASKBAR_CREATED.store(created, Ordering::Relaxed);
                add_icon(hwnd);

                let mut msg = Msg {
                    hwnd: std::ptr::null_mut(),
                    message: 0,
                    wparam: 0,
                    lparam: 0,
                    time: 0,
                    pt: Point { x: 0, y: 0 },
                };
                while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            });
    }

    pub fn notify(title: &str, body: &str, reports: bool) {
        let hwnd = TRAY_HWND.load(Ordering::SeqCst);
        if hwnd == 0 {
            return;
        }
        if let Ok(mut held) = NOTES.lock() {
            held.push(Note {
                title: title.to_owned(),
                body: body.to_owned(),
                reports,
            });
        }
        unsafe { PostMessageW(hwnd as *mut c_void, WM_APP_NOTIFY, 0, 0) };
    }

    pub fn stop() {
        let hwnd = TRAY_HWND.load(Ordering::SeqCst);
        if hwnd != 0 {
            unsafe { PostMessageW(hwnd as *mut c_void, WM_APP_STOP, 0, 0) };
        }
    }
}

#[cfg(not(windows))]
mod imp {
    pub fn start() {}
    pub fn notify(_title: &str, _body: &str, _reports: bool) {}
    pub fn stop() {}
}

pub fn start() {
    imp::start();
}

pub fn notify(title: &str, body: &str) {
    imp::notify(title, body, false);
}

/// A notification that opens the newest bot report when it is pressed.
pub fn notify_reports(title: &str, body: &str) {
    // Window tests run without a tray, so they read what would have been shown.
    #[cfg(any(debug_assertions, feature = "dev-install"))]
    if let Some(path) = std::env::var_os("VESTRA_NOTIFY_LOG") {
        use std::io::Write;
        let line = format!("{}\n", serde_json::json!({ "title": title, "body": body }));
        let file = std::fs::OpenOptions::new().create(true).append(true).open(path);
        if let Ok(mut file) = file {
            file.write_all(line.as_bytes()).ok();
        }
    }
    imp::notify(title, body, true);
}

pub fn stop() {
    imp::stop();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tray_actions_round_trip_and_clear() {
        queue(Action::Open);
        assert_eq!(take_action(false), Some(Action::Open));
        assert_eq!(take_action(true), None);
        queue(Action::Quit);
        assert_eq!(take_action(false), None);
        assert_eq!(take_action(true), Some(Action::Quit));
        queue(Action::Reports);
        assert_eq!(take_action(false), Some(Action::Reports));
        assert_eq!(take_action(true), None);
    }
}
