//! Local-only exact owner Note review bridge. Notch records a fresh physical decision; the
//! main WhatsApp service alone may consume it, after live role/session/workspace revalidation.
//! The proposal is volatile. The committed note/version/receipt are one SQLite transaction.
use super::{bot_whatsapp_policy::Permit, island, notch};
use crate::{App, Page, i18n::t};
use rune::{El, Tx, col, row};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use sha2::{Digest, Sha256};
use std::{
    path::PathBuf,
    sync::{
        Mutex,
        atomic::{AtomicI64, Ordering},
    },
    time::{Duration, Instant},
};

const TTL: Duration = Duration::from_secs(300);
const SETTLE: Duration = Duration::from_millis(700);
const MAX_BODY: usize = 96;
const MAX_TITLE: usize = 64;
static NEXT: AtomicI64 = AtomicI64::new(1);
static REVIEW: Mutex<Option<Review>> = Mutex::new(None);
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Ticket {
    pub id: i64,
    pub digest: [u8; 32],
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Decision {
    Waiting,
    Accepted,
    Rejected,
    Finished(&'static str),
}
#[derive(Clone)]
struct View {
    ticket: Ticket,
    root: PathBuf,
    generation: u64,
    at: i64,
    expires: Instant,
    sender: String,
    note: i64,
    title: String,
    revision: String,
    before: String,
    after: String,
}
struct Review {
    view: View,
    decision: Decision,
    opened: Option<(String, Instant)>,
}

pub(super) struct Pending {
    pub ticket: Ticket,
    pub permit: Permit,
    pub note: i64,
    root: PathBuf,
    generation: u64,
    expires: Instant,
    principal: String,
    message: String,
    session: String,
    before: [u8; 32],
    replacement: String,
}
fn digest(bytes: &[u8]) -> [u8; 32] {
    Sha256::digest(bytes).into()
}
fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}
fn note_digest(db: &Connection, note: &vestra_core::Note) -> Result<[u8; 32], String> {
    let version: (i64, i64) = db
        .query_row(
            "SELECT COALESCE(MAX(id),0),COUNT(*) FROM note_versions WHERE note_id=?1",
            [note.id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .map_err(|_| "Note cannot be reviewed".to_owned())?;
    serde_json::to_vec(&(note, version))
        .map(|v| digest(&v))
        .map_err(|_| "Note cannot be reviewed".into())
}
fn literal(value: &str) -> String {
    // Render every non-ASCII code point as a reversible JSON Unicode escape, so a
    // missing font, bidi/format character or zero-width mark cannot conceal a change.
    use std::fmt::Write;
    let json = serde_json::to_string(value).expect("string serialization");
    let mut out = String::new();
    for c in json.chars() {
        if c.is_ascii() {
            out.push(c);
        } else {
            let mut units = [0u16; 2];
            for unit in c.encode_utf16(&mut units) {
                let _ = write!(out, "\\u{unit:04x}");
            }
        }
    }
    out
}
fn visible(value: &str, max: usize) -> bool {
    if value.len() > max {
        return false;
    }
    let rendered = literal(value);
    rendered.len()<=max*2+2 && rendered.split_whitespace().all(|s|s.len()<=52) && value.len()<=max && value.lines().count()<=10 && value.split_whitespace().all(|s|s.chars().count()<=24)
        && value.chars().all(|c|(!c.is_control()||c=='\n'||c=='\t')&&!matches!(c,'\u{200b}'..='\u{200f}'|'\u{202a}'..='\u{202e}'|'\u{2060}'..='\u{206f}'|'\u{feff}'))
}
fn editable(note: &vestra_core::Note) -> bool {
    note.deleted_at.is_none()
        && note.folder != super::ARCHIVE_FOLDER
        && visible(&note.title, MAX_TITLE)
        && visible(&note.body, MAX_BODY)
}
fn ready_editor(s: &App, note: i64) -> bool {
    !(s.note == Some(note) && (s.page == Page::Notes || s.note_dirty.is_some()))
}
fn root(s: &App) -> Option<PathBuf> {
    s.store.root.as_ref()?.canonicalize().ok()
}
fn same_scope(s: &App, expected: &PathBuf, generation: u64) -> bool {
    root(s).as_ref() == Some(expected)
        && crate::store::location_generation() == generation
        && !s.store.location_changed()
}
fn receipt_exists(db: &Connection, principal: &str, message: &str) -> Result<bool, String> {
    let table:bool=db.query_row("SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='whatsapp_owner_note_receipts')",[],|r|r.get(0)).map_err(|_|"Review unavailable".to_owned())?;
    if !table {
        return Ok(false);
    }
    db.query_row(
        "SELECT 1 FROM whatsapp_owner_note_receipts WHERE principal=?1 AND message=?2",
        params![principal, message],
        |r| r.get::<_, i64>(0),
    )
    .optional()
    .map(|v| v.is_some())
    .map_err(|_| "Review unavailable".into())
}
impl Pending {
    pub fn offer(
        s: &App,
        permit: Permit,
        principal: String,
        session: String,
        note: i64,
        replacement: &str,
    ) -> Result<Option<Self>, String> {
        let message = hex(&digest(permit.message().as_bytes()));
        // A committed replay is silent, including across restart. It must not emit another
        // acknowledgement even if its target now has the replacement or is open in an editor.
        if s.store
            .read(|db| receipt_exists(db, &principal, &message))?
        {
            return Ok(None);
        }
        if s.set.whatsapp.has_approval() {
            return Err("Another owner request is waiting for desktop review.".into());
        }
        if replacement.trim().is_empty()
            || !visible(replacement, MAX_BODY)
            || !ready_editor(s, note)
        {
            return Err("This owner Note edit cannot be reviewed safely. Close the target editor and use a short exact replacement (up to 96 UTF-8 bytes, words up to 24 characters).".into());
        }
        let root = root(s).ok_or("Review unavailable")?;
        let generation = crate::store::location_generation();
        let (old,before)=s.store.read(|db|{
            let old=vestra_core::get_note(db,note).map_err(|_|"Note cannot be reviewed".to_owned())?;
            if !editable(&old)||old.body==replacement{return Err("Note cannot be reviewed".into());}
            let before=note_digest(db,&old)?;Ok((old,before))
        }).map_err(|_|"This owner Note edit is not available for local approval. No workspace action was taken.".to_owned())?;
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let replacement = replacement.to_owned();
        let identity = serde_json::to_vec(&(
            id,
            root.to_string_lossy(),
            generation,
            &principal,
            &message,
            &session,
            note,
            before,
            &replacement,
        ))
        .map_err(|_| "Review unavailable".to_owned())?;
        let ticket = Ticket {
            id,
            digest: digest(&identity),
        };
        let expires = Instant::now() + TTL;
        let view = View {
            ticket,
            root: root.clone(),
            generation,
            at: vestra_core::now_unix(),
            expires,
            sender: permit.sender().to_owned(),
            note,
            title: old.title,
            revision: hex(&before)[..12].to_owned(),
            before: old.body,
            after: replacement.clone(),
        };
        let mut review = REVIEW.lock().map_err(|_| "Review unavailable".to_owned())?;
        if review.as_ref().is_some_and(|r| {
            matches!(r.decision, Decision::Waiting | Decision::Accepted)
                && Instant::now() < r.view.expires
        }) {
            return Err("Another owner request is waiting for desktop review.".into());
        }
        *review = Some(Review {
            view,
            decision: Decision::Waiting,
            opened: None,
        });
        drop(review);
        super::focus::wake_windows();
        Ok(Some(Self {
            ticket,
            permit,
            note,
            root,
            generation,
            expires,
            principal,
            message,
            session,
            before,
            replacement,
        }))
    }
    #[cfg(test)]
    pub fn expire_for_test(&mut self) {
        self.expires = Instant::now() - Duration::from_millis(1);
    }
    pub fn expired(&self) -> bool {
        Instant::now() >= self.expires
    }
    pub fn valid(&self, s: &App) -> bool {
        !self.expired() && same_scope(s, &self.root, self.generation) && ready_editor(s, self.note)
    }
    pub fn decision(&self) -> Option<bool> {
        let review = REVIEW.lock().ok()?;
        let current = review.as_ref().filter(|r| r.view.ticket == self.ticket)?;
        match current.decision {
            Decision::Accepted => Some(true),
            Decision::Rejected => Some(false),
            _ => None,
        }
    }
    pub fn finish(&self, words: &'static str) {
        if let Ok(mut review) = REVIEW.lock() {
            if let Some(current) = review.as_mut().filter(|r| r.view.ticket == self.ticket) {
                current.decision = Decision::Finished(words);
                current.opened = None;
                current.view.before.clear();
                current.view.after.clear();
                current.view.title.clear();
                current.view.revision.clear();
                current.view.sender.clear();
            }
        }
        super::focus::wake_windows();
    }
    pub fn commit(&self, s: &mut App) -> Result<(), String> {
        if !self.valid(s) || self.decision() != Some(true) {
            return Err("Owner review expired or changed".into());
        }
        // This runs only in the main service after its live Gate owner lease check. The Notch
        // cannot write a Note directly, and an approval can never replace an open editor.
        s.store
            .write(|db| self.commit_db(db))
            .ok_or_else(|| "Note not changed; review became stale".to_owned())
    }
    fn commit_db(&self, db: &mut Connection) -> Result<(), String> {
        let tx = db
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|_| "Review unavailable".to_owned())?;
        if receipt_exists(&tx, &self.principal, &self.message)? {
            return Err("Owner review already applied".into());
        }
        let old = vestra_core::get_note(&tx, self.note)
            .map_err(|_| "Note not changed; review became stale".to_owned())?;
        if !editable(&old) || note_digest(&tx, &old)? != self.before || self.expired() {
            return Err("Note not changed; review became stale".into());
        }
        let now = vestra_core::now_unix();
        // Preserve every existing historical version. This sensitive edit adds one exact
        // pre-edit snapshot without invoking the ordinary autosave pruning policy.
        tx.execute("INSERT INTO note_versions(note_id,title,folder,tags,body,created_at) VALUES (?1,?2,?3,?4,?5,?6)",params![old.id,old.title,old.folder,old.tags,old.body,now]).map_err(|_|"Note not changed".to_owned())?;
        let changed = tx
            .execute(
                "UPDATE notes SET body=?1,updated_at=?2 WHERE id=?3 AND deleted_at IS NULL",
                params![self.replacement, now, self.note],
            )
            .map_err(|_| "Note not changed".to_owned())?;
        if changed != 1 {
            return Err("Note not changed; review became stale".into());
        }
        tx.execute_batch("CREATE TABLE IF NOT EXISTS whatsapp_owner_note_receipts(principal TEXT NOT NULL,message TEXT NOT NULL,action TEXT NOT NULL,session TEXT NOT NULL,note INTEGER NOT NULL,before_digest TEXT NOT NULL,after_digest TEXT NOT NULL,at INTEGER NOT NULL,PRIMARY KEY(principal,message))").map_err(|_|"Note not changed".to_owned())?;
        tx.execute("INSERT INTO whatsapp_owner_note_receipts(principal,message,action,session,note,before_digest,after_digest,at) VALUES(?1,?2,?3,?4,?5,?6,?7,?8)",params![self.principal,self.message,hex(&self.ticket.digest),self.session,self.note,hex(&self.before),hex(&digest(self.replacement.as_bytes())),now]).map_err(|_|"Note not changed".to_owned())?;
        tx.commit().map_err(|_| "Note not changed".into())
    }
}

/// Collapsed card exposes no note contents and no Accept action.
pub(super) fn alert(s: &App) -> Option<(Ticket, i64)> {
    let review = REVIEW.lock().ok()?;
    let r = review.as_ref()?;
    (r.decision == Decision::Waiting
        && Instant::now() < r.view.expires
        && same_scope(s, &r.view.root, r.view.generation))
    .then_some((r.view.ticket, r.view.at))
}
pub(super) fn open(s: &mut App, tx: &mut Tx, ticket: Ticket) {
    if !s.notch {
        return;
    }
    let mut review = match REVIEW.lock() {
        Ok(r) => r,
        Err(_) => return,
    };
    let Some(r) = review.as_mut().filter(|r| {
        r.view.ticket == ticket
            && r.decision == Decision::Waiting
            && Instant::now() < r.view.expires
            && same_scope(s, &r.view.root, r.view.generation)
    }) else {
        return;
    };
    r.opened = Some((s.island.key.clone(), Instant::now()));
    drop(review);
    if !s.island.shell.open() {
        island::toggle_panel(s, tx);
    }
    s.island.detail = Some(notch::Detail::WhatsAppApproval(ticket.id, ticket.digest));
    island::fit(s, tx);
}
pub(super) fn reject(s: &App, ticket: Ticket) {
    if !s.notch {
        return;
    }
    if let Ok(mut review) = REVIEW.lock() {
        if let Some(r) = review.as_mut().filter(|r| {
            r.view.ticket == ticket
                && r.decision == Decision::Waiting
                && same_scope(s, &r.view.root, r.view.generation)
        }) {
            r.decision = Decision::Rejected;
            r.opened = None;
        }
    }
    super::focus::wake_windows();
}
fn accept(s: &App, ticket: Ticket) {
    // The exact expanded Notch control (not a chat reply or truncated alert) is the decision.
    if !s.notch
        || s.island.detail != Some(notch::Detail::WhatsAppApproval(ticket.id, ticket.digest))
        || !s.island.shell.open()
        || s.island.shell.expansion() < 1.0
        || super::notch_alert::panel_alert(s).is_some()
        || s.store.error.is_some()
    {
        return;
    }
    if let Ok(mut review) = REVIEW.lock() {
        if let Some(r) = review.as_mut().filter(|r| {
            r.view.ticket == ticket
                && r.decision == Decision::Waiting
                && Instant::now() < r.view.expires
                && same_scope(s, &r.view.root, r.view.generation)
                && r.opened.as_ref().is_some_and(|(window, when)| {
                    window == &s.island.key && when.elapsed() >= SETTLE
                })
        }) {
            r.decision = Decision::Accepted;
            r.opened = None;
        }
    }
    super::focus::wake_windows();
}
pub(super) fn panel(s: &App, ticket: Ticket) -> El {
    let snapshot = REVIEW.lock().ok().and_then(|review| {
        review
            .as_ref()
            .filter(|r| r.view.ticket == ticket && same_scope(s, &r.view.root, r.view.generation))
            .map(|r| (r.view.clone(), r.decision))
    });
    let Some((view, decision)) = snapshot else {
        return col()
            .w_full()
            .child(notch::hint(t("Owner review expired or changed")));
    };
    let mut result = col()
        .w(590.0)
        .h_full()
        .gap(6.)
        .child(notch::heading(t("Review WhatsApp owner note edit")));
    if let Decision::Finished(words) = decision {
        return result.child(notch::hint(t(words)).wrap());
    }
    if decision != Decision::Waiting {
        return result.child(notch::hint(t("Waiting for local desktop result")));
    }
    if Instant::now() >= view.expires {
        return result.child(notch::hint(t("Owner review expired or changed")));
    }
    // Do not fit approval under a competing reminder/error strip that can clip text.
    // This never suppresses or dismisses the other alert; wait for the full review space.
    if super::notch_alert::panel_alert(s).is_some() || s.store.error.is_some() {
        return result
            .child(notch::hint(t("Clear other Notch alerts before reviewing owner note")).wrap());
    }
    // Both complete strings are shown literally escaped, not interpreted as markup. Replacements
    // and source lengths/long words are bounded before the proposal, so no hidden truncated action.
    let before = literal(&view.before);
    let after = literal(&view.after);
    let fields = col()
        .w(590.0)
        .gap(6.)
        .child(notch::hint(format!("{}: {}", t("Verified Owner"), view.sender)).wrap())
        .child(
            notch::hint(format!(
                "{} #{}: {}",
                t("Note"),
                view.note,
                literal(&view.title)
            ))
            .wrap(),
        )
        .child(notch::hint(format!(
            "{}: {}",
            t("Current revision"),
            view.revision
        )))
        .child(notch::heading(t("Replace entire current body")))
        .child(
            notch::hint(format!(
                "{}: {}",
                t("Current body (exact escaped text)"),
                before
            ))
            .wrap()
            .key("wa-approval-before"),
        )
        .child(
            notch::hint(format!(
                "{}: {}",
                t("Replacement body (exact escaped text)"),
                after
            ))
            .wrap()
            .key("wa-approval-after"),
        );
    // A short exact review fits in the panel without a flexible scrolling child that
    // could clip the approval footer or hide part of the command.
    result = result.child(fields);
    // Clicking before the presentation settles is inert, even though the user may see the button.
    let yes = notch::button(None, t("Accept"), true)
        .key("wa-approval-accept")
        .on_press(move |s: &mut App| accept(s, ticket));
    result.child(
        row().gap(7.).child(yes).child(
            notch::button(None, t("Reject"), false)
                .key("wa-approval-reject")
                .on_press(move |s: &mut App| reject(s, ticket)),
        ),
    )
}
