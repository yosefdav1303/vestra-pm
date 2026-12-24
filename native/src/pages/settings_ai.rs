//! Settings → AI provider: a card per provider with its API key and model, and Other
//! provider for Ollama or a custom address.

use std::time::{Duration, Instant};

use rune::{El, TextEdit, Tx, col, el, icon, row, text};
use rune_kit::{Kit, TextInput};

use super::ai::{self, CHOICE, CUSTOM_KEY, KINDS, MAKERS};
use super::parts::{Look, btn, face};
use super::settings::{board, chip, head, line};
use crate::i18n::t;
use crate::{App, ui};

const OK: &str = "#4ade80";

pub struct Form {
    loaded: bool,
    /// Per provider card: the key being typed, the model, and whether a key is stored.
    keys: [TextEdit; 3],
    models: [TextEdit; 3],
    held: [bool; 3],
    pub(super) kind: String,
    pub(super) model: TextEdit,
    name: TextEdit,
    pub(super) url: TextEdit,
    pub(super) key: TextEdit,
    custom_held: bool,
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
            keys: [blank(), blank(), blank()],
            models: [blank(), blank(), blank()],
            held: [false; 3],
            kind: KINDS[0].0.to_owned(),
            model: blank(),
            name: blank(),
            url: blank(),
            key: blank(),
            custom_held: false,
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

    pub(super) fn set_key_model(&mut self, index: usize, model: &str) {
        self.models[index] = TextEdit::new(model);
    }
}

/// The fallback choice in the Assistant picker: Other provider when it can answer, else local mode.
pub(super) fn custom_label(s: &App) -> String {
    let kind = s.store.setting("provider.kind").unwrap_or_default();
    let ready = s.set.ai.custom_held || kind == "ollama";
    if !kind.is_empty() && ready {
        let name = s.store.setting("provider.name").unwrap_or_default();
        let model = s.store.setting("provider.model").unwrap_or_default();
        if model.is_empty() {
            name
        } else {
            format!("{name} · {model}")
        }
    } else {
        t("Local mode").to_owned()
    }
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
    for (index, maker) in MAKERS.iter().enumerate() {
        form.held[index] = matches!(ai::key(maker.id), Ok(Some(_)));
        let model = s
            .store
            .setting(&ai::model_setting(maker.id))
            .unwrap_or_else(|| maker.model.to_owned());
        form.models[index] = TextEdit::new(&model);
    }
    form.custom_held = matches!(ai::key(CUSTOM_KEY), Ok(Some(_)));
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
    // A key saved before the choice existed keeps answering.
    s.chat.provider = s.store.setting(CHOICE).unwrap_or_else(|| {
        MAKERS
            .iter()
            .zip(form.held)
            .find(|(_, held)| *held)
            .map_or("", |(maker, _)| maker.id)
            .to_owned()
    });
    s.set.ai = form;
    name_route(s);
}

pub(super) fn name_route(s: &mut App) {
    if let Some(index) = super::settings_sub::chosen(&s.chat.provider) {
        s.set.ai.using = Some(MAKERS[index].name.to_owned());
        return;
    }
    let chosen = MAKERS
        .iter()
        .zip(s.set.ai.held)
        .find(|(maker, held)| *held && maker.id == s.chat.provider);
    s.set.ai.using = if let Some((maker, _)) = chosen {
        Some(maker.name.to_owned())
    } else if !s.chat.provider.is_empty() {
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
    s.chat.provider = id.to_owned();
    write(s, CHOICE, id);
}

fn save_card_key(s: &mut App, index: usize) {
    let key = s.set.ai.keys[index].text.clone();
    let outcome = ai::save_key(MAKERS[index].id, &key).map(|()| {
        s.set.ai.keys[index] = TextEdit::new("");
        s.set.ai.held[index] = true;
        "API key saved"
    });
    tell(s, outcome);
}

fn save_card_model(s: &mut App, index: usize) -> bool {
    let model = s.set.ai.models[index].text.trim().to_owned();
    if model.is_empty() {
        return false;
    }
    write(s, &ai::model_setting(MAKERS[index].id), &model);
    true
}

fn use_card(s: &mut App, index: usize) {
    if s.set.ai.held[index] && save_card_model(s, index) {
        choose(s, MAKERS[index].id);
        tell(s, Ok("Assistant now uses this provider"));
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

fn note(words: String, k: &Kit) -> El {
    text(words)
        .font(face(12.0, 400.0).lh(16.0))
        .color(k.c.text_faint)
        .wrap()
}

fn card(s: &App, index: usize, k: &Kit) -> El {
    let maker = &MAKERS[index];
    let form = &s.set.ai;
    let held = form.held[index];
    let by_account = super::settings_sub::chosen(&s.chat.provider) == Some(index);
    let active = by_account || held && s.chat.provider == maker.id;
    let active_key = held && s.chat.provider == maker.id;
    let mut title = row().w_full().gap(8.0).center_y().child(
        text(maker.name)
            .font(face(14.0, 500.0))
            .color(k.c.text_base),
    );
    if active {
        title = title.child(
            row()
                .h(19.0)
                .px(7.0)
                .gap(4.0)
                .center_y()
                .radius(10.0)
                .fill(ui::rgb(OK).alpha(0.14))
                .child(icon(&ui::CHECK, 11.0).color(ui::rgb(OK)))
                .child(
                    text(t("Used by Assistant"))
                        .font(face(12.0, 500.0))
                        .color(ui::rgb(OK)),
                ),
        );
    }
    let words = row()
        .gap(6.0)
        .center_y()
        .child(note(
            t(if held {
                "Saved in this computer's credential store."
            } else {
                "Pay per use. Stored in this computer's credential store."
            })
            .to_owned(),
            k,
        ))
        .child(
            row()
                .gap(3.0)
                .center_y()
                .child(
                    text(t("Get a key"))
                        .font(face(12.0, 500.0))
                        .color(k.c.text_base),
                )
                .child(icon(&ui::EXTERNAL, 11.0).color(k.c.text_weak))
                .key(format!("ai-get-{}", maker.id))
                .on_press(move |s: &mut App| {
                    if let Err(error) =
                        vestra_core::open_in_os(std::path::Path::new(MAKERS[index].key_url))
                    {
                        s.set.ai.error = Some(error);
                    }
                }),
        );
    let controls = if held {
        // The saved key keeps its own masked field — swapping it for the model input made
        // users think their key had turned into a model name. Both stay editable here.
        row()
            .gap(6.0)
            .center_y()
            .child(
                input(&form.keys[index], "********", 130.0)
                    .secure()
                    .on_edit(move |s: &mut App| &mut s.set.ai.keys[index])
                    .on_submit(move |s: &mut App, _: &mut Tx| save_card_key(s, index))
                    .build(k)
                    .key(format!("ai-key-{}", maker.id)),
            )
            .child(
                input(&form.models[index], maker.model, 150.0)
                    .on_edit(move |s: &mut App| &mut s.set.ai.models[index])
                    .on_submit(move |s: &mut App, _: &mut Tx| {
                        save_card_model(s, index);
                    })
                    .build(k)
                    .key(format!("ai-model-{}", maker.id)),
            )
    } else {
        row()
            .gap(6.0)
            .center_y()
            .child(
                input(&form.keys[index], t("Paste the key here"), 260.0)
                    .secure()
                    .on_edit(move |s: &mut App| &mut s.set.ai.keys[index])
                    .on_submit(move |s: &mut App, _: &mut Tx| save_card_key(s, index))
                    .build(k)
                    .key(format!("ai-key-{}", maker.id)),
            )
            .child(
                btn(
                    None,
                    t("Save"),
                    Look::Outline,
                    form.keys[index].text.trim().is_empty(),
                    k,
                )
                .key(format!("ai-save-{}", maker.id))
                .on_press(move |s: &mut App| save_card_key(s, index)),
            )
    };
    let way = row()
        .w_full()
        .gap(12.0)
        .center_y()
        .child(
            col()
                .grow(1.0)
                .w(0.0)
                .gap(4.0)
                .child(
                    text(maker.key_label)
                        .font(face(13.0, 500.0))
                        .color(k.c.text_base),
                )
                .child(words)
                .child(el().pt(2.0).child(controls)),
        )
        .child(
            btn(None, t("Use"), Look::Outline, true, k)
                .opacity(if !held || active_key { 0.5 } else { 1.0 })
                .key(format!("ai-use-{}", maker.id))
                .on_press(move |s: &mut App| use_card(s, index)),
        );
    let keyed = maker.id != "antigravity" || held;
    let mut body = ui::card(k)
        .w_full()
        .px(14.0)
        .py(12.0)
        .gap(10.0)
        .child(title)
        .child(super::settings_sub::way(s, index, k));
    if super::settings_sub::signed(s, index) {
        body = body.child(super::settings_usage::way(s, index, k));
    }
    if keyed {
        body = body.child(way);
    }
    body.key(format!("ai-card-{}", maker.id))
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

pub(super) fn provider(s: &App, k: &Kit) -> El {
    let form = &s.set.ai;
    let mut cards = col().w_full().gap(10.0).pt(4.0);
    for (index, maker) in MAKERS.iter().enumerate() {
        // Antigravity answers through a Google account; its key card stays only to remove an old key.
        let _ = maker;
        cards = cards.child(card(s, index, k));
    }
    cards = cards.child(super::settings_usage::card(s, k));
    if !s.chat.provider.is_empty() {
        cards = cards.child(
            row().child(
                text(t("Stop using these in Assistant"))
                    .font(face(12.0, 500.0))
                    .color(k.c.text_weak)
                    .key("ai-stop")
                    .on_press(|s: &mut App| {
                        choose(s, "");
                        tell(s, Ok("Assistant no longer uses these providers"));
                    }),
            ),
        );
    }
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
        .child(
            input(&form.key, key_hint, 260.0)
                .secure()
                .on_edit(|s: &mut App| &mut s.set.ai.key)
                .on_submit(save_custom)
                .build(k)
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
            t("Only used by Assistant. Each API key is stored in this computer's credential store."),
            k,
        ))
        .child(cards)
        .child(sub(
            t("Other provider"),
            t("For Ollama or a custom URL. This API key is stored in this computer's credential store."),
            k,
        ))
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
