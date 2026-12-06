//! Notes: the list, the Markdown block editor and the reading view.

use std::time::{Duration, Instant};

use rune::{El, TextEdit, col, row, text};
use rune_kit::{Button, ButtonVariant, Kit, Markdown, SegmentedControl, TextArea, TextInput};

use crate::App;
use crate::i18n::t;
use crate::ui::{self, day_of};

/// How long an edit waits before it is written.
pub const NOTE_SAVE_DELAY: Duration = Duration::from_millis(800);

/// Folder the Tauri app uses for archived notes.
pub const ARCHIVE_FOLDER: &str = "Archive";

/// The Markdown each block button appends, matching `src/renderer/lib/blocks.ts`.
const BLOCKS: [(&str, &str); 10] = [
    ("Heading 1", "# "),
    ("Heading 2", "## "),
    ("Heading 3", "### "),
    ("To-do", "- [ ] "),
    ("Bullet", "- "),
    ("Numbered", "1. "),
    ("Quote", "> "),
    ("Code", "``` "),
    ("Divider", "---"),
    ("Table", "| Column 1 | Column 2 |\n| --- | --- |\n|  |  |"),
];

/// Writes the open note if it has unsaved edits. An empty title keeps the saved one.
/// Only the fields edited here are written, on top of what the database holds now, so an
/// edit the Tauri app saved meanwhile stays. A failed write keeps the edit for another try.
pub fn flush_note(s: &mut App) {
    if s.note_dirty.take().is_none() {
        return;
    }
    let Some(note) = s.note.and_then(|id| s.store.note(id)) else {
        return;
    };
    let typed = s.note_title.text.trim();
    let title = (!typed.is_empty() && typed != note.title).then(|| typed.to_owned());
    let body = (s.note_body.text != note.body).then(|| s.note_body.text.clone());
    if title.is_none() && body.is_none() {
        return;
    }
    let (id, edited_title, edited_body) = (note.id, title.is_some(), body.is_some());
    let saved = s.store.write(|connection| {
        let now = vestra_core::get_note(connection, id)?;
        vestra_core::update_note(
            connection,
            id,
            title.unwrap_or(now.title),
            now.folder,
            now.tags,
            body.unwrap_or(now.body),
        )
    });
    let Some(saved) = saved else {
        s.note_dirty = Some(Instant::now());
        return;
    };
    // A field left alone here follows the database, so it is not taken for an edit next time.
    if !edited_title && s.note_title.text != saved.title {
        s.note_title = TextEdit::new(saved.title);
    }
    if !edited_body && s.note_body.text != saved.body {
        s.note_body = TextEdit::new(saved.body);
    }
}

pub fn open_note(s: &mut App, id: i64) {
    flush_note(s);
    let Some(note) = s.store.note(id) else { return };
    s.note_title = TextEdit::new(note.title.clone());
    s.note_body = TextEdit::new(note.body.clone());
    s.note = Some(id);
}

fn close_note(s: &mut App) {
    s.note = None;
    s.note_dirty = None;
}

fn edited(s: &mut App) {
    s.note_dirty = Some(Instant::now());
}

/// Appends one block's Markdown on its own line.
pub fn with_block(body: &str, snippet: &str) -> String {
    let kept = body.trim_end_matches('\n');
    if kept.is_empty() {
        snippet.to_owned()
    } else {
        format!("{kept}\n{snippet}")
    }
}

/// The body as standard Markdown for the reading view, with the source offset of each line.
/// `blocks.ts` stores code one line per block (```` ``` text ````), so a run of those lines
/// becomes one fenced block, and a divider right under text gets a blank line so it is not
/// read as a heading underline. A standard fenced block, as an imported note has, is kept.
pub fn readable(body: &str) -> (String, Vec<(usize, usize)>) {
    let source: Vec<&str> = body.split('\n').collect();
    let block_line = |line: &str| line == "```" || line.starts_with("``` ");
    // A fence opens a standard block when it names a language, or when plain lines follow it
    // up to a closing fence; a bare fence next to block lines is an empty line of code.
    let opens = |index: usize| {
        let line = source[index];
        let tagged = line.len() > 3 && line.starts_with("```") && !block_line(line);
        let bare = line == "```"
            && (index == 0 || !block_line(source[index - 1]))
            && source.get(index + 1).is_some_and(|next| !block_line(next))
            && source[index + 1..].contains(&"```");
        tagged || bare
    };
    let (mut out, mut lines, mut at) = (String::new(), Vec::new(), 0);
    let (mut fenced, mut standard) = (false, false);
    for (index, line) in source.iter().copied().enumerate() {
        let is_code = !standard && block_line(line) && !opens(index);
        if is_code != fenced {
            out.push_str("```\n");
            fenced = is_code;
        } else if !standard && line == "---" && index > 0 && !source[index - 1].trim().is_empty() {
            out.push('\n');
        }
        if standard {
            standard = line != "```";
        } else if !is_code {
            standard = opens(index);
        }
        let kept = if is_code {
            line.get(4..).unwrap_or("")
        } else {
            line
        };
        lines.push((out.len(), at + line.len() - kept.len()));
        out.push_str(kept);
        out.push('\n');
        at += line.len() + 1;
    }
    if fenced {
        out.push_str("```\n");
    }
    (out, lines)
}

/// Where an offset in [`readable`]'s text sits in the body it was made from.
pub fn source_offset(lines: &[(usize, usize)], offset: usize) -> Option<usize> {
    let (shown, source) = lines.iter().rev().find(|(shown, _)| *shown <= offset)?;
    Some(source + offset - shown)
}

/// Flips the task marker whose `[` sits at `offset`. Anything else is left alone.
pub fn with_task(body: &str, offset: usize, checked: bool) -> Option<String> {
    let marker = body.get(offset..offset + 3)?;
    if !matches!(marker, "[ ]" | "[x]" | "[X]" | "[~]") {
        return None;
    }
    let mut next = body.to_owned();
    next.replace_range(offset + 1..offset + 2, if checked { "x" } else { " " });
    Some(next)
}

fn note_list(s: &App, k: &Kit) -> El {
    let c = &k.c;
    let add = Button::new(t("New note"))
        .variant(ButtonVariant::Outline)
        .on_press(|s: &mut App| {
            flush_note(s);
            let made = s.store.write(|connection| {
                vestra_core::create_note(
                    connection,
                    "Untitled".into(),
                    String::new(),
                    String::new(),
                    String::new(),
                    None,
                    None,
                )
            });
            if let Some(note) = made {
                open_note(s, note.id);
                s.note_reading = false;
            }
        })
        .build(k)
        .key("new-note");
    let mut list = col().w(260.0).gap(4.0).child(add);
    let shown: Vec<_> = s
        .store
        .notes
        .iter()
        .filter(|note| note.folder != ARCHIVE_FOLDER)
        .collect();
    if shown.is_empty() && s.store.error.is_none() {
        list = list.child(ui::muted(t("No notes yet"), k));
    }
    for note in shown {
        let id = note.id;
        let active = s.note == Some(id);
        let when = day_of(note.updated_at)
            .map(|day| day.format("%d %b").to_string())
            .unwrap_or_default();
        list = list.child(
            col()
                .key(format!("note-{id}"))
                .w_full()
                .px(12.0)
                .py(8.0)
                .gap(2.0)
                .radius(k.radius.md)
                .fill(if active { c.layer_02 } else { c.layer_01 })
                .border(
                    1.0,
                    if active {
                        c.border_base
                    } else {
                        c.border_muted
                    },
                )
                .on_press(move |s: &mut App| open_note(s, id))
                .child(
                    text(note.title.clone())
                        .font(k.ty.ui_medium)
                        .color(c.text_base)
                        .truncate(),
                )
                .child(ui::label(format!("{} · {when}", note.folder), k)),
        );
    }
    list
}

fn editor(s: &App, id: i64, k: &Kit) -> El {
    let title = TextInput::new(&s.note_title)
        .large()
        .width(None)
        .placeholder(t("Title"))
        .on_edit(|s: &mut App| &mut s.note_title)
        .on_change(|s: &mut App, _| edited(s))
        .build(k);
    let mode = SegmentedControl::new(&[t("Edit"), t("Read")], Some(usize::from(s.note_reading)))
        .label(t("Mode"))
        .on_pick(|s: &mut App, index, _| s.note_reading = index == 1)
        .build(k);
    let saved = ui::label(
        if s.note_dirty.is_some() {
            t("Saving…")
        } else {
            t("Saved")
        },
        k,
    );
    let actions = row()
        .w_full()
        .gap(8.0)
        .center_y()
        .child(mode)
        .child(saved)
        .child(rune::el().grow(1.0))
        .child(
            Button::new(t("Archive"))
                .variant(ButtonVariant::Outline)
                .on_press(move |s: &mut App| {
                    flush_note(s);
                    if s.store
                        .write(|connection| vestra_core::archive_note(connection, id))
                        .is_some()
                    {
                        close_note(s);
                    }
                })
                .build(k)
                .key("archive-note"),
        )
        .child(
            Button::new(t("Move to trash"))
                .variant(ButtonVariant::Danger)
                .on_press(move |s: &mut App| {
                    flush_note(s);
                    if s.store
                        .write(|connection| vestra_core::delete_note(connection, id))
                        .is_some()
                    {
                        close_note(s);
                    }
                })
                .build(k)
                .key("trash-note"),
        );
    let mut pane = col()
        .grow(1.0)
        .min_w(0.0)
        .gap(12.0)
        .child(title)
        .child(actions);
    if s.note_reading {
        let (shown, lines) = readable(&s.note_body.text);
        let page = Markdown::new(shown)
            .on_task(move |s: &mut App, _: &str, offset, checked| {
                let next = source_offset(&lines, offset)
                    .and_then(|at| with_task(&s.note_body.text, at, checked));
                if let Some(next) = next {
                    s.note_body = TextEdit::new(next);
                    edited(s);
                }
            })
            .build(k);
        return pane.child(ui::card(k).w_full().padding(20.0).child(page));
    }
    let mut blocks = col().w_full().gap(6.0);
    for (index, group) in BLOCKS.chunks(5).enumerate() {
        let mut line = row().key(format!("blocks-{index}")).gap(6.0);
        for (name, snippet) in group.iter().copied() {
            line = line.child(
                Button::new(t(name))
                    .variant(ButtonVariant::Outline)
                    .on_press(move |s: &mut App| {
                        s.note_body = TextEdit::new(with_block(&s.note_body.text, snippet));
                        edited(s);
                    })
                    .build(k)
                    .key(name),
            );
        }
        blocks = blocks.child(line);
    }
    pane = pane.child(blocks).child(
        TextArea::new(&s.note_body)
            .width(None)
            .auto_grow(16, 400)
            .placeholder(t("Write in Markdown, or add a block above"))
            .on_edit(|s: &mut App| &mut s.note_body)
            .on_change(|s: &mut App, _| edited(s))
            .build(k),
    );
    pane
}

pub fn notes(s: &App, k: &Kit, body: El) -> El {
    let pane = match s.note.filter(|id| s.store.note(*id).is_some()) {
        Some(id) => editor(s, id, k),
        None => col()
            .grow(1.0)
            .child(ui::muted(t("Pick a note, or make a new one"), k)),
    };
    body.child(row().w_full().gap(24.0).child(note_list(s, k)).child(pane))
}

#[cfg(test)]
mod tests {
    use super::{readable, source_offset, with_block, with_task};

    #[test]
    fn block_goes_on_its_own_line() {
        assert_eq!(with_block("", "- [ ] "), "- [ ] ");
        assert_eq!(with_block("Intro\n\n", "---"), "Intro\n---");
    }

    #[test]
    fn task_marker_flips_only_on_a_marker() {
        assert_eq!(
            with_task("- [ ] a\n- [x] b", 2, true).as_deref(),
            Some("- [x] a\n- [x] b")
        );
        assert_eq!(
            with_task("- [ ] a\n- [x] b", 10, false).as_deref(),
            Some("- [ ] a\n- [ ] b")
        );
        assert_eq!(with_task("plain", 1, true), None);
        assert_eq!(with_task("é[ ]", 1, true), None);
    }

    #[test]
    fn reading_view_fences_code_lines_and_keeps_offsets() {
        let body = "Intro\n---\n``` let a = 1;\n```\n``` a\n- [ ] task";
        let (shown, lines) = readable(body);
        assert_eq!(
            shown,
            "Intro\n\n---\n```\nlet a = 1;\n\na\n```\n- [ ] task\n"
        );
        let mark = shown.find("[ ]").unwrap();
        assert_eq!(source_offset(&lines, mark), body.find("[ ]"));
        assert_eq!(readable("``` x").0, "```\nx\n```\n");
        let standard = "```\n# not a heading\n```\n```rust\nfn main() {}\n```\n- [ ] task\n";
        assert_eq!(readable(standard.trim_end()).0, standard);
    }
}
