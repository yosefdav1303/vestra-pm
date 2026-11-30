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
    let charging = ok && (raw.BatteryFlag & 0x08) != 0 || (raw.BatteryFlag & 0x80) != 0;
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
pub fn system_status() -> Result<SystemStatus, String> {
    Ok(read_windows_status())
}
