//! App updates from GitHub Releases: the installer is downloaded over HTTPS and its SHA-256
//! is matched with the digest GitHub records for the asset before it is run.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicI64, Ordering};

use crate::i18n::t;
use sha2::{Digest, Sha256};

const RELEASES_API: &str = "https://api.github.com/repos/yosefdav1303/vestra-pm/releases/latest";
pub const RELEASES_PAGE: &str = "https://github.com/yosefdav1303/vestra-pm/releases/latest";
const RELEASES: &str = "https://github.com/yosefdav1303/vestra-pm/releases";
const DOWNLOAD_PREFIX: &str = "https://github.com/yosefdav1303/vestra-pm/releases/download/";
const INSTALLER_SUFFIX: &str = "_x64-setup.exe";
const LARGEST: u64 = 400 * 1024 * 1024;

/// Pre-release test builds are intentionally isolated from the public update channel.
pub fn prerelease() -> bool {
    !env!("CARGO_PKG_VERSION_PRE").is_empty()
}
fn enabled_for(prerelease: &str, store: bool) -> bool {
    prerelease.is_empty() && !store
}
/// The Store build is managed by the Store. Private pre-release builds require manually
/// installing a separately verified installer; neither may contact GitHub for updates.
pub fn enabled() -> bool {
    enabled_for(env!("CARGO_PKG_VERSION_PRE"), cfg!(feature = "store"))
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Info {
    pub latest: String,
    pub available: bool,
    /// The app can install it itself: Windows, a per-user install, an installer in the release.
    pub installable: bool,
    pub notes: String,
    pub page: String,
    /// 0 when the release page did not tell.
    pub size: u64,
    url: String,
    digest: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum State {
    #[default]
    Unchecked,
    Checking,
    Limited(i64),
    Known(Info),
    /// The check or the download failed; what was known before is kept.
    Failed(String, Option<Info>),
    Downloading(Info),
    /// The installer is running: the app closes so it can replace the files.
    Installing,
}

impl State {
    pub fn info(&self) -> Option<&Info> {
        match self {
            State::Known(info) | State::Downloading(info) => Some(info),
            State::Failed(_, info) => info.as_ref(),
            _ => None,
        }
    }

    pub fn busy(&self) -> bool {
        matches!(
            self,
            State::Checking | State::Downloading(_) | State::Installing
        )
    }
}

static STATE: Mutex<State> = Mutex::new(State::Unchecked);
/// When the last answer came in, and when to ask again by itself. 0 is never, and at once.
static LAST: AtomicI64 = AtomicI64::new(0);
static NEXT: AtomicI64 = AtomicI64::new(0);
/// How long the app waits between its own checks, and after one that failed.
const EVERY: i64 = 4 * 3600;
const RETRY: i64 = 15 * 60;

fn now() -> i64 {
    chrono::Local::now().timestamp()
}

pub fn last_check() -> Option<i64> {
    Some(LAST.load(Ordering::Relaxed)).filter(|at| *at > 0)
}

fn next_check(state: &State, now: i64) -> i64 {
    match state {
        State::Limited(retry) => *retry,
        State::Failed(..) => now + RETRY,
        _ => now + EVERY,
    }
}

/// Checks when it is time to, whichever window asks first, and says in how many seconds to
/// ask again.
pub fn keep_checking(changed: impl Fn() + Send + 'static) -> u64 {
    if !enabled() {
        return EVERY as u64;
    }
    let (now, next) = (now(), NEXT.load(Ordering::Relaxed));
    if now < next {
        // A clock set back must not put the next check off for long.
        return (next - now).min(EVERY) as u64;
    }
    let taken = NEXT.compare_exchange(next, now + RETRY, Ordering::Relaxed, Ordering::Relaxed);
    if taken.is_ok() && !read().busy() {
        look(changed);
    }
    RETRY as u64
}

pub fn read() -> State {
    STATE.lock().map(|state| state.clone()).unwrap_or_default()
}

fn set(state: State, changed: &impl Fn()) {
    if let Ok(mut held) = STATE.lock() {
        *held = state;
    }
    changed();
}

/// "v0.3.10" is [0, 3, 10]; a tail such as "-beta" is left out.
pub fn parse_version(text: &str) -> Option<Vec<u64>> {
    let core = text.trim().trim_start_matches(['v', 'V']);
    let core = core.split(['-', '+']).next()?;
    let parts = core
        .split('.')
        .map(|part| part.parse::<u64>().ok())
        .collect::<Option<Vec<_>>>()?;
    (!parts.is_empty()).then_some(parts)
}

pub fn is_newer(latest: &str, current: &str) -> bool {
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

/// The installer puts the app in `%LOCALAPPDATA%`; an install anywhere else is not replaced.
fn per_user_install() -> bool {
    let Some(local) = std::env::var_os("LOCALAPPDATA") else {
        return false;
    };
    std::env::current_exe().is_ok_and(|exe| exe.starts_with(PathBuf::from(local)))
}

pub fn describe(release: &serde_json::Value, current: &str) -> Info {
    let words = |key: &str| release[key].as_str().unwrap_or_default().to_owned();
    let tag = words("tag_name");
    let asset = release["assets"].as_array().and_then(|assets| {
        assets.iter().find(|asset| {
            asset["name"]
                .as_str()
                .is_some_and(|name| name.ends_with(INSTALLER_SUFFIX))
                && asset["browser_download_url"]
                    .as_str()
                    .is_some_and(|url| url.starts_with(DOWNLOAD_PREFIX))
        })
    });
    Info {
        latest: tag.trim_start_matches(['v', 'V']).to_owned(),
        available: is_newer(&tag, current),
        installable: cfg!(windows) && asset.is_some() && per_user_install(),
        notes: words("body"),
        page: words("html_url"),
        size: asset.and_then(|asset| asset["size"].as_u64()).unwrap_or(0),
        url: asset
            .and_then(|asset| asset["browser_download_url"].as_str())
            .unwrap_or_default()
            .to_owned(),
        digest: asset
            .and_then(|asset| asset["digest"].as_str())
            .map(str::to_owned),
    }
}

fn agent(seconds: u64) -> ureq::Agent {
    ureq::AgentBuilder::new()
        .user_agent(concat!("Vestra/", env!("CARGO_PKG_VERSION")))
        .timeout(std::time::Duration::from_secs(seconds))
        .build()
}

fn retry_time(now: i64, after: Option<&str>, reset: Option<&str>) -> i64 {
    let delay = after
        .and_then(|v| v.parse::<i64>().ok())
        .filter(|v| *v > 0)
        .or_else(|| {
            reset
                .and_then(|v| v.parse::<i64>().ok())
                .and_then(|v| v.checked_sub(now))
                .filter(|v| *v > 0)
        })
        .unwrap_or(3600);
    now + delay.clamp(60, 86400)
}

/// The release as GitHub's website shows it, in the shape of the API's answer. The API answers
/// 60 requests an hour for everyone behind one address; these pages have no such limit.
fn from_pages(releases: &str) -> Option<serde_json::Value> {
    let agent = ureq::AgentBuilder::new()
        .user_agent(concat!("Vestra/", env!("CARGO_PKG_VERSION")))
        .timeout(std::time::Duration::from_secs(20))
        .redirects(0)
        .build();
    let answer = agent.get(&format!("{releases}/latest")).call().ok()?;
    let tag = tag_of(answer.header("location")?)?;
    let assets = agent
        .get(&format!("{releases}/expanded_assets/{tag}"))
        .call()
        .ok()
        .and_then(|page| page.into_string().ok())
        .and_then(|page| installer_in(&page, &tag));
    Some(serde_json::json!({
        "tag_name": tag,
        "html_url": format!("{RELEASES}/tag/{tag}"),
        "assets": assets.into_iter().collect::<Vec<_>>(),
    }))
}

/// The version tag at the end of a release's address.
fn tag_of(address: &str) -> Option<String> {
    let (_, tag) = address.rsplit_once("/releases/tag/")?;
    let plain = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '-');
    (tag.chars().all(plain) && parse_version(tag).is_some()).then(|| tag.to_owned())
}

/// The installer in a release page's list of files, with the checksum shown beside it.
fn installer_in(page: &str, tag: &str) -> Option<serde_json::Value> {
    let folder = format!("/releases/download/{tag}/");
    page.split(&folder).skip(1).find_map(|rest| {
        let name = rest.split('"').next()?;
        let plain = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_');
        if !name.ends_with(INSTALLER_SUFFIX) || !name.chars().all(plain) {
            return None;
        }
        let digest = rest.split("sha256:").nth(1)?.get(..64)?;
        digest.chars().all(|c| c.is_ascii_hexdigit()).then(|| {
            serde_json::json!({
                "name": name,
                "browser_download_url": format!("{DOWNLOAD_PREFIX}{tag}/{name}"),
                "digest": format!("sha256:{digest}"),
            })
        })
    })
}

/// Asks the API, which also has the notes, and the website when the API does not answer.
fn latest() -> Result<State, String> {
    match from_api() {
        Ok(State::Known(info)) => Ok(State::Known(info)),
        refused => from_pages(RELEASES).map_or(refused, |release| {
            Ok(State::Known(describe(&release, env!("CARGO_PKG_VERSION"))))
        }),
    }
}

fn from_api() -> Result<State, String> {
    let response = agent(20)
        .get(RELEASES_API)
        .set("Accept", "application/vnd.github+json")
        .set("X-GitHub-Api-Version", "2022-11-28")
        .call();
    let release: serde_json::Value = match response {
        Ok(response) => response
            .into_json()
            .map_err(|_| "Could not read the release. Try again later.".to_owned())?,
        Err(ureq::Error::Status(code @ (403 | 429), response))
            if code == 429
                || response.header("retry-after").is_some()
                || response.header("x-ratelimit-remaining") == Some("0") =>
        {
            return Ok(State::Limited(retry_time(
                chrono::Local::now().timestamp(),
                response.header("retry-after"),
                response.header("x-ratelimit-reset"),
            )));
        }
        Err(ureq::Error::Status(code, _)) => {
            return Err(t("GitHub returned HTTP {code}. Try again later.")
                .replace("{code}", &code.to_string()));
        }
        Err(_) => return Err("Could not reach GitHub. Check your connection.".into()),
    };
    Ok(State::Known(describe(&release, env!("CARGO_PKG_VERSION"))))
}

/// Looks for a newer release because the user asked; `changed` is called when the answer is in.
pub fn check(changed: impl Fn() + Send + 'static) {
    if !enabled() || read().busy() {
        return;
    }
    set(State::Checking, &changed);
    look(changed);
}

fn look(changed: impl Fn() + Send + 'static) {
    std::thread::spawn(move || {
        let found = match latest() {
            Ok(state) => state,
            Err(error) => State::Failed(error, None),
        };
        NEXT.store(next_check(&found, now()), Ordering::Relaxed);
        LAST.store(now(), Ordering::Relaxed);
        if let Some(state) = settle(read(), found) {
            set(state, &changed);
        }
    });
}

/// What an answer makes of the state. An update that is already on its way goes on, and a
/// version found before is not forgotten when a later check fails.
fn settle(before: State, found: State) -> Option<State> {
    match before {
        State::Downloading(_) | State::Installing => None,
        State::Known(_) | State::Failed(_, Some(_)) if found.info().is_none() => None,
        _ => Some(found),
    }
}

fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

pub fn verify_download(bytes: &[u8], size: u64, digest: Option<&str>) -> Result<(), String> {
    if size > 0 && bytes.len() as u64 != size {
        return Err("The download is incomplete. Try again.".to_owned());
    }
    let expected = digest
        .and_then(|digest| digest.strip_prefix("sha256:"))
        .ok_or_else(|| "The release has no checksum, so it was not installed.".to_owned())?;
    if !sha256_hex(bytes).eq_ignore_ascii_case(expected) {
        return Err("The download does not match the release checksum.".to_owned());
    }
    Ok(())
}

fn fetch(info: &Info) -> Result<PathBuf, String> {
    let failed = || "Download failed. Try again.".to_owned();
    let response = agent(600).get(&info.url).call().map_err(|_| failed())?;
    let mut bytes = Vec::with_capacity(info.size as usize);
    response
        .into_reader()
        .take(LARGEST)
        .read_to_end(&mut bytes)
        .map_err(|_| failed())?;
    verify_download(&bytes, info.size, info.digest.as_deref())?;
    keep(&std::env::temp_dir(), &bytes)
}

const FOLDER: &str = "vestra-update";

/// Writes the installer as a new file in a new folder, so nothing already waiting in the shared
/// temporary folder is written over or run. Folders left by earlier updates are removed.
fn keep(temporary: &Path, bytes: &[u8]) -> Result<PathBuf, String> {
    for entry in std::fs::read_dir(temporary).into_iter().flatten().flatten() {
        let name = entry.file_name();
        let ours = name.to_str().and_then(|name| name.strip_prefix(FOLDER));
        let ours = ours.is_some_and(|rest| rest.chars().all(|c| c == '-' || c.is_ascii_digit()));
        if ours && entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
    let moment = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    let folder = temporary.join(format!("{FOLDER}-{}-{}", std::process::id(), moment.as_nanos()));
    std::fs::create_dir(&folder).map_err(|error| error.to_string())?;
    let installer = folder.join("Vestra-setup.exe");
    std::fs::File::create_new(&installer)
        .and_then(|mut file| file.write_all(bytes))
        .map_err(|error| error.to_string())?;
    Ok(installer)
}

/// Opens the installer so that on Windows nothing can change, move or delete it while the file
/// is held, and checks through that same file that it is still the release's.
fn hold(installer: &Path, info: &Info) -> Result<std::fs::File, String> {
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_SHARE_READ: u32 = 1;
        options.share_mode(FILE_SHARE_READ);
    }
    let mut file = options.open(installer).map_err(|error| error.to_string())?;
    let mut bytes = Vec::with_capacity(info.size as usize);
    (&mut file)
        .take(LARGEST)
        .read_to_end(&mut bytes)
        .map_err(|error| error.to_string())?;
    verify_download(&bytes, info.size, info.digest.as_deref())?;
    Ok(file)
}

/// Runs the installer without its pages and has it open Vestra again when it is done.
fn launch(installer: &Path, info: &Info) -> Result<(), String> {
    if !cfg!(windows) {
        return Err("In-app updates are only available on Windows.".to_owned());
    }
    let held = hold(installer, info)?;
    std::process::Command::new(installer)
        .args(["/P", "/R"])
        .spawn()
        .map_err(|error| error.to_string())?;
    // Held until the app closes, which it does now that the installer runs.
    std::mem::forget(held);
    Ok(())
}

/// Takes the update that is ready and marks it as on its way, in one step: of two presses, or
/// two windows, only one downloads.
fn claim(state: &mut State) -> Option<Info> {
    let (State::Known(info) | State::Failed(_, Some(info))) = &*state else {
        return None;
    };
    if !info.available || !info.installable {
        return None;
    }
    let info = info.clone();
    *state = State::Downloading(info.clone());
    Some(info)
}

/// Downloads the newer release and starts its installer. The state turns `Installing`
/// once the installer runs, and the app closes then.
pub fn install(changed: impl Fn() + Send + 'static) {
    if !enabled() {
        return;
    }
    let Some(info) = STATE.lock().ok().and_then(|mut state| claim(&mut state)) else {
        return;
    };
    changed();
    std::thread::spawn(move || {
        let state = match fetch(&info).and_then(|installer| launch(&installer, &info)) {
            Ok(()) => State::Installing,
            Err(error) => State::Failed(error, Some(info)),
        };
        set(state, &changed);
    });
}

/// A release's Markdown as titled groups of plain lines.
pub fn notes(markdown: &str) -> Vec<(String, Vec<String>)> {
    let mut groups: Vec<(String, Vec<String>)> = Vec::new();
    let mut fence = 0;
    for raw in markdown.lines() {
        let line = raw.trim();
        let ticks = line.chars().take_while(|c| *c == '`').count();
        if ticks >= 3 {
            if fence == 0 {
                fence = ticks;
            } else if ticks >= fence {
                fence = 0;
            }
            continue;
        }
        if fence > 0 || line.is_empty() || (line.len() >= 3 && line.chars().all(|c| c == '-')) {
            continue;
        }
        let hashes = line.chars().take_while(|c| *c == '#').count();
        if (1..=6).contains(&hashes) && line[hashes..].starts_with(' ') {
            let title = plain(&line[hashes..]);
            groups.push((
                if title.is_empty() {
                    "Highlights".to_owned()
                } else {
                    title
                },
                Vec::new(),
            ));
            continue;
        }
        let item = plain(bullet(line));
        if item.is_empty() {
            continue;
        }
        if groups.is_empty() {
            groups.push(("Highlights".to_owned(), Vec::new()));
        }
        if let Some((_, items)) = groups.last_mut() {
            items.push(item);
        }
    }
    groups.retain(|(_, items)| !items.is_empty());
    groups
}

fn bullet(line: &str) -> &str {
    for mark in ["- ", "* ", "+ "] {
        if let Some(rest) = line.strip_prefix(mark) {
            return rest;
        }
    }
    let digits = line.chars().take_while(char::is_ascii_digit).count();
    let rest = &line[digits..];
    if digits > 0 && (rest.starts_with(". ") || rest.starts_with(") ")) {
        return &rest[2..];
    }
    line
}

/// Drops images and the marks of links, code and emphasis.
fn plain(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(open) = rest.find('[') {
        let image = open > 0 && rest[..open].ends_with('!');
        let Some(close) = rest[open..].find("](").map(|at| at + open) else {
            break;
        };
        let Some(end) = rest[close..].find(')').map(|at| at + close) else {
            break;
        };
        out.push_str(&rest[..open - usize::from(image)]);
        if !image {
            out.push_str(&rest[open + 1..close]);
        }
        rest = &rest[end + 1..];
    }
    out.push_str(rest);
    out.replace("**", "")
        .replace("__", "")
        .replace(['`', '*'], "")
        .trim()
        .to_owned()
}

#[cfg(test)]
#[path = "update_tests.rs"]
mod tests;
