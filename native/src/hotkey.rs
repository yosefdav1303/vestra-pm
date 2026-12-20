//! The global Ctrl+Alt+Space chord that summons the Notch's Ask tab from anywhere.
//! Windows registers it in a thread of its own; other platforms have no global hotkey yet,
//! so [`start`] is a no-op there and the Notch stays manual.

use std::sync::atomic::{AtomicU64, Ordering};

static SUMMONED: AtomicU64 = AtomicU64::new(0);

/// The serial of the latest chord press; zero before the first. Each Notch window's tick
/// compares it against the serial it last answered.
pub fn summoned() -> u64 {
    SUMMONED.load(Ordering::Relaxed)
}

#[cfg(windows)]
pub fn start() {
    let work = || unsafe {
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
            MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, RegisterHotKey, VK_SPACE,
        };
        use windows_sys::Win32::UI::WindowsAndMessaging::{GetMessageW, MSG, WM_HOTKEY};

        // A hotkey registered against no window reports to this thread's own message queue.
        if RegisterHotKey(
            std::ptr::null_mut(),
            1,
            MOD_CONTROL | MOD_ALT | MOD_NOREPEAT,
            VK_SPACE as u32,
        ) == 0
        {
            // Another app holds the chord — the Notch simply stays manual.
            return;
        }
        let mut message: MSG = std::mem::zeroed();
        while GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) > 0 {
            if message.message == WM_HOTKEY {
                SUMMONED.fetch_add(1, Ordering::Relaxed);
                crate::pages::wake_windows();
            }
        }
    };
    if let Err(error) = std::thread::Builder::new()
        .name("hotkey".into())
        .spawn(work)
    {
        eprintln!("hotkey thread failed to start: {error}");
    }
}

#[cfg(not(windows))]
pub fn start() {}
