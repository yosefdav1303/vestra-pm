//! Windows positioning and hit-testing helpers for the transparent Notch windows.

use std::collections::HashMap;
use std::sync::Mutex;

#[cfg(windows)]
type Hwnd = windows_sys::Win32::Foundation::HWND;

static HANDLES: Mutex<Option<HashMap<String, rune::WindowHandle>>> = Mutex::new(None);
#[cfg(windows)]
static WINDOWS: Mutex<Option<HashMap<String, isize>>> = Mutex::new(None);
#[cfg(windows)]
static SHOWN: Mutex<Option<HashMap<String, ([i32; 4], bool)>>> = Mutex::new(None);

// Native alpha is the default: keying one colour out of a CPU-painted window leaves
// a dark fringe in every anti-aliased edge. CPU mode stays as a low-memory fallback.
pub fn keyed_notch() -> bool {
    cfg!(windows)
        && std::env::var_os("VESTRA_NOTCH_CPU").is_some()
        && std::env::var_os("VESTRA_NOTCH_GPU").is_none()
        && std::env::var_os("VESTRA_NOTCH_OPAQUE").is_none()
}

const KEY_RGB: [u8; 3] = [3, 1, 4];

pub fn key_color() -> rune::Color {
    let [r, g, b] = KEY_RGB.map(|v| rune::color::srgb_decode(f32::from(v) / 255.0));
    rune::Color { r, g, b, a: 1.0 }
}

fn notch_handle(key: &str) -> Option<rune::WindowHandle> {
    HANDLES
        .lock()
        .ok()
        .and_then(|handles| handles.as_ref()?.get(key).cloned())
}

/// Remembers the window handle behind one Notch window key; Windows also keeps the raw HWND
/// for positioning, clipping, and foregrounding the main window.
pub fn register_notch(window: &rune::WindowHandle) {
    if let Ok(mut handles) = HANDLES.lock() {
        handles
            .get_or_insert_with(HashMap::new)
            .insert(window.key().to_owned(), window.clone());
    }

    #[cfg(windows)]
    {
        use rune::raw_window_handle::RawWindowHandle;

        let hwnd = window
            .with_raw_handle(|handle| match handle.as_raw() {
                RawWindowHandle::Win32(raw) => raw.hwnd.get(),
                _ => 0,
            })
            .unwrap_or(0);
        if hwnd != 0
            && let Ok(mut windows) = WINDOWS.lock()
        {
            windows
                .get_or_insert_with(HashMap::new)
                .insert(window.key().to_owned(), hwnd);
            if window.key() == "main" {
                round_main(hwnd as Hwnd);
            }
            if window.key().starts_with("notch") && keyed_notch() {
                layered(hwnd as Hwnd, false);
            }
        }
    }
}

/// Forgets a closing Notch window and its last click shape.
pub fn release_notch(window: &rune::WindowHandle) {
    if let Ok(mut handles) = HANDLES.lock()
        && let Some(handles) = handles.as_mut()
    {
        handles.remove(window.key());
    }
    #[cfg(windows)]
    {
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
}

/// Asks Windows 11 for the standard rounded frame on the main window; older Windows ignores it.
#[cfg(windows)]
fn round_main(window: Hwnd) {
    use windows_sys::Win32::Graphics::Dwm::{
        DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmSetWindowAttribute,
    };

    let preference = DWMWCP_ROUND;
    // SAFETY: `window` is this process's main HWND and `preference` outlives the call.
    unsafe {
        DwmSetWindowAttribute(
            window,
            DWMWA_WINDOW_CORNER_PREFERENCE as u32,
            (&raw const preference).cast(),
            std::mem::size_of_val(&preference) as u32,
        )
    };
}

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
pub fn clip_notch(key: &str, frame: (f32, f32), shape: (f32, f32), glass: bool) {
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
    let previous = {
        let Ok(mut shown) = SHOWN.lock() else {
            return;
        };
        let shown = shown.get_or_insert_with(HashMap::new);
        if shown.get(key) == Some(&(rect, glass)) {
            return;
        }
        shown.insert(key.to_owned(), (rect, glass))
    };
    if previous.is_none_or(|(_, old_glass)| old_glass != glass) {
        layered(window, glass);
    }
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
fn layered(window: Hwnd, glass: bool) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GWL_EXSTYLE, GetWindowLongW, LWA_ALPHA, LWA_COLORKEY, SetLayeredWindowAttributes,
        SetWindowLongW, WS_EX_LAYERED,
    };
    // SAFETY: style changes on this process's registered Notch window.
    unsafe {
        let style = GetWindowLongW(window, GWL_EXSTYLE) as u32;
        SetWindowLongW(window, GWL_EXSTYLE, (style | WS_EX_LAYERED) as i32);
        if keyed_notch() {
            let [r, g, b] = KEY_RGB;
            let key = u32::from_le_bytes([r, g, b, 0]);
            let alpha = if glass { 217 } else { 255 };
            SetLayeredWindowAttributes(window, key, alpha, LWA_ALPHA | LWA_COLORKEY);
        } else {
            SetLayeredWindowAttributes(window, 0, 255, LWA_ALPHA);
        }
    }
}

/// Lets clicks through one Notch window while the pointer is off its visible shape; the
/// Notch's pointer poll calls it, since a click-through window hears no pointer moves.
#[cfg(windows)]
pub fn pass_clicks(key: &str) {
    if notch_handle(key).is_some_and(|handle| handle.is_concealed()) {
        return;
    }
    use windows_sys::Win32::Foundation::POINT;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GWL_EXSTYLE, GetCursorPos, GetWindowLongW, SetWindowLongW, WS_EX_LAYERED, WS_EX_TRANSPARENT,
    };
    let shown = SHOWN
        .lock()
        .ok()
        .and_then(|shown| shown.as_ref()?.get(key).copied());
    let Some((shown, glass)) = shown else {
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
        let mut style = GetWindowLongW(window, GWL_EXSTYLE) as u32;
        if style & WS_EX_LAYERED == 0 {
            layered(window, glass);
            style |= WS_EX_LAYERED;
        }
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
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        IsIconic, SW_RESTORE, SetForegroundWindow, ShowWindow,
    };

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

/// Whether the main window is down in the taskbar. The word that it lost the focus can come
/// before or after it goes there.
#[cfg(windows)]
pub fn main_minimized() -> bool {
    let window = notch_window("main");
    // SAFETY: `window` is this process's own registered window.
    !window.is_null() && unsafe { windows_sys::Win32::UI::WindowsAndMessaging::IsIconic(window) != 0 }
}

#[cfg(not(windows))]
pub fn main_minimized() -> bool {
    false
}

/// Give keyboard input back to Windows when an active panel becomes a passive pill.
#[cfg(windows)]
pub fn release_notch_focus(key: &str) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetForegroundWindow, SW_HIDE, SW_SHOWNA, ShowWindow,
    };

    let window = notch_window(key);
    // SAFETY: Only change our registered foreground window. SW_HIDE lets Windows
    // activate the next window, and SW_SHOWNA keeps the pill from taking focus back.
    unsafe {
        if !window.is_null() && GetForegroundWindow() == window {
            ShowWindow(window, SW_HIDE);
            ShowWindow(window, SW_SHOWNA);
        }
    }
}

/// Hides a Notch through Rune's own window handle. On Windows and macOS concealment cloaks
/// the window without destroying its host state, so a later resize cannot resurrect a few
/// pixels of frame the way a direct `SW_HIDE` plus zero-size resize did. Returns true when
/// concealment handles the hide; unsupported platforms fall back to Rune's regular hide and
/// the caller keeps its zero-size fallback.
pub fn hide_notch(key: &str) -> bool {
    let Some(handle) = notch_handle(key) else {
        return false;
    };
    if handle.set_concealed(true) {
        return true;
    }
    #[cfg(windows)]
    handle.hide_now();
    #[cfg(not(windows))]
    handle.hide();
    false
}

pub fn notch_visible(key: &str, display: &rune::Display) -> bool {
    if notch_handle(key).is_none_or(|handle| handle.is_concealed()) {
        return false;
    }
    #[cfg(not(windows))]
    {
        let _ = display;
        true
    }
    #[cfg(windows)]
    {
        use windows_sys::Win32::Foundation::RECT;
        use windows_sys::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            GWL_EXSTYLE, GetWindowLongW, GetWindowRect, IsIconic, IsWindowVisible, WS_EX_TOPMOST,
        };
        let window = notch_window(key);
        let mut rect = RECT::default();
        let mut cloaked = 0u32;
        // SAFETY: both output buffers live for the duration of the calls.
        unsafe {
            if window.is_null()
                || IsWindowVisible(window) == 0
                || IsIconic(window) != 0
                || GetWindowRect(window, &mut rect) == 0
                || GetWindowLongW(window, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST == 0
            {
                return false;
            }
            DwmGetWindowAttribute(
                window,
                DWMWA_CLOAKED as u32,
                (&raw mut cloaked).cast(),
                size_of::<u32>() as u32,
            );
        }
        let center = display.position.0 + display.size.0 as i32 / 2;
        cloaked == 0
            && rect.top == display.position.1
            && rect.bottom > rect.top
            && rect.left <= center
            && center < rect.right
    }
}

/// Wake a hidden host directly, even when it has stopped polling settings.
pub fn show_notch(key: &str) -> bool {
    let Some(handle) = notch_handle(key) else {
        return false;
    };
    if !handle.set_concealed(false) {
        handle.show();
    }
    #[cfg(windows)]
    {
        use windows_sys::Win32::Graphics::Dwm::{DWMWA_CLOAK, DwmSetWindowAttribute};
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            HWND_TOPMOST, IsIconic, SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
            SWP_SHOWWINDOW, SetWindowPos, ShowWindow,
        };
        let window = notch_window(key);
        if !window.is_null() {
            // Rune can already consider the host shown while Windows has hidden it.
            let cloak = 0i32;
            unsafe {
                if IsIconic(window) != 0 {
                    ShowWindow(window, SW_SHOWNOACTIVATE);
                }
                DwmSetWindowAttribute(
                    window,
                    DWMWA_CLOAK as u32,
                    (&raw const cloak).cast(),
                    size_of::<i32>() as u32,
                );
                SetWindowPos(
                    window,
                    HWND_TOPMOST,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
                );
            }
            // Changing cursor hit testing rewrites the extended styles. The next
            // clip must reapply the color key even if the pill is the same size.
            if let Ok(mut shown) = SHOWN.lock()
                && let Some(shown) = shown.as_mut()
            {
                shown.remove(key);
            }
        }
    }
    true
}

#[cfg(not(windows))]
pub fn repaint_notch(_: &str) {}

#[cfg(not(windows))]
pub fn clip_notch(_: &str, _: (f32, f32), _: (f32, f32), _: bool) {}

#[cfg(not(windows))]
pub fn hang_notch(_: &str, _: i32, _: i32) {}

#[cfg(not(windows))]
pub fn pass_clicks(_: &str) {}

/// Lets the desktop show through a widget's rounded corners: Windows keys out the colour
/// the widget paints behind its card.
pub fn key_widget(window: &rune::WindowHandle) {
    #[cfg(windows)]
    {
        use rune::raw_window_handle::RawWindowHandle;

        let hwnd = window
            .with_raw_handle(|handle| match handle.as_raw() {
                RawWindowHandle::Win32(raw) => raw.hwnd.get(),
                _ => 0,
            })
            .unwrap_or(0);
        if hwnd != 0 && keyed_notch() {
            layered(hwnd as Hwnd, false);
        }
    }
    #[cfg(not(windows))]
    let _ = window;
}
