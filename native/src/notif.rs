//! Windows toast notifications mirrored into the Notch: messages from WhatsApp, Outlook,
//! Discord, Telegram and any other app that raises Windows toasts. Ported from the Tauri
//! client (`src-tauri/src/notifications.rs`); instead of frontend events the listener
//! thread publishes into a static the island's tick reads.
//!
//! The data only exists on Windows — `UserNotificationListener` needs the user's consent
//! once, and unpackaged apps need an explicit AppUserModelID, which `start` installs before
//! asking. Elsewhere the state stays `unsupported` and the Messages tab says so.

use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

#[derive(Clone, Debug, PartialEq)]
pub struct Notif {
    pub id: u32,
    /// Brand key for the accent colour: whatsapp, telegram, discord, outlook, or other.
    pub app: String,
    /// The sender's AppUserModelId; opening the source app goes through it.
    pub app_id: String,
    pub app_name: String,
    pub title: String,
    pub body: String,
    /// Unix milliseconds.
    pub at: i64,
}

struct State {
    access: String,
    items: Vec<Notif>,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);
static SERIAL: AtomicU64 = AtomicU64::new(0);

/// Bumped on every change so the island's tick knows to repaint.
pub fn serial() -> u64 {
    SERIAL.load(Ordering::Relaxed)
}

pub fn access() -> String {
    STATE
        .lock()
        .ok()
        .and_then(|state| state.as_ref().map(|state| state.access.clone()))
        .unwrap_or_else(|| "unsupported".to_owned())
}

pub fn items() -> Vec<Notif> {
    STATE
        .lock()
        .ok()
        .and_then(|state| state.as_ref().map(|state| state.items.clone()))
        .unwrap_or_default()
}

fn publish(write: impl FnOnce(&mut State)) {
    if let Ok(mut state) = STATE.lock() {
        if let Some(state) = state.as_mut() {
            write(state);
            SERIAL.fetch_add(1, Ordering::Relaxed);
            crate::pages::wake_windows();
        }
    }
}

fn set_access(access: &str) {
    if let Ok(mut state) = STATE.lock() {
        let state = state.get_or_insert_with(|| State {
            access: "unsupported".to_owned(),
            items: Vec::new(),
        });
        if state.access != access {
            state.access = access.to_owned();
            SERIAL.fetch_add(1, Ordering::Relaxed);
            crate::pages::wake_windows();
        }
    }
}

fn upsert(item: Notif) {
    publish(|state| {
        match state.items.iter().position(|old| old.id == item.id) {
            Some(at) => state.items[at] = item,
            None => state.items.insert(0, item),
        }
        state.items.sort_by_key(|item| -item.at);
        state.items.truncate(50);
    });
}

fn remove(id: u32) {
    publish(|state| state.items.retain(|item| item.id != id));
}

pub fn start() {
    #[cfg(windows)]
    std::thread::Builder::new()
        .name("notif-listener".into())
        .spawn(win::run)
        .ok();
    #[cfg(not(windows))]
    set_access("unsupported");
}

/// Removes the toast from Windows itself; the listener's Removed event updates the list.
pub fn dismiss(id: u32) {
    #[cfg(windows)]
    std::thread::spawn(move || {
        use windows::UI::Notifications::Management::UserNotificationListener;
        if let Ok(listener) = UserNotificationListener::Current() {
            listener.RemoveNotification(id).ok();
        }
    });
    #[cfg(not(windows))]
    let _ = id;
}

/// Opens the app a notification came from, by its AppUserModelId.
pub fn open_app(app_id: String) {
    #[cfg(windows)]
    std::thread::spawn(move || win::activate_app(&app_id));
    #[cfg(not(windows))]
    let _ = app_id;
}

/// Windows manages the listener consent in its own Settings; this takes the user there.
pub fn open_settings() {
    std::thread::spawn(|| {
        std::process::Command::new(if cfg!(windows) { "explorer.exe" } else { "true" })
            .arg("ms-settings:notifications")
            .spawn()
            .ok();
    });
}

#[cfg(windows)]
mod win {
    use super::{Notif, remove, set_access, upsert};
    use std::collections::HashSet;
    use std::sync::mpsc;
    use std::time::Duration;
    use windows::Foundation::TypedEventHandler;
    use windows::UI::Notifications::Management::{
        UserNotificationListener, UserNotificationListenerAccessStatus,
    };
    use windows::UI::Notifications::{
        KnownNotificationBindings, NotificationKinds, UserNotification,
        UserNotificationChangedEventArgs, UserNotificationChangedKind,
    };

    enum Msg {
        Added(u32),
        Removed(u32),
    }

    fn access(listener: &UserNotificationListener) -> &'static str {
        match listener.RequestAccessAsync().and_then(|op| op.get()) {
            Ok(UserNotificationListenerAccessStatus::Allowed) => "allowed",
            _ => "denied",
        }
    }

    fn app_key(app_id: &str, name: &str) -> &'static str {
        let hay = format!("{app_id} {name}").to_lowercase();
        if hay.contains("whatsapp") {
            "whatsapp"
        } else if hay.contains("telegram") {
            "telegram"
        } else if hay.contains("discord") {
            "discord"
        } else if hay.contains("outlook") {
            "outlook"
        } else {
            "other"
        }
    }

    fn unix_ms(created: windows::Foundation::DateTime) -> i64 {
        // DateTime counts 100ns since 1601; shift it to the Unix epoch.
        (created.UniversalTime - 116_444_736_000_000_000) / 10_000
    }

    fn now_ms() -> i64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0)
    }

    fn payload(listener: &UserNotificationListener, id: u32) -> Option<Notif> {
        let notif = listener.GetNotification(id).ok()?;
        let info = notif.AppInfo().ok();
        let app_id = info
            .as_ref()
            .and_then(|i| i.AppUserModelId().ok())
            .map(|h| h.to_string())
            .unwrap_or_default();
        let app_name = info
            .as_ref()
            .and_then(|i| i.DisplayInfo().ok())
            .and_then(|d| d.DisplayName().ok())
            .map(|h| h.to_string())
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| app_id.clone());
        let texts = notif
            .Notification()
            .ok()?
            .Visual()
            .ok()?
            .GetBinding(&KnownNotificationBindings::ToastGeneric().ok()?)
            .ok()?
            .GetTextElements()
            .ok()?;
        let parts: Vec<String> = texts
            .into_iter()
            .filter_map(|text| text.Text().ok().map(|h| h.to_string()))
            .filter(|text| !text.is_empty())
            .collect();
        let title = parts.first().cloned().unwrap_or_else(|| app_name.clone());
        let body = parts.get(1..).map(|rest| rest.join(" ")).unwrap_or_default();
        let at = notif.CreationTime().map(unix_ms).unwrap_or_else(|_| now_ms());
        Some(Notif {
            id,
            app: app_key(&app_id, &app_name).to_string(),
            app_id,
            app_name,
            title,
            body,
            at,
        })
    }

    fn all_toast(listener: &UserNotificationListener) -> Vec<UserNotification> {
        listener
            .GetNotificationsAsync(NotificationKinds::Toast)
            .and_then(|op| op.get())
            .map(|items| items.into_iter().collect())
            .unwrap_or_default()
    }

    /// Toasts already present when Vestra starts join the list without any ceremony.
    fn seed(listener: &UserNotificationListener) -> HashSet<u32> {
        let mut known = HashSet::new();
        for notif in all_toast(listener) {
            let Ok(id) = notif.Id() else { continue };
            known.insert(id);
            if let Some(item) = payload(listener, id) {
                upsert(item);
            }
        }
        known
    }

    /// Periodic reconciliation: events can be missed when many notifications come and go
    /// at once, so the id list is re-aligned every minute.
    fn sync(listener: &UserNotificationListener, known: &mut HashSet<u32>) {
        let current: HashSet<u32> = all_toast(listener)
            .iter()
            .filter_map(|notif| notif.Id().ok())
            .collect();
        for id in known.difference(&current).copied().collect::<Vec<_>>() {
            known.remove(&id);
            remove(id);
        }
        for id in current.difference(known).copied().collect::<Vec<_>>() {
            known.insert(id);
            if let Some(item) = payload(listener, id) {
                upsert(item);
            }
        }
    }

    pub fn activate_app(app_id: &str) {
        use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance};
        use windows::Win32::UI::Shell::{
            ACTIVATEOPTIONS, ApplicationActivationManager, IApplicationActivationManager,
        };
        use windows::core::HSTRING;

        let aumid = HSTRING::from(app_id);
        // The official route for packaged apps (WhatsApp, Telegram and most toast senders);
        // falling back to the generic shell launcher when it declines.
        let activated = (|| -> Result<(), String> {
            let manager: IApplicationActivationManager = unsafe {
                CoCreateInstance(&ApplicationActivationManager, None, CLSCTX_ALL)
                    .map_err(|error| error.to_string())?
            };
            unsafe {
                manager
                    .ActivateApplication(&aumid, &HSTRING::default(), ACTIVATEOPTIONS(0))
                    .map(|_| ())
                    .map_err(|error| error.to_string())
            }
        })();
        if activated.is_ok() {
            return;
        }
        std::process::Command::new("explorer.exe")
            .arg(format!("shell:appsFolder\\{aumid}"))
            .spawn()
            .ok();
    }

    pub fn run() {
        // Unpackaged apps must wear an explicit AppUserModelID before asking for access.
        unsafe {
            let _ = windows::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID(
                windows::core::w!("Vestra.Notch"),
            );
        }
        let Ok(listener) = UserNotificationListener::Current() else {
            set_access("unsupported");
            return;
        };
        let mut status = access(&listener);
        set_access(status);
        // Denied: wait for the user to allow it from Windows Settings, then carry on.
        while status != "allowed" {
            std::thread::sleep(Duration::from_secs(30));
            let next = access(&listener);
            if next != status {
                status = next;
                set_access(status);
            }
        }

        let (tx, rx) = mpsc::channel::<Msg>();
        let handler = TypedEventHandler::<UserNotificationListener, UserNotificationChangedEventArgs>::new(
            move |_sender, args| {
                if let Some(args) = args.as_ref() {
                    let id = args.UserNotificationId().unwrap_or(0);
                    match args.ChangeKind() {
                        Ok(UserNotificationChangedKind::Added) => {
                            tx.send(Msg::Added(id)).ok();
                        }
                        Ok(UserNotificationChangedKind::Removed) => {
                            tx.send(Msg::Removed(id)).ok();
                        }
                        _ => {}
                    }
                }
                Ok(())
            },
        );
        // The token has to outlive the loop: dropping the registration drops the handler.
        let _token = listener.NotificationChanged(&handler);

        let mut known = seed(&listener);
        loop {
            match rx.recv_timeout(Duration::from_secs(60)) {
                Ok(Msg::Added(id)) => {
                    if let Some(item) = payload(&listener, id) {
                        known.insert(id);
                        upsert(item);
                    }
                }
                Ok(Msg::Removed(id)) => {
                    if known.remove(&id) {
                        remove(id);
                    }
                }
                Err(mpsc::RecvTimeoutError::Timeout) => sync(&listener, &mut known),
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
        }
    }
}
