//! One interactive Vestra process in a user session. A second launch asks the
//! first process to show its main window instead of opening another copy.

use std::sync::atomic::{AtomicBool, Ordering};

static OPEN_MAIN: AtomicBool = AtomicBool::new(false);

pub fn take_open_main() -> bool {
    OPEN_MAIN.swap(false, Ordering::SeqCst)
}

#[cfg(windows)]
mod platform {
    use std::sync::atomic::Ordering;

    use windows_sys::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE};
    use windows_sys::Win32::System::Threading::{
        CreateEventW, CreateMutexW, INFINITE, SetEvent, WaitForSingleObject,
    };

    use super::OPEN_MAIN;

    const MUTEX_NAME: &str = if cfg!(feature = "dev-install") {
        r"Local\VestraRuneDevSingleInstance"
    } else {
        r"Local\VestraRuneSingleInstance"
    };
    const EVENT_NAME: &str = if cfg!(feature = "dev-install") {
        r"Local\VestraRuneDevOpenMain"
    } else {
        r"Local\VestraRuneOpenMain"
    };

    /// Kernel handles stay open for the process lifetime and are reclaimed at exit.
    pub struct Guard {
        #[allow(dead_code)]
        mutex: HANDLE,
        #[allow(dead_code)]
        event: HANDLE,
    }

    pub enum Claim {
        Primary(Guard),
        Duplicate,
    }

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn create_event() -> HANDLE {
        let name = wide(EVENT_NAME);
        unsafe { CreateEventW(std::ptr::null(), 0, 0, name.as_ptr()) }
    }

    /// Claims the interactive session. The event is created rather than only opened in both
    /// processes so a signal sent during the first process's startup stays latched.
    /// A `quiet` duplicate, started by Windows at sign-in, does not open the main window.
    pub fn claim(quiet: bool) -> Claim {
        let mutex_name = wide(MUTEX_NAME);
        let mutex = unsafe { CreateMutexW(std::ptr::null(), 1, mutex_name.as_ptr()) };
        if mutex.is_null() {
            return Claim::Primary(Guard {
                mutex,
                event: std::ptr::null_mut(),
            });
        }
        if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
            let event = if quiet { std::ptr::null_mut() } else { create_event() };
            if !event.is_null() {
                unsafe {
                    SetEvent(event);
                    CloseHandle(event);
                }
            }
            unsafe { CloseHandle(mutex) };
            return Claim::Duplicate;
        }

        let event = create_event();
        if !event.is_null() {
            let event_thread = event as usize;
            std::thread::spawn(move || {
                let event = event_thread as HANDLE;
                loop {
                    if unsafe { WaitForSingleObject(event, INFINITE) } != 0 {
                        break;
                    }
                    OPEN_MAIN.store(true, Ordering::SeqCst);
                    crate::pages::wake_windows();
                }
            });
        }
        Claim::Primary(Guard { mutex, event })
    }
}

#[cfg(not(windows))]
mod platform {
    pub struct Guard;

    pub enum Claim {
        Primary(Guard),
        Duplicate,
    }

    pub fn claim(_quiet: bool) -> Claim {
        Claim::Primary(Guard)
    }
}

pub use platform::{Claim, Guard, claim};
