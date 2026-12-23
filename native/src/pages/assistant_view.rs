//! The Assistant page: chat history on the left, the thread, and the composer.

use rune::{El, TextEdit, Tx, col, el, icon, row, spacer, text};
use rune_kit::{Kit, Markdown, SelectAppearance, SelectOption, TextArea, TextInput};

use super::ai::MAKERS;
use super::assistant::{ask, save_chats};
use super::assistant_more::{answer_tools, archived, chat_row};
use super::parts::{Look, btn, face};
use crate::i18n::t;
use crate::{App, Page, select, ui};

/// The breadcrumb's last part: the open chat's title.
pub fn chat_name(s: &App) -> String {
    s.chat
        .current
        .and_then(|id| s.chat.chats.iter().find(|chat| chat.id == id))
        .map_or_else(|| t("New chat").to_owned(), |chat| chat.title.clone())
}

fn tool(glyph: &'static rune::Icon, label: &str, k: &Kit) -> El {
    el().size(28.0, 28.0)
        .center()
        .radius(7.0)
        .hover_fill(k.c.layer_02)
        .role("button")
        .label(label.to_owned())
        .focusable(true)
        .child(icon(glyph, 15.0).color(k.c.text_faint))
}

pub(super) fn new_chat(s: &mut App) {
    // An answer on its way belongs to the open conversation, so it stays open until then.
    if s.chat.busy() {
        return;
    }
    s.chat.switch_draft(None);
    (s.chat.thread, s.chat.current, s.chat.error) = (Vec::new(), None, None);
    s.chat.acts.clear();
    s.chat.slots.clear();
    s.chat.drafts.clear();
    s.chat.outcomes.clear();
    s.chat.prompt.focused = true;
    s.chat.used.clear();
    s.chat.said = None;
    s.chat.plan = Default::default();
    super::bot_view::show_chat(s);
    s.chat.attachments.clear();
    s.chat.context_used = None;
    s.chat.context_size = None;
}

fn add_folder(s: &mut App, _: &mut Tx) {
    let name = s.chat.folder.text.trim().to_owned();
    if name.is_empty() || s.chat.folders.contains(&name) {
        return;
    }
    s.chat.folders.push(name);
    s.chat.folder = TextEdit::new("");
    save_chats(s);
}

pub(super) fn history(s: &App, k: &Kit, mut list: El) -> El {
    let c = &k.c;
    if s.chat.chats.is_empty() && s.chat.folders.is_empty() && s.chat.archived.is_empty() {
        return list;
    }
    list = list.child(
        row()
            .w_full()
            .gap(5.0)
            .pt(8.0)
            .pb(12.0)
            .center_y()
            .child(
                row()
                    .grow(1.0)
                    .w(0.0)
                    .h(27.0)
                    .px(8.0)
                    .center_y()
                    .radius(8.0)
                    .fill(c.page)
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
                            .key("chat-folder"),
                    ),
            )
            .child(
                tool(&ui::PLUS, t("Create folder"), k)
                    .key("chat-folder-add")
                    .on_press_tx(add_folder),
            ),
    );
    for folder in &s.chat.folders {
        list = list.child(
            row()
                .w_full()
                .h(28.0)
                .px(6.0)
                .gap(6.0)
                .center_y()
                .child(icon(&ui::FILES, 14.0).color(c.text_faint))
                .child(
                    text(folder.clone())
                        .font(face(11.0, 700.0))
                        .color(c.text_faint)
                        .truncate(),
                ),
        );
        let inside: Vec<_> = s
            .chat
            .chats
            .iter()
            .filter(|chat| &chat.folder == folder)
            .collect();
        if inside.is_empty() {
            list = list.child(
                el().pl(24.0).pb(7.0).child(
                    text(t("No chats yet"))
                        .font(face(11.5, 400.0))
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
        .filter(|chat| !s.chat.folders.contains(&chat.folder))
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

fn bot_icon(k: &Kit) -> El {
    el().size(26.0, 26.0)
        .radius(7.0)
        .center()
        .fill(k.c.layer_02)
        .child(icon(&ui::ASSISTANT, 14.0).color(ui::rgb("#60a5fa")))
}

fn ask_latest(s: &mut App, tx: &mut Tx, design: bool) {
    ask(s, design);
    if s.palette.open {
        tx.focus("palette-input", false);
    }
    tx.scroll_to_bottom("chat-thread-scroll");
}

pub(super) fn article(words: &str, k: &Kit) -> El {
    Markdown::new(words.to_owned())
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

fn thread(s: &App, k: &Kit) -> El {
    let c = &k.c;
    let mut list = col().w_full().max_w(680.0).py(26.0).gap(18.0);
    for (index, (mine, words)) in s.chat.thread.iter().enumerate() {
        if *mine {
            list = list.child(
                row().w_full().child(spacer()).child(
                    el().max_w(578.0)
                        .px(14.0)
                        .py(10.0)
                        .fill(c.layer_02)
                        .corners([14.0, 14.0, 4.0, 14.0])
                        .child(
                            text(words.clone())
                                .font(face(13.5, 400.0).lh(20.0))
                                .color(c.text_base)
                                .wrap(),
                        ),
                ),
            );
            continue;
        }
        let said = words.clone();
        list = list.child(
            row()
                .key(format!("chat-turn-{index}"))
                .w_full()
                .gap(12.0)
                .child(bot_icon(k))
                .child(
                    col()
                        .grow(1.0)
                        .w(0.0)
                        .gap(8.0)
                        .child(article(words, k))
                        .children(super::assistant_act::card(s, index, k))
                        .children(super::bot_calendar::card(s, index, k))
                        .children(super::bot_actions::card(s, index, k))
                        .children(super::bot_requests::card(s, index, k))
                        .children(
                            (!s.chat.drafts.iter().any(|d| d.turn == index)
                                && !s.chat.slots.iter().any(|p| p.turn == index)
                                && !s.chat.acts.iter().any(|a| a.turn == index)
                                && !super::bot_requests::is_prompt(s, index))
                            .then(|| answer_tools(index, &said, k)),
                        ),
                ),
        );
    }
    if s.chat.busy() {
        list = list.child(
            row()
                .w_full()
                .gap(12.0)
                .child(bot_icon(k))
                .child(
                    text(t(if s.chat.local_search.is_some() {
                        "Searching Files…"
                    } else if s.chat.web_cancel.is_some() {
                        "Checking web sources…"
                    } else {
                        "Preparing request…"
                    }))
                    .font(face(13.5, 400.0).lh(22.0))
                    .color(c.text_muted),
                )
                .child(
                    btn(None, t("Stop"), Look::Outline, true, k)
                        .key("bot-stop")
                        .on_press(super::assistant::stop),
                ),
        );
    }
    if let Some(said) = &s.chat.said {
        list = list.child(
            text(said.clone())
                .font(face(12.0, 400.0))
                .color(c.text_faint),
        );
    }
    if let Some(error) = &s.chat.error {
        list = list.child(
            text(error.clone())
                .font(face(12.5, 400.0))
                .color(c.danger.fg)
                .wrap()
                .w_full(),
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

fn saved_subscription_model(s: &App, index: usize) -> String {
    s.store
        .setting(&super::ai::subscription_model_setting(MAKERS[index].id))
        .filter(|model| !model.trim().is_empty())
        .unwrap_or_else(|| s.set.ai.subs.current(index).to_owned())
}

fn saved_key_model(s: &App, index: usize) -> String {
    s.store
        .setting(&super::ai::model_setting(MAKERS[index].id))
        .filter(|model| !model.trim().is_empty())
        .unwrap_or_else(|| MAKERS[index].model.to_owned())
}

fn current_model_choice(s: &App) -> String {
    if let Some(index) = super::settings_sub::chosen(&s.chat.provider) {
        return encode_model_choice(
            MAKERS[index].id,
            "subscription",
            &saved_subscription_model(s, index),
        );
    }
    if let Some(index) = MAKERS.iter().position(|maker| maker.id == s.chat.provider) {
        return encode_model_choice(MAKERS[index].id, "key", &saved_key_model(s, index));
    }
    let model = s.store.setting("provider.model").unwrap_or_default();
    if !model.trim().is_empty() {
        return encode_model_choice("custom", "custom", model.trim());
    }
    String::new()
}

fn model_label(provider: &str, via: &str, model: &str) -> String {
    let name = MAKERS
        .iter()
        .find(|maker| maker.id == provider)
        .map_or(provider, |maker| maker.name);
    let model = if model.is_empty() {
        t("Default model")
    } else {
        model
    };
    if via == "key" {
        format!("{name} · {model} · {}", t("API key"))
    } else {
        format!("{name} · {model}")
    }
}

fn model_picks(s: &App) -> (Vec<SelectOption>, String) {
    let custom_models = super::settings_models::saved_models(s);
    let mut options = Vec::new();
    if custom_models.is_empty() {
        options.push(SelectOption::new("", super::settings_ai::custom_label(s)));
    } else {
        let group = s.store.setting("provider.name").unwrap_or_default();
        for model in &custom_models {
            let value = encode_model_choice("custom", "custom", &model.id);
            options.push(SelectOption::new(value, model.id.clone()).group(group.clone()));
        }
    }
    for (index, maker) in MAKERS.iter().enumerate() {
        if super::settings_sub::signed(s, index) {
            let models = s.set.ai.subs.models(index);
            if models.is_empty() {
                let model = saved_subscription_model(s, index);
                let value = encode_model_choice(maker.id, "subscription", &model);
                options.push(
                    SelectOption::new(
                        value,
                        if model.is_empty() {
                            t("Default model").to_owned()
                        } else {
                            model
                        },
                    )
                    .group(maker.name),
                );
            } else {
                for model in models {
                    let value = encode_model_choice(maker.id, "subscription", &model.id);
                    options.push(SelectOption::new(value, model.name.clone()).group(maker.name));
                }
            }
        }
        if s.set.ai.holds_key(index) {
            let model = saved_key_model(s, index);
            let value = encode_model_choice(maker.id, "key", &model);
            options.push(
                SelectOption::new(value, format!("{model} · {}", t("API key"))).group(maker.name),
            );
        }
    }
    let current = current_model_choice(s);
    if !current.is_empty() && !options.iter().any(|option| option.id() == current) {
        if let Some((provider, via, model)) = split_model_choice(&current) {
            options.push(SelectOption::new(
                current.clone(),
                model_label(provider, via, model),
            ));
        }
    }
    (options, current)
}

fn pick_model(s: &mut App, value: &str) {
    if value.is_empty() {
        super::settings_ai::choose(s, "");
        super::settings_ai::name_route(s);
        return;
    }
    let Some((provider, via, model)) = split_model_choice(value) else {
        return;
    };
    if provider == "custom" {
        super::settings_ai::choose(s, "");
        super::settings_ai::write(s, "provider.model", model);
        s.set.ai.model = TextEdit::new(model);
        // The list knows many models' context windows; keep the meter honest for this one.
        if let Some(size) = super::settings_models::saved_models(s)
            .iter()
            .find(|held| held.id == model)
            .and_then(|held| held.context)
        {
            super::settings_ai::write(s, "provider.context", &size.to_string());
            s.set.ai.context_size = Some(size);
        }
        super::settings_ai::name_route(s);
        return;
    }
    let Some(index) = MAKERS.iter().position(|maker| maker.id == provider) else {
        return;
    };
    if via == "subscription" {
        super::settings_ai::choose(s, &format!("{}{}", provider, super::settings_sub::VIA));
        super::settings_ai::write(s, &super::ai::subscription_model_setting(provider), model);
    } else if via == "key" {
        super::settings_ai::choose(s, provider);
        super::settings_ai::write(s, &super::ai::model_setting(provider), model);
        s.set.ai.set_key_model(index, model);
    }
    super::settings_ai::name_route(s);
}

fn context_badge(s: &App, k: &Kit) -> Option<El> {
    let (used, size) = (s.chat.context_used?, s.chat.context_size?);
    if size == 0 {
        return None;
    }
    let percent = (used as f64 / size as f64 * 100.0)
        .clamp(0.0, 100.0)
        .round() as u64;
    let ink = if percent >= 80 {
        k.c.danger.fg
    } else if percent >= 60 {
        ui::rgb("#edbe5a")
    } else {
        k.c.text_muted
    };
    Some(
        row()
            .h(28.0)
            .px(9.0)
            .center_y()
            .radius(8.0)
            .fill(k.c.layer_02)
            .label(format!("{} {percent}%", t("Context")))
            .child(
                text(format!("{} {percent}%", t("Context")))
                    .font(face(10.5, 700.0))
                    .color(ink),
            ),
    )
}

fn composer(s: &App, k: &Kit, layer: &mut Vec<El>) -> El {
    let c = &k.c;
    let (model_options, model_choice) = model_picks(s);
    let controls = row()
        .gap(6.0)
        .center_y()
        .child(
            btn(
                Some(&ui::CANVAS),
                t("Design on Canvas"),
                Look::Outline,
                false,
                k,
            )
            .key("design")
            .on_press_tx(|s: &mut App, tx: &mut Tx| ask_latest(s, tx, true)),
        )
        .child(
            select(
                s,
                "chat-reasoning",
                vec![
                    SelectOption::new("off", t("Off")),
                    SelectOption::new("low", t("Low")),
                    SelectOption::new("medium", t("Medium")),
                    SelectOption::new("high", t("High")),
                ],
                Some(&s.chat.reasoning),
                |s, value| {
                    s.chat.reasoning = value.to_owned();
                    s.store.write(|connection| {
                        vestra_core::write_setting(connection, super::assistant::REASONING, value)
                    });
                },
            )
            .label(t("Reasoning mode"))
            .appearance(SelectAppearance::Field)
            .width(82.0)
            .build(k, layer),
        )
        .child(
            select(
                s,
                "chat-model",
                model_options,
                Some(&model_choice),
                pick_model,
            )
            .label(t("AI model"))
            .appearance(SelectAppearance::Field)
            .width(178.0)
            // Keep the trigger compact, but let the popup show long vendor prefixes and
            // distinguishing model suffixes in full.
            .menu_width(360.0)
            .build(k, layer),
        );
    let actions = row()
        .gap(6.0)
        .center_y()
        .children(context_badge(s, k))
        .child(super::assistant_attach::button(k))
        .child(
            tool(&ui::SETTINGS, t("Set up provider"), k)
                .key("chat-provider")
                .on_press(|s: &mut App| {
                    s.set.section = 6;
                    s.page = Page::Settings;
                }),
        )
        .child(
            el().size(28.0, 28.0)
                .radius(8.0)
                .center()
                .fill(if s.chat.busy() {
                    c.text_base.alpha(0.4)
                } else {
                    ui::rgb("#e5e5e5")
                })
                .role("button")
                .label(t("Send"))
                .focusable(true)
                .key("ask")
                .child(icon(&ui::ARROW_UP, 14.0).color(ui::rgb("#171717")))
                .on_press_tx(|s: &mut App, tx: &mut Tx| ask_latest(s, tx, false)),
        );
    let tools = row()
        .w_full()
        .center_y()
        .flex_wrap()
        .gap(5.)
        .child(
            btn(
                None,
                t(if s.bot_ui.tools {
                    "Hide tools"
                } else {
                    "Tools"
                }),
                Look::Ghost,
                true,
                k,
            )
            .key("bot-tools")
            .on_press(|s: &mut App| s.bot_ui.tools = !s.bot_ui.tools),
        )
        .children(s.bot_ui.tools.then(|| controls.flex_wrap()))
        .child(spacer())
        .child(actions);
    let card = col()
        .w_full()
        .px(15.0)
        .pt(14.0)
        .pb(12.0)
        .gap(8.0)
        .radius(19.0)
        .fill(c.layer_01)
        .border(1., c.border_base)
        .children(super::assistant_attach::chips(s, k))
        .children(skill_hints(s, k))
        .child(
            TextArea::new(&s.chat.prompt)
                .plain()
                .width(None)
                .auto_grow(1, 160)
                .placeholder(t(if s.chat.thread.is_empty() {
                    "Type a request or paste your notes…"
                } else {
                    "Ask a follow-up…"
                }))
                .on_edit(|s: &mut App| &mut s.chat.prompt)
                .on_input_paste(|s: &mut App, content, _| {
                    super::assistant_attach::paste(s, content)
                })
                // Enter sends; Shift+Enter keeps its newline.
                .on_key(|s: &mut App, key: &rune::KeyEvent, tx: &mut Tx| {
                    if key.key != rune::Key::Enter || key.mods.shift {
                        return false;
                    }
                    ask_latest(s, tx, false);
                    true
                })
                .build(k)
                .key("chat-input"),
        )
        .child(tools);
    col().w_full().max_w(720.0).px(20.0).pb(20.0).child(card)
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
                        .font(face(12.0, 700.0))
                        .color(ui::rgb("#93c5fd")),
                )
                .child(
                    text(hint)
                        .font(face(11.5, 400.0))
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
            .fill(k.c.layer_01.alpha(0.6))
            .children(rows)
            .key("skill-hints"),
    ]
}

pub fn assistant(s: &App, k: &Kit, layer: &mut Vec<El>, width: f32) -> El {
    let c = &k.c;
    let tools = row()
        .key("assistant-toolbar")
        .w_full()
        .h(38.0)
        .px(12.0)
        .center_y()
        .border_sides([0.0, 0.0, 1.0, 0.0], c.border_muted)
        .children((width < 820. || s.chat.wide).then(|| super::bot_view::menu_button(k)))
        .children((width >= 820.).then(|| {
            tool(&ui::PANEL, t("Expand chat"), k)
                .key("chat-wide")
                .on_press(|s: &mut App| s.chat.wide = !s.chat.wide)
        }))
        .children(
            (width >= 1040. && !s.chat.wide && !s.chat.thread.is_empty()).then(|| {
                tool(&ui::PANEL_RIGHT, t("Side panel"), k)
                    .key("chat-side-toggle")
                    .on_press(|s: &mut App| super::assistant_side::toggle(s))
            }),
        )
        .child(super::bot_view::chat_link(s, k))
        .child(spacer())
        .children((width >= 820.).then(|| {
            btn(
                Some(&ui::SPARKLES),
                t("Skills and guides"),
                Look::Ghost,
                true,
                k,
            )
            .key("meeting-skills")
            .on_press_tx(|s: &mut App, tx: &mut Tx| {
                super::open_palette(s, tx);
                s.query = TextEdit::new("/");
            })
        }));
    let empty = s.chat.thread.is_empty() && !s.chat.busy() && s.chat.error.is_none();
    let main = col().grow(1.0).w(0.0).h_full().child(tools);
    let main = if empty {
        main.child(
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
                .child(super::bot_view::suggestions(s, k))
                .child(spacer()),
        )
    } else {
        main.child(
            col()
                .w_full()
                .grow(1.)
                .min_h(0.)
                .px(20.)
                .items_center()
                .scroll(rune::ScrollSpec::stick_bottom())
                .key("chat-thread-scroll")
                .child(thread(s, k)),
        )
        .child(
            col()
                .key("assistant-composer")
                .w_full()
                .items_center()
                .child(composer(s, k, layer)),
        )
    };
    let page = row()
        .key("assistant")
        .w_full()
        .grow(1.)
        .min_h(0.)
        .child(main);
    if width < 1040. || s.chat.wide || s.chat.thread.is_empty() || super::assistant_side::hidden(s)
    {
        return page;
    }
    page.child(super::assistant_side::side(s, k, layer))
}
