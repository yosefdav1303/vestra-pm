//! Notifikasi toast Windows dimirror ke Notch: pesan dari WhatsApp, Outlook,
//! Discord, Telegram, dan aplikasi lain yang memakai toast Windows.
//!
//! Datanya dibaca lewat `UserNotificationListener` (WinRT). Di Windows listener
//! butuh persetujuan pengguna sekali; aplikasi unpackaged perlu AppUserModelID
//! eksplisit, jadi `run` memasangnya sebelum meminta akses.

use serde::Serialize;

#[derive(Clone, Debug, Serialize)]
pub struct NotifPayload {
    pub id: u32,
    /// Kunci aplikasi untuk ikon/warna: whatsapp, telegram, discord, outlook,
    /// atau "other".
    pub app: String,
    /// AppUserModelId pengirim; dipakai untuk membuka aplikasinya.
    pub app_id: String,
    pub app_name: String,
    pub title: String,
    pub body: String,
    /// Unix milliseconds.
    pub at: i64,
    /// `false` untuk notifikasi yang sudah ada saat listener mulai: masuk
    /// daftar tanpa banner dan tanpa menambah angka unread.
    pub fresh: bool,
}

pub const NOTIF_EVENT: &str = "vestra:notif";
pub const NOTIF_REMOVED_EVENT: &str = "vestra:notif-removed";
pub const NOTIF_ACCESS_EVENT: &str = "vestra:notif-access";

#[tauri::command]
pub async fn notification_access() -> String {
    tauri::async_runtime::spawn_blocking(access_status)
        .await
        .unwrap_or_else(|_| "denied".to_string())
}

/// Membuka aplikasi sumber notifikasi dari AUMID-nya.
#[tauri::command]
pub async fn open_notification_app(app_id: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || activate_app(&app_id))
        .await
        .unwrap_or_else(|e| Err(e.to_string()))
}

/// Windows mengelola persetujuan listener dari Settings-nya sendiri; dari sini
/// pengguna bisa mengizinkan Vestra membaca notifikasi.
#[tauri::command]
pub async fn open_notification_settings() -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(open_settings_uri)
        .await
        .unwrap_or_else(|e| Err(e.to_string()))
}

#[tauri::command]
pub async fn dismiss_notification(id: u32) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || remove_notification(id))
        .await
        .unwrap_or_else(|e| Err(e.to_string()))
}

/// Snapshot toast yang sedang ada: renderer baru pasang bisa mengejar event
/// `vestra:notif` yang terlewat sebelum listener-nya siap. Semua `fresh=false`.
#[tauri::command]
pub async fn snapshot_notifications() -> Result<Vec<NotifPayload>, String> {
    tauri::async_runtime::spawn_blocking(snapshot)
        .await
        .unwrap_or_else(|e| Err(e.to_string()))
}

pub fn watch<R: tauri::Runtime>(app: tauri::AppHandle<R>) {
    #[cfg(windows)]
    std::thread::spawn(move || win::run(app));
    #[cfg(not(windows))]
    {
        use tauri::Emitter;
        let _ = app.emit(NOTIF_ACCESS_EVENT, "unsupported");
    }
}

#[cfg(windows)]
fn access_status() -> String {
    use windows::UI::Notifications::Management::UserNotificationListener;
    let Ok(listener) = UserNotificationListener::Current() else {
        return "unsupported".to_string();
    };
    match listener.RequestAccessAsync().and_then(|op| op.get()) {
        Ok(windows::UI::Notifications::Management::UserNotificationListenerAccessStatus::Allowed) => {
            "allowed".to_string()
        }
        Ok(_) => "denied".to_string(),
        Err(_) => "denied".to_string(),
    }
}

#[cfg(not(windows))]
fn access_status() -> String {
    "unsupported".to_string()
}

#[cfg(windows)]
fn activate_app(app_id: &str) -> Result<(), String> {
    use windows::core::HSTRING;
    use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_ALL};
    use windows::Win32::UI::Shell::{
        ApplicationActivationManager, IApplicationActivationManager, ACTIVATEOPTIONS,
    };

    let aumid = HSTRING::from(app_id);
    // Cara resmi untuk packaged app (WhatsApp, Telegram, dan sebagian besar
    // pengirim toast). Gagal → coba launcher shell generik.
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
        return activated;
    }
    std::process::Command::new("explorer.exe")
        .arg(format!("shell:appsFolder\\{aumid}"))
        .spawn()
        .map(|_| ())
        .map_err(|error| error.to_string())
}

#[cfg(not(windows))]
fn activate_app(_app_id: &str) -> Result<(), String> {
    Err("Hanya didukung di Windows".to_string())
}

#[cfg(windows)]
fn open_settings_uri() -> Result<(), String> {
    std::process::Command::new("explorer.exe")
        .arg("ms-settings:notifications")
        .spawn()
        .map(|_| ())
        .map_err(|error| error.to_string())
}

#[cfg(not(windows))]
fn open_settings_uri() -> Result<(), String> {
    Err("Hanya didukung di Windows".to_string())
}

#[cfg(windows)]
fn remove_notification(id: u32) -> Result<(), String> {
    use windows::UI::Notifications::Management::UserNotificationListener;
    let listener = UserNotificationListener::Current().map_err(|error| error.to_string())?;
    listener
        .RemoveNotification(id)
        .map_err(|error| error.to_string())
}

#[cfg(not(windows))]
fn remove_notification(_id: u32) -> Result<(), String> {
    Err("Hanya didukung di Windows".to_string())
}

#[cfg(windows)]
fn snapshot() -> Result<Vec<NotifPayload>, String> {
    use windows::UI::Notifications::Management::UserNotificationListener;
    let listener = UserNotificationListener::Current().map_err(|e| e.to_string())?;
    Ok(win::snapshot(&listener))
}

#[cfg(not(windows))]
fn snapshot() -> Result<Vec<NotifPayload>, String> {
    Err("Hanya didukung di Windows".to_string())
}

#[cfg(windows)]
mod win {
    use super::{NotifPayload, NOTIF_ACCESS_EVENT, NOTIF_EVENT, NOTIF_REMOVED_EVENT};
    use std::collections::HashSet;
    use std::sync::mpsc;
    use std::time::{Duration, Instant};
    use tauri::{Emitter, Runtime};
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
        // DateTime menghitung 100ns sejak 1601; geser ke epoch Unix.
        (created.UniversalTime - 116_444_736_000_000_000) / 10_000
    }

    fn now_ms() -> i64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0)
    }

    fn payload(listener: &UserNotificationListener, id: u32, fresh: bool) -> Option<NotifPayload> {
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
        Some(NotifPayload {
            id,
            app: app_key(&app_id, &app_name).to_string(),
            app_id,
            app_name,
            title,
            body,
            at,
            fresh,
        })
    }

    fn all_toast(listener: &UserNotificationListener) -> Vec<UserNotification> {
        listener
            .GetNotificationsAsync(NotificationKinds::Toast)
            .and_then(|op| op.get())
            .map(|items| items.into_iter().collect())
            .unwrap_or_default()
    }

    /// Snapshot seluruh toast saat ini (fresh=false) untuk command dan seed.
    pub fn snapshot(listener: &UserNotificationListener) -> Vec<NotifPayload> {
        all_toast(listener)
            .iter()
            .filter_map(|notif| notif.Id().ok())
            .filter_map(|id| payload(listener, id, false))
            .collect()
    }

    /// Notifikasi yang sudah ada saat Vestra mulai: masuk daftar tanpa banner.
    fn seed<R: Runtime>(listener: &UserNotificationListener, app: &tauri::AppHandle<R>) -> HashSet<u32> {
        let mut known = HashSet::new();
        for notif in all_toast(listener) {
            let Ok(id) = notif.Id() else { continue };
            known.insert(id);
            if let Some(item) = payload(listener, id, false) {
                let _ = app.emit(NOTIF_EVENT, item);
            }
        }
        known
    }

    /// Reconciliasi berkala: event bisa terlewat kalau banyak notifikasi
    /// datang/pergi sekaligus, jadi daftar id diselaraskan tiap menit.
    fn sync<R: Runtime>(
        listener: &UserNotificationListener,
        app: &tauri::AppHandle<R>,
        known: &mut HashSet<u32>,
    ) {
        let current: HashSet<u32> = all_toast(listener)
            .iter()
            .filter_map(|notif| notif.Id().ok())
            .collect();
        for id in known.difference(&current).copied().collect::<Vec<_>>() {
            known.remove(&id);
            let _ = app.emit(NOTIF_REMOVED_EVENT, serde_json::json!({ "id": id }));
        }
        for id in current.difference(known).copied().collect::<Vec<_>>() {
            known.insert(id);
            if let Some(item) = payload(listener, id, false) {
                let _ = app.emit(NOTIF_EVENT, item);
            }
        }
    }

    pub fn run<R: Runtime>(app: tauri::AppHandle<R>) {
        // Aplikasi unpackaged wajib punya AUMID eksplisit sebelum minta akses.
        unsafe {
            let _ = windows::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID(
                windows::core::w!("Vestra.Notch"),
            );
        }
        let Ok(listener) = UserNotificationListener::Current() else {
            let _ = app.emit(NOTIF_ACCESS_EVENT, "unsupported");
            return;
        };
        let mut status = access(&listener);
        let _ = app.emit(NOTIF_ACCESS_EVENT, status);
        // Ditolak: tunggu pengguna mengizinkan dari Settings Windows, lalu lanjut.
        while status != "allowed" {
            std::thread::sleep(Duration::from_secs(30));
            let next = access(&listener);
            if next != status {
                status = next;
                let _ = app.emit(NOTIF_ACCESS_EVENT, status);
            }
        }

        let (tx, rx) = mpsc::channel::<Msg>();
        let handler = TypedEventHandler::<UserNotificationListener, UserNotificationChangedEventArgs>::new(
            move |_sender, args| {
                if let Some(args) = args.as_ref() {
                    let id = args.UserNotificationId().unwrap_or(0);
                    match args.ChangeKind() {
                        Ok(UserNotificationChangedKind::Added) => {
                            let _ = tx.send(Msg::Added(id));
                        }
                        Ok(UserNotificationChangedKind::Removed) => {
                            let _ = tx.send(Msg::Removed(id));
                        }
                        _ => {}
                    }
                }
                Ok(())
            },
        );
        // Token ditahan di variabel: handler berhenti kalau registrasinya
        // dilepas, jadi harus hidup selama loop.
        let _token = listener.NotificationChanged(&handler);

        let mut known = seed(&listener, &app);
        let mut last_sync = Instant::now();
        loop {
            match rx.recv_timeout(Duration::from_secs(60)) {
                Ok(Msg::Added(id)) => {
                    if let Some(item) = payload(&listener, id, true) {
                        known.insert(id);
                        let _ = app.emit(NOTIF_EVENT, item);
                    }
                }
                Ok(Msg::Removed(id)) => {
                    if known.remove(&id) {
                        let _ = app.emit(NOTIF_REMOVED_EVENT, serde_json::json!({ "id": id }));
                    }
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    sync(&listener, &app, &mut known);
                    last_sync = Instant::now();
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
            let _ = last_sync;
        }
    }
}
