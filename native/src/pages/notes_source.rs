use super::notes::edited;
use super::notes_page::{Kind, face, kind};
use super::parts::{Look, btn, tool};
use crate::{App, i18n::t, ui};
use rune::{El, TextEdit, Tx, col, row, spacer, text};
use rune_kit::{Kit, TextArea, TextInput};

#[derive(Default)]
pub(super) struct Search {
    query: TextEdit,
    replacement: TextEdit,
}

pub(super) fn split_capture(mut text: &str) -> (String, String) {
    while let Some((line, rest)) = text.split_once('\n') {
        if !line.trim().is_empty() {
            break;
        }
        text = rest;
    }
    let (first, rest) = text.split_once('\n').unwrap_or((text, ""));
    let (block, prefix) = kind(first);
    let (title, body) = if block == Kind::Text && !first.trim().is_empty() {
        (first.trim(), rest)
    } else {
        (first[prefix..].trim(), text)
    };
    let title = if title.is_empty() {
        t("Untitled")
    } else {
        title
    };
    (title.to_owned(), body.to_owned())
}

pub(super) fn duplicate(edit: &mut TextEdit) {
    let line = edit.line_range(edit.line_of_byte(edit.focus));
    let copy = format!("\n{}", &edit.text[line.clone()]);
    edit.set_caret(line.end);
    edit.insert(&copy);
}

fn format_line(edit: &mut TextEdit, marker: &str) {
    let line = edit.line_range(edit.line_of_byte(edit.focus));
    let current = &edit.text[line.clone()];
    let (_, prefix) = kind(current);
    let next = if &current[..prefix] == marker {
        ""
    } else {
        marker
    };
    let caret = edit.focus.max(line.start + prefix) - prefix + next.len();
    edit.set_selection(line.start, line.start + prefix);
    edit.insert(next);
    edit.set_caret(caret);
}

pub(super) fn capture_tools() -> El {
    let mut tools = row().center_y().gap(3.);
    for (label, marker, glyph) in [
        ("Heading 2", "## ", &ui::HASH),
        ("To-do", "- [ ] ", &ui::LIST_CHECKS),
        ("Bullet list", "- ", &ui::LIST),
        ("Quote", "> ", &ui::QUOTE),
        ("Code", "``` ", &ui::CODE),
    ] {
        tools = tools.child(
            super::notch::tool(glyph, t(label).to_owned())
                .key(format!("capture-{label}"))
                .on_press_tx(move |s: &mut App, tx| {
                    format_line(&mut s.new_task, marker);
                    tx.focus("notch-capture", false);
                }),
        );
    }
    tools
        .child(
            super::notch::tool(&ui::SEARCH, t("Find exact text").to_owned())
                .key("capture-find")
                .on_press_tx(open_search),
        )
        .child(
            super::notch::tool(&ui::COPY, t("Duplicate line").to_owned())
                .key("capture-duplicate")
                .on_press_tx(|s: &mut App, tx| {
                    duplicate(&mut s.new_task);
                    tx.focus("notch-capture", false);
                }),
        )
}

pub(super) fn switch(k: &Kit) -> El {
    btn(
        Some(&ui::KEYBOARD),
        t("Edit as text"),
        Look::Outline,
        false,
        k,
    )
    .key("note-source")
    .on_press_tx(|s: &mut App, tx| {
        s.nv.source = Some(Box::default());
        s.nv.extract = None;
        s.nv.meeting = None;
        s.nv.selecting_all = false;
        s.nv.drag_sel = None;
        s.nv.titling = false;
        if let Some(index) = s.nv.block.take() {
            let offset = super::notes_page::lines(s)
                .iter()
                .take(index + 1)
                .map(|block| block.len() + 1)
                .sum::<usize>();
            s.note_body.set_caret(offset.saturating_sub(1));
        }
        s.nv.cell = None;
        tx.focus("note-raw", false);
    })
}

fn find_next(body: &mut TextEdit, query: &str) {
    if query.is_empty() {
        return;
    }
    let start = body.range().1;
    if let Some(at) = body.text[start..]
        .find(query)
        .map(|i| i + start)
        .or_else(|| body.text.find(query))
    {
        body.set_selection(at, at + query.len());
    }
}

pub(super) fn open_search(s: &mut App, tx: &mut Tx) {
    s.nv.source.get_or_insert_default();
    tx.focus("note-find", true);
}

fn next(s: &mut App, tx: &mut Tx) {
    if let Some(search) = &s.nv.source {
        if s.notch {
            find_next(&mut s.new_task, &search.query.text);
            tx.focus("notch-capture", false);
        } else {
            find_next(&mut s.note_body, &search.query.text);
            tx.focus("note-raw", false);
        }
    }
}

fn replace_all(body: &mut TextEdit, query: &str, replacement: &str) -> bool {
    if query.is_empty() || query == replacement || !body.text.contains(query) {
        return false;
    }
    let result = body.text.replace(query, replacement);
    body.set_selection(0, body.text.len());
    body.insert(&result);
    true
}

pub(super) fn search_bar(body: &TextEdit, search: &Search, k: &Kit) -> El {
    let query = &search.query.text;
    let count = if query.is_empty() {
        0
    } else {
        body.text.matches(query).count()
    };
    let find = TextInput::new(&search.query)
        .width(None)
        .placeholder(t("Find exact text"))
        .on_edit(|s: &mut App| &mut s.nv.source.get_or_insert_default().query)
        .on_submit(next)
        .build(k)
        .key("note-find");
    let replace = TextInput::new(&search.replacement)
        .width(None)
        .placeholder(t("Replace with"))
        .on_edit(|s: &mut App| &mut s.nv.source.get_or_insert_default().replacement)
        .build(k)
        .key("note-replacement");
    row()
        .w_full()
        .gap(8.)
        .center_y()
        .child(col().grow(1.).w(0.).child(find))
        .child(
            text(count.to_string())
                .font(face(12.0, 500.0))
                .color(k.c.text_muted),
        )
        .child(
            tool(&ui::CHEVRON_DOWN, t("Find next"), false, k)
                .key("note-next")
                .on_press_tx(next),
        )
        .child(col().grow(1.).w(0.).child(replace))
        .child(
            btn(None, t("Replace all"), Look::Outline, false, k)
                .key("note-replace-all")
                .opacity(if count > 0 { 1. } else { 0.5 })
                .on_press_tx(|s: &mut App, tx| {
                    let Some(search) = &s.nv.source else { return };
                    let query = &search.query.text;
                    let replacement = &search.replacement.text;
                    if s.notch {
                        replace_all(&mut s.new_task, query, replacement);
                        tx.focus("notch-capture", false);
                    } else if replace_all(&mut s.note_body, query, replacement) {
                        edited(s);
                        tx.focus("note-raw", false);
                    }
                }),
        )
}

pub(super) fn editor(s: &App, search: &Search, window_h: f32, k: &Kit) -> El {
    let body = &s.note_body;
    let line = body.line_of_byte(body.focus);
    let column = body.text[body.line_range(line).start..body.focus]
        .chars()
        .count();
    let header = row()
        .w_full()
        .gap(8.)
        .center_y()
        .child(
            text(s.note_title.text.clone())
                .font(face(17.0, 500.0))
                .color(k.c.text_base)
                .truncate()
                .grow(1.)
                .min_w(0.),
        )
        .child(
            btn(Some(&ui::COPY), t("Duplicate line"), Look::Ghost, false, k)
                .key("note-duplicate")
                .on_press_tx(|s: &mut App, tx| {
                    duplicate(&mut s.note_body);
                    edited(s);
                    tx.focus("note-raw", false);
                }),
        )
        .child(
            btn(Some(&ui::LAYERS), t("View blocks"), Look::Outline, false, k)
                .key("note-blocks")
                .on_press(|s: &mut App| {
                    s.nv.source = None;
                    super::notes_images::load(s);
                }),
        );
    let search_bar = search_bar(body, search, k);
    let area = TextArea::new(body)
        .width(None)
        .rows(100)
        .line_home_end(true)
        .return_inserts_newline(true)
        .reveal_caret_on_focus(true)
        .wrap_anywhere()
        .scroll_bar(true)
        .max_height((window_h - 236.).max(80.))
        .on_edit(|s: &mut App| &mut s.note_body)
        .on_change(|s: &mut App, _| edited(s))
        .on_key_preview(|s: &mut App, key, tx| {
            if key.is_command('d') {
                duplicate(&mut s.note_body);
                edited(s);
                return true;
            }
            if key.is_command('f') || key.is_command('h') {
                tx.focus("note-find", true);
                return true;
            }
            false
        })
        .build(k)
        .key("note-raw");
    let status = format!(
        "{} {}   ·   {} {}",
        t("Line"),
        line + 1,
        t("Column"),
        column + 1
    );
    col()
        .w_full()
        .h_full()
        .px(28.)
        .py(20.)
        .gap(14.)
        .child(header)
        .child(search_bar)
        .child(area)
        .child(spacer())
        .child(text(status).font(face(12.0, 500.0)).color(k.c.text_muted))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unicode_matches_wrap_and_replace_in_one_undo() {
        let mut body = TextEdit::new("école é\nÉcole é");
        body.set_caret(0);
        find_next(&mut body, "é");
        assert_eq!(body.range(), (0, 2));
        find_next(&mut body, "é");
        assert_eq!(body.range(), (7, 9));
        body.set_caret(body.text.len());
        find_next(&mut body, "é");
        assert_eq!(body.range(), (0, 2));
        assert!(!replace_all(&mut body, "", "x"));
        assert!(replace_all(&mut body, "é", "a"));
        assert_eq!(body.text, "acole a\nÉcole a");
        body.undo();
        assert_eq!(body.text, "école é\nÉcole é");
    }

    #[test]
    fn capture_preserves_indents_and_first_line_blocks() {
        assert_eq!(
            split_capture("\r\n  \nRapat\n\n    lanjut"),
            ("Rapat".into(), "\n    lanjut".into())
        );
        let mut body = TextEdit::new("Rapat\nCek\n    lanjut");
        body.set_caret(9);
        format_line(&mut body, "- [ ] ");
        duplicate(&mut body);
        assert_eq!(
            split_capture(&body.text),
            ("Rapat".into(), "- [ ] Cek\n- [ ] Cek\n    lanjut".into())
        );
        assert_eq!(
            split_capture("\n- [ ] Beli"),
            ("Beli".into(), "- [ ] Beli".into())
        );
        format_line(&mut body, "- [ ] ");
        assert_eq!(body.text, "Rapat\n- [ ] Cek\nCek\n    lanjut");
    }
}
