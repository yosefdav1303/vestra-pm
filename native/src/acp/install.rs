//! Getting a provider's connector onto this computer and keeping it current. A download goes
//! into a folder of its own and replaces the working one only when it is whole and has started.

use super::*;
use std::io::Read;
use std::sync::RwLock;

const TRIES: usize = 3;
const PAUSE: Duration = Duration::from_secs(if cfg!(test) { 0 } else { 2 });

/// The npm package and the release this version of Vestra was tested with.
fn package(provider: &str) -> Option<(&'static str, &'static str)> {
    let known = match provider {
        "chatgpt" => CODEX_PACKAGE,
        "claude" => CLAUDE_PACKAGE,
        _ => return None,
    };
    known.rsplit_once('@')
}

/// The provider's own program inside the connector. npm leaves it out without an error when
/// only that download fails. The processor is npm's choice, since Node.js can differ from Vestra.
pub(super) fn platform_program(home: &Path, provider: &str) -> Option<PathBuf> {
    let os = match std::env::consts::OS {
        "windows" => "win32",
        "macos" => "darwin",
        other => other,
    };
    let (scope, prefix, name) = match provider {
        "chatgpt" => ("@openai", format!("codex-{os}-"), "codex"),
        _ => (
            "@anthropic-ai",
            format!("claude-agent-sdk-{os}-"),
            "claude",
        ),
    };
    let file = format!("{name}{}", std::env::consts::EXE_SUFFIX);
    let modules = home.join("node_modules");
    let inside = |parts: &str| modules.join(parts).join("node_modules").join(scope);
    [
        modules.join(scope),
        inside("@openai/codex"),
        inside("@anthropic-ai/claude-agent-sdk"),
        inside("@agentclientprotocol/codex-acp"),
        inside("@agentclientprotocol/claude-agent-acp"),
    ]
    .into_iter()
    .filter_map(|scope| std::fs::read_dir(scope).ok())
    .flat_map(|entries| entries.flatten())
    .filter(|entry| entry.file_name().to_string_lossy().starts_with(&prefix))
    .find_map(|entry| find_file(&entry.path(), &file, 4))
}

fn find_file(dir: &Path, name: &str, deep: usize) -> Option<PathBuf> {
    let direct = dir.join(name);
    if std::fs::metadata(&direct).is_ok_and(|about| about.is_file() && about.len() > 0) {
        return Some(direct);
    }
    if deep == 0 {
        return None;
    }
    std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .find_map(|entry| find_file(&entry.path(), name, deep - 1))
}

pub fn installed(root: &Path, provider: &str) -> bool {
    agent(root, provider).is_some()
        && (package(provider).is_none()
            || platform_program(&root.join(provider), provider).is_some())
}

/// A download that was cut short: the connector is there without the provider's program.
pub fn half_installed(root: &Path, provider: &str) -> bool {
    agent(root, provider).is_some() && !installed(root, provider)
}

/// The release in use, read from the connector itself.
pub fn version(root: &Path, provider: &str) -> Option<String> {
    let file = root
        .join(provider)
        .join("node_modules")
        .join(package(provider)?.0)
        .join("package.json");
    let about: Value = serde_json::from_slice(&std::fs::read(file).ok()?).ok()?;
    about["version"].as_str().map(str::to_owned)
}

/// Only plain releases count. The words also end up on npm's command line.
pub(super) fn parts(version: &str) -> Option<[u64; 3]> {
    let mut numbers = version.split('.').map(|part| {
        part.bytes()
            .all(|byte| byte.is_ascii_digit())
            .then(|| part.parse().ok())
            .flatten()
    });
    let found = [numbers.next()??, numbers.next()??, numbers.next()??];
    numbers.next().is_none().then_some(found)
}

pub(super) fn is_newer(offered: &str, held: Option<&str>) -> bool {
    parts(offered).is_some_and(|offered| held.and_then(parts).is_none_or(|held| offered > held))
}

fn registry() -> String {
    ["npm_config_registry", "NPM_CONFIG_REGISTRY"]
        .iter()
        .find_map(|name| std::env::var(name).ok())
        .filter(|url| url.starts_with("https://") || url.starts_with("http://"))
        .unwrap_or_else(|| "https://registry.npmjs.org".to_owned())
}

pub(super) fn newest_at(registry: &str, provider: &str) -> Result<String, String> {
    let (name, _) = package(provider).ok_or(errors::REGISTRY)?;
    let url = format!("{}/{name}/latest", registry.trim_end_matches('/'));
    ureq::get(&url)
        .timeout(Duration::from_secs(15))
        .call()
        .ok()
        .and_then(|response| response.into_json::<Value>().ok())
        .and_then(|about| about["version"].as_str().map(str::to_owned))
        .filter(|version| parts(version).is_some())
        .ok_or_else(|| errors::REGISTRY.to_owned())
}

/// The newest release when it is newer than the one in use.
pub fn newer(root: &Path, provider: &str) -> Result<Option<String>, String> {
    if package(provider).is_none() {
        return Ok(None);
    }
    let newest = newest_at(&registry(), provider)?;
    Ok(is_newer(&newest, version(root, provider).as_deref()).then_some(newest))
}

type Gate = Arc<RwLock<()>>;
static GATES: LazyLock<Mutex<HashMap<String, Gate>>> = LazyLock::new(Default::default);

/// Everything that runs a connector holds this for reading, so its folder is swapped only
/// when nothing uses it.
pub(super) fn gate(root: &Path, provider: &str) -> Gate {
    GATES
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .entry(ask_client_key(root, provider))
        .or_default()
        .clone()
}

/// Windows refuses to move a folder for a moment after its programs end.
fn rename(from: &Path, to: &Path) -> Result<(), String> {
    let deadline = Instant::now() + Duration::from_secs(if cfg!(test) { 3 } else { 20 });
    loop {
        match std::fs::rename(from, to) {
            Ok(()) => return Ok(()),
            Err(error) if Instant::now() > deadline => return Err(error.to_string()),
            Err(_) => std::thread::sleep(Duration::from_millis(250)),
        }
    }
}

fn set_aside(root: &Path, provider: &str) -> Vec<PathBuf> {
    let prefix = format!(".{provider}.old");
    std::fs::read_dir(root)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.file_name().to_string_lossy().starts_with(&prefix))
        .map(|entry| entry.path())
        .collect()
}

/// Puts the new folder in place. Windows refuses to move it for as long as another program,
/// such as a virus scanner, reads a file in it, but the files can still be copied.
fn settle(staged: &Path, home: &Path) -> Result<(), String> {
    rename(staged, home).or_else(|refused| {
        if !cfg!(windows) {
            return Err(refused);
        }
        copy_folder(staged, home).map_err(|_| {
            remove(home);
            refused
        })
    })
}

/// npm's starters come last. A folder without them does not count as a connector, so a copy
/// that was cut short is downloaded again.
pub(super) fn copy_folder(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    let mut entries = std::fs::read_dir(from)?.collect::<Result<Vec<_>, _>>()?;
    entries.sort_by_key(|entry| entry.file_name() == ".bin");
    for entry in entries {
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_folder(&entry.path(), &target)?;
        } else {
            std::fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

fn swap(root: &Path, provider: &str, staged: &Path) -> Result<(), String> {
    let home = root.join(provider);
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |time| time.as_millis());
    let old = root.join(format!(".{provider}.old-{stamp}"));
    let had = home.exists();
    if had {
        rename(&home, &old)?;
    }
    if let Err(error) = settle(staged, &home) {
        if had {
            rename(&old, &home)?;
        }
        return Err(error);
    }
    Ok(())
}

/// Brings back the connector that was set aside when Vestra closed in the middle of a swap.
pub fn recover(root: &Path, provider: &str) {
    let home = root.join(provider);
    let aside = set_aside(root, provider);
    if home.exists() || aside.is_empty() {
        return;
    }
    let Ok(_lock) = acquire_install_file_lock(root, provider) else {
        return;
    };
    if let Some(last) = aside.iter().max() {
        let _ = std::fs::rename(last, &home);
    }
}

fn clear(root: &Path, provider: &str) {
    // Without a connector in place, the one set aside is the only copy left.
    if root.join(provider).exists() {
        for old in set_aside(root, provider) {
            remove(&old);
        }
    }
    remove(&root.join(format!(".{provider}.new")));
}

/// A program that just ended, or a virus scanner, can hold a file for a moment. Without
/// another try the download would keep its 170 MB until the next update.
fn remove(folder: &Path) {
    for _ in 0..12 {
        if !folder.exists() || std::fs::remove_dir_all(folder).is_ok() {
            return;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
}

/// Downloads beside the working connector, tries the result, then swaps the two. `fetch` fills
/// a folder and `trial` starts what is in it. Any failure leaves the working one as it was.
pub(super) fn place<T>(
    root: &Path,
    provider: &str,
    cancelled: &dyn Fn() -> bool,
    fetch: &dyn Fn(&Path) -> Result<(), String>,
    trial: &dyn Fn(&Path) -> Result<T, String>,
) -> Result<T, String> {
    recover(root, provider);
    let _guard = Installing::begin(provider).ok_or(errors::BUSY)?;
    let _file_lock = acquire_install_file_lock(root, provider)?;
    clear(root, provider);
    let stage = root.join(format!(".{provider}.new"));
    let result = (|| {
        download(&stage, provider, cancelled, fetch)?;
        let tried = trial(&stage)?;
        let gate = gate(root, provider);
        let deadline = Instant::now() + Duration::from_secs(600);
        let _alone = loop {
            match gate.try_write() {
                Ok(alone) => break alone,
                Err(std::sync::TryLockError::Poisoned(alone)) => break alone.into_inner(),
                Err(_) if cancelled() => return Err(errors::CANCELLED.to_owned()),
                Err(_) if Instant::now() > deadline => return Err(errors::BUSY.to_owned()),
                Err(_) => std::thread::sleep(Duration::from_millis(200)),
            }
        };
        drop_ask_clients(provider);
        swap(root, provider, &stage.join(provider))?;
        Ok(tried)
    })();
    clear(root, provider);
    result
}

fn download(
    stage: &Path,
    provider: &str,
    cancelled: &dyn Fn() -> bool,
    fetch: &dyn Fn(&Path) -> Result<(), String>,
) -> Result<(), String> {
    let home = stage.join(provider);
    let mut last = errors::INCOMPLETE.to_owned();
    for attempt in 0..TRIES {
        if cancelled() {
            return Err(errors::CANCELLED.to_owned());
        }
        if attempt > 0 {
            std::thread::sleep(PAUSE);
        }
        // npm keeps what it already downloaded in the cache, so another try continues there.
        let _ = std::fs::remove_dir_all(home.join("node_modules"));
        let _ = std::fs::remove_file(home.join("package-lock.json"));
        let _ = std::fs::remove_file(home.join("package.json"));
        std::fs::create_dir_all(&home).map_err(|error| error.to_string())?;
        last = match fetch(&home) {
            Ok(()) if installed(stage, provider) => {
                let _ = std::fs::remove_dir_all(home.join(".npm-cache"));
                return Ok(());
            }
            Ok(()) => errors::INCOMPLETE.to_owned(),
            Err(error) if errors::offline(&error) => errors::OFFLINE.to_owned(),
            Err(error) if error == errors::INCOMPLETE || errors::in_use(&error) => error,
            Err(error) => return Err(error),
        };
    }
    Err(last)
}

fn install_npm(home: &Path, package: &str, cancelled: &dyn Fn() -> bool) -> Result<(), String> {
    let npm = on_path("npm").ok_or(errors::NO_NODE)?;
    let mut command = Command::new(npm);
    command
        // A user's own npm settings can leave optional packages out, and the provider's
        // program is one of them.
        .args(["install", "--no-audit", "--no-fund", "--include=optional"])
        .arg("--prefix")
        .arg(home)
        .arg("--cache")
        .arg(home.join(".npm-cache"))
        .arg(package)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    quiet(&mut command);
    let mut child = command.spawn().map_err(|error| error.to_string())?;
    adopt(&child);
    let tree = Tree::hold(&child);
    let stderr = child.stderr.take();
    let words = std::thread::spawn(move || {
        let mut words = Vec::new();
        if let Some(mut stderr) = stderr {
            let _ = stderr.read_to_end(&mut words);
        }
        String::from_utf8_lossy(&words).into_owned()
    });
    let status = loop {
        if cancelled() {
            tree.kill();
            let _ = child.kill();
            let _ = child.wait();
            return Err(errors::CANCELLED.to_owned());
        }
        match child.try_wait().map_err(|error| error.to_string())? {
            Some(status) => break status,
            None => std::thread::sleep(Duration::from_millis(150)),
        }
    };
    if status.success() {
        return Ok(());
    }
    let words = words.join().unwrap_or_default();
    Err(words
        .lines()
        .map(|line| line.trim_start_matches("npm error").trim_start_matches("npm ERR!"))
        .collect::<Vec<_>>()
        .join("\n"))
}

fn fetch_release(
    home: &Path,
    provider: &str,
    release: &str,
    cancelled: &dyn Fn() -> bool,
) -> Result<(), String> {
    match package(provider) {
        Some((name, _)) => install_npm(home, &format!("{name}@{release}"), cancelled),
        None => install_agy(home, cancelled),
    }
}

/// Installs the newest release, or the one named in the code when the newest cannot be found
/// or does not start here.
fn install(root: &Path, provider: &str, cancelled: &dyn Fn() -> bool) -> Result<AiStatus, String> {
    let mut releases = vec![String::new()];
    if let Some((_, known)) = package(provider) {
        if !has_node() {
            return Err(errors::NO_NODE.to_owned());
        }
        releases = newest_at(&registry(), provider)
            .ok()
            .filter(|newest| is_newer(newest, Some(known)))
            .into_iter()
            .chain([known.to_owned()])
            .collect();
    }
    let started = std::cell::Cell::new(true);
    let mut last = String::new();
    for release in &releases {
        let outcome = place(
            root,
            provider,
            cancelled,
            &|home| fetch_release(home, provider, release, cancelled),
            &|stage| {
                started.set(false);
                let status = status(stage, provider)?;
                started.set(true);
                Ok(status)
            },
        );
        match outcome {
            Err(error) if !started.replace(true) => last = error,
            outcome => return outcome,
        }
    }
    Err(last)
}

/// Replaces a working connector with `release` when that one starts and, for a signed-in
/// account, still lists its models. The working one keeps answering until then.
pub fn renew(root: &Path, slot: &Slot, release: &str) -> Result<AiStatus, String> {
    let provider = slot.provider.as_str();
    let cancelled = || slot.cancel.load(Ordering::SeqCst);
    let signed = status(root, provider).is_ok_and(|status| status.signed_in);
    place(
        root,
        provider,
        &cancelled,
        &|home| fetch_release(home, provider, release, &cancelled),
        &|stage| {
            match status(stage, provider) {
                Ok(now) if !signed || now.signed_in && !now.models.is_empty() => Ok(now),
                Err(error) if errors::offline(&error) => Err(errors::OFFLINE.to_owned()),
                _ => Err(errors::KEPT.to_owned()),
            }
        },
    )
}

/// A press of Connect or an update that has not finished yet.
#[derive(Clone)]
pub struct Connecting {
    provider: String,
    renews: bool,
    cancel: Arc<AtomicBool>,
}

static CONNECTING: Mutex<Vec<Connecting>> = Mutex::new(Vec::new());

pub struct Slot(Connecting);

impl std::ops::Deref for Slot {
    type Target = Connecting;

    fn deref(&self) -> &Connecting {
        &self.0
    }
}

impl Connecting {
    fn begin(provider: &str, renews: bool) -> Option<Slot> {
        let mut running = CONNECTING.lock().ok()?;
        if running.iter().any(|held| held.provider == provider) {
            return None;
        }
        let held = Self {
            provider: provider.to_owned(),
            renews,
            cancel: Arc::new(AtomicBool::new(false)),
        };
        running.push(held.clone());
        Some(Slot(held))
    }
}

impl Drop for Slot {
    fn drop(&mut self) {
        if let Ok(mut running) = CONNECTING.lock() {
            running.retain(|held| held.provider != self.provider);
        }
    }
}

fn running(provider: &str, renews: bool) -> bool {
    CONNECTING.lock().is_ok_and(|running| {
        running
            .iter()
            .any(|held| held.provider == provider && held.renews == renews)
    })
}

pub fn connecting(provider: &str) -> bool {
    running(provider, false)
}

/// A newer release is on its way while the current one keeps answering.
pub fn renewing(provider: &str) -> bool {
    running(provider, true)
}

/// Stops a connection or an update at whatever step it is.
pub fn cancel(provider: &str) {
    if let Ok(running) = CONNECTING.lock() {
        for held in running.iter().filter(|held| held.provider == provider) {
            held.cancel.store(true, Ordering::SeqCst);
        }
    }
    cancel_login(Some(provider));
}

/// Whether a connection or an update runs, also one that a thread began a moment ago.
pub fn working() -> bool {
    CONNECTING.lock().is_ok_and(|running| !running.is_empty())
}

/// Reserves a connection, or an update of one, before the work starts. A page that looks
/// before the thread is running must not find the card idle.
pub fn begin(provider: &str, renews: bool) -> Option<Slot> {
    Connecting::begin(provider, renews)
}

/// Everything behind one press of Connect: download, check, one sign-in, check again.
pub fn connect(root: &Path, slot: &Slot) -> Result<AiStatus, String> {
    let provider = slot.provider.as_str();
    let cancelled = || slot.cancel.load(Ordering::SeqCst);
    recover(root, provider);
    let mut now = if installed(root, provider) {
        match status(root, provider) {
            // The program is there but does not run, so its download was cut short.
            Err(error) if error == errors::STOPPED => install(root, provider, &cancelled)?,
            other => other?,
        }
    } else {
        install(root, provider, &cancelled)?
    };
    if cancelled() {
        return Err(errors::CANCELLED.to_owned());
    }
    if !now.signed_in {
        login(root, provider, &cancelled)?;
        now = status(root, provider)?;
    }
    if now.signed_in {
        Ok(now)
    } else {
        Err(errors::LOGIN_UNFINISHED.to_owned())
    }
}
