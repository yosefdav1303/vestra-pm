//! Messages explicitly queued while a bot is answering. They are saved locally before the
//! composer is cleared, scoped to the exact conversation, and never replayed automatically
//! after restart or a stop/error/question. No queued text is treated as an approval.
use super::parts::{Look, btn, face};
use super::{
    assistant, assistant_attach::Doc, bot_actions, bot_calendar, bot_learn, bot_requests, bot_view,
};
use crate::i18n::t;
use crate::{App, Page};
use rune::{El, TextEdit, Tx, col, row, text};
use rune_kit::Kit;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

const KEY: &str = "native.chat.queue";
const MOST: usize = 8;
// Bound the bytes we accept into the local workspace; the original draft is retained if full.
const MAX_BYTES: usize = 32 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
enum State {
    Waiting,
    Ready,
    Paused,
    // Persisted *before* calling ask, to avoid an automatic second submission on a crash.
    Claimed,
}

#[derive(Clone, Serialize, Deserialize)]
struct Message {
    id: u64,
    chat: i64,
    prompt: String,
    docs: Vec<Doc>,
    design: bool,
    context: Vec<u8>,
    state: State,
}

#[derive(Clone, Serialize, Deserialize)]
struct Saved {
    version: u8,
    next: u64,
    messages: Vec<Message>,
}

impl Default for Saved {
    fn default() -> Self {
        Self {
            version: 1,
            next: 1,
            messages: Vec::new(),
        }
    }
}

#[derive(Default)]
pub(super) struct Queue {
    saved: Saved,
    // A claimed message remains durable for the entire answer, not just request launch.
    // This marker is deliberately not persisted; a restart always requires review.
    inflight: Option<u64>,
    // The last raw value read/written. Never replace the queue if another window changed it.
    raw: Option<String>,
    loaded: bool,
    locked: bool,
    notice: Option<&'static str>,
}

impl Queue {
    fn for_chat(&self, chat: Option<i64>) -> impl Iterator<Item = &Message> {
        self.saved
            .messages
            .iter()
            .filter(move |m| Some(m.chat) == chat)
    }
    pub(super) fn count(&self, chat: i64) -> usize {
        self.for_chat(Some(chat)).count()
    }
    pub(super) fn any(&self) -> bool {
        !self.saved.messages.is_empty()
    }
}

const CANNOT_SAVE: &str = "Queued messages could not be saved. Your draft is still here.";
const CANNOT_READ: &str = "Queued messages could not be read safely. Restart Vestra to try again.";
const CONTEXT_CHANGED: &str =
    "The bot, model or project changed. Restore the message to your draft to review it.";
const WAITING_FOR_USER: &str = "Answer the bot's question or review its card before resuming.";
const PAUSED: &str = "Queue paused. Review the last answer before resuming.";
const CLAIMED: &str = "This message may have been sent before Vestra closed. Restore to draft only after checking the chat.";

fn key(s: &App) -> String {
    assistant::bot_key(KEY, s.bot_ui.active)
}

fn context(s: &App) -> Vec<u8> {
    let bot = bot_view::active(s);
    let value = serde_json::json!({
        "bot": s.bot_ui.active,
        "model": assistant::model(s),
        "reasoning": s.chat.reasoning,
        "project": super::assistant_side::project(s),
        "scope": bot_view::scope(s),
        "instructions": bot.map(|b| b.instructions.as_str()),
        "profile_off": bot.map(|b| format!("{:?}", b.off)),
        "preset": s.preset.as_str(),
    });
    Sha256::digest(value.to_string()).to_vec()
}

/// Loading is deliberately a review boundary, even if the old queue had been ready.
pub(super) fn load(s: &mut App) {
    let mut queue = Queue {
        loaded: true,
        ..Default::default()
    };
    match s.store.read(|db| vestra_core::read_setting(db, &key(s))) {
        Ok(None) => {}
        Ok(Some(raw)) => {
            let parsed = serde_json::from_str::<Saved>(&raw);
            match parsed {
                Ok(mut held)
                    if held.version == 1
                        && held.messages.len() <= MOST
                        && raw.len() <= MAX_BYTES
                        && held.messages.iter().all(|m| m.chat > 0 && m.id < held.next)
                        && held.messages.windows(2).all(|p| p[0].id < p[1].id) =>
                {
                    for message in &mut held.messages {
                        if message.state != State::Claimed {
                            message.state = State::Paused;
                        }
                    }
                    queue.saved = held;
                    queue.raw = Some(raw);
                }
                _ => {
                    queue.locked = true;
                    queue.notice = Some(CANNOT_READ);
                }
            }
        }
        Err(_) => {
            queue.locked = true;
            queue.notice = Some(CANNOT_READ);
        }
    }
    s.chat.queue = queue;
}

fn ensure_loaded(s: &mut App) -> bool {
    if !s.chat.queue.loaded {
        load(s);
    }
    !s.chat.queue.locked
}

/// Only change the displayed queue after the database accepts the same change. If the
/// workspace was changed elsewhere or a write failed, do not dispatch further.
fn commit(s: &mut App, next: Saved) -> bool {
    if s.chat.queue.locked {
        return false;
    }
    let Ok(raw) = serde_json::to_string(&next) else {
        s.chat.queue.notice = Some(CANNOT_SAVE);
        return false;
    };
    if raw.len() > MAX_BYTES {
        s.chat.queue.notice = Some("Queued attachments are too large. Your draft is still here.");
        return false;
    }
    let before = s.chat.queue.raw.clone();
    let key = key(s);
    if s.store
        .write(|db| {
            let tx = db.transaction().map_err(|e| e.to_string())?;
            if vestra_core::read_setting(&tx, &key)? != before {
                return Err("Queued messages changed in another window.".into());
            }
            vestra_core::write_setting(&tx, &key, &raw)?;
            tx.commit().map_err(|e| e.to_string())
        })
        .is_none()
    {
        s.chat.queue.notice = Some(CANNOT_SAVE);
        s.chat.queue.locked = true;
        return false;
    }
    s.chat.queue.raw = Some(raw);
    s.chat.queue.saved = next;
    s.chat.queue.notice = None;
    true
}

/// Establish a real saved chat ID even when the first answer is still in flight.
fn target(s: &mut App) -> Option<i64> {
    if s.chat.history_locked || s.chat.thread.is_empty() {
        return None;
    }
    assistant::save_chats(s);
    let id = s.chat.current?;
    let raw = s
        .store
        .read(|db| {
            vestra_core::read_setting(db, &assistant::bot_key(assistant::CHATS, s.bot_ui.active))
        })
        .ok()??;
    let saved: serde_json::Value = serde_json::from_str(&raw).ok()?;
    let turns = serde_json::to_value(&s.chat.thread).ok()?;
    saved["chats"]
        .as_array()?
        .iter()
        .any(|c| c["id"].as_i64() == Some(id) && c["turns"] == turns)
        .then_some(id)
}

/// Called only from the visible chat composer when Send/Enter is pressed while busy.
pub(super) fn should_queue(s: &App) -> bool {
    s.chat.busy()
        || (s
            .chat
            .queue
            .for_chat(s.chat.current)
            .next()
            .is_some_and(|m| m.state == State::Ready)
            && s.chat.error.is_none()
            && !asks(s))
}

pub(super) fn enqueue(s: &mut App, design: bool) {
    if !should_queue(s) || s.chat.prompt.text.trim().is_empty() && s.chat.docs.is_empty() {
        return;
    }
    if !ensure_loaded(s) {
        return;
    }
    if s.chat.queue.saved.messages.len() >= MOST {
        s.chat.queue.notice = Some("The queue is full (8 messages). Your draft is still here.");
        return;
    }
    let Some(chat) = target(s) else {
        s.chat.queue.notice = Some(CANNOT_SAVE);
        return;
    };
    let mut next = s.chat.queue.saved.clone();
    let state = if next.messages.iter().any(|m| {
        m.chat == chat
            && matches!(m.state, State::Paused | State::Claimed)
            && Some(m.id) != s.chat.queue.inflight
    }) {
        State::Paused
    } else if s.chat.busy() {
        State::Waiting
    } else {
        State::Ready
    };
    let id = next.next;
    let Some(counter) = id.checked_add(1) else {
        s.chat.queue.notice = Some(CANNOT_SAVE);
        return;
    };
    next.next = counter;
    next.messages.push(Message {
        id,
        chat,
        prompt: s.chat.prompt.text.clone(),
        docs: s.chat.docs.clone(),
        design,
        context: context(s),
        state,
    });
    if commit(s, next) {
        s.chat.prompt = assistant::cleared_prompt();
        s.chat.docs.clear();
    }
}

fn edit_states(s: &mut App, from: &[State], to: State) -> bool {
    let Some(chat) = s.chat.current else {
        return false;
    };
    let mut next = s.chat.queue.saved.clone();
    let mut changed = false;
    for message in &mut next.messages {
        if message.chat == chat && from.contains(&message.state) {
            message.state = to;
            changed = true;
        }
    }
    changed && commit(s, next)
}

pub(super) fn pause(s: &mut App) {
    if edit_states(s, &[State::Ready, State::Waiting], State::Paused) {
        s.chat.queue.notice = Some(PAUSED);
    }
}

pub(super) fn stop(s: &mut App) {
    // The stopped message may have reached a model or tool. Keep its durable claim for recovery.
    s.chat.queue.inflight = None;
    pause(s);
}

/// A question, permission card or proposed action must be answered by the user, never by a
/// message that happened to have been queued earlier. Free-form questions are conservatively
/// treated the same way.
fn asks(s: &App) -> bool {
    let Some(turn) = s.chat.thread.len().checked_sub(1) else {
        return false;
    };
    let (mine, words) = &s.chat.thread[turn];
    if *mine {
        return false;
    }
    bot_requests::asks(s, turn)
        || super::bot_do::proposal_waits(s, turn)
        || super::bot_do::document_waits(s, turn)
        || s.chat.halt.as_ref().is_some_and(|held| held.asks(s, turn))
        || s.chat
            .acts
            .iter()
            .any(|act| act.turn == turn && act.state == super::assistant_act::State::Pending)
        || s.chat
            .slots
            .iter()
            .any(|plan| plan.turn == turn && bot_calendar::awaits_review(plan))
        || s.chat
            .drafts
            .iter()
            .any(|draft| draft.turn == turn && bot_actions::awaits_review(draft))
        || words.contains('?')
        || words.contains('？')
        || bot_learn::awaits_lesson(s, words)
}

fn blocked(s: &App) -> bool {
    s.chat.history_locked || s.chat.busy() || s.chat.folding.is_some() || s.chat.learning.busy()
}

/// Only a known completed worker answer marks entries ready. Synchronous local commands
/// do not expose an explicit success result, so their claims require manual review.
pub(super) fn finished(s: &mut App, success: bool) {
    if !s.chat.queue.any() {
        return;
    }
    let success =
        success && s.chat.error.is_none() && s.chat.thread.last().is_some_and(|(mine, _)| !*mine);
    if let Some(id) = s.chat.queue.inflight.take() {
        // Only discard the original queued bytes after a known answer was written to
        // the exact conversation. A failed/aborted write leaves a recoverable claim.
        let expected = s
            .chat
            .queue
            .saved
            .messages
            .iter()
            .find(|m| m.id == id)
            .map(|m| m.chat);
        if !success || expected.is_none() || target(s) != expected {
            pause(s);
            s.chat.queue.notice = Some(CLAIMED);
            return;
        }
        let mut next = s.chat.queue.saved.clone();
        next.messages.retain(|m| m.id != id);
        if !commit(s, next) {
            return;
        }
    }
    if s.chat.queue.for_chat(s.chat.current).next().is_none() {
        return;
    }
    if !success {
        pause(s);
    } else if asks(s) {
        pause(s);
        s.chat.queue.notice = Some(WAITING_FOR_USER);
    } else if !s
        .chat
        .queue
        .for_chat(s.chat.current)
        .any(|m| matches!(m.state, State::Paused | State::Claimed))
    {
        edit_states(s, &[State::Waiting], State::Ready);
    }
}

/// Never navigate the visible page on behalf of a parked bot. It becomes ready as soon as
/// that bot finishes and sends on returning to the original chat.
pub(super) fn dispatch_ready(s: &mut App, tx: &mut Tx) -> bool {
    if s.page != Page::Assistant || !bot_view::chatting(s) || blocked(s) || s.chat.queue.locked {
        return false;
    }
    let Some(message) = s.chat.queue.for_chat(s.chat.current).next().cloned() else {
        return false;
    };
    if message.state != State::Ready {
        return false;
    }
    if s.chat.error.is_some() || asks(s) {
        pause(s);
        return true;
    }
    dispatch(s, tx, message)
}

fn dispatch(s: &mut App, tx: &mut Tx, message: Message) -> bool {
    if message.context != context(s) {
        pause(s);
        s.chat.queue.notice = Some(CONTEXT_CHANGED);
        return true;
    }
    // Durable claim: after a crash the record is recoverable, never automatically retried.
    let mut next = s.chat.queue.saved.clone();
    for item in &mut next.messages {
        if item.id == message.id {
            item.state = State::Claimed;
        } else if item.chat == message.chat && item.state == State::Ready {
            item.state = State::Waiting;
        }
    }
    if !commit(s, next) {
        return true;
    }
    s.chat.queue.inflight = Some(message.id);
    let draft = std::mem::replace(&mut s.chat.prompt, TextEdit::new(&message.prompt));
    let docs = std::mem::replace(&mut s.chat.docs, message.docs.clone());
    let turns = s.chat.thread.len();
    bot_learn::pasted(s, &message.prompt);
    assistant::ask(s, message.design);
    let accepted = s.chat.prompt.text.trim().is_empty()
        && s.chat.docs.is_empty()
        && (s.chat.busy() || s.chat.thread.len() > turns);
    s.chat.prompt = draft;
    s.chat.docs = docs;
    if accepted {
        if !s.chat.busy() {
            // Synchronous commands may report an error as ordinary text. Preserve the claim
            // and pause the queue rather than guessing that an external action succeeded.
            finished(s, false);
        }
        tx.scroll_to_bottom("chat-thread-scroll");
        // A local synchronous command may finish before another frame.
        tx.wake_after(std::time::Duration::from_millis(16));
    } else {
        // It may have had an effect (e.g. a local command). Keep the exact input for review.
        s.chat.queue.inflight = None;
        pause(s);
        s.chat.queue.notice = Some(CLAIMED);
    }
    true
}

fn resume(s: &mut App, tx: &mut Tx) {
    if blocked(s) || s.chat.queue.locked {
        return;
    }
    if asks(s) {
        s.chat.queue.notice = Some(WAITING_FOR_USER);
        return;
    }
    let Some(message) = s.chat.queue.for_chat(s.chat.current).next().cloned() else {
        return;
    };
    if message.state != State::Paused {
        return;
    }
    if message.context != context(s) {
        s.chat.queue.notice = Some(CONTEXT_CHANGED);
        return;
    }
    if edit_states(s, &[State::Paused, State::Waiting], State::Ready) {
        // Explicit Resume can move past a previous error or stop. The approval guard above
        // still applies, and ask clears the previous error in its normal way.
        dispatch(s, tx, message);
    }
}

fn remove(s: &mut App, id: u64) {
    if s.chat.queue.inflight == Some(id) {
        return;
    }
    let mut next = s.chat.queue.saved.clone();
    next.messages.retain(|m| m.id != id);
    commit(s, next);
}

/// Restore only without overwriting another draft. A claimed message is never sent directly.
fn restore(s: &mut App, id: u64) {
    if s.chat.queue.inflight == Some(id) {
        return;
    }
    if !s.chat.prompt.text.trim().is_empty() || !s.chat.docs.is_empty() {
        s.chat.queue.notice = Some("Finish your current draft before restoring a queued message.");
        return;
    }
    let Some(message) = s
        .chat
        .queue
        .saved
        .messages
        .iter()
        .find(|m| m.id == id)
        .cloned()
    else {
        return;
    };
    let same = Some(message.chat) == s.chat.current;
    let missing = !s.chat.chats.iter().any(|c| c.id == message.chat)
        && !s
            .chat
            .archived
            .iter()
            .any(|c| c["id"].as_i64() == Some(message.chat));
    // A single timeline has no archive/conversation drawer. Explicitly copying a prior
    // queue item to a draft preserves it without silently replaying or remapping it.
    if !same && !missing && (s.chat.history_locked || s.chat.chats.len()>1) {
        return;
    }
    if commit(s, {
        let mut next = s.chat.queue.saved.clone();
        if let Some(held) = next.messages.iter_mut().find(|m| m.id == id) {
            held.state = State::Claimed;
        }
        next
    }) {
        s.chat.prompt = TextEdit::new(&message.prompt);
        s.chat.prompt.focused = true;
        s.chat.docs = message.docs;
        s.chat.queue.notice = Some("Copied to draft. Remove the queued copy after sending.");
    }
}

pub(super) fn panel(s: &App, k: &Kit) -> Option<El> {
    let queue = &s.chat.queue;
    if !queue.any() && queue.notice.is_none() {
        return None;
    }
    let mut panel = col().w_full().gap(4.0).key("chat-queue");
    let held: Vec<_> = queue.for_chat(s.chat.current).collect();
    if !held.is_empty() {
        let first = held[0];
        let mut title = row().w_full().gap(6.0).center_y().child(
            text(t("Queued messages: {0}").replace("{0}", &held.len().to_string()))
                .font(face(12., 600.))
                .color(k.c.text_muted)
                .grow(1.)
                .w(0.)
                .truncate(),
        );
        if !blocked(s) && first.state == State::Paused && !queue.locked {
            title = title.child(
                btn(None, t("Resume"), Look::Outline, false, k)
                    .key("chat-queue-resume")
                    .on_press_tx(resume),
            );
        }
        panel = panel.child(title);
        let mut list = col().w_full().gap(3.0);
        for message in held {
            let id = message.id;
            let summary = if message.prompt.trim().is_empty() {
                t("Attached files").to_owned()
            } else {
                message
                    .prompt
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ")
            };
            let mut words = summary.chars().take(130).collect::<String>();
            if !message.docs.is_empty() {
                words.push_str(&format!(" · {} {}", message.docs.len(), t("files")));
            }
            let status = match message.state {
                State::Waiting | State::Ready => t("Queued"),
                State::Paused => t("Paused"),
                State::Claimed if queue.inflight == Some(id) => t("Working…"),
                State::Claimed => t("Review before retry"),
            };
            let mut item = row()
                .w_full()
                .h(32.)
                .center_y()
                .gap(6.)
                .child(
                    text(words)
                        .font(face(12., 400.))
                        .color(k.c.text_base)
                        .grow(1.)
                        .w(0.)
                        .truncate(),
                )
                .child(text(status).font(face(11., 400.)).color(k.c.text_muted));
            if matches!(message.state, State::Paused | State::Claimed)
                && !queue.locked
                && queue.inflight != Some(id)
            {
                item = item.child(
                    btn(None, t("Restore draft"), Look::Ghost, false, k)
                        .key(format!("chat-queue-restore-{id}"))
                        .on_press(move |s: &mut App| restore(s, id)),
                );
            }
            if !queue.locked && queue.inflight != Some(id) {
                item = item.child(
                    btn(None, t("Remove"), Look::Ghost, false, k)
                        .key(format!("chat-queue-remove-{id}"))
                        .on_press(move |s: &mut App| remove(s, id)),
                );
            }
            list = list.child(item);
        }
        panel = panel.child(list.max_h(106.).scroll(rune::ScrollSpec::default()));
        if first.state == State::Claimed && queue.inflight != Some(first.id) {
            panel = panel.child(
                text(t(CLAIMED))
                    .font(face(11., 400.))
                    .color(k.c.text_muted)
                    .wrap(),
            );
        }
    }
    let other = queue
        .saved
        .messages
        .iter()
        .filter(|m| Some(m.chat) != s.chat.current)
        .count();
    if other > 0 {
        panel = panel.child(
            text(
                t("{0} queued in other conversations. Open the original chat to manage them.")
                    .replace("{0}", &other.to_string()),
            )
            .font(face(11., 400.))
            .color(k.c.text_muted)
            .wrap(),
        );
        // A future history migration may replace old IDs. Recover explicitly, not by redirecting automatically.
        for message in queue.saved.messages.iter().filter(|m| {
            Some(m.chat) != s.chat.current
                && (s.chat.chats.len()<=1 || (!s.chat.chats.iter().any(|c| c.id == m.chat)
                && !s.chat.archived.iter().any(|c| c["id"].as_i64() == Some(m.chat))))
        }) {
            let id = message.id;
            panel = panel.child(
                row()
                    .w_full()
                    .gap(4.)
                    .center_y()
                    .child(
                        text(t("Original conversation unavailable"))
                            .font(face(11., 400.))
                            .color(k.c.text_muted)
                            .grow(1.)
                            .w(0.)
                            .truncate(),
                    )
                    .children((!queue.locked).then(|| {
                        btn(None, t("Restore draft"), Look::Ghost, false, k)
                            .key(format!("chat-queue-restore-{id}"))
                            .on_press(move |s: &mut App| restore(s, id))
                    }))
                    .children((!queue.locked).then(|| {
                        btn(None, t("Remove"), Look::Ghost, false, k)
                            .key(format!("chat-queue-remove-{id}"))
                            .on_press(move |s: &mut App| remove(s, id))
                    })),
            );
        }
    }
    if let Some(notice) = queue.notice {
        panel = panel.child(
            text(t(notice))
                .font(face(11., 400.))
                .color(k.c.text_muted)
                .wrap(),
        );
    }
    Some(panel)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pages::{assistant_make::Want, assistant_more, assistant_view, test_model as model};
    use std::sync::mpsc::channel;

    fn app(dir: &tempfile::TempDir) -> App {
        let mut app = crate::test_app(dir.path());
        bot_view::load(&mut app);
        assistant::load_chats(&mut app);
        bot_view::enter(&mut app, true);
        app.page = Page::Assistant;
        app
    }

    fn local_model(s: &mut App, base: &str) {
        for (key, value) in [
            ("provider.kind", "ollama"),
            ("provider.name", "QA"),
            ("provider.url", base),
            ("provider.model", "test"),
        ] {
            model::write(s, key, value);
        }
        model::give(s, 0, base, "test");
    }

    fn begin(s: &mut App) -> std::sync::mpsc::Sender<Result<assistant::Answer, String>> {
        s.chat.thread.push((true, "First request".into()));
        let (tx, rx) = channel();
        s.chat.waiting = Some((rx, Want::Chat));
        tx
    }

    fn put(s: &mut App, words: &str) {
        s.chat.prompt = TextEdit::new(words);
        assistant_view::ask_latest(s, &mut Tx::default(), false);
        assert!(s.chat.prompt.text.is_empty(), "{:?}", s.chat.queue.notice);
    }

    fn states(s: &App) -> Vec<State> {
        s.chat
            .queue
            .saved
            .messages
            .iter()
            .map(|m| m.state)
            .collect()
    }

    #[test]
    fn queued_local_context_keeps_current_draft_and_later_claims_without_model_or_write() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = app(&dir);
        let (base, inbox) = model::receiver();
        local_model(&mut s, &base);
        let first = begin(&mut s);
        put(&mut s, "show my tasks");
        put(&mut s, "Later private question");
        assert_eq!(states(&s), [State::Waiting, State::Waiting]);
        let path=dir.path().join("draft-only.txt");
        std::fs::write(&path,"PRIVATE_QUEUE_DRAFT").unwrap();
        s.chat.docs=vec![crate::pages::assistant_attach::read(&path).unwrap()];
        let draft_text=s.chat.docs[0].text.clone();
        s.chat.prompt=TextEdit::new("Unsent draft");
        let tasks=s.store.tasks.len();
        first.send(Ok(assistant::Answer::plain("First answer.".into()))).unwrap();
        model::settle(&mut s, |s| !s.chat.busy() && states(s) == [State::Claimed,State::Paused]);
        assert!(bot_view::chatting(&s), "queued explicit local read must remain in the same chat");
        assert_eq!(states(&s),[State::Claimed,State::Paused]);
        assert_eq!(s.chat.prompt.text,"Unsent draft");
        assert_eq!(s.chat.docs[0].text,draft_text);
        assert_eq!(s.store.tasks.len(),tasks);
        assert!(!s.chat.thread.iter().any(|(_,t)|t.contains("PRIVATE_QUEUE_DRAFT")));
        model::nothing(&inbox);
        assert!(bot_view::chatting(&s));
        assert_eq!(states(&s),[State::Claimed,State::Paused]);
        assert_eq!(s.chat.prompt.text,"Unsent draft");
        assert_eq!(s.chat.docs[0].text,draft_text);
        model::nothing(&inbox);
    }

    #[test]
    fn send_waits_then_drains_fifo_without_overwriting_the_new_draft() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = app(&dir);
        let (base, inbox) = model::receiver();
        local_model(&mut s, &base);
        let first = begin(&mut s);
        put(&mut s, "Hello second");
        put(&mut s, "Hello third");
        assert_eq!(states(&s), [State::Waiting, State::Waiting]);
        assert_eq!(s.chat.thread.len(), 1);
        model::nothing(&inbox);
        s.chat.prompt = TextEdit::new("Unsent fourth");
        first
            .send(Ok(assistant::Answer::plain("First answer.".into())))
            .unwrap();
        model::settle(&mut s, |s| s.chat.queue.inflight == Some(1));
        let second = model::next(&inbox);
        assert!(second.prompt().contains("Hello second"));
        assert!(!second.prompt().contains("Hello third"));
        second.reply.send("Second answer.".into()).unwrap();
        model::settle(&mut s, |s| s.chat.queue.inflight == Some(2));
        let third = model::next(&inbox);
        assert!(third.prompt().contains("Hello third"));
        model::answer(&mut s, &third, "Third answer.");
        assert!(!s.chat.queue.any());
        assert_eq!(s.chat.prompt.text, "Unsent fourth");
        assert_eq!(s.chat.thread.iter().filter(|(mine, _)| *mine).count(), 3);
        model::nothing(&inbox);
    }

    #[test]
    fn queued_yes_cannot_answer_a_question_and_stop_or_error_pauses() {
        for reply in [
            Ok(assistant::Answer::plain("Approve this action?".into())),
            Err("offline".into()),
        ] {
            let dir = tempfile::tempdir().unwrap();
            let mut s = app(&dir);
            let first = begin(&mut s);
            put(&mut s, "iya");
            first.send(reply).unwrap();
            assistant::poll_chat(&mut s, &mut Tx::default());
            assert_eq!(states(&s), [State::Paused]);
            assert!(!s.chat.busy());
            assert!(!s.chat.thread.iter().any(|(_, words)| words == "iya"));
        }
        let dir = tempfile::tempdir().unwrap();
        let mut s = app(&dir);
        let _work = begin(&mut s);
        put(&mut s, "keep this");
        assistant::stop(&mut s);
        assert_eq!(states(&s), [State::Paused]);
        remove(&mut s, 1);
        assert!(!s.chat.queue.any());
    }

    #[test]
    fn an_explicit_resume_after_stop_dispatches_the_saved_message() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = app(&dir);
        let (base, inbox) = model::receiver();
        local_model(&mut s, &base);
        let _work = begin(&mut s);
        put(&mut s, "Hello after stop");
        assistant::stop(&mut s);
        assert_eq!(states(&s), [State::Paused]);
        model::nothing(&inbox);
        resume(&mut s, &mut Tx::default());
        let sent = model::next(&inbox);
        assert!(sent.prompt().contains("Hello after stop"));
        model::answer(&mut s, &sent, "Resumed.");
        assert!(!s.chat.queue.any());
    }

    #[test]
    fn prequeued_yes_cannot_approve_a_real_routine_card() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = app(&dir);
        let (base, inbox) = model::receiver();
        local_model(&mut s, &base);
        model::submit(
            &mut s,
            "ingetin gue tiap kamis jam 8 soal bahan yang harus dibeli hari itu, info cuaca, harga cabai, harga beras dll ya",
        );
        let first = model::next(&inbox);
        put(&mut s, "iya");
        first.reply.send(concat!("Siap, gue bisa siapkan pengingat.\n\n",
            "```vestra\n",
            r#"{"do":"routine","title":"Belanja Kamis","topics":["Bahan yang perlu dibeli hari itu","Cuaca","Harga cabai","Harga beras"],"days":["thu"],"time":"08:00","search":["cuaca Malang hari ini","harga cabai","harga beras"],"workspace":true}"#,
            "\n```").into()).unwrap();
        model::settle(&mut s, |s| !s.chat.busy());
        assert!(bot_requests::asks(&s, s.chat.thread.len() - 1));
        assert_eq!(states(&s), [State::Paused]);
        assert!(s.bot_ui.fleet.jobs.is_empty());
        resume(&mut s, &mut Tx::default());
        assert_eq!(states(&s), [State::Paused]);
        assert!(s.bot_ui.fleet.jobs.is_empty());
        model::nothing(&inbox);
    }

    #[test]
    fn prequeued_yes_cannot_accept_a_saved_learning_prompt() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = app(&dir);
        let first = begin(&mut s);
        put(&mut s, "iya");
        let question = "Say yes to keep this as a habit.";
        let fleet = &s.bot_ui.fleet;
        s.store
            .write(|db| {
                fleet.open_lesson(
                    db,
                    0,
                    &[],
                    question,
                    chrono::Local::now().timestamp_millis(),
                )
            })
            .unwrap();
        first
            .send(Ok(assistant::Answer::plain(question.into())))
            .unwrap();
        assistant::poll_chat(&mut s, &mut Tx::default());
        assert!(bot_learn::awaits_lesson(&s, question));
        assert_eq!(states(&s), [State::Paused]);
        resume(&mut s, &mut Tx::default());
        assert_eq!(states(&s), [State::Paused]);
        assert!(bot_learn::awaits_lesson(&s, question));
    }

    #[test]
    fn queued_attachment_belongs_to_original_chat_and_survives_restart() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = app(&dir);
        let _work = begin(&mut s);
        s.chat.docs.push(Doc {
            name: "fixture.txt".into(),
            text: "exact fixture".into(),
            image: None,
            source: None,
        });
        put(&mut s, "attachment message");
        let original = s.chat.current.unwrap();
        assistant::stop(&mut s);
        assistant_view::new_chat(&mut s);
        s.chat.thread.push((true, "Another chat".into()));
        assistant::save_chats(&mut s);
        let other = s.chat.current.unwrap();
        assert_ne!(original, other);
        assert_eq!(s.chat.queue.count(other), 0);
        assert_eq!(s.chat.queue.count(original), 1);
        assistant::poll_chat(&mut s, &mut Tx::default());
        assert_eq!(s.chat.thread.len(), 1);
        drop(s);
        let mut s = app(&dir);
        assert_eq!(states(&s), [State::Paused]);
        assert_ne!(s.chat.current, Some(original));
        assert_eq!(s.chat.chats.len(),1);
        assert_eq!(s.chat.queue.saved.messages[0].chat, original);
        assert_eq!(s.chat.queue.count(s.chat.current.unwrap()),0);
        restore(&mut s, 1);
        assert_eq!(s.chat.prompt.text, "attachment message");
        assert_eq!(s.chat.docs[0].text, "exact fixture");
        assert_eq!(states(&s), [State::Claimed]);
        drop(s);
        let s = app(&dir);
        assert_eq!(states(&s), [State::Claimed]);
        assert_eq!(s.chat.queue.saved.messages[0].docs[0].text, "exact fixture");
    }

    #[test]
    fn an_archived_prerelease_queue_is_recoverable_as_review_only_draft() {
        let dir=tempfile::tempdir().unwrap();
        let mut s=app(&dir);
        let _work=begin(&mut s);
        put(&mut s,"queued before archive");
        let original=s.chat.current.unwrap();
        assistant::stop(&mut s);
        let raw=s.store.setting(assistant::CHATS).unwrap();
        let mut data:serde_json::Value=serde_json::from_str(&raw).unwrap();
        let archived=data["chats"].as_array_mut().unwrap().remove(0);
        assert_eq!(archived["id"].as_i64(),Some(original));
        data["archived"]=serde_json::json!([archived]);
        data["chats"]=serde_json::json!([{"id":original+1,"title":"Current","turns":[[true,"current question"],[false,"current answer"]]}]);
        data["current"]=serde_json::json!(original+1);
        s.store.write(|db|vestra_core::write_setting(db,assistant::CHATS,&data.to_string())).unwrap();
        drop(s);
        let mut s=app(&dir);
        assert_eq!(states(&s),[State::Paused]);
        assert_eq!(s.chat.current,Some(original+1));
        assistant::poll_chat(&mut s,&mut Tx::default());
        assert!(!s.chat.busy());
        assert!(!s.chat.thread.iter().any(|(_,w)|w=="queued before archive"));
        restore(&mut s,1);
        assert_eq!(s.chat.prompt.text,"queued before archive");
        assert_eq!(states(&s),[State::Claimed]);
        assert_eq!(s.chat.archived[0]["id"].as_i64(),Some(original));
    }

    #[test]
    fn interrupted_queued_delivery_retains_exact_input_without_replay() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = app(&dir);
        let (base, inbox) = model::receiver();
        local_model(&mut s, &base);
        let first = begin(&mut s);
        put(&mut s, "Hello from queue");
        first
            .send(Ok(assistant::Answer::plain("First answer.".into())))
            .unwrap();
        model::settle(&mut s, |s| s.chat.queue.inflight == Some(1));
        let held = model::next(&inbox);
        assert!(held.prompt().contains("Hello from queue"));
        assert_eq!(states(&s), [State::Claimed]);
        drop(s);
        // The provider has received the message, but the app was closed before its answer.
        let mut s = app(&dir);
        assistant::poll_chat(&mut s, &mut Tx::default());
        assert_eq!(states(&s), [State::Claimed]);
        assert_eq!(s.chat.queue.saved.messages[0].prompt, "Hello from queue");
        assert!(!s.chat.busy());
        model::nothing(&inbox);
    }

    #[test]
    fn parked_answer_readies_only_its_original_bot() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = app(&dir);
        let (base, inbox) = model::receiver();
        local_model(&mut s, &base);
        let bot = bot_view::change(&mut s, |fleet, db| {
            fleet.add(db, "Other bot".into(), "".into())
        })
        .unwrap();
        let first = begin(&mut s);
        put(&mut s, "Hello second");
        let original = s.chat.current;
        assistant::switch_bot(&mut s, bot);
        first
            .send(Ok(assistant::Answer::plain("First answer.".into())))
            .unwrap();
        assistant::poll_chat(&mut s, &mut Tx::default());
        assert!(!s.chat.queue.any());
        assert!(s.chat.thread.is_empty());
        assert_eq!(
            s.bot_ui.parked[&0].queue.saved.messages[0].state,
            State::Ready
        );
        model::nothing(&inbox);
        assistant::switch_bot(&mut s, 0);
        assistant::poll_chat(&mut s, &mut Tx::default());
        assert_eq!(s.chat.current, original);
        let second = model::next(&inbox);
        model::answer(&mut s, &second, "Second answer.");
        assert!(!s.chat.queue.any());
    }
    #[test]
    fn prequeued_yes_cannot_approve_an_exact_workspace_proposal() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = app(&dir);
        let (base, inbox) = model::receiver();
        local_model(&mut s, &base);
        model::submit(&mut s, "Buat task untuk tindak lanjut SSO");
        let first = model::next(&inbox);
        put(&mut s, "iya");
        first.reply.send(concat!("Review below.\n", "~~~vestra\n",
            r#"{"do":"task","title":"Review SSO","priority":"high","about":"Check logs"}"#,"\n~~~").into()).unwrap();
        model::settle(&mut s, |s| !s.chat.busy());
        assert!(super::super::bot_do::proposal_waits(&s, s.chat.thread.len() - 1));
        assert_eq!(states(&s), [State::Paused]);
        assert!(s.store.tasks.is_empty());
        resume(&mut s, &mut Tx::default());
        assert_eq!(states(&s), [State::Paused]);
        assert!(s.store.tasks.is_empty());
        model::nothing(&inbox);
    }



    #[test]
    fn document_review_pauses_prequeued_yes_and_cancel_never_saves() {
        use crate::pages::bot_do::{self, Kind};
        let dir = tempfile::tempdir().unwrap();
        let mut s = app(&dir);
        let (base, inbox) = model::receiver();
        local_model(&mut s, &base);
        s.store.write(|db| vestra_core::create_project(db, "Launch".into(), String::new(), None)).unwrap();
        let notes = s.store.notes.len();
        model::submit(&mut s, "Buat BRD untuk project Launch");
        let first = model::next(&inbox);
        put(&mut s, "iya");
        first.reply.send(concat!("Sudah disimpan.\n~~~vestra\n",
            r##"{"do":"note","title":"Draft to cancel","project":"Launch","body":"# Draft\n\n- R-01 Test requirement"}"##,"\n~~~").into()).unwrap();
        model::settle(&mut s, |s| !s.chat.busy());
        let turn = s.chat.thread.len()-1;
        assert!(bot_do::document_waits(&s, turn));
        assert_eq!(states(&s), [State::Paused]);
        assert_eq!(s.store.notes.len(), notes);
        resume(&mut s, &mut Tx::default());
        assert_eq!(states(&s), [State::Paused]);
        model::nothing(&inbox);
        let draft = s.chat.deeds.iter().find_map(|d| match &d.kind { Kind::DocumentDraft(draft) if d.turn==turn => Some(draft.as_ref().clone()), _ => None }).unwrap();
        let chat=s.chat.current; let bot=s.bot_ui.active;
        bot_do::document_decide(&mut s, turn, 0, chat, bot, &draft, false);
        assert!(!bot_do::document_waits(&s, turn));
        assert_eq!(s.store.notes.len(), notes);
        assert!(!super::super::bot_documents::deliver(&mut s, turn));
        assistant::load_chats(&mut s);
        assert_eq!(s.store.notes.len(), notes);
        assert_eq!(states(&s), [State::Paused]);
        model::nothing(&inbox);
    }
}
