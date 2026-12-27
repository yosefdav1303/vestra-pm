//! "Start with Windows": Vestra runs at sign-in and shows only the Notch. It is an entry
//! in the user's own Run key, so no admin rights are needed.

/// The argument the startup entry passes; the main window stays closed.
pub const FLAG: &str = "--autostart";

#[cfg(windows)]
mod platform {
    use std::os::windows::process::CommandExt;
    use std::process::Command;

    const RUN_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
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

    /// Whether the entry is there and starts this copy of Vestra, not one that was moved.
    pub fn enabled() -> bool {
        let Ok(output) = Command::new("reg")
            .args(["query", RUN_KEY, "/v", VALUE])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
        else {
            return false;
        };
        output.status.success()
            && std::env::current_exe().is_ok_and(|exe| {
                super::starts(
                    &String::from_utf8_lossy(&output.stdout),
                    &exe.display().to_string(),
                )
            })
    }

    pub fn set(enabled: bool) -> Result<(), String> {
        if !enabled {
            // An entry that is not there is not a failure.
            let _ = reg(&["delete", RUN_KEY, "/v", VALUE, "/f"])?;
            return Ok(());
        }
        let exe = std::env::current_exe().map_err(|error| error.to_string())?;
        let command = format!("\"{}\" {}", exe.display(), super::FLAG);
        if reg(&[
            "add", RUN_KEY, "/v", VALUE, "/t", "REG_SZ", "/d", &command, "/f",
        ])? {
            Ok(())
        } else {
            Err("Windows did not accept the startup entry.".to_owned())
        }
    }
}

#[cfg(not(windows))]
mod platform {
    pub fn enabled() -> bool {
        false
    }

    pub fn set(_: bool) -> Result<(), String> {
        Err("Start with Windows is only available on Windows.".to_owned())
    }
}

pub use platform::{enabled, set};

pub fn supported() -> bool {
    cfg!(windows)
}

pub fn launched_at_login() -> bool {
    std::env::args().any(|arg| arg == FLAG)
}

/// Turns "Start with Windows" on once, the first time Vestra runs, so the Notch
/// appears at sign-in. After that the choice in Settings stays. The marker is the
/// one the Tauri app wrote, in the same app data folder.
pub fn enable_once() {
    if cfg!(debug_assertions) || !cfg!(windows) || cfg!(feature = "dev-install") {
        return;
    }
    let Some(folder) = crate::store::app_data_dir() else {
        return;
    };
    enable_once_in(&folder, || set(true));
}

/// Whether the entry that `reg query` printed starts `exe`. `reg` prints in the console's own
/// code page, so a path with other letters than ASCII cannot be compared and counts as ours.
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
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
