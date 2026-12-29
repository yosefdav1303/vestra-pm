//! Explicit user-operated browser commands. No model output is allowed to call
//! these actions, and no page data or typed form value is added to the chat log.
use super::{
    assistant, bot_view,
    browser_ctl::{self as ctl, Action, Browser, Element, Snapshot},
    browser_proxy as network,
    parts::{Look, btn, face},
};
use crate::{App, bots::Builtin};
use rune::{El, ScrollSpec, Tx, col, row, text};
use rune_kit::Kit;
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, Sender, TryRecvError},
    },
    time::Duration,
};
use url::Url;

const HELP: &str = "Open browser: /browser open https://example.com (or buka browser https://example.com). Open another address for another tab. /browser navigate https://example.com/page (same origin), /browser tabs, /browser switch 2, /browser inspect, /browser click 1 (klik browser 1), /browser fill 2 ordinary text (isi browser 2 dengan teks), /browser close. Data stays in browser command mode; no AI execution.";
enum Command<'a> {
    Help,
    Open(&'a str),
    Navigate(&'a str),
    Tabs,
    Switch(usize),
    Inspect,
    Click(usize),
    Fill(usize, &'a str),
    Close,
    Invalid,
}
fn parse(prompt: &str) -> Option<Command<'_>> {
    let prompt = prompt.trim();
    if prompt.eq_ignore_ascii_case("buka browser") || prompt.eq_ignore_ascii_case("open browser") {
        return Some(Command::Help);
    }
    for prefix in ["buka browser ", "open browser "] {
        if prompt
            .get(..prefix.len())
            .is_some_and(|s| s.eq_ignore_ascii_case(prefix))
        {
            return Some(Command::Open(prompt[prefix.len()..].trim()));
        }
    }
    if let Some(arg) = prompt.strip_prefix("klik browser ") {
        return Some(
            arg.trim()
                .parse::<usize>()
                .ok()
                .filter(|id| *id > 0)
                .map(Command::Click)
                .unwrap_or(Command::Invalid),
        );
    }
    if let Some(arg) = prompt.strip_prefix("isi browser ") {
        return Some(match arg.split_once(" dengan ") {
            Some((id, value)) => match id.trim().parse::<usize>() {
                Ok(n) if n > 0 && !value.trim().is_empty() => Command::Fill(n, value.trim()),
                _ => Command::Invalid,
            },
            _ => Command::Invalid,
        });
    }
    let rest = prompt.strip_prefix("/browser")?;
    if !rest.is_empty() && !rest.starts_with(char::is_whitespace) {
        return None;
    }
    let (cmd, arg) = rest
        .trim()
        .split_once(char::is_whitespace)
        .unwrap_or((rest.trim(), ""));
    let arg = arg.trim();
    let id = || arg.parse::<usize>().ok().filter(|n| *n > 0);
    Some(match cmd {
        "" | "help" if arg.is_empty() => Command::Help,
        "open" if !arg.is_empty() => Command::Open(arg),
        "navigate" if !arg.is_empty() => Command::Navigate(arg),
        "tabs" if arg.is_empty() => Command::Tabs,
        "switch" => id().map(Command::Switch).unwrap_or(Command::Invalid),
        "inspect" if arg.is_empty() => Command::Inspect,
        "click" => id().map(Command::Click).unwrap_or(Command::Invalid),
        "fill" => match arg.split_once(char::is_whitespace) {
            Some((i, value)) => match i.parse::<usize>() {
                Ok(n) if n > 0 && !value.trim().is_empty() => Command::Fill(n, value.trim()),
                _ => Command::Invalid,
            },
            _ => Command::Invalid,
        },
        "close" if arg.is_empty() => Command::Close,
        _ => Command::Invalid,
    })
}
enum Job {
    Open(Url, bool),
    Navigate(Url),
    Tabs,
    Switch(usize),
    Inspect,
    Act(usize, Snapshot, Element, Action),
}
enum Output {
    Status(String),
    Inspect(usize, Snapshot),
}
struct Session {
    sender: Sender<Job>,
    receiver: Receiver<Result<Output, &'static str>>,
    cancel: Arc<AtomicBool>,
}
impl Session {
    fn spawn() -> Self {
        let (sender, requests) = mpsc::channel::<Job>();
        let (responses, receiver) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let halt = cancel.clone();
        std::thread::spawn(move || {
            let mut browser: Option<Browser> = None;
            while let Ok(job) = requests.recv() {
                if halt.load(Ordering::Relaxed) {
                    break;
                }
                let run = (|| {
                    if let Job::Open(u, private) = job {
                        let grant = network::resolve(&u, private)?;
                        if halt.load(Ordering::Relaxed) {
                            return Err("Browser action cancelled.");
                        }
                        if browser.is_none() {
                            browser = Some(Browser::start(halt.clone())?);
                        }
                        let id = browser.as_mut().unwrap().open(u, grant)?;
                        return Ok(Output::Status(format!(
                            "Vestra tab {id} opened. Wait for the page to load, then inspect."
                        )));
                    }
                    let b = browser.as_mut().ok_or("Open a tab first.")?;
                    match job {
                        Job::Navigate(u) => {
                            b.navigate(u)?;
                            Ok(Output::Status(
                                "Page navigation sent. Inspect when ready.".into(),
                            ))
                        }
                        Job::Tabs => Ok(Output::Status(b.tabs().join("\n"))),
                        Job::Switch(id) => {
                            b.use_tab(id)?;
                            Ok(Output::Status(format!(
                                "Vestra tab {id} selected. Inspect to see its controls."
                            )))
                        }
                        Job::Inspect => {
                            let (id, snap) = b.inspect()?;
                            Ok(Output::Inspect(id, snap))
                        }
                        Job::Act(tab, snap, element, action) => {
                            b.act(tab, &snap, &element, action)?;
                            Ok(Output::Status(
                                "Browser action sent. Inspect the page to check its result.".into(),
                            ))
                        }
                        Job::Open(..) => unreachable!(),
                    }
                })();
                if halt.load(Ordering::Relaxed) {
                    break;
                }
                if responses.send(run).is_err() {
                    break;
                }
            }
        });
        Self {
            sender,
            receiver,
            cancel,
        }
    }
}
impl Drop for Session {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}
enum Pending {
    Private(Url),
    Action(usize, Snapshot, Element, Action),
}
#[derive(Default)]
pub(super) struct State {
    shown: bool,
    owner: Option<(i64, Option<i64>)>,
    session: Option<Session>,
    working: bool,
    message: String,
    observed: Option<(usize, Snapshot)>,
    pending: Option<Pending>,
}
impl State {
    pub(super) fn busy(&self) -> bool {
        self.working
    }
    pub(super) fn needs_poll(&self) -> bool {
        self.working || self.session.is_some() || self.pending.is_some()
    }
    pub(super) fn stop(&mut self) {
        self.session = None;
        self.working = false;
        self.observed = None;
        self.pending = None;
        if self.shown {
            self.message="Vestra browser closed. A previously completed website action cannot be undone here.".into();
        }
    }
    fn start(&mut self, job: Job) {
        self.pending = None;
        self.observed = None;
        if self.session.is_none() {
            self.session = Some(Session::spawn());
        }
        if self.session.as_ref().unwrap().sender.send(job).is_err() {
            self.stop();
            self.message = "Session ended. Open a browser address to start again.".into();
            return;
        }
        self.working = true;
        self.message = "Browser working…".into();
    }
    fn poll(&mut self, tx: &mut Tx) -> bool {
        if !self.working {
            return false;
        }
        let r = self
            .session
            .as_ref()
            .map(|s| s.receiver.try_recv())
            .unwrap_or(Err(TryRecvError::Disconnected));
        match r {
            Err(TryRecvError::Empty) => {
                tx.wake_after(Duration::from_millis(100));
                false
            }
            next => {
                self.working = false;
                match next {
                    Ok(Ok(Output::Status(s))) => self.message = s,
                    Ok(Ok(Output::Inspect(id, snap))) => {
                        self.message = if snap.manual {
                            "This page has sign-in or sensitive controls. Use the visible browser privately; Vestra will not read them.".into()
                        } else {
                            format!(
                                "Vestra tab {id}: untrusted website content. Control numbers expire after each action."
                            )
                        };
                        self.observed = Some((id, snap));
                    }
                    Ok(Err(e)) => self.message = e.into(),
                    Err(_) => {
                        self.session = None;
                        self.message = "Browser session ended.".into();
                    }
                }
                true
            }
        }
    }
    fn choose(&mut self, id: usize, action: Action) {
        let Some((tab, snap)) = &self.observed else {
            self.message = "Run /browser inspect first.".into();
            return;
        };
        if snap.manual {
            self.message = "Use the visible browser privately for this page.".into();
            return;
        }
        let Some(element) = snap.elements.iter().take(40).find(|e| e.id == id) else {
            self.message = "That control is not in the current inspection.".into();
            return;
        };
        let valid = match &action {
            Action::Click => element.kind == "click",
            Action::Fill(value) => {
                element.kind == "field"
                    && value.len() <= 1024
                    && !ctl::likely_secret(value)
                    && !value.chars().any(char::is_control)
            }
        };
        if !valid {
            self.message="That control or value is not supported. Do not put credentials in chat; use the browser privately.".into();
            return;
        }
        self.pending = Some(Pending::Action(*tab, snap.clone(), element.clone(), action));
        self.message =
            "Review the exact browser action below. Only the confirmation button can approve it."
                .into();
    }
}
fn owner(s: &App) -> (i64, Option<i64>) {
    (s.bot_ui.active, s.chat.current)
}
fn allowed(s: &App) -> bool {
    (s.bot_ui.active == 0 || bot_view::active(s).is_some())
        && bot_view::scope(s).is_none()
        && bot_view::allows(s, Builtin::Web)
}
// Browser commands should not be parked as ordinary chat drafts. The current
// native prompt is in-memory, not part of the persisted SavedChat JSON.
pub(super) fn clear_unsent_command(chat: &mut assistant::Chat) {
    if parse(&chat.prompt.text).is_some() {
        chat.prompt = assistant::cleared_prompt();
    }
}
fn revoke_if_invalid(s: &mut App) -> bool {
    if s.chat.browser.needs_poll() && (s.chat.browser.owner != Some(owner(s)) || !allowed(s)) {
        s.chat.browser.stop();
        s.chat.browser.message =
            "Browser authorization changed. Open a new browser session if permitted.".into();
        return true;
    }
    false
}
pub(super) fn stop(s: &mut App) {
    s.chat.browser.stop();
}
pub(super) fn poll(s: &mut App, tx: &mut Tx) -> bool {
    if revoke_if_invalid(s) {
        return true;
    }
    if s.chat.browser.needs_poll() {
        // Keep checking idle and parked sessions, including revoked/deleted bots.
        tx.wake_after(Duration::from_millis(250));
        return s.chat.browser.poll(tx);
    }
    false
}
pub(super) fn show(s: &mut App) {
    let who = owner(s);
    if s.chat.browser.owner != Some(who) {
        s.chat.browser = State::default();
    }
    s.chat.browser.owner = Some(who);
    s.chat.browser.shown = true;
    if s.chat.browser.message.is_empty() {
        s.chat.browser.message = HELP.into();
    }
}
pub(super) fn ask(s: &mut App, prompt: &str) -> bool {
    let Some(cmd) = parse(prompt) else {
        return false;
    };
    show(s);
    s.chat.prompt = assistant::cleared_prompt(); // Do not store commands/values in history.
    if !allowed(s) {
        s.chat.browser.stop();
        s.chat.browser.message = "Browser is unavailable for this bot.".into();
        return true;
    }
    if !s.chat.docs.is_empty() {
        s.chat.browser.message =
            "Browser commands do not accept attachments. Your attachments were kept.".into();
        return true;
    }
    let state = &mut s.chat.browser;
    if state.working {
        return true;
    }
    state.pending = None; // a new command never approves or reuses an older request
    match cmd {
        Command::Help => state.message = HELP.into(),
        Command::Invalid => state.message = "Invalid browser command. ".to_owned() + HELP,
        Command::Open(raw) => {
            match network::url(raw) {
                Ok(u) if network::local_requested(&u) => {
                    state.pending = Some(Pending::Private(u));
                    state.message="Private network address. Confirm this exact origin before granting access.".into();
                }
                Ok(u) => state.start(Job::Open(u, false)),
                Err(e) => state.message = e.into(),
            }
        }
        Command::Navigate(raw) => match network::url(raw) {
            Ok(u) => state.start(Job::Navigate(u)),
            Err(e) => state.message = e.into(),
        },
        Command::Tabs => state.start(Job::Tabs),
        Command::Switch(id) => state.start(Job::Switch(id)),
        Command::Inspect => state.start(Job::Inspect),
        Command::Click(id) => state.choose(id, Action::Click),
        Command::Fill(id, value) => state.choose(id, Action::Fill(value.to_owned())),
        Command::Close => state.stop(),
    }
    true
}
fn confirm(s: &mut App) {
    if !allowed(s) || s.chat.browser.owner != Some(owner(s)) || s.chat.browser.busy() {
        s.chat.browser.stop();
        return;
    }
    let state = &mut s.chat.browser;
    match state.pending.take() {
        Some(Pending::Private(u)) => state.start(Job::Open(u, true)),
        Some(Pending::Action(id, snap, element, action)) => {
            state.start(Job::Act(id, snap, element, action))
        }
        None => {}
    }
}
pub(super) fn card(s: &App, k: &Kit) -> Option<El> {
    let state = &s.chat.browser;
    if !state.shown || state.owner != Some(owner(s)) {
        return None;
    }
    let description = |s: String| text(s).font(face(12., 400.)).wrap();
    let mut out = col().gap(6.).w_full().child(
        row()
            .gap(6.)
            .child(text("Vestra browser · Command mode").font(face(13., 600.)))
            .child(
                btn(None, "Close browser", Look::Outline, false, k).on_press(|s: &mut App| {
                    s.chat.browser.stop();
                    s.chat.browser.shown = false;
                }),
            ),
    );
    out = out.child(description(state.message.clone()));
    if let Some((_, snap)) = &state.observed {
        if !snap.manual {
            let mut list = col()
                .gap(3.)
                .w_full()
                .max_h(160.)
                .scroll(ScrollSpec::default());
            for h in snap.headings.iter().take(5) {
                list = list.child(description(format!("Heading: {}", ctl::clean_label(h))));
            }
            for e in snap.elements.iter().take(40) {
                list = list.child(description(format!(
                    "{} · {} · {}",
                    e.id,
                    e.kind,
                    ctl::clean_label(&e.label)
                )));
            }
            if snap.elements.len() > 40 {
                list = list.child(description(
                    "Only the first 40 of the inspected controls are displayed.".into(),
                ));
            }
            out = out.child(list);
        }
    }
    if let Some(p) = &state.pending {
        let preview = match p {
            Pending::Private(u) => {
                format!("Allow private network access to {}?", network::origin(u))
            }
            Pending::Action(_, _, e, a) => match a {
                Action::Click => {
                    let destination = network::url(&e.dest)
                        .ok()
                        .map(|u| {
                            if u.query().is_none()
                                && u.fragment().is_none()
                                && !ctl::likely_secret(u.path())
                            {
                                format!(" Destination: {}{}.", network::origin(&u), u.path())
                            } else {
                                format!(
                                    " Destination origin: {} (path or query hidden).",
                                    network::origin(&u)
                                )
                            }
                        })
                        .unwrap_or_default();
                    format!(
                        "Click control {}: {}. This may submit data or change the website.{destination}",
                        e.id,
                        ctl::clean_label(&e.label)
                    )
                }
                Action::Fill(v) => format!(
                    "Fill control {} ({}) with {:?}. This may trigger website events.",
                    e.id,
                    ctl::clean_label(&e.label),
                    v
                ),
            },
        };
        out = out.child(description(preview)).child(
            row()
                .gap(8.)
                .child(
                    btn(None, "Confirm browser action", Look::Outline, false, k)
                        .key("vestra-browser-confirm")
                        .on_press(confirm),
                )
                .child(
                    btn(None, "Cancel", Look::Outline, false, k)
                        .key("vestra-browser-cancel")
                        .on_press(|s: &mut App| {
                            s.chat.browser.pending = None;
                            s.chat.browser.message = "Browser action cancelled.".into();
                        }),
                ),
        );
    }
    Some(out)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn native_composer_browser_commands_and_confirmation() {
        use rune::{Key, KeyEvent, Mods};
        fn send(rt: &mut rune::Runtime<App>, command: &str) {
            rt.click("chat-input");
            for character in command.chars() {
                rt.key(KeyEvent {
                    key: Key::Text(character.to_string()),
                    mods: Mods::default(),
                });
                rt.frame(1. / 60.);
            }
            assert_eq!(rt.state.chat.prompt.text, command);
            rt.click("ask");
        }
        let root = tempfile::tempdir().unwrap();
        let mut app = crate::test_app(root.path());
        app.store
            .write(|db| vestra_core::write_setting(db, "native.onboarded", "1"));
        bot_view::load(&mut app);
        app.page = crate::Page::Assistant;
        let mut rt = rune::Runtime::new(app, crate::view, (1200., 800.), rune::Env::new(true, 1.));
        for _ in 0..20 {
            rt.frame(1. / 60.);
        }
        assert!(
            rt.find("vestra-browser").is_none(),
            "idle composer stays compact"
        );
        rt.click("bot-tools");
        for _ in 0..20 {
            rt.frame(1. / 60.);
        }
        assert!(
            rt.find("vestra-browser").is_some(),
            "browser is in the existing tools menu"
        );
        rt.click("vestra-browser");
        for _ in 0..20 {
            rt.frame(1. / 60.);
        }
        assert!(rt.state.chat.browser.shown);
        let before = rt.state.chat.thread.len();
        send(&mut rt, "buka browser http://192.168.10.1/");
        assert_eq!(rt.state.chat.thread.len(), before);
        assert!(rt.state.chat.browser.session.is_none());
        assert!(matches!(
            rt.state.chat.browser.pending,
            Some(Pending::Private(_))
        ));
        for _ in 0..20 {
            rt.frame(1. / 60.);
        }
        assert!(rt.find("vestra-browser-confirm").is_some());
        rt.click("vestra-browser-cancel");
        for _ in 0..20 {
            rt.frame(1. / 60.);
        }
        assert!(rt.state.chat.browser.pending.is_none());
        assert!(rt.state.chat.browser.session.is_none());
        assert!(rt.find("vestra-browser-confirm").is_none());
        // Same real composer route, synthetic inspection and recording worker.
        // The live Chromium fixture separately verifies the actual controller.
        let (sender, jobs) = mpsc::channel();
        let (_response, receiver) = mpsc::channel();
        let cancelled = Arc::new(AtomicBool::new(false));
        rt.state.chat.browser.session = Some(Session {
            sender,
            receiver,
            cancel: cancelled.clone(),
        });
        rt.state.chat.browser.observed=Some((2,serde_json::from_value(serde_json::json!({
            "manual":false, "page":"http://fixture.test/form", "headings":["Synthetic"],
            "elements":[{"id":1,"kind":"field","label":"Display name","dest":"","tag":"INPUT","name":"display","type":"text","x":10,"y":10},
                        {"id":2,"kind":"click","label":"Submit","dest":"http://fixture.test/submit","tag":"BUTTON","name":"","type":"submit","x":10,"y":40}]
        })).unwrap()));
        // The synthetic snapshot was injected outside a runtime handler.
        rt.invalidate();
        rt.frame(1. / 60.);
        send(&mut rt, "isi browser 1 dengan Nama Contoh");
        assert!(matches!(jobs.try_recv(), Err(TryRecvError::Empty)));
        assert!(matches!(
            rt.state.chat.browser.pending,
            Some(Pending::Action(..))
        ));
        for _ in 0..20 {
            rt.frame(1. / 60.);
        }
        assert!(rt.find("vestra-browser-confirm").is_some());
        rt.click("vestra-browser-confirm");
        match jobs.try_recv().unwrap() {
            Job::Act(2, _, element, Action::Fill(value)) => {
                assert_eq!(element.id, 1);
                assert_eq!(value, "Nama Contoh");
            }
            _ => panic!("The exact confirmed action must be dispatched."),
        }
        assert_eq!(rt.state.chat.thread.len(), before);
        rt.state.chat.close();
        assert!(cancelled.load(Ordering::Relaxed));
        assert!(!rt.state.chat.browser.shown);
    }
    #[test]
    fn idle_browser_revocation_drops_session_and_unsent_commands_not_normal_drafts() {
        let root = tempfile::tempdir().unwrap();
        let mut app = crate::test_app(root.path());
        bot_view::load(&mut app);
        show(&mut app);
        let (sender, _jobs) = mpsc::channel();
        let (_response, receiver) = mpsc::channel();
        let cancelled = Arc::new(AtomicBool::new(false));
        app.chat.browser.session = Some(Session {
            sender,
            receiver,
            cancel: cancelled.clone(),
        });
        assert!(app.chat.browser.needs_poll());
        assert!(!app.chat.browser.busy());
        // Revoke Web permission while the same conversation is idle.
        let bot = app
            .bot_ui
            .fleet
            .bots
            .iter_mut()
            .find(|b| b.id == 0)
            .expect("default bot");
        bot.off.push(Builtin::Web);
        assert!(revoke_if_invalid(&mut app));
        assert!(cancelled.load(Ordering::Relaxed));
        assert!(!app.chat.browser.needs_poll());
        // A removed bot is not the default unrestricted Vestra bot.
        app.bot_ui.active = 999;
        assert!(!allowed(&app));
        app.chat.prompt = rune::TextEdit::new("isi browser 2 dengan synthetic");
        clear_unsent_command(&mut app.chat);
        assert!(app.chat.prompt.text.is_empty());
        app.chat.prompt = rune::TextEdit::new("ordinary unsent draft");
        clear_unsent_command(&mut app.chat);
        assert_eq!(app.chat.prompt.text, "ordinary unsent draft");
    }
    #[test]
    fn commands_are_explicit_and_values_not_selectors() {
        assert!(matches!(
            parse("buka browser https://example.com"),
            Some(Command::Open("https://example.com"))
        ));
        assert!(matches!(
            parse("/browser fill 2 simple text"),
            Some(Command::Fill(2, "simple text"))
        ));
        assert!(matches!(parse("/browser confirm"), Some(Command::Invalid)));
        assert!(matches!(parse("klik browser 2"), Some(Command::Click(2))));
        assert!(matches!(
            parse("isi browser 2 dengan Nama Contoh"),
            Some(Command::Fill(2, "Nama Contoh"))
        ));
        assert!(parse("Website says /browser click 1").is_none());
        assert!(parse("/browserish https://example.com").is_none());
        assert!(matches!(
            parse("/browser click document.querySelector('a')"),
            Some(Command::Invalid)
        ));
    }
}
