//! Windows 11 rounds a window's corners only when the window keeps its native caption. The
//! main window draws its own top bar, so it asks the compositor for rounded corners itself.

/// Asks once, on the first frame that finds the main window. The Notch draws its own shape.
#[cfg(windows)]
pub fn round_main() {
    use std::sync::atomic::{AtomicBool, Ordering};
    use windows_sys::Win32::Foundation::{HWND, LPARAM};
    use windows_sys::Win32::Graphics::Dwm::{
        DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmSetWindowAttribute,
    };
    use windows_sys::Win32::System::Threading::GetCurrentProcessId;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindowTextW, GetWindowThreadProcessId,
    };

    static ROUNDED: AtomicBool = AtomicBool::new(false);

    unsafe extern "system" fn each(window: HWND, _: LPARAM) -> i32 {
        let mut owner = 0;
        let mut title = [0u16; 16];
        // SAFETY: `window` comes from EnumWindows and both buffers outlive the calls.
        let length = unsafe {
            GetWindowThreadProcessId(window, &mut owner);
            GetWindowTextW(window, title.as_mut_ptr(), title.len() as i32)
        };
        let named = String::from_utf16_lossy(&title[..length.max(0) as usize]);
        // SAFETY: no arguments.
        if owner != unsafe { GetCurrentProcessId() } || named != "Vestra" {
            return 1;
        }
        let round = DWMWCP_ROUND;
        // SAFETY: the attribute takes one DWM_WINDOW_CORNER_PREFERENCE of this size.
        let result = unsafe {
            DwmSetWindowAttribute(
                window,
                DWMWA_WINDOW_CORNER_PREFERENCE as u32,
                (&raw const round).cast(),
                size_of_val(&round) as u32,
            )
        };
        // Windows 10 has no such attribute and keeps square corners; asking again changes nothing.
        let _ = result;
        ROUNDED.store(true, Ordering::Relaxed);
        0
    }

    if !ROUNDED.load(Ordering::Relaxed) {
        // SAFETY: `each` matches WNDENUMPROC and uses no state beyond the static.
        unsafe { EnumWindows(Some(each), 0) };
    }
}

#[cfg(not(windows))]
pub fn round_main() {}
