//! "Start with Windows": Vestra jalan saat login dan hanya menampilkan Notch.
//! Didaftarkan di kunci Run milik pengguna, tanpa hak admin.

use serde::Serialize;
use tauri::{AppHandle, Manager, Runtime};

/// Argumen yang dipasang di entri autostart; jendela utama tetap tersembunyi.
pub const FLAG: &str = "--autostart";

#[derive(Debug, Serialize)]
pub struct Autostart {
    pub supported: bool,
    pub enabled: bool,
}

#[cfg(windows)]
mod platform {
    use std::os::windows::process::CommandExt;
    use std::process::Command;

    const RUN_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
    const VALUE: &str = "Vestra";
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    fn reg(args: &[&str]) -> Result<bool, String> {
        Command::new("reg")
            .args(args)
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map(|output| output.status.success())
            .map_err(|error| error.to_string())
    }

    pub fn enabled() -> bool {
        reg(&["query", RUN_KEY, "/v", VALUE]).unwrap_or(false)
    }

    pub fn set(enabled: bool) -> Result<(), String> {
        if !enabled {
            // Entri yang memang tidak ada bukan kegagalan.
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
            Err("Windows did not accept the startup entry.".to_string())
        }
    }
}

#[cfg(not(windows))]
mod platform {
    pub fn enabled() -> bool {
        false
    }

    pub fn set(_enabled: bool) -> Result<(), String> {
        Err("Start with Windows is only available on Windows.".to_string())
    }
}

#[tauri::command]
pub fn get_autostart() -> Autostart {
    Autostart {
        supported: cfg!(windows),
        enabled: platform::enabled(),
    }
}

#[tauri::command]
pub fn set_autostart(enabled: bool) -> Result<Autostart, String> {
    platform::set(enabled)?;
    Ok(get_autostart())
}

/// Dinyalakan sekali pada pemasangan baru; setelah itu pilihan pengguna di
/// Settings yang berlaku.
pub fn enable_once<R: Runtime>(app: &AppHandle<R>) {
    if cfg!(debug_assertions) || !cfg!(windows) {
        return;
    }
    let Ok(folder) = app.path().app_data_dir() else {
        return;
    };
    let marker = folder.join("autostart-initialized");
    if marker.exists() {
        return;
    }
    if std::fs::create_dir_all(&folder).is_ok() && std::fs::write(&marker, b"1").is_ok() {
        let _ = platform::set(true);
    }
}

pub fn launched_at_login() -> bool {
    std::env::args().any(|arg| arg == FLAG)
}
