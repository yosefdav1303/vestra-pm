//! Windows 11 rounds a window's corners only when the window keeps its native caption. The
//! main window draws its own top bar, so it asks the compositor for rounded corners itself.

/// Asks on the first frame that finds the main window. The Notch draws its own shape.
#[cfg(windows)]
pub fn round_main() {
    use std::sync::atomic::{AtomicI32, AtomicIsize, Ordering};
    use windows_sys::Win32::Foundation::{HWND, LPARAM, RECT};
    use windows_sys::Win32::Graphics::Dwm::{
        DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmSetWindowAttribute,
    };
    use windows_sys::Win32::Graphics::Gdi::{CreateRoundRectRgn, SetWindowRgn};
    use windows_sys::Win32::System::Threading::GetCurrentProcessId;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindowRect, GetWindowTextW, GetWindowThreadProcessId, IsZoomed,
    };

    /// The main window once found, and the size its cut-out was last made for (Windows 10 only).
    static WINDOW: AtomicIsize = AtomicIsize::new(0);
    static CUT: AtomicI32 = AtomicI32::new(-1);
    const NO_CUT: i32 = -2;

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
        // Windows 11 rounds the window itself; Windows 10 refuses, and gets a cut-out instead.
        if result == 0 {
            CUT.store(NO_CUT, Ordering::Relaxed);
        }
        WINDOW.store(window as isize, Ordering::Relaxed);
        0
    }

    if WINDOW.load(Ordering::Relaxed) == 0 {
        // SAFETY: `each` matches WNDENUMPROC and uses no state beyond the statics.
        unsafe { EnumWindows(Some(each), 0) };
    }
    let window = WINDOW.load(Ordering::Relaxed) as HWND;
    if window.is_null() || CUT.load(Ordering::Relaxed) == NO_CUT {
        return;
    }
    let mut frame = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    // SAFETY: `window` is this process's main window and `frame` outlives the call.
    let zoomed = unsafe {
        GetWindowRect(window, &mut frame);
        IsZoomed(window) != 0
    };
    let (wide, tall) = (frame.right - frame.left, frame.bottom - frame.top);
    let size = if zoomed { 0 } else { wide * 65536 + tall };
    if CUT.swap(size, Ordering::Relaxed) == size {
        return;
    }
    // SAFETY: the window takes ownership of the region; a null region restores the full window.
    unsafe {
        let region = if zoomed {
            std::ptr::null_mut()
        } else {
            CreateRoundRectRgn(0, 0, wide + 1, tall + 1, 24, 24)
        };
        SetWindowRgn(window, region, 1);
    }
}

#[cfg(not(windows))]
pub fn round_main() {}

/// Puts the Notch window back under `center` at `top` (screen pixels) when a resize or a change
/// of display scale left it off the middle.
#[cfg(windows)]
pub fn hang_notch(center: i32, top: i32) {
    use std::sync::atomic::{AtomicIsize, Ordering};
    use windows_sys::Win32::Foundation::{HWND, LPARAM, RECT};
    use windows_sys::Win32::System::Threading::GetCurrentProcessId;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindowRect, GetWindowTextW, GetWindowThreadProcessId, SWP_NOACTIVATE,
        SWP_NOSIZE, SWP_NOZORDER, SetWindowPos,
    };

    static WINDOW: AtomicIsize = AtomicIsize::new(0);

    unsafe extern "system" fn each(window: HWND, _: LPARAM) -> i32 {
        let mut owner = 0;
        let mut title = [0u16; 24];
        // SAFETY: `window` comes from EnumWindows and both buffers outlive the calls.
        let length = unsafe {
            GetWindowThreadProcessId(window, &mut owner);
            GetWindowTextW(window, title.as_mut_ptr(), title.len() as i32)
        };
        let named = String::from_utf16_lossy(&title[..length.max(0) as usize]);
        // SAFETY: no arguments.
        if owner != unsafe { GetCurrentProcessId() } || named != "Vestra Notch" {
            return 1;
        }
        WINDOW.store(window as isize, Ordering::Relaxed);
        0
    }

    if WINDOW.load(Ordering::Relaxed) == 0 {
        // SAFETY: `each` matches WNDENUMPROC and uses no state beyond the static.
        unsafe { EnumWindows(Some(each), 0) };
    }
    let window = WINDOW.load(Ordering::Relaxed) as HWND;
    if window.is_null() {
        return;
    }
    let mut frame = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    // SAFETY: `window` is this process's Notch window and `frame` outlives the call.
    unsafe { GetWindowRect(window, &mut frame) };
    let left = center - (frame.right - frame.left) / 2;
    if frame.left != left || frame.top != top {
        // SAFETY: moves this process's own window; size and stacking stay as they are.
        unsafe {
            SetWindowPos(
                window,
                std::ptr::null_mut(),
                left,
                top,
                0,
                0,
                SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
    }
}

#[cfg(not(windows))]
pub fn hang_notch(_: i32, _: i32) {}
