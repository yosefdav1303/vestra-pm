//! Jalur langganan: Vestra berbicara ACP (Agent Client Protocol) dengan agen
//! resmi tiap penyedia. Agen itu yang login dan menyimpan kredensialnya
//! sendiri; Vestra tidak pernah melihatnya.
//!
//! Agen dipasang ke `<app data>/ai/<penyedia>/` lewat tombol Install:
//! - ChatGPT, Claude: paket npm (butuh Node.js di komputer).
//! - Antigravity: arsip resmi Google, diperiksa SHA-256 sebelum dibuka.

use serde::Serialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

const CODEX_PACKAGE: &str = "@agentclientprotocol/codex-acp@2.12.1";
const CLAUDE_PACKAGE: &str = "@agentclientprotocol/claude-agent-acp@0.113.0";

/// Variabel yang membuat agen memakai (dan menagih) API key, bukan langganan.
pub(crate) const API_KEY_ENV: [&str; 6] = [
    "OPENAI_API_KEY",
    "CODEX_API_KEY",
    "ANTHROPIC_API_KEY",
    "ANTHROPIC_AUTH_TOKEN",
    "GEMINI_API_KEY",
    "GOOGLE_API_KEY",
];

const SIGN_IN_FIRST: &str = "Sign in first: Settings → AI provider → Sign in";

pub(crate) fn find_program(name: &str, path: &str) -> Option<PathBuf> {
    let extensions: &[&str] = if cfg!(windows) {
        &[".exe", ".cmd", ".bat"]
    } else {
        &[""]
    };
    std::env::split_paths(path)
        .flat_map(|dir| {
            extensions
                .iter()
                .map(move |extension| dir.join(format!("{name}{extension}")))
        })
        .find(|candidate| candidate.is_file())
}

fn user_home() -> Option<PathBuf> {
    std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from)
}

/// Folder tempat Node.js dan program penyedia biasa terpasang. PATH milik
/// Vestra dibaca saat Vestra dibuka, jadi program yang dipasang sesudahnya
/// (atau PATH yang hanya diatur di terminal) tidak terlihat tanpa daftar ini.
pub(crate) fn usual_dirs(
    home: Option<&Path>,
    var: impl Fn(&str) -> Option<PathBuf>,
) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if cfg!(windows) {
        for key in ["ProgramFiles", "ProgramFiles(x86)"] {
            dirs.extend(var(key).map(|dir| dir.join("nodejs")));
        }
        dirs.extend(var("APPDATA").map(|dir| dir.join("npm")));
        if let Some(local) = var("LOCALAPPDATA") {
            dirs.push(local.join("Programs").join("nodejs"));
            dirs.push(local.join("Programs").join("Antigravity").join("bin"));
            dirs.push(local.join("Volta").join("bin"));
        }
        dirs.extend(var("NVM_SYMLINK"));
    } else {
        dirs.extend(["/usr/local/bin", "/opt/homebrew/bin"].map(PathBuf::from));
    }
    if let Some(home) = home {
        dirs.push(home.join(".local").join("bin"));
        dirs.push(home.join(".volta").join("bin"));
        dirs.push(home.join(".npm-global").join("bin"));
    }
    dirs
}

/// PATH proses ditambah folder pemasangan yang biasa.
fn search_path() -> std::ffi::OsString {
    let inherited = std::env::var_os("PATH").unwrap_or_default();
    let dirs = std::env::split_paths(&inherited).chain(usual_dirs(user_home().as_deref(), |key| {
        std::env::var_os(key).map(PathBuf::from)
    }));
    std::env::join_paths(dirs).unwrap_or(inherited)
}

pub(crate) fn on_path(name: &str) -> Option<PathBuf> {
    find_program(name, &search_path().to_string_lossy())
}

/// Program penyedia ini sudah ada di komputer, di luar Vestra: programnya
/// ditemukan, atau folder datanya ada di folder pengguna.
pub(crate) fn detected_in(provider: &str, home: Option<&Path>, path: &str) -> bool {
    let (programs, folders): (&[&str], &[&str]) = match provider {
        "chatgpt" => (&["codex"], &[".codex"]),
        "claude" => (&["claude"], &[".claude"]),
        _ => (
            &["antigravity", "agy"],
            &[".antigravity", ".gemini/antigravity"],
        ),
    };
    programs
        .iter()
        .any(|name| find_program(name, path).is_some())
        || home.is_some_and(|home| folders.iter().any(|folder| home.join(folder).is_dir()))
}

pub fn detected(provider: &str) -> bool {
    detected_in(
        provider,
        user_home().as_deref(),
        &search_path().to_string_lossy(),
    )
}

pub fn has_node() -> bool {
    on_path("node").is_some() && on_path("npm").is_some()
}

fn quiet_env(command: &mut Command) {
    // Agen npm adalah skrip yang memanggil `node`; ia harus menemukannya
    // walau Node.js dipasang setelah Vestra dibuka.
    command.env("PATH", search_path());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
}

/// Proses sekali jalan ikut mati bila worker pembuatnya berakhir. Ini tidak
/// dipakai untuk agent pooled: di Linux PDEATHSIG mengikat anak ke thread,
/// bukan proses Vestra, sehingga pool akan terbunuh saat worker idle retire.
pub(crate) fn quiet(command: &mut Command) {
    quiet_env(command);
    #[cfg(target_os = "linux")]
    unsafe {
        use std::os::unix::process::CommandExt;
        command.pre_exec(|| {
            libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL);
            Ok(())
        });
    }
}

fn quiet_persistent(command: &mut Command) {
    quiet_env(command);
}

/// Windows: satu Job untuk semua anak proses, ditutup (dan anak-anaknya
/// dimatikan) saat Vestra berakhir dengan cara apa pun.
#[cfg(windows)]
pub(crate) fn adopt(child: &Child) {
    use std::os::windows::io::AsRawHandle;
    use std::sync::OnceLock;
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_BREAKAWAY_OK,
        JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
        JobObjectExtendedLimitInformation, SetInformationJobObject,
    };
    static JOB: OnceLock<Option<isize>> = OnceLock::new();
    let job = JOB.get_or_init(|| unsafe {
        let job = CreateJobObjectW(None, None).ok()?;
        let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        // Browser yang dibuka agen untuk login meminta keluar dari Job; tanpa
        // izin ini Windows menolak menjalankannya dan halaman login tidak muncul.
        limits.BasicLimitInformation.LimitFlags =
            JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE | JOB_OBJECT_LIMIT_BREAKAWAY_OK;
        SetInformationJobObject(
            job,
            JobObjectExtendedLimitInformation,
            std::ptr::from_ref(&limits).cast(),
            std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
        )
        .ok()?;
        Some(job.0 as isize)
    });
    if let Some(job) = job {
        unsafe {
            let _ = AssignProcessToJobObject(
                HANDLE(*job as *mut _),
                HANDLE(child.as_raw_handle().cast()),
            );
        }
    }
}

#[cfg(not(windows))]
pub(crate) fn adopt(_child: &Child) {}

/// Login yang sedang berjalan per penyedia, dengan tanda batalnya.
static LOGINS: Mutex<Vec<(String, Arc<AtomicBool>)>> = Mutex::new(Vec::new());

pub fn finish_sign_in(provider: &str) {
    if let Ok(mut states) = SIGN_IN_STATES.lock() {
        if let Some(state) = states.get_mut(provider) {
            state.done = true;
        }
    }
}

pub fn sign_in_waiting(provider: &str) -> bool {
    SIGN_IN_STATES
        .lock()
        .ok()
        .and_then(|states| states.get(provider).map(|state| state.waiting))
        .unwrap_or(false)
}

pub fn signing_in(provider: &str) -> bool {
    LOGINS
        .lock()
        .is_ok_and(|running| running.iter().any(|(name, _)| name == provider))
}

/// Batalkan login yang berjalan (semua penyedia bila `None`).
pub fn cancel_login(provider: Option<&str>) {
    if let Ok(running) = LOGINS.lock() {
        for (name, cancel) in running.iter() {
            if provider.is_none_or(|wanted| wanted == name) {
                cancel.store(true, Ordering::SeqCst);
            }
        }
    }
}

struct LoginSlot(String, Arc<AtomicBool>);

impl LoginSlot {
    fn begin(provider: &str) -> Option<Self> {
        let mut running = LOGINS.lock().ok()?;
        if running.iter().any(|(name, _)| name == provider) {
            return None;
        }
        let cancel = Arc::new(AtomicBool::new(false));
        running.push((provider.to_string(), cancel.clone()));
        Some(Self(provider.to_string(), cancel))
    }

    fn cancelled(&self) -> bool {
        self.1.load(Ordering::SeqCst)
    }
}

impl Drop for LoginSlot {
    fn drop(&mut self) {
        if let Ok(mut running) = LOGINS.lock() {
            running.retain(|(name, _)| name != &self.0);
        }
    }
}

pub(crate) struct Agent {
    pub(crate) program: PathBuf,
    pub(crate) args: Vec<&'static str>,
}

pub(crate) fn npm_bin(home: &Path, name: &str) -> PathBuf {
    let file = if cfg!(windows) {
        format!("{name}.cmd")
    } else {
        name.to_string()
    };
    home.join("node_modules").join(".bin").join(file)
}

/// Agen ACP yang terpasang untuk penyedia ini, bila ada.
fn agent(root: &Path, provider: &str) -> Option<Agent> {
    let home = root.join(provider);
    let (program, args) = match provider {
        "chatgpt" => (npm_bin(&home, "codex-acp"), vec![]),
        "claude" => (npm_bin(&home, "claude-agent-acp"), vec![]),
        _ if cfg!(windows) => (home.join("agy_acp_server.exe"), vec![]),
        _ => (home.join("agy_acp_server.par"), vec!["--uid="]),
    };
    program.is_file().then_some(Agent { program, args })
}

pub fn installed(root: &Path, provider: &str) -> bool {
    agent(root, provider).is_some()
}

/// Program `claude` yang ikut di dalam paket agen Claude; dipakai untuk login.
fn bundled_claude(root: &Path) -> Option<PathBuf> {
    let scope = root.join("claude/node_modules/@anthropic-ai");
    let file = if cfg!(windows) {
        "claude.exe"
    } else {
        "claude"
    };
    std::fs::read_dir(scope)
        .ok()?
        .flatten()
        .filter(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .starts_with("claude-agent-sdk-")
        })
        .map(|entry| entry.path().join(file))
        .find(|path| path.is_file())
}

fn agy_archive() -> Option<(&'static str, &'static str)> {
    if cfg!(all(windows, target_arch = "x86_64")) {
        Some((
            "windows/agy-acp-server-1.5.2-windows-x86_64.zip",
            "5cbadd4f4df698572473d8890fc26ec2dc1724501f06e3a963941daec2bd21d6",
        ))
    } else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        Some((
            "linux/agy-acp-server-1.5.2-linux-x86_64.zip",
            "99dd8612450805011619d7b8447ce374c289e00549d8557f36790e1dd6256852",
        ))
    } else {
        None
    }
}

/// Jalur langganan bisa dipasang di komputer ini.
pub fn supported(provider: &str) -> bool {
    provider != "antigravity" || agy_archive().is_some()
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn install_npm(home: &Path, package: &str) -> Result<(), String> {
    let npm = on_path("npm").ok_or("Node.js is not installed")?;
    std::fs::create_dir_all(home).map_err(|error| error.to_string())?;
    let mut command = Command::new(npm);
    command
        .args(["install", "--no-audit", "--no-fund", "--prefix"])
        .arg(home)
        // Cache npm ikut di folder ini dan dibuang setelah selesai, supaya
        // tidak ada sisa unduhan di luar data Vestra.
        .arg("--cache")
        .arg(home.join(".npm-cache"))
        .arg(package)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    quiet(&mut command);
    let output = command.spawn().and_then(|child| {
        adopt(&child);
        child.wait_with_output()
    });
    let _ = std::fs::remove_dir_all(home.join(".npm-cache"));
    let output = output.map_err(|error| error.to_string())?;
    if output.status.success() {
        return Ok(());
    }
    let detail = String::from_utf8_lossy(&output.stderr);
    let tail: String = detail
        .trim()
        .lines()
        .rev()
        .take(4)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect::<Vec<_>>()
        .join("\n");
    Err(format!("Install failed.\n{tail}"))
}

/// Persen unduhan arsip Antigravity yang sedang berjalan.
static AGY_PERCENT: AtomicU8 = AtomicU8::new(0);

/// Persen unduhan selama pemasangan; hanya Antigravity yang melaporkannya.
pub fn install_percent(provider: &str) -> Option<u8> {
    (provider == "antigravity" && installing(provider)).then(|| AGY_PERCENT.load(Ordering::Relaxed))
}

fn install_agy(home: &Path) -> Result<(), String> {
    let (path, sha256) = agy_archive().ok_or("Antigravity is not available for this computer")?;
    std::fs::create_dir_all(home).map_err(|error| error.to_string())?;
    let archive = home.join("download.zip");
    let url = format!("https://dl.google.com/agy-extensions/releases/{path}");
    let response = ureq::get(&url).call().map_err(|error| error.to_string())?;
    let total = response
        .header("content-length")
        .and_then(|length| length.parse::<u64>().ok())
        .unwrap_or(0);
    let mut reader = response.into_reader();
    let mut hasher = Sha256::new();
    let mut done = 0u64;
    AGY_PERCENT.store(0, Ordering::Relaxed);
    {
        let mut file = std::fs::File::create(&archive).map_err(|error| error.to_string())?;
        let mut chunk = vec![0u8; 64 * 1024];
        loop {
            let read =
                std::io::Read::read(&mut reader, &mut chunk).map_err(|error| error.to_string())?;
            if read == 0 {
                break;
            }
            hasher.update(&chunk[..read]);
            file.write_all(&chunk[..read])
                .map_err(|error| error.to_string())?;
            done += read as u64;
            if total > 0 {
                AGY_PERCENT.store((done * 100 / total).min(100) as u8, Ordering::Relaxed);
            }
        }
    }
    if hex(&hasher.finalize()) != sha256 {
        let _ = std::fs::remove_file(&archive);
        return Err("The download did not match the published checksum".to_string());
    }
    let result = std::fs::File::open(&archive)
        .map_err(|error| error.to_string())
        .and_then(|file| {
            zip::ZipArchive::new(file)
                .and_then(|mut zip| zip.extract(home))
                .map_err(|error| error.to_string())
        });
    let _ = std::fs::remove_file(&archive);
    result
}

/// Penyedia yang sedang dipasang; pemasangan kedua untuk penyedia yang sama
/// ditolak supaya dua proses tidak menulis folder yang sama.
static INSTALLING: Mutex<Vec<String>> = Mutex::new(Vec::new());

struct Installing(String);

impl Installing {
    fn begin(provider: &str) -> Option<Self> {
        let mut running = INSTALLING.lock().ok()?;
        if running.iter().any(|name| name == provider) {
            return None;
        }
        running.push(provider.to_string());
        Some(Self(provider.to_string()))
    }
}

impl Drop for Installing {
    fn drop(&mut self) {
        if let Ok(mut running) = INSTALLING.lock() {
            running.retain(|name| name != &self.0);
        }
    }
}

struct InstallFileLock(PathBuf);

impl Drop for InstallFileLock {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// Lock file lintas proses. Single-instance menutup kasus umum, tetapi lock
/// ini tetap menjaga folder agen bila Vestra/instalasi luar kebetulan berjalan
/// bersamaan. Lock yang lebih tua dua jam dianggap sisa crash dan dibuang.
fn acquire_install_file_lock(root: &Path, provider: &str) -> Result<InstallFileLock, String> {
    std::fs::create_dir_all(root).map_err(|error| error.to_string())?;
    let path = root.join(format!(".{provider}.install-lock"));
    for attempt in 0..2 {
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(mut file) => {
                writeln!(file, "{}", std::process::id()).map_err(|error| error.to_string())?;
                return Ok(InstallFileLock(path));
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists && attempt == 0 => {
                let stale = std::fs::metadata(&path)
                    .and_then(|metadata| metadata.modified())
                    .ok()
                    .and_then(|modified| modified.elapsed().ok())
                    .map(|age| age > Duration::from_secs(2 * 60 * 60))
                    .unwrap_or(false);
                if stale {
                    let _ = std::fs::remove_file(&path);
                    continue;
                }
                return Err("Already installing".to_string());
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                return Err("Already installing".to_string());
            }
            Err(error) => return Err(error.to_string()),
        }
    }
    Err("Already installing".to_string())
}

pub fn installing(provider: &str) -> bool {
    INSTALLING
        .lock()
        .is_ok_and(|running| running.iter().any(|name| name == provider))
}

pub fn install(root: PathBuf, provider: String) -> Result<(), String> {
    drop_ask_clients(&provider);
    let _guard = Installing::begin(&provider).ok_or("Already installing")?;
    let _file_lock = acquire_install_file_lock(&root, &provider)?;
    let home = root.join(&provider);
    match provider.as_str() {
        "antigravity" => install_agy(&home)?,
        name => {
            let package = if name == "chatgpt" {
                CODEX_PACKAGE
            } else {
                CLAUDE_PACKAGE
            };
            install_npm(&home, package)?;
        }
    }
    if installed(&root, &provider) {
        Ok(())
    } else {
        Err("Install finished but the agent was not found".to_string())
    }
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct AiModel {
    pub id: String,
    pub name: String,
}

#[derive(Serialize, Clone, Debug, Default, PartialEq)]
pub struct AiStatus {
    pub signed_in: bool,
    pub models: Vec<AiModel>,
    pub current: String,
}

/// Cara sebuah sesi menerima pilihan model.
#[derive(Debug, PartialEq)]
enum ModelSwitch {
    None,
    SetModel,
    ConfigOption(String),
}

/// Daftar model dari jawaban `session/new`: bentuk `models` atau `configOptions`.
fn session_models(session: &Value) -> (Vec<AiModel>, String, ModelSwitch) {
    if let Some(items) = session["models"]["availableModels"].as_array() {
        let models = items
            .iter()
            .filter_map(|item| {
                let id = item["modelId"].as_str()?;
                Some(AiModel {
                    id: id.to_string(),
                    name: item["name"].as_str().unwrap_or(id).to_string(),
                })
            })
            .collect();
        let current = session["models"]["currentModelId"]
            .as_str()
            .unwrap_or_default();
        return (models, current.to_string(), ModelSwitch::SetModel);
    }
    let option = session["configOptions"].as_array().and_then(|options| {
        options
            .iter()
            .find(|option| option["category"] == "model" || option["id"] == "model")
    });
    let Some(option) = option else {
        return (Vec::new(), String::new(), ModelSwitch::None);
    };
    let models = option["options"]
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter_map(|item| {
                    let id = item["value"].as_str()?;
                    Some(AiModel {
                        id: id.to_string(),
                        name: item["name"].as_str().unwrap_or(id).to_string(),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    (
        models,
        option["currentValue"]
            .as_str()
            .unwrap_or_default()
            .to_string(),
        ModelSwitch::ConfigOption(option["id"].as_str().unwrap_or("model").to_string()),
    )
}

/// Mode yang harus dipilih supaya agen tidak bertindak sendiri; `None` bila
/// sudah di mode itu atau agen tidak menawarkannya.
fn strict_mode(session: &Value) -> Option<&'static str> {
    let modes = session["modes"]["availableModes"].as_array()?;
    let strict = ["read-only", "default"]
        .into_iter()
        .find(|id| modes.iter().any(|mode| mode["id"] == *id))?;
    (session["modes"]["currentModeId"] != strict).then_some(strict)
}

/// Jawaban untuk permintaan izin agen: selalu menolak. Assistant hanya
/// menjawab dari teks yang dikirim, jadi agen tidak perlu menjalankan apa pun.
fn permission_reply(params: &Value) -> Value {
    let reject = params["options"].as_array().and_then(|options| {
        options
            .iter()
            .find(|option| option["kind"] == "reject_once")
            .or_else(|| {
                options
                    .iter()
                    .find(|option| option["kind"] == "reject_always")
            })
    });
    match reject.and_then(|option| option["optionId"].as_str()) {
        Some(id) => json!({ "outcome": { "outcome": "selected", "optionId": id } }),
        None => json!({ "outcome": { "outcome": "cancelled" } }),
    }
}

/// URL dari permintaan elicitation ACP. Bentuk standarnya diratakan di params
/// (`mode: "url"` + `url`); fallback nested menjaga kompatibilitas agen lama.
fn elicitation_url(params: &Value) -> Option<&str> {
    params["url"]
        .as_str()
        .or_else(|| params["mode"]["url"].as_str())
        .filter(|url| url.starts_with("https://") || url.starts_with("http://"))
}

fn elicitation_reply(action: &str) -> Value {
    if action == "accept" {
        json!({ "action": "accept", "content": {} })
    } else {
        json!({ "action": action })
    }
}

/// Saat login, agen mengirim URL OAuth lewat elicitation dan menunggu jawaban
/// client. Seperti Troupe, accept berarti pengguna membuka halaman login;
/// agent tetap menunggu callback 127.0.0.1 sampai OAuth benar-benar selesai.
#[derive(Default)]
struct SignInState {
    waiting: bool,
    done: bool,
    url: Option<String>,
}

#[derive(Debug, serde::Serialize)]
pub struct SignInPrompt {
    pub waiting: bool,
    pub url: Option<String>,
}

static SIGN_IN_STATES: LazyLock<Mutex<HashMap<String, SignInState>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

fn sign_in_update(provider: &str, update: impl FnOnce(&mut SignInState)) {
    if let Ok(mut states) = SIGN_IN_STATES.lock() {
        update(states.entry(provider.to_string()).or_default());
    }
}

fn sign_in_done(provider: &str) -> bool {
    SIGN_IN_STATES
        .lock()
        .ok()
        .and_then(|states| states.get(provider).map(|state| state.done))
        .unwrap_or(false)
}

pub fn sign_in_prompt(provider: &str) -> SignInPrompt {
    SIGN_IN_STATES
        .lock()
        .ok()
        .and_then(|states| {
            states.get(provider).map(|state| SignInPrompt {
                waiting: state.waiting,
                url: state.url.clone(),
            })
        })
        .unwrap_or(SignInPrompt {
            waiting: false,
            url: None,
        })
}

/// Seperti Troupe: tampilkan URL OAuth kepada pengguna. Saat pengguna menekan
/// Open, Vestra mengirim accept; agent sendiri yang tetap menunggu callback
/// loopback sampai login browser selesai.
fn sign_in_elicitation_reply(
    provider: &str,
    params: &Value,
    cancelled: &dyn Fn() -> bool,
) -> Value {
    let Some(url) = elicitation_url(params) else {
        return elicitation_reply("cancel");
    };
    // Seperti Troupe: jangan buka URL otomatis begitu elicitation datang.
    // Agent bisa belum selesai menyalakan listener callback loopback; pengguna
    // membukanya lewat tombol setelah prompt sign-in muncul.
    let deadline = Instant::now() + Duration::from_secs(270);
    sign_in_update(provider, |state| {
        state.waiting = true;
        state.url = Some(url.to_string());
    });
    while !sign_in_done(provider) && !cancelled() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(200));
    }
    let accepted = sign_in_done(provider);
    sign_in_update(provider, |state| {
        state.waiting = false;
        state.done = false;
        if !accepted {
            state.url = None;
        }
    });
    elicitation_reply(if accepted { "accept" } else { "cancel" })
}

fn stderr_sign_in_url(line: &str) -> Option<&str> {
    if !line.contains("authenticate") && !line.contains("auth") {
        return None;
    }
    line.split_whitespace().find_map(|token| {
        let url = token.trim_end_matches(['.', ',', ')', ']']);
        (url.starts_with("https://") || url.starts_with("http://")).then_some(url)
    })
}

fn loopback_host(host: &str) -> bool {
    let bare = host.trim_start_matches('[').trim_end_matches(']');
    bare.eq_ignore_ascii_case("localhost")
        || bare.ends_with(".localhost")
        || bare
            .parse::<std::net::IpAddr>()
            .is_ok_and(|ip| ip.is_loopback())
}

/// The address of a pasted redirect, split into scheme, host and the rest.
fn redirect_parts(url: &str) -> Option<(&str, &str, &str)> {
    let (scheme, rest) = url.trim().split_once("://")?;
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (authority, tail) = rest.split_at(end);
    if authority.contains('@') {
        return None;
    }
    let host = if let Some(inner) = authority.strip_prefix('[') {
        inner.split(']').next()?
    } else {
        authority
            .rsplit_once(':')
            .map_or(authority, |(name, _)| name)
    };
    Some((scheme, host, tail)).filter(|_| !host.is_empty())
}

fn localhost_as_ipv4(url: &str) -> Option<String> {
    let (scheme, host, _) = redirect_parts(url)?;
    if !host.eq_ignore_ascii_case("localhost") {
        return None;
    }
    let rest = &url.trim()[scheme.len() + 3 + host.len()..];
    Some(format!("{scheme}://127.0.0.1{rest}"))
}

/// Replay redirect loopback yang disalin pengguna, seperti Troupe paste-back.
pub fn deliver_auth_redirect(url: &str) -> Result<u16, String> {
    let (scheme, host, _) =
        redirect_parts(url).ok_or_else(|| "The redirect URL is not valid".to_string())?;
    if !matches!(scheme, "http" | "https") || !loopback_host(host) {
        return Err("The redirect URL must use localhost or 127.0.0.1".to_string());
    }
    let agent = ureq::AgentBuilder::new()
        .redirects(0)
        .timeout(Duration::from_secs(15))
        .build();
    let fetch = |address: &str| match agent.get(address).call() {
        Ok(response) => Ok(response.status()),
        Err(ureq::Error::Status(code, _)) => Ok(code),
        Err(error) => Err(error.to_string()),
    };
    fetch(url.trim()).or_else(|first| match localhost_as_ipv4(url) {
        Some(ipv4) => fetch(&ipv4),
        None => Err(first),
    })
}

mod client;
pub mod usage;
pub use client::*;
