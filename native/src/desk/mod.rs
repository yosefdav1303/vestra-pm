//! What the Notch shows from outside the workspace: the song playing and its lyrics, the
//! weather, the battery and the audio output. One thread reads them; windows take a copy.

use std::sync::{Arc, Mutex, Once};
use std::time::{Duration, Instant};

use serde_json::Value;

pub mod levels;
#[cfg(windows)]
mod windows;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Media {
    pub source: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub playing: bool,
    pub position: f64,
    pub duration: f64,
}

impl Media {
    fn same_track(&self, other: &Self) -> bool {
        self.source == other.source
            && self.title == other.title
            && self.artist == other.artist
            && self.album == other.album
    }
}

#[derive(Clone, Debug)]
pub struct Cover(pub rune::Pixels, [u8; 32]);

impl PartialEq for Cover {
    fn eq(&self, other: &Self) -> bool {
        self.0.signature() == other.0.signature()
    }
}

#[cfg(any(windows, test))]
fn decode_cover(bytes: &[u8], previous: Option<[u8; 32]>) -> Option<Cover> {
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(bytes).into();
    if previous == Some(digest) {
        return None;
    }
    let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(4096);
    limits.max_image_height = Some(4096);
    limits.max_alloc = Some(32 * 1024 * 1024);
    reader.limits(limits);
    let image = reader.decode().ok()?.thumbnail(160, 160).into_rgba8();
    Some(Cover(
        rune::Pixels::from_rgba(image.width(), image.height(), image.into_raw()),
        digest,
    ))
}

/// Windows timestamps use 100 ns ticks since 1601. An unset timestamp has no age.
#[cfg(any(windows, test))]
fn timeline_age(updated: i64, now: Duration) -> f64 {
    const UNIX_EPOCH_TICKS: i64 = 116_444_736_000_000_000;
    if updated <= UNIX_EPOCH_TICKS {
        return 0.0;
    }
    let ticks = (updated - UNIX_EPOCH_TICKS) as u64;
    let sample = Duration::new(ticks / 10_000_000, (ticks % 10_000_000) as u32 * 100);
    now.saturating_sub(sample).as_secs_f64()
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Power {
    pub battery: Option<u8>,
    pub charging: bool,
    pub plugged: bool,
    /// The audio output's name, empty when it has none to show.
    pub audio: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Hour {
    pub hour: i64,
    pub temperature: f64,
    pub code: i64,
    pub day: bool,
    pub rain: Option<f64>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Weather {
    pub city: String,
    pub local_time: String,
    pub temperature: f64,
    pub feels_like: f64,
    pub humidity: f64,
    pub code: i64,
    pub day: bool,
    pub high: Option<f64>,
    pub low: Option<f64>,
    pub rain: Option<f64>,
    pub hours: Vec<Hour>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Sky {
    #[default]
    Unset,
    Loading,
    Known(Weather),
    /// No such city.
    Missing,
    Failed,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Lyrics {
    #[default]
    None,
    Loading,
    Lines(Arc<[(f64, String)]>),
}

/// The desk as last read.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Desk {
    pub media: Option<Media>,
    pub cover: Option<Cover>,
    /// When `media.position` was true.
    pub heard: Option<Instant>,
    pub lyrics: Lyrics,
    pub sky: Sky,
    pub power: Power,
    pub level: Option<levels::Level>,
}

impl Desk {
    fn set_media(&mut self, media: Option<Media>) {
        if !self
            .media
            .as_ref()
            .zip(media.as_ref())
            .is_some_and(|(old, new)| old.same_track(new))
        {
            self.cover = None;
        }
        self.media = media;
    }

    #[cfg(any(windows, test))]
    fn finish_cover(&mut self, track: &Media, cover: Cover) -> bool {
        if !self
            .media
            .as_ref()
            .is_some_and(|current| current.same_track(track))
        {
            return false;
        }
        self.cover = Some(cover);
        true
    }

    /// Where the song is now, counted on from the last reading.
    pub fn position(&self) -> f64 {
        let Some(media) = &self.media else {
            return 0.0;
        };
        let since = match self.heard {
            Some(heard) if media.playing => heard.elapsed().as_secs_f64(),
            _ => 0.0,
        };
        let now = media.position + since;
        if media.duration > 0.0 {
            now.min(media.duration)
        } else {
            now
        }
    }

    /// Count cues already reached and schedule the next one against the same clock reading.
    pub fn lyric_timing(&self) -> (usize, Option<Duration>) {
        let (Some(media), Lyrics::Lines(lines)) = (&self.media, &self.lyrics) else {
            return (0, None);
        };
        let now = self.position();
        let reached = lines.partition_point(|(time, _)| *time <= now);
        let wait = lines
            .get(reached)
            .filter(|(time, _)| media.playing && (media.duration <= 0.0 || *time <= media.duration))
            .and_then(|(time, _)| Duration::try_from_secs_f64(*time - now).ok());
        (reached, wait)
    }

    /// The lyric being sung, with the lines before and after it.
    pub fn lyric(&self) -> Option<(Option<&str>, &str, Option<&str>)> {
        let Lyrics::Lines(lines) = &self.lyrics else {
            return None;
        };
        let index = self.lyric_timing().0.checked_sub(1)?;
        let at = |index: usize| lines.get(index).map(|(_, words)| words.as_str());
        Some((index.checked_sub(1).and_then(at), at(index)?, at(index + 1)))
    }
}

#[derive(Default)]
struct Shared {
    desk: Desk,
    city: String,
    /// The city the sky was last asked for, and when.
    asked: Option<(String, Instant)>,
    /// The song the lyrics belong to.
    song: Option<(String, String)>,
}

impl Shared {
    fn finish_lyrics(&mut self, song: (String, String), lyrics: Lyrics) -> bool {
        if self.song.as_ref() != Some(&song) {
            return false;
        }
        self.desk.lyrics = lyrics;
        true
    }
}

static SHARED: Mutex<Option<Shared>> = Mutex::new(None);
static STARTED: Once = Once::new();

const MEDIA_EVERY: Duration = Duration::from_secs(1);
const POWER_EVERY: Duration = Duration::from_secs(10);
const SKY_EVERY: Duration = Duration::from_secs(15 * 60);

fn with<T>(change: impl FnOnce(&mut Shared) -> T) -> Option<T> {
    let mut shared = SHARED.lock().ok()?;
    let shared = shared.get_or_insert_with(Shared::default);
    Some(change(shared))
}

/// The desk as last read.
pub fn read() -> Desk {
    with(|shared| {
        if shared
            .desk
            .level
            .is_some_and(|level| level.remaining().is_none())
        {
            shared.desk.level = None;
        }
        shared.desk.clone()
    })
    .unwrap_or_default()
}

/// Says which city's weather to show; an empty name shows none.
pub fn set_city(city: &str) {
    let city = city.trim().to_owned();
    with(|shared| {
        if shared.city != city {
            shared.city = city;
            shared.asked = None;
            shared.desk.sky = if shared.city.is_empty() {
                Sky::Unset
            } else {
                Sky::Loading
            };
        }
    });
}

/// Asks for the weather again, after a failure.
pub fn retry_sky() {
    with(|shared| {
        shared.asked = None;
        if !shared.city.is_empty() {
            shared.desk.sky = Sky::Loading;
        }
    });
}

/// Plays, pauses or skips the current song: "toggle", "next" or "previous".
pub fn control(action: &'static str) {
    std::thread::spawn(move || {
        #[cfg(windows)]
        windows::control(action);
        #[cfg(not(windows))]
        let _ = action;
    });
}

fn power() -> Power {
    #[cfg(windows)]
    return windows::power();
    #[cfg(not(windows))]
    Power::default()
}

/// Starts reading the desk; `changed` is called when what `read` returns changed.
pub fn start(changed: impl Fn() + Send + Sync + Clone + 'static) {
    STARTED.call_once(|| {
        #[cfg(windows)]
        levels::start(changed.clone());
        std::thread::spawn(move || watch(changed));
    });
}

fn watch(changed: impl Fn() + Send + Sync + Clone + 'static) {
    let mut power_read: Option<Instant> = None;
    #[cfg(windows)]
    let mut covers = windows::Covers::default();
    loop {
        let fresh_power = power_read
            .is_none_or(|read| read.elapsed() >= POWER_EVERY)
            .then(|| {
                power_read = Some(Instant::now());
                power()
            });
        #[cfg(windows)]
        let (media, properties) = windows::now_playing().unzip();
        #[cfg(not(windows))]
        let media: Option<Media> = None;
        let heard = media.as_ref().map(|_| Instant::now());
        let mut song_to_find = None;
        let mut city_to_ask = None;
        let moved = with(|shared| {
            let before = (
                shared.desk.media.clone().map(|mut media| {
                    media.position = 0.0;
                    media
                }),
                shared.desk.power.clone(),
            );
            let seek = media
                .as_ref()
                .is_some_and(|sample| (sample.position - shared.desk.position()).abs() > 0.1);
            shared.desk.heard = heard;
            shared.desk.set_media(media);
            if let Some(power) = fresh_power {
                shared.desk.power = power;
            }
            let song = shared
                .desk
                .media
                .as_ref()
                .filter(|media| !media.title.is_empty() && !media.artist.is_empty())
                .map(|media| (media.artist.clone(), media.title.clone()));
            if song != shared.song {
                shared.song = song.clone();
                shared.desk.lyrics = match &song {
                    Some(_) => Lyrics::Loading,
                    None => Lyrics::None,
                };
                song_to_find = song.zip(shared.desk.media.as_ref().map(|media| media.duration));
            }
            let stale = shared
                .asked
                .as_ref()
                .is_none_or(|(city, when)| *city != shared.city || when.elapsed() >= SKY_EVERY);
            if !shared.city.is_empty() && stale {
                shared.asked = Some((shared.city.clone(), Instant::now()));
                city_to_ask = Some(shared.city.clone());
            }
            let after = (
                shared.desk.media.clone().map(|mut media| {
                    media.position = 0.0;
                    media
                }),
                shared.desk.power.clone(),
            );
            seek || before != after
        })
        .unwrap_or(false);
        #[cfg(windows)]
        covers.update(properties, changed.clone());
        if let Some(((artist, title), duration)) = song_to_find {
            let changed = changed.clone();
            std::thread::spawn(move || {
                let lines = lyrics(&artist, &title, duration).unwrap_or_default();
                let lyrics = Lyrics::Lines(lines.into());
                if with(|shared| shared.finish_lyrics((artist, title), lyrics)) == Some(true) {
                    changed();
                }
            });
        }
        if let Some(city) = city_to_ask {
            let changed = changed.clone();
            std::thread::spawn(move || {
                let sky = match weather(&city) {
                    Ok(Some(weather)) => Sky::Known(weather),
                    Ok(None) => Sky::Missing,
                    Err(()) => Sky::Failed,
                };
                with(|shared| {
                    if shared.city == city {
                        // A failed refresh keeps the weather already shown.
                        let keep = sky == Sky::Failed && matches!(shared.desk.sky, Sky::Known(_));
                        if !keep {
                            shared.desk.sky = sky;
                        }
                    }
                });
                changed();
            });
        }
        if moved {
            changed();
        }
        std::thread::sleep(MEDIA_EVERY);
    }
}

fn json(url: &str) -> Result<Option<Value>, ()> {
    let answer = ureq::get(url)
        .set("Accept", "application/json")
        .set(
            "User-Agent",
            "Vestra (https://github.com/yosefdav1303/vestra-pm)",
        )
        .timeout(Duration::from_secs(15))
        .call();
    match answer {
        Ok(answer) => answer.into_json().map(Some).map_err(|_| ()),
        Err(ureq::Error::Status(404, _)) => Ok(None),
        Err(_) => Err(()),
    }
}

fn encode(words: &str) -> String {
    words
        .bytes()
        .map(|byte| match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                char::from(byte).to_string()
            }
            _ => format!("%{byte:02X}"),
        })
        .collect()
}

/// Timed lines from the LRC format: `[mm:ss.xx] words`, several stamps allowed per line.
pub fn parse_lrc(lrc: &str) -> Vec<(f64, String)> {
    let mut lines = Vec::new();
    // LRC defines a positive offset as showing the lyrics earlier, in milliseconds.
    let offset = lrc
        .lines()
        .find_map(|line| {
            line.trim()
                .strip_prefix("[offset:")?
                .strip_suffix(']')?
                .trim()
                .parse::<i32>()
                .ok()
        })
        .unwrap_or_default() as f64
        / 1000.0;
    for raw in lrc.lines() {
        let mut rest = raw.trim_start();
        let mut times = Vec::new();
        while let Some(inner) = rest.strip_prefix('[') {
            let Some(end) = inner.find(']') else { break };
            let stamp = &inner[..end];
            let Some((minutes, seconds)) = stamp.split_once(':') else {
                break;
            };
            let (Ok(minutes), Ok(seconds)) = (
                minutes.parse::<u32>(),
                seconds.replacen(':', ".", 1).parse::<f64>(),
            ) else {
                break;
            };
            if !seconds.is_finite() || seconds < 0.0 {
                break;
            }
            times.push(f64::from(minutes) * 60.0 + seconds - offset);
            rest = inner[end + 1..].trim_start();
        }
        let words = rest.trim();
        lines.extend(times.into_iter().map(|time| (time, words.to_owned())));
    }
    lines.sort_by(|left, right| left.0.total_cmp(&right.0));
    lines
}

/// The song's lyrics from LRCLIB; only the artist, title and length are sent.
fn lyrics(artist: &str, title: &str, duration: f64) -> Result<Vec<(f64, String)>, ()> {
    let mut url = format!(
        "https://lrclib.net/api/get?artist_name={}&track_name={}",
        encode(artist.trim()),
        encode(title.trim())
    );
    if duration > 0.0 {
        url.push_str(&format!("&duration={}", duration.round() as i64));
    }
    let Some(found) = json(&url)? else {
        return Ok(Vec::new());
    };
    let words = |key: &str| found.get(key).and_then(Value::as_str).unwrap_or_default();
    let synced = words("syncedLyrics");
    if !synced.trim().is_empty() {
        return Ok(parse_lrc(synced));
    }
    // Untimed lyrics have no true timing, but spreading them over the whole song puts the
    // first line at 0:00 where the intro plays, so every line runs ahead of the singing.
    // Voices rarely fill the record: keep the lines inside the middle of it instead.
    let plain: Vec<&str> = words("plainLyrics")
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect();
    Ok(spread_plain(plain.len(), duration)
        .into_iter()
        .zip(plain)
        .map(|(time, line)| (time, line.to_owned()))
        .collect())
}

/// Even times for `count` untimed lines, inside the song's middle rather than edge to edge:
/// intros and outros are instrumental in most records.
pub fn spread_plain(count: usize, duration: f64) -> Vec<f64> {
    if count == 0 || duration <= 0.0 {
        return Vec::new();
    }
    let start = duration * 0.07;
    let span = duration * 0.86;
    let step = if count > 1 {
        span / (count - 1) as f64
    } else {
        0.0
    };
    (0..count)
        .map(|index| start + index as f64 * step)
        .collect()
}

/// Search shorter names only as candidates. Every remaining word must match the area.
pub fn city_names(city: &str) -> Vec<String> {
    let city = city.replace(',', " ");
    let mut words: Vec<&str> = city.split_whitespace().collect();
    if words.is_empty() || words.len() > 8 {
        return vec![];
    }
    let mut names = vec![words.join(" ")];
    let kind = words.first().map(|word| word.to_lowercase());
    if words.len() > 1
        && matches!(
            kind.as_deref(),
            Some("kota" | "kabupaten" | "kab." | "kab" | "kecamatan" | "kec." | "kec")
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

fn locality(name: &str) -> &str {
    let Some((kind, rest)) = name.split_once(' ') else {
        return name;
    };
    match kind.to_lowercase().as_str() {
        "kota" | "kotamadya" | "kabupaten" | "kab." | "kab" | "kecamatan" | "kec." | "kec" => rest,
        _ => name,
    }
}

fn place_label(place: &Value) -> Option<String> {
    let name = place["name"].as_str()?;
    let region = ["admin2", "admin1", "country"]
        .iter()
        .filter_map(|key| place[key].as_str())
        .map(locality)
        .find(|region| !region.eq_ignore_ascii_case(locality(name)));
    Some(match region {
        Some(region) => format!("{name}, {region}"),
        None => name.to_owned(),
    })
}

fn same_area(place: &Value, district: &Value) -> bool {
    if place["admin2_id"].is_null() || place["admin2_id"] != district["admin2_id"] {
        return false;
    }
    let delta = |key: &str| Some(place[key].as_f64()? - district[key].as_f64()?);
    // A nearby named district can disambiguate a neighbourhood when admin3 is absent.
    matches!((delta("latitude"), delta("longitude")), (Some(y), Some(x)) if x.hypot(y) <= 0.05)
}

fn place_key(name: &str) -> String {
    use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};
    name.to_lowercase()
        .nfd()
        .filter(|&c| !is_combining_mark(c))
        .collect()
}

fn resolve(
    city: &str,
    lookup: impl Fn(&str) -> Result<Vec<Value>, ()>,
) -> Result<Option<Value>, ()> {
    let names = city_names(city);
    let Some(full) = names.first() else {
        return Ok(None);
    };
    for name in &names {
        let places = lookup(name)?;
        let extra = locality(full)
            .strip_prefix(locality(name))
            .unwrap_or("")
            .trim();
        let mut matches = Vec::new();
        let mut districts = None;
        for place in places {
            let Some(actual) = place["name"].as_str() else {
                continue;
            };
            if place_key(locality(actual)) != place_key(locality(name)) {
                continue;
            }
            let missing: Vec<_> = extra
                .split_whitespace()
                .filter(|word| {
                    ![
                        "admin1",
                        "admin2",
                        "admin3",
                        "admin4",
                        "country",
                        "country_code",
                    ]
                    .iter()
                    .filter_map(|key| place[key].as_str())
                    .any(|area| {
                        area.split_whitespace()
                            .any(|part| place_key(part) == place_key(word))
                    })
                })
                .collect();
            if !missing.is_empty() {
                if missing.len() != 1 || place["admin2_id"].is_null() || !place["admin3"].is_null()
                {
                    continue;
                }
                let district = missing[0];
                if districts.is_none() {
                    districts = Some(lookup(district)?);
                }
                if !districts.iter().flatten().any(|area| {
                    area["name"]
                        .as_str()
                        .is_some_and(|n| place_key(n) == place_key(district))
                        && same_area(&place, area)
                }) {
                    continue;
                }
            }
            matches.push(place);
        }
        if matches.is_empty() {
            continue;
        }
        // Keep well-known city searches, but require a region for names shared by small towns.
        matches.sort_by_key(|p| std::cmp::Reverse(p["population"].as_u64().unwrap_or(0)));
        if matches.len() > 1 {
            let largest = matches[0]["population"].as_u64().unwrap_or(0);
            let next = matches[1]["population"].as_u64().unwrap_or(0);
            if largest < 100_000 || largest < next.saturating_mul(3) {
                return Ok(None);
            }
        }
        return Ok(matches.into_iter().next());
    }
    Ok(None)
}

pub fn weather_from(city: &str, forecast: &Value) -> Option<Weather> {
    let current = forecast.get("current")?;
    let number = |key: &str| current.get(key).and_then(Value::as_f64);
    let daily = |key: &str| forecast.get("daily")?.get(key)?.get(0)?.as_f64();
    let hourly = |key: &str, index: usize| forecast.get("hourly")?.get(key)?.get(index);
    let time = current["time"].as_str()?;
    let local = chrono::NaiveDateTime::parse_from_str(time, "%Y-%m-%dT%H:%M").ok()?;
    let zone = match forecast["timezone"].as_str() {
        Some("Asia/Jakarta" | "Asia/Pontianak") => "WIB",
        Some("Asia/Makassar") => "WITA",
        Some("Asia/Jayapura") => "WIT",
        _ => forecast["timezone_abbreviation"].as_str().unwrap_or(""),
    };
    let start = forecast["hourly"]["time"].as_array().and_then(|times| {
        times
            .iter()
            .position(|stamp| stamp.as_str().and_then(|s| s.get(..13)) == time.get(..13))
    });
    // Open-Meteo's chance of rain is for the hour before its stamp, so an hour reads the next.
    let rain = |index: usize| hourly("precipitation_probability", index + 1)?.as_f64();
    let hours = start
        .into_iter()
        .flat_map(|i| i + 1..=i + 5)
        .filter_map(|index| {
            Some(Hour {
                hour: hourly("time", index)?.as_str()?.get(11..13)?.parse().ok()?,
                temperature: hourly("temperature_2m", index)?.as_f64()?,
                code: hourly("weather_code", index)?.as_i64()?,
                day: hourly("is_day", index).and_then(Value::as_i64) != Some(0),
                rain: rain(index),
            })
        })
        .collect();
    let temperature = number("temperature_2m")?;
    Some(Weather {
        city: city.to_owned(),
        local_time: format!("{} {zone}", local.format("%H:%M"))
            .trim_end()
            .to_owned(),
        temperature,
        feels_like: number("apparent_temperature")?,
        humidity: number("relative_humidity_2m")?,
        code: current.get("weather_code")?.as_i64()?,
        day: current.get("is_day").and_then(Value::as_i64) != Some(0),
        high: daily("temperature_2m_max"),
        low: daily("temperature_2m_min"),
        rain: start.and_then(rain),
        hours,
    })
}

fn resolve_localized(
    city: &str,
    lookup: impl Fn(&str, &str) -> Result<Vec<Value>, ()>,
) -> Result<Option<Value>, ()> {
    for language in ["id", "en"] {
        if let Some(place) = resolve(city, |name| lookup(name, language))? {
            return Ok(Some(place));
        }
    }
    Ok(None)
}

/// Geocode the location and request a forecast for its coordinates.
fn weather(city: &str) -> Result<Option<Weather>, ()> {
    let Some(place) = resolve_localized(city, |name, language| {
        Ok(json(&format!(
            "https://geocoding-api.open-meteo.com/v1/search?name={}&count=50&language={language}&format=json",
            encode(name)
        ))?
        .and_then(|found| found.get("results")?.as_array().cloned())
        .unwrap_or_default())
    })?
    else {
        return Ok(None);
    };
    let latitude = place["latitude"].as_f64().ok_or(())?;
    let longitude = place["longitude"].as_f64().ok_or(())?;
    let label = place_label(&place).ok_or(())?;
    let forecast = json(&format!(
        "https://api.open-meteo.com/v1/forecast?latitude={latitude}&longitude={longitude}\
             &current=temperature_2m,apparent_temperature,relative_humidity_2m,weather_code,is_day,wind_speed_10m\
             &hourly=temperature_2m,weather_code,precipitation_probability,is_day&forecast_hours=7\
             &daily=temperature_2m_max,temperature_2m_min&forecast_days=1&timezone=auto"
    ))?;
    forecast
        .and_then(|forecast| weather_from(&label, &forecast))
        .map(Some)
        .ok_or(())
}

/// What a WMO weather code is called.
pub fn sky_name(code: i64) -> &'static str {
    match code {
        0 => "Clear",
        1 => "Mostly clear",
        2 => "Partly cloudy",
        45 | 48 => "Fog",
        51..=57 => "Drizzle",
        61..=67 => "Rain",
        71..=77 | 85 | 86 => "Snow",
        80..=82 => "Showers",
        95.. => "Thunderstorm",
        _ => "Cloudy",
    }
}

#[cfg(test)]
mod tests;
