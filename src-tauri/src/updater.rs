//! Pembaruan aplikasi dari GitHub Releases.
//!
//! Installer diunduh lewat HTTPS dari rilis terbaru repo, lalu SHA-256-nya
//! dicocokkan dengan digest yang dicatat GitHub untuk aset itu sebelum
//! dijalankan.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Runtime};

const RELEASES_API: &str = "https://api.github.com/repos/yosefdav1303/vestra-pm/releases/latest";
const DOWNLOAD_PREFIX: &str = "https://github.com/yosefdav1303/vestra-pm/releases/download/";
// Installer harus sama arsitekturnya dengan yang terpasang.
#[cfg(target_arch = "x86")]
const INSTALLER_SUFFIX: &str = "_x86-setup.exe";
#[cfg(not(target_arch = "x86"))]
const INSTALLER_SUFFIX: &str = "_x64-setup.exe";

#[derive(Debug, Deserialize)]
struct ReleaseAsset {
    name: String,
    size: u64,
    browser_download_url: String,
    #[serde(default)]
    digest: Option<String>,
}

#[derive(Debug, Deserialize)]
struct Release {
    tag_name: String,
    html_url: String,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    assets: Vec<ReleaseAsset>,
}

#[derive(Debug, Serialize, PartialEq)]
pub struct UpdateInfo {
    pub current: String,
    pub latest: String,
    pub available: bool,
    /// Bisa dipasang langsung dari aplikasi (Windows dengan installer di rilis).
    pub installable: bool,
    pub notes: String,
    pub page: String,
    pub size: u64,
}

/// "v0.3.10" → [0, 3, 10]. Akhiran seperti "-beta" diabaikan.
pub(crate) fn parse_version(text: &str) -> Option<Vec<u64>> {
    let core = text.trim().trim_start_matches(['v', 'V']);
    let core = core.split(['-', '+']).next()?;
    let parts = core
        .split('.')
        .map(|part| part.parse::<u64>().ok())
        .collect::<Option<Vec<_>>>()?;
    (!parts.is_empty()).then_some(parts)
}

pub(crate) fn is_newer(latest: &str, current: &str) -> bool {
    match (parse_version(latest), parse_version(current)) {
        (Some(mut latest), Some(mut current)) => {
            let length = latest.len().max(current.len());
            latest.resize(length, 0);
            current.resize(length, 0);
            latest > current
        }
        _ => false,
    }
}

fn client(seconds: u64) -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .user_agent(concat!("Vestra/", env!("CARGO_PKG_VERSION")))
        .timeout(std::time::Duration::from_secs(seconds))
        .build()
        .map_err(|error| error.to_string())
}

async fn latest_release() -> Result<Release, String> {
    let response = client(20)?
        .get(RELEASES_API)
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28")
        .send()
        .await
        .map_err(|error| format!("Could not reach GitHub: {error}"))?;
    if matches!(response.status().as_u16(), 403 | 429) {
        return Err("GitHub is limiting requests right now. Try again in an hour.".to_string());
    }
    if !response.status().is_success() {
        return Err(format!(
            "GitHub returned HTTP {}. Try again later.",
            response.status().as_u16()
        ));
    }
    response
        .json::<Release>()
        .await
        .map_err(|error| format!("Could not read the release: {error}"))
}

fn installer(release: &Release) -> Option<&ReleaseAsset> {
    release.assets.iter().find(|asset| {
        asset.name.ends_with(INSTALLER_SUFFIX)
            && asset.browser_download_url.starts_with(DOWNLOAD_PREFIX)
    })
}

/// Installer .exe memasang per pengguna di %LOCALAPPDATA%. Pemasangan MSI
/// (Program Files, semua pengguna) tidak diganti dari sini.
fn per_user_install() -> bool {
    let Some(local) = std::env::var_os("LOCALAPPDATA") else {
        return false;
    };
    std::env::current_exe()
        .map(|exe| exe.starts_with(PathBuf::from(local)))
        .unwrap_or(false)
}

fn describe(release: &Release, current: &str) -> UpdateInfo {
    let asset = installer(release);
    UpdateInfo {
        current: current.to_string(),
        latest: release.tag_name.trim_start_matches(['v', 'V']).to_string(),
        available: is_newer(&release.tag_name, current),
        installable: cfg!(windows) && asset.is_some() && per_user_install(),
        notes: release.body.clone().unwrap_or_default(),
        page: release.html_url.clone(),
        size: asset.map(|asset| asset.size).unwrap_or(0),
    }
}

#[tauri::command]
pub async fn check_update<R: Runtime>(app: AppHandle<R>) -> Result<UpdateInfo, String> {
    let current = app.package_info().version.to_string();
    Ok(describe(&latest_release().await?, &current))
}

/// SHA-256 installer yang lolos verifikasi; dicek lagi sebelum dijalankan.
static VERIFIED: Mutex<Option<String>> = Mutex::new(None);

fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn update_dir() -> PathBuf {
    std::env::temp_dir().join("vestra-update")
}

pub(crate) fn verify_download(bytes: &[u8], size: u64, digest: Option<&str>) -> Result<(), String> {
    if bytes.len() as u64 != size {
        return Err("The download is incomplete. Try again.".to_string());
    }
    let expected = digest
        .and_then(|digest| digest.strip_prefix("sha256:"))
        .ok_or_else(|| "The release has no checksum, so it was not installed.".to_string())?;
    let actual = sha256_hex(bytes);
    if !actual.eq_ignore_ascii_case(expected) {
        return Err("The download does not match the release checksum.".to_string());
    }
    Ok(())
}

static DOWNLOADING: AtomicBool = AtomicBool::new(false);

struct DownloadFlag;
impl Drop for DownloadFlag {
    fn drop(&mut self) {
        DOWNLOADING.store(false, Ordering::SeqCst);
    }
}

/// Mengunduh installer rilis terbaru dan mengembalikan versinya. Aplikasi
/// belum ditutup di sini; `launch_update` yang menjalankannya.
#[tauri::command]
pub async fn download_update<R: Runtime>(app: AppHandle<R>) -> Result<String, String> {
    if DOWNLOADING.swap(true, Ordering::SeqCst) {
        return Err("An update download is already in progress.".to_string());
    }
    let _download_flag = DownloadFlag;
    let current = app.package_info().version.to_string();
    let release = latest_release().await?;
    if !is_newer(&release.tag_name, &current) {
        return Err("Vestra is already up to date.".to_string());
    }
    if !per_user_install() {
        return Err(
            "This install is shared by all users. Update it from the download page.".to_string(),
        );
    }
    let asset =
        installer(&release).ok_or_else(|| "This release has no Windows installer.".to_string())?;
    let bytes = client(600)?
        .get(&asset.browser_download_url)
        .send()
        .await
        .map_err(|error| format!("Download failed: {error}"))?
        .error_for_status()
        .map_err(|error| format!("Download failed: {error}"))?
        .bytes()
        .await
        .map_err(|error| format!("Download failed: {error}"))?;
    verify_download(&bytes, asset.size, asset.digest.as_deref())?;

    let folder = update_dir();
    std::fs::create_dir_all(&folder).map_err(|error| error.to_string())?;
    std::fs::write(folder.join("Vestra-setup.exe"), &bytes).map_err(|error| error.to_string())?;
    *VERIFIED.lock().map_err(|error| error.to_string())? = Some(sha256_hex(&bytes));
    Ok(release.tag_name.trim_start_matches(['v', 'V']).to_string())
}

/// Menjalankan installer yang sudah diunduh lalu menutup aplikasi. Installer
/// memasang di atas versi lama dan membuka Vestra lagi; workspace tidak
/// disentuh.
#[tauri::command]
pub fn launch_update<R: Runtime>(app: AppHandle<R>) -> Result<(), String> {
    let installer = update_dir().join("Vestra-setup.exe");
    let expected = VERIFIED
        .lock()
        .map_err(|error| error.to_string())?
        .clone()
        .ok_or_else(|| "Download the update first.".to_string())?;
    let bytes = std::fs::read(&installer).map_err(|_| "Download the update first.".to_string())?;
    if sha256_hex(&bytes) != expected {
        return Err("The downloaded installer changed. Download it again.".to_string());
    }
    #[cfg(windows)]
    {
        std::process::Command::new(&installer)
            .args(["/P", "/R"])
            .spawn()
            .map_err(|error| error.to_string())?;
        app.exit(0);
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = app;
        Err("In-app updates are only available on Windows.".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versi_dibandingkan_per_angka_bukan_per_teks() {
        assert!(is_newer("v0.3.10", "0.3.9"));
        assert!(is_newer("0.4.0", "0.3.12"));
        assert!(is_newer("v1.0", "0.9.9"));
        assert!(!is_newer("v0.3.0", "0.3.0"));
        assert!(!is_newer("v0.3", "0.3.0"));
        assert!(!is_newer("v0.2.9", "0.3.0"));
        assert!(!is_newer("nightly", "0.3.0"));
        assert!(is_newer("v0.3.1-beta", "0.3.0"));
    }

    #[test]
    fn unduhan_ditolak_kalau_ukuran_atau_checksum_tidak_cocok() {
        let bytes = b"vestra";
        let digest = format!(
            "sha256:{}",
            Sha256::digest(bytes)
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect::<String>()
        );
        assert!(verify_download(bytes, 6, Some(&digest)).is_ok());
        assert!(verify_download(bytes, 7, Some(&digest)).is_err());
        assert!(verify_download(b"vestrb", 6, Some(&digest)).is_err());
        assert!(verify_download(bytes, 6, None).is_err());
    }

    #[test]
    fn hanya_installer_dari_repo_vestra_yang_dipakai() {
        let release: Release = serde_json::from_str(
            r#"{
                "tag_name": "v0.3.1",
                "html_url": "https://github.com/yosefdav1303/vestra-pm/releases/tag/v0.3.1",
                "body": "Fixes",
                "assets": [
                    {"name": "Vestra_0.3.1_x64_en-US.msi", "size": 5, "browser_download_url": "https://github.com/yosefdav1303/vestra-pm/releases/download/v0.3.1/Vestra_0.3.1_x64_en-US.msi"},
                    {"name": "Evil_x64-setup.exe", "size": 9, "browser_download_url": "https://example.com/Evil_x64-setup.exe"},
                    {"name": "Vestra_0.3.1_x64-setup.exe", "size": 42, "digest": "sha256:abc", "browser_download_url": "https://github.com/yosefdav1303/vestra-pm/releases/download/v0.3.1/Vestra_0.3.1_x64-setup.exe"}
                ]
            }"#,
        )
        .unwrap();
        assert_eq!(installer(&release).unwrap().size, 42);
        let info = describe(&release, "0.3.0");
        assert!(info.available);
        assert_eq!(info.latest, "0.3.1");
        assert_eq!(info.size, 42);
        assert!(!describe(&release, "0.3.1").available);
    }
}
