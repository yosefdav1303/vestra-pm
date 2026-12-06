//! The Assistant page: chat history on the left, the thread, and the composer.

use rune::{El, TextEdit, Tx, col, el, icon, row, spacer, text};
use rune_kit::{Kit, Markdown, SelectOption, TextArea, TextInput};
use vestra_core::DESIGN_PRESETS;

use super::PRESET_SETTING;
use super::assistant::{ask, has_key, save_chats};
use super::parts::{Look, btn, face, square_chip};
use crate::i18n::t;
use crate::{App, Page, select, ui};

const PROMPTS: [&str; 4] = [
    "What was the last architecture decision?",
    "Which tasks are still blocked?",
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
    el().size(26.0, 26.0)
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

fn chat_row(s: &App, id: i64, title: &str, k: &Kit) -> El {
    let on = s.chat.current == Some(id);
    let mut item = row()
        .key(format!("chat-{id}"))
        .w_full()
        .h(27.0)
        .px(8.0)
        .gap(8.0)
        .center_y()
        .radius(7.0)
        .hover_fill(k.c.hover)
        .role("button")
        .label(title.to_owned())
        .focusable(true)
        .child(
            text(title.to_owned())
                .font(face(12.5, 550.0))
                .color(if on { k.c.text_base } else { k.c.text_muted })
                .truncate()
                .grow(1.0)
                .w(0.0),
        )
        .on_press(move |s: &mut App| {
            if s.chat.busy() {
                return;
            }
            if let Some(chat) = s.chat.chats.iter().find(|chat| chat.id == id) {
                s.chat.thread = chat.turns.clone();
                s.chat.current = Some(id);
                s.chat.error = None;
            }
        });
    if on {
        item = item.fill(k.c.layer_02).child(
            tool(&ui::ARCHIVE, t("Archive chat"), k)
                .size(20.0, 20.0)
                .key(format!("chat-archive-{id}"))
                .on_press(move |s: &mut App| {
                    if s.chat.busy() {
                        return;
                    }
                    if let Some(at) = s.chat.chats.iter().position(|chat| chat.id == id) {
                        let chat = s.chat.chats.remove(at);
                        s.chat.archived.insert(
                            0,
                            serde_json::json!({ "id": chat.id, "title": chat.title, "folder": chat.folder, "turns": chat.turns }),
                        );
                    }
                    new_chat(s);
                    save_chats(s);
                }),
        );
    }
    item
}

fn nav(s: &App, k: &Kit) -> El {
    let c = &k.c;
    let mut list = col()
        .w(220.0)
        .h_full()
        .px(10.0)
        .py(14.0)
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
    if s.chat.chats.is_empty() && s.chat.folders.is_empty() {
        return list.child(
            el().px(8.0).child(
                text(t("Your chat history shows up here."))
                    .font(face(11.5, 400.0))
                    .color(c.text_faint),
            ),
        );
    }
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
    list
}

fn bot_icon(k: &Kit) -> El {
    el().size(26.0, 26.0)
        .radius(7.0)
        .center()
        .fill(k.c.layer_02)
        .child(icon(&ui::ASSISTANT, 14.0).color(ui::rgb("#60a5fa")))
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
                            .on_press(move |s: &mut App| {
                                s.chat.prompt = TextEdit::new(t(prompt));
                                ask(s, false);
                            }),
                    )
                })
        };
        return list.child(
            col()
                .w_full()
                .gap(8.0)
                .items_center()
                .child(
                    el().size(44.0, 44.0)
                        .radius(12.0)
                        .center()
                        .fill(c.layer_02)
                        .child(icon(&ui::ASSISTANT, 22.0).color(ui::rgb("#60a5fa"))),
                )
                .child(
                    text(t("Ask your workspace"))
                        .font(ui::display(15.0, 750.0).lh(20.0))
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
                        .child(Markdown::new(words.clone()).build(k))
                        .child(
                            row().gap(6.0).child(
                                btn(Some(&ui::NOTES), t("Save as page"), Look::Outline, true, k)
                                    .key(format!("chat-save-{index}"))
                                    .on_press(move |s: &mut App| {
                                        let title: String = said
                                            .lines()
                                            .next()
                                            .unwrap_or("")
                                            .trim_start_matches(['#', ' ', '*'])
                                            .chars()
                                            .take(60)
                                            .collect();
                                        super::new_note(s, &title, "Inbox", "", &said);
                                    }),
                            ),
                        ),
                ),
        );
    }
    if s.chat.busy() {
        list = list.child(
            row().w_full().gap(12.0).child(bot_icon(k)).child(
                text(t("Preparing request…"))
                    .font(face(13.5, 400.0).lh(22.0))
                    .color(c.text_muted),
            ),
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

fn composer(s: &App, k: &Kit, layer: &mut Vec<El>) -> El {
    let c = &k.c;
    let presets = DESIGN_PRESETS
        .iter()
        .map(|preset| SelectOption::new(preset.id, preset.name))
        .collect();
    let keyed = has_key(s);
    let provider = super::assistant::PROVIDERS
        .iter()
        .find(|(id, _, _)| *id == s.chat.provider)
        .map_or("", |(_, name, _)| *name);
    let tools = row()
        .w_full()
        .gap(8.0)
        .center_y()
        .child(
            btn(
                Some(&ui::CANVAS),
                t("Design on Canvas"),
                Look::Outline,
                true,
                k,
            )
            .key("design")
            .on_press(|s: &mut App| ask(s, true)),
        )
        .child(
            select(s, "chat-preset", presets, Some(&s.preset), |s, value| {
                s.preset = value.to_owned();
                s.store.write(|connection| {
                    vestra_core::write_setting(connection, PRESET_SETTING, value)
                });
            })
            .build(k, layer),
        )
        .child(spacer())
        .child(
            text(if keyed {
                provider.to_owned()
            } else {
                t("Local mode").to_owned()
            })
            .font(face(11.5, 400.0))
            .color(c.text_faint),
        )
        .child(
            tool(&ui::SETTINGS, t("Set up provider"), k)
                .key("chat-provider")
                .on_press(|s: &mut App| {
                    s.set.section = 5;
                    s.page = Page::Settings;
                }),
        )
        .child(
            el().size(28.0, 24.0)
                .radius(7.0)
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
                .on_press(|s: &mut App| ask(s, false)),
        );
    let card = col()
        .w_full()
        .px(15.0)
        .pt(14.0)
        .pb(12.0)
        .gap(8.0)
        .radius(19.0)
        .linear_gradient(
            std::f32::consts::PI,
            [(0.0, ui::rgb("#171d2a")), (1.0, ui::rgb("#10141d"))],
        )
        .border(1.0, ui::rgb("#3d4b68"))
        .child(
            TextArea::new(&s.chat.prompt)
                .plain()
                .width(None)
                .auto_grow(2, 160)
                .placeholder(t("Ask, or type / for skills…"))
                .on_edit(|s: &mut App| &mut s.chat.prompt)
                // Enter sends; Shift+Enter keeps its newline.
                .on_key(|s: &mut App, key: &rune::KeyEvent, _: &mut Tx| {
                    if key.key != rune::Key::Enter || key.mods.shift {
                        return false;
                    }
                    ask(s, false);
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
                text(if keyed {
                    t("Answers cite the local notes and tasks they used.")
                } else {
                    t("Without a provider, answers come from local search.")
                })
                .font(face(11.5, 400.0))
                .color(c.text_faint),
            ),
        )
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
        );
    let empty = s.chat.thread.is_empty() && !s.chat.busy() && s.chat.error.is_none();
    let main = col().grow(1.0).w(0.0).h_full().child(tools);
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
                .scroll(rune::ScrollSpec::default())
                .child(thread(s, k)),
        )
    };
    let main = main.child(col().w_full().items_center().child(composer(s, k, layer)));
    let mut page = row().key("assistant").w_full().h_full();
    if !s.chat.wide {
        page = page.child(nav(s, k));
    }
    page.child(main)
}
