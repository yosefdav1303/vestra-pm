//! Status perangkat Windows untuk notch: baterai, listrik, dan audio.
//!
//! Semua data diambil lokal dari API Windows, tanpa layanan pihak ketiga.

use serde::Serialize;

#[derive(Debug, Serialize)]
pub struct SystemStatus {
    /// Persentase baterai 0-100, `None` kalau mesin tidak punya baterai.
    pub battery_percent: Option<u8>,
    /// Sedang mengisi baterai.
    pub charging: bool,
    /// Tersambung ke listrik (charger).
    pub on_ac: bool,
    /// Ada perangkat keluaran audio (speaker/headset) yang aktif.
    pub has_audio_output: bool,
    /// Nama perangkat audio aktif, kalau bisa dibaca.
    pub audio_device: Option<String>,
}

#[cfg(windows)]
fn read_windows_status() -> SystemStatus {
    use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};

    let mut raw = SYSTEM_POWER_STATUS::default();
    // SAFETY: `raw` adalah struct POD dengan ukuran yang tepat untuk API ini.
    let ok = unsafe { GetSystemPowerStatus(&mut raw) }.is_ok();

    let on_ac = ok && raw.ACLineStatus == 1;
    let charging = ok && (raw.BatteryFlag & 0x08) != 0 && (raw.BatteryFlag & 0x80) == 0;
    let battery_percent = if ok && raw.BatteryLifePercent != 255 {
        Some(raw.BatteryLifePercent)
    } else {
        None
    };

    let audio_device = default_audio_device();

    SystemStatus {
        battery_percent,
        charging,
        on_ac,
        has_audio_output: audio_device.is_some(),
        audio_device: audio_device.filter(|name| !name.is_empty()),
    }
}

#[cfg(windows)]
fn default_audio_device() -> Option<String> {
    use windows::Devices::Enumeration::DeviceInformation;
    use windows::Media::Devices::{AudioDeviceRole, MediaDevice};

    let id = MediaDevice::GetDefaultAudioRenderId(AudioDeviceRole::Default).ok()?;
    if id.is_empty() {
        return None;
    }
    // ID mentah (\\?\SWD#MMDEVAPI#…) bukan untuk ditampilkan; ambil nama
    // perangkatnya. Kalau gagal, string kosong berarti "aktif, tanpa nama".
    let name = DeviceInformation::CreateFromIdAsync(&id)
        .and_then(|operation| operation.get())
        .and_then(|device| device.Name())
        .map(|name| name.to_string())
        .unwrap_or_default();
    Some(name.trim().to_string())
}

#[cfg(not(windows))]
fn read_windows_status() -> SystemStatus {
    SystemStatus {
        battery_percent: None,
        charging: false,
        on_ac: false,
        has_audio_output: false,
        audio_device: None,
    }
}

#[tauri::command]
pub async fn system_status() -> Result<SystemStatus, String> {
    // WinRT `operation.get()` menunggu apartment Windows. Command Tauri sync
    // berjalan di thread runtime utama; memindahkannya ke worker mencegah
    // seluruh backend ikut membeku saat Windows lambat menjawab.
    tauri::async_runtime::spawn_blocking(read_windows_status)
        .await
        .map_err(|error| error.to_string())
}

/* ------------------------------------------------- volume dan kecerahan */

/// Volume dan kecerahan layar saat ini, dalam persen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct Levels {
    volume: Option<u8>,
    muted: bool,
    brightness: Option<u8>,
}

#[derive(Debug, Clone, Serialize)]
struct LevelChange {
    /// "volume" atau "brightness".
    kind: &'static str,
    value: u8,
    muted: bool,
}

/// Perubahan yang perlu diumumkan ke Notch di antara dua pembacaan.
fn level_changes(before: Levels, after: Levels) -> Vec<LevelChange> {
    let mut changes = Vec::new();
    if let Some(value) = after.volume {
        if before.volume.is_some() && (before.volume != after.volume || before.muted != after.muted)
        {
            changes.push(LevelChange {
                kind: "volume",
                value,
                muted: after.muted,
            });
        }
    }
    if let Some(value) = after.brightness {
        if before.brightness.is_some() && before.brightness != after.brightness {
            changes.push(LevelChange {
                kind: "brightness",
                value,
                muted: false,
            });
        }
    }
    changes
}

#[cfg(windows)]
mod levels {
    use super::Levels;
    use serde::Deserialize;
    use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
    use windows::Win32::Media::Audio::{
        eMultimedia, eRender, IMMDeviceEnumerator, MMDeviceEnumerator,
    };
    use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_ALL};

    #[derive(Deserialize)]
    #[serde(rename_all = "PascalCase")]
    struct Brightness {
        current_brightness: u8,
    }

    pub struct Reader {
        // Koneksi WMI juga menginisialisasi COM untuk thread ini.
        wmi: Option<wmi::WMIConnection>,
    }

    impl Reader {
        pub fn new() -> Self {
            Self {
                wmi: wmi::WMIConnection::with_namespace_path("ROOT\\WMI").ok(),
            }
        }

        fn volume(&self) -> Option<(u8, bool)> {
            // SAFETY: COM sudah diinisialisasi di thread ini; semua antarmuka
            // dilepas otomatis saat keluar dari cakupan.
            unsafe {
                let enumerator: IMMDeviceEnumerator =
                    CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
                let device = enumerator
                    .GetDefaultAudioEndpoint(eRender, eMultimedia)
                    .ok()?;
                let endpoint: IAudioEndpointVolume = device.Activate(CLSCTX_ALL, None).ok()?;
                let scalar = endpoint.GetMasterVolumeLevelScalar().ok()?;
                let muted = endpoint
                    .GetMute()
                    .map(|flag| flag.as_bool())
                    .unwrap_or(false);
                Some(((scalar * 100.0).round().clamp(0.0, 100.0) as u8, muted))
            }
        }

        // Hanya layar bawaan laptop yang melaporkan kecerahan lewat WMI.
        fn brightness(&self) -> Option<u8> {
            let rows: Vec<Brightness> = self
                .wmi
                .as_ref()?
                .raw_query("SELECT CurrentBrightness FROM WmiMonitorBrightness")
                .ok()?;
            rows.first().map(|row| row.current_brightness.min(100))
        }

        pub fn read(&self) -> Levels {
            let volume = self.volume();
            Levels {
                volume: volume.map(|(value, _)| value),
                muted: volume.map(|(_, muted)| muted).unwrap_or(false),
                brightness: self.brightness(),
            }
        }
    }
}

#[cfg(not(windows))]
mod levels {
    use super::Levels;

    pub struct Reader {
        file: Option<String>,
    }

    impl Reader {
        pub fn new() -> Self {
            Self {
                file: std::env::var("VESTRA_LEVELS_FILE").ok(),
            }
        }

        /// Di luar Windows tidak ada pembacaan sungguhan; untuk pengujian,
        /// berkas berisi "volume muted brightness" (mis. `40 0 70`) dibaca.
        pub fn read(&self) -> Levels {
            let text = self
                .file
                .as_ref()
                .and_then(|path| std::fs::read_to_string(path).ok())
                .unwrap_or_default();
            let mut parts = text.split_whitespace();
            let mut number = || parts.next().and_then(|part| part.parse::<u8>().ok());
            let volume = number();
            let muted = number().unwrap_or(0) != 0;
            let brightness = number();
            Levels {
                volume: volume.map(|value| value.min(100)),
                muted,
                brightness: brightness.map(|value| value.min(100)),
            }
        }
    }
}

pub const LEVEL_EVENT: &str = "vestra:system-level";

/// Memantau volume dan kecerahan di thread latar dan mengabari Notch setiap
/// kali nilainya berubah.
pub fn watch_levels<R: tauri::Runtime>(app: tauri::AppHandle<R>) {
    use tauri::Emitter;
    std::thread::spawn(move || {
        let reader = levels::Reader::new();
        let mut last = reader.read();
        loop {
            std::thread::sleep(std::time::Duration::from_millis(250));
            let now = reader.read();
            for change in level_changes(last, now) {
                let _ = app.emit(LEVEL_EVENT, change);
            }
            last = now;
        }
    });
}

#[cfg(test)]
mod level_tests {
    use super::{level_changes, Levels};

    fn levels(volume: Option<u8>, muted: bool, brightness: Option<u8>) -> Levels {
        Levels {
            volume,
            muted,
            brightness,
        }
    }

    #[test]
    fn reports_only_what_changed() {
        let before = levels(Some(40), false, Some(70));
        assert!(level_changes(before, before).is_empty());

        let louder = level_changes(before, levels(Some(46), false, Some(70)));
        assert_eq!(louder.len(), 1);
        assert_eq!((louder[0].kind, louder[0].value), ("volume", 46));

        let muted = level_changes(before, levels(Some(40), true, Some(70)));
        assert!(muted[0].muted);

        let dimmer = level_changes(before, levels(Some(40), false, Some(55)));
        assert_eq!((dimmer[0].kind, dimmer[0].value), ("brightness", 55));
    }

    #[test]
    fn first_reading_is_not_a_change() {
        let none = levels(None, false, None);
        assert!(level_changes(none, levels(Some(40), false, Some(70))).is_empty());
    }
}
