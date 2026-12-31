//! Start at sign-in (`--autostart`) opens only the Notch, never the main window.
//! The real app runs on a scratch workspace, and its windows are read from the desktop.

use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::time::{Duration, Instant};

struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn scratch(name: &str) -> Scratch {
    let root = std::env::temp_dir().join(format!("vestra-login-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    Scratch(root)
}

fn launch(root: &Path, args: &[&str]) -> Running {
    let child = Command::new(env!("CARGO_BIN_EXE_vestra-native"))
        .args(args)
        .env("XDG_DATA_HOME", root)
        .env("XDG_CONFIG_HOME", root)
        .env("APPDATA", root)
        .env("HOME", root)
        .env("VESTRA_WORKSPACE_ROOT", root.join("ws"))
        .env_remove("VESTRA_LANG")
        .spawn()
        .expect("start vestra-native");
    Running(child)
}

/// Titles of the visible top-level windows of process `pid`.
#[cfg(target_os = "linux")]
fn windows_of(pid: u32) -> Vec<String> {
    let tree = Command::new("xwininfo").args(["-root", "-tree"]).output().expect("xwininfo");
    let tree = String::from_utf8_lossy(&tree.stdout).into_owned();
    let mut titles = Vec::new();
    for id in tree.lines().filter_map(|line| line.split_whitespace().next()).filter(|word| word.starts_with("0x")) {
        let prop = |name: &str| {
            let out = Command::new("xprop").args(["-id", id, name]).output().expect("xprop");
            String::from_utf8_lossy(&out.stdout).into_owned()
        };
        let owner = prop("_NET_WM_PID");
        if owner.trim().rsplit(' ').next() != Some(&pid.to_string()) {
            continue;
        }
        let name = prop("WM_NAME");
        if let Some((_, title)) = name.split_once(" = ") {
            titles.push(title.trim().trim_matches('"').to_owned());
        }
    }
    titles
}

#[cfg(windows)]
fn windows_of(pid: u32) -> Vec<String> {
    use windows_sys::Win32::Foundation::{HWND, LPARAM};
    use windows_sys::Win32::UI::WindowsAndMessaging::{EnumWindows, GetWindowTextW, GetWindowThreadProcessId, IsWindowVisible};

    unsafe extern "system" fn each(window: HWND, data: LPARAM) -> i32 {
        let found = unsafe { &mut *(data as *mut (u32, Vec<String>)) };
        let mut owner = 0u32;
        unsafe { GetWindowThreadProcessId(window, &mut owner) };
        if owner == found.0 && unsafe { IsWindowVisible(window) } != 0 {
            let mut text = [0u16; 256];
            let len = unsafe { GetWindowTextW(window, text.as_mut_ptr(), text.len() as i32) };
            found.1.push(String::from_utf16_lossy(&text[..len.max(0) as usize]));
        }
        1
    }
    let mut found: (u32, Vec<String>) = (pid, Vec::new());
    unsafe { EnumWindows(Some(each), &mut found as *mut _ as LPARAM) };
    found.1
}

/// Waits until the process shows a window whose title `done` accepts, or the time is up.
fn wait_for(app: &mut Running, done: impl Fn(&[String]) -> bool) -> Vec<String> {
    let until = Instant::now() + Duration::from_secs(45);
    loop {
        let titles = windows_of(app.0.id());
        if done(&titles) || Instant::now() > until {
            return titles;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
}

#[cfg(any(target_os = "linux", windows))]
#[test]
fn a_start_at_sign_in_opens_only_the_notch() {
    let _serial = SERIAL.lock().unwrap_or_else(|error| error.into_inner());
    // On Windows a start at sign-in only goes on while Start with Windows is on.
    #[cfg(windows)]
    let _saved = registry::Saved::take();
    #[cfg(windows)]
    {
        registry::write(registry::RUN_KEY, &("REG_SZ".into(), "\"C:\\Vestra\\Vestra.exe\" --autostart".into()));
        registry::reg(&["delete", registry::APPROVED_KEY, "/v", "Vestra", "/f"]);
    }
    let dir = scratch("only-notch");
    let mut app = launch(&dir.0, &["--autostart"]);
    let titles = wait_for(&mut app, |titles| titles.iter().any(|t| t == "Vestra Notch"));
    assert!(titles.iter().any(|t| t == "Vestra Notch"), "the Notch shows at sign-in: {titles:?}");
    // Give a main window that comes late the time to show.
    std::thread::sleep(Duration::from_secs(3));
    let titles = windows_of(app.0.id());
    assert!(!titles.iter().any(|t| t == "Vestra"), "sign-in opened the main window: {titles:?}");
}

#[cfg(any(target_os = "linux", windows))]
#[test]
fn a_normal_start_opens_the_main_window() {
    let _serial = SERIAL.lock().unwrap_or_else(|error| error.into_inner());
    let dir = scratch("normal");
    let mut app = launch(&dir.0, &[]);
    let titles = wait_for(&mut app, |titles| titles.iter().any(|t| t == "Vestra"));
    assert!(titles.iter().any(|t| t == "Vestra"), "a normal start opens the main window: {titles:?}");
}

/// Windows registry helpers: the Run entry that says whether Start with Windows is on.
#[cfg(windows)]
mod registry {
    use std::process::Command;

    pub const RUN_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
    pub const APPROVED_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";

    pub fn reg(args: &[&str]) -> bool {
        Command::new("reg").args(args).output().is_ok_and(|out| out.status.success())
    }

    /// The kind and data of `Vestra` under `key`, if it is there.
    pub fn read(key: &str) -> Option<(String, String)> {
        let out = Command::new("reg").args(["query", key, "/v", "Vestra"]).output().ok()?;
        if !out.status.success() {
            return None;
        }
        let printed = String::from_utf8_lossy(&out.stdout).into_owned();
        let line = printed.lines().find(|line| line.trim_start().starts_with("Vestra"))?;
        let mut parts = line.split_whitespace();
        parts.next();
        let kind = parts.next()?.to_owned();
        Some((kind, parts.collect::<Vec<_>>().join(" ")))
    }

    pub fn write(key: &str, (kind, data): &(String, String)) {
        reg(&["add", key, "/v", "Vestra", "/t", kind, "/d", data, "/f"]);
    }

    /// Puts the Run entry and its Task Manager state back as they were.
    pub struct Saved(Option<(String, String)>, Option<(String, String)>);

    impl Saved {
        pub fn take() -> Self {
            Saved(read(RUN_KEY), read(APPROVED_KEY))
        }
    }

    impl Drop for Saved {
        fn drop(&mut self) {
            for (key, saved) in [(RUN_KEY, &self.0), (APPROVED_KEY, &self.1)] {
                match saved {
                    Some(value) => write(key, value),
                    None => {
                        reg(&["delete", key, "/v", "Vestra", "/f"]);
                    }
                }
            }
        }
    }
}

/// One app at a time: copies share the single-instance mutex on Windows, and the registry.
static SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Start with Windows turned off (its Run entry removed): a start at sign-in ends at once
/// and shows nothing, not even the Notch.
#[cfg(all(windows, not(feature = "store")))]
#[test]
fn a_start_at_sign_in_stops_when_start_with_windows_is_off() {
    let _lock = SERIAL.lock().unwrap_or_else(|error| error.into_inner());
    let _saved = registry::Saved::take();
    registry::reg(&["delete", registry::RUN_KEY, "/v", "Vestra", "/f"]);
    let dir = scratch("turned-off");
    let mut app = launch(&dir.0, &["--autostart"]);
    let until = Instant::now() + Duration::from_secs(15);
    let mut exited = false;
    while Instant::now() < until {
        if app.0.try_wait().unwrap().is_some() {
            exited = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    let titles = windows_of(app.0.id());
    assert!(exited, "sign-in kept Vestra running although Start with Windows is off: {titles:?}");
    assert!(titles.is_empty(), "sign-in showed windows although Start with Windows is off: {titles:?}");
}

/// Store startup is gated by the packaged Windows StartupTask rather than the
/// legacy NSIS Run value. This unpackaged executable can exercise only an
/// explicit --autostart launch; packaged StartupTask enable/disable remains
/// a separate acceptance gate, not covered by this test.
#[cfg(all(windows, feature = "store"))]
#[test]
fn unpackaged_store_explicit_autostart_does_not_use_legacy_run_registry() {
    let _lock = SERIAL.lock().unwrap_or_else(|error| error.into_inner());
    let _saved = registry::Saved::take();
    registry::reg(&["delete", registry::RUN_KEY, "/v", "Vestra", "/f"]);
    assert!(registry::read(registry::RUN_KEY).is_none(), "legacy Run entry is absent");
    let dir = scratch("store-explicit-autostart");
    let mut app = launch(&dir.0, &["--autostart"]);
    let titles = wait_for(&mut app, |titles| titles.iter().any(|t| t == "Vestra Notch"));
    assert!(titles.iter().any(|t| t == "Vestra Notch"), "explicit Store launch shows the Notch: {titles:?}");
    std::thread::sleep(Duration::from_secs(3));
    let titles = windows_of(app.0.id());
    assert!(!titles.iter().any(|t| t == "Vestra"), "explicit Store launch opened the main window: {titles:?}");
    assert!(app.0.try_wait().unwrap().is_none(), "explicit Store launch unexpectedly exited");
    assert!(registry::read(registry::RUN_KEY).is_none(), "Store launch recreated an NSIS Run entry");
}

/// A second copy that Windows starts at sign-in while Vestra already runs (only its Notch)
/// leaves the main window closed.
#[cfg(windows)]
#[test]
fn a_quiet_duplicate_at_sign_in_does_not_open_the_main_window() {
    let _lock = SERIAL.lock().unwrap_or_else(|error| error.into_inner());
    let _saved = registry::Saved::take();
    // Start with Windows on, so the start at sign-in is allowed.
    registry::write(registry::RUN_KEY, &("REG_SZ".into(), "\"C:\\Vestra\\Vestra.exe\" --autostart".into()));
    registry::reg(&["delete", registry::APPROVED_KEY, "/v", "Vestra", "/f"]);
    let dir = scratch("quiet-duplicate");
    let mut first = launch(&dir.0, &["--autostart"]);
    let titles = wait_for(&mut first, |titles| titles.iter().any(|t| t == "Vestra Notch"));
    assert!(titles.iter().any(|t| t == "Vestra Notch"), "the first copy shows its Notch: {titles:?}");
    let mut second = launch(&dir.0, &["--autostart"]);
    let until = Instant::now() + Duration::from_secs(15);
    while Instant::now() < until && second.0.try_wait().unwrap().is_none() {
        std::thread::sleep(Duration::from_millis(250));
    }
    assert!(second.0.try_wait().unwrap().is_some(), "the second copy did not end as a duplicate");
    std::thread::sleep(Duration::from_secs(3));
    let titles = windows_of(first.0.id());
    assert!(!titles.iter().any(|t| t == "Vestra"), "a quiet duplicate at sign-in opened the main window: {titles:?}");
}
