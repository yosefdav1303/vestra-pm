//! Integrasi opsional: now-playing Spotify lewat SMTC Windows, pencarian web,
//! pencarian GitHub, dan pembukaan tautan di browser default.
//!
//! Semua fungsi di sini bersifat read-only terhadap workspace; tidak ada data
//! pengguna yang ditulis. Kalau sistem tidak mendukung (mis. media session
//! kosong), fungsi mengembalikan `None` alih-alih error.

use regex::Regex;
use serde::Serialize;

#[derive(Debug, Serialize)]
pub struct MediaInfo {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub source: String,
    pub playing: bool,
    pub position: f64,
    pub duration: f64,
}

#[derive(Debug, Serialize)]
pub struct WebResult {
    pub title: String,
    pub url: String,
    pub snippet: String,
}

#[derive(Debug, Serialize)]
pub struct GithubRepo {
    pub full_name: String,
    pub description: String,
    pub html_url: String,
    pub stars: i64,
    pub language: String,
    pub updated_at: String,
}

fn http_client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .user_agent(
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 \
             (KHTML, like Gecko) Chrome/120.0 Safari/537.36",
        )
        .timeout(std::time::Duration::from_secs(15))
        .build()
        .map_err(|error| error.to_string())
}

#[cfg(windows)]
mod media {
    use super::MediaInfo;
    use windows::Media::Control::{
        GlobalSystemMediaTransportControlsSessionManager,
        GlobalSystemMediaTransportControlsSessionPlaybackStatus,
    };

    pub fn now_playing() -> Result<Option<MediaInfo>, String> {
        let manager = GlobalSystemMediaTransportControlsSessionManager::RequestAsync()
            .map_err(|error| error.to_string())?
            .get()
            .map_err(|error| error.to_string())?;
        let session = match manager.GetCurrentSession() {
            Ok(session) => session,
            Err(_) => return Ok(None),
        };

        let properties = session
            .TryGetMediaPropertiesAsync()
            .map_err(|error| error.to_string())?
            .get()
            .map_err(|error| error.to_string())?;
        let playback = session
            .GetPlaybackInfo()
            .map_err(|error| error.to_string())?;
        let status = playback
            .PlaybackStatus()
            .map_err(|error| error.to_string())?;
        if status != GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing {
            return Ok(None);
        }
        let (position, duration) = match session.GetTimelineProperties() {
            Ok(timeline) => {
                let position = timeline
                    .Position()
                    .map(|value| value.Duration as f64 / 10_000_000.0)
                    .unwrap_or(0.0);
                let duration = timeline
                    .EndTime()
                    .map(|value| value.Duration as f64 / 10_000_000.0)
                    .unwrap_or(0.0);
                (position.max(0.0), duration.max(0.0))
            }
            Err(_) => (0.0, 0.0),
        };

        Ok(Some(MediaInfo {
            title: properties
                .Title()
                .map(|value| value.to_string())
                .unwrap_or_default(),
            artist: properties
                .Artist()
                .map(|value| value.to_string())
                .unwrap_or_default(),
            album: properties
                .AlbumTitle()
                .map(|value| value.to_string())
                .unwrap_or_default(),
            source: session
                .SourceAppUserModelId()
                .map(|value| value.to_string())
                .unwrap_or_default(),
            playing: status == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing,
            position,
            duration,
        }))
    }

    pub fn control(action: &str) -> Result<(), String> {
        let manager = GlobalSystemMediaTransportControlsSessionManager::RequestAsync()
            .map_err(|error| error.to_string())?
            .get()
            .map_err(|error| error.to_string())?;
        let session = manager
            .GetCurrentSession()
            .map_err(|_| "Tidak ada sesi media yang aktif.".to_string())?;

        let operation = match action {
            "play" => session.TryPlayAsync(),
            "pause" => session.TryPauseAsync(),
            "toggle" => session.TryTogglePlayPauseAsync(),
            "next" => session.TrySkipNextAsync(),
            "previous" => session.TrySkipPreviousAsync(),
            other => return Err(format!("Aksi media tidak dikenal: {other}")),
        };

        operation
            .map_err(|error| error.to_string())?
            .get()
            .map_err(|error| error.to_string())?;
        Ok(())
    }
}

#[cfg(not(windows))]
mod media {
    use super::MediaInfo;

    pub fn now_playing() -> Result<Option<MediaInfo>, String> {
        Ok(None)
    }

    pub fn control(_action: &str) -> Result<(), String> {
        Err("Kontrol media hanya tersedia di Windows.".to_string())
    }
}

#[tauri::command]
pub async fn media_now_playing() -> Result<Option<MediaInfo>, String> {
    media::now_playing()
}

#[tauri::command]
pub async fn media_control(action: String) -> Result<(), String> {
    media::control(&action)
}

fn strip_tags(value: &str) -> String {
    let tag = Regex::new(r"<[^>]*>").expect("valid tag regex");
    let decoded = tag
        .replace_all(value, " ")
        .replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#x27;", "'")
        .replace("&#39;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&nbsp;", " ");
    decoded.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn percent_encode(value: &str) -> String {
    let mut output = String::with_capacity(value.len());
    for byte in value.as_bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                output.push(*byte as char);
            }
            b' ' => output.push('+'),
            other => output.push_str(&format!("%{other:02X}")),
        }
    }
    output
}

fn percent_decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut output = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' && index + 2 < bytes.len() {
            let hex = std::str::from_utf8(&bytes[index + 1..index + 3]).unwrap_or("");
            if let Ok(byte) = u8::from_str_radix(hex, 16) {
                output.push(byte);
                index += 3;
                continue;
            }
        }
        if bytes[index] == b'+' {
            output.push(b' ');
        } else {
            output.push(bytes[index]);
        }
        index += 1;
    }
    String::from_utf8_lossy(&output).into_owned()
}

fn unwrap_brave(url: &str) -> String {
    let absolute = url.replace("&amp;", "&");
    // Hasil Brave saat ini memakai redirect relatif `/go/v1/...`; jadikan
    // absolute supaya tetap bisa dibuka walau target akhirnya tidak tersedia
    // sebagai parameter yang bisa didecode.
    if absolute.starts_with('/') {
        return format!("https://search.brave.com{absolute}");
    }
    if !absolute.contains("search.brave.com") {
        return absolute;
    }
    // Brave kadang membungkus tautan hasil di URL internal; ambil parameter `u=`.
    if let Some(start) = absolute.find("u=") {
        let rest = &absolute[start + 2..];
        let end = rest.find('&').unwrap_or(rest.len());
        let decoded = percent_decode(&rest[..end]);
        if decoded.starts_with("http") {
            return decoded;
        }
    }
    absolute
}

/// Brave menyajikan hasil server-side di blok `div.snippet[data-type=web]`.
/// Judul ada di `.search-snippet-title`, ringkasan di `.content`.
fn parse_brave(html: &str) -> Vec<WebResult> {
    let blocks: Vec<&str> = html.split("data-type=\"web\"").skip(1).collect();
    let link = Regex::new(r#"<a[^>]+href="([^"]+)""#).expect("valid link regex");
    let title = Regex::new(r#"(?s)class="title search-snippet-title[^"]*"[^>]*>(.*?)</div>"#)
        .expect("valid title regex");
    let snippet =
        Regex::new(r#"(?s)class="content desktop-default-regular[^"]*"[^>]*>(.*?)</div>"#)
            .expect("valid snippet regex");

    blocks
        .into_iter()
        .take(12)
        .filter_map(|block| {
            let url = link
                .captures(block)
                .map(|capture| unwrap_brave(&capture[1]))?;
            let heading = title
                .captures(block)
                .map(|capture| strip_tags(&capture[1]))
                .unwrap_or_default();
            let summary = snippet
                .captures(block)
                .map(|capture| strip_tags(&capture[1]))
                .unwrap_or_default();

            if heading.is_empty() || !url.starts_with("http") {
                return None;
            }

            Some(WebResult {
                title: heading,
                url,
                snippet: summary,
            })
        })
        .collect()
}

#[tauri::command]
pub async fn web_search(query: String) -> Result<Vec<WebResult>, String> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }

    let client = http_client()?;
    let url = format!(
        "https://search.brave.com/search?q={}&source=web",
        percent_encode(trimmed)
    );
    let response = client
        .get(url)
        .header("Accept-Language", "en-US,en;q=0.9")
        .header("Accept", "text/html,application/xhtml+xml")
        .send()
        .await
        .map_err(|error| format!("Pencarian web gagal: {error}"))?;

    if !response.status().is_success() {
        return Err(format!(
            "Pencarian web mengembalikan HTTP {}",
            response.status().as_u16()
        ));
    }

    let html = response
        .text()
        .await
        .map_err(|error| format!("Respons pencarian tidak terbaca: {error}"))?;
    Ok(parse_brave(&html))
}

#[tauri::command]
pub async fn github_search(query: String) -> Result<Vec<GithubRepo>, String> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }

    let client = http_client()?;
    let url = format!(
        "https://api.github.com/search/repositories?q={}&per_page=10&sort=stars",
        percent_encode(trimmed)
    );
    let response = client
        .get(url)
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28")
        .send()
        .await
        .map_err(|error| format!("Pencarian GitHub gagal: {error}"))?;

    if !response.status().is_success() {
        return Err(format!(
            "GitHub mengembalikan HTTP {}. Coba lagi beberapa saat lagi.",
            response.status().as_u16()
        ));
    }

    let payload: serde_json::Value = response
        .json()
        .await
        .map_err(|error| format!("Respons GitHub tidak valid: {error}"))?;

    let repos = payload
        .get("items")
        .and_then(|items| items.as_array())
        .map(|items| {
            items
                .iter()
                .map(|item| GithubRepo {
                    full_name: item
                        .get("full_name")
                        .and_then(|value| value.as_str())
                        .unwrap_or_default()
                        .to_string(),
                    description: item
                        .get("description")
                        .and_then(|value| value.as_str())
                        .unwrap_or_default()
                        .to_string(),
                    html_url: item
                        .get("html_url")
                        .and_then(|value| value.as_str())
                        .unwrap_or_default()
                        .to_string(),
                    stars: item
                        .get("stargazers_count")
                        .and_then(|value| value.as_i64())
                        .unwrap_or(0),
                    language: item
                        .get("language")
                        .and_then(|value| value.as_str())
                        .unwrap_or_default()
                        .to_string(),
                    updated_at: item
                        .get("updated_at")
                        .and_then(|value| value.as_str())
                        .unwrap_or_default()
                        .to_string(),
                })
                .collect()
        })
        .unwrap_or_default();

    Ok(repos)
}

pub(crate) fn open_external_system(url: &str) -> Result<(), String> {
    let trimmed = url.trim();
    if !(trimmed.starts_with("https://") || trimmed.starts_with("http://")) {
        return Err("Hanya tautan HTTP/HTTPS yang bisa dibuka.".to_string());
    }

    #[cfg(windows)]
    {
        // Tanpa cmd.exe: karakter seperti & di dalam URL tidak boleh
        // ditafsirkan sebagai perintah.
        std::process::Command::new("rundll32.exe")
            .args(["url.dll,FileProtocolHandler", trimmed])
            .spawn()
            .map_err(|error| error.to_string())?;
    }

    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(trimmed)
            .spawn()
            .map_err(|error| error.to_string())?;
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        std::process::Command::new("xdg-open")
            .arg(trimmed)
            .spawn()
            .map_err(|error| error.to_string())?;
    }

    Ok(())
}

#[tauri::command]
pub async fn open_external(url: String) -> Result<(), String> {
    open_external_system(&url)
}

/// Benar saat layar Windows terkunci (desktop masukan bukan "Default").
#[cfg(windows)]
fn desktop_locked() -> bool {
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::System::StationsAndDesktops::{
        CloseDesktop, GetUserObjectInformationW, OpenInputDesktop, DESKTOP_ACCESS_FLAGS,
        DESKTOP_CONTROL_FLAGS, UOI_NAME,
    };

    // DESKTOP_READOBJECTS
    let desktop = match unsafe {
        OpenInputDesktop(
            DESKTOP_CONTROL_FLAGS(0),
            false,
            DESKTOP_ACCESS_FLAGS(0x0001),
        )
    } {
        Ok(desktop) => desktop,
        // Desktop aman (layar kunci) tidak bisa dibuka proses biasa.
        Err(_) => return true,
    };
    let mut name = [0u16; 64];
    let mut needed = 0u32;
    let read = unsafe {
        GetUserObjectInformationW(
            HANDLE(desktop.0),
            UOI_NAME,
            Some(name.as_mut_ptr().cast()),
            (name.len() * 2) as u32,
            Some(&mut needed),
        )
    };
    let _ = unsafe { CloseDesktop(desktop) };
    if read.is_err() {
        return false;
    }
    let length = name.iter().position(|unit| *unit == 0).unwrap_or(0);
    !String::from_utf16_lossy(&name[..length]).eq_ignore_ascii_case("Default")
}

#[cfg(not(windows))]
fn desktop_locked() -> bool {
    false
}

/// Dipakai timer fokus untuk jeda otomatis saat komputer dikunci.
#[tauri::command]
pub fn session_locked() -> bool {
    desktop_locked()
}

/* ------------------------------------------------------------------ lirik */

#[derive(Debug, Serialize)]
pub struct LyricLine {
    /// Detik sejak lagu mulai.
    pub time: f64,
    pub text: String,
}

/// Mengambil lirik tersinkron dari LRCLIB (lrclib.net).
///
/// Hanya judul, artis, dan durasi yang dikirim. Kalau lagunya tidak ada di
/// LRCLIB, hasilnya kosong — bukan error, supaya notch tidak menunjukkan
/// pesan merah untuk lagu yang memang tidak punya lirik.
#[tauri::command]
pub async fn fetch_lyrics(
    artist: String,
    title: String,
    duration: Option<f64>,
) -> Result<Vec<LyricLine>, String> {
    let artist = artist.trim();
    let title = title.trim();
    if artist.is_empty() || title.is_empty() {
        return Ok(Vec::new());
    }

    let mut url = format!(
        "https://lrclib.net/api/get?artist_name={}&track_name={}",
        percent_encode(artist),
        percent_encode(title)
    );
    if let Some(seconds) = duration {
        if seconds > 0.0 {
            url.push_str(&format!("&duration={}", seconds.round() as i64));
        }
    }

    let client = http_client()?;
    let response = client
        .get(url)
        .header("Accept", "application/json")
        .send()
        .await
        .map_err(|error| format!("Gagal mengambil lirik: {error}"))?;

    if response.status().as_u16() == 404 {
        return Ok(Vec::new());
    }
    if !response.status().is_success() {
        return Err(format!(
            "LRCLIB mengembalikan HTTP {}",
            response.status().as_u16()
        ));
    }

    let payload: serde_json::Value = response
        .json()
        .await
        .map_err(|error| format!("Respons lirik tidak valid: {error}"))?;
    let synced = payload
        .get("syncedLyrics")
        .and_then(|value| value.as_str())
        .unwrap_or_default();
    if !synced.trim().is_empty() {
        return Ok(parse_lrc(synced));
    }

    let plain = payload
        .get("plainLyrics")
        .and_then(|value| value.as_str())
        .unwrap_or_default();
    let lines: Vec<String> = plain
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(str::to_string)
        .collect();
    let total = duration.unwrap_or_default().max(0.0);
    let step = if lines.len() > 1 {
        total / lines.len() as f64
    } else {
        0.0
    };
    Ok(lines
        .into_iter()
        .enumerate()
        .map(|(index, text)| LyricLine {
            time: index as f64 * step,
            text,
        })
        .collect())
}

/// Mengubah format LRC menjadi daftar baris bertimecode.
///
/// Format LRC: `[mm:ss.xx] teks`. Satu baris boleh punya beberapa timecode,
/// dan tag metadata seperti `[ar:Artist]` diabaikan.
fn parse_lrc(lrc: &str) -> Vec<LyricLine> {
    let stamp = Regex::new(r"\[(\d{1,3}):(\d{1,2})(?:[.:](\d{1,3}))?\]").expect("valid lrc regex");
    let mut lines: Vec<LyricLine> = Vec::new();

    for raw in lrc.lines() {
        let stamps: Vec<regex::Captures> = stamp.captures_iter(raw).collect();
        if stamps.is_empty() {
            continue;
        }

        let last = stamps.last().expect("stamps tidak kosong");
        let text = last
            .get(0)
            .map(|matched| raw[matched.end()..].trim().to_string())
            .unwrap_or_default();

        for capture in &stamps {
            let minutes: f64 = capture[1].parse().unwrap_or(0.0);
            let seconds: f64 = capture[2].parse().unwrap_or(0.0);
            let fraction: f64 = match capture.get(3).map(|value| value.as_str()) {
                Some(value) if !value.is_empty() => format!("0.{value}").parse().unwrap_or(0.0),
                _ => 0.0,
            };

            lines.push(LyricLine {
                time: minutes * 60.0 + seconds + fraction,
                text: text.clone(),
            });
        }
    }

    lines.sort_by(|left, right| {
        left.time
            .partial_cmp(&right.time)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn brave_results_are_cleaned_and_mapped() {
        let html = r#"
            <div class="snippet" data-pos="0" data-type="web">
              <a href="https://v2.tauri.app/" target="_self">
                <div class="title search-snippet-title line-clamp-1">Tauri &amp; Rust</div>
                <div class="generic-snippet"><div class="content desktop-default-regular t-primary">Build smaller, faster desktop apps.</div></div>
              </a>
            </div>
            <div class="snippet" data-pos="1" data-type="web">
              <a href="https://example.com/docs">Example</a>
              <div class="title search-snippet-title">Example docs</div>
              <div class="content desktop-default-regular">A <b>clean</b> snippet.</div>
            </div>
        "#;
        let results = parse_brave(html);

        assert_eq!(results.len(), 2);
        assert_eq!(results[0].url, "https://v2.tauri.app/");
        assert_eq!(results[0].title, "Tauri & Rust");
        assert_eq!(results[0].snippet, "Build smaller, faster desktop apps.");
        assert_eq!(results[1].snippet, "A clean snippet.");
    }

    #[test]
    fn percent_decode_handles_utf8() {
        assert_eq!(percent_decode("caf%C3%A9+bar"), "café bar");
    }

    #[test]
    fn lrc_diparse_urut_waktu_dan_mengabaikan_metadata() {
        let lrc = "[ar:Queen]\n[ti:Love of My Life]\n[00:12.50]First line\n[00:15.00]Second line\n[00:20]Third line\n";
        let lines = parse_lrc(lrc);

        assert_eq!(lines.len(), 3);
        assert_eq!(lines[0].time, 12.5);
        assert_eq!(lines[0].text, "First line");
        assert_eq!(lines[1].time, 15.0);
        assert_eq!(lines[2].time, 20.0);
        assert_eq!(lines[2].text, "Third line");
    }

    #[test]
    fn lrc_menampung_lebih_dari_satu_timecode_dalam_satu_baris() {
        let lines = parse_lrc("[00:10.00][01:10.00] refrain\n");
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].time, 10.0);
        assert_eq!(lines[1].time, 70.0);
        assert_eq!(lines[1].text, "refrain");
    }

    #[test]
    fn lrc_kosong_memberi_hasil_kosong() {
        assert!(parse_lrc("").is_empty());
        assert!(parse_lrc("bukan lirik").is_empty());
    }
}

/* ------------------------------------------------------------------ cuaca */

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Weather {
    /// Nama kota hasil pencarian, mis. "Jakarta".
    pub city: String,
    pub country: String,
    pub temperature: f64,
    pub feels_like: f64,
    pub humidity: f64,
    /// km/jam.
    pub wind: f64,
    /// Kode cuaca WMO dari Open-Meteo.
    pub code: i64,
    pub is_day: bool,
    pub high: Option<f64>,
    pub low: Option<f64>,
    /// Peluang hujan jam ini, 0–100.
    pub rain_chance: Option<f64>,
    /// Beberapa jam ke depan.
    pub hours: Vec<WeatherHour>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct WeatherHour {
    /// Jam lokal kota itu, 0–23.
    pub hour: i64,
    pub temperature: f64,
    pub code: i64,
    pub is_day: bool,
    pub rain_chance: Option<f64>,
}

/// Nama yang dicoba ke pencarian kota, dari yang paling spesifik.
///
/// Open-Meteo tidak mengenal nama wilayah seperti "Jakarta Selatan" atau
/// "Kota Bandung", jadi awalan administratif dibuang dan kata terakhir
/// dilepas satu per satu sampai ada yang cocok.
fn city_candidates(city: &str) -> Vec<String> {
    let mut words: Vec<&str> = city.split_whitespace().collect();
    let mut names = vec![words.join(" ")];
    if words.len() > 1
        && matches!(
            words[0].to_lowercase().as_str(),
            "kota" | "kabupaten" | "kab." | "kab" | "kecamatan" | "kec." | "kec"
        )
    {
        words.remove(0);
        names.push(words.join(" "));
    }
    while words.len() > 1 {
        words.pop();
        names.push(words.join(" "));
    }
    names.dedup();
    names
}

/// Hasil pencarian yang paling cocok dengan nama yang diketik.
///
/// Kata yang dibuang dari nama (mis. "Ontario" pada "London Ontario") dipakai
/// untuk memilih hasil yang wilayah atau negaranya cocok; tanpa kecocokan,
/// hasil pertama (kota terbesar) yang dipakai.
fn best_place<'a>(
    city: &str,
    searched: &str,
    results: &'a [serde_json::Value],
) -> Option<&'a serde_json::Value> {
    let searched: Vec<String> = searched
        .split_whitespace()
        .map(|word| word.to_lowercase())
        .collect();
    let extra: Vec<String> = city
        .split_whitespace()
        .map(|word| word.trim_matches(',').to_lowercase())
        .filter(|word| !word.is_empty() && !searched.contains(word))
        .collect();
    results
        .iter()
        .find(|place| {
            ["admin1", "admin2", "country", "country_code"]
                .iter()
                .any(|key| {
                    place
                        .get(key)
                        .and_then(|value| value.as_str())
                        .is_some_and(|value| {
                            let value = value.to_lowercase();
                            extra
                                .iter()
                                .any(|word| value.split_whitespace().any(|part| part == word))
                        })
                })
        })
        .or_else(|| results.first())
}

fn weather_from(
    city: &str,
    place: &serde_json::Value,
    forecast: &serde_json::Value,
) -> Option<Weather> {
    let text = |key: &str| {
        place
            .get(key)
            .and_then(|value| value.as_str())
            .unwrap_or_default()
            .to_string()
    };
    let current = forecast.get("current")?;
    let number = |key: &str| current.get(key).and_then(|value| value.as_f64());
    let daily = |key: &str| {
        forecast
            .get("daily")
            .and_then(|daily| daily.get(key))
            .and_then(|list| list.get(0))
            .and_then(|value| value.as_f64())
    };
    let hourly = |key: &str, index: usize| {
        forecast
            .get("hourly")
            .and_then(|hourly| hourly.get(key))
            .and_then(|list| list.get(index))
    };
    // Indeks 0 adalah jam yang sedang berjalan. Peluang hujan Open-Meteo
    // berlaku untuk satu jam SEBELUM cap waktunya, jadi peluang sebuah jam
    // dibaca dari entri berikutnya.
    let rain = |index: usize| {
        hourly("precipitation_probability", index + 1).and_then(|value| value.as_f64())
    };
    let hours = (1..=5)
        .filter_map(|index| {
            let time = hourly("time", index)?.as_str()?;
            Some(WeatherHour {
                hour: time.get(11..13)?.parse().ok()?,
                temperature: hourly("temperature_2m", index)?.as_f64()?,
                code: hourly("weather_code", index)?.as_i64()?,
                is_day: hourly("is_day", index).and_then(|value| value.as_i64()) != Some(0),
                rain_chance: rain(index),
            })
        })
        .collect();
    Some(Weather {
        city: if city.is_empty() {
            text("name")
        } else {
            city.to_string()
        },
        country: text("country"),
        temperature: number("temperature_2m")?,
        feels_like: number("apparent_temperature").unwrap_or(number("temperature_2m")?),
        humidity: number("relative_humidity_2m").unwrap_or_default(),
        wind: number("wind_speed_10m").unwrap_or_default(),
        code: current
            .get("weather_code")
            .and_then(|value| value.as_i64())?,
        is_day: current.get("is_day").and_then(|value| value.as_i64()) != Some(0),
        high: daily("temperature_2m_max"),
        low: daily("temperature_2m_min"),
        rain_chance: rain(0),
        hours,
    })
}

/// Cuaca saat ini untuk sebuah kota, dari Open-Meteo (tanpa akun/kunci API).
///
/// Hanya nama kota yang dikirim. Kota yang tidak ditemukan menghasilkan
/// `None`, bukan error.
#[tauri::command]
pub async fn fetch_weather(city: String) -> Result<Option<Weather>, String> {
    let city = city.trim();
    if city.is_empty() {
        return Ok(None);
    }
    let client = http_client()?;
    let json = |url: String| {
        let client = client.clone();
        async move {
            client
                .get(url)
                .send()
                .await
                .map_err(|error| format!("Gagal mengambil cuaca: {error}"))?
                .error_for_status()
                .map_err(|error| format!("Gagal mengambil cuaca: {error}"))?
                .json::<serde_json::Value>()
                .await
                .map_err(|error| format!("Respons cuaca tidak valid: {error}"))
        }
    };
    let mut found = None;
    for (index, name) in city_candidates(city).into_iter().enumerate() {
        let places = json(format!(
            "https://geocoding-api.open-meteo.com/v1/search?name={}&count=10&language=en&format=json",
            percent_encode(&name)
        ))
        .await?;
        let results = places
            .get("results")
            .and_then(|list| list.as_array())
            .cloned()
            .unwrap_or_default();
        if let Some(place) = best_place(city, &name, &results) {
            found = Some((index, place.clone()));
            break;
        }
    }
    let Some((index, place)) = found else {
        return Ok(None);
    };
    // Cocok lewat nama yang disederhanakan: tampilkan nama yang diketik user.
    let label = if index == 0 { "" } else { city };
    let coordinate = |key: &str| place.get(key).and_then(|value| value.as_f64());
    let (Some(latitude), Some(longitude)) = (coordinate("latitude"), coordinate("longitude"))
    else {
        return Ok(None);
    };
    let forecast = json(format!(
        "https://api.open-meteo.com/v1/forecast?latitude={latitude}&longitude={longitude}\
         &current=temperature_2m,apparent_temperature,relative_humidity_2m,weather_code,is_day,wind_speed_10m\
         &hourly=temperature_2m,weather_code,precipitation_probability,is_day&forecast_hours=7\
         &daily=temperature_2m_max,temperature_2m_min&forecast_days=1&timezone=auto"
    ))
    .await?;
    Ok(weather_from(label, &place, &forecast))
}

#[cfg(test)]
mod brave_tests {
    use super::parse_brave;

    #[test]
    fn relative_redirect_results_are_kept() {
        let html = r#"
          <div data-type="web" data-keynav="true">
            <a href="/go/v1/token" target="_self"><div class="title search-snippet-title line-clamp-1" title="IHSG Hari Ini">IHSG Hari Ini</div></a>
            <div class="content desktop-default-regular">IHSG berada di level terbaru.</div>
          </div>
        "#;
        let results = parse_brave(html);
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].title, "IHSG Hari Ini");
        assert_eq!(results[0].url, "https://search.brave.com/go/v1/token");
        assert!(results[0].snippet.contains("level terbaru"));
    }
}

#[cfg(test)]
mod weather_tests {
    use super::{best_place, city_candidates, weather_from};

    #[test]
    fn dropped_words_pick_the_matching_region() {
        let results = [
            serde_json::json!({"name": "London", "admin1": "England", "country": "United Kingdom"}),
            serde_json::json!({"name": "London", "admin1": "Ontario", "country": "Canada"}),
        ];
        let pick = |city: &str| best_place(city, "London", &results).unwrap()["admin1"].clone();
        assert_eq!(pick("London Ontario"), "Ontario");
        assert_eq!(pick("London, Canada"), "Ontario");
        assert_eq!(pick("London Selatan"), "England");
        assert_eq!(pick("London"), "England");
        assert!(best_place("X", "X", &[]).is_none());
    }

    #[test]
    fn district_names_fall_back_to_the_city() {
        assert_eq!(
            city_candidates("Jakarta  Selatan"),
            ["Jakarta Selatan", "Jakarta"]
        );
        assert_eq!(
            city_candidates("Kota Tangerang Selatan"),
            ["Kota Tangerang Selatan", "Tangerang Selatan", "Tangerang"]
        );
        assert_eq!(city_candidates("Bandung"), ["Bandung"]);
    }

    #[test]
    fn reads_hours_and_keeps_the_typed_name() {
        let place = serde_json::json!({"name": "Jakarta", "country": "Indonesia"});
        let forecast = serde_json::json!({
            "current": {"temperature_2m": 25.6, "weather_code": 51},
            "hourly": {
                "time": ["2026-11-30T22:00", "2026-11-30T23:00", "2026-12-01T00:00"],
                "temperature_2m": [25.6, 25.4, 25.7],
                "weather_code": [51, 3, 61],
                "precipitation_probability": [49, 53, null],
                "is_day": [0, 0, 0]
            }
        });
        let weather = weather_from("Jakarta Selatan", &place, &forecast).expect("weather");
        assert_eq!(weather.city, "Jakarta Selatan");
        assert_eq!(weather.rain_chance, Some(53.0));
        assert_eq!(weather.hours.len(), 2);
        assert_eq!(weather.hours[0].hour, 23);
        assert_eq!(weather.hours[1].hour, 0);
        assert_eq!(weather.hours[1].code, 61);
        assert_eq!(weather.hours[0].rain_chance, None);
        assert_eq!(weather.hours[1].rain_chance, None);
    }

    #[test]
    fn reads_open_meteo_payload() {
        let place = serde_json::json!({"name": "Jakarta", "country": "Indonesia"});
        let forecast = serde_json::json!({
            "current": {
                "temperature_2m": 29.4, "apparent_temperature": 34.1,
                "relative_humidity_2m": 78, "weather_code": 61, "is_day": 0,
                "wind_speed_10m": 9.2
            },
            "daily": {"temperature_2m_max": [32.0], "temperature_2m_min": [25.1]}
        });
        let weather = weather_from("", &place, &forecast).expect("weather");
        assert_eq!(weather.city, "Jakarta");
        assert!(weather.hours.is_empty());
        assert_eq!(weather.code, 61);
        assert!(!weather.is_day);
        assert_eq!(weather.high, Some(32.0));
        assert_eq!(weather.humidity, 78.0);
    }

    #[test]
    fn missing_current_block_is_none() {
        let place = serde_json::json!({"name": "X"});
        assert!(weather_from("", &place, &serde_json::json!({})).is_none());
    }
}
