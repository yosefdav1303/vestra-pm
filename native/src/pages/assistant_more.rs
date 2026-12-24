//! Assistant extras: rename, move, archive and restore a chat, and the buttons under an answer.

use rune::{El, TextEdit, Tx, col, el, icon, row, text};
use rune_kit::{Kit, TextInput};

use super::assistant::{ask, save_chats};
use super::parts::{Look, btn, face};
use crate::i18n::t;
use crate::ui::{self, Finish};
use crate::App;

#[derive(Default)]
pub enum Edit {
    #[default]
    Idle,
    Rename(i64, TextEdit),
    /// The folder choices are open under this chat.
    Move(i64),
}

fn tool(glyph: &'static rune::Icon, label: &str, k: &Kit) -> El {
    el().size(20.0, 20.0)
        .center()
        .radius(6.0)
        .hover_fill(k.c.layer_02)
        .role("button")
        .label(label.to_owned())
        .focusable(true)
        .press_on_return()
        .child(icon(glyph, 13.0).color(k.c.text_faint))
}

fn open(s: &mut App, id: i64) {
    if s.chat.busy() {
        return;
    }
    if let Some(chat) = s.chat.chats.iter().find(|chat| chat.id == id) {
        (
            s.chat.thread,
            s.chat.acts,
            s.chat.attachments,
            s.chat.context_used,
            s.chat.context_size,
        ) = (
            chat.turns.clone(),
            chat.acts.clone(),
            chat.attachments.clone(),
            chat.context_used,
            chat.context_size,
        );
        s.chat.current = Some(id);
        s.chat.used.clear();
        s.chat.plan = Default::default();
        (s.chat.error, s.chat.said) = (None, None);
    }
}

fn rename(s: &mut App, _: &mut Tx) {
    let Edit::Rename(id, name) = std::mem::take(&mut s.chat.edit) else {
        return;
    };
    let name = name.text.trim().to_owned();
    if name.is_empty() {
        return;
    }
    if let Some(chat) = s.chat.chats.iter_mut().find(|chat| chat.id == id) {
        chat.title = name.chars().take(80).collect();
    }
    save_chats(s);
}

fn archive(s: &mut App, id: i64) {
    if s.chat.busy() {
        return;
    }
    if let Some(at) = s.chat.chats.iter().position(|chat| chat.id == id) {
        let chat = s.chat.chats.remove(at);
        s.chat.archived.insert(
            0,
            serde_json::json!({ "id": chat.id, "title": chat.title, "folder": chat.folder, "turns": chat.turns, "acts": chat.acts, "attachments": chat.attachments, "context_used": chat.context_used, "context_size": chat.context_size }),
        );
    }
    (s.chat.thread, s.chat.current, s.chat.error) = (Vec::new(), None, None);
    s.chat.acts.clear();
    s.chat.attachments.clear();
    s.chat.context_used = None;
    s.chat.context_size = None;
    save_chats(s);
}

/// Puts an archived chat back at the top of the list. False when it is not in the archive.
pub fn restore(s: &mut App, id: i64) -> bool {
    let Some(at) = s
        .chat
        .archived
        .iter()
        .position(|chat| chat["id"].as_i64() == Some(id))
    else {
        return false;
    };
    let chat = s.chat.archived.remove(at);
    let mut saved = serde_json::json!({ "chats": [chat] });
    saved["folders"] = serde_json::json!([]);
    s.chat
        .chats
        .splice(0..0, super::assistant::read_chats(&saved));
    save_chats(s);
    true
}

pub fn chat_row(s: &App, id: i64, title: &str, k: &Kit) -> El {
    let c = &k.c;
    let on = s.chat.current == Some(id);
    let mut item = row()
        .key(format!("chat-{id}"))
        .w_full()
        .h(27.0)
        .px(8.0)
        .gap(4.0)
        .center_y()
        .radius(7.0)
        .hover_fill(c.hover);
    if on {
        item = item.fill(c.layer_02);
    }
    if let Edit::Rename(editing, name) = &s.chat.edit
        && *editing == id
    {
        return item.child(
            TextInput::new(name)
                .plain()
                .text_style(face(13.0, 500.0))
                .placeholder(t("Chat title"))
                .width(None)
                .on_edit(|s: &mut App| match &mut s.chat.edit {
                    Edit::Rename(_, name) => name,
                    _ => &mut s.chat.folder,
                })
                .on_submit(rename)
                .build(k)
                .key("chat-rename"),
        );
    }
    item = item.child(
        row()
            .key(format!("chat-open-{id}"))
            .grow(1.0)
            .w(0.0)
            .h_full()
            .center_y()
            .role("button")
            .label(title.to_owned())
            .focusable(true)
            .on_press(move |s: &mut App| open(s, id))
            .child(
                text(title.to_owned())
                    .font(face(13.0, 500.0))
                    .color(if on { c.text_base } else { c.text_muted })
                    .truncate()
                    .w_full(),
            ),
    );
    if !on {
        return item;
    }
    let name = title.to_owned();
    let open = matches!(s.chat.edit, Edit::Move(open) if open == id);
    item = item.child(
        tool(&ui::DOTS, t("Chat options"), k)
            .size(22.0, 22.0)
            .key(format!("chat-options-{id}"))
            .on_press(move |s: &mut App| {
                s.chat.edit = if open { Edit::Idle } else { Edit::Move(id) };
            }),
    );
    if !open {
        return item;
    }
    let act = |glyph: &'static rune::Icon, label: &'static str| {
        row()
            .w_full()
            .h(26.0)
            .px(8.0)
            .gap(8.0)
            .center_y()
            .radius(6.0)
            .hover_fill(c.hover)
            .role("button")
            .label(label)
            .focusable(true)
            .press_on_return()
            .child(icon(glyph, 13.0).color(c.text_muted))
            .child(
                text(label)
                    .font(face(12.0, 500.0))
                    .color(c.text_base),
            )
    };
    let mut choices = col()
        .w_full()
        .my(4.0)
        .padding(4.0)
        .radius(9.0)
        .surface(k)
        .child(
            act(&ui::PENCIL, t("Rename chat"))
                .key(format!("chat-rename-{id}"))
                .on_press_tx(move |s: &mut App, tx: &mut Tx| {
                    let mut edit = TextEdit::new(&name);
                    edit.focused = true;
                    s.chat.edit = Edit::Rename(id, edit);
                    tx.focus("chat-rename", false);
                }),
        )
        .child(
            act(&ui::ARCHIVE, t("Archive chat"))
                .key(format!("chat-archive-{id}"))
                .on_press(move |s: &mut App| archive(s, id)),
        )
        .child(
            el().px(8.0)
                .pt(6.0)
                .pb(2.0)
                .child(ui::eyebrow(t("Move chat to folder"), k)),
        );
    let none = std::iter::once((String::new(), t("No folder").to_owned()));
    let named = s
        .chat
        .folders
        .iter()
        .map(|name| (name.clone(), name.clone()));
    for (index, (folder, label)) in none.chain(named).enumerate() {
        choices = choices.child(
            row()
                .key(format!("chat-to-{index}"))
                .w_full()
                .h(24.0)
                .px(8.0)
                .center_y()
                .radius(6.0)
                .hover_fill(c.hover)
                .role("button")
                .label(label.clone())
                .focusable(true)
                .press_on_return()
                .on_press(move |s: &mut App| {
                    if let Some(chat) = s.chat.chats.iter_mut().find(|chat| chat.id == id) {
                        chat.folder = folder.clone();
                    }
                    s.chat.edit = Edit::Idle;
                    save_chats(s);
                })
                .child(
                    text(label)
                        .font(face(12.0, 500.0))
                        .color(c.text_muted)
                        .truncate(),
                ),
        );
    }
    col().w_full().child(item).child(choices)
}

/// The archived chats under the list, each with a restore button.
pub fn archived(s: &App, k: &Kit) -> Option<El> {
    if s.chat.archived.is_empty() {
        return None;
    }
    let c = &k.c;
    let mut list = col().w_full().child(
        el().px(8.0)
            .pt(12.0)
            .pb(6.0)
            .child(ui::eyebrow(t("Archived chats"), k)),
    );
    for chat in &s.chat.archived {
        let id = chat["id"].as_i64().unwrap_or_default();
        list = list.child(
            row()
                .w_full()
                .h(27.0)
                .px(8.0)
                .gap(4.0)
                .center_y()
                .child(
                    text(chat["title"].as_str().unwrap_or_default().to_owned())
                        .font(face(13.0, 500.0))
                        .color(c.text_faint)
                        .truncate()
                        .grow(1.0)
                        .w(0.0),
                )
                .child(
                    tool(&ui::UNDO, t("Restore chat"), k)
                        .key(format!("chat-restore-{id}"))
                        .on_press(move |s: &mut App| {
                            restore(s, id);
                        }),
                ),
        );
    }
    Some(list)
}

fn first_line(said: &str, most: usize) -> String {
    said.lines()
        .next()
        .unwrap_or("")
        .trim_start_matches(['#', ' ', '*'])
        .chars()
        .take(most)
        .collect()
}

/// The question an answer replied to: the nearest user turn before it.
pub fn asked(thread: &[(bool, String)], answer: usize) -> Option<usize> {
    (0..answer.min(thread.len())).rev().find(|at| thread[*at].0)
}

fn regenerate(s: &mut App, answer: usize) {
    if s.chat.busy() {
        return;
    }
    let Some(at) = asked(&s.chat.thread, answer) else {
        return;
    };
    let question = s.chat.thread[at].1.clone();
    let before = s.chat.thread.clone();
    s.chat.thread.truncate(at);
    s.chat.prompt = TextEdit::new(&question);
    s.chat.said = None;
    ask(s, false);
    if s.chat.busy() {
        s.chat.before = Some(before);
    } else if s.chat.error.is_some() {
        (s.chat.thread, s.chat.prompt) = (before, TextEdit::new(""));
    }
}

fn follow_up(s: &mut App, said: &str) {
    let title = first_line(said, 80);
    let made = s.store.write(|connection| {
        vestra_core::create_task(
            connection,
            title,
            String::new(),
            "medium".into(),
            None,
            None,
        )
    });
    s.chat.said = Some(match made {
        Some(_) => t("Follow-up task created").to_owned(),
        None => s.store.error.clone().unwrap_or_default(),
    });
}

/// A document answer opens with its title as a heading: the title and the body under it.
fn document(said: &str) -> Option<(&str, &str)> {
    let rest = said.trim_start().strip_prefix("# ")?;
    let (title, body) = rest.split_once('\n').unwrap_or((rest, ""));
    Some((title.trim(), body.trim_start()))
}

/// Writes a document answer as DOCX into the workspace's Exports folder.
fn export_docx(s: &mut App, said: &str) {
    let (Some(root), Some((title, body))) = (s.store.root.clone(), document(said)) else {
        return;
    };
    let folder = root.join("Exports");
    let path = folder.join(format!("{}.docx", vestra_core::file_name(title)));
    let written = vestra_core::docx_bytes(title, body).and_then(|bytes| {
        std::fs::create_dir_all(&folder)
            .and_then(|()| std::fs::write(&path, bytes))
            .map_err(|error| error.to_string())
    });
    s.chat.said = Some(match written {
        Ok(()) => format!("{} {}", t("Saved to"), path.display()),
        Err(error) => error,
    });
}

/// The buttons under one answer.
pub fn answer_tools(index: usize, said: &str, k: &Kit) -> El {
    let (page, task, copy) = (said.to_owned(), said.to_owned(), said.to_owned());
    let docx = document(said).map(|_| said.to_owned());
    row()
        .gap(6.0)
        .w_full()
        .center_y()
        .flex_wrap()
        .child(
            btn(Some(&ui::NOTES), t("Save as page"), Look::Outline, true, k)
                .key(format!("chat-save-{index}"))
                .on_press(move |s: &mut App| {
                    // A document opens with its title as a heading; the page already shows it.
                    let body = document(&page).map_or(page.as_str(), |(_, body)| body);
                    super::new_note(s, &first_line(&page, 60), "Inbox", "", body.trim_start());
                }),
        )
        .children(docx.map(|said| {
            btn(Some(&ui::DOWNLOAD), "DOCX", Look::Outline, true, k)
                .key(format!("chat-docx-{index}"))
                .on_press(move |s: &mut App| export_docx(s, &said))
        }))
        .child(
            btn(
                Some(&ui::SQUARE_CHECK),
                t("Follow-up task"),
                Look::Outline,
                true,
                k,
            )
            .key(format!("chat-task-{index}"))
            .on_press(move |s: &mut App| follow_up(s, &task)),
        )
        .child(
            tool(&ui::COPY, t("Copy answer"), k)
                .size(26.0, 26.0)
                .key(format!("chat-copy-{index}"))
                .on_press_tx(move |s: &mut App, tx: &mut Tx| {
                    tx.copy(copy.clone());
                    s.chat.said = Some(t("Answer copied").to_owned());
                }),
        )
        .child(
            tool(&ui::REFRESH, t("Regenerate"), k)
                .size(26.0, 26.0)
                .key(format!("chat-again-{index}"))
                .on_press(move |s: &mut App| regenerate(s, index)),
        )
}
