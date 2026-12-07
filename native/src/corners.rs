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
    // SAFETY: `window` is this process's main window and `frame` outlives the call.
    let zoomed = unsafe {
        GetWindowRect(window, &mut frame);
        IsZoomed(window) != 0
    };
    let (wide, tall) = (frame.right - frame.left, frame.bottom - frame.top);
    // SAFETY: `window` is a live window of this process.
    let dpi = unsafe { windows_sys::Win32::UI::HiDpi::GetDpiForWindow(window) }.max(96);
    let across = (RADIUS * 2.0 * f64::from(dpi) / 96.0).round() as i32;
    let size = if zoomed { 0 } else { wide * 65536 + tall };
    if CUT.swap(size, Ordering::Relaxed) == size {
        return;
    }
    // SAFETY: the window takes ownership of the region; a null region restores the full window.
    unsafe {
        let region = if zoomed {
            std::ptr::null_mut()
        } else {
            CreateRoundRectRgn(0, 0, wide + 1, tall + 1, across, across)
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

/// Lets only the Notch's visible `shape` (points, hanging from the top centre of a `frame`
/// points wide) show and take the pointer, so the rest of the window passes clicks through and
/// a change of mode never resizes the window itself.
#[cfg(windows)]
pub fn clip_notch(frame: (f32, f32), shape: (f32, f32)) {
    use std::sync::Mutex;
    use windows_sys::Win32::Graphics::Gdi::{CreateRectRgn, DeleteObject, SetWindowRgn};

    static CLIP: Mutex<Option<[i32; 4]>> = Mutex::new(None);
    let window = notch_window();
    if window.is_null() {
        return;
    }
    use windows_sys::Win32::Foundation::{POINT, RECT};
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetClientRect, GetWindowRect};
    let (mut outer, mut client) = (RECT { left: 0, top: 0, right: 0, bottom: 0 }, RECT { left: 0, top: 0, right: 0, bottom: 0 });
    let mut origin = POINT { x: 0, y: 0 };
    // SAFETY: `window` is this process's Notch window and the out-parameters outlive the calls.
    unsafe {
        GetWindowRect(window, &mut outer);
        GetClientRect(window, &mut client);
        windows_sys::Win32::Graphics::Gdi::ClientToScreen(window, &mut origin);
    }
    // The client area's own pixels per point, so the clip follows a change of display scaling;
    // a region is in window coordinates, which start at the frame the system keeps around it.
    let whole = client.right - client.left;
    if whole <= 0 || frame.0 <= 0.0 {
        return;
    }
    let (dx, dy) = (origin.x - outer.left, origin.y - outer.top);
    let scale = f64::from(whole) / f64::from(frame.0);
    let pixels = |points: f32| (f64::from(points) * scale).round() as i32;
    let width = pixels(shape.0).min(whole);
    let left = dx + (whole - width) / 2;
    let rect = [left, dy, left + width, dy + pixels(shape.1).max(1)];
    let Ok(mut last) = CLIP.lock() else {
        return;
    };
    if *last == Some(rect) {
        return;
    }
    if std::env::var_os("VESTRA_NOTCH_PASS").is_some() {
        pass_layered(window);
        if let Ok(mut shown) = SHOWN.lock() {
            *shown = Some([outer.left + rect[0], outer.top + rect[1], outer.left + rect[2], outer.top + rect[3]]);
        }
        *last = Some(rect);
        pass_clicks();
        return;
    }
    // SAFETY: the region is handed to the system on success and deleted here otherwise.
    unsafe {
        let region = CreateRectRgn(rect[0], rect[1], rect[2], rect[3]);
        if region.is_null() {
            return;
        }
        if SetWindowRgn(window, region, 1) == 0 {
            DeleteObject(region);
            return;
        }
    }
    *last = Some(rect);
    repaint_notch();
    if std::env::var_os("VESTRA_NOTCH_LOG").is_some() {
        // SAFETY: reads a style of this process's window.
        let style = unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetWindowLongW(window, windows_sys::Win32::UI::WindowsAndMessaging::GWL_EXSTYLE) };
        eprintln!("notch clip: {rect:?} of {whole} px, ex style {style:#x}");
    }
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

/// The visible Notch in screen pixels, when clicks pass by toggling `WS_EX_TRANSPARENT`.
#[cfg(windows)]
static SHOWN: std::sync::Mutex<Option<[i32; 4]>> = std::sync::Mutex::new(None);

#[cfg(windows)]
fn pass_layered(window: windows_sys::Win32::Foundation::HWND) {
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

/// Lets clicks through the whole Notch window while the pointer is off its visible shape.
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

/// With `VESTRA_NOTCH_LOG`, the Notch's frame bounds and every shown window above it in the
/// z-order, the ones Rune's occlusion walk weighs when it decides the Notch is covered.
#[cfg(windows)]
pub fn log_cover() {
    use windows_sys::Win32::Foundation::{HWND, LPARAM, RECT};
    use windows_sys::Win32::Graphics::Dwm::{DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GWL_EXSTYLE, GWL_STYLE, GetClassNameW, GetWindowLongW, GetWindowRect,
        IsWindowVisible,
    };
    let target = notch_window();
    if target.is_null() {
        return;
    }
    fn bounds(window: HWND) -> (RECT, i32) {
        let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        // SAFETY: `r` is a RECT, as the size says.
        let hr = unsafe {
            DwmGetWindowAttribute(window, DWMWA_EXTENDED_FRAME_BOUNDS as u32, (&raw mut r).cast(), size_of::<RECT>() as u32)
        };
        (r, hr)
    }
    let (r, hr) = bounds(target);
    eprintln!("notch bounds: {:?} hr {hr:#x}", (r.left, r.top, r.right, r.bottom));
    unsafe extern "system" fn each(window: HWND, data: LPARAM) -> i32 {
        if window == data as HWND {
            return 0;
        }
        // SAFETY: plain queries on a window EnumWindows handed over; the buffer outlives them.
        unsafe {
            if IsWindowVisible(window) == 0 {
                return 1;
            }
            let mut class = [0u16; 64];
            let length = GetClassNameW(window, class.as_mut_ptr(), class.len() as i32);
            let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
            GetWindowRect(window, &mut r);
            eprintln!(
                "  above: {} {:?} style {:#x} ex {:#x}",
                String::from_utf16_lossy(&class[..length.max(0) as usize]),
                (r.left, r.top, r.right, r.bottom),
                GetWindowLongW(window, GWL_STYLE),
                GetWindowLongW(window, GWL_EXSTYLE)
            );
        }
        1
    }
    // SAFETY: `each` matches WNDENUMPROC and reads only the handle passed.
    unsafe { EnumWindows(Some(each), target as LPARAM) };
}

#[cfg(not(windows))]
pub fn log_cover() {}
