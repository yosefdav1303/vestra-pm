//! Host authorization for an isolated WhatsApp beta session. Incoming text never selects a
//! destination or grants authority. No implicit desktop context, tools, or account agent.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet, VecDeque};

const TTL: u64 = 600_000;
const GAP: u64 = 3_000;
const WINDOW: u64 = 60_000;
const MAX_REPLIES: usize = 20;
const MAX_SEEN: usize = 20_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Mode {
    SelfChat,
    Dedicated,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Role {
    Owner,
    Member,
}

// Exact WhatsApp identity only. Never strip namespaces or accept a number from message text.
pub(super) fn jid(value: &str) -> bool {
    value.split_once('@').is_some_and(|(user, namespace)| {
        (5..=20).contains(&user.len())
            && user.bytes().all(|b| b.is_ascii_digit())
            && matches!(namespace, "s.whatsapp.net" | "lid")
    })
}
pub(super) fn phone(value: &str) -> Option<String> {
    let digits = value.trim().strip_prefix('+').unwrap_or(value.trim());
    ((8..=15).contains(&digits.len())
        && !digits.starts_with('0')
        && digits.bytes().all(|b| b.is_ascii_digit()))
    .then(|| format!("{digits}@s.whatsapp.net"))
}

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Incoming {
    pub sender: String,
    pub chat: String,
    pub id: String,
    pub from_me: bool,
    pub live: bool,
    pub echo: bool,
    pub forwarded: bool,
    pub text: String,
}

struct Challenge {
    code: String,
    role: Role,
    expires: u64,
    attempts: u8,
}
#[derive(Clone)]
pub(super) struct Permit {
    sender: String,
    role: Role,
    serial: u64,
    epoch: u64,
    request: u64,
    message: String,
}
impl Permit {
    pub fn sender(&self) -> &str {
        &self.sender
    }
    pub fn role(&self) -> Role {
        self.role
    }
    pub fn message(&self) -> &str {
        &self.message
    }
}
#[derive(Default)]
pub(super) struct Gate {
    mode: Option<Mode>,
    account: Option<String>,
    epoch: u64,
    members: HashMap<String, (Role, u64)>,
    serial: u64,
    pending: HashMap<String, Challenge>,
    seen: HashSet<(String, String)>,
    sends: VecDeque<u64>,
    issued: HashMap<u64, String>,
    request: u64,
}
impl Gate {
    pub fn connected(&self) -> bool {
        self.mode.is_some() && self.account.is_some()
    }
    pub fn start(&mut self, mode: Mode) {
        self.stop();
        self.mode = Some(mode);
    }
    pub fn mode(&self) -> Option<Mode> {
        self.mode
    }
    pub fn bind(&mut self, account: &str) -> bool {
        if self.mode.is_none() || !jid(account) {
            self.stop();
            return false;
        }
        if self.account.as_deref().is_some_and(|old| old != account) {
            self.stop();
            return false;
        }
        self.account = Some(account.into());
        true
    }
    pub fn stop(&mut self) {
        self.epoch = self.epoch.wrapping_add(1);
        self.mode = None;
        self.account = None;
        self.members.clear();
        self.pending.clear();
        self.seen.clear();
        self.sends.clear();
        self.issued.clear();
    }
    pub fn invalidate_in_flight(&mut self) {
        self.issued.clear();
    }
    pub fn members(&self) -> Vec<(String, Role)> {
        let mut out: Vec<_> = self
            .members
            .iter()
            .map(|(id, (role, _))| (id.clone(), *role))
            .collect();
        out.sort_by(|a, b| a.0.cmp(&b.0));
        out
    }
    fn role(&self, sender: &str) -> Option<(Role, u64)> {
        if !self.connected() {
            return None;
        }
        match self.mode {
            Some(Mode::SelfChat) if self.account.as_deref() == Some(sender) => {
                Some((Role::Owner, 0))
            }
            Some(Mode::Dedicated) => self.members.get(sender).copied(),
            _ => None,
        }
    }
    fn slot(&mut self, now: u64) -> bool {
        while self
            .sends
            .front()
            .is_some_and(|at| now.saturating_sub(*at) >= WINDOW)
        {
            self.sends.pop_front();
        }
        if self.sends.len() >= MAX_REPLIES
            || self
                .sends
                .back()
                .is_some_and(|at| now.saturating_sub(*at) < GAP)
        {
            return false;
        }
        self.sends.push_back(now);
        true
    }
    pub fn can_send(&self, now: u64) -> bool {
        self.sends
            .iter()
            .filter(|at| now.saturating_sub(**at) < WINDOW)
            .count()
            < MAX_REPLIES
            && self
                .sends
                .back()
                .is_none_or(|at| now.saturating_sub(*at) >= GAP)
    }
    /// Called only by the explicit local Settings action, with an OS-random six-digit code.
    pub fn challenge(&mut self, sender: &str, role: Role, code: String, now: u64) -> bool {
        self.pending.retain(|_, c| now < c.expires);
        if self.mode != Some(Mode::Dedicated)
            || !self.connected()
            || !jid(sender)
            || self.account.as_deref() == Some(sender)
            || self.members.contains_key(sender)
            || self.pending.len() >= 32
            || self.members.len() >= 32
            || code.len() != 6
            || !code.bytes().all(|b| b.is_ascii_digit())
            || !self.slot(now)
        {
            return false;
        }
        self.pending.insert(
            sender.into(),
            Challenge {
                code,
                role,
                expires: now.saturating_add(TTL),
                attempts: 0,
            },
        );
        true
    }
    pub fn verify(&mut self, sender: &str, code: &str, now: u64) -> bool {
        if self.mode != Some(Mode::Dedicated) || !self.connected() {
            return false;
        }
        let Some(ch) = self.pending.get_mut(sender) else {
            return false;
        };
        if now >= ch.expires || ch.attempts >= 5 {
            self.pending.remove(sender);
            return false;
        }
        if code != ch.code {
            ch.attempts += 1;
            if ch.attempts >= 5 {
                self.pending.remove(sender);
            }
            return false;
        }
        let role = ch.role;
        self.pending.remove(sender);
        self.serial = self.serial.wrapping_add(1);
        self.members.insert(sender.into(), (role, self.serial));
        true
    }
    pub fn revoke(&mut self, sender: &str) {
        self.members.remove(sender);
        self.pending.remove(sender);
        self.issued.retain(|_, id| id != sender);
    }
    pub fn allowed(&self, permit: &Permit) -> bool {
        permit.epoch == self.epoch
            && self.role(&permit.sender) == Some((permit.role, permit.serial))
            && self.issued.get(&permit.request) == Some(&permit.sender)
    }
    /// The local review lease is narrower than a reply. It remains valid after the one-use
    /// pending acknowledgement, but only for the same verified Owner grant/session.
    pub fn owner_review_live(&self,permit:&Permit)->bool {
        permit.role==Role::Owner && permit.epoch==self.epoch && self.role(&permit.sender)==Some((Role::Owner,permit.serial))
    }
    pub fn review_identity(&self,permit:&Permit)->Option<String>{
        (self.allowed(permit)&&self.owner_review_live(permit)).then(||{
            let data=serde_json::to_vec(&(self.account.as_deref(),&permit.sender,permit.epoch,permit.serial,permit.request,&permit.message)).expect("fixed serializable review identity");
            format!("{:x}",Sha256::digest(data))
        })
    }
    /// A reply is bound to the original admitted sender. Revocation, stop and workspace change
    /// discard the in-flight answer rather than forwarding it to another destination.
    pub fn discard(&mut self,permit:&Permit){if self.allowed(permit){self.issued.remove(&permit.request);}}
    pub fn reply(&mut self, permit: &Permit, now: u64) -> bool {
        if !self.allowed(permit) || !self.slot(now) {
            return false;
        }
        self.issued.remove(&permit.request);
        true
    }
    pub fn claim(&mut self, msg: &Incoming, now: u64) -> Option<Permit> {
        if !msg.live
            || msg.echo
            || msg.id.is_empty()
            || msg.id.len() > 128
            || msg.sender != msg.chat
            || !jid(&msg.sender)
            || msg.text.trim().is_empty()
            || msg.text.len() > 8192
            || !self.can_send(now)
        {
            return None;
        }
        let (role, serial) = self.role(&msg.sender)?;
        if self.mode == Some(Mode::SelfChat) && !msg.from_me
            || self.mode == Some(Mode::Dedicated) && msg.from_me
        {
            return None;
        }
        // Bound memory without allowing a previously seen id to replay after eviction.
        if self.seen.len() >= MAX_SEEN || !self.seen.insert((msg.sender.clone(), msg.id.clone())) {
            return None;
        }
        self.request = self.request.wrapping_add(1);
        self.issued.insert(self.request, msg.sender.clone());
        Some(Permit {
            sender: msg.sender.clone(),
            role,
            serial,
            epoch: self.epoch,
            request: self.request,
            message: msg.id.clone(),
        })
    }
    pub fn principal(&self, permit: &Permit) -> Option<String> {
        self.allowed(permit).then(|| {
            let account = self.account.as_ref().expect("authorized implies connected");
            let mut d = Sha256::new();
            d.update(b"vestra-whatsapp-task-v1\0");
            d.update(account.as_bytes());
            d.update(b"\0");
            d.update(permit.sender.as_bytes());
            format!("{:x}", d.finalize())
        })
    }
}

pub(super) enum Request<'a> {
    AddTask(&'a str),
    OwnTasks,
    OwnerNote(i64,&'a str),
    Chat(&'a str),
    DesktopOnly,
}
pub(super) fn request(input: &str) -> Request<'_> {
    // Exact typed request; never infer a Note id or replacement from free text/model output.
    // Keep the replacement bytes verbatim rather than silently trimming them.
    if let Some(rest)=input.strip_prefix("/note edit "){
        if let Some((id,body))=rest.split_once(" | "){
            if !id.is_empty()&&id.bytes().all(|b|b.is_ascii_digit()){
                if let Ok(id)=id.parse::<i64>(){if id>0&&!body.trim().is_empty(){return Request::OwnerNote(id,body);}}
            }
        }
        return Request::DesktopOnly;
    }
    let input = input.trim();
    if matches!(input, "/tasks" | "daftar task saya" | "daftar tugas saya") {
        return Request::OwnTasks;
    }
    if let Some(title) = input
        .strip_prefix("/task ")
        .or_else(|| input.strip_prefix("buat task "))
        .or_else(|| input.strip_prefix("buat tugas "))
    {
        let title = title.trim();
        if !title.is_empty()
            && title.chars().count() <= 240
            && !title.contains('\r')
            && !title.contains('\n')
        {
            return Request::AddTask(title);
        }
        return Request::DesktopOnly;
    }
    // Explicit sensitive commands do not enter the model. Advice may still be answered without
    // workspace access, but no inferred request ever becomes an action.
    let low = input.to_lowercase();
    if input.starts_with('/')
        || [
            "edit ", "update ", "delete ", "hapus ", "ubah ", "simpan ", "baca ", "read ", "open ",
            "buka ",
        ]
        .iter()
        .any(|p| low.starts_with(p))
            && ["note", "catatan", "file", "task", "tugas", "workspace"]
                .iter()
                .any(|w| low.contains(w))
    {
        return Request::DesktopOnly;
    }
    Request::Chat(input)
}

// No model-generated operations: only this explicit command creates a task. Provenance mapping
// and task are committed together. It cannot target a project, another member or owner data.
pub(super) fn create_task(
    db: &mut rusqlite::Connection,
    principal: &str,
    message: &str,
    title: &str,
) -> Result<String, String> {
    use vestra_core::{TaskRow, insert_task_row};
    let tx = db
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(|_| "Task unavailable".to_owned())?;
    tx.execute_batch("CREATE TABLE IF NOT EXISTS whatsapp_task_access(task INTEGER PRIMARY KEY REFERENCES tasks(id) ON DELETE CASCADE, principal TEXT NOT NULL); CREATE TABLE IF NOT EXISTS whatsapp_task_receipts(principal TEXT NOT NULL, message TEXT NOT NULL, task INTEGER NOT NULL, PRIMARY KEY(principal,message))")
        .map_err(|_|"Task unavailable".to_owned())?;
    let message = format!("{:x}", Sha256::digest(message.as_bytes()));
    use rusqlite::OptionalExtension;
    if let Some(id) = tx
        .query_row(
            "SELECT task FROM whatsapp_task_receipts WHERE principal=?1 AND message=?2",
            rusqlite::params![principal, message],
            |r| r.get::<_, i64>(0),
        )
        .optional()
        .map_err(|_| "Task unavailable".to_owned())?
    {
        return Ok(format!("Task #{id} already created."));
    }
    let task = insert_task_row(
        &tx,
        &TaskRow {
            title: title.into(),
            status: "todo".into(),
            priority: "medium".into(),
            ..Default::default()
        },
    )?;
    tx.execute(
        "INSERT INTO whatsapp_task_access(task,principal) VALUES(?1,?2)",
        rusqlite::params![task.id, principal],
    )
    .map_err(|_| "Task unavailable".to_owned())?;
    tx.execute(
        "INSERT INTO whatsapp_task_receipts(principal,message,task) VALUES(?1,?2,?3)",
        rusqlite::params![principal, message, task.id],
    )
    .map_err(|_| "Task unavailable".to_owned())?;
    tx.commit().map_err(|_| "Task unavailable".to_owned())?;
    Ok(format!("Task #{} created.", task.id))
}
pub(super) fn own_tasks(db: &rusqlite::Connection, principal: &str) -> Result<String, String> {
    let have:bool=db.query_row("SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='whatsapp_task_access')",[],|r|r.get(0)).map_err(|_|"Task unavailable".to_owned())?;
    if !have {
        return Ok("No own tasks.".into());
    }
    let mut stmt=db.prepare("SELECT t.id,t.title,t.status FROM tasks t JOIN whatsapp_task_access a ON a.task=t.id WHERE a.principal=?1 AND t.deleted_at IS NULL ORDER BY t.id DESC LIMIT 20").map_err(|_|"Task unavailable".to_owned())?;
    let rows = stmt
        .query_map([principal], |r| {
            Ok(format!(
                "#{} {} ({})",
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?
            ))
        })
        .map_err(|_| "Task unavailable".to_owned())?;
    let rows = rows
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| "Task unavailable".to_owned())?;
    Ok(if rows.is_empty() {
        "No own tasks.".into()
    } else {
        rows.join("\n")
    })
}

#[cfg(test)]
#[path = "bot_whatsapp_policy_tests.rs"]
mod tests;
