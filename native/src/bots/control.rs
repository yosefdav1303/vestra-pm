//! #311/#312: local host control review barrier. Only the app-owned synthetic
//! Windows fixture is connected; no general OS, browser, shell or model tool.
//! Targets are trusted host attestations, never model-provided claims.
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    path::Path,
    sync::{
        Mutex, OnceLock,
        atomic::{AtomicBool, AtomicI64, AtomicU64, AtomicUsize, Ordering},
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const TTL: Duration = Duration::from_secs(30);
const MAX_PENDING: usize = 16;
static SESSION: OnceLock<String> = OnceLock::new();
static STOP_EPOCH: AtomicU64 = AtomicU64::new(0);
static ACTIVE: AtomicUsize = AtomicUsize::new(0);
static FIXTURE_DECISION: Mutex<()> = Mutex::new(());
static FIXTURE_ENQUEUED: AtomicBool = AtomicBool::new(false);
struct FixtureEnqueued;
impl Drop for FixtureEnqueued {
    fn drop(&mut self) {
        FIXTURE_ENQUEUED.store(false, Ordering::SeqCst);
    }
}
static FIXTURE_BOT: AtomicI64 = AtomicI64::new(-1);
struct FixtureDecision;
impl Drop for FixtureDecision {
    fn drop(&mut self) {
        FIXTURE_BOT.store(-1, Ordering::SeqCst);
    }
}
/// Synthetic lab/Notch subscribe to this host-owned in-flight signal.
pub fn overlay_active() -> bool {
    ACTIVE.load(Ordering::SeqCst) > 0
}
struct Running;
impl Running {
    fn begin() -> Self {
        ACTIVE.fetch_add(1, Ordering::SeqCst);
        Self
    }
}
impl Drop for Running {
    fn drop(&mut self) {
        ACTIVE.fetch_sub(1, Ordering::SeqCst);
    }
}
static LIVE: Mutex<Vec<Pending>> = Mutex::new(Vec::new());

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}
fn digest(bytes: impl AsRef<[u8]>) -> String {
    format!("{:x}", Sha256::digest(bytes.as_ref()))
}
fn hex(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
}
fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs().min(i64::MAX as u64) as i64)
        .unwrap_or(0)
}
fn workspace(root: &Path) -> Result<String, String> {
    let path = root
        .canonicalize()
        .map_err(|_| "Control workspace is not available.")?;
    if !path.is_dir() {
        return Err("Control workspace is not available.".into());
    }
    Ok(digest(
        path.to_str()
            .ok_or("Control workspace identity is not available.")?
            .as_bytes(),
    ))
}
fn random(db: &Connection) -> Result<String, String> {
    db.query_row("SELECT lower(hex(randomblob(32)))", [], |r| r.get(0))
        .map_err(err)
}
fn session(db: &Connection) -> Result<&'static str, String> {
    if let Some(s) = SESSION.get() {
        return Ok(s);
    }
    let created = random(db)?;
    if !hex(&created) {
        return Err("Control session is unavailable.".into());
    }
    let _ = SESSION.set(created);
    SESSION
        .get()
        .map(String::as_str)
        .ok_or_else(|| "Control session is unavailable.".into())
}
pub fn supported() -> bool {
    cfg!(all(windows, not(feature = "store")))
}
fn gate_supported() -> bool {
    !cfg!(feature = "store") && (cfg!(windows) || cfg!(test))
}
fn live() -> Result<std::sync::MutexGuard<'static, Vec<Pending>>, String> {
    LIVE.lock()
        .map_err(|_| "Control safety state is unavailable.".into())
}
pub(super) fn migrate(db: &Connection) -> Result<(), String> {
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS bot_control_permissions(
        bot INTEGER PRIMARY KEY REFERENCES bots(id) ON DELETE CASCADE,
        enabled INTEGER NOT NULL CHECK(enabled IN (0,1)),
        revision INTEGER NOT NULL CHECK(revision>=0)
      );
      CREATE TABLE IF NOT EXISTS bot_control_audit(
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        bot INTEGER NOT NULL, chat INTEGER NOT NULL,
        workspace TEXT NOT NULL, session TEXT NOT NULL,
        action TEXT NOT NULL, target TEXT NOT NULL,
        digest TEXT NOT NULL, revision INTEGER NOT NULL, stop_epoch INTEGER NOT NULL,
        proposed_at INTEGER NOT NULL, expires_at INTEGER NOT NULL,
        state TEXT NOT NULL CHECK(state IN ('waiting','claimed','completed','rejected','denied',
          'disabled','stopped','expired','stale','interrupted','unavailable','failed','uncertain')),
        reason TEXT NOT NULL, decided_at INTEGER
      );
      CREATE INDEX IF NOT EXISTS bot_control_audit_bot ON bot_control_audit(bot,id);",
    )
    .map_err(err)
}
fn eligible(db: &Connection, bot: i64) -> Result<bool, String> {
    db.query_row(
        "SELECT EXISTS(SELECT 1 FROM bots WHERE id=? AND archived=0 AND project IS NULL)",
        [bot],
        |r| r.get(0),
    )
    .map_err(err)
}
fn permission(db: &Connection, bot: i64) -> Result<(bool, i64), String> {
    if !gate_supported() || !eligible(db, bot)? {
        return Ok((false, 0));
    }
    Ok(db
        .query_row(
            "SELECT enabled,revision FROM bot_control_permissions WHERE bot=?",
            [bot],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(err)?
        .unwrap_or((false, 0)))
}
pub fn enabled(db: &Connection, bot: i64) -> Result<bool, String> {
    permission(db, bot).map(|x| x.0)
}
pub fn any_enabled(db: &Connection) -> bool {
    gate_supported()
        && db
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM bot_control_permissions p
        JOIN bots b ON b.id=p.bot WHERE p.enabled=1 AND b.archived=0 AND b.project IS NULL)",
                [],
                |r| r.get::<_, bool>(0),
            )
            .unwrap_or(false)
}
pub fn set_enabled(db: &Connection, bot: i64, on: bool) -> Result<(), String> {
    if !gate_supported() || !eligible(db, bot)? {
        return Err("Computer control is unavailable for this bot.".into());
    }
    let tx = db.unchecked_transaction().map_err(err)?;
    tx.execute("INSERT INTO bot_control_permissions(bot,enabled,revision) VALUES(?1,?2,1)
      ON CONFLICT(bot) DO UPDATE SET enabled=excluded.enabled,revision=bot_control_permissions.revision+1",
      params![bot,on]).map_err(err)?;
    // Permission revision invalidates every old card, including off -> on.
    tx.execute(
        "UPDATE bot_control_audit SET state='disabled',reason='permission_changed',decided_at=?1
       WHERE bot=?2 AND state='waiting'",
        params![now(), bot],
    )
    .map_err(err)?;
    tx.commit().map_err(err)?;
    if !on
        && (FIXTURE_BOT.load(Ordering::SeqCst) == bot
            || crate::control_fixture::is_owner(bot)
            || crate::control_browser_lab::is_owner(bot))
    {
        stop_now();
    }
    Ok(())
}

/// Immediately fences every pending or running action in this process. No UI/DB
/// wait is involved. A completed external action can never be undone by Stop.
pub fn stop_now() {
    let _ = STOP_EPOCH.fetch_update(Ordering::SeqCst, Ordering::SeqCst, |n| {
        Some(n.saturating_add(1))
    });
    crate::control_fixture::request_stop();
    crate::control_browser_lab::request_stop();
}
pub(crate) fn stop_epoch() -> u64 {
    STOP_EPOCH.load(Ordering::SeqCst)
}

#[derive(Clone, PartialEq, Eq, Serialize)]
pub(crate) struct Origin {
    pub bot: i64,
    pub chat: i64,
    pub route: String,
}
#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
pub(crate) enum BrowserOp {
    Launch,
    Navigate,
    Read,
    Fill,
    Click,
}
impl BrowserOp {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Launch => "browser_open",
            Self::Navigate => "browser_navigate",
            Self::Read => "browser_read",
            Self::Fill => "browser_fill",
            Self::Click => "browser_click",
        }
    }
    fn preview(self) -> &'static str {
        match self {
            Self::Launch => "Open synthetic browser (dedicated local fixture)",
            Self::Navigate => "Navigate to fixed synthetic fixture page",
            Self::Read => "Verify fixed synthetic browser label",
            Self::Fill => "Fill exactly: QA synthetic browser text",
            Self::Click => "Click fixed synthetic browser counter",
        }
    }
    fn target(self) -> TargetKind {
        match self {
            Self::Launch => TargetKind::App,
            Self::Fill | Self::Click => TargetKind::Field,
            _ => TargetKind::Window,
        }
    }
}
#[derive(Clone, PartialEq, Eq, Serialize)]
pub(crate) enum Action {
    OpenApp(String),
    Click { i: i32, j: i32 },
    Type(String),
    Screenshot,
    BrowserLab(BrowserOp),
}
impl Action {
    fn kind(&self) -> &'static str {
        match self {
            Self::OpenApp(_) => "open_app",
            Self::Click { .. } => "click",
            Self::Type(_) => "type",
            Self::Screenshot => "screenshot",
            Self::BrowserLab(op) => op.name(),
        }
    }
    fn preview(&self) -> String {
        match self {
            Self::OpenApp(name) => format!("Open app: {name}"),
            Self::Click { i, j } => format!("Click at ({i}, {j})"),
            Self::Type(text) => format!("Type exactly: {text}"),
            Self::Screenshot => "Take screenshot (local only)".into(),
            Self::BrowserLab(op) => op.preview().into(),
        }
    }
    fn valid(&self) -> bool {
        match self {
            Self::Click { i, j } => *i >= 0 && *j >= 0 && *i <= 32767 && *j <= 32767,
            Self::Screenshot | Self::BrowserLab(_) => true,
            Self::OpenApp(name) => {
                plain(name, 80) && !secret(name) && !name.contains(['/', '\\', ':', ';', '|', '&'])
            }
            Self::Type(words) => plain(words, 240) && !secret(words),
        }
    }
}
fn plain(s: &str, limit: usize) -> bool {
    !s.trim().is_empty()&&s.chars().count()<=limit&&!s.chars().any(|c|c.is_control()||
        matches!(c,'\u{200b}'..='\u{200f}'|'\u{202a}'..='\u{202e}'|'\u{2060}'..='\u{2069}'|'\u{feff}'))
}
fn secret(s: &str) -> bool {
    let p = s.to_lowercase();
    let digits = s.chars().filter(char::is_ascii_digit).count();
    let code = s
        .chars()
        .all(|c| c.is_ascii_digit() || c == ' ' || c == '-')
        && digits >= 4;
    code || digits >= 13
        || [
            "password",
            "passcode",
            "otp",
            "one-time",
            "credential",
            "secret",
            "token",
            "api key",
            "api_key",
            "credit card",
            "cvv",
            "payment",
            "transfer funds",
            "uac",
            "administrator",
            "credential manager",
        ]
        .iter()
        .any(|word| p.contains(word))
}
#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
pub(crate) enum Risk {
    Safe,
    Unknown,
    Password,
    Otp,
    Payment,
    Uac,
    CredentialStore,
    Login,
    SensitiveScreen,
    UntrustedPrompt,
    TerminalPrompt,
    SystemSettings,
    RemoteSession,
    ExternalSubmit,
}
impl Risk {
    fn denial(self) -> &'static str {
        match self {
            Self::Safe => "invalid_target_attestation",
            Self::Unknown => "unknown_target",
            Self::Password => "password_field",
            Self::Otp => "otp_field",
            Self::Payment => "payment_surface",
            Self::Uac => "uac_or_elevated",
            Self::CredentialStore => "credential_store",
            Self::Login => "login_surface",
            Self::SensitiveScreen => "sensitive_screen",
            Self::UntrustedPrompt => "untrusted_prompt",
            Self::TerminalPrompt => "terminal_or_command_prompt",
            Self::SystemSettings => "system_settings",
            Self::RemoteSession => "remote_session",
            Self::ExternalSubmit => "external_submit",
        }
    }
}
#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
pub(crate) enum TargetKind {
    App,
    Window,
    Field,
}
impl TargetKind {
    fn label(self) -> &'static str {
        match self {
            Self::App => "app",
            Self::Window => "window",
            Self::Field => "field",
        }
    }
}
/// Fields private: an LLM or browser page cannot construct a "safe" proof.
/// Only a trusted host adapter may create this, after inspecting a real target.
/// Only the #312 fixed synthetic-lab adapter and test fixtures create proofs.
#[derive(Clone, PartialEq, Eq, Serialize)]
pub(crate) struct AttestedTarget {
    kind: TargetKind,
    identity: String,
    display: String,
    risk: Risk,
}
impl AttestedTarget {
    fn compatible(&self, action: &Action) -> bool {
        match action {
            Action::OpenApp(_) => self.kind == TargetKind::App,
            Action::Type(_) => self.kind == TargetKind::Field,
            Action::Click { .. } => matches!(self.kind, TargetKind::Window | TargetKind::Field),
            Action::Screenshot => self.kind == TargetKind::Window,
            Action::BrowserLab(op) => self.kind == op.target(),
        }
    }
    fn permitted(&self) -> bool {
        self.risk == Risk::Safe
            && hex(&self.identity)
            && plain(&self.display, 100)
            && !secret(&self.display)
    }
}
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Review {
    id: i64,
    workspace: String,
    origin: Origin,
    digest: String,
    target: String,
    action: String,
}
impl Review {
    pub fn id(&self) -> i64 {
        self.id
    }
    pub fn bot(&self) -> i64 {
        self.origin.bot
    }
    pub fn chat(&self) -> i64 {
        self.origin.chat
    }
    pub fn target(&self) -> &str {
        &self.target
    }
    pub fn action(&self) -> &str {
        &self.action
    }
    pub fn fingerprint(&self) -> &str {
        &self.digest
    }
}
struct Pending {
    review: Review,
    action: Action,
    target: AttestedTarget,
    session: String,
    revision: i64,
    stop: u64,
    deadline: Instant,
}
fn audit_insert(
    db: &Connection,
    root: &str,
    session: &str,
    origin: &Origin,
    action: &str,
    target: &str,
    hash: &str,
    revision: i64,
    stop: u64,
    status: &str,
    reason: &str,
) -> Result<i64, String> {
    let at = now();
    db.execute("INSERT INTO bot_control_audit(bot,chat,workspace,session,action,target,digest,revision,stop_epoch,
      proposed_at,expires_at,state,reason,decided_at) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14)",
      params![origin.bot,origin.chat,root,session,action,target,hash,revision,
        i64::try_from(stop).map_err(err)?,at,at.saturating_add(TTL.as_secs() as i64),status,reason,
        if status=="waiting"{None}else{Some(at)}]).map_err(err)?;
    Ok(db.last_insert_rowid())
}
/// A redacted receipt for a physical Stop click, even when no action was
/// waiting. This is not an execution receipt or permission to act.
pub fn record_physical_stop(db: &Connection, root: &Path) -> Result<(), String> {
    if !gate_supported() {
        return Ok(());
    }
    let root = workspace(root)?;
    let session = session(db)?;
    let tx = db.unchecked_transaction().map_err(err)?;
    let bots = {
        let mut stmt = tx.prepare("SELECT p.bot,p.revision FROM bot_control_permissions p JOIN bots b ON b.id=p.bot WHERE p.enabled=1 AND b.archived=0 AND b.project IS NULL").map_err(err)?;
        stmt.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))
            .map_err(err)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(err)?
    };
    for (bot, revision) in bots {
        audit_insert(
            &tx,
            &root,
            &session,
            &Origin {
                bot,
                chat: 0,
                route: String::new(),
            },
            "stop",
            "workspace",
            "",
            revision,
            stop_epoch(),
            "stopped",
            "physical_stop",
        )?;
    }
    tx.commit().map_err(err)
}
fn terminal(
    db: &Connection,
    id: i64,
    expected: &str,
    state: &str,
    reason: &str,
) -> Result<bool, String> {
    Ok(db.execute("UPDATE bot_control_audit SET state=?1,reason=?2,decided_at=?3 WHERE id=?4 AND state=?5",
      params![state,reason,now(),id,expected]).map_err(err)?==1)
}
fn reason(p: &Pending) -> Option<(&'static str, &'static str)> {
    if stop_epoch() != p.stop {
        return Some(("stopped", "emergency_stop"));
    }
    if Instant::now() >= p.deadline {
        return Some(("expired", "review_timeout"));
    }
    None
}
/// Reconcile prior process/fork records without restoring payloads or replaying
/// claimed actions. Safe to call after load, or from any window before review.
pub fn recover(db: &Connection, root: &Path) -> Result<(), String> {
    crate::control_browser_lab::recover_orphans();
    if !gate_supported() {
        return Ok(());
    }
    let root = workspace(root)?;
    let session = session(db)?;
    let mut pending = live()?;
    db.execute("UPDATE bot_control_audit SET state='interrupted',reason='different_session_or_workspace',decided_at=?1
      WHERE state IN ('waiting','claimed') AND (session<>?2 OR workspace<>?3)",params![now(),session,root]).map_err(err)?;
    let mut i = 0;
    while i < pending.len() {
        if pending[i].review.workspace != root {
            i += 1;
            continue;
        }
        let p = &pending[i];
        let perm = permission(db, p.review.origin.bot)?;
        let state=db.query_row("SELECT state FROM bot_control_audit WHERE id=? AND session=? AND workspace=? AND digest=?",
          params![p.review.id,session,root,p.review.digest],|r|r.get::<_,String>(0)).optional().map_err(err)?;
        let expired = reason(p).or_else(|| {
            (!perm.0 || perm.1 != p.revision).then_some(("disabled", "permission_changed"))
        });
        if let Some((status, why)) = expired {
            terminal(db, p.review.id, "waiting", status, why)?;
            pending.remove(i);
        } else if state.as_deref() != Some("waiting") {
            pending.remove(i);
        } else {
            i += 1;
        }
    }
    let rows: Vec<i64> = db
        .prepare(
            "SELECT id FROM bot_control_audit WHERE workspace=? AND session=? AND state='waiting'",
        )
        .map_err(err)?
        .query_map(params![root, session], |r| r.get(0))
        .map_err(err)?
        .collect::<rusqlite::Result<_>>()
        .map_err(err)?;
    for id in rows {
        if !pending
            .iter()
            .any(|p| p.review.workspace == root && p.review.id == id)
        {
            terminal(db, id, "waiting", "interrupted", "missing_live_payload")?;
        }
    }
    Ok(())
}
/// This is the host-only proposal seam. No model Orders variant is registered,
/// and only the fixed app-owned synthetic-lab adapter can attest a real target.
pub(crate) fn propose(
    db: &Connection,
    root: &Path,
    origin: Origin,
    action: Action,
    target: AttestedTarget,
) -> Result<Review, String> {
    propose_inner(db, root, origin, action, target, None)
}
fn propose_inner(
    db: &Connection,
    root: &Path,
    origin: Origin,
    action: Action,
    target: AttestedTarget,
    expected_stop: Option<u64>,
) -> Result<Review, String> {
    if !gate_supported() {
        return Err("Computer control is unavailable on this build.".into());
    }
    recover(db, root)?;
    let root = workspace(root)?;
    let session = session(db)?;
    let (on, revision) = permission(db, origin.bot)?;
    let stop = stop_epoch();
    if expected_stop.is_some_and(|before| before != stop) {
        return Err("Computer control review stopped before attestation completed.".into());
    }
    let denied = if !on {
        Some("permission_off")
    } else if origin.chat <= 0 || !hex(&origin.route) {
        Some("unknown_origin")
    } else if !target.permitted() {
        Some(target.risk.denial())
    } else if !target.compatible(&action) {
        Some("action_target_mismatch")
    } else if !action.valid() {
        Some("prohibited_action")
    } else if stop >= i64::MAX as u64 {
        Some("stop_fence_exhausted")
    } else {
        None
    };
    if let Some(why) = denied {
        // No raw action/target label or even payload hash for prohibited data.
        audit_insert(
            db,
            &root,
            session,
            &origin,
            action.kind(),
            target.kind.label(),
            "",
            revision,
            stop.min(i64::MAX as u64),
            "denied",
            why,
        )?;
        return Err("Computer control request denied by safety checks.".into());
    }
    let mut pending = live()?;
    if pending.len() >= MAX_PENDING
        || pending
            .iter()
            .any(|p| p.review.workspace == root && p.review.origin.bot == origin.bot)
    {
        return Err("Finish or reject the previous computer control review first.".into());
    }
    let nonce = random(db)?;
    let exact = serde_json::to_vec(&(
        "control-v1",
        &root,
        session,
        &nonce,
        &origin,
        &action,
        &target,
        revision,
        stop,
    ))
    .map_err(err)?;
    let hash = digest(exact);
    let id = audit_insert(
        db,
        &root,
        session,
        &origin,
        action.kind(),
        target.kind.label(),
        &hash,
        revision,
        stop,
        "waiting",
        "physical_review_required",
    )?;
    if stop_epoch() != stop {
        terminal(db, id, "waiting", "stopped", "emergency_stop")?;
        return Err("Computer control review stopped before attestation completed.".into());
    }
    let review = Review {
        id,
        workspace: root,
        origin,
        digest: hash,
        target: target.display.clone(),
        action: action.preview(),
    };
    pending.push(Pending {
        review: review.clone(),
        action,
        target,
        session: session.into(),
        revision,
        stop,
        deadline: Instant::now() + TTL,
    });
    Ok(review)
}
pub(crate) fn reviews(root: &Path) -> Vec<Review> {
    let Ok(root) = workspace(root) else {
        return Vec::new();
    };
    let Ok(pending) = live() else {
        return Vec::new();
    };
    pending
        .iter()
        .filter(|p| p.review.workspace == root && reason(p).is_none())
        .map(|p| p.review.clone())
        .collect()
}
/// Poll deadline/Stop without exposing any screen or action data.
pub(crate) fn next_check(root: &Path) -> Option<Duration> {
    let root = workspace(root).ok()?;
    let pending = live().ok()?;
    pending
        .iter()
        .filter(|p| p.review.workspace == root)
        .map(|p| {
            if reason(p).is_some() {
                Duration::ZERO
            } else {
                p.deadline.saturating_duration_since(Instant::now())
            }
        })
        .min()
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Execution {
    Completed,
    Failed,
    Stopped,
    Expired,
    Uncertain,
    /// The fixed fixture acknowledged DONE only after cancellation; retain
    /// the evidence without claiming an on-time completed action.
    FixtureDoneAfterCancel,
}
pub(crate) struct Cancel {
    stop: u64,
    deadline: Instant,
}
impl Cancel {
    pub fn stopped(&self) -> bool {
        stop_epoch() != self.stop
    }
    pub fn expired(&self) -> bool {
        Instant::now() >= self.deadline
    }
    pub fn cancelled(&self) -> bool {
        self.stopped() || self.expired()
    }
    pub fn remaining(&self) -> Duration {
        self.deadline.saturating_duration_since(Instant::now())
    }
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Decision {
    Accept,
    Reject,
}

/// Only the physical review handler should call this; no model/queue/text path.
/// Re-probe the exact target and current origin immediately before one-use
/// claim. The adapter must honor Cancel and enforce its real operation timeout.
/// The sole real adapter here is the isolated synthetic fixture, not the desktop.
fn decide_with(
    db: &Connection,
    root: &Path,
    review: &Review,
    decision: Decision,
    probe: impl FnOnce(&Origin, &Action) -> Option<(Origin, AttestedTarget)>,
    run: impl FnOnce(&Action, &Cancel) -> Execution,
) -> Result<&'static str, String> {
    recover(db, root)?;
    let root = workspace(root)?;
    let session = session(db)?;
    let mut live = live()?;
    let index = live
        .iter()
        .position(|p| p.review == *review && p.review.workspace == root && p.session == session)
        .ok_or("Computer control review is expired, changed, stopped or already used.")?;
    let p = live.remove(index);
    drop(live);
    if decision == Decision::Reject {
        if terminal(db, review.id, "waiting", "rejected", "physical_reject")? {
            return Ok("rejected");
        }
        return Err("Computer control review is no longer waiting.".into());
    }
    let deny = |state: &'static str, why: &'static str| {
        terminal(db, review.id, "waiting", state, why).map(|_| state)
    };
    if let Some((state, why)) = reason(&p) {
        return deny(state, why);
    }
    let (on, revision) = permission(db, p.review.origin.bot)?;
    if !on || revision != p.revision {
        return deny("disabled", "permission_changed");
    }
    let Some((origin, target)) = probe(&p.review.origin, &p.action) else {
        return deny("unavailable", "no_verified_actuator");
    };
    if origin != p.review.origin
        || target != p.target
        || !target.permitted()
        || !target.compatible(&p.action)
    {
        return deny("stale", "target_or_origin_changed");
    }
    if let Some((state, why)) = reason(&p) {
        return deny(state, why);
    }
    let changed = db
        .execute(
            "UPDATE bot_control_audit SET state='claimed',reason='physical_accept',decided_at=?1
      WHERE id=?2 AND bot=?3 AND chat=?4 AND workspace=?5 AND session=?6 AND digest=?7
      AND revision=?8 AND stop_epoch=?9 AND state='waiting'
      AND EXISTS(SELECT 1 FROM bot_control_permissions p JOIN bots b ON b.id=p.bot
      WHERE p.bot=?3 AND p.enabled=1 AND p.revision=?8 AND b.archived=0 AND b.project IS NULL)",
            params![
                now(),
                review.id,
                p.review.origin.bot,
                p.review.origin.chat,
                root,
                session,
                p.review.digest,
                p.revision,
                i64::try_from(p.stop).map_err(err)?
            ],
        )
        .map_err(err)?;
    if changed != 1 {
        return Err("Computer control review could not be claimed safely.".into());
    }
    let cancel = Cancel {
        stop: p.stop,
        deadline: p.deadline,
    };
    let (on, revision) = permission(db, p.review.origin.bot)?;
    let (state, why) = if !on || revision != p.revision {
        ("disabled", "permission_changed_before_execution")
    } else if cancel.stopped() {
        ("stopped", "emergency_stop_before_execution")
    } else if cancel.expired() {
        ("expired", "timeout_before_execution")
    } else {
        let _running = Running::begin();
        match run(&p.action, &cancel) {
            Execution::Completed if cancel.cancelled() => {
                ("uncertain", "completion_after_cancel_or_deadline")
            }
            Execution::Completed => ("completed", "approved_action_completed"),
            Execution::Failed => ("failed", "actuator_failed"),
            Execution::Stopped => ("stopped", "actuator_stopped"),
            Execution::Expired => ("expired", "actuator_timeout"),
            Execution::Uncertain => ("uncertain", "actuator_outcome_unknown"),
            Execution::FixtureDoneAfterCancel => {
                ("uncertain", "fixture_acknowledged_done_after_cancel")
            }
        }
    };
    // A claimed action is never put back in LIVE or retried after a failure.
    if !terminal(db, review.id, "claimed", state, why)? {
        return Err("Control result could not be recorded; do not retry automatically.".into());
    }
    Ok(state)
}
/// Fixed host-only fixture route. No model provider or credentials are used.
fn fixture_route() -> String {
    digest("vestra-synthetic-control-host-v1")
}
fn browser_fixture_route() -> String {
    digest("vestra-synthetic-browser-host-v1")
}
fn fixture_origin_for(db: &Connection, bot: i64, chat: i64, browser: bool) -> Option<Origin> {
    if !supported() || chat <= 0 || !eligible(db, bot).ok()? {
        return None;
    }
    let key = if bot == 0 {
        "native.chats".to_owned()
    } else {
        format!("native.chats.bot.{bot}")
    };
    let selected:bool=db.query_row("SELECT EXISTS(SELECT 1 FROM settings s WHERE s.key=?1 AND json_valid(s.value) AND json_extract(s.value,'$.current')=?2 AND EXISTS(SELECT 1 FROM json_each(s.value,'$.chats') c WHERE json_extract(c.value,'$.id')=?2))",params![key,chat],|r|r.get(0)).ok()?;
    if !selected {
        return None;
    }
    Some(Origin {
        bot,
        chat,
        route: if browser {
            browser_fixture_route()
        } else {
            fixture_route()
        },
    })
}
fn fixture_attest(
    root: &Path,
    origin: &Origin,
    action: &Action,
) -> Option<crate::control_fixture::Proof> {
    match action {
        Action::BrowserLab(op) if origin.route == browser_fixture_route() => {
            crate::control_browser_lab::attest(root, origin, *op)
        }
        _ if origin.route == fixture_route() && !crate::control_browser_lab::has_worker(root) => {
            crate::control_fixture::attest(root, origin, action)
        }
        _ => None,
    }
}
fn fixture_target(proof: &crate::control_fixture::Proof) -> AttestedTarget {
    AttestedTarget {
        kind: proof.kind,
        identity: proof.identity.clone(),
        display: proof.display.clone(),
        risk: Risk::Safe,
    }
}
#[derive(Clone, Copy)]
pub(crate) enum LabAction {
    Launch,
    Click,
    Type,
    Capture,
    Browser(BrowserOp),
}
impl LabAction {
    fn action(self) -> Action {
        match self {
            Self::Launch => Action::OpenApp(crate::control_fixture::LAB.into()),
            Self::Click => Action::Click { i: 120, j: 100 },
            Self::Type => Action::Type(crate::control_fixture::SAMPLE.into()),
            Self::Capture => Action::Screenshot,
            Self::Browser(op) => Action::BrowserLab(op),
        }
    }
}
fn propose_attested(
    db: &Connection,
    root: &Path,
    origin: Origin,
    action: Action,
    target: AttestedTarget,
    before: u64,
) -> Result<Review, String> {
    propose_inner(db, root, origin, action, target, Some(before))
}
pub(crate) fn fixture_propose(
    db: &Connection,
    root: &Path,
    bot: i64,
    chat: i64,
    which: LabAction,
) -> Result<Review, String> {
    let before = stop_epoch();
    let origin = fixture_origin_for(db, bot, chat, matches!(which, LabAction::Browser(_)))
        .ok_or("Select a saved chat to review a synthetic lab action.")?;
    let action = which.action();
    // Only this host-only fixed adapter can create an actual Safe target.
    let target = fixture_attest(root, &origin, &action)
        .map(|p| fixture_target(&p))
        .unwrap_or(AttestedTarget {
            kind: match which {
                LabAction::Launch => TargetKind::App,
                LabAction::Click | LabAction::Type => TargetKind::Field,
                LabAction::Capture => TargetKind::Window,
                LabAction::Browser(op) => op.target(),
            },
            identity: String::new(),
            display: String::new(),
            risk: if crate::control_fixture::safe_standard() {
                Risk::Unknown
            } else {
                Risk::Uac
            },
        });
    propose_attested(db, root, origin, action, target, before)
}
pub(crate) fn fixture_review(review: &Review) -> bool {
    review.origin.route == fixture_route() || review.origin.route == browser_fixture_route()
}
pub(crate) fn fixture_leave(root: &Path, bot: i64) {
    let pending = reviews(root)
        .iter()
        .any(|r| r.bot() == bot && fixture_review(r));
    if pending
        || FIXTURE_BOT.load(Ordering::SeqCst) == bot
        || crate::control_fixture::is_owner(bot)
        || crate::control_browser_lab::is_owner(bot)
    {
        stop_now();
    }
}
pub(crate) fn fixture_active() -> bool {
    FIXTURE_BOT.load(Ordering::SeqCst) >= 0 && overlay_active()
}
fn decide_fixture(
    db: &Connection,
    root: &Path,
    review: &Review,
    decision: Decision,
) -> Result<&'static str, String> {
    let _guard = FIXTURE_DECISION
        .try_lock()
        .map_err(|_| "Another synthetic lab review is active.")?;
    FIXTURE_BOT.store(review.bot(), Ordering::SeqCst);
    let _active = FixtureDecision;
    let nonce = random(db)?;
    let op = std::cell::RefCell::new(None);
    let result = decide_with(
        db,
        root,
        review,
        decision,
        |origin, action| {
            let fresh = fixture_origin_for(
                db,
                origin.bot,
                origin.chat,
                origin.route == browser_fixture_route(),
            )?;
            if fresh != *origin {
                return None;
            }
            let proof = fixture_attest(root, &fresh, action)?;
            let target = fixture_target(&proof);
            let revision = permission(db, fresh.bot).ok()?;
            if !revision.0 {
                return None;
            }
            op.replace(Some((fresh.clone(), proof, revision)));
            Some((fresh, target))
        },
        |action, cancel| {
            let Some((origin, proof, revision)) = op.borrow_mut().take() else {
                return Execution::Failed;
            };
            crate::pages::wake_windows();
            let still = || {
                fixture_origin_for(
                    db,
                    origin.bot,
                    origin.chat,
                    origin.route == browser_fixture_route(),
                )
                .as_ref()
                    == Some(&origin)
                    && permission(db, origin.bot).ok() == Some(revision)
            };
            if let Action::BrowserLab(which) = action {
                crate::control_browser_lab::execute(
                    root, &origin, *which, &proof, &nonce, cancel, &still,
                )
            } else {
                crate::control_fixture::execute(
                    root, &origin, action, &proof, &nonce, cancel, &still,
                )
            }
        },
    );
    crate::pages::wake_windows();
    result
}
/// Physical Accept of the exact fixture review runs off the UI thread. The
/// Notch Stop remains responsive; duplicate cards still hit the same CAS.
pub(crate) fn decide_fixture_async(root: std::path::PathBuf, review: Review, decision: Decision) {
    if FIXTURE_ENQUEUED
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return;
    }
    if std::thread::Builder::new()
        .name("vestra-synthetic-review".into())
        .spawn(move || {
            let _queued = FixtureEnqueued;
            let path = vestra_core::database_path(&root);
            let exact = root
                .canonicalize()
                .ok()
                .zip(path.canonicalize().ok())
                .is_some_and(|(r, p)| p.starts_with(r) && p.is_file());
            if exact {
                if let Ok(db) = rusqlite::Connection::open_with_flags(
                    &path,
                    rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE,
                ) {
                    let _ = db.busy_timeout(Duration::from_millis(250));
                    let _ = decide_fixture(&db, &root, &review, decision);
                }
            }
            crate::pages::wake_windows();
        })
        .is_err()
    {
        FIXTURE_ENQUEUED.store(false, Ordering::SeqCst);
    }
}
/// Only the fixed host synthetic route can reach an actual fixture. Other
/// production routes remain unavailable; cfg(test) preserves #431 fake adapter.
pub(crate) fn decide_ui(
    db: &Connection,
    root: &Path,
    review: &Review,
    decision: Decision,
) -> Result<&'static str, String> {
    #[cfg(test)]
    {
        let target = live()?
            .iter()
            .find(|p| p.review == *review)
            .map(|p| p.target.clone());
        if let Some(target) = target.filter(|t| t.display.starts_with("Synthetic fixture ")) {
            return decide_with(
                db,
                root,
                review,
                decision,
                |origin, _| Some((origin.clone(), target)),
                |_, cancel| {
                    if cancel.cancelled() {
                        Execution::Stopped
                    } else {
                        Execution::Completed
                    }
                },
            );
        }
    }
    if fixture_review(review) {
        return decide_fixture(db, root, review, decision);
    }
    decide_with(
        db,
        root,
        review,
        decision,
        |_, _| None,
        |_, _| Execution::Uncertain,
    )
}
#[derive(Clone, Debug)]
pub struct Audit {
    pub action: String,
    pub target: String,
    pub state: String,
    pub reason: String,
    pub at: i64,
}
pub fn recent(db: &Connection, bot: i64) -> Result<Vec<Audit>, String> {
    db.prepare("SELECT action,target,state,reason,proposed_at FROM bot_control_audit WHERE bot=? ORDER BY id DESC LIMIT 8").map_err(err)?
      .query_map([bot],|r|Ok(Audit{action:r.get(0)?,target:r.get(1)?,state:r.get(2)?,reason:r.get(3)?,at:r.get(4)?})).map_err(err)?
      .collect::<rusqlite::Result<_>>().map_err(err)
}
#[cfg(test)]
pub(crate) static CONTROL_TEST_LOCK: Mutex<()> = Mutex::new(());
#[cfg(test)]
pub(crate) fn synthetic_review(
    db: &Connection,
    root: &Path,
    bot: i64,
    chat: i64,
) -> Result<Review, String> {
    propose(
        db,
        root,
        Origin {
            bot,
            chat,
            route: "a".repeat(64),
        },
        Action::Click { i: 12, j: 34 },
        AttestedTarget {
            kind: TargetKind::Window,
            identity: "b".repeat(64),
            display: "Synthetic fixture window".into(),
            risk: Risk::Safe,
        },
    )
}

#[cfg(test)]
#[path = "control_tests.rs"]
mod tests;
