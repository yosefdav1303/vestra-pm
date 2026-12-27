//! "Start with Windows": Vestra runs at sign-in and shows only the Notch. It is an entry
//! in the user's own Run key, so no admin rights are needed. The Store (MSIX) build uses the
//! package's startup task instead, because a packaged app cannot rely on the Run key.

/// The argument the startup entry passes; the main window stays closed.
pub const FLAG: &str = "--autostart";

#[cfg(all(windows, not(feature = "store")))]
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
}

pub use platform::{enabled, launched_at_login, set};

pub fn supported() -> bool {
    cfg!(windows)
}
