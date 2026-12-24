//! The Assistant page: chat history on the left, the thread, and the composer.

use rune::{El, TextEdit, Tx, col, el, icon, row, spacer, text};
use rune_kit::{Kit, Markdown, SelectAppearance, SelectOption, TextArea, TextInput};

use super::ai::MAKERS;
use super::assistant::{ask, save_chats};
use super::assistant_more::{answer_tools, archived, chat_row};
use super::parts::{Look, btn, face, square_chip};
use crate::i18n::t;
use crate::ui::{self, Finish};
use crate::{App, Page, select};

const PROMPTS: [&str; 4] = [
    "What was the last architecture decision?",
    "Which tasks are in review?",
    "Summarize the latest research note",
    "Which files relate to this sprint?",
];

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

fn new_chat(s: &mut App) {
    // An answer on its way belongs to the open conversation, so it stays open until then.
    if s.chat.busy() {
        return;
    }
    (s.chat.thread, s.chat.current, s.chat.error) = (Vec::new(), None, None);
    s.chat.acts.clear();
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

fn nav(s: &App, k: &Kit) -> El {
    let c = &k.c;
    let mut list = col()
        .w(220.0)
        .h_full()
        .px(10.0)
        .py(14.0)
        .gap(1.0)
        .fill(ui::side())
        .border_sides([0.0, 1.0, 0.0, 0.0], c.border_muted)
        .scroll(rune::ScrollSpec::default())
        .child(
            btn(Some(&ui::PLUS), t("New chat"), Look::Outline, false, k)
                .w_full()
                .center()
                .key("chat-new")
                .on_press(new_chat),
        )
        .child(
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
    if s.chat.chats.is_empty() && s.chat.folders.is_empty() && s.chat.archived.is_empty() {
        return list.child(
            el().px(8.0).child(
                text(t("Your chat history shows up here."))
                    .font(face(12.0, 400.0))
                    .color(c.text_faint),
            ),
        );
    }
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
            .filter(|chat| &chat.folder == folder)
            .collect();
        if inside.is_empty() {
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
    el().size(28.0, 28.0)
        .radius(8.0)
        .center()
        .fill(k.c.bg_contrast)
        .child(icon(&ui::ASSISTANT, 15.0).color(k.c.text_contrast))
}

/// What the conversation is written on.
fn paper(k: &Kit) -> rune::Color {
    if ui::theme().light {
        k.c.layer_01
    } else {
        k.c.page
    }
}

fn ask_latest(s: &mut App, tx: &mut Tx, design: bool) {
    ask(s, design);
    if s.palette.open {
        tx.focus("palette-input", false);
    }
    tx.scroll_to_bottom("chat-thread-scroll");
}

fn thread(s: &App, k: &Kit) -> El {
    let c = &k.c;
    let mut list = col().w_full().max_w(680.0).py(26.0).gap(18.0);
    if s.chat.thread.is_empty() && !s.chat.busy() && s.chat.error.is_none() {
        let chips = |prompts: &[&'static str]| {
            prompts
                .iter()
                .fold(row().w_full().gap(6.0), |line, prompt| {
                    let prompt = *prompt;
                    line.child(
                        square_chip(t(prompt).to_owned(), k)
                            .role("button")
                            .label(t(prompt).to_owned())
                            .focusable(true)
                            .key(format!("chat-prompt-{prompt}"))
                            .on_press_tx(move |s: &mut App, tx: &mut Tx| {
                                s.chat.prompt = TextEdit::new(t(prompt));
                                ask_latest(s, tx, false);
                            }),
                    )
                })
        };
        return list.child(
            col()
                .w_full()
                .gap(8.0)
                .items_center()
                .child(crate::illus::iso(
                    crate::illus::Shape::Board,
                    ui::tone(5),
                    116.0,
                ))
                .child(
                    text(t("Ask your workspace"))
                        .font(ui::display(18.0, 500.0))
                        .color(c.text_base),
                )
                .child(
                    text(t(
                        "Answers are built from local notes, tasks, projects, and files.",
                    ))
                    .font(face(13.0, 400.0))
                    .color(c.text_muted),
                )
                .child(
                    col()
                        .w_full()
                        .gap(6.0)
                        .pt(2.0)
                        .child(chips(&PROMPTS[..3]))
                        .child(chips(&PROMPTS[3..])),
                ),
        );
    }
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
                                .font(face(14.0, 400.0).lh(20.0))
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
                        .child(Markdown::new(words.clone()).build(k))
                        .children(super::assistant_act::card(s, index, k))
                        .child(answer_tools(index, &said, k)),
                ),
        );
    }
    if s.chat.busy() {
        list = list.child(
            row().w_full().gap(12.0).child(bot_icon(k)).child(
                text(t("Preparing request…"))
                    .font(face(14.0, 400.0).lh(22.0))
                    .color(c.text_muted),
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
                .font(face(13.0, 400.0))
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
        ui::rgb("#35b9cf")
    };
    Some(
        row()
            .h(28.0)
            .px(6.0)
            .gap(8.0)
            .center_y()
            .label(format!("{} {percent}%", t("Context")))
            .child(
                row()
                    .w(48.0)
                    .h(4.0)
                    .radius(2.0)
                    .fill(k.c.layer_02)
                    .child(
                        el().w(48.0 * percent as f32 / 100.0)
                            .h(4.0)
                            .radius(2.0)
                            .fill(ink),
                    ),
            )
            .child(
                text(format!("{percent}%"))
                    .font(face(12.0, 400.0))
                    .color(k.c.text_muted),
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
                    c.bg_contrast
                })
                .role("button")
                .label(t("Send"))
                .focusable(true)
                .key("ask")
                .child(icon(&ui::ARROW_UP, 14.0).color(c.text_contrast))
                .on_press_tx(|s: &mut App, tx: &mut Tx| ask_latest(s, tx, false)),
        );
    let tools = row()
        .w_full()
        .center_y()
        .child(controls)
        .child(spacer())
        .child(actions);
    let card = col()
        .w_full()
        .px(15.0)
        .pt(14.0)
        .pb(12.0)
        .gap(8.0)
        .radius(14.0)
        .surface(k)
        .border(1.0, c.border_base)
        .children(super::assistant_attach::chips(s, k))
        .children(skill_hints(s, k))
        .child(
            TextArea::new(&s.chat.prompt)
                .plain()
                .width(None)
                .auto_grow(1, 160)
                .placeholder(t("Ask, or type / for skills…"))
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
    col()
        .w_full()
        .max_w(720.0)
        .px(20.0)
        .pb(20.0)
        .child(card)
        .child(
            col().w_full().pt(8.0).items_center().child(
                text(if s.set.ai.using.is_some() {
                    t("Answers cite the local notes and tasks they used.")
                } else {
                    t("Without a provider, answers come from local search.")
                })
                .font(face(12.0, 400.0))
                .color(c.text_faint),
            ),
        )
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
    vec![col()
        .w_full()
        .gap(1.0)
        .py(4.0)
        .radius(10.0)
        .fill(ui::sunk(k))
        .children(rows)
        .key("skill-hints")]
}

pub fn assistant(s: &App, k: &Kit, layer: &mut Vec<El>) -> El {
    let c = &k.c;
    let tools = row()
        .w_full()
        .h(38.0)
        .px(12.0)
        .center_y()
        .border_sides([0.0, 0.0, 1.0, 0.0], c.border_muted)
        .child(
            tool(&ui::PANEL, t("Expand chat"), k)
                .key("chat-wide")
                .on_press(|s: &mut App| s.chat.wide = !s.chat.wide),
        )
        .child(
            tool(&ui::PANEL_RIGHT, t("Side panel"), k)
                .key("chat-side-toggle")
                .on_press(|s: &mut App| super::assistant_side::toggle(s)),
        )
        .child(spacer())
        .child(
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
            }),
        );
    let empty = s.chat.thread.is_empty() && !s.chat.busy() && s.chat.error.is_none();
    let main = col()
        .grow(1.0)
        .w(0.0)
        .h_full()
        .fill(paper(k))
        .child(tools);
    let main = if empty {
        main.child(
            col()
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .px(20.0)
                .center()
                .child(thread(s, k)),
        )
    } else {
        main.child(
            col()
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .px(20.0)
                .items_center()
                .scroll(rune::ScrollSpec::stick_bottom())
                .key("chat-thread-scroll")
                .child(thread(s, k)),
        )
    };
    let main = main.child(col().w_full().items_center().child(composer(s, k, layer)));
    let mut page = row().key("assistant").w_full().h_full();
    if !s.chat.wide {
        page = page.child(nav(s, k));
    }
    let page = page.child(main);
    if s.chat.wide || s.chat.thread.is_empty() || super::assistant_side::hidden(s) {
        return page;
    }
    page.child(super::assistant_side::side(s, k, layer))
}
