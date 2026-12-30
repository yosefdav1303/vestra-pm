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
            MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, RegisterHotKey, VK_SPACE, VK_ESCAPE,
        };
        use windows_sys::Win32::UI::WindowsAndMessaging::{GetMessageW, MSG, WM_HOTKEY};

        // A hotkey registered against no window reports to this thread's own message queue.
        let summon=RegisterHotKey(std::ptr::null_mut(), 1, MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, VK_SPACE as u32)!=0;
        // Separate emergency chord, even if another app owns the summon chord.
        // Store builds never register any computer-control hotkey.
        let stop=crate::bots::control::supported()&&RegisterHotKey(std::ptr::null_mut(),2,MOD_CONTROL|MOD_ALT|MOD_NOREPEAT,VK_ESCAPE as u32)!=0;
        if !summon&&!stop{return;}
        let mut message: MSG = std::mem::zeroed();
        while GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) > 0 {
            if message.message == WM_HOTKEY {
                if summon&&message.wParam==1{SUMMONED.fetch_add(1, Ordering::Relaxed);}
                else if stop&&message.wParam==2{crate::bots::control::stop_now();}
                crate::pages::wake_windows();
            }
        }
    };
    if let Err(error) = std::thread::Builder::new().name("hotkey".into()).spawn(work) {
        eprintln!("hotkey thread failed to start: {error}");
    }
}

#[cfg(not(windows))]
pub fn start() {}
