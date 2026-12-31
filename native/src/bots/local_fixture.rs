//! #373: bounded host-owned synthetic local fixture. Not a model tool, shell,
//! arbitrary patcher or general local execution grant. No customer files.
use super::control;
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

const PREFIX: &str = "vestra-local-fixture-";
const SOURCE: &str = "source.txt";
const TARGET: &str = "result.txt";
const BEFORE: &[u8] = b"status=old\n";
const AFTER: &[u8] = b"status=ready\n";
const DIFF: &str = "--- source.txt\n+++ result.txt\n@@ -1 +1 @@\n-status=old\n+status=ready";
const FLAG: &str = "--vestra-local-fixture-worker";
const TTL: Duration = Duration::from_secs(30);
const HARD_TIMEOUT: Duration = Duration::from_secs(3);
static SESSION: OnceLock<String> = OnceLock::new();
// Pin the exact installed image at ordinary application startup, before any
// approval can be proposed. Failure disables command fixtures, not patches.
static SELF_PIN: OnceLock<Option<(PathBuf, Identity, String)>> = OnceLock::new();
static LIVE: Mutex<Live> = Mutex::new(Live {
    pending: None,
    running: None,
});

fn error(e: impl std::fmt::Display) -> String {
    e.to_string()
}
fn sha(bytes: impl AsRef<[u8]>) -> String {
    format!("{:x}", Sha256::digest(bytes.as_ref()))
}
fn now() -> i64 {
    chrono::Utc::now().timestamp()
}
pub fn supported() -> bool {
    cfg!(all(windows, not(feature = "store")))
}
fn usable() -> bool {
    !cfg!(feature = "store") && (cfg!(windows) || cfg!(test))
}
fn session(db: &Connection) -> Result<&'static str, String> {
    if SESSION.get().is_none() {
        let fresh: String = db
            .query_row("SELECT lower(hex(randomblob(32)))", [], |r| r.get(0))
            .map_err(error)?;
        let _ = SESSION.set(fresh);
    }
    SESSION
        .get()
        .map(String::as_str)
        .ok_or("Fixture session unavailable.".into())
}
fn workspace(root: &Path) -> Result<String, String> {
    let p = root
        .canonicalize()
        .map_err(|_| "Fixture workspace unavailable.")?;
    if !p.is_dir() {
        return Err("Fixture workspace unavailable.".into());
    }
    Ok(sha(p.to_str().ok_or("Fixture workspace unavailable.")?))
}
pub(super) fn migrate(db: &Connection) -> Result<(), String> {
    db.execute_batch("CREATE TABLE IF NOT EXISTS bot_local_fixture_permissions(
      bot INTEGER PRIMARY KEY REFERENCES bots(id) ON DELETE CASCADE,
      enabled INTEGER NOT NULL CHECK(enabled IN(0,1)),revision INTEGER NOT NULL CHECK(revision>=0));
      CREATE TABLE IF NOT EXISTS bot_local_fixture_audit(
      id INTEGER PRIMARY KEY AUTOINCREMENT,bot INTEGER NOT NULL,workspace TEXT NOT NULL,session TEXT NOT NULL,
      kind TEXT NOT NULL,digest TEXT NOT NULL,source_sha TEXT NOT NULL,output_sha TEXT NOT NULL DEFAULT '',
      revision INTEGER NOT NULL,stop_epoch INTEGER NOT NULL,proposed_at INTEGER NOT NULL,decided_at INTEGER,accepted_at INTEGER,decision TEXT NOT NULL DEFAULT '',
      state TEXT NOT NULL CHECK(state IN('waiting','claimed','completed','rejected','denied','failed','uncertain','expired','stopped','interrupted','disabled','timeout','stale')),
      reason TEXT NOT NULL,exit_code INTEGER,stdout_summary TEXT NOT NULL DEFAULT '',stderr_summary TEXT NOT NULL DEFAULT '');
      CREATE INDEX IF NOT EXISTS bot_local_fixture_audit_bot ON bot_local_fixture_audit(bot,id);").map_err(error)
}
fn eligible(db: &Connection, bot: i64) -> Result<bool, String> {
    db.query_row(
        "SELECT EXISTS(SELECT 1 FROM bots WHERE id=? AND archived=0 AND project IS NULL)",
        [bot],
        |r| r.get(0),
    )
    .map_err(error)
}
fn grant(db: &Connection, bot: i64) -> Result<(bool, i64), String> {
    if !usable() || !eligible(db, bot)? {
        return Ok((false, 0));
    }
    Ok(db
        .query_row(
            "SELECT enabled,revision FROM bot_local_fixture_permissions WHERE bot=?",
            [bot],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(error)?
        .unwrap_or((false, 0)))
}
pub fn enabled(db: &Connection, bot: i64) -> Result<bool, String> {
    grant(db, bot).map(|g| g.0)
}
pub fn any_enabled(db: &Connection) -> bool {
    usable() && db.query_row("SELECT EXISTS(SELECT 1 FROM bot_local_fixture_permissions p JOIN bots b ON p.bot=b.id WHERE p.enabled=1 AND b.archived=0 AND b.project IS NULL)",[],|r|r.get(0)).unwrap_or(false)
}
pub fn set_enabled(db: &Connection, bot: i64, on: bool) -> Result<(), String> {
    if !usable() || !eligible(db, bot)? {
        return Err("Local fixture is unavailable for this bot.".into());
    }
    vestra_core::immediate_write(db, |db| {
        db.execute("INSERT INTO bot_local_fixture_permissions(bot,enabled,revision) VALUES(?1,?2,1) ON CONFLICT(bot) DO UPDATE SET enabled=excluded.enabled,revision=bot_local_fixture_permissions.revision+1",params![bot,on]).map_err(error)?;
        db.execute("UPDATE bot_local_fixture_audit SET state='disabled',reason='permission_changed',decided_at=?1 WHERE bot=?2 AND state='waiting'",params![now(),bot]).map_err(error)?;
        Ok(())
    })?;
    let mut l = LIVE.lock().map_err(|_| "Fixture state unavailable.")?;
    if l.pending.as_ref().is_some_and(|p| p.review.bot == bot) {
        l.pending = None;
    }
    if let Some(r) = l.running.as_ref().filter(|r| r.review.bot == bot) {
        r.cancel.store(true, Ordering::SeqCst);
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub(crate) enum Kind {
    Check,
    Timeout,
    Patch,
}
impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Check => "fixture_check",
            Self::Timeout => "fixture_timeout",
            Self::Patch => "fixture_patch",
        }
    }
    fn mode(self) -> Option<&'static str> {
        match self {
            Self::Check => Some("check"),
            Self::Timeout => Some("timeout"),
            Self::Patch => None,
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
struct Identity {
    volume: u64,
    index: u64,
}
fn linked(m: &fs::Metadata) -> bool {
    if m.file_type().is_symlink() {
        return true;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if m.file_attributes() & 0x400 != 0 {
            return true;
        }
    }
    false
}
fn identity(f: &File, file: bool) -> Result<Identity, String> {
    let m = f.metadata().map_err(error)?;
    if linked(&m) || if file { !m.is_file() } else { !m.is_dir() } {
        return Err("Fixture target is not a regular local object.".into());
    }
    #[cfg(windows)]
    {
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::Storage::FileSystem::{
            BY_HANDLE_FILE_INFORMATION, GetFileInformationByHandle,
        };
        let mut i: BY_HANDLE_FILE_INFORMATION = unsafe { std::mem::zeroed() };
        if unsafe { GetFileInformationByHandle(f.as_raw_handle().cast(), &mut i) } == 0
            || (file && i.nNumberOfLinks != 1)
        {
            return Err("Fixture file identity unavailable.".into());
        }
        Ok(Identity {
            volume: i.dwVolumeSerialNumber as u64,
            index: ((i.nFileIndexHigh as u64) << 32) | i.nFileIndexLow as u64,
        })
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if file && m.nlink() != 1 {
            return Err("Fixture hardlink denied.".into());
        }
        Ok(Identity {
            volume: m.dev(),
            index: m.ino(),
        })
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = f;
        Err("Fixture file identity unavailable.".into())
    }
}
fn open_pinned(path: &Path, file: bool) -> Result<(File, Identity), String> {
    let m = fs::symlink_metadata(path).map_err(|_| "Fixture object unavailable.")?;
    if linked(&m)
        || if file { !m.is_file() } else { !m.is_dir() }
        || path.canonicalize().map_err(error)? != path
    {
        return Err("Fixture link or changed path denied.".into());
    }
    let mut opts = OpenOptions::new();
    opts.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        // Pin file/directory against replacement. Directory access permits
        // normal child creation but not deletion or rename of the directory.
        opts.share_mode(if file { 1 } else { 1 | 2 })
            .custom_flags(0x0020_0000 | if file { 0 } else { 0x0200_0000 });
    }
    let f = opts
        .open(path)
        .map_err(|_| "Fixture object could not be pinned.")?;
    let id = identity(&f, file)?;
    Ok((f, id))
}
fn absent(path: &Path) -> Result<(), String> {
    match fs::symlink_metadata(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        _ => Err("Fixture destination already exists; no overwrite.".into()),
    }
}
fn file_digest(mut f: &File, max: u64) -> Result<String, String> {
    if f.metadata().map_err(error)?.len() > max {
        return Err("Fixture object exceeds size limit.".into());
    }
    let mut hash = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    let mut nread = 0u64;
    loop {
        let n = f.read(&mut buf).map_err(error)?;
        if n == 0 {
            break;
        }
        nread += n as u64;
        if nread > max {
            return Err("Fixture object exceeds size limit.".into());
        }
        hash.update(&buf[..n]);
    }
    Ok(format!("{:x}", hash.finalize()))
}
fn inspect_self() -> Result<(PathBuf, Identity, String), String> {
    let raw = std::env::current_exe().map_err(error)?;
    if linked(&fs::symlink_metadata(&raw).map_err(error)?) {
        return Err("Linked fixture executable denied.".into());
    }
    let path = raw.canonicalize().map_err(error)?;
    let (f, id) = open_pinned(&path, true)?;
    let digest = file_digest(&f, 256 * 1024 * 1024)?;
    Ok((path, id, digest))
}
pub fn process_available() -> bool {
    supported() && SELF_PIN.get().and_then(Option::as_ref).is_some()
}
pub fn pin_self_at_start() {
    if supported() {
        let _ = SELF_PIN.set(inspect_self().ok());
    }
}
fn scratch() -> Result<(PathBuf, Identity), String> {
    let base = std::env::temp_dir()
        .canonicalize()
        .map_err(|_| "Fixture scratch is unavailable.")?;
    let dir = tempfile::Builder::new()
        .prefix(PREFIX)
        .tempdir_in(&base)
        .map_err(|_| "Fixture scratch is unavailable.")?;
    let root = dir.path().canonicalize().map_err(error)?;
    if root.parent() != Some(&base)
        || !root
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|s| s.starts_with(PREFIX))
    {
        return Err("Unexpected fixture scratch path.".into());
    }
    let (_, id) = open_pinned(&root, false)?;
    // Never recursively remove a path after foreign replacement. The scratch
    // is disposable and intentionally retained so actual output is inspectable.
    let _ = dir.keep();
    Ok((root, id))
}
fn scratch_ok(root: &Path, id: &Identity) -> Result<File, String> {
    let base = std::env::temp_dir().canonicalize().map_err(error)?;
    if root.parent() != Some(&base)
        || !root
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|s| s.starts_with(PREFIX))
    {
        return Err("Fixture root is not host scratch.".into());
    }
    let (f, current) = open_pinned(root, false)?;
    if &current != id {
        return Err("Fixture scratch identity changed.".into());
    }
    Ok(f)
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct Review {
    pub id: i64,
    pub bot: i64,
    pub kind: Kind,
    pub digest: String,
    pub scratch: PathBuf,
    workspace: String,
    session: String,
    revision: i64,
    stop: u64,
    root_identity: Identity,
    source_identity: Identity,
    source_sha: String,
    expected_sha: String,
    exe: Option<PathBuf>,
}
impl Review {
    pub fn preview(&self) -> String {
        let cwd = self.scratch.display();
        match self.kind.mode() {
            Some(mode) => format!(
                "Executable: {}\nArgv: [\"{}\", \"{}\"]\nCWD: {}\nExecutable SHA256: {}\nTimeout: {} seconds",
                self.exe
                    .as_ref()
                    .map(|p| p.display().to_string())
                    .unwrap_or_default(),
                FLAG,
                mode,
                cwd,
                self.source_sha,
                HARD_TIMEOUT.as_secs()
            ),
            None => format!(
                "CWD: {}\nSource: {}\nDestination: {} (new file only)\nSource SHA256: {}\nExpected output SHA256: {}\n{}\n",
                cwd, SOURCE, TARGET, self.source_sha, self.expected_sha, DIFF
            ),
        }
    }
}
struct Pending {
    review: Review,
    deadline: Instant,
}
struct Running {
    review: Review,
    cancel: Arc<AtomicBool>,
    result: Arc<Mutex<Option<Outcome>>>,
}
struct Live {
    pending: Option<Pending>,
    running: Option<Running>,
}
#[derive(Clone, Debug)]
struct Outcome {
    state: &'static str,
    reason: &'static str,
    exit: Option<i32>,
    stdout: &'static str,
    stderr: &'static str,
    output_sha: String,
}
impl Outcome {
    fn new(state: &'static str, reason: &'static str) -> Self {
        Self {
            state,
            reason,
            exit: None,
            stdout: "",
            stderr: "",
            output_sha: String::new(),
        }
    }
}
fn audit(db: &Connection, id: i64, from: &str, out: &Outcome) -> Result<bool, String> {
    Ok(db.execute("UPDATE bot_local_fixture_audit SET state=?1,reason=?2,decided_at=?3,exit_code=?4,stdout_summary=?5,stderr_summary=?6,output_sha=?7,decision=CASE WHEN ?1='rejected' THEN 'reject' ELSE decision END WHERE id=?8 AND state=?9",params![out.state,out.reason,now(),out.exit,out.stdout,out.stderr,out.output_sha,id,from]).map_err(error)?==1)
}
fn stop(review: &Review, cancel: &AtomicBool) -> bool {
    cancel.load(Ordering::SeqCst) || control::stop_epoch() != review.stop
}
fn expired(p: &Pending, db: &Connection) -> Result<Option<Outcome>, String> {
    if control::stop_epoch() != p.review.stop {
        return Ok(Some(Outcome::new("stopped", "physical_stop")));
    }
    if Instant::now() >= p.deadline {
        return Ok(Some(Outcome::new("expired", "review_timeout")));
    }
    if grant(db, p.review.bot)? != (true, p.review.revision) {
        return Ok(Some(Outcome::new("disabled", "permission_changed")));
    }
    Ok(None)
}
pub fn recover(db: &Connection, root: &Path) -> Result<(), String> {
    if !usable() {
        return Ok(());
    }
    let w = workspace(root)?;
    let sid = session(db)?;
    db.execute("UPDATE bot_local_fixture_audit SET state='interrupted',reason='different_session_or_workspace',decided_at=?1 WHERE state IN('waiting','claimed') AND (workspace<>?2 OR session<>?3)",params![now(),w,sid]).map_err(error)?;
    let l = LIVE.lock().map_err(|_| "Fixture state unavailable.")?;
    let p = l
        .pending
        .as_ref()
        .filter(|p| p.review.workspace == w)
        .map(|p| p.review.id)
        .unwrap_or(0);
    let r = l
        .running
        .as_ref()
        .filter(|p| p.review.workspace == w)
        .map(|p| p.review.id)
        .unwrap_or(0);
    db.execute("UPDATE bot_local_fixture_audit SET state='interrupted',reason='missing_live_payload',decided_at=?1 WHERE workspace=?2 AND session=?3 AND ((state='waiting' AND id<>?4) OR (state='claimed' AND id<>?5))",params![now(),w,sid,p,r]).map_err(error)?;
    Ok(())
}
pub fn has_live() -> bool {
    LIVE.lock()
        .ok()
        .is_some_and(|l| l.pending.is_some() || l.running.is_some())
}
pub fn active_for(root: &Path) -> bool {
    let Ok(w) = workspace(root) else {
        return false;
    };
    LIVE.lock().ok().is_some_and(|l| {
        l.pending.as_ref().is_some_and(|p| p.review.workspace == w)
            || l.running.as_ref().is_some_and(|p| p.review.workspace == w)
    })
}
pub fn review(root: &Path) -> Option<Review> {
    let pending = LIVE.lock().ok()?.pending.as_ref()?.review.clone();
    (workspace(root).ok().as_deref() == Some(pending.workspace.as_str())).then_some(pending)
}
pub fn running(root: &Path) -> Option<Review> {
    let active = LIVE.lock().ok()?.running.as_ref()?.review.clone();
    (workspace(root).ok().as_deref() == Some(active.workspace.as_str())).then_some(active)
}
pub fn propose(db: &Connection, root: &Path, bot: i64, kind: Kind) -> Result<Review, String> {
    if !usable() {
        return Err("Local fixture unavailable.".into());
    }
    recover(db, root)?;
    let (on, rev) = grant(db, bot)?;
    if !on {
        return Err("Enable local fixture first.".into());
    }
    // A production command is only the installed Windows app binary's own
    // static fixture worker; never substitute an arbitrary executable or shell.
    if kind.mode().is_some() && (!supported() || SELF_PIN.get().and_then(Option::as_ref).is_none())
    {
        return Err("Verified fixture process backend unavailable.".into());
    }
    let mut l = LIVE.lock().map_err(|_| "Fixture state unavailable.")?;
    if l.pending.is_some() || l.running.is_some() {
        return Err("Another local fixture review is active.".into());
    }
    let (dir, rid) = scratch()?;
    let (source_identity, source_sha, exe) = if kind == Kind::Patch {
        let pin = scratch_ok(&dir, &rid)?;
        let p = dir.join(SOURCE);
        let mut f = OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&p)
            .map_err(error)?;
        f.write_all(BEFORE)
            .and_then(|_| f.sync_all())
            .map_err(error)?;
        let id = identity(&f, true)?;
        drop(f);
        drop(pin);
        (id, sha(BEFORE), None)
    } else {
        let (p, id, hash) = inspect_self()?;
        if SELF_PIN.get().and_then(Option::as_ref) != Some(&(p.clone(), id.clone(), hash.clone())) {
            return Err("Installed fixture executable no longer matches startup identity.".into());
        }
        (id, hash, Some(p))
    };
    let mut r = Review {
        id: 0,
        bot,
        kind,
        digest: String::new(),
        scratch: dir,
        workspace: workspace(root)?,
        session: session(db)?.into(),
        revision: rev,
        stop: control::stop_epoch(),
        root_identity: rid,
        source_identity,
        source_sha,
        expected_sha: if kind == Kind::Patch {
            sha(AFTER)
        } else {
            String::new()
        },
        exe,
    };
    // Pin the actual durable receipt ID in the exact review digest.
    vestra_core::immediate_write(db, |db| {
        if grant(db, bot)? != (true, rev) || control::stop_epoch() != r.stop {
            return Err("Fixture permission changed.".into());
        }
        db.execute("INSERT INTO bot_local_fixture_audit(bot,workspace,session,kind,digest,source_sha,revision,stop_epoch,proposed_at,state,reason) VALUES(?1,?2,?3,?4,'',?5,?6,?7,?8,'waiting','fresh_review')",params![bot,r.workspace,r.session,kind.label(),r.source_sha,rev,i64::try_from(r.stop).map_err(error)?,now()]).map_err(error)?;
        r.id = db.last_insert_rowid();
        r.digest = sha(serde_json::to_vec(&r).map_err(error)?);
        db.execute(
            "UPDATE bot_local_fixture_audit SET digest=?1 WHERE id=?2",
            params![r.digest, r.id],
        )
        .map_err(error)?;
        Ok(())
    })?;
    l.pending = Some(Pending {
        review: r.clone(),
        deadline: Instant::now() + TTL,
    });
    Ok(r)
}
pub fn decide(db: &Connection, root: &Path, r: &Review, yes: bool) -> Result<(), String> {
    let w = workspace(root)?;
    let mut l = LIVE.lock().map_err(|_| "Fixture state unavailable.")?;
    let p = l
        .pending
        .as_ref()
        .filter(|p| {
            p.review == *r && r.workspace == w && session(db).ok() == Some(r.session.as_str())
        })
        .ok_or("Exact live fixture review unavailable.")?;
    if let Some(out) = expired(p, db)? {
        audit(db, r.id, "waiting", &out)?;
        l.pending = None;
        return Err("Review is no longer valid.".into());
    }
    if !yes {
        if !audit(
            db,
            r.id,
            "waiting",
            &Outcome::new("rejected", "physical_reject"),
        )? {
            return Err("Review already consumed.".into());
        }
        l.pending = None;
        return Ok(());
    }
    // Before claim, require the durable original permission and exact review.
    let claimed = vestra_core::immediate_write(db, |db| {
        if grant(db, r.bot)? != (true, r.revision) || control::stop_epoch() != r.stop {
            return Ok(false);
        }
        Ok(db.execute("UPDATE bot_local_fixture_audit SET state='claimed',reason='physical_accept',decided_at=?1,accepted_at=?1,decision='accept' WHERE id=?2 AND digest=?3 AND workspace=?4 AND session=?5 AND state='waiting'",params![now(),r.id,r.digest,r.workspace,r.session]).map_err(error)?==1)
    })?;
    if !claimed {
        return Err("Review already consumed or revoked.".into());
    }
    l.pending = None;
    let cancel = Arc::new(AtomicBool::new(false));
    let result = Arc::new(Mutex::new(None));
    let (c, out, copy) = (cancel.clone(), result.clone(), r.clone());
    l.running = Some(Running {
        review: r.clone(),
        cancel,
        result,
    });
    if std::thread::Builder::new()
        .name("vestra-fixture".into())
        .spawn(move || {
            let outcome =
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| perform(&copy, &c)))
                    .unwrap_or_else(|_| Outcome::new("uncertain", "fixture_worker_interrupted"));
            if let Ok(mut slot) = out.lock() {
                *slot = Some(outcome);
            }
        })
        .is_err()
    {
        let _ = audit(
            db,
            r.id,
            "claimed",
            &Outcome::new("failed", "worker_unavailable"),
        );
        l.running = None;
        return Err("Fixture worker unavailable.".into());
    }
    Ok(())
}
/// Cheap read-only wake check; do not reload the workspace every frame while
/// a review is waiting or a worker is still in flight.
pub fn due(db: &Connection, root: &Path) -> Result<bool, String> {
    let w = workspace(root)?;
    let l = LIVE.lock().map_err(|_| "Fixture state unavailable.")?;
    if let Some(p) = l.pending.as_ref() {
        if p.review.workspace != w || expired(p, db)?.is_some() {
            return Ok(true);
        }
    }
    if let Some(r) = l.running.as_ref() {
        if r.result
            .lock()
            .map_err(|_| "Fixture result unavailable.")?
            .is_some()
        {
            return Ok(true);
        }
        if !r.cancel.load(Ordering::SeqCst)
            && (r.review.workspace != w || grant(db, r.review.bot)? != (true, r.review.revision))
        {
            return Ok(true);
        }
    }
    Ok(false)
}
/// Called by UI poll. No replay: only actual live worker outcome can finish.
pub fn poll(db: &Connection, root: &Path) -> Result<bool, String> {
    let w = workspace(root)?;
    let mut l = LIVE.lock().map_err(|_| "Fixture state unavailable.")?;
    let mut changed = false;
    if l.pending.as_ref().is_some_and(|p| p.review.workspace != w) {
        l.pending = None;
        changed = true;
    }
    if let Some(p) = l.pending.as_ref().filter(|p| p.review.workspace == w) {
        if let Some(out) = expired(p, db)? {
            audit(db, p.review.id, "waiting", &out)?;
            l.pending = None;
            changed = true;
        }
    }
    if let Some(r) = l.running.as_ref() {
        if r.review.workspace != w || grant(db, r.review.bot)? != (true, r.review.revision) {
            r.cancel.store(true, Ordering::SeqCst);
        }
        let result = r
            .result
            .lock()
            .map_err(|_| "Fixture result unavailable.")?
            .clone();
        if let Some(out) = result {
            if r.review.workspace == w {
                // A completed result is actual receipt only, not a model claim.
                audit(db, r.review.id, "claimed", &out)?;
            }
            l.running = None;
            changed = true;
        }
    }
    Ok(changed)
}
fn perform(r: &Review, cancel: &AtomicBool) -> Outcome {
    if stop(r, cancel) {
        return Outcome::new("stopped", "stop_before_effect");
    }
    let Ok(_root_pin) = scratch_ok(&r.scratch, &r.root_identity) else {
        return Outcome::new("stale", "scratch_identity_changed");
    };
    match r.kind {
        Kind::Patch => patch(r, cancel),
        _ => command(r, cancel),
    }
}
fn patch(r: &Review, cancel: &AtomicBool) -> Outcome {
    let p = r.scratch.join(SOURCE);
    let target = r.scratch.join(TARGET);
    let Ok((f, id)) = open_pinned(&p, true) else {
        return Outcome::new("stale", "source_identity_changed");
    };
    if id != r.source_identity
        || file_digest(&f, BEFORE.len() as u64).ok().as_deref() != Some(r.source_sha.as_str())
        || r.source_sha != sha(BEFORE)
        || r.expected_sha != sha(AFTER)
    {
        return Outcome::new("stale", "source_digest_changed");
    }
    if absent(&target).is_err() {
        return Outcome::new("stale", "destination_occupied");
    }
    if stop(r, cancel) {
        return Outcome::new("stopped", "stop_before_effect");
    }
    let Ok(mut tmp) = tempfile::NamedTempFile::new_in(&r.scratch) else {
        return Outcome::new("failed", "temporary_file_failed");
    };
    if tmp
        .write_all(AFTER)
        .and_then(|_| tmp.as_file().sync_all())
        .is_err()
    {
        return Outcome::new("failed", "temporary_write_failed");
    }
    if stop(r, cancel) {
        return Outcome::new("stopped", "stop_before_publish");
    }
    if tmp.persist_noclobber(&target).is_err() {
        return Outcome::new("failed", "no_clobber_publish_failed");
    }
    let verified =
        open_pinned(&target, true).and_then(|(f, _)| file_digest(&f, AFTER.len() as u64));
    if verified.ok().as_deref() != Some(sha(AFTER).as_str()) {
        return Outcome::new("uncertain", "published_output_unverified");
    }
    let mut out = Outcome::new("completed", "exact_fixture_copy_written");
    out.output_sha = sha(AFTER);
    out
}
#[cfg(not(windows))]
fn command(_: &Review, _: &AtomicBool) -> Outcome {
    Outcome::new("denied", "process_backend_unavailable")
}
#[cfg(windows)]
fn command(r: &Review, cancel: &AtomicBool) -> Outcome {
    use std::os::windows::{io::AsRawHandle, process::CommandExt};
    use std::process::{Child, Command, ExitStatus, Stdio};
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        JOBOBJECT_BASIC_ACCOUNTING_INFORMATION, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
        JobObjectBasicAccountingInformation, JobObjectExtendedLimitInformation,
        QueryInformationJobObject, SetInformationJobObject, TerminateJobObject,
    };
    struct Job(HANDLE);
    impl Drop for Job {
        fn drop(&mut self) {
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }
    fn wait_bounded(child: &mut Child) -> Option<ExitStatus> {
        let until = Instant::now() + Duration::from_secs(2);
        loop {
            match child.try_wait() {
                Ok(Some(s)) => return Some(s),
                Err(_) => return None,
                _ => {}
            }
            if Instant::now() >= until {
                return None;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }
    fn empty(job: &Job) -> bool {
        let until = Instant::now() + Duration::from_millis(400);
        loop {
            let mut info = JOBOBJECT_BASIC_ACCOUNTING_INFORMATION::default();
            if unsafe {
                QueryInformationJobObject(
                    Some(job.0),
                    JobObjectBasicAccountingInformation,
                    std::ptr::from_mut(&mut info).cast(),
                    std::mem::size_of_val(&info) as u32,
                    None,
                )
            }
            .is_err()
            {
                return false;
            }
            if info.ActiveProcesses == 0 {
                return true;
            }
            if Instant::now() >= until {
                return false;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }
    if !supported() || cfg!(test) {
        return Outcome::new("denied", "process_backend_unavailable");
    }
    let Some(exe) = r.exe.as_ref() else {
        return Outcome::new("denied", "executable_unavailable");
    };
    let Some(mode) = r.kind.mode() else {
        return Outcome::new("denied", "command_not_allowlisted");
    };
    if std::env::current_exe()
        .ok()
        .and_then(|p| p.canonicalize().ok())
        .as_ref()
        != Some(exe)
    {
        return Outcome::new("stale", "executable_path_changed");
    }
    let Ok((pin, id)) = open_pinned(exe, true) else {
        return Outcome::new("stale", "executable_identity_changed");
    };
    if id != r.source_identity
        || SELF_PIN.get().and_then(Option::as_ref)
            != Some(&(exe.clone(), id.clone(), r.source_sha.clone()))
        || file_digest(&pin, 256 * 1024 * 1024).ok().as_deref() != Some(r.source_sha.as_str())
    {
        return Outcome::new("stale", "executable_digest_changed");
    }
    let Ok(raw) = (unsafe { CreateJobObjectW(None, None) }) else {
        return Outcome::new("denied", "job_unavailable");
    };
    let job = Job(raw);
    let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
    limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
    if unsafe {
        SetInformationJobObject(
            job.0,
            JobObjectExtendedLimitInformation,
            std::ptr::from_ref(&limits).cast(),
            std::mem::size_of_val(&limits) as u32,
        )
    }
    .is_err()
    {
        return Outcome::new("denied", "job_limits_unavailable");
    }
    if stop(r, cancel) {
        return Outcome::new("stopped", "stop_before_spawn");
    }
    let Ok(mut child) = Command::new(exe)
        .args([FLAG, mode])
        .current_dir(&r.scratch)
        .env_clear()
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .creation_flags(0x0800_0000)
        .spawn()
    else {
        return Outcome::new("failed", "spawn_failed");
    };
    // The static child blocks on exactly one byte before any work. A Job must
    // be assigned before releasing it. No breakaway flag; no child spawn code.
    if unsafe { AssignProcessToJobObject(job.0, HANDLE(child.as_raw_handle().cast())) }.is_err() {
        drop(child.stdin.take());
        let _ = child.kill();
        return if wait_bounded(&mut child).is_some() {
            Outcome::new("denied", "job_assignment_failed")
        } else {
            Outcome::new("uncertain", "unreleased_worker_exit_unverified")
        };
    }
    if stop(r, cancel)
        || !child
            .stdin
            .take()
            .is_some_and(|mut i| i.write_all(b"G").is_ok())
    {
        let killed = unsafe { TerminateJobObject(job.0, 1) }.is_ok();
        if !killed {
            let _ = child.kill();
        }
        let status = wait_bounded(&mut child);
        return if killed && status.is_some() && empty(&job) {
            Outcome::new(
                if stop(r, cancel) { "stopped" } else { "failed" },
                "worker_not_released",
            )
        } else {
            Outcome::new("uncertain", "unreleased_worker_exit_unverified")
        };
    }
    let deadline = Instant::now() + HARD_TIMEOUT;
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) => {}
            Err(_) => {
                let _ = unsafe { TerminateJobObject(job.0, 1) };
                let _ = child.kill();
                let _ = wait_bounded(&mut child);
                return Outcome::new("uncertain", "wait_failed");
            }
        }
        let stopped = stop(r, cancel);
        if stopped || Instant::now() >= deadline {
            let killed = unsafe { TerminateJobObject(job.0, 1) }.is_ok();
            if !killed {
                let _ = child.kill();
            }
            let status = wait_bounded(&mut child);
            let mut out = if killed && status.is_some() && empty(&job) {
                Outcome::new(
                    if stopped { "stopped" } else { "timeout" },
                    if stopped {
                        "job_stopped"
                    } else {
                        "hard_timeout_job_terminated"
                    },
                )
            } else {
                Outcome::new("uncertain", "job_termination_unverified")
            };
            out.exit = status.and_then(|s| s.code());
            return out;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    if !empty(&job) {
        let _ = unsafe { TerminateJobObject(job.0, 1) };
        return Outcome::new("uncertain", "job_empty_unverified");
    }
    let Ok(output) = child.wait_with_output() else {
        return Outcome::new("uncertain", "worker_output_unavailable");
    };
    let mut out = if output.status.success()
        && mode == "check"
        && output.stdout == b"fixture check passed\r\n"
        && output.stderr.is_empty()
    {
        Outcome::new("completed", "fixture_check_passed")
    } else if output.status.success()
        && mode == "check"
        && output.stdout == b"fixture check passed\n"
        && output.stderr.is_empty()
    {
        Outcome::new("completed", "fixture_check_passed")
    } else {
        Outcome::new("failed", "unexpected_worker_result")
    };
    out.exit = output.status.code();
    if out.state == "completed" {
        out.stdout = "fixture check passed";
    } else if !output.stdout.is_empty() {
        out.stdout = "unexpected output withheld";
    }
    if !output.stderr.is_empty() {
        out.stderr = "unexpected error output withheld";
    }
    out
}
/// CLI entry does nothing to files, network, credentials or processes. It
/// accepts only the two exact static modes and one fixed handshake byte.
pub fn worker_requested() -> bool {
    std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new(FLAG))
}
pub fn worker() -> i32 {
    if !supported() {
        return 2;
    }
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args.len() != 2 || args[0] != FLAG || !matches!(args[1].to_str(), Some("check" | "timeout"))
    {
        return 2;
    }
    let mut byte = [0u8; 1];
    if std::io::stdin().read_exact(&mut byte).is_err() || byte != [b'G'] {
        return 3;
    }
    match args[1].to_str() {
        Some("check") => {
            println!("fixture check passed");
            0
        }
        Some("timeout") => {
            std::thread::sleep(Duration::from_secs(8));
            0
        }
        _ => 2,
    }
}
pub struct Audit {
    pub kind: String,
    pub at: i64,
    pub state: String,
    pub reason: String,
    pub exit: Option<i32>,
    pub stdout: String,
    pub stderr: String,
}
pub fn recent(db: &Connection, bot: i64) -> Result<Vec<Audit>, String> {
    db.prepare("SELECT kind,proposed_at,state,reason,exit_code,stdout_summary,stderr_summary FROM bot_local_fixture_audit WHERE bot=? ORDER BY id DESC LIMIT 8").map_err(error)?.query_map([bot],|r|Ok(Audit{kind:r.get(0)?,at:r.get(1)?,state:r.get(2)?,reason:r.get(3)?,exit:r.get(4)?,stdout:r.get(5)?,stderr:r.get(6)?})).map_err(error)?.collect::<rusqlite::Result<_>>().map_err(error)
}

#[cfg(all(test, not(feature = "store")))]
mod tests {
    use super::*;
    fn fixture() -> (tempfile::TempDir, Connection) {
        let root = tempfile::tempdir().unwrap();
        let db = Connection::open(root.path().join("fixture.sqlite")).unwrap();
        db.execute_batch("CREATE TABLE bots(id INTEGER PRIMARY KEY,archived INTEGER NOT NULL,project INTEGER); INSERT INTO bots VALUES(0,0,NULL),(1,0,NULL),(2,0,99),(3,1,NULL);").unwrap();
        migrate(&db).unwrap();
        (root, db)
    }

    fn state(db: &Connection, id: i64) -> String {
        db.query_row(
            "SELECT state FROM bot_local_fixture_audit WHERE id=?",
            [id],
            |r| r.get(0),
        )
        .unwrap()
    }
    fn await_result(db: &Connection, root: &Path, r: &Review) -> String {
        let until = Instant::now() + Duration::from_secs(5);
        while state(db, r.id) == "claimed" && Instant::now() < until {
            poll(db, root).unwrap();
            std::thread::sleep(Duration::from_millis(20));
        }
        state(db, r.id)
    }
    fn check_source(r: &Review, body: &[u8]) {
        assert_eq!(fs::read(r.scratch.join(SOURCE)).unwrap(), body);
    }
    fn no_target(r: &Review) {
        assert!(!r.scratch.join(TARGET).exists());
    }
    #[test]
    fn patch_fixture_exact_claim_reject_stale_no_clobber_stop_restart_and_duplicate() {
        let _control = control::CONTROL_TEST_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let (root, connection) = fixture();
        let db = &connection;
        let other = 1;
        assert!(set_enabled(db, 2, true).is_err());
        assert!(set_enabled(db, 3, true).is_err());
        assert!(!enabled(db, 0).unwrap());
        assert!(propose(db, root.path(), 0, Kind::Patch).is_err());
        set_enabled(db, 0, true).unwrap();
        assert!(!enabled(db, other).unwrap());
        assert!(propose(db, root.path(), other, Kind::Patch).is_err());

        let rejected = propose(db, root.path(), 0, Kind::Patch).unwrap();
        assert!(rejected.preview().contains(DIFF));
        check_source(&rejected, BEFORE);
        no_target(&rejected);
        decide(db, root.path(), &rejected, false).unwrap();
        assert_eq!(state(db, rejected.id), "rejected");
        assert!(decide(db, root.path(), &rejected, true).is_err());
        check_source(&rejected, BEFORE);
        no_target(&rejected);

        let stale = propose(db, root.path(), 0, Kind::Patch).unwrap();
        fs::write(stale.scratch.join(SOURCE), b"changed\n").unwrap();
        decide(db, root.path(), &stale, true).unwrap();
        assert_eq!(await_result(db, root.path(), &stale), "stale");
        check_source(&stale, b"changed\n");
        no_target(&stale);

        let occupied = propose(db, root.path(), 0, Kind::Patch).unwrap();
        fs::write(occupied.scratch.join(TARGET), b"preexisting").unwrap();
        decide(db, root.path(), &occupied, true).unwrap();
        assert_eq!(await_result(db, root.path(), &occupied), "stale");
        assert_eq!(
            fs::read(occupied.scratch.join(TARGET)).unwrap(),
            b"preexisting"
        );
        check_source(&occupied, BEFORE);

        let stopped = propose(db, root.path(), 0, Kind::Patch).unwrap();
        control::stop_now();
        poll(db, root.path()).unwrap();
        assert_eq!(state(db, stopped.id), "stopped");
        assert!(decide(db, root.path(), &stopped, true).is_err());
        no_target(&stopped);

        let expired_review = propose(db, root.path(), 0, Kind::Patch).unwrap();
        assert!(!due(db, root.path()).unwrap());
        LIVE.lock().unwrap().pending.as_mut().unwrap().deadline = Instant::now();
        assert!(due(db, root.path()).unwrap());
        poll(db, root.path()).unwrap();
        assert_eq!(state(db, expired_review.id), "expired");
        no_target(&expired_review);
        assert!(decide(db, root.path(), &expired_review, true).is_err());
        let revoked = propose(db, root.path(), 0, Kind::Patch).unwrap();
        set_enabled(db, 0, false).unwrap();
        set_enabled(db, 0, true).unwrap();
        assert_eq!(state(db, revoked.id), "disabled");
        assert!(decide(db, root.path(), &revoked, true).is_err());
        no_target(&revoked);

        let restart = propose(db, root.path(), 0, Kind::Patch).unwrap();
        // Simulate lost in-memory card/claim, not a literal end-to-end restart.
        LIVE.lock().unwrap().pending = None;
        recover(db, root.path()).unwrap();
        assert_eq!(state(db, restart.id), "interrupted");
        assert!(decide(db, root.path(), &restart, true).is_err());
        no_target(&restart);

        let wrong = propose(db, root.path(), 0, Kind::Patch).unwrap();
        let fork = tempfile::tempdir().unwrap();
        assert!(decide(db, fork.path(), &wrong, true).is_err());
        assert_eq!(state(db, wrong.id), "waiting");
        let mut forged = wrong.clone();
        forged.digest = sha("forged");
        assert!(decide(db, root.path(), &forged, true).is_err());
        no_target(&wrong);
        decide(db, root.path(), &wrong, false).unwrap();

        let good = propose(db, root.path(), 0, Kind::Patch).unwrap();
        decide(db, root.path(), &good, true).unwrap();
        assert!(decide(db, root.path(), &good, true).is_err());
        assert_eq!(await_result(db, root.path(), &good), "completed");
        check_source(&good, BEFORE);
        assert_eq!(fs::read(good.scratch.join(TARGET)).unwrap(), AFTER);
        let receipt:(String,String,String,i64)=db.query_row("SELECT decision,source_sha,output_sha,accepted_at FROM bot_local_fixture_audit WHERE id=?",[good.id],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?))).unwrap();
        assert_eq!(receipt.0, "accept");
        assert_eq!(receipt.1, sha(BEFORE));
        assert_eq!(receipt.2, sha(AFTER));
        assert!(receipt.3 > 0);
        recover(db, root.path()).unwrap();
        assert_eq!(state(db, good.id), "completed");
        let raw:String=db.query_row("SELECT group_concat(kind||digest||reason||stdout_summary||stderr_summary,' ') FROM bot_local_fixture_audit",[],|r|r.get(0)).unwrap();
        assert!(!raw.contains(good.scratch.to_str().unwrap()));
        assert!(!raw.contains("status=old"));
        for r in [
            rejected,
            stale,
            occupied,
            stopped,
            expired_review,
            revoked,
            restart,
            wrong,
            good,
        ] {
            let _ = fs::remove_dir_all(r.scratch);
        }
    }

    #[cfg(unix)]
    #[test]
    fn replacement_symlink_and_hardlink_are_refused_without_reading_external_file() {
        let _control = control::CONTROL_TEST_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let (root, connection) = fixture();
        let db = &connection;
        set_enabled(db, 0, true).unwrap();
        let outside = tempfile::tempdir().unwrap();
        let foreign = outside.path().join("synthetic-other.txt");
        fs::write(&foreign, b"not approved").unwrap();
        for hard in [false, true] {
            let r = propose(db, root.path(), 0, Kind::Patch).unwrap();
            let source = r.scratch.join(SOURCE);
            fs::remove_file(&source).unwrap();
            if hard {
                fs::hard_link(&foreign, &source).unwrap();
            } else {
                std::os::unix::fs::symlink(&foreign, &source).unwrap();
            }
            decide(db, root.path(), &r, true).unwrap();
            assert_eq!(await_result(db, root.path(), &r), "stale");
            no_target(&r);
            assert_eq!(fs::read(&foreign).unwrap(), b"not approved");
            fs::remove_file(source).unwrap();
            fs::remove_dir_all(r.scratch).unwrap();
        }
    }
}

#[cfg(all(test, feature = "store"))]
#[test]
fn store_cannot_enable_or_propose_local_fixture_even_with_imported_grant() {
    let root = tempfile::tempdir().unwrap();
    let db = Connection::open(root.path().join("fixture-store.sqlite")).unwrap();
    db.execute_batch("CREATE TABLE bots(id INTEGER PRIMARY KEY,archived INTEGER NOT NULL,project INTEGER); INSERT INTO bots VALUES(0,0,NULL);").unwrap();
    migrate(&db).unwrap();
    db.execute(
        "INSERT INTO bot_local_fixture_permissions(bot,enabled,revision) VALUES(0,1,1)",
        [],
    )
    .unwrap();
    assert!(!supported());
    assert!(!enabled(&db, 0).unwrap());
    assert!(!any_enabled(&db));
    assert!(set_enabled(&db, 0, true).is_err());
    for kind in [Kind::Check, Kind::Timeout, Kind::Patch] {
        assert!(propose(&db, root.path(), 0, kind).is_err());
    }
    assert_eq!(worker(), 2);
    assert_eq!(
        db.query_row("SELECT COUNT(*) FROM bot_local_fixture_audit", [], |r| r
            .get::<_, i64>(0))
            .unwrap(),
        0
    );
}
