//! Settings → AI provider: the choice every bot follows, the stored API keys, and Other
//! provider for Ollama or a custom address.

use std::time::{Duration, Instant};

use rune::{El, TextEdit, Tx, col, el, row, text};
use rune_kit::{Kit, TextInput};

use super::ai::{self, CHOICE, CUSTOM_KEY, KINDS, MAKERS};
use super::parts::{Look, btn, face};
use super::settings::{board, chip, head, line, tint, toggle};
use super::settings_models::{ModelInfo, NoList, Offer};
use super::settings_sub::{UPDATES, look_for_newer};
use crate::i18n::t;
use crate::{App, Page, ui};

const OK: &str = "#4ade80";
/// The choice that leaves bots without an AI until one is made the default again.
const OFF: &str = "off";

pub struct Form {
    loaded: bool,
    /// The provider card Settings and Notch use; empty leaves it to Other provider.
    pub(super) choice: String,
    /// Per provider card: the key being typed, whether one is stored, and whether the provider
    /// refused it.
    pub(super) keys: [TextEdit; 3],
    held: [bool; 3],
    pub(super) refused: [bool; 3],
    /// A key was saved a moment ago and the provider has not answered about it.
    saved: [bool; 3],
    pub(super) key_said: [Option<(bool, String)>; 3],
    pub(super) key_open: [bool; 3],
    pub(super) offers: [Offer; 3],
    /// The card shows every model it offers.
    pub(super) all: [bool; 3],
    pub(super) kind: String,
    pub(super) model: TextEdit,
    name: TextEdit,
    pub(super) url: TextEdit,
    pub(super) key: TextEdit,
    custom_held: bool,
    /// The system's key store refused a read, so a key may exist that is not known here.
    pub(super) unread: bool,
    /// The provider the Assistant answers through now, by name.
    pub using: Option<String>,
    /// Context window tokens the picked model reported, when known.
    pub context_size: Option<u64>,
    /// Latest Other provider edit waiting for its short autosave pause.
    save_dirty: Option<Instant>,
    said: Option<String>,
    error: Option<String>,
    pub subs: super::settings_sub::Subs,
    pub found: super::settings_models::Models,
    pub meters: [super::settings_usage::Meter; 3],
}

impl Default for Form {
    fn default() -> Self {
        let blank = || TextEdit::new("");
        Form {
            loaded: false,
            choice: String::new(),
            keys: [blank(), blank(), blank()],
            held: [false; 3],
            refused: [false; 3],
            saved: [false; 3],
            key_said: Default::default(),
            key_open: [false; 3],
            offers: Default::default(),
            all: [false; 3],
            kind: KINDS[0].0.to_owned(),
            model: blank(),
            name: blank(),
            url: blank(),
            key: blank(),
            custom_held: false,
            unread: false,
            using: None,
            context_size: None,
            save_dirty: None,
            said: None,
            error: None,
            subs: super::settings_sub::Subs::default(),
            meters: Default::default(),
            found: Default::default(),
        }
    }
}

impl Form {
    pub(super) fn holds_key(&self, index: usize) -> bool {
        self.held[index]
    }

    fn read_keys(&mut self) {
        self.unread = false;
        for (index, maker) in MAKERS.iter().enumerate() {
            let key = ai::key(maker.id);
            self.unread |= key.is_err();
            self.held[index] = matches!(key, Ok(Some(_)));
        }
        let key = ai::key(CUSTOM_KEY);
        self.unread |= key.is_err();
        self.custom_held = matches!(key, Ok(Some(_)));
    }
}

/// The fallback choice in the Assistant picker: Other provider when it can answer, else local mode.
/// Other provider is saved and has the key it needs.
pub(super) fn custom_ready(s: &App) -> bool {
    let kind = s.store.setting("provider.kind").unwrap_or_default();
    kind == "ollama" || !kind.is_empty() && s.set.ai.custom_held
}

pub(super) fn write(s: &mut App, key: &str, value: &str) {
    let (key, value) = (key.to_owned(), value.to_owned());
    s.store
        .write(move |connection| vestra_core::write_setting(connection, &key, &value));
}

/// Reads the stored keys and settings once, and names the provider in use.
pub fn load_ai(s: &mut App) {
    if s.set.ai.loaded {
        return;
    }
    let mut form = Form {
        loaded: true,
        ..Form::default()
    };
    form.read_keys();
    let kind = s
        .store
        .setting("provider.kind")
        .filter(|kind| KINDS.iter().any(|(id, ..)| id == kind))
        .unwrap_or_else(|| KINDS[0].0.to_owned());
    let preset = KINDS
        .iter()
        .find(|(id, ..)| *id == kind)
        .unwrap_or(&KINDS[0]);
    let saved = |key: &str, fallback: &str| {
        TextEdit::new(&s.store.setting(key).unwrap_or_else(|| fallback.to_owned()))
    };
    form.model = saved("provider.model", preset.2);
    form.name = saved("provider.name", preset.1);
    form.url = saved("provider.url", preset.3);
    form.kind = kind;
    form.context_size = s
        .store
        .setting("provider.context")
        .and_then(|size| size.parse::<u64>().ok())
        .filter(|size| *size > 0);
    s.set.ai = form;
    read_choice(s);
}

/// Reads the stored keys and the choice again. Settings runs in the main window, so what the
/// Notch read when it started may be out of date by the time it works alone in the tray.
pub(super) fn reread(s: &mut App) {
    s.set.ai.read_keys();
    read_choice(s);
}

/// Reads the choice that answers for every bot without a model of its own.
pub(super) fn read_choice(s: &mut App) {
    // A key saved before the choice existed keeps answering.
    s.set.ai.choice = s.store.setting(CHOICE).unwrap_or_else(|| {
        MAKERS
            .iter()
            .zip(s.set.ai.held)
            .find(|(_, held)| *held)
            .map_or("", |(maker, _)| maker.id)
            .to_owned()
    });
    name_route(s);
}

pub(super) fn name_route(s: &mut App) {
    if let Some(index) = super::settings_sub::chosen(&s.set.ai.choice) {
        s.set.ai.using = Some(MAKERS[index].name.to_owned());
        return;
    }
    let chosen = MAKERS
        .iter()
        .zip(s.set.ai.held)
        .find(|(maker, held)| *held && maker.id == s.set.ai.choice);
    s.set.ai.using = if let Some((maker, _)) = chosen {
        Some(maker.name.to_owned())
    } else if !s.set.ai.choice.is_empty() {
        None
    } else {
        s.store
            .setting("provider.kind")
            .filter(|kind| s.set.ai.custom_held || kind == "ollama")
            .map(|_| s.store.setting("provider.name").unwrap_or_default())
    };
}

pub(super) fn tell(s: &mut App, outcome: Result<&str, String>) {
    (s.set.ai.said, s.set.ai.error) = match outcome {
        Ok(words) => (Some(t(words).to_owned()), None),
        Err(error) => (None, Some(t(&error).to_owned())),
    };
    name_route(s);
}

/// Shows words that are already in the reader's language.
pub(super) fn say(s: &mut App, words: String) {
    (s.set.ai.said, s.set.ai.error) = (Some(words), None);
}

pub(super) fn choose(s: &mut App, id: &str) {
    s.set.ai.choice = id.to_owned();
    write(s, CHOICE, id);
}

/// Makes this the default when no other connection can answer bots yet. Returns whether it
/// is the default now.
pub(super) fn choose_first(s: &mut App, id: &str) -> bool {
    if ai::default_model(s).is_none() {
        make_default(s, id);
    }
    s.set.ai.choice == id
}

pub(super) fn make_default(s: &mut App, id: &str) {
    choose(s, id);
    name_route(s);
}

/// Shows this page from anywhere.
pub(super) fn open(s: &mut App) {
    super::settings::select_settings(s, super::settings::AI);
    (s.set.ai.said, s.set.ai.error) = (None, None);
    s.page = Page::Settings;
}

/// The model a stored key answers with.
pub(super) fn key_model(s: &App, index: usize) -> String {
    s.store
        .setting(&ai::model_setting(MAKERS[index].id))
        .filter(|model| !model.trim().is_empty())
        .unwrap_or_else(|| MAKERS[index].model.to_owned())
}

/// Stores the key, then asks the provider for its models, which also proves the key.
pub(super) fn save_card_key(s: &mut App, index: usize) {
    let key = s.set.ai.keys[index].text.clone();
    let words = match ai::save_key(MAKERS[index].id, &key) {
        Ok(()) => {
            s.set.ai.keys[index] = TextEdit::new("");
            s.set.ai.held[index] = true;
            s.set.ai.refused[index] = false;
            s.set.ai.saved[index] = true;
            super::settings_models::read_offer(s, index);
            (true, "Checking the key…".to_owned())
        }
        Err(error) => (false, error),
    };
    s.set.ai.key_said[index] = Some((words.0, t(&words.1).to_owned()));
}

/// Takes over what a provider says about its stored key.
pub(super) fn offered(s: &mut App, index: usize, found: Result<Vec<ModelInfo>, NoList>) {
    let maker = &MAKERS[index];
    let saved = std::mem::take(&mut s.set.ai.saved[index]);
    s.set.ai.refused[index] = found == Err(NoList::Key);
    if s.set.ai.refused[index] {
        let words = "The provider did not accept this key. Check it and save it again.";
        s.set.ai.key_said[index] = Some((false, t(words).to_owned()));
        return;
    }
    if let Ok(list) = found {
        let setting = ai::model_setting(maker.id);
        let unset = s
            .store
            .setting(&setting)
            .is_none_or(|model| model.trim().is_empty());
        if unset && let Some(model) = super::settings_models::starting(maker.kind, &list) {
            write(s, &setting, &model);
        }
        s.set.ai.offers[index].list = list;
    }
    if saved {
        let words = if choose_first(s, maker.id) {
            "Key saved. Every bot can use it now."
        } else {
            "Key saved. Press Make default if every bot should use it."
        };
        s.set.ai.key_said[index] = Some((true, t(words).to_owned()));
    }
}

fn pick_kind(s: &mut App, kind: &'static str) {
    let Some(preset) = KINDS.iter().find(|(id, ..)| *id == kind) else {
        return;
    };
    let form = &mut s.set.ai;
    form.kind = kind.to_owned();
    form.name = TextEdit::new(preset.1);
    form.model = TextEdit::new(preset.2);
    form.url = TextEdit::new(preset.3);
    form.context_size = None;
    dirty_custom(s);
}

const CUSTOM_SAVE_DELAY: Duration = Duration::from_millis(900);

pub(super) fn dirty_custom(s: &mut App) {
    s.set.ai.save_dirty = Some(Instant::now());
}

/// Saves the Other provider after typing settles, so the form has no Save button.
pub fn tick_custom_save(s: &mut App, tx: &mut Tx) -> bool {
    let Some(edited) = s.set.ai.save_dirty else {
        return false;
    };
    let left = CUSTOM_SAVE_DELAY.saturating_sub(edited.elapsed());
    if !left.is_zero() {
        tx.wake_after(left);
        return false;
    }
    s.set.ai.save_dirty = None;
    save_custom(s, tx);
    true
}

fn save_custom(s: &mut App, _: &mut Tx) {
    let form = &s.set.ai;
    let (kind, model, name, url, key) = (
        form.kind.clone(),
        form.model.text.trim().to_owned(),
        form.name.text.trim().to_owned(),
        form.url.text.trim().to_owned(),
        form.key.text.trim().to_owned(),
    );
    if model.is_empty() || url.is_empty() {
        return;
    }
    let keyed = !key.is_empty() || form.custom_held;
    let outcome = ai::safe(&url, keyed).and_then(|()| {
        if !key.is_empty() {
            ai::save_custom_key(&url, &key)
        } else if form.custom_held {
            ai::save_custom_url(&url)
        } else {
            Ok(())
        }
    });
    if let Err(error) = outcome {
        return tell(s, Err(error));
    }
    if !key.is_empty() {
        s.set.ai.key = TextEdit::new("");
        s.set.ai.custom_held = true;
    }
    let context = s
        .set
        .ai
        .context_size
        .map(|size| size.to_string())
        .unwrap_or_default();
    for (setting, value) in [
        ("provider.kind", kind.as_str()),
        ("provider.name", name.as_str()),
        ("provider.model", model.as_str()),
        ("provider.url", url.as_str()),
        ("provider.context", context.as_str()),
    ] {
        write(s, setting, value);
    }
    tell(s, Ok("Provider saved"));
}

pub(super) fn input(edit: &TextEdit, hint: &str, width: f32) -> TextInput {
    TextInput::new(edit).placeholder(hint).width(Some(width))
}

pub(super) fn sub(title: &str, about: &str, k: &Kit) -> El {
    col()
        .w_full()
        .pt(22.0)
        .pb(10.0)
        .gap(2.0)
        .child(
            text(title.to_owned())
                .font(face(15.0, 500.0))
                .color(k.c.text_base),
        )
        .child(
            text(about.to_owned())
                .font(face(13.0, 400.0).lh(18.0))
                .color(k.c.text_weak)
                .wrap(),
        )
}

/// Looks for newer connectors and reads every model list again.
fn look_now(s: &mut App) {
    for index in 0..MAKERS.len() {
        let seen = &s.set.ai.subs.account(index).seen;
        if seen.installed && !seen.connecting && !seen.renewing {
            look_for_newer(s, index, true);
        }
        if s.set.ai.held[index] {
            super::settings_models::read_offer(s, index);
        }
    }
}

/// How new models arrive, once something is connected that can bring them.
fn news(s: &App, k: &Kit) -> Option<El> {
    let subs = &s.set.ai.subs;
    let accounts = (0..MAKERS.len()).any(|index| subs.account(index).seen.installed);
    if !accounts && !s.set.ai.held.contains(&true) {
        return None;
    }
    let looking = (0..MAKERS.len()).any(|index| subs.account(index).seen.renewing);
    let last = MAKERS
        .iter()
        .filter_map(|maker| s.store.setting(&format!("ai.looked.{}", maker.id)))
        .filter_map(|at| at.parse::<i64>().ok())
        .max();
    let about = match last {
        Some(at) => {
            t("Vestra looks once a day. Last time: {0}.").replace("{0}", &super::parts::ago(at))
        }
        None => t("Vestra looks once a day.").to_owned(),
    };
    let button = btn(None, t("Check now"), Look::Outline, true, k).key("ai-look");
    let button = if looking {
        button.opacity(0.5)
    } else {
        button.on_press(look_now)
    };
    let lit = super::settings::on(s, UPDATES, true);
    let switch = toggle(lit, t("Update automatically"), k)
        .key("ai-updates")
        .on_press(move |s: &mut App| write(s, UPDATES, if lit { "false" } else { "true" }));
    Some(board(
        col()
            .w_full()
            .child(line(t("New models"), &about, Some(button), k))
            .children(accounts.then(|| {
                line(
                    t("Update automatically"),
                    t("At most once a week, about 170 MB for each provider. The version you have keeps answering until the new one works."),
                    Some(switch),
                    k,
                )
            })),
        k,
    ))
}

pub(super) fn provider(s: &App, k: &Kit) -> El {
    let form = &s.set.ai;
    let mut cards = col().w_full().gap(10.0).pt(4.0);
    for index in 0..MAKERS.len() {
        cards = cards.child(super::settings_card::card(s, index, k));
    }
    cards = cards
        .children(news(s, k))
        .child(super::settings_usage::card(s, k));
    let default = ai::default_model(s);
    if default.is_some() {
        cards = cards.child(
            row().child(
                btn(None, t("Turn off the default AI"), Look::Ghost, true, k)
                    .key("ai-stop")
                    .on_press(|s: &mut App| make_default(s, OFF)),
            ),
        );
    }
    let own = default.as_ref().is_some_and(|to| to.via == "custom");
    let ready = custom_ready(s) && !own;
    let states = row()
        .gap(6.0)
        .pb(8.0)
        .center_y()
        .children(custom_ready(s).then(|| tint(t("Connected").to_owned(), k.c.success.fg)))
        .children(own.then(|| tint(t("Default").to_owned(), k.c.text_muted)))
        .children(ready.then(|| {
            btn(None, t("Make default"), Look::Outline, true, k)
                .key("ai-custom-default")
                .on_press(|s: &mut App| make_default(s, ""))
        }));
    let kinds = KINDS
        .iter()
        .fold(row().gap(5.0).center_y(), |line, (kind, name, ..)| {
            let kind = *kind;
            line.child(
                chip(name, form.kind == kind, k)
                    .key(format!("ai-kind-{kind}"))
                    .on_press(move |s: &mut App| pick_kind(s, kind)),
            )
        });
    let key_title = if form.kind == "ollama" {
        format!("API key{}", t(" (optional)"))
    } else {
        "API key".to_owned()
    };
    let key_hint = if form.custom_held {
        "********"
    } else {
        t("Paste the key here")
    };
    // The key saves on Enter or the Save button, never on the typing debounce:
    // autosaving mid-word wiped half-typed keys and stored them half-written.
    let key_row = row()
        .gap(6.0)
        .center_y()
        .flex_wrap()
        .child(
            input(&form.key, key_hint, 260.0)
                .secure()
                .on_edit(|s: &mut App| &mut s.set.ai.key)
                .on_submit(save_custom)
                .build(k)
                .shrink()
                .key("ai-custom-key"),
        )
        .child(
            btn(None, t("Save"), Look::Outline, true, k)
                .key("ai-custom-key-save")
                .on_press_tx(move |s: &mut App, tx: &mut Tx| save_custom(s, tx)),
        );
    let page = col()
        .w_full()
        .child(head(
            t("AI provider"),
            t("Connect once here and every bot can use it. In the chat you can still give a bot its own model."),
            k,
        ))
        .child(cards)
        .child(sub(
            t("Other provider"),
            t("For Ollama or a custom URL. This API key is stored in this computer's credential store."),
            k,
        ))
        .children(custom_ready(s).then_some(states))
        .child(board(
            col()
        .child(line("Provider", "", Some(kinds), k))
        .child(line(
            "Model",
            "",
            Some(
                input(&form.model, "gpt-4o-mini", 260.0)
                    .on_edit(|s: &mut App| {
                        s.set.ai.context_size = None;
                        dirty_custom(s);
                        &mut s.set.ai.model
                    })
                    .on_submit(save_custom)
                    .build(k)
                    .key("ai-custom-model"),
            ),
            k,
        ))
        .children(super::settings_models::choices(s, k))
        .child(line(
            "Label",
            "",
            Some(
                input(&form.name, "OpenAI", 260.0)
                    .on_edit(|s: &mut App| {
                        dirty_custom(s);
                        &mut s.set.ai.name
                    })
                    .on_submit(save_custom)
                    .build(k)
                    .key("ai-custom-name"),
            ),
            k,
        ))
        .child(line(
            "Base URL",
            "",
            Some(
                input(&form.url, "https://api.openai.com/v1", 260.0)
                    .on_edit(|s: &mut App| {
                        dirty_custom(s);
                        &mut s.set.ai.url
                    })
                    .on_submit(save_custom)
                    .build(k)
                    .key("ai-custom-url"),
            ),
            k,
        ))
        .child(line(
            &key_title,
            t("Saved in this computer's credential store."),
            Some(key_row),
            k,
        )), k));
    let (words, color) = match (&form.error, &form.said) {
        (Some(error), _) => (error.clone(), k.c.danger.fg),
        (None, Some(said)) => (said.clone(), ui::rgb(OK)),
        (None, None) => return page.child(super::skills::section(s, k)),
    };
    page.child(
        el().pt(10.0).child(
            text(words)
                .font(face(12.0, 500.0))
                .color(color)
                .wrap()
                .key("ai-said"),
        ),
    )
    .child(super::skills::section(s, k))
}

#[cfg(test)]
#[path = "settings_ai_tests.rs"]
mod tests;
