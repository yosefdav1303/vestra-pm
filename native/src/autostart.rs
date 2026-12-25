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

    pub fn enabled() -> bool {
        reg(&["query", RUN_KEY, "/v", VALUE]).unwrap_or(false)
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
