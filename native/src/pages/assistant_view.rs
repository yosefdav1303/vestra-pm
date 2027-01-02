//! The Assistant page: chat history on the left, the thread, and the composer.

use rune::{El, TextEdit, Tx, col, el, icon, row, spacer, text};
use rune_kit::{Kit, Markdown, SelectOption, TextArea, TextInput};

use super::ai::MAKERS;
use super::assistant::{ask, save_chats};
use super::assistant_more::answer_tools;
#[cfg(test)]
use super::assistant_more::{archived, chat_row};
use super::parts::{Look, btn, face};
use crate::i18n::t;
use crate::ui::{self, Finish};
use crate::{App, select};

pub(super) fn tool(glyph: &'static rune::Icon, label: &str, k: &Kit) -> El {
    el().size(28.0, 28.0)
        .center()
        .radius(7.0)
        .hover_fill(k.c.layer_02)
        .role("button")
        .label(label.to_owned())
        .focusable(true)
        .child(icon(glyph, 15.0).color(k.c.text_faint))
}

#[cfg(test)]
pub(super) fn new_chat(s: &mut App) {
    // An answer on its way belongs to the open conversation, so it stays open until then.
    if s.chat.busy() {
        return;
    }
    s.chat.switch_draft(None);
    s.chat.close();
    s.bot_ui.msg_menu = None;
    super::bot_view::show_chat(s);
}

#[cfg(test)]
fn add_folder(s: &mut App, _: &mut Tx) {
    let name = s.chat.folder.text.trim().to_owned();
    if name.is_empty() || s.chat.folders.contains(&name) {
        return;
    }
    s.chat.folders.push(name);
    s.chat.folder = TextEdit::new("");
    save_chats(s);
}

/// The open bot's conversations whose title or words contain `find`.
#[cfg(test)]
pub(super) fn history(s: &App, k: &Kit, find: &str, mut list: El) -> El {
    let c = &k.c;
    let find = find.trim().to_lowercase();
    let shown = |chat: &super::assistant::SavedChat| {
        find.is_empty()
            || chat.title.to_lowercase().contains(&find)
            || chat
                .turns
                .iter()
                .any(|(_, words)| words.to_lowercase().contains(&find))
    };
    if s.chat.chats.is_empty() && s.chat.folders.is_empty() && s.chat.archived.is_empty()
        || !find.is_empty() && !s.chat.chats.iter().any(shown)
    {
        return list.child(
            text(t(if find.is_empty() {
                "No chats yet"
            } else {
                "No conversation matches this search."
            }))
            .font(face(13.0, 400.0))
            .color(c.text_muted)
            .wrap(),
        );
    }
    list = list.child(
        el().w_full().pt(8.0).pb(12.0).child(
            row()
                .w_full()
                .h(28.0)
                .pl(8.0)
                .pr(2.0)
                .center_y()
                .radius(8.0)
                .border(1.0, c.border_muted)
                .child(
                    TextInput::new(&s.chat.folder)
                        .plain()
                        .text_style(face(12.0, 400.0))
                        .placeholder(t("New folder…"))
                        .width(None)
                        .on_edit(|s: &mut App| &mut s.chat.folder)
                        .on_submit(add_folder)
                        .build(k)
                        .key("chat-folder")
                        .grow(1.0)
                        .w(0.0),
                )
                .child(
                    tool(&ui::PLUS, t("Create folder"), k)
                        .size(22.0, 22.0)
                        .key("chat-folder-add")
                        .on_press_tx(add_folder),
                ),
        ),
    );
    for (index, folder) in s.chat.folders.iter().enumerate() {
        // A folder named after a project wears that project's tile.
        let mark = s
            .store
            .projects
            .iter()
            .find(|project| project.name.eq_ignore_ascii_case(folder))
            .map_or_else(
                || icon(&ui::FOLDER, 14.0).color(c.text_faint),
                |project| ui::project_tile(project, 18.0),
            );
        list = list.child(
            row()
                .w_full()
                .h(28.0)
                .mt(if index == 0 { 0.0 } else { 8.0 })
                .px(6.0)
                .gap(6.0)
                .center_y()
                .child(mark)
                .child(
                    text(folder.clone())
                        .font(face(12.0, 500.0))
                        .color(c.text_muted)
                        .truncate(),
                ),
        );
        let inside: Vec<_> = s
            .chat
            .chats
            .iter()
            .filter(|chat| &chat.folder == folder && shown(chat))
            .collect();
        if inside.is_empty() && find.is_empty() {
            list = list.child(
                el().pl(24.0).pb(7.0).child(
                    text(t("No chats yet"))
                        .font(face(12.0, 400.0))
                        .color(c.text_faint),
                ),
            );
        }
        for chat in inside {
            list = list.child(chat_row(s, chat.id, &chat.title, k));
        }
    }
    let loose: Vec<_> = s
        .chat
        .chats
        .iter()
        .filter(|chat| !s.chat.folders.contains(&chat.folder) && shown(chat))
        .collect();
    if !loose.is_empty() {
        list = list.child(
            el().px(8.0)
                .pt(8.0)
                .pb(6.0)
                .child(ui::eyebrow(t("Chats"), k)),
        );
    }
    for chat in loose {
        list = list.child(chat_row(s, chat.id, &chat.title, k));
    }
    list.children(archived(s, k))
}

pub(super) fn ask_latest(s: &mut App, tx: &mut Tx, design: bool) {
    if super::assistant_queue::should_queue(s) {
        super::assistant_queue::enqueue(s, design);
    } else {
        ask(s, design);
    }
    if s.palette.open {
        tx.focus("palette-input", false);
    }
    tx.scroll_to_bottom("chat-thread-scroll");
}

pub(super) fn article(words: &str, k: &Kit) -> El {
    Markdown::new(words.to_owned())
        .selectable(true)
        .on_link_tx(|_: &mut App, destination, tx: &mut Tx| {
            if let Ok(url) = url::Url::parse(destination)
                && matches!(url.scheme(), "https" | "http")
                && url.username().is_empty()
                && url.password().is_none()
            {
                tx.open_url(url.as_str()).ok();
            }
        })
        .build(k)
}

fn connect(key: &'static str, k: &Kit) -> El {
    btn(None, t("Connect AI"), Look::Outline, true, k)
        .key(key)
        .on_press(super::settings_ai::open)
}

/// The space at the sides of the conversation, and the face with its gap beside an answer.
const SIDE: f32 = 20.0;
const FACE: f32 = 26.0;
const FACE_GAP: f32 = 12.0;
/// How much of the conversation above a report shows when the page scrolls to it.
const ABOVE: f32 = 110.0;

/// How wide the conversation and its field get. Longer lines are hard to follow.
const READABLE: f32 = 780.0;
/// Messages on the page before older ones are asked for. The chat of a bot never ends, and
/// drawing all of it would make every keystroke slow.
const RECENT: usize = 60;

/// The first message on the page.
fn first(chat: &super::assistant::Chat) -> usize {
    chat.thread.len().saturating_sub(RECENT + chat.older)
}

/// Brings a message of the open chat into sight, however old it is.
pub(super) fn go_to(s: &mut App, turn: usize) {
    let hidden = first(&s.chat).saturating_sub(turn);
    if hidden > 0 {
        s.chat.older += hidden + RECENT / 2;
    }
    s.chat.reveal = Some(turn);
}

fn thread(s: &App, k: &Kit, space: f32) -> El {
    let room = (space - 2.0 * SIDE).min(READABLE) - FACE - FACE_GAP;
    let c = &k.c;
    let (fill, ink) = super::bot_view::bubble(s, k);
    let mut list = col().w_full().max_w(READABLE).py(26.0).gap(24.0);
    let from = first(&s.chat);
    if from > 0 {
        list = list.child(
            row().key("chat-older-row").w_full().justify_center().child(
                btn(Some(&ui::CHEVRON_UP), t("Show earlier messages"), Look::Ghost, true, k)
                    .key("chat-older")
                    .on_press(move |s: &mut App| {
                        s.chat.older += RECENT;
                        s.chat.reveal = Some(from);
                    }),
            ),
        );
    }
    for (index, (mine, words)) in s.chat.thread.iter().enumerate().skip(from) {
        if *mine {
            // Beside it stands the button that copies it.
            let bubble = (space - 2.0 * SIDE - 34.0).clamp(120.0, 578.0);
            let bubble = el()
                .key(format!("chat-mine-{index}"))
                .on_secondary_press(move |s: &mut App, at, _| {
                    s.bot_ui.msg_menu = super::assistant_more::message_copy_text(&s.chat.thread, index)
                        .map(|words| (words, at.x, at.y));
                })
                .max_w(bubble)
                .shrink()
                .min_w(0.0)
                .px(14.0)
                .py(10.0)
                .fill(fill)
                .corners([14.0, 14.0, 4.0, 14.0])
                .child(
                    text(words.clone())
                        .font(face(14.0, 400.0).lh(20.0))
                        .color(ink)
                        .wrap()
                        .max_w(bubble - 28.0)
                        .min_w(0.0),
                );
            list = list.child(
                row()
                    .key(format!("chat-asked-{index}"))
                    .w_full()
                    .gap(4.0)
                    .center_y()
                    .child(el().key(format!("chat-from-{index}")).pin(Some(0.0), Some(-ABOVE), None, Some(0.0)).w(1.0))
                    .child(spacer())
                    .child(super::assistant_more::copy_mine(index, words, k))
                    .child(bubble),
            );
            continue;
        }
        let said = super::assistant_side::listed(words);
        list = list.child(
            row()
                .key(format!("chat-turn-{index}"))
                .w_full()
                .gap(FACE_GAP)
                // Scrolling to a report goes to this, so what was said before it stays in sight.
                .child(el().key(format!("chat-from-{index}")).pin(Some(0.0), Some(-ABOVE), None, Some(0.0)).w(1.0))
                .child(
                    el().key(format!("bot-face-turn-{index}"))
                        .child(super::bot_view::still_face(s, FACE, k)),
                )
                .child(
                    col()
                        .on_secondary_press(move |s: &mut App, at, tx| {
                            // Rune supplies the visible selected text. Only accept a selection
                            // wholly inside this answer, never one from another turn or input.
                            let key = format!("chat-turn-{index}");
                            let selected = tx.text_selection().filter(|sel| {
                                !sel.text().is_empty()
                                    && sel.texts().iter().any(|part| part.is_selected())
                                    && sel.texts().iter().filter(|part| part.is_selected())
                                        .all(|part| part.path().split('/').any(|segment| segment == key))
                            }).map(|sel| sel.text().to_owned());
                            s.bot_ui.msg_menu = selected
                                .or_else(|| super::assistant_more::answer_copy_text(s, index))
                                .map(|words| (words, at.x, at.y));
                        })
                        .grow(1.0)
                        .w(0.0)
                        .gap(8.0)
                        .children(super::bot_turn::hand::card(s, index, k))
                        .child(super::assistant_tables::reply(&said.shown(), index, room, k))
                        .children(super::bot_do::card(s, index, k))
                        .children(super::bot_turn::card(s, index, k))
                        .children(super::assistant_act::card(s, index, k))
                        .children(super::bot_calendar::card(s, index, k))
                        .children(super::bot_actions::card(s, index, k))
                        .children(super::bot_requests::card(s, index, k))
                        .children(answer_tools(s, index, &said, k)),
                ),
        );
    }
    if s.chat.busy() {
        list = list.child(super::bot_work::live(s, k));
    }
    if let Some(said) = &s.chat.said {
        list = list.child(
            text(said.clone())
                .font(face(12.0, 400.0))
                .color(c.text_faint)
                .wrap()
                .w_full(),
        );
    }
    // A full model is a wait and not a mistake, so it does not stand there in red.
    let full = s.chat.error.as_deref().is_some_and(crate::acp::errors::says_full);
    if let Some(words) = s.chat.error.as_ref().filter(|_| full) {
        list = list.child(
            row()
                .key("chat-full")
                .w_full()
                .gap(8.0)
                .center_y()
                .child(icon(&ui::CLOCK, 14.0).color(c.text_muted))
                .child(
                    text(words.clone())
                        .font(face(13.0, 400.0))
                        .color(c.text_base)
                        .wrap()
                        .grow(1.0)
                        .w(0.0),
                ),
        );
    }
    if let Some(error) = s.chat.error.as_ref().filter(|_| !full) {
        list = list.child(
            text(error.clone())
                .font(face(13.0, 400.0))
                .color(c.danger.fg)
                .wrap()
                .w_full(),
        );
    }
    if s.chat.mcp_connect {
        list=list.child(row().child(btn(None,t("Connect local MCP"),Look::Outline,false,k).key("chat-connect-mcp").on_press(super::bot_view::show_connector_settings)));
    }
    if s.chat.connect && (s.chat.said.is_some() || s.chat.error.is_some()) {
        list = list.child(row().child(connect("chat-connect-now", k)));
    }
    if s.chat.can_retry() {
        list = list.child(
            row()
                .gap(8.0)
                .child(
                    btn(Some(&ui::REFRESH), t("Try again"), Look::Outline, true, k)
                        .key("chat-retry")
                        .on_press(super::assistant::retry),
                )
                .child(
                    btn(None, t("AI settings"), Look::Ghost, true, k)
                        .key("chat-retry-provider")
                        .on_press(super::settings_ai::open),
                ),
        );
    }
    list
}

fn encode_model_choice(provider: &str, via: &str, model: &str) -> String {
    format!("{provider}|{via}|{model}")
}

fn split_model_choice(value: &str) -> Option<(&str, &str, &str)> {
    let mut parts = value.splitn(3, '|');
    match (parts.next(), parts.next(), parts.next()) {
        (Some(provider), Some(via), Some(model)) if !provider.is_empty() => {
            Some((provider, via, model))
        }
        _ => None,
    }
}

/// The first entry of the list: whatever Settings answers with.
const DEFAULT: &str = "default";
/// A key opens dozens of models. The newest fit the list; Settings shows the rest.
const KEY_MODELS: usize = 12;

fn current_model_choice(s: &App) -> String {
    match super::bot_model::own(s, s.bot_ui.active) {
        // A model chosen at another address is not the one of the same name offered now.
        Some(to) if to.via == "custom" && !super::ai::same_base(s, to) => {
            encode_model_choice("custom", "moved", &to.model)
        }
        Some(to) => encode_model_choice(&to.provider, &to.via, &to.model),
        None if super::ai::default_model(s).is_some() => DEFAULT.to_owned(),
        None => String::new(),
    }
}

/// The model alone, by the name its provider gives it.
fn model_words(s: &App, to: &crate::bots::ModelRef) -> String {
    let index = MAKERS.iter().position(|maker| maker.id == to.provider);
    let subs = &s.set.ai.subs;
    let id = match index {
        Some(index) if to.via == "subscription" && to.model.is_empty() => subs.current(index),
        _ => to.model.as_str(),
    };
    let listed = index.and_then(|index| {
        if to.via == "key" {
            let offered = &s.set.ai.offers[index].list;
            return offered.iter().find(|model| model.id == id).map(|model| &model.name);
        }
        let mut offered = subs.models(index).iter();
        offered.find(|model| model.id == id).map(|model| &model.name)
    });
    match (listed, index) {
        (Some(name), _) => name.clone(),
        (None, Some(index)) if id.is_empty() => MAKERS[index].name.to_owned(),
        _ => id.to_owned(),
    }
}

/// The provider and its model, such as "ChatGPT · GPT-5".
fn model_label(s: &App, to: &crate::bots::ModelRef) -> String {
    let words = maker_and_model(s, to);
    if to.via == "key" {
        format!("{words} · {}", t("API key"))
    } else {
        words
    }
}

/// "Claude · Opus 5.6", or only "Claude" for the model its maker picks. A bare "Default
/// (recommended)" does not say which AI answers.
pub(super) fn maker_and_model(s: &App, to: &crate::bots::ModelRef) -> String {
    let model = model_words(s, to);
    match MAKERS.iter().find(|maker| maker.id == to.provider) {
        Some(maker) if model == maker.name || model.to_lowercase().starts_with("default") => {
            maker.name.to_owned()
        }
        Some(maker) => format!("{} · {model}", maker.name),
        None => model,
    }
}

/// Every model that can answer now, with its provider, and the open bot's choice. Empty when
/// nothing is connected.
pub(super) fn model_picks(s: &App) -> (Vec<(String, String, Option<String>)>, String) {
    let custom_models = super::settings_models::saved_models(s);
    let mut options = Vec::new();
    let current = current_model_choice(s);
    if let Some(to) = super::ai::default_model(s) {
        let from = t("Default from Settings").to_owned();
        options.push((DEFAULT.to_owned(), maker_and_model(s, &to), Some(from)));
    }
    let group = s.store.setting("provider.name").filter(|name| !name.is_empty());
    if custom_models.is_empty() {
        let model = s.store.setting("provider.model").unwrap_or_default();
        if super::settings_ai::custom_ready(s) && !model.trim().is_empty() {
            let value = encode_model_choice("custom", "custom", &model);
            options.push((value, model, group.clone()));
        }
    } else {
        for model in &custom_models {
            let value = encode_model_choice("custom", "custom", &model.id);
            options.push((value, model.id.clone(), group.clone()));
        }
    }
    for (index, maker) in MAKERS.iter().enumerate() {
        let name = Some(maker.name.to_owned());
        if super::settings_sub::signed(s, index) {
            let models = s.set.ai.subs.models(index);
            if models.is_empty() {
                let model = super::settings_sub::picked(s, index);
                let value = encode_model_choice(maker.id, "subscription", &model);
                let label = if model.is_empty() {
                    t("Default model").to_owned()
                } else {
                    model
                };
                options.push((value, label, name.clone()));
            }
            for model in models {
                let value = encode_model_choice(maker.id, "subscription", &model.id);
                let from = if s.set.ai.subs.is_new(index, &model.id) {
                    Some(format!("{} · {}", maker.name, t("New")))
                } else {
                    name.clone()
                };
                options.push((value, model.name.clone(), from));
            }
        }
        if s.set.ai.holds_key(index) {
            let from = Some(format!("{} · {}", maker.name, t("API key")));
            let saved = super::settings_ai::key_model(s, index);
            let list = &s.set.ai.offers[index].list;
            let mut offered = super::settings_models::for_chat(maker.kind, list);
            offered.truncate(KEY_MODELS);
            if !offered.iter().any(|model| model.id == saved) {
                let shown = list.iter().find(|model| model.id == saved);
                let words = shown.map_or(&saved, |model| &model.name).clone();
                let value = encode_model_choice(maker.id, "key", &saved);
                options.push((value, words, from.clone()));
            }
            for model in offered {
                let value = encode_model_choice(maker.id, "key", &model.id);
                options.push((value, model.name.clone(), from.clone()));
            }
        }
    }
    if let Some(to) = super::bot_model::own(s, s.bot_ui.active)
        && !options.iter().any(|(id, _, _)| *id == current)
    {
        // A custom model typed earlier still answers at the same address.
        let note = if to.via == "custom" && super::ai::same_base(s, to) {
            group
        } else {
            Some(t("Not available").to_owned())
        };
        options.push((current.clone(), model_label(s, to), note));
    }
    if options.is_empty() {
        return (options, current);
    }
    if current.is_empty() {
        options.insert(0, (String::new(), t("Choose a model").to_owned(), None));
    }
    options.push((SETUP.to_owned(), t("Connect another AI").to_owned(), None));
    (options, current)
}

/// The open bot's model in words, for its profile.
pub(super) fn model_name(s: &App) -> String {
    match super::assistant::model(s) {
        Some(to) if super::bot_model::own(s, s.bot_ui.active).is_some() => model_label(s, &to),
        Some(to) => format!("{} · {}", model_label(s, &to), t("Default from Settings")),
        None => t("No AI connected").to_owned(),
    }
}

/// The last entry in the model list opens Settings instead of choosing a model.
const SETUP: &str = "setup";

/// Gives the open bot a model. Settings, Notch and other bots keep theirs.
pub(super) fn pick_model(s: &mut App, value: &str) {
    let id = s.bot_ui.active;
    if value == SETUP {
        return super::settings_ai::open(s);
    }
    if value == DEFAULT {
        super::bot_view::change(s, |fleet, db| fleet.set_model(db, id, None));
        return;
    }
    let Some((provider, via, model)) = split_model_choice(value) else {
        return;
    };
    if via == "moved" {
        return;
    }
    let to = crate::bots::ModelRef {
        provider: provider.to_owned(),
        via: via.to_owned(),
        model: model.to_owned(),
        base: (via == "custom").then(|| s.store.setting("provider.url").unwrap_or_default()),
    };
    super::bot_view::change(s, |fleet, db| fleet.set_model(db, id, Some(&to)));
}

/// How long the model may think, and the mark of those choices in the list of models.
const LEVELS: [(&str, &str); 4] = [("off", "Off"), ("low", "Low"), ("medium", "Medium"), ("high", "High")];
const THINKS: &str = "reasoning:";

fn think(s: &mut App, level: &str) {
    s.chat.reasoning = level.to_owned();
    s.store.write(|db| vestra_core::write_setting(db, super::assistant::REASONING, level));
}

/// The AI model the open bot answers with, and how long it thinks. None when no AI is connected.
pub(super) fn model_picker(s: &App, k: &Kit, layer: &mut Vec<El>) -> Option<El> {
    let (models, model_choice) = model_picks(s);
    if models.is_empty() {
        return None;
    }
    let chosen = match super::assistant::model(s) {
        Some(to) => Some(maker_and_model(s, &to)),
        None => models
            .iter()
            .find(|(id, _, _)| *id == model_choice)
            .map(|(_, model, _)| model.clone()),
    };
    // How long the model thinks stands with the models, above them so a long list hides nothing.
    let level = s.chat.reasoning.as_str();
    let levels = LEVELS.iter().map(|(id, name)| {
        let name = if *id == level { format!("{} · {}", t(name), t("in use")) } else { t(name).to_owned() };
        SelectOption::new(format!("{THINKS}{id}"), name).group(t("Reasoning mode"))
    });
    let chosen = chosen.map(|model| match LEVELS.iter().find(|(id, _)| *id == level && *id != "off") {
        Some((_, name)) => format!("{model} ({})", t(name).to_lowercase()),
        None => model,
    });
    let model_options = models
        .into_iter()
        .map(|(id, model, provider)| match provider {
            Some(provider) => SelectOption::new(id, format!("{model} · {provider}")),
            None => SelectOption::new(id, model),
        })
        .map(|option| option.group(t("AI model")));
    let model_options = levels.chain(model_options).collect();
    let picker = select(
        s,
        "chat-model",
        model_options,
        Some(&model_choice),
        |s: &mut App, value: &str| match value.strip_prefix(THINKS) {
            Some(level) => think(s, level),
            None => pick_model(s, value),
        },
    );
    // The popup shows long model names in full. The button gives way instead.
    let picker = picker.current_label(chosen).label(t("AI model")).menu_width(360.0);
    Some(picker.build(k, layer).shrink().min_w(0.0))
}

fn composer(s: &App, k: &Kit, layer: &mut Vec<El>) -> El {
    let c = &k.c;
    let connected = !model_picks(s).0.is_empty();
    // Shown while a project is picked, so it is clear whose notes and tasks the bot reads.
    let limited = super::bot_view::scope(s).is_some();
    let picking = !limited && super::assistant_side::project(s).is_some();
    let project = picking.then(|| {
        super::assistant_side::project_picker(s, "chat-project", t("No project"), k, layer)
    });
    // One row like a chat bar: + , the text field, Send. The field grows upward when the text
    // has several lines, so the controls stay on its last line. The AI model is in the card
    // behind the name of the bot.
    let line = row()
        .key("composer-line")
        .w_full()
        .gap(8.0)
        .items_end()
        .child(super::assistant_plus::button(s, k, layer))
        .child(
            TextArea::new(&s.chat.prompt)
                .plain()
                .width(None)
                .auto_grow(1, 160)
                .placeholder(if s.chat.thread.is_empty() {
                    t("Write work for {0}").replace("{0}", super::bot_view::name(s))
                } else {
                    t("Ask a follow-up…").to_owned()
                })
                .on_edit(|s: &mut App| &mut s.chat.prompt)
                .on_input_paste(|s: &mut App, content, _| {
                    super::assistant_attach::paste(s, content)
                })
                // Enter sends; Shift+Enter keeps its newline.
                .on_key(|s: &mut App, key: &rune::KeyEvent, tx: &mut Tx| {
                    if super::assistant_plus::typed(s, key, tx) {
                        return true;
                    }
                    if key.key != rune::Key::Enter || key.mods.shift {
                        return false;
                    }
                    ask_latest(s, tx, false);
                    true
                })
                .build(k)
                .key("chat-input")
                .grow(1.0)
                .min_w(0.0),
        )
        .children((!connected).then(|| connect("chat-connect", k)))
        .children(s.chat.busy().then(|| stop_button(k)))
        .child(send(s, k));
    // Its own line, so a long project name never pushes Send out of a narrow window.
    let project = project.map(|picker| row().w_full().child(picker));
    let card = col()
        .key("chat-composer-card")
        .w_full()
        .px(15.0)
        .pt(14.0)
        .pb(12.0)
        .gap(8.0)
        .radius(19.0)
        .surface(k)
        .border(1.0, c.border_base)
        // By night the field stands out by its shade, by day by its line and shadow.
        .fill(if ui::theme().light { c.layer_01 } else { c.layer_02 })
        .children(super::assistant_queue::panel(s, k))
        .children(super::assistant_attach::chips(s, k))
        .children(skill_hints(s, k))
        .children(project)
        .child(line);
    col().w_full().max_w(READABLE + 2.0 * SIDE).px(SIDE).pb(20.0).child(card)
}

/// Stop remains separate from Send while the bot works.
fn stop_button(k: &Kit) -> El {
    let c = &k.c;
    el().size(32.0, 32.0)
        .radius(16.0)
        .center()
        .fill(c.layer_02)
        .border(1.0, c.border_base)
        .role("button")
        .label(t("Stop"))
        .key("bot-stop")
        .focusable(true)
        .press_on_return()
        .child(el().size(10.0, 10.0).radius(2.5).fill(c.text_base))
        .on_press(super::assistant::stop)
}

/// The round button always sends the composer, or queues it during an active turn.
fn send(s: &App, k: &Kit) -> El {
    let c = &k.c;
    let ready = !s.chat.prompt.text.trim().is_empty() || !s.chat.docs.is_empty();
    el()
        .size(32.0, 32.0)
        .radius(16.0)
        .center()
        .fill(if ready { c.bg_contrast } else { ui::blend(c.layer_02, c.text_base, 0.08) })
        .role("button")
        .focusable(true)
        .press_on_return()
        .label(t(if super::assistant_queue::should_queue(s) { "Queue message" } else { "Send" }))
        .key("ask")
        .child(icon(&ui::ARROW_UP, 15.0).color(if ready { c.text_contrast } else { c.text_muted }))
        .on_press_tx(|s: &mut App, tx: &mut Tx| ask_latest(s, tx, false))
}

/// Slash-command autocomplete over the composer: typing `/ta` lists the commands and
/// installed skills starting with it. Clicking one writes it into the prompt, ready for
/// the request itself. Purely derived from the prompt text, so it needs no state.
fn skill_hints(s: &App, k: &Kit) -> Vec<El> {
    let prompt = s.chat.prompt.text.trim_start();
    let Some(fragment) = prompt.strip_prefix('/') else {
        return Vec::new();
    };
    // Once the command is complete and the request is being typed, the hints step away.
    if fragment.contains(char::is_whitespace) {
        return Vec::new();
    }
    let fragment = fragment.to_lowercase();
    let mut rows: Vec<El> = Vec::new();
    let add = |id: &str, hint: String, rows: &mut Vec<El>| {
        if rows.len() >= 6 || !fragment.is_empty() && !id.starts_with(fragment.as_str()) {
            return;
        }
        let written = format!("/{id} ");
        rows.push(
            row()
                .w_full()
                .min_h(26.0)
                .px(8.0)
                .gap(8.0)
                .center_y()
                .radius(7.0)
                .hover_fill(k.c.hover)
                .role("button")
                .label(hint.clone())
                .key(format!("skill-hint-{id}"))
                .on_press_tx(move |s: &mut App, tx: &mut Tx| {
                    if s.chat.docs.is_empty() && super::palette::local(s, written.trim()) {
                        if s.palette.open {
                            tx.focus("palette-input", false);
                        }
                        return;
                    }
                    s.chat.prompt = rune::TextEdit::new(written.clone());
                    tx.focus("chat-input", false);
                })
                .child(
                    text(format!("/{id}"))
                        .font(face(12.0, 500.0))
                        .color(ui::rgb("#6bbfe8")),
                )
                .child(
                    text(hint)
                        .font(face(12.0, 400.0))
                        .color(k.c.text_muted)
                        .truncate(),
                ),
        );
    };
    add(
        "diagram",
        t("Draw the request as a diagram").to_owned(),
        &mut rows,
    );
    add(
        "document",
        t("Write the request as a document").to_owned(),
        &mut rows,
    );
    for (id, label, _) in super::palette::COMMANDS {
        if !s.set.pack.skills.iter().any(|skill| skill.id == id) {
            add(id, t(label).to_owned(), &mut rows);
        }
    }
    for skill in &s.set.pack.skills {
        add(&skill.id.clone(), skill.hint.clone(), &mut rows);
    }
    if rows.is_empty() {
        return rows;
    }
    vec![
        col()
            .w_full()
            .gap(1.0)
            .py(4.0)
            .radius(10.0)
            .fill(ui::sunk(k))
            .children(rows)
            .key("skill-hints"),
    ]
}

/// The conversation in `space` points of width.
pub fn assistant(s: &App, k: &Kit, layer: &mut Vec<El>, space: f32) -> El {
    if s.chat.history_locked {
        // Read-only recovery: never expose action cards or a composer if the migration could not
        // be committed. The original stored histories and archive remain untouched.
        let mut history = col().w_full().grow(1.).min_h(0.).gap(12.).px(20.).py(18.).scroll(rune::ScrollSpec::default());
        let cap = super::chat_migration::BACKUPS_FULL;
        let warning = if s.chat.error.as_deref().is_some_and(|e| {
            e == cap || e == crate::i18n::speaking(Some(true), || t(cap))
        }) {
            cap
        } else {
            "Chat history could not be safely combined. Original history is unchanged."
        };
        history = history.child(text(t(warning)).wrap().color(k.c.danger.fg));
        for chat in s.chat.chats.iter().rev() {
            for (mine, words) in &chat.turns {
                let copy = words.clone();
                history = history.child(text(words.clone()).wrap().color(if *mine { k.c.text_base } else { k.c.text_muted })
                    .on_secondary_press(move |s: &mut App, at, _| { s.bot_ui.msg_menu = Some((copy.clone(), at.x, at.y)); }));
            }
        }
        return history.key("chat-history-read-only");
    }
    let empty = s.chat.thread.is_empty() && !s.chat.busy() && s.chat.error.is_none();
    let page = col().key("assistant").w_full().grow(1.).min_h(0.);
    if empty {
        return page.child(
            col()
                .key("bot-welcome")
                .w_full()
                .grow(1.)
                .min_h(0.)
                .scroll(rune::ScrollSpec::default())
                .items_center()
                .child(spacer())
                .child(super::bot_view::welcome(s, k))
                .child(composer(s, k, layer))
                .child(super::bot_view::waiting(s, k))
                .child(spacer()),
        );
    }
    // Reports that came in stay in sight above an open conversation, until they are read.
    let news = super::bot_remind::unread(s, "chat-news", k).map(|list| {
        el().w_full().px(20.).pt(10.).border_sides([0., 0., 1., 0.], k.c.border_muted).child(list)
    });
    page.children(news).child(
        col()
            .w_full()
            .grow(1.)
            .min_h(0.)
            .px(SIDE)
            .items_center()
            .scroll(rune::ScrollSpec::stick_bottom())
            .key("chat-thread-scroll")
            .child(thread(s, k, space)),
    )
    .child(
        col()
            .key("assistant-composer")
            .w_full()
            .items_center()
            .child(composer(s, k, layer)),
    )
}
