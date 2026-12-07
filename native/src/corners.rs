//! The main window draws its own top bar, and Windows rounds such a window at most 8 px, so it
//! cuts its own rounder corners.

/// Asks on the first frame that finds the main window. The Notch draws its own shape.
#[cfg(windows)]
pub fn round_main() {
    use std::sync::atomic::{AtomicI32, AtomicIsize, Ordering};
    use windows_sys::Win32::Foundation::{HWND, LPARAM, RECT};
    use windows_sys::Win32::Graphics::Dwm::{
        DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND, DwmSetWindowAttribute,
    };
    use windows_sys::Win32::Graphics::Gdi::{CreateRoundRectRgn, SetWindowRgn};
    use windows_sys::Win32::System::Threading::GetCurrentProcessId;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindowRect, GetWindowTextW, GetWindowThreadProcessId, IsZoomed,
    };

    /// The main window once found, and the size its cut-out was last made for.
    static WINDOW: AtomicIsize = AtomicIsize::new(0);
    static CUT: AtomicI32 = AtomicI32::new(-1);
    /// Windows 11's own rounding is a fixed 8 px; the cut-out rounds further, at any DPI.
    const RADIUS: f64 = 14.0;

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
        let round = DWMWCP_DONOTROUND;
        // SAFETY: the attribute takes one DWM_WINDOW_CORNER_PREFERENCE of this size.
        unsafe {
            DwmSetWindowAttribute(
                window,
                DWMWA_WINDOW_CORNER_PREFERENCE as u32,
                (&raw const round).cast(),
                size_of_val(&round) as u32,
            )
        };
        WINDOW.store(window as isize, Ordering::Relaxed);
        0
    }

    if WINDOW.load(Ordering::Relaxed) == 0 {
        // SAFETY: `each` matches WNDENUMPROC and uses no state beyond the statics.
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
    let mut client = frame;
    let mut origin = windows_sys::Win32::Foundation::POINT { x: 0, y: 0 };
    // SAFETY: `window` is this process's main window and the out-parameters outlive the calls.
    let zoomed = unsafe {
        GetWindowRect(window, &mut frame);
        windows_sys::Win32::UI::WindowsAndMessaging::GetClientRect(window, &mut client);
        windows_sys::Win32::Graphics::Gdi::ClientToScreen(window, &mut origin);
        IsZoomed(window) != 0
    };
    // The cut-out follows the client area: the resize border Windows keeps around it is
    // invisible only while the window has no region, and would show as a pale edge.
    let (left, top) = (origin.x - frame.left, origin.y - frame.top);
    let (wide, tall) = (client.right - client.left, client.bottom - client.top);
    // SAFETY: `window` is a live window of this process.
    let dpi = unsafe { windows_sys::Win32::UI::HiDpi::GetDpiForWindow(window) }.max(96);
    let across = (RADIUS * 2.0 * f64::from(dpi) / 96.0).round() as i32;
    let size = if zoomed { 0 } else { (wide * 65536 + tall) ^ (left << 12 | top) };
    if CUT.swap(size, Ordering::Relaxed) == size {
        return;
    }
    // SAFETY: the window takes ownership of the region; a null region restores the full window.
    unsafe {
        let region = if zoomed {
            std::ptr::null_mut()
        } else {
            CreateRoundRectRgn(left, top, left + wide + 1, top + tall + 1, across, across)
        };
        SetWindowRgn(window, region, 1);
    }
}

#[cfg(not(windows))]
pub fn round_main() {}

/// This process's Notch window, found once by its title.
#[cfg(windows)]
fn notch_window() -> windows_sys::Win32::Foundation::HWND {
    use std::sync::atomic::{AtomicIsize, Ordering};
    use windows_sys::Win32::Foundation::{HWND, LPARAM};
    use windows_sys::Win32::System::Threading::GetCurrentProcessId;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindowTextW, GetWindowThreadProcessId,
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
    WINDOW.load(Ordering::Relaxed) as HWND
}

/// Puts the Notch window back under `center` at `top` (screen pixels) when a resize or a change
/// of display scale left it off the middle.
#[cfg(windows)]
pub fn hang_notch(center: i32, top: i32) {
    use windows_sys::Win32::Foundation::RECT;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetWindowRect, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER, SetWindowPos,
    };

    let window = notch_window();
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

/// Keeps where the Notch's visible `shape` (points, hanging from the top centre of a `frame`
/// points wide) is on screen, so the rest of the window passes clicks through and a change of
/// mode never resizes the window itself.
#[cfg(windows)]
pub fn clip_notch(frame: (f32, f32), shape: (f32, f32)) {
    use windows_sys::Win32::Foundation::RECT;
    use windows_sys::Win32::UI::WindowsAndMessaging::GetClientRect;
    let window = notch_window();
    if window.is_null() {
        return;
    }
    let mut client = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    let mut origin = windows_sys::Win32::Foundation::POINT { x: 0, y: 0 };
    // SAFETY: `window` is this process's Notch window and the out-parameters outlive the calls.
    unsafe {
        GetClientRect(window, &mut client);
        windows_sys::Win32::Graphics::Gdi::ClientToScreen(window, &mut origin);
    }
    // The client area's own pixels per point, so the shape follows a change of display scaling.
    let whole = client.right - client.left;
    if whole <= 0 || frame.0 <= 0.0 {
        return;
    }
    let scale = f64::from(whole) / f64::from(frame.0);
    let pixels = |points: f32| (f64::from(points) * scale).round() as i32;
    let width = pixels(shape.0).min(whole);
    let left = origin.x + (whole - width) / 2;
    let rect = [left, origin.y, left + width, origin.y + pixels(shape.1).max(1)];
    let Ok(mut shown) = SHOWN.lock() else {
        return;
    };
    if *shown == Some(rect) {
        return;
    }
    layered(window);
    *shown = Some(rect);
    drop(shown);
    if std::env::var_os("VESTRA_NOTCH_LOG").is_some() {
        eprintln!("notch shape: {rect:?} of {whole} px");
    }
    pass_clicks();
}

/// Asks the system to have the whole Notch painted again, so what a grown clip uncovers is the
/// frame drawn last rather than what the window showed before.
#[cfg(windows)]
pub fn repaint_notch() {
    let window = notch_window();
    if !window.is_null() {
        // SAFETY: invalidates this process's own window; no rectangle passed.
        unsafe { windows_sys::Win32::Graphics::Gdi::InvalidateRect(window, std::ptr::null(), 0) };
    }
}

#[cfg(not(windows))]
pub fn repaint_notch() {}

#[cfg(not(windows))]
pub fn clip_notch(_: (f32, f32), _: (f32, f32)) {}

#[cfg(not(windows))]
pub fn hang_notch(_: i32, _: i32) {}

/// The visible Notch in screen pixels.
#[cfg(windows)]
static SHOWN: std::sync::Mutex<Option<[i32; 4]>> = std::sync::Mutex::new(None);

#[cfg(windows)]
/// Layered, so `WS_EX_TRANSPARENT` lets clicks through to the windows below; a window region
/// would do it too, but Windows then stops showing the frames drawn after the shape changes.
fn layered(window: windows_sys::Win32::Foundation::HWND) {
    use std::sync::atomic::{AtomicBool, Ordering};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GWL_EXSTYLE, GetWindowLongW, LWA_ALPHA, SetLayeredWindowAttributes, SetWindowLongW,
        WS_EX_LAYERED,
    };
    static DONE: AtomicBool = AtomicBool::new(false);
    if DONE.swap(true, Ordering::Relaxed) {
        return;
    }
    // SAFETY: style changes on this process's Notch window.
    unsafe {
        let style = GetWindowLongW(window, GWL_EXSTYLE) as u32;
        SetWindowLongW(window, GWL_EXSTYLE, (style | WS_EX_LAYERED) as i32);
        SetLayeredWindowAttributes(window, 0, 255, LWA_ALPHA);
    }
}

/// Lets clicks through the whole Notch window while the pointer is off its visible shape; the
/// Notch's pointer poll calls it, since a click-through window hears no pointer moves.
#[cfg(windows)]
pub fn pass_clicks() {
    use windows_sys::Win32::Foundation::POINT;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GWL_EXSTYLE, GetCursorPos, GetWindowLongW, SetWindowLongW, WS_EX_TRANSPARENT,
    };
    let Some(shown) = SHOWN.lock().ok().and_then(|shown| *shown) else {
        return;
    };
    let window = notch_window();
    if window.is_null() {
        return;
    }
    let mut at = POINT { x: 0, y: 0 };
    // SAFETY: style reads and writes on this process's Notch window; `at` outlives the call.
    unsafe {
        if GetCursorPos(&mut at) == 0 {
            return;
        }
        let over = at.x >= shown[0] && at.x < shown[2] && at.y >= shown[1] && at.y < shown[3];
        let style = GetWindowLongW(window, GWL_EXSTYLE) as u32;
        let want = if over { style & !WS_EX_TRANSPARENT } else { style | WS_EX_TRANSPARENT };
        if want != style {
            SetWindowLongW(window, GWL_EXSTYLE, want as i32);
            if std::env::var_os("VESTRA_NOTCH_LOG").is_some() {
                eprintln!("notch pass: over {over} {shown:?}");
            }
        }
    }
}

#[cfg(not(windows))]
pub fn pass_clicks() {}

