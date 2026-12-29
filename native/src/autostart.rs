//! "Start with Windows": Vestra runs at sign-in and shows only the Notch. It is an entry
//! in the user's own Run key, so no admin rights are needed. The Store (MSIX) build uses the
//! package's startup task instead, because a packaged app cannot rely on the Run key.
//!
//! Windows starts the entries of that key one after another and can take more than a minute to
//! reach Vestra. A sign-in task of the same user starts it right away. The Run entry stays: it
//! says whether Start with Windows is on, and starts Vestra where tasks are not allowed.

/// The argument the startup entry passes; the main window stays closed.
pub const FLAG: &str = "--autostart";

#[cfg(all(windows, not(feature = "store")))]
mod platform {
    use std::os::windows::process::CommandExt;
    use std::process::Command;

    const RUN_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
    const APPROVED_KEY: &str =
        r"HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
    const VALUE: &str = crate::APP_TITLE;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    fn reg(args: &[&str]) -> Result<bool, String> {
        Command::new("reg")
            .args(args)
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map(|output| output.status.success())
            .map_err(|error| error.to_string())
    }

    /// What `reg query` prints for our value of `key`: nothing inside when it is not there, and
    /// nothing at all when the registry could not be asked.
    fn query(key: &str) -> Option<Option<String>> {
        let output = Command::new("reg")
            .args(["query", key, "/v", VALUE])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .ok()?;
        Some(output.status.success().then(|| String::from_utf8_lossy(&output.stdout).into_owned()))
    }

    /// Whether a start at sign-in is still wanted. The task does not know that the user turned
    /// the Run entry off in Task Manager or removed it.
    pub fn allowed() -> bool {
        !matches!(query(RUN_KEY), Some(None))
            && !query(APPROVED_KEY).flatten().is_some_and(|printed| super::turned_off(&printed))
    }

    fn schtasks(args: &[&str]) -> bool {
        Command::new("schtasks")
            .args(args)
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .is_ok_and(|output| output.status.success())
    }

    /// Task names are shared by all users of the computer, so each has their own.
    fn task_name(user: &str) -> String {
        format!("{VALUE} at sign-in ({user})")
    }

    fn marker() -> Option<std::path::PathBuf> {
        Some(crate::store::app_data_dir()?.join("autostart-task"))
    }

    /// Registers the sign-in task. Where Windows refuses it, the Run entry still starts Vestra.
    fn schedule(exe: &str) {
        let (Ok(user), Ok(domain)) = (std::env::var("USERNAME"), std::env::var("USERDOMAIN")) else {
            return;
        };
        let xml = super::task_xml(exe, &format!("{domain}\\{user}"));
        let bytes: Vec<u8> = std::iter::once(0xFEFF).chain(xml.encode_utf16()).flat_map(u16::to_le_bytes).collect();
        let Ok(folder) = tempfile::tempdir() else {
            return;
        };
        let file = folder.path().join("task.xml");
        if std::fs::write(&file, bytes).is_ok()
            && schtasks(&["/create", "/tn", &task_name(&user), "/xml", &file.to_string_lossy(), "/f"])
            && let Some(marker) = marker()
        {
            let _ = std::fs::write(marker, exe);
        }
    }

    /// Gives an install that already starts with Windows its sign-in task, once per copy.
    pub fn keep() {
        let Ok(exe) = std::env::current_exe() else {
            return;
        };
        let exe = exe.display().to_string();
        let done = marker().and_then(|marker| std::fs::read_to_string(marker).ok());
        if done.as_deref() != Some(exe.as_str()) && enabled() {
            schedule(&exe);
        }
    }

    /// Waits until the taskbar is there: the task can be faster than the desktop.
    pub fn wait_for_desktop() {
        use windows_sys::Win32::UI::WindowsAndMessaging::FindWindowW;
        let class: Vec<u16> = "Shell_TrayWnd".encode_utf16().chain(std::iter::once(0)).collect();
        for _ in 0..150 {
            if !unsafe { FindWindowW(class.as_ptr(), std::ptr::null()) }.is_null() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(200));
        }
    }

    /// Whether the entry is there and starts this copy of Vestra, not one that was moved.
    pub fn enabled() -> bool {
        query(RUN_KEY).flatten().is_some_and(|printed| {
            std::env::current_exe().is_ok_and(|exe| super::starts(&printed, &exe.display().to_string()))
        })
    }

    pub fn set(enabled: bool) -> Result<(), String> {
        if !enabled {
            // An entry that is not there is not a failure.
            let _ = reg(&["delete", RUN_KEY, "/v", VALUE, "/f"])?;
            if let Ok(user) = std::env::var("USERNAME") {
                schtasks(&["/delete", "/tn", &task_name(&user), "/f"]);
            }
            if let Some(marker) = marker() {
                let _ = std::fs::remove_file(marker);
            }
            return Ok(());
        }
        let exe = std::env::current_exe().map_err(|error| error.to_string())?;
        let command = format!("\"{}\" {}", exe.display(), super::FLAG);
        if reg(&[
            "add", RUN_KEY, "/v", VALUE, "/t", "REG_SZ", "/d", &command, "/f",
        ])? {
            schedule(&exe.display().to_string());
            Ok(())
        } else {
            Err("Windows did not accept the startup entry.".to_owned())
        }
    }

    pub fn launched_at_login() -> bool {
        std::env::args().any(|arg| arg == super::FLAG)
    }
}

/// The startup task declared in the MSIX manifest (desktop:StartupTask, TaskId below).
#[cfg(all(windows, feature = "store"))]
mod platform {
    use windows::ApplicationModel::Activation::ActivationKind;
    use windows::ApplicationModel::{AppInstance, StartupTask, StartupTaskState};
    use windows::core::HSTRING;

    const TASK: &str = "VestraStartup";

    fn task() -> windows::core::Result<StartupTask> {
        StartupTask::GetAsync(&HSTRING::from(TASK))?.get()
    }

    fn on(state: StartupTaskState) -> bool {
        state == StartupTaskState::Enabled || state == StartupTaskState::EnabledByPolicy
    }

    pub fn enabled() -> bool {
        task().and_then(|task| task.State()).is_ok_and(on)
    }

    pub fn set(enabled: bool) -> Result<(), String> {
        let failed = |_| "Windows did not accept the startup entry.".to_owned();
        let task = task().map_err(failed)?;
        if !enabled {
            return task.Disable().map_err(failed);
        }
        let state = task
            .RequestEnableAsync()
            .and_then(|op| op.get())
            .map_err(failed)?;
        if on(state) {
            Ok(())
        } else if state == StartupTaskState::DisabledByUser {
            Err("Start with Windows was turned off in Task Manager. Turn it on there.".to_owned())
        } else {
            Err("Windows did not accept the startup entry.".to_owned())
        }
    }

    /// A startup task passes no arguments, so the activation kind tells a sign-in launch.
    pub fn launched_at_login() -> bool {
        std::env::args().any(|arg| arg == super::FLAG)
            || AppInstance::GetActivatedEventArgs()
                .and_then(|args| args.Kind())
                .is_ok_and(|kind| kind == ActivationKind::StartupTask)
    }

    /// Windows itself holds the startup task back while it is turned off.
    pub fn allowed() -> bool {
        true
    }

    pub fn keep() {}

    /// Startup tasks run once the desktop is there.
    pub fn wait_for_desktop() {}
}

#[cfg(not(windows))]
mod platform {
    pub fn enabled() -> bool {
        false
    }

    pub fn set(_: bool) -> Result<(), String> {
        Err("Start with Windows is only available on Windows.".to_owned())
    }

    pub fn launched_at_login() -> bool {
        std::env::args().any(|arg| arg == super::FLAG)
    }

    pub fn allowed() -> bool {
        true
    }

    pub fn keep() {}

    pub fn wait_for_desktop() {}
}

pub use platform::{allowed, enabled, launched_at_login, set, wait_for_desktop};

pub fn supported() -> bool {
    cfg!(windows)
}

/// Turns "Start with Windows" on once, the first time Vestra runs, so the Notch
/// appears at sign-in. After that the choice in Settings stays. The marker is the
/// one the Tauri app wrote, in the same app data folder.
pub fn enable_once() {
    // The startup task of the Store build is declared as off, and the user turns it on.
    if cfg!(debug_assertions) || !cfg!(windows) || cfg!(feature = "dev-install") || cfg!(feature = "store") {
        return;
    }
    let Some(folder) = crate::store::app_data_dir() else {
        return;
    };
    enable_once_in(&folder, || set(true));
    std::thread::spawn(platform::keep);
}

/// Whether `reg query` of StartupApproved says that the user turned the entry off in Task Manager
/// or Settings: the first byte is odd then.
#[cfg_attr(not(any(all(windows, not(feature = "store")), test)), allow(dead_code))]
fn turned_off(printed: &str) -> bool {
    printed
        .split_once("REG_BINARY")
        .and_then(|(_, bytes)| u8::from_str_radix(bytes.trim().get(..2)?, 16).ok())
        .is_some_and(|first| first % 2 == 1)
}

/// The task that starts `exe` as soon as `user` signs in, also on battery and without a time limit.
#[cfg_attr(not(any(all(windows, not(feature = "store")), test)), allow(dead_code))]
fn task_xml(exe: &str, user: &str) -> String {
    let plain = |text: &str| text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    let (exe, user) = (plain(exe), plain(user));
    format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo><Description>Starts Vestra and its Notch when you sign in.</Description></RegistrationInfo>
  <Triggers><LogonTrigger><Enabled>true</Enabled><UserId>{user}</UserId></LogonTrigger></Triggers>
  <Principals><Principal id="Author"><UserId>{user}</UserId><LogonType>InteractiveToken</LogonType><RunLevel>LeastPrivilege</RunLevel></Principal></Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
    <Priority>5</Priority>
  </Settings>
  <Actions Context="Author"><Exec><Command>"{exe}"</Command><Arguments>{FLAG}</Arguments></Exec></Actions>
</Task>
"#
    )
}

/// Whether the entry that `reg query` printed starts `exe`. `reg` prints in the console's own
/// code page, so a path with other letters than ASCII cannot be compared and counts as ours.
#[cfg_attr(not(any(all(windows, not(feature = "store")), test)), allow(dead_code))]
fn starts(printed: &str, exe: &str) -> bool {
    !exe.is_ascii()
        || printed
            .to_ascii_lowercase()
            .contains(&format!("\"{}\"", exe.to_ascii_lowercase()))
}

fn enable_once_in(folder: &std::path::Path, enable: impl FnOnce() -> Result<(), String>) {
    let marker = folder.join("autostart-initialized");
    if marker.exists() {
        return;
    }
    // Without a marker that can be saved, registering again on every launch would undo
    // the user turning Start with Windows off. Leave it to Settings instead.
    if !can_write_marker(folder) {
        return;
    }
    // A failed registration is tried again on the next launch, once per launch.
    if enable().is_ok() {
        let _ = std::fs::write(&marker, b"1");
    }
}

/// Whether the marker could be written: the folder can be made and a file created in it.
fn can_write_marker(folder: &std::path::Path) -> bool {
    if std::fs::create_dir_all(folder).is_err() {
        return false;
    }
    let probe = folder.join("autostart-initialized.probe");
    let ok = std::fs::write(&probe, b"").is_ok();
    let _ = std::fs::remove_file(&probe);
    ok
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    fn folder(name: &str) -> std::path::PathBuf {
        let folder = std::env::temp_dir().join(format!("vestra-autostart-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        folder
    }

    /// A fresh Rune install never had the Run entry written, so Windows never
    /// starts Vestra (and its Notch) at sign-in. The first launch must register it.
    #[test]
    fn an_entry_for_another_copy_does_not_count_as_on() {
        let printed = "\r\nHKEY_CURRENT_USER\\Software\\Microsoft\\Windows\\CurrentVersion\\Run\r\n    \
             Vestra    REG_SZ    \"C:\\Users\\me\\AppData\\Local\\Vestra\\vestra.exe\" --autostart\r\n";
        assert!(super::starts(printed, r"c:\Users\me\AppData\Local\Vestra\Vestra.exe"));
        assert!(!super::starts(printed, r"D:\Apps\Vestra\vestra.exe"));
        assert!(super::starts(printed, r"C:\Users\Zoë\Vestra\vestra.exe"));
    }

    #[test]
    fn the_sign_in_task_also_runs_on_battery_and_is_never_stopped() {
        let xml = super::task_xml(r"C:\Users\Tom & Co\Vestra.exe", r"PC\Tom & Co");
        for part in [
            r#"<Command>"C:\Users\Tom &amp; Co\Vestra.exe"</Command><Arguments>--autostart</Arguments>"#,
            r"<LogonTrigger><Enabled>true</Enabled><UserId>PC\Tom &amp; Co</UserId>",
            "<DisallowStartIfOnBatteries>false<",
            "<StopIfGoingOnBatteries>false<",
            "<ExecutionTimeLimit>PT0S<",
            "<RunLevel>LeastPrivilege<",
        ] {
            assert!(xml.contains(part), "{part} is missing in {xml}");
        }
    }

    #[test]
    fn turning_the_entry_off_in_task_manager_also_stops_the_task() {
        let printed = |bytes: &str| format!("\r\nHKEY_CURRENT_USER\\Run\r\n    Vestra    REG_BINARY    {bytes}\r\n\r\n");
        assert!(super::turned_off(&printed("0300000012AB34CD56EF7890")));
        assert!(!super::turned_off(&printed("020000000000000000000000")));
        assert!(!super::turned_off(""));
    }

    #[test]
    fn a_fresh_install_registers_start_with_windows_once() {
        let folder = folder("fresh");
        let registered = Cell::new(false);
        super::enable_once_in(&folder, || { registered.set(true); Ok::<(), String>(()) });
        assert!(
            registered.get(),
            "a fresh install never writes the Run entry, so the Notch does not start at login"
        );
        assert!(folder.join("autostart-initialized").is_file());
        let _ = std::fs::remove_dir_all(&folder);
    }

    /// Once initialized, the choice made in Settings (including off) stays.
    #[test]
    fn an_initialized_install_keeps_the_settings_choice() {
        let folder = folder("kept");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("autostart-initialized"), b"1").unwrap();
        let registered = Cell::new(false);
        super::enable_once_in(&folder, || { registered.set(true); Ok::<(), String>(()) });
        assert!(!registered.get(), "Start with Windows was turned back on after it was initialized");
        let _ = std::fs::remove_dir_all(&folder);
    }

    /// The app must run that first-launch registration at startup.
    #[test]
    fn startup_enables_start_with_windows_once() {
        let main = include_str!("main.rs");
        assert!(
            main.contains("autostart::enable_once()"),
            "startup never turns on Start with Windows, so the Notch does not start at login"
        );
    }

    /// A failed registration must not count as initialized: no marker, so the next launch tries again.
    #[test]
    fn a_failed_registration_leaves_no_marker_and_is_tried_again_next_launch() {
        let folder = folder("failed");
        let calls = Cell::new(0);
        for _ in 0..3 {
            super::enable_once_in(&folder, || {
                calls.set(calls.get() + 1);
                Err("Windows did not accept the startup entry.".to_owned())
            });
        }
        assert!(!folder.join("autostart-initialized").exists(), "the marker was written although Start with Windows failed");
        assert_eq!(calls.get(), 3, "each launch tries the registration once, and only once");
        let _ = std::fs::remove_dir_all(&folder);
    }

    /// Read-only app data: the marker can never be written, so registering on every launch
    /// would turn Start with Windows back on every time the user turns it off. Skip instead.
    #[test]
    fn read_only_appdata_never_registers_start_with_windows() {
        let folder = folder("readonly");
        // A file where the folder should be: nothing can be written inside it.
        std::fs::write(&folder, b"not a folder").unwrap();
        let calls = Cell::new(0);
        for _ in 0..3 {
            super::enable_once_in(&folder, || {
                calls.set(calls.get() + 1);
                Ok(())
            });
        }
        assert_eq!(calls.get(), 0, "Start with Windows was turned on although the marker cannot be written");
        let _ = std::fs::remove_file(&folder);
    }

    /// Restores write permission on drop, so a failed assertion still lets the temp folder be removed.
    #[cfg(unix)]
    struct WritableOnDrop(std::path::PathBuf);

    #[cfg(unix)]
    impl Drop for WritableOnDrop {
        fn drop(&mut self) {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&self.0, std::fs::Permissions::from_mode(0o755));
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// The app data folder exists but is read-only (chmod 555): the folder can be opened, but no
    /// file can be created in it, so the marker can never be saved. Registering anyway would turn
    /// Start with Windows back on every launch after the user turns it off. Skip instead.
    #[cfg(unix)]
    #[test]
    fn existing_read_only_appdata_folder_never_registers_start_with_windows() {
        use std::os::unix::fs::PermissionsExt;
        let folder = folder("readonly-existing");
        std::fs::create_dir_all(&folder).unwrap();
        let _restore = WritableOnDrop(folder.clone());
        std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o555)).unwrap();
        // Only meaningful when the permission really blocks writes (not running as root).
        if std::fs::write(folder.join("writability-check"), b"").is_ok() {
            panic!(
                "chmod 555 did not make the folder read-only, so this test cannot check the probe"
            );
        }
        let calls = Cell::new(0);
        for _ in 0..3 {
            super::enable_once_in(&folder, || {
                calls.set(calls.get() + 1);
                Ok(())
            });
        }
        assert_eq!(
            calls.get(),
            0,
            "Start with Windows was turned on although the existing app data folder is read-only"
        );
        assert!(!folder.join("autostart-initialized").exists());
        assert!(
            !folder.join("autostart-initialized.probe").exists(),
            "the probe file was left behind"
        );
    }

    /// The probe must leave no file behind in a writable folder.
    #[test]
    fn the_writability_probe_leaves_no_file_behind() {
        let folder = folder("probe-clean");
        std::fs::create_dir_all(&folder).unwrap();
        assert!(super::can_write_marker(&folder));
        assert!(
            !folder.join("autostart-initialized.probe").exists(),
            "the probe file was left behind"
        );
        let _ = std::fs::remove_dir_all(&folder);
    }
}
