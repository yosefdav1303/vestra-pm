//! Windows positioning and hit-testing helpers for the transparent Notch windows.

#[cfg(windows)]
use std::collections::HashMap;
#[cfg(windows)]
use std::sync::Mutex;

#[cfg(windows)]
type Hwnd = windows_sys::Win32::Foundation::HWND;

#[cfg(windows)]
static WINDOWS: Mutex<Option<HashMap<String, isize>>> = Mutex::new(None);
#[cfg(windows)]
static SHOWN: Mutex<Option<HashMap<String, [i32; 4]>>> = Mutex::new(None);

/// Remembers the native handle behind one Notch window key.
#[cfg(windows)]
pub fn register_notch(window: &rune::WindowHandle) {
    use rune::raw_window_handle::RawWindowHandle;

    let hwnd = window
        .with_raw_handle(|handle| match handle.as_raw() {
            RawWindowHandle::Win32(raw) => raw.hwnd.get(),
            _ => 0,
        })
        .unwrap_or(0);
    if hwnd == 0 {
        return;
    }
    if let Ok(mut windows) = WINDOWS.lock() {
        windows
            .get_or_insert_with(HashMap::new)
            .insert(window.key().to_owned(), hwnd);
    }
}

#[cfg(not(windows))]
pub fn register_notch(_: &rune::WindowHandle) {}

/// Forgets a closing Notch window and its last click shape.
#[cfg(windows)]
pub fn release_notch(window: &rune::WindowHandle) {
    if let Ok(mut windows) = WINDOWS.lock()
        && let Some(windows) = windows.as_mut()
    {
        windows.remove(window.key());
    }
    if let Ok(mut shown) = SHOWN.lock()
        && let Some(shown) = shown.as_mut()
    {
        shown.remove(window.key());
    }
}

#[cfg(not(windows))]
pub fn release_notch(_: &rune::WindowHandle) {}

#[cfg(windows)]
fn notch_window(key: &str) -> Hwnd {
    let hwnd = WINDOWS
        .lock()
        .ok()
        .and_then(|windows| windows.as_ref()?.get(key).copied())
        .unwrap_or(0);
    hwnd as Hwnd
}

/// Puts one Notch window back under `center` at `top` (screen pixels) when a resize or a
/// change of display scale left it off the middle of its monitor.
#[cfg(windows)]
pub fn hang_notch(key: &str, center: i32, top: i32) {
    use windows_sys::Win32::Foundation::RECT;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetWindowRect, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER, SetWindowPos,
    };

    let window = notch_window(key);
    if window.is_null() {
        return;
    }
    let mut frame = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    // SAFETY: `window` is this process's registered Notch window and `frame` outlives the call.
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

/// Keeps where one Notch's visible `shape` is on screen, so the rest of that window passes
/// clicks through and a change of mode never resizes the window itself.
#[cfg(windows)]
pub fn clip_notch(key: &str, frame: (f32, f32), shape: (f32, f32)) {
    use windows_sys::Win32::Foundation::RECT;
    use windows_sys::Win32::UI::WindowsAndMessaging::GetClientRect;
    let window = notch_window(key);
    if window.is_null() {
        return;
    }
    let mut client = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    let mut origin = windows_sys::Win32::Foundation::POINT { x: 0, y: 0 };
    // SAFETY: `window` is this process's registered Notch window and the out-parameters outlive the calls.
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
    let rect = [
        left,
        origin.y,
        left + width,
        origin.y + pixels(shape.1).max(1),
    ];
    {
        let Ok(mut shown) = SHOWN.lock() else {
            return;
        };
        let shown = shown.get_or_insert_with(HashMap::new);
        if shown.get(key) == Some(&rect) {
            return;
        }
        shown.insert(key.to_owned(), rect);
    }
    layered(window);
    if std::env::var_os("VESTRA_NOTCH_LOG").is_some() {
        eprintln!("notch shape {key}: {rect:?} of {whole} px");
    }
}

/// Asks the system to have one Notch painted again, so what a grown clip uncovers is the
/// frame drawn last rather than what the window showed before.
#[cfg(windows)]
pub fn repaint_notch(key: &str) {
    let window = notch_window(key);
    if !window.is_null() {
        // SAFETY: invalidates this process's own window; no rectangle passed.
        unsafe { windows_sys::Win32::Graphics::Gdi::InvalidateRect(window, std::ptr::null(), 0) };
    }
}

#[cfg(windows)]
/// Layered, so `WS_EX_TRANSPARENT` lets clicks through to the windows below; a window region
/// would do it too, but Windows then stops showing the frames drawn after the shape changes.
fn layered(window: Hwnd) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GWL_EXSTYLE, GetWindowLongW, LWA_ALPHA, SetLayeredWindowAttributes, SetWindowLongW,
        WS_EX_LAYERED,
    };
    // SAFETY: style changes on this process's registered Notch window.
    unsafe {
        let style = GetWindowLongW(window, GWL_EXSTYLE) as u32;
        SetWindowLongW(window, GWL_EXSTYLE, (style | WS_EX_LAYERED) as i32);
        SetLayeredWindowAttributes(window, 0, 255, LWA_ALPHA);
    }
}

/// Lets clicks through one Notch window while the pointer is off its visible shape; the
/// Notch's pointer poll calls it, since a click-through window hears no pointer moves.
#[cfg(windows)]
pub fn pass_clicks(key: &str) {
    use windows_sys::Win32::Foundation::POINT;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GWL_EXSTYLE, GetCursorPos, GetWindowLongW, SetWindowLongW, WS_EX_TRANSPARENT,
    };
    let shown = SHOWN
        .lock()
        .ok()
        .and_then(|shown| shown.as_ref()?.get(key).copied());
    let Some(shown) = shown else {
        return;
    };
    let window = notch_window(key);
    if window.is_null() {
        return;
    }
    let mut at = POINT { x: 0, y: 0 };
    // SAFETY: style reads and writes on this process's registered Notch window; `at` outlives the call.
    unsafe {
        if GetCursorPos(&mut at) == 0 {
            return;
        }
        let over = at.x >= shown[0] && at.x < shown[2] && at.y >= shown[1] && at.y < shown[3];
        let style = GetWindowLongW(window, GWL_EXSTYLE) as u32;
        let want = if over {
            style & !WS_EX_TRANSPARENT
        } else {
            style | WS_EX_TRANSPARENT
        };
        if want != style {
            SetWindowLongW(window, GWL_EXSTYLE, want as i32);
            if std::env::var_os("VESTRA_NOTCH_LOG").is_some() {
                eprintln!("notch pass {key}: over {over} {shown:?}");
            }
        }
    }
}


/// Restores and foregrounds a window the Notch asked to open — winit's focus ask is a no-op
/// while the window is minimized, so the main window needs the native nudge.
#[cfg(windows)]
pub fn restore_window(key: &str) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{IsIconic, SW_RESTORE, SetForegroundWindow, ShowWindow};

    let window = notch_window(key);
    if window.is_null() {
        return;
    }
    // SAFETY: `window` is this process's own registered window; the click that led here owns
    // the foreground, which is what Windows asks of a process moving another window forward.
    unsafe {
        if IsIconic(window) != 0 {
            ShowWindow(window, SW_RESTORE);
        }
        SetForegroundWindow(window);
    }
}

#[cfg(not(windows))]
pub fn restore_window(_: &str) {}

/// Hides a Notch window outright or brings it back. Resizing it to nothing leaves a few
/// pixels of frame on Windows — a black speck at the screen's top — while SW_HIDE takes
/// the window off the screen completely. Linux keeps the shrink-to-nothing fallback.
#[cfg(windows)]
pub fn set_notch_visible(key: &str, visible: bool) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{SW_HIDE, SW_SHOWNA, ShowWindow};

    let window = notch_window(key);
    if window.is_null() {
        return;
    }
    unsafe {
        ShowWindow(window, if visible { SW_SHOWNA } else { SW_HIDE });
    }
}

#[cfg(not(windows))]
pub fn set_notch_visible(_key: &str, _visible: bool) {}

#[cfg(not(windows))]
pub fn repaint_notch(_: &str) {}

#[cfg(not(windows))]
pub fn clip_notch(_: &str, _: (f32, f32), _: (f32, f32)) {}

#[cfg(not(windows))]
pub fn hang_notch(_: &str, _: i32, _: i32) {}

#[cfg(not(windows))]
pub fn pass_clicks(_: &str) {}
