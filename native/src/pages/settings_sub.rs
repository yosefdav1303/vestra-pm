//! Settings → AI provider: the subscription way of each card. Installs the provider's
//! official agent, signs in through the browser, and lets Assistant answer with the account.

use std::path::PathBuf;
use std::sync::Mutex;

use rune::{El, TextEdit, Tx, col, icon, row, text};
use rune_kit::Kit;

use super::ai::MAKERS;
use super::parts::{Look, btn, face};
use crate::i18n::t;
use crate::{App, acp, ui};

/// What `ai.choice` holds when a card answers through its subscription.
pub const VIA: &str = ":subscription";

/// The agent's name and download size, as the card words them.
const AGENTS: [(&str, &str); 3] = [
    ("Codex", "450 MB"),
    ("Claude Agent", "460 MB"),
    (
        "Google Antigravity",
        if cfg!(windows) { "105 MB" } else { "275 MB" },
    ),
];

/// Whether the agent holds a signed-in account.
#[derive(Clone, Debug, Default, PartialEq)]
enum Sign {
    #[default]
    Unknown,
    Checking,
    In,
    Out,
    Failed(String),
}

/// What the computer says about one provider's agent right now.
#[derive(Clone, Debug, Default, PartialEq)]
struct Seen {
    installed: bool,
    detected: bool,
    installing: bool,
    percent: Option<u8>,
    signing_in: bool,
    supported: bool,
    needs_node: bool,
    url: Option<String>,
    waiting: bool,
}

pub struct Subs {
    seen: [Seen; 3],
    sign: [Sign; 3],
    models: [Vec<acp::AiModel>; 3],
    current: [String; 3],
    redirect: [TextEdit; 3],
    looked: bool,
}

impl Default for Subs {
    fn default() -> Self {
        Subs {
            seen: Default::default(),
            sign: Default::default(),
            models: std::array::from_fn(|_| Vec::new()),
            current: std::array::from_fn(|_| String::new()),
            redirect: std::array::from_fn(|_| TextEdit::new("")),
            looked: false,
        }
    }
}

impl Subs {
    /// Whether the sign-in check has answered for this card.
    pub fn known(&self, index: usize) -> bool {
        !matches!(self.sign[index], Sign::Unknown | Sign::Checking)
    }

    /// Models the signed-in agent offers, when the last check reported them.
    pub fn models(&self, index: usize) -> &[acp::AiModel] {
        &self.models[index]
    }

    /// The model the agent itself is on, used until the user picks one.
    pub fn current(&self, index: usize) -> &str {
        &self.current[index]
    }
}

enum Reply {
    Status(Result<acp::AiStatus, String>),
    Installed(Result<(), String>),
    Login(Result<(), String>),
    Redirect(Result<u16, String>),
}

static REPLIES: Mutex<Vec<(usize, Reply)>> = Mutex::new(Vec::new());

pub fn root() -> Option<PathBuf> {
    crate::store::app_data_dir().map(|dir| dir.join("ai"))
}

/// The card a subscription choice names.
pub fn chosen(choice: &str) -> Option<usize> {
    let id = choice.strip_suffix(VIA)?;
    MAKERS.iter().position(|maker| maker.id == id)
}

fn look(index: usize) -> Seen {
    let id = MAKERS[index].id;
    let Some(root) = root() else {
        return Seen::default();
    };
    let installing = acp::installing(id);
    let signing_in = acp::signing_in(id);
    let prompt = signing_in.then(|| acp::sign_in_prompt(id));
    Seen {
        installed: !installing && acp::installed(&root, id),
        detected: acp::detected(id),
        installing,
        percent: acp::install_percent(id),
        signing_in,
        supported: acp::supported(id),
        needs_node: id != "antigravity" && !acp::has_node(),
        waiting: prompt.as_ref().is_some_and(|prompt| prompt.waiting),
        url: prompt.and_then(|prompt| prompt.url),
    }
}

fn work(index: usize, job: impl FnOnce(PathBuf, &'static str) -> Reply + Send + 'static) {
    let run = move || {
        let reply = match root() {
            Some(root) => job(root, MAKERS[index].id),
            None => Reply::Status(Err("No workspace folder found".to_owned())),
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
        replies.push((index, Reply::Status(Err(error.to_string()))));
    }
}

fn check(s: &mut App, index: usize) {
    s.set.ai.subs.sign[index] = Sign::Checking;
    work(index, |root, id| Reply::Status(acp::status(&root, id)));
}

fn install(s: &mut App, index: usize) {
    s.set.ai.subs.seen[index].installing = true;
    work(index, |root, id| {
        Reply::Installed(acp::install(root, id.to_owned()))
    });
}

fn sign_in(s: &mut App, index: usize) {
    s.set.ai.subs.seen[index].signing_in = true;
    work(index, |root, id| Reply::Login(acp::login(&root, id)));
}

fn cancel(s: &mut App, index: usize) {
    acp::cancel_login(Some(MAKERS[index].id));
    s.set.ai.subs.seen[index] = look(index);
}

/// Opening or copying the page is the answer the agent waits for.
fn opened(s: &App, index: usize) {
    if s.set.ai.subs.seen[index].waiting {
        acp::finish_sign_in(MAKERS[index].id);
    }
}

fn open_page(s: &mut App, index: usize) {
    let Some(url) = s.set.ai.subs.seen[index].url.clone() else {
        return;
    };
    match vestra_core::open_in_os(std::path::Path::new(&url)) {
        Ok(()) => opened(s, index),
        Err(error) => super::settings_ai::tell(s, Err(error)),
    }
}

fn copy_page(s: &mut App, tx: &mut Tx, index: usize) {
    let Some(url) = s.set.ai.subs.seen[index].url.clone() else {
        return;
    };
    tx.copy(url);
    opened(s, index);
    super::settings_ai::tell(s, Ok("Sign-in URL copied"));
}

fn send_redirect(s: &mut App, index: usize) {
    let url = s.set.ai.subs.redirect[index].text.trim().to_owned();
    if !url.is_empty() {
        work(index, move |_, _| {
            Reply::Redirect(acp::deliver_auth_redirect(&url))
        });
    }
}

fn use_account(s: &mut App, index: usize) {
    super::settings_ai::choose(s, &format!("{}{VIA}", MAKERS[index].id));
    super::settings_ai::tell(s, Ok("Assistant now uses this provider"));
}

fn land(s: &mut App, index: usize, reply: Reply) {
    match reply {
        Reply::Status(Ok(status)) => {
            s.set.ai.subs.sign[index] = if status.signed_in {
                Sign::In
            } else {
                Sign::Out
            };
            s.set.ai.subs.models[index] = status.models;
            s.set.ai.subs.current[index] = status.current;
            if !status.signed_in && chosen(&s.chat.provider) == Some(index) {
                super::settings_ai::choose(s, "");
            }
            super::settings_ai::name_route(s);
        }
        Reply::Status(Err(error)) => s.set.ai.subs.sign[index] = Sign::Failed(error),
        Reply::Installed(Ok(())) | Reply::Login(Ok(())) => check(s, index),
        Reply::Redirect(Ok(code)) if code < 400 => {
            s.set.ai.subs.redirect[index] = TextEdit::new("");
            super::settings_ai::tell(s, Ok("Redirect delivered. Finishing sign-in."));
        }
        Reply::Redirect(Ok(_)) => super::settings_ai::tell(
            s,
            Err("The sign-in listener rejected that redirect.".to_owned()),
        ),
        Reply::Login(Err(error)) if error.contains("Cancelled") => {}
        Reply::Installed(Err(error)) | Reply::Login(Err(error)) | Reply::Redirect(Err(error)) => {
            super::settings_ai::tell(s, Err(error));
        }
    }
}

/// Lands finished agent work and follows an install or sign-in while one runs.
pub fn tick_ai(s: &mut App, tx: &mut Tx) -> bool {
    let custom_saved = super::settings_ai::tick_custom_save(s, tx);
    let replies = REPLIES
        .lock()
        .map(|mut replies| std::mem::take(&mut *replies))
        .unwrap_or_default();
    let mut changed = custom_saved || !replies.is_empty();
    for (index, reply) in replies {
        land(s, index, reply);
    }
    let shown =
        (s.page == crate::Page::Settings && s.set.section == 5) || s.page == crate::Page::Assistant;
    let busy = s
        .set
        .ai
        .subs
        .seen
        .iter()
        .any(|seen| seen.installing || seen.signing_in);
    if !(changed || busy || shown && !s.set.ai.subs.looked) {
        s.set.ai.subs.looked &= shown;
        return false;
    }
    s.set.ai.subs.looked = shown;
    for index in 0..MAKERS.len() {
        let seen = look(index);
        if seen.installed && s.set.ai.subs.sign[index] == Sign::Unknown {
            check(s, index);
            changed = true;
        }
        if seen != s.set.ai.subs.seen[index] {
            s.set.ai.subs.seen[index] = seen;
            changed = true;
        }
    }
    if s.set
        .ai
        .subs
        .seen
        .iter()
        .any(|seen| seen.installing || seen.signing_in)
    {
        tx.wake_at(tx.clock() + 0.5);
    }
    changed
}

/// Whether Assistant can answer through this card's account.
pub fn signed(s: &App, index: usize) -> bool {
    s.set.ai.subs.seen[index].installed && s.set.ai.subs.sign[index] == Sign::In
}

fn words(s: &App, index: usize) -> String {
    let (seen, sign) = (&s.set.ai.subs.seen[index], &s.set.ai.subs.sign[index]);
    let (app, size) = AGENTS[index];
    let fill = |words: &str, parts: &[&str]| {
        parts
            .iter()
            .enumerate()
            .fold(t(words).to_owned(), |words, (at, part)| {
                words.replace(&format!("{{{at}}}"), part)
            })
    };
    if !seen.supported {
        return t(if MAKERS[index].id == "antigravity" {
            "Not available for this computer."
        } else {
            "Not available for this computer. Use an API key."
        })
        .to_owned();
    }
    if seen.installing {
        return match seen.percent {
            Some(percent) => fill("Downloading… {0}% of {1}", &[&percent.to_string(), size]),
            None => t("Installing… this can take several minutes.").to_owned(),
        };
    }
    if !seen.installed {
        return if seen.needs_node {
            t("Needs Node.js on this computer first.").to_owned()
        } else if seen.detected {
            fill(
                "{0} is already on this computer. Connect it to use it here (about {1}).",
                &[app, size],
            )
        } else {
            fill("Installs the official {0} agent (about {1}).", &[app, size])
        };
    }
    if seen.signing_in {
        return t("Finish signing in in your browser…").to_owned();
    }
    match sign {
        Sign::Unknown | Sign::Checking => t("Checking sign-in…").to_owned(),
        Sign::Failed(error) => t(error).to_owned(),
        Sign::In => fill("Signed in with your {0} account.", &[MAKERS[index].name]),
        Sign::Out => t("Installed. Sign in to use your subscription.").to_owned(),
    }
}

fn faint(words: &str, k: &Kit) -> El {
    text(words.to_owned())
        .font(face(11.0, 400.0))
        .color(k.c.text_faint)
}

fn signing(s: &App, index: usize, k: &Kit) -> El {
    let id = MAKERS[index].id;
    let seen = &s.set.ai.subs.seen[index];
    let mut line = row().gap(6.0).center_y();
    if seen.url.is_some() {
        line = line
            .child(
                btn(None, t("Open sign-in page"), Look::Primary, true, k)
                    .key(format!("ai-open-{id}"))
                    .on_press(move |s: &mut App| open_page(s, index)),
            )
            .child(
                btn(None, t("Copy sign-in URL"), Look::Outline, true, k)
                    .key(format!("ai-copy-{id}"))
                    .on_press_tx(move |s: &mut App, tx: &mut Tx| copy_page(s, tx, index)),
            );
        if !seen.waiting {
            line = line.child(faint(t("Finish signing in in your browser."), k));
        }
    } else {
        line = line.child(faint(t("Waiting for the sign-in page…"), k));
    }
    line = line.child(
        btn(None, t("Cancel"), Look::Outline, true, k)
            .key(format!("ai-cancel-{id}"))
            .on_press(move |s: &mut App| cancel(s, index)),
    );
    let mut side = col().gap(8.0).child(line);
    if seen.url.is_some() {
        side = side
            .child(
                row()
                    .gap(6.0)
                    .center_y()
                    .child(
                        super::settings_ai::input(
                            &s.set.ai.subs.redirect[index],
                            t("Paste the failed localhost redirect"),
                            260.0,
                        )
                        .on_edit(move |s: &mut App| &mut s.set.ai.subs.redirect[index])
                        .on_submit(move |s: &mut App, _: &mut Tx| send_redirect(s, index))
                        .build(k)
                        .key(format!("ai-redirect-{id}")),
                    )
                    .child(
                        btn(None, t("Complete sign-in"), Look::Outline, true, k)
                            .key(format!("ai-finish-{id}"))
                            .on_press(move |s: &mut App| send_redirect(s, index)),
                    ),
            )
            .child(faint(
                t("If the browser cannot load localhost, copy the full address bar URL here."),
                k,
            ));
    }
    side
}

/// The subscription way of a card: what the agent needs next, and the button for it.
pub(super) fn way(s: &App, index: usize, k: &Kit) -> El {
    let id = MAKERS[index].id;
    let seen = &s.set.ai.subs.seen[index];
    let mut about = row().gap(6.0).center_y().child(
        text(words(s, index))
            .font(face(11.5, 400.0).lh(16.0))
            .color(k.c.text_faint)
            .wrap(),
    );
    if seen.supported && !seen.installed && seen.needs_node {
        about = about.child(
            row()
                .gap(3.0)
                .center_y()
                .child(
                    text(t("Get Node.js"))
                        .font(face(11.5, 600.0))
                        .color(k.c.text_base),
                )
                .child(icon(&ui::EXTERNAL, 11.0).color(k.c.text_weak))
                .key(format!("ai-node-{id}"))
                .on_press(|s: &mut App| {
                    if let Err(error) =
                        vestra_core::open_in_os(std::path::Path::new("https://nodejs.org/"))
                    {
                        super::settings_ai::tell(s, Err(error));
                    }
                }),
        );
    }
    let mut line = row().w_full().gap(12.0).center_y().child(
        col()
            .grow(1.0)
            .w(0.0)
            .gap(4.0)
            .child(
                text(t(if id == "antigravity" {
                    "Google account"
                } else {
                    "Subscription"
                }))
                .font(face(12.5, 600.0))
                .color(k.c.text_base),
            )
            .child(about),
    );
    if !seen.supported {
        return line;
    }
    line = if !seen.installed {
        let label = t(if seen.detected { "Connect" } else { "Install" });
        let button = btn(None, label, Look::Outline, true, k).key(format!("ai-install-{id}"));
        line.child(if seen.needs_node || seen.installing {
            button.opacity(0.5)
        } else {
            button.on_press(move |s: &mut App| install(s, index))
        })
    } else if signed(s, index) {
        let button = btn(None, t("Use"), Look::Outline, true, k).key(format!("ai-account-{id}"));
        line.child(if chosen(&s.chat.provider) == Some(index) {
            button.opacity(0.5)
        } else {
            button.on_press(move |s: &mut App| use_account(s, index))
        })
    } else if seen.signing_in {
        line.child(signing(s, index, k))
    } else {
        line.child(
            btn(None, t("Sign in"), Look::Outline, true, k)
                .key(format!("ai-sign-{id}"))
                .on_press(move |s: &mut App| sign_in(s, index)),
        )
    };
    line
}
