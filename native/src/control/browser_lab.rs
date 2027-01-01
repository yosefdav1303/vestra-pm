//! App-owned dedicated Chromium fixture. Fixed local page and fixed operations;
//! no arbitrary URL, JS, personal profile, external service or model input.
use super::browser_lab_proxy::Guard;
use crate::{
    bots::control::{BrowserOp, Cancel, Execution, Origin, TargetKind, stop_epoch},
    control_fixture::Proof,
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    ffi::c_void,
    io::Read,
    net::{Ipv4Addr, SocketAddr, TcpStream},
    path::{Path, PathBuf},
    sync::{
        Mutex, OnceLock,
        atomic::{AtomicBool, AtomicI64, Ordering},
    },
    time::{Duration, Instant},
};
use tungstenite::{Message, WebSocket, client::client_with_config, protocol::WebSocketConfig};
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    JOBOBJECT_BASIC_ACCOUNTING_INFORMATION, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
    JobObjectBasicAccountingInformation, JobObjectExtendedLimitInformation,
    QueryInformationJobObject, SetInformationJobObject, TerminateJobObject,
};
// DIAGNOSTIC ONLY: bounded fixed stage labels and relative milliseconds.
// Never record CDP URL, arguments, raw response, session, DOM or paths.
fn diag_once(bit: u32, stage: &str, event: &str) {
    use std::sync::atomic::AtomicU64;
    static SEEN: AtomicU64 = AtomicU64::new(0);
    let mask = 1u64 << bit;
    if SEEN.fetch_or(mask, Ordering::SeqCst) & mask == 0 {
        diag(stage, event);
    }
}
fn diag(stage: &str, event: &str) {
    use std::io::Write;
    static START: OnceLock<Instant> = OnceLock::new();
    static COUNTER: AtomicI64 = AtomicI64::new(0);
    static FILE: OnceLock<Mutex<Option<std::fs::File>>> = OnceLock::new();
    let ms = START.get_or_init(Instant::now).elapsed().as_millis().min(99999);
    if COUNTER.fetch_add(1, Ordering::SeqCst) >= 200 {
        return;
    }
    let file = FILE.get_or_init(|| {
        Mutex::new(
            std::fs::OpenOptions::new().create_new(true).write(true)
                .open(std::env::temp_dir().join("vestra-313-runtime-close.txt")).ok(),
        )
    });
    if let Ok(mut f) = file.lock() {
        if let Some(f) = f.as_mut() {
            let _ = writeln!(f, "{ms} {stage} {event}");
            let _ = f.flush();
        }
    }
}

type Handle = *mut c_void;
const NULL: Handle = std::ptr::null_mut();
const START_LIMIT: Duration = Duration::from_secs(10);
const CALL_LIMIT: Duration = Duration::from_millis(900);
const SAMPLE: &str = "QA synthetic browser text";
const ROUTE: &str = "vestra-synthetic-browser-host-v1";
#[repr(C)]
struct Startup {
    size: u32,
    reserved: *mut u16,
    desktop: *mut u16,
    title: *mut u16,
    x: u32,
    y: u32,
    xsize: u32,
    ysize: u32,
    xcount: u32,
    ycount: u32,
    fill: u32,
    flags: u32,
    show: u16,
    reserved_len: u16,
    reserved2: *mut u8,
    input: Handle,
    output: Handle,
    error: Handle,
}
#[repr(C)]
struct ProcessInfo {
    process: Handle,
    thread: Handle,
    pid: u32,
    tid: u32,
}
#[repr(C)]
#[derive(Default)]
struct FileTime {
    low: u32,
    high: u32,
}
#[link(name = "kernel32")]
unsafe extern "system" {
    fn CreateProcessW(
        app: *const u16,
        cmd: *mut u16,
        pa: Handle,
        ta: Handle,
        inherit: i32,
        flags: u32,
        env: Handle,
        cwd: *const u16,
        si: *mut Startup,
        pi: *mut ProcessInfo,
    ) -> i32;
    fn ResumeThread(thread: Handle) -> u32;
    fn TerminateProcess(process: Handle, code: u32) -> i32;
    fn WaitForSingleObject(handle: Handle, ms: u32) -> u32;
    fn GetProcessTimes(
        process: Handle,
        created: *mut FileTime,
        exit: *mut FileTime,
        kernel: *mut FileTime,
        user: *mut FileTime,
    ) -> i32;
    fn GetCurrentProcess() -> Handle;
    fn GetExitCodeProcess(process: Handle, code: *mut u32) -> i32;
    fn OpenProcess(access: u32, inherit: i32, pid: u32) -> Handle;
    fn GetLastError() -> u32;
    fn QueryFullProcessImageNameW(
        process: Handle,
        flags: u32,
        buf: *mut u16,
        size: *mut u32,
    ) -> i32;
}
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}
fn hash(data: impl AsRef<[u8]>) -> String {
    format!("{:x}", Sha256::digest(data))
}
fn root_identity(root: &Path) -> Option<String> {
    Some(hash(root.canonicalize().ok()?.to_str()?.as_bytes()))
}
fn quote(s: &str) -> Option<String> {
    if s.contains(['"', '\0']) || s.ends_with('\\') {
        None
    } else {
        Some(format!("\"{s}\""))
    }
}
fn executable() -> Option<(PathBuf, String)> {
    if !crate::control_fixture::safe_standard() {
        return None;
    }
    for root in ["ProgramFiles(x86)", "ProgramFiles"] {
        let Some(os) = std::env::var_os(root) else {
            continue;
        };
        let Ok(base) = PathBuf::from(os).canonicalize() else {
            continue;
        };
        for relative in [
            "Microsoft/Edge/Application/msedge.exe",
            "Google/Chrome/Application/chrome.exe",
        ] {
            let Ok(path) = base.join(relative).canonicalize() else {
                continue;
            };
            if !path.starts_with(&base) {
                continue;
            }
            let Ok(mut file) = std::fs::File::open(&path) else {
                continue;
            };
            let Ok(meta) = file.metadata() else { continue };
            if !meta.is_file() || meta.len() > 1024 * 1024 * 1024 {
                continue;
            }
            let mut sha = Sha256::new();
            let mut buf = [0u8; 65536];
            loop {
                let n = file.read(&mut buf).ok()?;
                if n == 0 {
                    break;
                }
                sha.update(&buf[..n]);
            }
            let identity = hash(format!(
                "browser-lab-exe-v1:{}:{}:{:x}",
                path.to_str()?,
                meta.len(),
                sha.finalize()
            ));
            return Some((path, identity));
        }
    }
    None
}
fn creation(handle: Handle) -> Option<u64> {
    let (mut a, mut b, mut c, mut d) = (
        FileTime::default(),
        FileTime::default(),
        FileTime::default(),
        FileTime::default(),
    );
    if unsafe { GetProcessTimes(handle, &mut a, &mut b, &mut c, &mut d) } == 0 {
        return None;
    }
    Some((u64::from(a.high) << 32) | u64::from(a.low))
}
fn image(handle: Handle) -> Option<PathBuf> {
    let mut buf = vec![0u16; 32768];
    let mut len = buf.len() as u32;
    if unsafe { QueryFullProcessImageNameW(handle, 0, buf.as_mut_ptr(), &mut len) } == 0
        || len == 0
        || len as usize >= buf.len()
    {
        return None;
    }
    PathBuf::from(String::from_utf16(&buf[..len as usize]).ok()?)
        .canonicalize()
        .ok()
}
static CLEANUP_FAILED: AtomicBool = AtomicBool::new(false);
const PROFILE_ROOT: &str = "vestra-owned-synthetic-browser-labs-v1";
const PREFIX: &str = "vestra-browser-lab-";
const MARKER: &str = ".vestra-synthetic-browser-lab-v1";
static RECOVERED: OnceLock<()> = OnceLock::new();
fn ordinary(meta: &std::fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    !meta.file_type().is_symlink() && meta.file_attributes() & 0x400 == 0
}
fn base_path(create: bool) -> Result<Option<PathBuf>, ()> {
    let temp = std::env::temp_dir().canonicalize().map_err(|_| ())?;
    let base = temp.join(PROFILE_ROOT);
    match std::fs::symlink_metadata(&base) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound && !create => return Ok(None),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            std::fs::create_dir(&base).map_err(|_| ())?
        }
        Err(_) => return Err(()),
        _ => {}
    }
    let m = std::fs::symlink_metadata(&base).map_err(|_| ())?;
    if !m.is_dir() || !ordinary(&m) || base.canonicalize().map_err(|_| ())? != base {
        return Err(());
    }
    Ok(Some(base))
}
fn exact_profile(base: &Path, path: &Path) -> Option<String> {
    let name = path.file_name()?.to_str()?;
    let suffix = name.strip_prefix(PREFIX)?;
    if suffix.len() < 6 || suffix.len() > 40 || !suffix.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return None;
    }
    let m = std::fs::symlink_metadata(path).ok()?;
    if !m.is_dir()
        || !ordinary(&m)
        || path.parent() != Some(base)
        || path.canonicalize().ok()?.as_path() != path
    {
        return None;
    }
    Some(hash(path.to_str()?))
}
fn scan_no_reparse(path: &Path, depth: u32, left: &mut usize) -> bool {
    if depth > 32 || *left == 0 {
        return false;
    }
    *left -= 1;
    let Ok(m) = std::fs::symlink_metadata(path) else {
        return false;
    };
    if !ordinary(&m) {
        return false;
    }
    if m.is_file() {
        return true;
    }
    if !m.is_dir() {
        return false;
    }
    let Ok(entries) = std::fs::read_dir(path) else {
        return false;
    };
    for e in entries {
        let Ok(e) = e else { return false };
        if !scan_no_reparse(&e.path(), depth + 1, left) {
            return false;
        }
    }
    true
}
fn marker(path: &Path, base: &Path) -> Option<(u32, u64)> {
    let identity = exact_profile(base, path)?;
    let file = path.join(MARKER);
    let meta = std::fs::symlink_metadata(&file).ok()?;
    if !ordinary(&meta) || !meta.is_file() || meta.len() > 300 {
        return None;
    }
    let s = std::fs::read_to_string(file).ok()?;
    let v: Vec<_> = s.lines().collect();
    if v.len() != 5
        || v[0] != "VES-313-SYNTHETIC-ONLY"
        || v[3].len() != 64
        || !v[3].bytes().all(|b| b.is_ascii_hexdigit())
        || v[4] != identity
    {
        return None;
    }
    let pid = v[1].parse::<u32>().ok()?;
    let created = v[2].parse::<u64>().ok()?;
    if pid == 0 || created == 0 {
        return None;
    }
    Some((pid, created))
}
fn dead_owner(pid: u32, created: u64) -> bool {
    let h = unsafe { OpenProcess(0x1000 | 0x100000, 0, pid) };
    if h.is_null() {
        return unsafe { GetLastError() } == 87;
    }
    let proved =
        creation(h).is_some_and(|c| c != created) || unsafe { WaitForSingleObject(h, 0) } == 0;
    unsafe {
        let _ = CloseHandle(HANDLE(h));
    }
    proved
}
pub(crate) fn recover_orphans() {
    if !crate::control_fixture::safe_standard() {
        return;
    }
    RECOVERED.get_or_init(|| {
        let Ok(base) = base_path(false) else {
            CLEANUP_FAILED.store(true, Ordering::SeqCst);
            return;
        };
        let Some(base) = base else { return };
        let Ok(entries) = std::fs::read_dir(&base) else {
            CLEANUP_FAILED.store(true, Ordering::SeqCst);
            return;
        };
        let mut count = 0;
        for e in entries {
            count += 1;
            let Ok(e) = e else {
                CLEANUP_FAILED.store(true, Ordering::SeqCst);
                return;
            };
            let path = e.path();
            let Some((pid, created)) = marker(&path, &base) else {
                CLEANUP_FAILED.store(true, Ordering::SeqCst);
                return;
            };
            let mut left = 20000;
            if count > 64
                || !dead_owner(pid, created)
                || !scan_no_reparse(&path, 0, &mut left)
                || std::fs::remove_dir_all(&path).is_err()
                || path.exists()
            {
                CLEANUP_FAILED.store(true, Ordering::SeqCst);
                return;
            }
        }
    });
}
fn new_profile(nonce: &str) -> Option<tempfile::TempDir> {
    recover_orphans();
    if CLEANUP_FAILED.load(Ordering::SeqCst) {
        return None;
    }
    let base = base_path(true).ok()??;
    let profile = tempfile::Builder::new()
        .prefix(PREFIX)
        .tempdir_in(&base)
        .ok()?;
    let identity = exact_profile(&base, profile.path())?;
    let created = creation(unsafe { GetCurrentProcess() })?;
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(profile.path().join(MARKER))
        .ok()?;
    use std::io::Write;
    write!(
        f,
        "VES-313-SYNTHETIC-ONLY\n{}\n{}\n{}\n{}\n",
        std::process::id(),
        created,
        nonce,
        identity
    )
    .ok()?;
    f.sync_all().ok()?;
    Some(profile)
}
struct Owned {
    process: usize,
    job: usize,
    pid: u32,
    created: u64,
    image: PathBuf,
    profile: Option<tempfile::TempDir>,
}
impl Owned {
    fn launch(
        path: PathBuf,
        profile: tempfile::TempDir,
        args: &[String],
        keep: &dyn Fn() -> bool,
    ) -> Option<Self> {
        let mut parts = vec![quote(path.to_str()?)?];
        for a in args {
            parts.push(quote(a)?);
        }
        let mut cmd = wide(&parts.join(" "));
        let app = wide(path.to_str()?);
        let mut si: Startup = unsafe { std::mem::zeroed() };
        si.size = std::mem::size_of::<Startup>() as u32;
        let mut pi: ProcessInfo = unsafe { std::mem::zeroed() };
        // Suspended prevents Chromium descendants escaping before Job attachment.
        if unsafe {
            CreateProcessW(
                app.as_ptr(),
                cmd.as_mut_ptr(),
                NULL,
                NULL,
                0,
                4,
                NULL,
                std::ptr::null(),
                &mut si,
                &mut pi,
            )
        } == 0
        {
            return None;
        }
        let job = unsafe { CreateJobObjectW(None, None) }.ok();
        let success = job.as_ref().is_some_and(|j| unsafe {
            let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            SetInformationJobObject(
                *j,
                JobObjectExtendedLimitInformation,
                std::ptr::from_ref(&limits).cast(),
                std::mem::size_of_val(&limits) as u32,
            )
            .is_ok()
                && AssignProcessToJobObject(*j, HANDLE(pi.process)).is_ok()
        });
        let created = creation(pi.process);
        if !success
            || created.is_none()
            || image(pi.process).as_ref() != Some(&path)
            || !crate::control_fixture::standard_handle(pi.process as usize)
        {
            unsafe {
                TerminateProcess(pi.process, 1);
                let _ = CloseHandle(HANDLE(pi.thread));
                let _ = CloseHandle(HANDLE(pi.process));
                if let Some(j) = job {
                    let _ = CloseHandle(j);
                }
            }
            return None;
        }
        let job = job?;
        if !keep() || unsafe { ResumeThread(pi.thread) } == u32::MAX {
            unsafe {
                let _ = TerminateJobObject(job, 1);
                let _ = CloseHandle(job);
                let _ = CloseHandle(HANDLE(pi.thread));
                let _ = CloseHandle(HANDLE(pi.process));
            }
            return None;
        }
        unsafe {
            let _ = CloseHandle(HANDLE(pi.thread));
        }
        Some(Self {
            process: pi.process as usize,
            job: job.0 as usize,
            pid: pi.pid,
            created: created?,
            image: path,
            profile: Some(profile),
        })
    }
    fn diagnostic_status(&self, refusal: bool) {
        // Only a read-only observation after a failed operation, never a
        // substitute for the process, token, target or guard checks.
        let h = self.process as Handle;
        let process = if refusal { "process_refusal" } else { "process" };
        let job = if refusal { "job_refusal" } else { "job" };
        let bit = if refusal { 10 } else { 0 };
        let wait = unsafe { WaitForSingleObject(h, 0) };
        diag_once(bit, process, match wait {
            0x102 => "wait_running",
            0 => "wait_exited",
            u32::MAX => "wait_failed",
            _ => "wait_other",
        });
        let mut code = 0u32;
        if unsafe { GetExitCodeProcess(h, &mut code) } != 0 {
            diag_once(bit + 1, process, &format!("exit_{code:08x}"));
        } else {
            diag_once(bit + 1, process, "exit_unavailable");
        }
        let mut info = JOBOBJECT_BASIC_ACCOUNTING_INFORMATION::default();
        let queried = unsafe { QueryInformationJobObject(
            Some(HANDLE(self.job as Handle)),
            JobObjectBasicAccountingInformation,
            std::ptr::from_mut(&mut info).cast(),
            std::mem::size_of_val(&info) as u32,
            None,
        ) }.is_ok();
        diag_once(bit + 2, job, if !queried { "query_failed" } else {
            match info.ActiveProcesses {
                0 => "active_zero",
                1 => "active_one",
                _ => "active_many",
            }
        });
    }
    fn alive(&self) -> bool {
        let h = self.process as Handle;
        if unsafe { WaitForSingleObject(h, 0) } != 0x102 {
            diag_once(3, "process", "wait_refusal");
            return false;
        }
        if creation(h) != Some(self.created) {
            diag_once(4, "process", "creation_refusal");
            return false;
        }
        if image(h).as_ref() != Some(&self.image) {
            diag_once(5, "process", "image_refusal");
            return false;
        }
        if !crate::control_fixture::standard_handle(self.process) {
            diag_once(6, "process", "token_refusal");
            return false;
        }
        true
    }
    fn profile(&self) -> Option<&Path> {
        Some(self.profile.as_ref()?.path())
    }
}
impl Drop for Owned {
    fn drop(&mut self) {
        let j = HANDLE(self.job as Handle);
        unsafe {
            let _ = TerminateJobObject(j, 1);
        }
        let end = Instant::now() + Duration::from_millis(500);
        let mut empty = false;
        while Instant::now() < end {
            let mut info = JOBOBJECT_BASIC_ACCOUNTING_INFORMATION::default();
            if unsafe {
                QueryInformationJobObject(
                    Some(j),
                    JobObjectBasicAccountingInformation,
                    std::ptr::from_mut(&mut info).cast(),
                    std::mem::size_of_val(&info) as u32,
                    None,
                )
            }
            .is_ok()
                && info.ActiveProcesses == 0
            {
                empty = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(15));
        }
        unsafe {
            let _ = CloseHandle(j);
            let _ = CloseHandle(HANDLE(self.process as Handle));
        }
        if !empty {
            CLEANUP_FAILED.store(true, Ordering::SeqCst);
        }
        if let Some(profile) = self.profile.take() {
            let path = profile.path().to_owned();
            let mut left = 20000;
            let verified = base_path(false).ok().flatten().is_some_and(|base| {
                marker(&path, &base).is_some_and(|(pid, created)| {
                    pid == std::process::id()
                        && creation(unsafe { GetCurrentProcess() }) == Some(created)
                })
            });
            if !empty || !verified || !scan_no_reparse(&path, 0, &mut left) {
                let _ = profile.keep();
                CLEANUP_FAILED.store(true, Ordering::SeqCst);
            } else if profile.close().is_err() || path.exists() {
                CLEANUP_FAILED.store(true, Ordering::SeqCst);
            }
        }
    }
}
struct Wire {
    ws: WebSocket<TcpStream>,
    seq: u64,
}
impl Wire {
    fn connect(port: u16, path: &str) -> Option<Self> {
        if port == 0
            || !path.starts_with("/devtools/browser/")
            || path.len() > 100
            || !path[18..]
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        {
            return None;
        }
        let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
        let stream = TcpStream::connect_timeout(&addr, Duration::from_millis(200)).ok()?;
        stream
            .set_read_timeout(Some(Duration::from_millis(100)))
            .ok()?;
        stream
            .set_write_timeout(Some(Duration::from_millis(100)))
            .ok()?;
        let config = WebSocketConfig::default()
            .max_message_size(Some(128 * 1024))
            .max_frame_size(Some(128 * 1024));
        let (ws, _) =
            client_with_config(format!("ws://127.0.0.1:{port}{path}"), stream, Some(config))
                .ok()?;
        Some(Self { ws, seq: 0 })
    }
    fn call(
        &mut self,
        session: Option<&str>,
        method: &str,
        params: Value,
        keep: &dyn Fn() -> bool,
    ) -> Option<Value> {
        let stage = match method {
            "Target.getTargets" => "targets",
            "Target.attachToTarget" => "attach",
            "Runtime.evaluate" => "runtime",
            _ => "other",
        };
        diag(stage, "begin");
        if !keep() {
            diag(stage, "keep_false");
            return None;
        }
        diag(stage, "keep_true");
        self.seq = self.seq.checked_add(1)?;
        let id = self.seq;
        let mut msg = json!({"id":id,"method":method,"params":params});
        if let Some(session) = session {
            msg["sessionId"] = json!(session);
        }
        let sent = self.ws.send(Message::Text(msg.to_string().into()));
        diag(stage, if sent.is_ok() { "sent" } else { "send_error" });
        sent.ok()?;
        let until = Instant::now() + CALL_LIMIT;
        while Instant::now() < until && keep() {
            match self.ws.read() {
                Ok(Message::Text(s)) => {
                    let Ok(v) = serde_json::from_str::<Value>(&s) else {
                        continue;
                    };
                    if v["id"].as_u64() != Some(id) {
                        let event = match v["method"].as_str() {
                            Some("Target.targetDestroyed") => Some("target_destroyed"),
                            Some("Target.detachedFromTarget") => Some("target_detached"),
                            Some("Inspector.targetCrashed") | Some("Target.targetCrashed") => Some("target_crash"),
                            Some("Inspector.detached") => Some("inspector_detached"),
                            _ => None,
                        };
                        if let Some(ev) = event { diag(stage, ev); }
                        continue;
                    }
                    diag(stage, "id_match");
                    if let Some(expected) = session {
                        diag(stage, match v["sessionId"].as_str() {
                            Some(actual) if actual == expected => "session_match",
                            Some(_) => "session_mismatch",
                            None => "session_absent",
                        });
                    }
                    if v.get("error").is_some() {
                        diag(stage, "response_error");
                        return None;
                    }
                    diag(stage, if v.get("result").is_some() { "result" } else { "result_absent" });
                    return Some(v["result"].clone());
                }
                Ok(Message::Close(_)) => {
                    diag(stage, "closed");
                    return None;
                },
                Err(tungstenite::Error::Io(e))
                    if matches!(
                        e.kind(),
                        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                    ) => {}
                Err(e) => {
                    use tungstenite::error::ProtocolError;
                    use std::io::ErrorKind;
                    diag(stage, match e {
                        tungstenite::Error::ConnectionClosed => "read_normal_close",
                        tungstenite::Error::AlreadyClosed => "read_already_closed",
                        tungstenite::Error::Protocol(ProtocolError::ResetWithoutClosingHandshake) => "read_peer_reset",
                        tungstenite::Error::Protocol(_) => "read_protocol",
                        tungstenite::Error::Io(e) => match e.kind() {
                            ErrorKind::ConnectionReset => "read_connection_reset",
                            ErrorKind::ConnectionAborted => "read_connection_aborted",
                            ErrorKind::BrokenPipe => "read_broken_pipe",
                            ErrorKind::UnexpectedEof => "read_eof",
                            ErrorKind::NotConnected => "read_not_connected",
                            _ => "read_io_other",
                        },
                        tungstenite::Error::Capacity(_) => "read_capacity",
                        tungstenite::Error::Utf8(_) => "read_utf8",
                        tungstenite::Error::AttackAttempt => "read_attack_attempt",
                        _ => "read_other",
                    });
                    return None;
                }
                _ => {}
            }
        }
        diag(stage, if Instant::now() >= until { "timeout" } else { "keep_false" });
        None
    }
}
struct Browser {
    owned: Owned,
    guard: Guard,
    wire: Wire,
    target: String,
    session: String,
    root: String,
    origin: Origin,
    stop: u64,
}
static LIVE: Mutex<Option<Browser>> = Mutex::new(None);
static CLEANUP_QUEUED: AtomicBool = AtomicBool::new(false);
static OWNER: AtomicI64 = AtomicI64::new(-1);
fn clear(slot: &mut Option<Browser>) {
    slot.take();
    OWNER.store(-1, Ordering::SeqCst);
}
fn clean(slot: &mut Option<Browser>) {
    if slot
        .as_ref()
        .is_some_and(|b| b.stop != stop_epoch() || !b.owned.alive() || b.guard.breached())
    {
        clear(slot)
    }
}
pub(crate) fn request_stop() {
    if let Ok(mut slot) = LIVE.try_lock() {
        clean(&mut slot);
        return;
    }
    // A synchronous read/launch may hold the lock. Its keep predicate also
    // observes the global fence; this bounded retry cleans on lock release.
    if CLEANUP_QUEUED.swap(true, Ordering::SeqCst) {
        return;
    }
    if std::thread::Builder::new()
        .name("browser-stop".into())
        .spawn(|| {
            let until = Instant::now() + Duration::from_secs(2);
            loop {
                if let Ok(mut slot) = LIVE.try_lock() {
                    CLEANUP_QUEUED.store(false, Ordering::SeqCst);
                    clean(&mut slot);
                    return;
                }
                if Instant::now() >= until {
                    break;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            CLEANUP_QUEUED.store(false, Ordering::SeqCst);
            // All in-flight operations check the fence before returning.
        })
        .is_err()
    {
        CLEANUP_QUEUED.store(false, Ordering::SeqCst);
    }
}
pub(crate) fn is_owner(bot: i64) -> bool {
    OWNER.load(Ordering::SeqCst) == bot
}
pub(crate) fn has_worker(root: &Path) -> bool {
    let Some(r) = root_identity(root) else {
        return false;
    };
    LIVE.try_lock()
        .map(|mut s| {
            clean(&mut s);
            s.as_ref().is_some_and(|b| b.root == r)
        })
        .unwrap_or(true)
}
fn eval(wire: &mut Wire, session: &str, expr: String, keep: &dyn Fn() -> bool) -> Option<Value> {
    let result = wire.call(
        Some(session),
        "Runtime.evaluate",
        json!({"expression":expr,"returnByValue":true,"awaitPromise":false}),
        keep,
    )?;
    if result.get("exceptionDetails").is_some() {
        diag("eval", "exception");
        return None;
    }
    diag("eval", if result["result"].get("value").is_none() { "value_absent" }
        else if result["result"]["value"].is_null() { "value_null" } else { "value_present" });
    Some(result["result"]["value"].clone())
}
fn script_prefix(url: &str, nonce: &str, page: &str) -> String {
    // All strings are fixed host-generated and JSON escaped. No user/model JS.
    format!(
        r#"const expectUrl={},token={},page={},sample={};const probe=()=>{{
 if(location.href!==expectUrl||document.documentElement.dataset.vestraNonce!==token||document.documentElement.dataset.vestraPage!==page)return null;
 const b=document.getElementById('counter-button'),f=document.getElementById('sample'),v=document.getElementById('counter-value'),label=document.getElementById('lab-label'),form=document.getElementById('fixture-form');
 if(!b||!f||!v||!label||!form||b.tagName!=='BUTTON'||b.type!=='button'||f.tagName!=='INPUT'||f.type!=='text'||b.disabled||f.disabled||document.querySelectorAll('input').length!==1||label.textContent!=='Vestra synthetic browser fixture'||b.getBoundingClientRect().width<=0||f.getBoundingClientRect().width<=0)return null;
 const count=Number(v.textContent);if(!Number.isInteger(count)||count<0||count>100||!(f.value===''||f.value===sample))return null;
 return {{page,count,empty:f.value==='',fixed:f.value===sample}};
 }};"#,
        json!(url),
        json!(nonce),
        json!(page),
        json!(SAMPLE)
    )
}
// The regular Target.getTargets command is already required for exact startup
// discovery. Revalidate the same attached ID and fixed URL without depending
// on the experimental Target.getTargetInfo command or rebinding a session.
fn verified_target_page(
    wire: &mut Wire,
    target: &str,
    urls: [String; 2],
    keep: &dyn Fn() -> bool,
) -> Option<(&'static str, String)> {
    if target.is_empty() || !keep() {
        return None;
    }
    let r = wire.call(None, "Target.getTargets", json!({}), keep)?;
    let rows = r["targetInfos"].as_array()?;
    let mut matching = rows
        .iter()
        .filter(|row| row["targetId"].as_str() == Some(target));
    let info = matching.next()?;
    if matching.next().is_some() || info["type"].as_str() != Some("page") {
        return None;
    }
    let current = info["url"].as_str()?;
    let duplicates = rows
        .iter()
        .filter(|row| row["type"].as_str() == Some("page") && row["url"].as_str() == Some(current))
        .count();
    if duplicates != 1 || !keep() {
        return None;
    }
    for (name, url) in ["one", "two"].into_iter().zip(urls) {
        if current == url {
            return Some((name, url));
        }
    }
    None
}

fn page_and_url(b: &mut Browser, keep: &dyn Fn() -> bool) -> Option<(&'static str, String)> {
    if !b.owned.alive() {
        diag_once(7, "snapshot", "process_refusal");
        b.owned.diagnostic_status(true);
        return None;
    }
    if b.guard.breached() {
        diag_once(8, "snapshot", "guard_refusal");
        b.owned.diagnostic_status(true);
        return None;
    }
    verified_target_page(
        &mut b.wire,
        &b.target,
        [b.guard.url("one"), b.guard.url("two")],
        keep,
    )
}
fn snapshot(b: &mut Browser, keep: &dyn Fn() -> bool) -> Option<(&'static str, Value)> {
    let (p, url) = page_and_url(b, keep)?;
    let expr = format!(
        "(()=>{{{} return probe();}})()",
        script_prefix(&url, &b.guard.nonce, p)
    );
    diag("snapshot", "target_matched");
    let Some(state) = eval(&mut b.wire, &b.session, expr, keep) else {
        b.owned.diagnostic_status(false);
        diag_once(9, "snapshot", if b.guard.breached() { "guard_breached" } else { "guard_intact" });
        return None;
    };
    if state["page"].as_str() != Some(p)
        || state["count"].as_u64().is_none()
        || state["empty"].as_bool().is_none()
        || state["fixed"].as_bool().is_none()
    {
        diag("snapshot", "dom_invalid");
        return None;
    }
    diag("snapshot", "dom_valid");
    Some((p, state))
}
fn proof(
    b: &mut Browser,
    op: BrowserOp,
    keep: &dyn Fn() -> bool,
) -> Option<(Proof, &'static str, Value)> {
    let (page, state) = snapshot(b, keep)?;
    if matches!(op, BrowserOp::Fill) && state["empty"].as_bool() != Some(true) {
        return None;
    }
    if matches!(op, BrowserOp::Click) && state["count"].as_u64()? >= 100 {
        return None;
    }
    let display = match op {
        BrowserOp::Read => "Synthetic browser: verified fixed fixture label".into(),
        BrowserOp::Fill => "Synthetic browser: ordinary fixed text field".into(),
        BrowserOp::Click => "Synthetic browser: fixed increment button".into(),
        BrowserOp::Navigate => format!(
            "Synthetic browser: page {}",
            if page == "one" { "two" } else { "one" }
        ),
        _ => return None,
    };
    let identity = hash(format!(
        "browser-lab-v1:{}:{}:{}:{}:{}:{}:{}:{state}",
        b.owned.pid,
        b.owned.created,
        b.owned.profile()?.display(),
        b.guard.nonce,
        b.target,
        b.session,
        op.name()
    ));
    let kind = if matches!(op, BrowserOp::Fill | BrowserOp::Click) {
        TargetKind::Field
    } else {
        TargetKind::Window
    };
    Some((
        Proof {
            kind,
            identity,
            display,
            geometry: None,
        },
        page,
        state,
    ))
}
pub(crate) fn attest(root: &Path, origin: &Origin, op: BrowserOp) -> Option<Proof> {
    let before = stop_epoch();
    recover_orphans();
    if origin.route != hash(ROUTE) || CLEANUP_FAILED.load(Ordering::SeqCst) {
        return None;
    }
    let r = root_identity(root)?;
    let mut slot = LIVE.try_lock().ok()?;
    clean(&mut slot);
    if op == BrowserOp::Launch {
        if slot.is_some() || crate::control_fixture::has_worker(root) {
            return None;
        }
        return Some(Proof {
            kind: TargetKind::App,
            identity: executable()?.1,
            display: "Vestra synthetic browser (dedicated local fixture)".into(),
            geometry: None,
        });
    }
    let b = slot.as_mut()?;
    if b.root != r || b.origin != *origin {
        return None;
    }
    let found = proof(b, op, &|| stop_epoch() == before).map(|x| x.0);
    if stop_epoch() != before {
        clean(&mut slot);
        return None;
    }
    found
}
fn launch(
    root: String,
    origin: Origin,
    expected: &Proof,
    nonce: &str,
    stop: u64,
    keep: &dyn Fn() -> bool,
) -> Option<Browser> {
    diag("launch", "begin");
    let (exe, id) = executable()?;
    if expected.identity != id || !keep() {
        return None;
    }
    let guard = Guard::start(nonce)?;
    let profile = new_profile(nonce)?;
    let url = guard.url("one");
    let args = vec![
        format!("--user-data-dir={}", profile.path().to_str()?),
        "--remote-debugging-address=127.0.0.1".into(),
        "--remote-debugging-port=0".into(),
        "--no-first-run".into(),
        "--no-default-browser-check".into(),
        "--disable-extensions".into(),
        "--force-renderer-accessibility".into(),
        "--disable-sync".into(),
        "--disable-background-networking".into(),
        "--disable-background-mode".into(),
        "--disable-quic".into(),
        "--force-webrtc-ip-handling-policy=disable_non_proxied_udp".into(),
        "--proxy-bypass-list=<-loopback>".into(),
        "--host-resolver-rules=MAP * ~NOTFOUND, EXCLUDE 127.0.0.1".into(),
        "--disable-component-update".into(),
        "--disable-default-apps".into(),
        "--disable-features=OptimizationGuideModelDownloading,MediaRouter".into(),
        format!("--proxy-server=http://127.0.0.1:{}", guard.port),
        format!("--app={url}"),
    ];
    let owned = Owned::launch(exe, profile, &args, keep)?;
    diag("launch", "owned_ready");
    let until = Instant::now() + START_LIMIT;
    let mut wire = loop {
        if !keep() {
            diag("launch", "keep_false");
            return None;
        }
        if !owned.alive() {
            diag("launch", "process_refusal");
            owned.diagnostic_status(true);
            return None;
        }
        if guard.breached() {
            diag("launch", "guard_refusal");
            owned.diagnostic_status(true);
            return None;
        }
        if Instant::now() >= until {
            diag("launch", "deadline");
            return None;
        }
        if let Ok(s) = std::fs::read_to_string(owned.profile()?.join("DevToolsActivePort")) {
            let mut parts = s.lines();
            if let (Some(p), Some(path)) = (
                parts.next().and_then(|x| x.parse::<u16>().ok()),
                parts.next(),
            ) {
                if let Some(w) = Wire::connect(p, path) {
                    diag("launch", "wire_ready");
                    break w;
                }
            }
        }
        std::thread::sleep(Duration::from_millis(30));
    };
    let target = loop {
        if !keep() {
            diag("launch", "keep_false");
            return None;
        }
        if !owned.alive() {
            diag("launch", "process_refusal");
            owned.diagnostic_status(true);
            return None;
        }
        if guard.breached() {
            diag("launch", "guard_refusal");
            owned.diagnostic_status(true);
            return None;
        }
        if Instant::now() >= until {
            diag("launch", "deadline");
            return None;
        }
        if let Some(r) = wire.call(None, "Target.getTargets", json!({}), keep) {
            if let Some(rows) = r["targetInfos"].as_array() {
                let exact: Vec<_> = rows
                    .iter()
                    .filter(|t| {
                        t["type"].as_str() == Some("page")
                            && t["url"].as_str() == Some(url.as_str())
                    })
                    .collect();
                if exact.len() == 1 {
                    diag("launch", "exact_target");
                    break exact[0]["targetId"].as_str()?.to_owned();
                }
            }
        }
        std::thread::sleep(Duration::from_millis(30));
    };
    let Some(attached) = wire.call(
        None,
        "Target.attachToTarget",
        json!({"targetId":target,"flatten":true}),
        keep,
    ) else {
        owned.diagnostic_status(false);
        diag_once(9, "launch", if guard.breached() { "guard_breached" } else { "guard_intact" });
        return None;
    };
    let session = attached["sessionId"].as_str()?.to_owned();
    diag("launch", "session_ready");
    let mut b = Browser {
        owned,
        guard,
        wire,
        target,
        session,
        root,
        origin,
        stop,
    };
    loop {
        if !keep() || Instant::now() >= until {
            diag("launch", if Instant::now() >= until { "deadline" } else { "keep_false" });
            return None;
        }
        if snapshot(&mut b, keep).is_some() {
            diag("launch", "complete");
            return Some(b);
        }
        std::thread::sleep(Duration::from_millis(30));
    }
}
pub(crate) fn execute(
    root: &Path,
    origin: &Origin,
    op: BrowserOp,
    expected: &Proof,
    nonce: &str,
    cancel: &Cancel,
    valid: &dyn Fn() -> bool,
) -> Execution {
    if origin.route != hash(ROUTE) || CLEANUP_FAILED.load(Ordering::SeqCst) {
        return Execution::Failed;
    }
    let Some(r) = root_identity(root) else {
        return Execution::Failed;
    };
    let Ok(mut slot) = LIVE.try_lock() else {
        return Execution::Failed;
    };
    clean(&mut slot);
    let before = stop_epoch();
    let keep = || stop_epoch() == before && !cancel.cancelled() && valid();
    if !keep() {
        clear(&mut slot);
        return Execution::Stopped;
    }
    if op == BrowserOp::Launch {
        if slot.is_some() || crate::control_fixture::has_worker(root) {
            return Execution::Failed;
        }
        let Some(b) = launch(r, origin.clone(), expected, nonce, before, &keep) else {
            return if cancel.cancelled() {
                Execution::Stopped
            } else {
                Execution::Failed
            };
        };
        *slot = Some(b);
        OWNER.store(origin.bot, Ordering::SeqCst);
        if !keep() {
            clear(&mut slot);
            return Execution::Stopped;
        }
        return Execution::Completed;
    }
    let Some(b) = slot.as_mut() else {
        return Execution::Failed;
    };
    if b.root != r || b.origin != *origin {
        return Execution::Failed;
    }
    let Some((fresh, page, state)) = proof(b, op, &keep) else {
        clear(&mut slot);
        return Execution::Failed;
    };
    if &fresh != expected {
        return Execution::Failed;
    }
    if !keep() {
        clear(&mut slot);
        return Execution::Stopped;
    }
    let result = if op == BrowserOp::Navigate {
        let next = if page == "one" { "two" } else { "one" };
        let url = b.guard.url(next);
        let offered = b
            .wire
            .call(Some(&b.session), "Page.navigate", json!({"url":url}), &keep);
        if offered.is_none() {
            false
        } else {
            let until = Instant::now() + Duration::from_secs(3);
            let mut ok = false;
            while keep() && Instant::now() < until {
                if snapshot(b, &keep).is_some_and(|(p, _)| p == next) {
                    ok = true;
                    break;
                }
                std::thread::sleep(Duration::from_millis(30));
            }
            ok
        }
    } else {
        let url = b.guard.url(page);
        let tail = match op {
            BrowserOp::Read => "return true;",
            BrowserOp::Fill => {
                "const f=document.getElementById('sample');f.value=sample;f.dispatchEvent(new Event('input',{bubbles:true}));return probe()?.fixed===true;"
            }
            BrowserOp::Click => {
                "document.getElementById('counter-button').click();return probe()?.count===before.count+1;"
            }
            _ => return Execution::Failed,
        };
        let expr = format!(
            "(()=>{{{} const before=probe(),expected={state};if(!before||!Object.keys(expected).every(k=>before[k]===expected[k]))return false;{tail}}})()",
            script_prefix(&url, &b.guard.nonce, page)
        );
        eval(&mut b.wire, &b.session, expr, &keep).and_then(|v| v.as_bool()) == Some(true)
    };
    if !result || !keep() || b.guard.breached() {
        clear(&mut slot);
        return Execution::Uncertain;
    }
    Execution::Completed
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn orphan_marker_binds_exact_profile_owner_and_rejects_copied_marker() {
        let base = tempfile::tempdir().unwrap();
        let base_path = base.path().canonicalize().unwrap();
        let p = tempfile::Builder::new()
            .prefix(PREFIX)
            .tempdir_in(&base_path)
            .unwrap();
        let identity = exact_profile(&base_path, p.path()).unwrap();
        let pid = std::process::id();
        let created = creation(unsafe { GetCurrentProcess() }).unwrap();
        let content = format!(
            "VES-313-SYNTHETIC-ONLY\n{pid}\n{created}\n{}\n{identity}\n",
            "a".repeat(64)
        );
        std::fs::write(p.path().join(MARKER), &content).unwrap();
        assert_eq!(marker(p.path(), &base_path), Some((pid, created)));
        assert!(!dead_owner(pid, created));
        let copied = tempfile::Builder::new()
            .prefix(PREFIX)
            .tempdir_in(&base_path)
            .unwrap();
        std::fs::write(copied.path().join(MARKER), content).unwrap();
        assert!(
            marker(copied.path(), &base_path).is_none(),
            "marker cannot authorize another directory"
        );
        let mut left = 200;
        assert!(scan_no_reparse(p.path(), 0, &mut left));
    }

    use std::{net::TcpListener, sync::Arc, thread};

    fn cdp_fixture(
        rows: Value,
        stop: Option<Arc<AtomicBool>>,
    ) -> (Wire, thread::JoinHandle<Vec<String>>) {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = thread::spawn(move || {
            let (socket, _) = listener.accept().unwrap();
            socket.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
            let mut ws = tungstenite::accept(socket).unwrap();
            let mut methods = Vec::new();
            while let Ok(Message::Text(msg)) = ws.read() {
                let value: Value = serde_json::from_str(&msg).unwrap();
                let id = value["id"].as_u64().unwrap();
                let method = value["method"].as_str().unwrap();
                methods.push(method.to_owned());
                let response = if method == "Target.getTargets" {
                    json!({"id":id,"result":{"targetInfos":rows}})
                } else if method == "Target.getTargetInfo" {
                    json!({"id":id,"error":{"code":-32601,"message":"unsupported synthetic experimental method"}})
                } else {
                    panic!("unexpected synthetic CDP request")
                };
                if let Some(stop) = &stop {
                    stop.store(true, Ordering::SeqCst);
                }
                ws.send(Message::Text(response.to_string().into())).unwrap();
            }
            methods
        });
        let wire = Wire::connect(port, "/devtools/browser/qa-fixture").unwrap();
        (wire, server)
    }

    fn cdp_row(id: &str, kind: &str, url: &str) -> Value {
        json!({"targetId":id,"type":kind,"url":url})
    }
    fn cdp_urls() -> [String; 2] {
        [
            "http://127.0.0.1:1234/lab/qa/one".into(),
            "http://127.0.0.1:1234/lab/qa/two".into(),
        ]
    }

    #[test]
    fn stable_target_list_works_with_unsupported_experimental_target_info() {
        let u = cdp_urls();
        let (mut wire, server) =
            cdp_fixture(json!([cdp_row("qa-target", "page", &u[0])]), None);
        let result = verified_target_page(&mut wire, "qa-target", u.clone(), &|| true);
        drop(wire);
        let requests = server.join().unwrap();
        assert_eq!(
            result,
            Some(("one", u[0].clone())),
            "regular list supports exact proof even when experimental method unavailable: {requests:?}"
        );
        assert_eq!(requests, vec!["Target.getTargets"]);
    }

    #[test]
    fn exact_identity_is_never_retargeted_or_ambiguous() {
        let u = cdp_urls();
        for rows in [
            json!([cdp_row("foreign", "page", &u[0])]),
            json!([cdp_row("qa-target", "page", "http://127.0.0.1:1234/forbidden")]),
            json!([cdp_row("qa-target", "worker", &u[0])]),
            json!([cdp_row("qa-target", "page", &u[0]), cdp_row("qa-target", "page", &u[1])]),
            json!([cdp_row("qa-target", "page", &u[0]), cdp_row("other", "page", &u[0])]),
            json!([]),
        ] {
            let (mut wire, server) = cdp_fixture(rows, None);
            assert!(verified_target_page(&mut wire, "qa-target", u.clone(), &|| true).is_none());
            drop(wire);
            assert_eq!(server.join().unwrap(), vec!["Target.getTargets"]);
        }
    }

    #[test]
    fn other_page_and_cancel_still_exact() {
        let u = cdp_urls();
        let (mut wire, server) = cdp_fixture(
            json!([cdp_row("qa-target", "page", &u[1]), cdp_row("other", "worker", "internal")]),
            None,
        );
        assert_eq!(
            verified_target_page(&mut wire, "qa-target", u.clone(), &|| true),
            Some(("two", u[1].clone()))
        );
        assert!(verified_target_page(&mut wire, "qa-target", u, &|| false).is_none());
        drop(wire);
        assert_eq!(server.join().unwrap(), vec!["Target.getTargets"]);
    }

    #[test]
    fn stop_during_target_list_reply_cannot_attest_page() {
        let u = cdp_urls();
        let stop = Arc::new(AtomicBool::new(false));
        let (mut wire, server) = cdp_fixture(
            json!([cdp_row("qa-target", "page", &u[0])]),
            Some(stop.clone()),
        );
        assert!(
            verified_target_page(&mut wire, "qa-target", u, &|| !stop.load(Ordering::SeqCst))
                .is_none()
        );
        drop(wire);
        assert_eq!(server.join().unwrap(), vec!["Target.getTargets"]);
    }
}
