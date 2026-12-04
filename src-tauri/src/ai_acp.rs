//! Jalur langganan: Vestra berbicara ACP (Agent Client Protocol) dengan agen
//! resmi tiap penyedia. Agen itu yang login dan menyimpan kredensialnya
//! sendiri; Vestra tidak pernah melihatnya.
//!
//! Agen dipasang ke `<app data>/ai/<penyedia>/` lewat tombol Install:
//! - ChatGPT, Claude: paket npm (butuh Node.js di komputer).
//! - Antigravity: arsip resmi Google, diperiksa SHA-256 sebelum dibuka.

use serde::Serialize;
use serde_json::{json, Value};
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
        AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
        SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
        JOB_OBJECT_LIMIT_BREAKAWAY_OK, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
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

async fn install_agy(home: &Path) -> Result<(), String> {
    let (path, sha256) = agy_archive().ok_or("Antigravity is not available for this computer")?;
    std::fs::create_dir_all(home).map_err(|error| error.to_string())?;
    let archive = home.join("download.zip");
    let url = format!("https://dl.google.com/agy-extensions/releases/{path}");
    let mut response = reqwest::get(url)
        .await
        .and_then(reqwest::Response::error_for_status)
        .map_err(|error| error.to_string())?;
    let mut hasher = Sha256::new();
    let total = response.content_length().unwrap_or(0);
    let mut done = 0u64;
    AGY_PERCENT.store(0, Ordering::Relaxed);
    {
        let mut file = std::fs::File::create(&archive).map_err(|error| error.to_string())?;
        while let Some(chunk) = response.chunk().await.map_err(|error| error.to_string())? {
            hasher.update(&chunk);
            file.write_all(&chunk).map_err(|error| error.to_string())?;
            done += chunk.len() as u64;
            if total > 0 {
                AGY_PERCENT.store((done * 100 / total).min(100) as u8, Ordering::Relaxed);
            }
        }
    }
    if hex(&hasher.finalize()) != sha256 {
        let _ = std::fs::remove_file(&archive);
        return Err("The download did not match the published checksum".to_string());
    }
    let target = home.to_path_buf();
    let result = tauri::async_runtime::spawn_blocking(move || {
        let file = std::fs::File::open(target.join("download.zip")).map_err(|e| e.to_string())?;
        zip::ZipArchive::new(file)
            .and_then(|mut zip| zip.extract(&target))
            .map_err(|error| error.to_string())
    })
    .await
    .map_err(|error| error.to_string())?;
    let _ = std::fs::remove_file(&archive);
    result?;
    Ok(())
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

pub async fn install(root: PathBuf, provider: String) -> Result<(), String> {
    drop_ask_clients(&provider);
    let _guard = Installing::begin(&provider).ok_or("Already installing")?;
    let _file_lock = acquire_install_file_lock(&root, &provider)?;
    let home = root.join(&provider);
    match provider.as_str() {
        "antigravity" => install_agy(&home).await?,
        name => {
            let package = if name == "chatgpt" {
                CODEX_PACKAGE
            } else {
                CLAUDE_PACKAGE
            };
            tauri::async_runtime::spawn_blocking(move || install_npm(&home, package))
                .await
                .map_err(|error| error.to_string())??;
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

#[derive(Serialize, Debug, Default, PartialEq)]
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

fn localhost_as_ipv4(url: &str) -> Option<String> {
    let mut parsed = reqwest::Url::parse(url).ok()?;
    if !parsed.host_str()?.eq_ignore_ascii_case("localhost") {
        return None;
    }
    parsed.set_host(Some("127.0.0.1")).ok()?;
    Some(parsed.to_string())
}

/// Replay redirect loopback yang disalin pengguna, seperti Troupe paste-back.
pub async fn deliver_auth_redirect(url: &str) -> Result<u16, String> {
    let parsed =
        reqwest::Url::parse(url).map_err(|_| "The redirect URL is not valid".to_string())?;
    if !matches!(parsed.scheme(), "http" | "https") || !parsed.host_str().is_some_and(loopback_host)
    {
        return Err("The redirect URL must use localhost or 127.0.0.1".to_string());
    }
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(15))
        .build()
        .map_err(|error| error.to_string())?;
    let response = match client.get(url).send().await {
        Ok(response) => response,
        Err(first_error) => {
            if let Some(ipv4) = localhost_as_ipv4(url) {
                client
                    .get(ipv4)
                    .send()
                    .await
                    .map_err(|error| error.without_url().to_string())?
            } else {
                return Err(first_error.without_url().to_string());
            }
        }
    };
    Ok(response.status().as_u16())
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum StreamChunkKind {
    Phase,
    Thought,
    Text,
}

impl StreamChunkKind {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Phase => "phase",
            Self::Thought => "thought",
            Self::Text => "text",
        }
    }
}

pub(crate) type StreamHandler = dyn Fn(StreamChunkKind, &str) + Send;

fn session_chunk(update: &Value) -> Option<(StreamChunkKind, &str)> {
    let kind = match update["sessionUpdate"].as_str() {
        Some("agent_message_chunk") => StreamChunkKind::Text,
        Some("agent_thought_chunk") => StreamChunkKind::Thought,
        _ => return None,
    };
    update["content"]["text"].as_str().map(|text| (kind, text))
}

pub(crate) struct Client {
    provider: String,
    child: Child,
    stdin: ChildStdin,
    incoming: Receiver<Value>,
    next: u64,
    pub(crate) answer: String,
    signed_out: bool,
    api_key_login: bool,
    /// Token yang terpakai di sesi ini dan ukuran jendela konteksnya.
    used: Option<u64>,
    size: Option<u64>,
    /// Perintah "/" yang diumumkan agen.
    pub(crate) commands: Vec<String>,
    /// Potongan jawaban untuk streaming ke renderer selama prompt berjalan.
    stream: Option<Box<StreamHandler>>,
    /// Sesi prompt yang sedang aktif; notifikasi sesi lama di pool diabaikan.
    active_session: Option<String>,
    /// Agent mengiklankan `session/close`, sehingga sesi sekali pakai bisa
    /// dibersihkan tanpa menunggu proses agent berakhir.
    close_capable: bool,
}

impl Drop for Client {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Client {
    fn start_lifetime(
        agent: &Agent,
        cwd: &Path,
        provider: &str,
        persistent: bool,
    ) -> Result<Self, String> {
        let mut command = Command::new(&agent.program);
        command
            .args(&agent.args)
            .current_dir(cwd)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        for name in API_KEY_ENV {
            command.env_remove(name);
        }
        if persistent {
            quiet_persistent(&mut command);
        } else {
            quiet(&mut command);
        }
        let mut child = command.spawn().map_err(|error| error.to_string())?;
        adopt(&child);
        let stdin = child.stdin.take().ok_or("Agent has no input")?;
        let stdout = child.stdout.take().ok_or("Agent has no output")?;
        let stderr = child.stderr.take().ok_or("Agent has no error output")?;
        let stderr_provider = provider.to_string();
        std::thread::spawn(move || {
            for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                // Antigravity tidak memakai elicitation ACP: dia menulis URL
                // OAuth ke stderr lalu membuka browser sendiri. Seperti shim
                // Troupe, tangkap URL itu supaya pengguna punya Open/Copy dan
                // paste-back ketika browser gagal.
                if let Some(url) = stderr_sign_in_url(&line) {
                    sign_in_update(&stderr_provider, |state| {
                        state.url = Some(url.to_string());
                    });
                }
            }
        });
        let (sender, incoming) = mpsc::channel();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                if let Ok(message) = serde_json::from_str::<Value>(&line) {
                    if sender.send(message).is_err() {
                        break;
                    }
                }
            }
        });
        Ok(Self {
            provider: provider.to_string(),
            child,
            stdin,
            incoming,
            next: 0,
            answer: String::new(),
            signed_out: false,
            api_key_login: false,
            used: None,
            size: None,
            commands: Vec::new(),
            stream: None,
            active_session: None,
            close_capable: false,
        })
    }

    pub(crate) fn start(agent: &Agent, cwd: &Path, provider: &str) -> Result<Self, String> {
        Self::start_lifetime(agent, cwd, provider, false)
    }

    fn start_persistent(agent: &Agent, cwd: &Path, provider: &str) -> Result<Self, String> {
        Self::start_lifetime(agent, cwd, provider, true)
    }

    pub(crate) fn no_subscription(&self) -> bool {
        self.signed_out || self.api_key_login
    }

    pub(crate) fn send(&mut self, message: &Value) -> Result<(), String> {
        writeln!(self.stdin, "{message}")
            .and_then(|()| self.stdin.flush())
            .map_err(|error| error.to_string())
    }

    fn notice(&mut self, message: &Value) {
        match message["method"].as_str() {
            // Agen yang login dengan API key menagih per pemakaian; itu bukan
            // langganan.
            Some("_auth/status_update") => {
                self.api_key_login = message["params"]["authStatus"]["kind"] == "api_key";
            }
            Some("auth/status_update") => {
                self.signed_out = message["params"]["state"] == "unauthenticated";
            }
            Some("session/update") => {
                if let Some(active) = self.active_session.as_deref() {
                    let same = message["params"]["sessionId"]
                        .as_str()
                        .map_or(true, |id| id == active);
                    if !same {
                        return;
                    }
                }
                let update = &message["params"]["update"];
                if let Some((kind, text)) = session_chunk(update) {
                    if kind == StreamChunkKind::Text {
                        self.answer.push_str(text);
                    }
                    if let Some(stream) = self.stream.as_ref() {
                        stream(kind, text);
                    }
                    return;
                }
                match update["sessionUpdate"].as_str() {
                    Some("usage_update") => {
                        self.used = update["used"].as_u64().or(self.used);
                        self.size = update["size"].as_u64().or(self.size);
                    }
                    Some("available_commands_update") => {
                        self.commands = update["availableCommands"]
                            .as_array()
                            .map(|list| {
                                list.iter()
                                    .filter_map(|item| item["name"].as_str())
                                    .map(str::to_string)
                                    .collect()
                            })
                            .unwrap_or_default();
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }

    /// Kumpulkan pemberitahuan yang datang sesaat setelah sebuah jawaban.
    pub(crate) fn settle(&mut self, wait: Duration) {
        // Batasi total waktu drain. Agen yang terus mengirim heartbeat/status
        // tidak boleh membuat pemeriksaan login tidak pernah selesai.
        let deadline = Instant::now() + wait;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break;
            }
            let message = match self.incoming.recv_timeout(left) {
                Ok(message) => message,
                Err(_) => break,
            };
            if message.get("id").is_none() {
                self.notice(&message);
            }
        }
    }

    pub(crate) fn request(
        &mut self,
        method: &str,
        params: Value,
        wait: Duration,
    ) -> Result<Value, String> {
        self.request_until(method, params, wait, &|| false)
    }

    fn request_until(
        &mut self,
        method: &str,
        params: Value,
        wait: Duration,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Value, String> {
        self.next += 1;
        let id = self.next;
        self.send(&json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }))?;
        let deadline = Instant::now() + wait;
        loop {
            if cancelled() {
                return Err("Cancelled".to_string());
            }
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err("The AI agent took too long to answer".to_string());
            }
            let message = match self
                .incoming
                .recv_timeout(left.min(Duration::from_millis(300)))
            {
                Ok(message) => message,
                Err(mpsc::RecvTimeoutError::Timeout) => continue,
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    return Err("The AI agent stopped unexpectedly".to_string());
                }
            };
            let asks = message.get("method").and_then(Value::as_str);
            match (message.get("id"), asks) {
                (Some(their), Some(name)) => {
                    let reply = if name == "session/request_permission" {
                        json!({ "jsonrpc": "2.0", "id": their, "result": permission_reply(&message["params"]) })
                    } else if name == "elicitation/create" && method == "authenticate" {
                        json!({ "jsonrpc": "2.0", "id": their, "result": sign_in_elicitation_reply(&self.provider, &message["params"], cancelled) })
                    } else {
                        json!({ "jsonrpc": "2.0", "id": their, "error": { "code": -32601, "message": "Not available in Vestra" } })
                    };
                    self.send(&reply)?;
                }
                (None, Some(_)) => self.notice(&message),
                (Some(theirs), None) if theirs.as_u64() == Some(id) => {
                    let Some(error) = message.get("error") else {
                        return Ok(message["result"].clone());
                    };
                    if error["code"] == -32000 {
                        return Err(SIGN_IN_FIRST.to_string());
                    }
                    return Err(error["message"]
                        .as_str()
                        .unwrap_or("The AI agent returned an error")
                        .to_string());
                }
                _ => {}
            }
        }
    }

    fn initialize(&mut self) -> Result<Value, String> {
        let result = self.request(
            "initialize",
            json!({
                "protocolVersion": 1,
                "clientCapabilities": {
                    "fs": { "readTextFile": false, "writeTextFile": false },
                    "terminal": false,
                    "auth": { "terminal": true },
                    "elicitation": { "form": {}, "url": {} },
                },
            }),
            Duration::from_secs(60),
        )?;
        self.close_capable = !result["agentCapabilities"]["sessionCapabilities"]["close"].is_null();
        Ok(result)
    }

    pub(crate) fn new_session(&mut self, cwd: &Path) -> Result<Value, String> {
        self.request(
            "session/new",
            json!({
                "cwd": cwd,
                "mcpServers": [],
                // Agen Claude: matikan alat file, shell, dan web.
                "_meta": { "claudeCode": { "options": { "disallowedTools": [
                    "Bash", "Read", "Edit", "Write", "Glob", "Grep",
                    "WebFetch", "WebSearch", "Task", "NotebookEdit",
                ] } } },
            }),
            Duration::from_secs(60),
        )
    }
}

/// Agen Assistant dipakai ulang seperti Troupe: proses penyedia tetap hidup
/// antar-prompt, sementara setiap jawaban tetap memakai sesi ACP baru supaya
/// riwayat yang Vestra susun sendiri tidak dobel di memori agen. Ini memotong
/// biaya spawn+initialize yang sebelumnya terjadi pada setiap pesan.
struct PreparedSession {
    id: String,
    model: String,
    reasoning: String,
}

struct PooledAskClient {
    client: Client,
    cwd: PathBuf,
    broken: bool,
    prepared: Option<PreparedSession>,
}

static ASK_CLIENTS: LazyLock<Mutex<HashMap<String, Arc<Mutex<PooledAskClient>>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));
static ASK_CLIENT_CREATE: LazyLock<Mutex<()>> = LazyLock::new(|| Mutex::new(()));

/// Buang agent pooled saat login/instalasi berubah. Drop dilakukan di luar
/// lock supaya proses yang lambat berhenti tidak menghalangi prompt lain.
fn drop_ask_clients(provider: &str) {
    let suffix = format!(":{provider}");
    let _creating = ASK_CLIENT_CREATE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let dropped = {
        let mut pool = ASK_CLIENTS
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let keys: Vec<String> = pool
            .keys()
            .filter(|key| key.ends_with(&suffix))
            .cloned()
            .collect();
        keys.into_iter()
            .filter_map(|key| pool.remove(&key))
            .collect::<Vec<_>>()
    };
    drop(dropped);
}

/// Folder kosong: agen tidak punya file pengguna untuk dibaca atau diubah.
fn scratch(root: &Path) -> Result<PathBuf, String> {
    let dir = root.join("scratch");
    std::fs::create_dir_all(&dir).map_err(|error| error.to_string())?;
    Ok(dir)
}

fn open_lifetime(
    root: &Path,
    provider: &str,
    persistent: bool,
) -> Result<(Client, PathBuf), String> {
    let agent = agent(root, provider).ok_or("Install this provider first")?;
    let cwd = scratch(root)?;
    let mut client = if persistent {
        Client::start_persistent(&agent, &cwd, provider)?
    } else {
        Client::start(&agent, &cwd, provider)?
    };
    client.initialize()?;
    client.settle(Duration::from_millis(400));
    Ok((client, cwd))
}

pub(crate) fn open(root: &Path, provider: &str) -> Result<(Client, PathBuf), String> {
    open_lifetime(root, provider, false)
}

fn open_persistent(root: &Path, provider: &str) -> Result<(Client, PathBuf), String> {
    open_lifetime(root, provider, true)
}

pub fn status(root: &Path, provider: &str) -> Result<AiStatus, String> {
    let (mut client, cwd) = open(root, provider)?;
    if client.no_subscription() {
        return Ok(AiStatus::default());
    }
    match client.new_session(&cwd) {
        Ok(session) => {
            let (models, current, _) = session_models(&session);
            Ok(AiStatus {
                signed_in: !client.no_subscription(),
                models,
                current,
            })
        }
        Err(message) if message == SIGN_IN_FIRST => Ok(AiStatus::default()),
        Err(message) => Err(message),
    }
}

/// Membuka halaman login penyedia di browser dan menunggu sampai selesai.
pub fn login(root: &Path, provider: &str) -> Result<(), String> {
    drop_ask_clients(provider);
    // Klik Sign in lagi mengganti login yang masih menunggu.
    sign_in_update(provider, |state| {
        state.waiting = false;
        state.done = false;
        state.url = None;
    });
    cancel_login(Some(provider));
    let started = Instant::now();
    let slot = loop {
        if let Some(slot) = LoginSlot::begin(provider) {
            break slot;
        }
        if started.elapsed() > Duration::from_secs(5) {
            return Err("A sign-in is still running. Try again in a moment.".to_string());
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    let wait = Duration::from_secs(300);
    if provider == "claude" {
        let program = bundled_claude(root).ok_or("Install this provider first")?;
        let mut command = Command::new(program);
        command
            .args(["auth", "login"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        for name in API_KEY_ENV {
            command.env_remove(name);
        }
        quiet(&mut command);
        let mut child = command.spawn().map_err(|error| error.to_string())?;
        adopt(&child);
        let deadline = Instant::now() + wait;
        loop {
            match child.try_wait().map_err(|error| error.to_string())? {
                Some(code) if code.success() => return Ok(()),
                Some(_) => return Err("Sign-in did not finish".to_string()),
                None if slot.cancelled() || Instant::now() > deadline => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(if slot.cancelled() {
                        "Cancelled"
                    } else {
                        "Sign-in timed out"
                    }
                    .to_string());
                }
                None => std::thread::sleep(Duration::from_millis(300)),
            }
        }
    }
    let (mut client, _) = open(root, provider)?;
    // Dibatalkan selagi agen baru menyala: jangan sampai browser terbuka.
    if slot.cancelled() {
        return Err("Cancelled".to_string());
    }
    let method = if provider == "chatgpt" {
        "chat-gpt"
    } else {
        "oauth-personal"
    };
    let result = client
        .request_until("authenticate", json!({ "methodId": method }), wait, &|| {
            slot.cancelled()
        })
        .map(|_| ());
    sign_in_update(provider, |state| {
        state.waiting = false;
        state.done = false;
        state.url = None;
    });
    result
}

/// Jawaban agen beserta token yang dilaporkannya, bila ada.
#[derive(Debug, Default, Serialize)]
pub struct AiAnswer {
    pub text: String,
    /// Token permintaan ini (masuk + keluar).
    pub tokens: Option<u64>,
    /// Token yang mengisi konteks chat, dan ukuran konteks model.
    pub used: Option<u64>,
    pub size: Option<u64>,
}

/// Jumlah token dari balasan `session/prompt`, bila agen melaporkannya.
pub(crate) fn prompt_tokens(result: &Value) -> Option<u64> {
    let usage = &result["usage"];
    usage["totalTokens"].as_u64().or_else(|| {
        let parts = [
            usage["inputTokens"].as_u64(),
            usage["outputTokens"].as_u64(),
        ];
        parts
            .iter()
            .any(Option::is_some)
            .then(|| parts.iter().flatten().sum())
    })
}

#[derive(Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiImageInput {
    pub mime_type: String,
    pub data: String,
}

fn ask_client_key(root: &Path, provider: &str) -> String {
    format!("{}:{}", root.display(), provider)
}

fn pooled_client(root: &Path, provider: &str) -> Option<Arc<Mutex<PooledAskClient>>> {
    ASK_CLIENTS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .get(&ask_client_key(root, provider))
        .cloned()
}

fn pooled_ask_client(
    root: &Path,
    provider: &str,
) -> Result<(String, Arc<Mutex<PooledAskClient>>), String> {
    let key = ask_client_key(root, provider);
    if let Some(client) = pooled_client(root, provider) {
        return Ok((key, client));
    }

    // Spawn + initialize bisa memakan waktu puluhan detik. Kunci ini hanya
    // menyerentakkan pembuatan agent; prompt ke pooled client tidak ikut menunggu.
    let _creating = ASK_CLIENT_CREATE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some(client) = pooled_client(root, provider) {
        return Ok((key, client));
    }

    let (client, cwd) = open_persistent(root, provider)?;
    let pooled = Arc::new(Mutex::new(PooledAskClient {
        client,
        cwd,
        broken: false,
        prepared: None,
    }));
    ASK_CLIENTS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .insert(key.clone(), pooled.clone());
    Ok((key, pooled))
}

fn close_session(client: &mut Client, id: &str) {
    if client.close_capable {
        let _ = client.request(
            "session/close",
            json!({ "sessionId": id }),
            Duration::from_secs(5),
        );
    }
}

fn config_values(option: &Value) -> Vec<String> {
    option["options"]
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item["value"].as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

/// Opsi effort/thinking yang diiklankan agen, mengikuti kategori ACP Troupe.
fn thought_option(session: &Value) -> Option<(String, Vec<String>)> {
    session["configOptions"]
        .as_array()?
        .iter()
        .find_map(|option| {
            let id = option["id"].as_str()?;
            let thought = option["category"].as_str() == Some("thought_level")
                || matches!(id, "effort" | "thinking" | "thought_level");
            thought.then(|| (id.to_string(), config_values(option)))
        })
}

fn reasoning_value<'a>(reasoning: &str, values: &'a [String]) -> Option<&'a str> {
    let preferences: &[&str] = match reasoning {
        "high" => &["high", "xhigh", "max", "medium", "default"],
        "medium" => &["medium", "default", "low"],
        "low" => &["low", "minimal", "min", "default"],
        _ => &["off", "none", "minimal", "min", "low", "default"],
    };
    preferences.iter().find_map(|wanted| {
        values
            .iter()
            .find(|value| value.eq_ignore_ascii_case(wanted))
            .map(String::as_str)
    })
}

fn merge_config_options(session: &mut Value, response: &Value) {
    if response.is_array() {
        session["configOptions"] = response.clone();
    } else if response["configOptions"].is_array() {
        session["configOptions"] = response["configOptions"].clone();
    }
}

fn set_reasoning(
    client: &mut Client,
    session: &Value,
    id: &str,
    reasoning: &str,
) -> Result<(), String> {
    let Some((config, values)) = thought_option(session) else {
        return Ok(());
    };
    let Some(value) = reasoning_value(reasoning, &values) else {
        return Ok(());
    };
    // Reasoning adalah optimasi best-effort: agen yang menolak option ini
    // tetap boleh menjawab memakai defaultnya.
    let _ = client.request(
        "session/set_config_option",
        json!({ "sessionId": id, "configId": config, "value": value }),
        Duration::from_secs(30),
    );
    Ok(())
}

/// Siapkan sesi sekali pakai lengkap dengan mode aman dan model pilihan.
/// Dengan menyimpan satu sesi hangat seperti warm pool Troupe, prompt berikutnya
/// tidak menunggu session/new + konfigurasi di jalur klik pengguna.
fn prepare_session(
    client: &mut Client,
    cwd: &Path,
    model: &str,
    reasoning: &str,
) -> Result<PreparedSession, String> {
    let mut session = client.new_session(cwd)?;
    let id = session["sessionId"]
        .as_str()
        .ok_or("The AI agent did not open a session")?
        .to_string();
    let (models, current, switch) = session_models(&session);
    if let Some(mode) = strict_mode(&session) {
        client.request(
            "session/set_mode",
            json!({ "sessionId": id, "modeId": mode }),
            Duration::from_secs(30),
        )?;
    }
    if !model.is_empty() && model != current && models.iter().any(|item| item.id == model) {
        let wait = Duration::from_secs(30);
        match switch {
            ModelSwitch::SetModel => {
                let response = client.request(
                    "session/set_model",
                    json!({ "sessionId": id, "modelId": model }),
                    wait,
                )?;
                merge_config_options(&mut session, &response);
            }
            ModelSwitch::ConfigOption(option) => {
                let response = client.request(
                    "session/set_config_option",
                    json!({ "sessionId": id, "configId": option, "value": model }),
                    wait,
                )?;
                merge_config_options(&mut session, &response);
            }
            ModelSwitch::None => {}
        }
    }
    set_reasoning(client, &session, &id, reasoning)?;
    Ok(PreparedSession {
        id,
        model: model.to_string(),
        reasoning: reasoning.to_string(),
    })
}

fn stream_phase(stream: &Option<Box<StreamHandler>>, phase: &str) {
    if let Some(stream) = stream.as_ref() {
        stream(StreamChunkKind::Phase, phase);
    }
}

/// Hangatkan proses dan satu sesi ACP saat pengguna memilih/membuka provider.
/// Dipanggil fire-and-forget dari renderer; kegagalan cukup dikembalikan agar
/// prompt nyata tetap bisa menyiapkan sesi sendiri.
pub fn prewarm(root: &Path, provider: &str, model: &str, reasoning: &str) -> Result<(), String> {
    let (key, pooled) = pooled_ask_client(root, provider)?;
    let mut pooled = pooled
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if pooled.broken {
        return Err("The AI agent needs to be restarted".to_string());
    }
    if pooled
        .prepared
        .as_ref()
        .is_some_and(|session| session.model == model && session.reasoning == reasoning)
    {
        return Ok(());
    }
    if let Some(old) = pooled.prepared.take() {
        close_session(&mut pooled.client, &old.id);
    }
    let cwd = pooled.cwd.clone();
    match prepare_session(&mut pooled.client, &cwd, model, reasoning) {
        Ok(session) => {
            pooled.prepared = Some(session);
            Ok(())
        }
        Err(error) => {
            pooled.broken = true;
            drop(pooled);
            ASK_CLIENTS
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .remove(&key);
            Err(error)
        }
    }
}

pub fn ask(root: &Path, provider: &str, model: &str, prompt: &str) -> Result<AiAnswer, String> {
    ask_stream(root, provider, model, "off", prompt, &[], None)
}

pub fn ask_stream(
    root: &Path,
    provider: &str,
    model: &str,
    reasoning: &str,
    prompt: &str,
    images: &[AiImageInput],
    on_chunk: Option<Box<StreamHandler>>,
) -> Result<AiAnswer, String> {
    if pooled_client(root, provider).is_none() {
        stream_phase(&on_chunk, "booting");
    }
    let (key, pooled) = pooled_ask_client(root, provider)?;
    let mut pooled = pooled
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if pooled.broken {
        return Err("The AI agent needs to be restarted".to_string());
    }
    let cwd = pooled.cwd.clone();
    let prepared_session = match pooled.prepared.take() {
        Some(session) if session.model == model && session.reasoning == reasoning => Some(session),
        Some(session) => {
            close_session(&mut pooled.client, &session.id);
            None
        }
        None => None,
    };
    let client = &mut pooled.client;
    client.stream = on_chunk;
    let result = (|| {
        if client.no_subscription() {
            return Err(SIGN_IN_FIRST.to_string());
        }
        let id = match prepared_session {
            Some(session) => session.id,
            None => {
                stream_phase(&client.stream, "session");
                prepare_session(client, &cwd, model, reasoning)?.id
            }
        };
        client.active_session = Some(id.clone());
        client.answer.clear();
        client.used = None;
        client.size = None;
        let mut prompt_blocks = vec![json!({ "type": "text", "text": prompt })];
        for image in images.iter().take(4) {
            if image.data.len() > 14 * 1024 * 1024 || image.mime_type.is_empty() {
                continue;
            }
            prompt_blocks.push(json!({
                "type": "image",
                "mimeType": image.mime_type,
                "data": image.data,
            }));
        }
        stream_phase(&client.stream, "prompting");
        let result = client.request(
            "session/prompt",
            json!({ "sessionId": id, "prompt": prompt_blocks }),
            Duration::from_secs(300),
        )?;
        client.settle(Duration::from_millis(200));
        let answer = client.answer.trim().to_string();
        if answer.is_empty() {
            return Err("The AI agent returned no answer".to_string());
        }
        let output = AiAnswer {
            text: answer,
            tokens: prompt_tokens(&result),
            used: client.used,
            size: client.size,
        };
        // Sesi Vestra sekali pakai: riwayat dikirim eksplisit pada prompt
        // berikutnya, jadi sesi ACP ini tidak perlu disimpan agent.
        close_session(client, &id);
        Ok(output)
    })();
    client.stream = None;
    client.active_session = None;
    // Kesalahan protokol bisa berarti proses agen mati atau login berubah.
    // Buang dari pool supaya prompt berikutnya memulai ulang bersih; prompt
    // yang sedang berjalan tidak diulang otomatis karena bisa menagih dua
    // kali atau menimbulkan efek samping ganda.
    if result.is_err() {
        pooled.broken = true;
        drop(pooled);
        ASK_CLIENTS
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .remove(&key);
    }
    result
}

#[cfg(test)]
#[path = "ai_acp_tests.rs"]
mod tests;
