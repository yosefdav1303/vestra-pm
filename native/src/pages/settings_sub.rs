//! Settings → AI provider: the account behind each card. One press of Connect downloads the
//! provider's official connector, opens its sign-in page and reads its models. The connector
//! is kept current afterwards, so new models arrive by themselves.

use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use rune::{TextEdit, Tx};

use super::ai::{self, MAKERS};
use crate::acp::{self, AiModel, AiStatus, errors};
use crate::i18n::t;
use crate::{App, Page};

/// What `ai.choice` holds when a card answers through its account.
pub const VIA: &str = ":subscription";
/// Whether a newer connector is downloaded without asking.
pub(super) const UPDATES: &str = "ai.updates";

const DAY: i64 = 24 * 60 * 60;
const WEEK: i64 = 7 * DAY;
/// Models read longer ago than this are read again when someone looks at them.
pub(super) const FRESH: Duration = Duration::from_secs(60 * 60);
/// The daily look leaves the first minute after opening to the user. Window tests run shorter.
const SETTLE: Duration = Duration::from_secs(if cfg!(feature = "dev-install") { 2 } else { 60 });
/// When the look is tried again because a bot was answering or a sign-in was not known yet.
const RETRY: Duration = Duration::from_secs(if cfg!(feature = "dev-install") { 2 } else { 30 });

/// Whether the connector holds a signed-in account.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) enum Sign {
    #[default]
    Unknown,
    Checking,
    In,
    Out,
    Failed,
}

/// What the computer says about one provider's connector right now.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Seen {
    pub installed: bool,
    /// An earlier download was cut short.
    pub half: bool,
    pub detected: bool,
    pub supported: bool,
    pub needs_node: bool,
    pub connecting: bool,
    /// A newer version is on its way while this one keeps answering.
    pub renewing: bool,
    pub downloading: bool,
    pub percent: Option<u8>,
    pub signing_in: bool,
    pub waiting: bool,
    pub url: Option<String>,
}

impl Seen {
    fn busy(&self) -> bool {
        self.connecting || self.renewing
    }
}

/// One provider's account, as its card shows it.
#[derive(Default)]
pub(super) struct Account {
    pub seen: Seen,
    pub sign: Sign,
    pub models: Vec<AiModel>,
    current: String,
    /// Models that were not offered the last time the list was read.
    new: Vec<String>,
    read: Option<Instant>,
    /// What went wrong last, and the program's own words when nothing better is known.
    pub trouble: Option<(String, Option<String>)>,
    pub details: bool,
    pub news: Option<String>,
    /// A newer version waits for a press or for next week.
    pub waiting: bool,
    pub redirect: TextEdit,
}

#[derive(Default)]
pub struct Subs {
    accounts: [Account; 3],
    shown: bool,
    next_look: Option<Instant>,
}

impl Subs {
    pub(super) fn account(&self, index: usize) -> &Account {
        &self.accounts[index]
    }

    /// Whether it is clear if this account is signed in. A check that failed, such as one
    /// without internet, leaves that open.
    pub fn known(&self, index: usize) -> bool {
        matches!(self.accounts[index].sign, Sign::In | Sign::Out)
    }

    /// Models the signed-in account offers, when the last check reported them.
    pub fn models(&self, index: usize) -> &[AiModel] {
        &self.accounts[index].models
    }

    /// The model the connector itself is on, used until the user picks one.
    pub fn current(&self, index: usize) -> &str {
        &self.accounts[index].current
    }

    pub fn is_new(&self, index: usize, model: &str) -> bool {
        self.accounts[index].new.iter().any(|id| id == model)
    }
}

pub(super) fn account(s: &mut App, index: usize) -> &mut Account {
    &mut s.set.ai.subs.accounts[index]
}

/// What a look for a newer connector came to.
enum Found {
    /// The newest one is in use. The button also reads the models again.
    Newest(Option<AiStatus>),
    Waiting,
    Renewed(AiStatus),
    /// This release did not work here, so the old one stays.
    Refused(String),
}

enum Reply {
    Connected(Result<AiStatus, String>),
    Read(Result<AiStatus, String>),
    Looked(bool, Result<Found, String>),
    Redirect(Result<u16, String>),
}

static REPLIES: Mutex<Vec<(usize, Reply)>> = Mutex::new(Vec::new());

pub fn root() -> Option<PathBuf> {
    // Tests must not start the connectors of whoever runs them.
    if cfg!(test) {
        return Some(std::env::temp_dir().join("vestra-test-without-ai"));
    }
    crate::store::app_data_dir().map(|dir| dir.join("ai"))
}

/// The card an account choice names.
pub fn chosen(choice: &str) -> Option<usize> {
    let id = choice.strip_suffix(VIA)?;
    MAKERS.iter().position(|maker| maker.id == id)
}

fn look(index: usize) -> Seen {
    let id = MAKERS[index].id;
    let Some(root) = root() else {
        return Seen::default();
    };
    let connecting = acp::connecting(id);
    let renewing = acp::renewing(id);
    let signing_in = acp::signing_in(id);
    let prompt = signing_in.then(|| acp::sign_in_prompt(id));
    let installed = acp::installed(&root, id);
    Seen {
        installed: installed || renewing,
        half: !installed && !connecting && acp::half_installed(&root, id),
        detected: acp::detected(id),
        supported: acp::supported(id),
        needs_node: id != "antigravity" && !acp::has_node(),
        connecting,
        renewing,
        downloading: acp::installing(id),
        percent: acp::install_percent(id),
        signing_in,
        waiting: prompt.as_ref().is_some_and(|prompt| prompt.waiting),
        url: prompt.and_then(|prompt| prompt.url),
    }
}

fn work(index: usize, job: impl FnOnce(PathBuf, &'static str) -> Reply + Send + 'static) {
    let run = move || {
        let reply = match root() {
            Some(root) => job(root, MAKERS[index].id),
            None => Reply::Connected(Err("No workspace folder found".to_owned())),
        };
        if let Ok(mut replies) = REPLIES.lock() {
            replies.push((index, reply));
        }
        super::focus::wake_windows();
    };
    if let Err(error) = std::thread::Builder::new()
        .name("ai-agent".into())
        .spawn(run)
        && let Ok(mut replies) = REPLIES.lock()
    {
        replies.push((index, Reply::Connected(Err(error.to_string()))));
    }
}

fn check(s: &mut App, index: usize) {
    let held = account(s, index);
    held.read = Some(Instant::now());
    if held.sign != Sign::In {
        held.sign = Sign::Checking;
    }
    work(index, |root, id| Reply::Read(acp::status(&root, id)));
}

pub(super) fn connect(s: &mut App, index: usize) {
    let Some(slot) = acp::begin(MAKERS[index].id, false) else {
        return fail(s, index, errors::BUSY);
    };
    let held = account(s, index);
    held.trouble = None;
    held.news = None;
    held.details = false;
    held.seen.connecting = true;
    work(index, move |root, _| {
        Reply::Connected(acp::connect(&root, &slot))
    });
}

pub(super) fn cancel(s: &mut App, index: usize) {
    acp::cancel(MAKERS[index].id);
    account(s, index).seen = look(index);
}

/// Opening or copying the page is the answer the connector waits for.
fn opened(s: &App, index: usize) {
    if s.set.ai.subs.account(index).seen.waiting {
        acp::finish_sign_in(MAKERS[index].id);
    }
}

pub(super) fn open_page(s: &mut App, index: usize) {
    let Some(url) = account(s, index).seen.url.clone() else {
        return;
    };
    match acp::open_page(&url) {
        Ok(()) => opened(s, index),
        Err(error) => fail(s, index, &error),
    }
}

pub(super) fn copy_page(s: &mut App, tx: &mut Tx, index: usize) {
    let Some(url) = account(s, index).seen.url.clone() else {
        return;
    };
    tx.copy(url);
    opened(s, index);
    account(s, index).news = Some(t("Sign-in link copied").to_owned());
}

pub(super) fn send_redirect(s: &mut App, index: usize) {
    let url = account(s, index).redirect.text.trim().to_owned();
    if !url.is_empty() {
        work(index, move |_, _| {
            Reply::Redirect(acp::deliver_auth_redirect(&url))
        });
    }
}

fn setting(kind: &str, index: usize) -> String {
    format!("ai.{kind}.{}", MAKERS[index].id)
}

fn time_of(s: &App, kind: &str, index: usize) -> i64 {
    s.store
        .setting(&setting(kind, index))
        .and_then(|at| at.parse().ok())
        .unwrap_or(0)
}

/// A clock that was set back must not stop the looks for good.
fn due(now: i64, last: i64, every: i64) -> bool {
    now - last >= every || last > now
}

/// Asks for a newer connector. `asked` means the user pressed the button, which downloads it
/// right away; otherwise that happens at most once a week and never twice for the same one.
pub(super) fn look_for_newer(s: &mut App, index: usize, asked: bool) {
    let now = chrono::Local::now().timestamp();
    super::settings_ai::write(s, &setting("looked", index), &now.to_string());
    let automatic =
        super::settings::on(s, UPDATES, true) && due(now, time_of(s, "renewed", index), WEEK);
    let refused = s.store.setting(&setting("refused", index));
    let held = account(s, index);
    held.news = asked.then(|| t("Looking for new models…").to_owned());
    if asked {
        held.trouble = None;
    }
    work(index, move |root, id| {
        let newer = acp::newer(&root, id);
        let found = newer.and_then(|newer| match newer {
            Some(release) if asked || automatic && refused.as_ref() != Some(&release) => {
                let slot = acp::begin(id, true).ok_or(errors::BUSY)?;
                super::focus::wake_windows();
                match acp::renew(&root, &slot, &release) {
                    Ok(status) => Ok(Found::Renewed(status)),
                    Err(error) if error == errors::KEPT => Ok(Found::Refused(release)),
                    Err(error) => Err(error),
                }
            }
            Some(release) if refused.as_ref() != Some(&release) => Ok(Found::Waiting),
            _ if asked => acp::status(&root, id).map(|status| Found::Newest(Some(status))),
            _ => Ok(Found::Newest(None)),
        });
        Reply::Looked(asked, found)
    });
}

/// Names of the models in `after` that `before` did not have. A first list holds no news.
fn added<'a>(before: &[AiModel], after: &'a [AiModel]) -> Vec<&'a AiModel> {
    let known = |model: &&AiModel| !before.iter().any(|held| held.id == model.id);
    if before.is_empty() {
        return Vec::new();
    }
    after.iter().filter(known).collect()
}

/// Takes over what the connector says. Returns the names of models that are new.
fn take(s: &mut App, index: usize, status: AiStatus) -> Vec<String> {
    let held = account(s, index);
    held.read = Some(Instant::now());
    held.trouble = None;
    held.sign = if status.signed_in {
        Sign::In
    } else {
        Sign::Out
    };
    let new = added(&held.models, &status.models);
    let names: Vec<String> = new.iter().map(|model| model.name.clone()).collect();
    if !new.is_empty() {
        held.new = new.iter().map(|model| model.id.clone()).collect();
        held.news = Some(t("New models: {0}").replace("{0}", &names.join(", ")));
    }
    held.models = status.models;
    held.current = status.current;
    super::settings_ai::name_route(s);
    names
}

fn fail(s: &mut App, index: usize, error: &str) {
    let (words, detail) = errors::plain(error);
    let held = account(s, index);
    held.trouble = Some((t(words).to_owned(), detail));
    held.details = false;
}

fn land(s: &mut App, index: usize, reply: Reply) {
    match reply {
        Reply::Connected(Ok(status)) => {
            take(s, index, status);
            let id = format!("{}{VIA}", MAKERS[index].id);
            let words = if super::settings_ai::choose_first(s, &id) {
                "Every bot can use it now."
            } else {
                "Press Make default if every bot should use it."
            };
            account(s, index).news = Some(t(words).to_owned());
        }
        Reply::Connected(Err(error)) if error == errors::CANCELLED => {}
        Reply::Connected(Err(error)) => fail(s, index, &error),
        Reply::Read(Ok(status)) => {
            take(s, index, status);
        }
        // A list that cannot be read again says nothing about the account.
        Reply::Read(Err(error)) => {
            if account(s, index).sign != Sign::In {
                account(s, index).sign = Sign::Failed;
                fail(s, index, &error);
            }
        }
        Reply::Looked(asked, found) => land_look(s, index, asked, found),
        Reply::Redirect(Ok(code)) if code < 400 => {
            account(s, index).redirect = TextEdit::new("");
        }
        Reply::Redirect(_) => fail(
            s,
            index,
            "That address did not work. Copy the whole address and try again.",
        ),
    }
}

fn land_look(s: &mut App, index: usize, asked: bool, found: Result<Found, String>) {
    let now = chrono::Local::now().timestamp().to_string();
    let words = match found {
        Ok(Found::Renewed(status)) => {
            super::settings_ai::write(s, &setting("renewed", index), &now);
            account(s, index).waiting = false;
            if !take(s, index, status).is_empty() {
                return;
            }
            "Updated to the newest version."
        }
        Ok(Found::Newest(status)) => {
            account(s, index).waiting = false;
            if status.is_some_and(|status| !take(s, index, status).is_empty()) {
                return;
            }
            "You have the newest models."
        }
        Ok(Found::Waiting) => {
            account(s, index).waiting = true;
            return;
        }
        Ok(Found::Refused(release)) => {
            super::settings_ai::write(s, &setting("renewed", index), &now);
            super::settings_ai::write(s, &setting("refused", index), &release);
            account(s, index).waiting = false;
            errors::KEPT
        }
        Err(error) if error == errors::CANCELLED => {
            account(s, index).news = None;
            return;
        }
        Err(error) if error == errors::REGISTRY || errors::offline(&error) => errors::REGISTRY,
        Err(error) if errors::plain(&error).0 == errors::OFFLINE => errors::REGISTRY,
        Err(_) => errors::KEPT,
    };
    if asked {
        account(s, index).news = Some(t(words).to_owned());
    }
}

/// Whether the reader is looking at models: the AI page of Settings, or the chat.
pub(super) fn shown(s: &App) -> bool {
    s.page == Page::Assistant || s.page == Page::Settings && s.set.section == super::settings::AI
}

/// Once a day, each connected provider is asked for a newer connector.
fn watch(s: &mut App, tx: &mut Tx) {
    let now = Instant::now();
    let next = *s.set.ai.subs.next_look.get_or_insert(now + SETTLE);
    if now < next {
        tx.wake_after(next - now);
        return;
    }
    if s.chat.busy() {
        s.set.ai.subs.next_look = Some(now + RETRY);
        tx.wake_after(RETRY);
        return;
    }
    let clock = chrono::Local::now().timestamp();
    let mut unsure = false;
    for index in 0..MAKERS.len() {
        let seen = look(index);
        if !seen.installed || seen.busy() || !due(clock, time_of(s, "looked", index), DAY) {
            continue;
        }
        match s.set.ai.subs.account(index).sign {
            Sign::In => look_for_newer(s, index, false),
            // The sign-in is only known after the connector answers, also when no page asks.
            Sign::Unknown => {
                check(s, index);
                unsure = true;
            }
            Sign::Checking => unsure = true,
            // Without a connection this comes round again in an hour.
            Sign::Failed => check(s, index),
            Sign::Out => {}
        }
    }
    let wait = if unsure { RETRY } else { FRESH };
    s.set.ai.subs.next_look = Some(now + wait);
    tx.wake_after(wait);
}

/// Lands finished work and follows a connection or an update while one runs.
pub fn tick_ai(s: &mut App, tx: &mut Tx) -> bool {
    let saved = super::settings_ai::tick_custom_save(s, tx);
    let replies = REPLIES
        .lock()
        .map(|mut replies| std::mem::take(&mut *replies))
        .unwrap_or_default();
    let mut changed = saved || !replies.is_empty();
    for (index, reply) in replies {
        land(s, index, reply);
    }
    watch(s, tx);
    let shown = shown(s);
    let opened = shown && !s.set.ai.subs.shown;
    s.set.ai.subs.shown = shown;
    let accounts = &s.set.ai.subs.accounts;
    // An update begins inside its thread, so the cards alone do not know about it yet.
    let busy = acp::working() || accounts.iter().any(|held| held.seen.busy());
    let old = |held: &Account| held.read.is_none_or(|at| at.elapsed() > FRESH);
    let stale = shown
        && accounts
            .iter()
            .any(|held| held.sign == Sign::In && old(held));
    if !(changed || busy || opened || stale) {
        return false;
    }
    for index in 0..MAKERS.len() {
        let seen = look(index);
        let held = account(s, index);
        if seen != held.seen {
            held.seen = seen;
            changed = true;
        }
        let ready = held.seen.installed && !held.seen.busy();
        let wanted = match held.sign {
            Sign::Unknown => true,
            Sign::Failed => opened,
            Sign::In => shown && old(held),
            Sign::Checking | Sign::Out => false,
        };
        if ready && wanted {
            check(s, index);
            changed = true;
        }
    }
    let accounts = &s.set.ai.subs.accounts;
    if accounts.iter().any(|held| held.seen.busy()) {
        tx.wake_at(tx.clock() + 0.5);
    }
    changed
}

/// Whether bots can answer through this card's account.
pub fn signed(s: &App, index: usize) -> bool {
    let held = s.set.ai.subs.account(index);
    held.seen.installed && held.sign == Sign::In
}

/// The model bots start with on this account: the picked one, else the connector's own.
pub(super) fn picked(s: &App, index: usize) -> String {
    s.store
        .setting(&ai::subscription_model_setting(MAKERS[index].id))
        .filter(|model| !model.is_empty())
        .unwrap_or_else(|| s.set.ai.subs.current(index).to_owned())
}

#[cfg(test)]
#[path = "settings_sub_tests.rs"]
mod tests;
