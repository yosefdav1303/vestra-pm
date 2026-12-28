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
    let until = Instant::now() + Duration::from_secs(20);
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
    let dir = scratch("normal");
    let mut app = launch(&dir.0, &[]);
    let titles = wait_for(&mut app, |titles| titles.iter().any(|t| t == "Vestra"));
    assert!(titles.iter().any(|t| t == "Vestra"), "a normal start opens the main window: {titles:?}");
}
