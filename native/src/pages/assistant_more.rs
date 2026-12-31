//! Assistant extras: rename, move, archive and restore a chat, and the buttons under an answer.

use rune::{El, TextEdit, Tx, col, el, icon, row, text};
use rune_kit::{Kit, TextInput};

use super::assistant::save_chats;
use super::assistant_side::Listed;
use super::parts::{Look, btn, face};
use crate::App;
use crate::i18n::t;
use crate::ui::{self, Finish};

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

pub(super) fn reopen(s: &mut App, id: i64) -> bool {
    let Some(chat) = s.chat.chats.iter().find(|chat| chat.id == id) else {
        return false;
    };
    if !s.notch && s.widget.is_none() && s.chat.current.is_some_and(|old|old!=id){
        if let Some(root)=s.store.root.as_deref(){crate::bots::control::fixture_leave(root,s.bot_ui.active);}
    }

    s.chat.slots = chat.slots.clone();
    s.chat.drafts = chat.drafts.clone();
    s.chat.outcomes = chat.outcomes.clone();
    s.chat.deeds = chat.deeds.clone();
    s.chat.helped = chat.helped.clone();
    s.chat.documents = chat.documents.clone();
    (s.chat.summary, s.chat.folded) = (chat.summary.clone(), chat.folded);
    s.chat.fold_private = chat.fold_private;
    s.chat.fold_route = chat.fold_route.clone();
    s.chat.web_terms = TextEdit::new(
        s.chat
            .outcomes
            .last()
            .and_then(|o| o.query.as_deref())
            .unwrap_or_default(),
    );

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
    true
}

#[cfg(test)]
pub(super) fn open(s: &mut App, id: i64) {
    if s.chat.busy() {
        return;
    }
    if s.chat.chats.iter().any(|chat| chat.id == id) {
        s.chat.switch_draft(Some(id));
        s.chat.close();
    }
    if reopen(s, id) {
        s.bot_ui.msg_menu = None;
        super::bot_view::show_chat(s);
    }
}

#[cfg(test)]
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

#[cfg(test)]
fn archive(s: &mut App, id: i64) {
    if s.chat.busy() {
        return;
    }
    if s.chat.queue.count(id) != 0 {
        s.chat.error = Some(t("Remove queued messages before archiving this chat.").into());
        return;
    }
    if let Some(at) = s.chat.chats.iter().position(|chat| chat.id == id) {
        let chat = s.chat.chats.remove(at);
        s.chat.archived.insert(0, chat.json());
    }
    s.chat.switch_draft(None);
    s.chat.close();
    save_chats(s);
}

/// Brings an archived chat back into the conversation of the bot, where its words stood in time.
pub(super) fn rejoin(s: &mut App, id: i64) {
    if s.chat.busy() || s.chat.history_locked {
        return;
    }
    let before = s.chat.chats.iter().filter(|chat| chat.id < id).map(|chat| chat.turns.len()).sum();
    if !restore(s, id) {
        return;
    }
    let unsent = (std::mem::take(&mut s.chat.prompt), std::mem::take(&mut s.chat.docs));
    super::assistant::load_chats(s);
    (s.chat.prompt, s.chat.docs) = unsent;
    super::assistant_view::go_to(s, before);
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

#[cfg(test)]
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
    let queued = s.chat.queue.count(id);
    if queued != 0 {
        item = item.child(text(t("Queued: {0}").replace("{0}", &queued.to_string()))
            .font(face(11., 400.)).color(k.c.text_muted));
    }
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
            .child(text(label).font(face(12.0, 500.0)).color(c.text_base))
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
#[cfg(test)]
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
    let draft = std::mem::replace(&mut s.chat.prompt, TextEdit::new(&question));
    let docs = std::mem::take(&mut s.chat.docs);
    s.chat.said = None;
    super::assistant::ask(s, false);
    s.chat.prompt = draft;
    s.chat.docs = docs;
}

/// Whether asking again makes sense: the newest answer of the model, with nothing of it done.
fn repeatable(s: &App, index: usize) -> bool {
    index + 1 == s.chat.thread.len()
        && asked(&s.chat.thread, index).is_some()
        && !s.chat.outcomes.iter().any(|out| out.turn == index)
        && super::bot_do::told(s, index).is_none()
}

/// Whether an answer is something to keep as a file: a report the model wrote, a document the
/// user asked for, or a longer text. A greeting, a short list of tasks and an error are not.
fn worth_a_file(s: &App, index: usize, words: &str) -> bool {
    const LONG: usize = 60;
    let words = words.trim();
    let failed = [
        t("Could not verify"),
        t("Stopped. No more results will be added."),
        t("The AI sent an empty answer. Try again."),
    ];
    if words.is_empty() || failed.iter().any(|said| words.starts_with(said)) {
        return false;
    }
    let report = s.chat.outcomes.iter().any(|out| out.turn == index && out.run.is_some() && out.written);
    let asked = asked(&s.chat.thread, index).is_some_and(|at| {
        let prompt = s.chat.thread[at].1.to_lowercase();
        super::assistant_make::wanted(&prompt).0 == super::assistant_make::Want::Document || prompt.contains("docx")
    });
    let formed = words.lines().any(|line| line.starts_with('#') || line.trim_start().starts_with('|'));
    s.chat.documents.contains_key(&index) || report || asked || formed || words.split_whitespace().count() >= LONG
}

/// The quiet buttons under one answer, and what it was made from when that is opened.
pub(super) fn answer_tools(s: &App, index: usize, said: &Listed, k: &Kit) -> Vec<El> {
    let own = s.chat.halt.as_ref().is_some_and(|halt| halt.asks(s, index))
        || s.chat.drafts.iter().any(|draft| draft.turn == index)
        || s.chat.slots.iter().any(|plan| plan.turn == index)
        || s.chat.acts.iter().any(|act| act.turn == index)
        || super::bot_requests::asks(s, index);
    // Something that waits for a decision has buttons of its own.
    if own {
        return Vec::new();
    }
    let small = |glyph, label: &str| tool(glyph, label, k).size(26.0, 26.0);
    let copy = super::bot_requests::full_text(s, index, &said.text);
    let mut line = row().w_full().ml(-6.0).gap(2.0).center_y().flex_wrap().child(
        small(&ui::COPY, t("Copy answer")).key(format!("chat-copy-{index}")).on_press_tx(
            move |s: &mut App, tx: &mut Tx| {
                tx.copy(copy.clone());
                s.chat.said = Some(t("Answer copied").to_owned());
            },
        ),
    );
    if repeatable(s, index) {
        line = line.child(
            small(&ui::REFRESH, t("Regenerate"))
                .key(format!("chat-again-{index}"))
                .on_press(move |s: &mut App| regenerate(s, index)),
        );
    }
    if let Some((&turn, _)) = s.chat.documents.range(..index).find(|(_, name)| **name == said.text) {
        line = line.child(btn(Some(&ui::NOTES), t("Preview"), Look::Outline, true, k)
            .key(format!("chat-preview-{index}"))
            .on_press(move |s: &mut App| s.chat.preview = Some(turn)));
    } else if worth_a_file(s, index, &said.text) {
        let ready = s.chat.documents.contains_key(&index);
        line = line.child(
            btn(Some(&ui::DOWNLOAD), if ready { t("Preview") } else { "DOCX" }, Look::Ghost, true, k)
                .key(format!("chat-docx-{index}"))
                .on_press(move |s: &mut App| {
                    super::bot_documents::deliver(s, index);
                    save_chats(s);
                }),
        );
    }
    if worth_a_file(s,index,&said.text)&&!super::bot_do::proposal_waits(s,index)&&!super::bot_do::document_waits(s,index){
        line=line.child(btn(Some(&ui::DOWNLOAD),"Markdown",Look::Ghost,true,k).key(format!("chat-markdown-{index}"))
            .on_press(move|s:&mut App|super::bot_make::markdown(s,index)));
    }
    if let Some((id, name)) = super::bot_learn::used(s, index) {
        line = line.child(
            btn(Some(&ui::BOOK), &t("Skill: {0}").replace("{0}", name), Look::Ghost, true, k)
                .key(format!("chat-skill-{index}"))
                .on_press(move |s: &mut App| super::bot_learn::show(s, id)),
        );
    }
    let open = s.bot_ui.details == Some(index);
    let grounded = super::assistant_side::grounded(s, index, said);
    if grounded {
        let mark = if open { &ui::CHEVRON_UP } else { &ui::CHEVRON_DOWN };
        line = line.child(
            row()
                .key(format!("chat-details-{index}"))
                .h(26.0)
                .px(7.0)
                .gap(4.0)
                .center_y()
                .radius(6.0)
                .hover_fill(k.c.layer_02)
                .role("button")
                .label(t("Sources"))
                .expanded(open)
                .focusable(true)
                .press_on_return()
                .on_press(move |s: &mut App| s.bot_ui.details = (!open).then_some(index))
                .child(text(super::assistant_side::sources_named(said)).font(face(12.0, 500.0)).color(k.c.text_faint))
                .child(icon(mark, 11.0).color(k.c.text_faint)),
        );
    }
    let list = (grounded && open).then(|| super::assistant_side::details(s, index, said, k));
    std::iter::once(line).chain(list).collect()
}

/// What a right click on a chat message offers.
pub(super) fn message_menu_items() -> [&'static str; 1] {
    ["Copy"]
}

/// The plain text of the chat message at `index`, sent by the user or answered by the bot.
pub(super) fn message_copy_text(thread: &[(bool, String)], index: usize) -> Option<String> {
    thread.get(index).map(|(_, words)| words.clone())
}

/// What copying the answer at `index` gives, the same as its Copy answer button: the words and
/// rows shown, without the addresses kept behind Sources.
pub(super) fn answer_copy_text(s: &App, index: usize) -> Option<String> {
    let (_, words) = s.chat.thread.get(index)?;
    let said = super::assistant_side::listed(words);
    Some(super::bot_requests::full_text(s, index, &said.text))
}

/// The button beside a message the user sent. It copies that message.
pub(super) fn copy_mine(index: usize, words: &str, k: &Kit) -> El {
    let words = words.to_owned();
    tool(&ui::COPY, t("Copy message"), k)
        .size(26.0, 26.0)
        .key(format!("chat-mine-copy-{index}"))
        .on_press_tx(move |s: &mut App, tx: &mut Tx| {
            tx.copy(words.clone());
            s.chat.said = Some(t("Message copied").to_owned());
        })
}

/// The right-click menu of one chat message: Copy, anchored where the press landed.
/// A full-window catcher behind it closes it on any press.
pub(super) fn message_menu(s: &App, k: &Kit, layer: &mut Vec<El>) {
    let Some((copy, x, y)) = s.bot_ui.msg_menu.clone() else {
        return;
    };
    layer.push(
        el().absolute(0., 0.)
            .w_full()
            .h_full()
            .key("chat-msg-menu-dismiss")
            .on_press(|s: &mut App| s.bot_ui.msg_menu = None)
            .on_secondary_press(|s: &mut App, _, _| s.bot_ui.msg_menu = None),
    );
    let [label] = message_menu_items();
    let menu = col()
        .key("chat-msg-menu")
        .role("menu")
        .w(140.)
        .padding(4.)
        .gap(1.)
        .radius(10.)
        .absolute(x, y)
        .child(
            row()
                .key("chat-msg-copy")
                .w_full()
                .h(30.)
                .px(9.)
                .gap(8.)
                .center_y()
                .radius(6.)
                .hover_fill(k.c.hover)
                .role("menuitem")
                .label(t(label))
                .focusable(true)
                .press_on_return()
                .child(icon(&ui::COPY, 14.).color(k.c.text_muted))
                .child(text(t(label)).font(face(13., 500.)).color(k.c.text_base))
                .on_press_tx(move |s: &mut App, tx: &mut Tx| {
                    // The chat may have changed since this menu was drawn; then it copies nothing.
                    if s.bot_ui.msg_menu.take().is_some() {
                        tx.copy(copy.clone());
                        s.chat.said = Some(t("Message copied").to_owned());
                    }
                }),
        );
    layer.push(ui::Finish::floating(menu, k));
}
