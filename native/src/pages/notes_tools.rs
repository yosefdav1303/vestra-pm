//! What the page editor has beyond typing: the menus for `/`, `[[` and a block's grip, tags,
//! favorites, subpages, version history, quick add.

use std::ops::Range;

use rune::{El, Icon, TextEdit, Tx, col, el, icon, row, text};
use rune_kit::{Kit, TextInput};
use vestra_core::{Note, NoteVersion};

use super::notes::{flush_note, leave_note, open_note};
use super::notes_live::{self as live, FIELD};
use super::notes_page::{Font, face};
use super::notes_text::{self as doc, Part, What, parts};
use crate::i18n::t;
use crate::ui::{self, Finish};
use crate::{App, Page};

#[derive(Default)]
pub struct Tools {
    pub tagging: bool,
    pub tags: TextEdit,
    /// A block being dragged: where it was, and the block it is over now.
    pub grab: Option<[usize; 2]>,
    /// The open page's saved versions, once asked for.
    pub history: Option<Vec<NoteVersion>>,
    pub quick: TextEdit,
    pub pictures: super::notes_images::Pictures,
    /// The row of the open menu the arrow keys are on.
    pub pick: usize,
    /// The block whose grip menu is open, and where its grip was pressed.
    pub menu: Option<usize>,
    pub spot: [f32; 2],
}

pub struct Slash {
    pub label: &'static str,
    pub hint: &'static str,
    pub words: &'static str,
    pub marker: &'static str,
    pub glyph: &'static Icon,
}

const TABLE: &str = "|";
const DIVIDER: &str = "---";

pub static SLASH: [Slash; 12] = [
    Slash {
        label: "Text",
        hint: "Plain paragraph",
        words: "text teks paragraf plain",
        marker: "",
        glyph: &ui::TYPE,
    },
    Slash {
        label: "Heading 1",
        hint: "Large heading",
        words: "h1 heading judul besar title",
        marker: "# ",
        glyph: &ui::HASH,
    },
    Slash {
        label: "Heading 2",
        hint: "Medium heading",
        words: "h2 heading judul sedang subtitle",
        marker: "## ",
        glyph: &ui::HASH,
    },
    Slash {
        label: "Heading 3",
        hint: "Small heading",
        words: "h3 heading judul kecil",
        marker: "### ",
        glyph: &ui::HASH,
    },
    Slash {
        label: "To-do",
        hint: "List with checkboxes",
        words: "todo checkbox task tugas cek",
        marker: "- [ ] ",
        glyph: &ui::LIST_CHECKS,
    },
    Slash {
        label: "Bullet list",
        hint: "Bulleted list",
        words: "bullet list daftar poin ul",
        marker: "- ",
        glyph: &ui::LIST,
    },
    Slash {
        label: "Numbered list",
        hint: "List with numbers",
        words: "numbered number nomor angka ol ordered list daftar",
        marker: "1. ",
        glyph: &ui::ROWS,
    },
    Slash {
        label: "Callout",
        hint: "Highlighted note",
        words: "callout info catatan penting sorot tip",
        marker: "> 💡 ",
        glyph: &ui::INFO,
    },
    Slash {
        label: "Quote",
        hint: "Quotation",
        words: "quote kutipan blockquote",
        marker: "> ",
        glyph: &ui::STICKY,
    },
    Slash {
        label: "Code",
        hint: "Program code or a query",
        words: "code kode sql query program script mono",
        marker: "``` ",
        glyph: &ui::KEYBOARD,
    },
    Slash {
        label: "Table",
        hint: "Rows and columns",
        words: "table tabel grid kolom baris column row",
        marker: TABLE,
        glyph: &ui::TASKS,
    },
    Slash {
        label: "Divider",
        hint: "Dividing line",
        words: "divider pembatas garis hr rule separator",
        marker: DIVIDER,
        glyph: &ui::MINIMIZE,
    },
];

/// The block kinds a `/` command asks for, by name in either language or by what it is called.
pub(super) fn kinds(query: &str) -> impl Iterator<Item = usize> {
    let query = query.trim().to_lowercase();
    (0..SLASH.len()).filter(move |index| {
        let item = &SLASH[*index];
        item.label.to_lowercase().contains(&query)
            || t(item.label).to_lowercase().contains(&query)
            || item.words.contains(&query)
    })
}

/// One row of a menu that floats over the page.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Item {
    /// Put this kind of block at the caret.
    Block(usize),
    Link,
    Document,
    Font(Font),
    Page(i64),
    /// Turn the chosen blocks into this kind.
    Turn(usize),
    /// Open the list of kinds.
    Kinds,
    Up,
    Down,
    Copy,
    Delete,
}

/// What a `/` or `[[` at `range` offers.
fn asked(s: &App, range: &Range<usize>) -> Vec<Item> {
    let Some(typed) = s.note_body.text.get(range.clone()) else {
        return Vec::new();
    };
    if let Some(title) = typed.strip_prefix("[[") {
        let title = title.to_lowercase();
        return s
            .store
            .notes
            .iter()
            .filter(|note| Some(note.id) != s.note && note.deleted_at.is_none())
            .filter(|note| !note.title.trim().is_empty())
            .filter(|note| note.title.to_lowercase().contains(&title))
            .take(8)
            .map(|note| Item::Page(note.id))
            .collect();
    }
    let query = typed.trim_start_matches('/').to_lowercase();
    let named = |words: &str| words.contains(&query);
    let mut found: Vec<Item> = kinds(&query).map(Item::Block).collect();
    if named("link to page tautkan halaman page tautan") {
        found.push(Item::Link);
    }
    if named("document dokumen file berkas lampiran attach") {
        found.push(Item::Document);
    }
    found.extend(
        Font::ALL
            .into_iter()
            .filter(|font| named("font huruf") || named(&font.name().to_lowercase()))
            .map(Item::Font),
    );
    found
}

pub fn has_items(s: &App, range: &Range<usize>) -> bool {
    !asked(s, range).is_empty()
}

/// The rows of whichever menu is open.
fn items(s: &App) -> Vec<Item> {
    if let Some(range) = &s.nv.live.menu {
        return asked(s, range);
    }
    if s.nv.live.turning {
        return (0..SLASH.len())
            .filter(|index| !matches!(SLASH[*index].marker, TABLE | DIVIDER))
            .map(Item::Turn)
            .collect();
    }
    let all = parts(&s.note_body.text);
    let Some(part) = s.nv.tools.menu.and_then(|index| all.get(index)) else {
        return Vec::new();
    };
    let mut found = vec![Item::Up, Item::Down, Item::Copy, Item::Delete];
    if !part.what.is_object() {
        found.insert(0, Item::Kinds);
    }
    found
}

/// Up and down move through the open menu; true when there was one.
pub fn step(s: &mut App, down: bool, tx: &mut Tx) -> bool {
    let count = items(s).len();
    if count == 0 {
        return false;
    }
    let at = s.nv.tools.pick.min(count - 1);
    s.nv.tools.pick = if down {
        (at + 1) % count
    } else {
        (at + count - 1) % count
    };
    tx.scroll_into_view(format!("menu-item-{}", s.nv.tools.pick));
    true
}

/// Enter takes the row the arrow keys are on; false when no menu has one.
pub fn pick(s: &mut App, tx: &mut Tx) -> bool {
    let found = items(s);
    let Some(item) = found.get(s.nv.tools.pick.min(found.len().saturating_sub(1))) else {
        return false;
    };
    run(s, *item, tx);
    true
}

/// Does what a menu row says and closes the menu.
pub fn run(s: &mut App, item: Item, tx: &mut Tx) {
    let typed = s.nv.live.menu.take();
    let block = s.nv.tools.menu;
    if item == Item::Kinds {
        (s.nv.live.turning, s.nv.tools.pick) = (true, 0);
        return;
    }
    s.nv.live.close();
    (s.nv.tools.menu, s.nv.tools.pick) = (None, 0);
    // The typed command goes with what it asked for, as one step to undo.
    let drop_typed = |edit: &mut TextEdit| {
        if let Some(range) = typed.clone() {
            edit.set_selection(range.start, range.end);
            edit.insert("");
        }
    };
    if let Some(part) = block.and_then(|at| parts(&s.note_body.text).into_iter().nth(at)) {
        // The caret goes along with the block whose grip was pressed.
        s.note_body.set_caret(part.words().end);
    }
    match item {
        Item::Block(index) => live::act(s, tx, |edit| {
            edit.undo_group(|edit| {
                drop_typed(edit);
                place(edit, SLASH[index].marker);
            })
        }),
        Item::Link => live::act(s, tx, |edit| {
            edit.undo_group(|edit| {
                drop_typed(edit);
                edit.insert("[[");
            })
        }),
        Item::Document => {
            live::act(s, tx, |edit| edit.undo_group(drop_typed));
            super::notes_files::pick(s, tx);
        }
        Item::Font(font) => {
            live::act(s, tx, |edit| edit.undo_group(drop_typed));
            font.keep(s);
        }
        Item::Page(id) => {
            let Some(title) = s.store.note(id).map(|note| note.title.clone()) else {
                return;
            };
            live::act(s, tx, |edit| {
                edit.undo_group(|edit| {
                    drop_typed(edit);
                    edit.insert(&format!("[[{title}]] "));
                })
            });
        }
        Item::Turn(index) => {
            let which = match block {
                Some(block) => block..block + 1,
                None => doc::chosen(&s.note_body, &parts(&s.note_body.text)),
            };
            live::act(s, tx, |edit| doc::turn(edit, which, SLASH[index].marker));
        }
        Item::Up | Item::Down | Item::Copy | Item::Delete => {
            let Some(block) = block else { return };
            let count = parts(&s.note_body.text).len();
            live::act(s, tx, |edit| match item {
                Item::Up if block > 0 => doc::shift(edit, block, block - 1),
                Item::Down if block + 1 < count => doc::shift(edit, block, block + 2),
                Item::Copy => doc::duplicate(edit, block),
                Item::Delete => doc::remove(edit, block),
                _ => {}
            });
        }
        Item::Kinds => {}
    }
    if matches!(item, Item::Block(index) if SLASH[index].marker == TABLE) {
        // A new table is typed in from its first cell.
        let line = s.note_body.line_of_byte(s.note_body.focus);
        return super::notes_table::edit_cell(s, line.saturating_sub(3), 0);
    }
    s.note_body.focused = true;
    tx.focus(FIELD, false);
}

/// Makes the caret's line the kind `marker` starts, keeping its words. A table or a dividing
/// line has none, so it takes an empty line or goes under a written one.
fn place(edit: &mut TextEdit, marker: &str) {
    match marker {
        TABLE => {
            let name = t("Column");
            doc::insert_lines(
                edit,
                &[
                    format!("| {name} 1 | {name} 2 |"),
                    "| --- | --- |".to_owned(),
                    "|  |  |".to_owned(),
                ],
            );
        }
        DIVIDER => doc::insert_lines(edit, &[DIVIDER.to_owned()]),
        _ => {
            let here = doc::at(&parts(&edit.text), edit.focus);
            doc::turn(edit, here..here + 1, marker);
        }
    }
}

/// The name of a block's kind, as the menus call it.
pub fn kind_name(part: &Part) -> &'static str {
    match part.what {
        What::Head(1) => "Heading 1",
        What::Head(2) => "Heading 2",
        What::Head(_) => "Heading 3",
        What::Todo(_) => "To-do",
        What::Bullet => "Bullet list",
        What::Number(_) => "Numbered list",
        What::Callout => "Callout",
        What::Quote => "Quote",
        What::Table => "Table",
        What::Flow => "Flow",
        What::Divider => "Divider",
        what if what.is_code() => "Code",
        _ => "Text",
    }
}

fn entry(s: &App, item: Item) -> (&'static Icon, String, String) {
    let named = |glyph, name: &str, hint: &str| (glyph, t(name).to_owned(), hint.to_owned());
    match item {
        Item::Block(index) => {
            let kind = &SLASH[index];
            named(kind.glyph, kind.label, t(kind.hint))
        }
        Item::Turn(index) => named(SLASH[index].glyph, SLASH[index].label, ""),
        Item::Link => named(&ui::LINK, "Link to page", "[["),
        Item::Document => named(&ui::PAPERCLIP, "Document", t("From Files")),
        Item::Font(font) => named(&ui::TYPE, font.short(), ""),
        Item::Page(id) => {
            let note = s.store.note(id);
            let title = note.map_or(String::new(), |note| note.title.clone());
            (
                &ui::NOTES,
                title,
                note.map_or(String::new(), |note| note.folder.clone()),
            )
        }
        Item::Kinds => named(&ui::REFRESH, "Turn into", ""),
        Item::Up => named(&ui::ARROW_UP, "Move up", "Alt ↑"),
        Item::Down => named(&ui::CHEVRON_DOWN, "Move down", "Alt ↓"),
        Item::Copy => named(&ui::LAYERS, "Duplicate", "Ctrl D"),
        Item::Delete => named(&ui::TRASH, "Delete", ""),
    }
}

const ROW: f32 = 30.0;

fn item_row(s: &App, at: usize, item: Item, k: &Kit) -> El {
    let (glyph, label, hint) = entry(s, item);
    let on = s.nv.tools.pick == at;
    row()
        .w_full()
        .h(ROW)
        .px(8.0)
        .gap(10.0)
        .center_y()
        .radius(7.0)
        .fill(if on {
            k.c.hover
        } else {
            rune::Color::TRANSPARENT
        })
        .hover_fill(k.c.hover)
        .role("menuitem")
        .label(label.clone())
        .key(format!("menu-item-{at}"))
        .on_press_tx(move |s: &mut App, tx: &mut Tx| run(s, item, tx))
        .child(icon(glyph, 15.0).color(if on { k.c.text_base } else { k.c.text_muted }))
        .child(
            text(label)
                .font(face(13.0, 500.0))
                .color(k.c.text_base)
                .truncate(),
        )
        .child(rune::spacer())
        .child(text(hint).font(face(12.0, 400.0)).color(k.c.text_faint))
}

fn title(words: &str, k: &Kit) -> El {
    el().w_full().h(26.0).px(8.0).pt(6.0).child(
        text(t(words))
            .font(face(12.0, 500.0).lh(16.0))
            .color(k.c.text_faint),
    )
}

/// A menu under `spot` (`[x, y, w, h]` in the window), or over it when there is more room there.
fn float(
    spot: [f32; 4],
    size: [f32; 2],
    window: (f32, f32),
    list: El,
    rest: Option<El>,
    k: &Kit,
) -> El {
    use crate::ui::Finish;
    let under = window.1 - (spot[1] + spot[3]) - 14.0;
    let over = spot[1] - 14.0;
    let down = under >= size[1] || under >= over;
    let high = size[1].min(if down { under } else { over }).max(120.0);
    let y = if down {
        spot[1] + spot[3] + 6.0
    } else {
        spot[1] - 6.0 - high
    };
    let x = spot[0].min(window.0 - size[0] - 8.0).max(8.0);
    col()
        .absolute(x, y)
        .w(size[0])
        .h(high)
        .padding(4.0)
        .radius(12.0)
        .floating(k)
        .key("note-menu")
        .preserve_focus_on_press(true)
        .role("menu")
        .label(t("Blocks and fonts"))
        .child(
            list.w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(rune::ScrollSpec::default()),
        )
        .children(rest)
}

/// Whichever menu is open over the page: for a `/`, a `[[`, or a block's grip.
pub fn menus(s: &App, caret: Option<[f32; 4]>, window: (f32, f32), k: &Kit, layer: &mut Vec<El>) {
    let found = items(s);
    if found.is_empty() {
        return;
    }
    if let Some(range) = &s.nv.live.menu {
        let Some(caret) = caret.filter(|_| s.note_body.focused) else {
            return;
        };
        let page = s.note_body.text[range.clone()].starts_with("[[");
        let (mut list, mut high) = (col(), 10.0);
        let mut fonts = row().w_full().px(8.0).pb(4.0).gap(6.0);
        let (mut any_font, mut last) = (false, None);
        for (at, item) in found.iter().copied().enumerate() {
            if let Item::Font(font) = item {
                any_font = true;
                fonts = fonts.child(font_pill(s, at, font, k));
                continue;
            }
            let group = match item {
                Item::Block(_) => "Blocks",
                Item::Page(_) => "Pages",
                _ => "Insert",
            };
            if last != Some(group) {
                list = list.child(title(group, k));
                (last, high) = (Some(group), high + 26.0);
            }
            list = list.child(item_row(s, at, item, k));
            high += ROW;
        }
        let rest = any_font.then(|| {
            col()
                .w_full()
                .children(
                    last.is_some()
                        .then(|| el().w_full().h(1.0).mt(4.0).fill(k.c.border_muted)),
                )
                .child(title("Font", k))
                .child(fonts)
        });
        if any_font {
            high += 26.0 + 34.0 + if last.is_some() { 5.0 } else { 0.0 };
        }
        // The menu stays put while its command is typed.
        let typed = s.note_body.text[range.clone()].chars().count() as f32;
        let x = caret[0] - typed * 6.5;
        let width = if page { 280.0 } else { 320.0 };
        let menu = float(
            [x, caret[1], 0.0, caret[3]],
            [width, high],
            window,
            list,
            rest,
            k,
        );
        layer.push(menu);
        return;
    }
    if s.nv.tools.menu.is_none() {
        // The kinds under the format bar, which draws them itself.
        return;
    }
    let spot = [
        s.nv.tools.spot[0] - 10.0,
        s.nv.tools.spot[1] - 8.0,
        20.0,
        18.0,
    ];
    list_menu(s, found, spot, window, k, layer);
}

/// The kinds a selection can turn into, under the format bar.
pub fn turn_menu(s: &App, spot: [f32; 4], window: (f32, f32), k: &Kit, layer: &mut Vec<El>) {
    list_menu(s, items(s), spot, window, k, layer);
}

fn list_menu(
    s: &App,
    found: Vec<Item>,
    spot: [f32; 4],
    window: (f32, f32),
    k: &Kit,
    layer: &mut Vec<El>,
) {
    // Anything pressed outside it closes the menu.
    layer.push(
        el().absolute(0.0, 0.0)
            .w_full()
            .h_full()
            .key("note-menu-away")
            .preserve_focus_on_press(true)
            .on_press(|s: &mut App| {
                s.nv.live.close();
                s.nv.tools.menu = None;
            }),
    );
    let high = found.len() as f32 * ROW + 10.0;
    let mut list = col();
    for (at, item) in found.into_iter().enumerate() {
        list = list.child(item_row(s, at, item, k));
    }
    layer.push(float(spot, [216.0, high], window, list, None, k));
}

fn font_pill(s: &App, at: usize, font: Font, k: &Kit) -> El {
    let (on, here) = (s.nv.font == font, s.nv.tools.pick == at);
    row()
        .grow(1.0)
        .h(ROW)
        .gap(6.0)
        .center()
        .radius(7.0)
        .border(
            1.0,
            if on || here {
                k.c.border_base
            } else {
                k.c.border_muted
            },
        )
        .fill(if on || here {
            k.c.hover
        } else {
            rune::Color::TRANSPARENT
        })
        .hover_fill(k.c.hover)
        .role("menuitemradio")
        .label(t(font.name()))
        .key(format!("menu-item-{at}"))
        .on_press_tx(move |s: &mut App, tx: &mut Tx| run(s, Item::Font(font), tx))
        .child(
            text("Aa")
                .font(font.on(face(14.0, 500.0), false))
                .color(k.c.text_base),
        )
        .child(text(t(font.short())).font(face(12.0, 500.0)).color(if on {
            k.c.text_base
        } else {
            k.c.text_muted
        }))
}

fn small(glyph: &'static Icon, label: &str, k: &Kit) -> El {
    el().size(22.0, 22.0)
        .center()
        .radius(6.0)
        .hover_fill(k.c.hover)
        .role("button")
        .label(label.to_owned())
        .child(icon(glyph, 12.0).color(k.c.text_muted))
}

pub(super) fn note_reference(line: &str) -> Option<(&str, i64)> {
    let (label, target) = line.strip_prefix('[')?.split_once("](")?;
    let id = target
        .strip_prefix("vestra-note:")?
        .strip_suffix(')')?
        .parse()
        .ok()?;
    Some((label, id))
}

pub(super) struct NoteReference<'a> {
    pub range: std::ops::Range<usize>,
    pub label: &'a str,
    pub id: i64,
}

// Notes also stores single-line code as "``` text" or "```sql text".
// Mask unpaired markers for Markdown parsing while retaining byte offsets.
fn link_markdown(body: &str) -> std::borrow::Cow<'_, str> {
    let mut markdown = std::borrow::Cow::Borrowed(body);
    let mut offset = body.len();
    let mut next_is_close = false;
    for row in body.split_inclusive('\n').rev() {
        offset -= row.len();
        let line = row.trim_end_matches(['\r', '\n']);
        if !line.trim_start().starts_with("```") {
            continue;
        }
        let close = line.trim().bytes().all(|c| c == b'`');
        if !close && !next_is_close && line.starts_with("```") && line.contains(' ') {
            markdown.to_mut().replace_range(offset..offset + 3, "   ");
        }
        next_is_close = close && !next_is_close;
    }
    markdown
}

pub(super) fn note_references(body: &str) -> Vec<NoteReference<'_>> {
    use pulldown_cmark::{Event, Parser, Tag};

    if !body.contains("](vestra-note:") {
        return Vec::new();
    }
    let markdown = link_markdown(body);
    Parser::new(&markdown)
        .into_offset_iter()
        .filter_map(|(event, range)| {
            if !matches!(event, Event::Start(Tag::Link { .. }))
                || (range.start > 0 && !body[..range.start].ends_with('\n'))
                || (range.end < body.len() && !body[range.end..].starts_with(['\r', '\n']))
            {
                return None;
            }
            let (label, id) = note_reference(&body[range.clone()])?;
            Some(NoteReference { range, label, id })
        })
        .collect()
}

/// The Tag value: the saved tags, or the field while they are edited.
pub fn tags(s: &App, note: &Note, k: &Kit) -> El {
    let id = note.id;
    if s.nv.tools.tagging {
        return TextInput::new(&s.nv.tools.tags)
            .plain()
            .width(Some(260.0))
            .autofocus()
            .placeholder(t("Tags, separated by commas"))
            .on_edit(|s: &mut App| &mut s.nv.tools.tags)
            .on_submit(move |s: &mut App, _: &mut Tx| {
                let next =
                    s.nv.tools
                        .tags
                        .text
                        .split(',')
                        .map(str::trim)
                        .filter(|tag| !tag.is_empty())
                        .collect::<Vec<_>>()
                        .join(", ");
                s.nv.tools.tagging = false;
                flush_note(s);
                s.store.write(|connection| {
                    let now = vestra_core::get_note(connection, id)?;
                    vestra_core::update_note(connection, id, now.title, now.folder, next, now.body)
                });
            })
            .build(k)
            .key("note-tags-input");
    }
    let saved = note.tags.clone();
    let shown = if saved.trim().is_empty() {
        text(t("+ add"))
            .font(face(13.0, 400.0))
            .color(k.c.text_muted)
    } else {
        text(saved.clone())
            .font(face(13.0, 400.0))
            .color(k.c.text_base)
    };
    el().key("note-tags")
        .role("button")
        .label(t("Edit tags"))
        .on_press(move |s: &mut App| {
            s.nv.tools.tags = TextEdit::new(saved.clone());
            s.nv.tools.tags.focused = true;
            s.nv.tools.tagging = true;
            s.nv.block = None;
        })
        .child(shown)
}

pub fn set_parent(s: &mut App, id: i64, parent: Option<i64>) {
    let favorite = s.store.note(id).is_some_and(|note| note.favorite);
    s.store
        .write(|connection| vestra_core::set_note_meta(connection, id, parent, favorite));
}

pub fn toggle_favorite(s: &mut App, id: i64) {
    let Some((parent, favorite)) = s.store.note(id).map(|note| (note.parent_id, note.favorite))
    else {
        return;
    };
    s.store
        .write(|connection| vestra_core::set_note_meta(connection, id, parent, !favorite));
}

pub fn subpage(s: &mut App, parent: i64) {
    if !leave_note(s) {
        return;
    }
    let (folder, project) = s.store.note(parent).map_or((String::new(), None), |note| {
        (note.folder.clone(), note.project_id)
    });
    let made = s.store.write(|connection| {
        vestra_core::create_note(
            connection,
            "Untitled".into(),
            folder,
            String::new(),
            String::new(),
            Some(parent),
            project,
        )
    });
    if let Some(note) = made {
        open_note(s, note.id);
        s.blank_note = Some(note.id);
        s.nv.titling = true;
        s.note_title.focused = true;
    }
}

pub fn to_task(s: &mut App, id: i64) {
    if !leave_note(s) {
        return;
    }
    if s.store
        .write(|connection| vestra_core::convert_note_to_task(connection, id))
        .is_some()
    {
        s.nv.extract = None;
        s.page = Page::Tasks;
    }
}

fn load_history(s: &mut App, id: i64) {
    s.nv.tools.history = s
        .store
        .write(|connection| vestra_core::list_note_versions(connection, id));
}

fn restore(s: &mut App, id: i64, version: i64) {
    if !leave_note(s) {
        return;
    }
    let back = s
        .store
        .write(|connection| vestra_core::restore_note_version(connection, id, version));
    if back.is_some() {
        super::notes::follow_saved(s);
        s.nv.block = None;
        load_history(s, id);
    }
}

/// Subpages and version history, for the page's right rail.
pub fn rail_sections(s: &App, note: &Note, mut side: El, k: &Kit) -> El {
    let c = &k.c;
    let id = note.id;
    let children: Vec<&Note> = s
        .store
        .notes
        .iter()
        .filter(|other| other.parent_id == Some(id))
        .collect();
    side = side.child(
        row()
            .w_full()
            .pt(18.0)
            .pb(8.0)
            .center_y()
            .child(ui::eyebrow(
                &format!("{} · {}", t("Subpages"), children.len()),
                k,
            ))
            .child(el().grow(1.0))
            .child(
                small(&ui::PLUS, t("New subpage"), k)
                    .key("note-subpage")
                    .on_press(move |s: &mut App| subpage(s, id)),
            ),
    );
    for child in children {
        let child_id = child.id;
        side = side.child(
            row()
                .w_full()
                .min_h(28.0)
                .px(6.0)
                .gap(8.0)
                .center_y()
                .radius(8.0)
                .hover_fill(c.hover)
                .key(format!("subpage-{child_id}"))
                .on_press(move |s: &mut App| open_note(s, child_id))
                .child(icon(&ui::NOTES, 13.0).color(c.text_muted))
                .child(
                    text(if child.title.trim().is_empty() {
                        t("Untitled").to_owned()
                    } else {
                        child.title.clone()
                    })
                    .font(face(13.0, 400.0))
                    .color(c.text_base)
                    .truncate(),
                ),
        );
    }
    let open = s.nv.tools.history.is_some();
    side = side.child(
        row()
            .w_full()
            .pt(18.0)
            .pb(8.0)
            .gap(6.0)
            .center_y()
            .key("note-history")
            .role("button")
            .label(t("Version history"))
            .on_press(move |s: &mut App| {
                if s.nv.tools.history.take().is_none() {
                    flush_note(s);
                    load_history(s, id);
                }
            })
            .child(ui::eyebrow(t("Version history"), k))
            .child(el().grow(1.0))
            .child(
                icon(
                    if open {
                        &ui::CHEVRON_DOWN
                    } else {
                        &ui::CHEVRON_RIGHT
                    },
                    12.0,
                )
                .color(c.text_faint),
            ),
    );
    let Some(versions) = &s.nv.tools.history else {
        return side;
    };
    if versions.is_empty() {
        side = side.child(
            text(t("No earlier versions yet."))
                .font(face(12.0, 400.0).lh(16.0))
                .color(c.text_faint),
        );
    }
    for version in versions {
        let version_id = version.id;
        let when = chrono::DateTime::from_timestamp(version.created_at, 0)
            .map(|at| {
                at.with_timezone(&chrono::Local)
                    .format("%d %b %H:%M")
                    .to_string()
            })
            .unwrap_or_default();
        side = side.child(
            col()
                .w_full()
                .py(6.0)
                .gap(2.0)
                .child(
                    row()
                        .w_full()
                        .center_y()
                        .child(text(when).font(face(12.0, 500.0)).color(c.text_base))
                        .child(el().grow(1.0))
                        .child(
                            el().h(20.0)
                                .px(7.0)
                                .center()
                                .radius(6.0)
                                .border(1.0, c.border_muted)
                                .hover_fill(c.hover)
                                .key(format!("version-restore-{version_id}"))
                                .role("button")
                                .label(t("Restore"))
                                .on_press(move |s: &mut App| restore(s, id, version_id))
                                .child(
                                    text(t("Restore"))
                                        .font(face(12.0, 500.0))
                                        .color(c.text_base),
                                ),
                        ),
                )
                .child(
                    text(version.preview.clone())
                        .font(face(12.0, 400.0).lh(16.0))
                        .color(c.text_faint)
                        .w_full()
                        .truncate(),
                ),
        );
    }
    side
}

/// Quick add under the list's filters: a title and Enter saves a page to Inbox without opening it.
pub fn quick_add(s: &App, k: &Kit) -> El {
    row()
        .w_full()
        .h(40.0)
        .px(12.0)
        .gap(10.0)
        .center_y()
        .radius(10.0)
        .surface(k)
        .child(icon(&ui::PLUS, 15.0).color(k.c.text_faint))
        .child(el().grow(1.0).w(0.0).child(
            TextInput::new(&s.nv.tools.quick)
                .plain()
                .placeholder(t("Write a quick note, then Enter"))
                .width(None)
                .on_edit(|s: &mut App| &mut s.nv.tools.quick)
                .on_submit(|s: &mut App, _: &mut Tx| {
                    let title = s.nv.tools.quick.text.trim().to_owned();
                    if title.is_empty() {
                        return;
                    }
                    let made = s.store.write(|connection| {
                        vestra_core::create_note(
                            connection,
                            title,
                            "Inbox".into(),
                            String::new(),
                            String::new(),
                            None,
                            None,
                        )
                    });
                    if made.is_some() {
                        s.nv.tools.quick = TextEdit::new("");
                        s.nv.tools.quick.focused = true;
                    }
                })
                .build(k)
                .key("notes-quick"),
        ))
        .child(ui::cap("Enter", k))
}

/// The sidebar pages' right-click menu: the same actions the Tauri sidebar offered, anchored
/// where the press landed. A full-window catcher behind it closes it on any press.
pub fn ctx_menu(s: &App, k: &Kit, layer: &mut Vec<El>, window_h: f32) {
    let Some((id, x, y)) = s.ctx_menu else {
        return;
    };
    let c = &k.c;
    // Overlay entries only escape the root's normal flow when absolute, as Dialog's layer is.
    layer.push(
        el().absolute(0.0, 0.0)
            .w_full()
            .h_full()
            .key("ctx-menu-dismiss")
            .on_press(|s: &mut App| s.ctx_menu = None)
            .on_secondary_press(|s: &mut App, _, _| s.ctx_menu = None),
    );
    let favorite = s.store.note(id).is_some_and(|note| note.favorite);
    let item = |glyph: &'static rune::Icon,
                label: String,
                danger: bool,
                work: fn(&mut App, i64),
                key: &'static str| {
        let ink = if danger { c.danger.fg } else { c.text_base };
        row()
            .key(key)
            .w_full()
            .h(28.0)
            .px(9.0)
            .gap(8.0)
            .center_y()
            .radius(6.0)
            .hover_fill(c.hover)
            .role("button")
            .label(label.clone())
            .focusable(true)
            .press_on_return()
            .child(icon(glyph, 13.0).color(if danger { c.danger.fg } else { c.text_muted }))
            .child(text(label).font(face(12.0, 500.0)).color(ink))
            .on_press(move |s: &mut App| {
                s.ctx_menu = None;
                work(s, id);
            })
    };
    // Flip up when the menu would cross the window's foot — measured from the real
    // window height, not a fixed line, because the window can be shorter than the menu.
    let menu_h = 205.0;
    let top = if y + menu_h > window_h - 8.0 {
        (y - menu_h).max(8.0)
    } else {
        y
    };
    let menu = col()
        .w(190.0)
        .padding(4.0)
        .gap(1.0)
        .radius(10.0)
        .fill(c.layer_01)
        .border(1.0, c.border_muted)
        .shadow(12.0, 32.0, rune::Color::BLACK.alpha(0.45))
        .absolute(x.min(760.0), top)
        .key("ctx-menu")
        .focus_group()
        .child(item(
            &ui::NOTES,
            t("Open").to_owned(),
            false,
            |s, id| {
                s.page = crate::Page::Notes;
                super::notes::open_note(s, id);
            },
            "ctx-open",
        ))
        .child(item(
            &ui::ASSISTANT,
            t("Ask Vestra").to_owned(),
            false,
            |s, id| {
                super::bot_view::enter(s, false);
                super::bot_actions::from_note(s, id);
            },
            "ctx-ask-vestra",
        ))
        .child(item(
            &ui::PLUS,
            t("New subpage").to_owned(),
            false,
            subpage,
            "ctx-subpage",
        ))
        .child(item(
            &ui::STAR,
            t(if favorite {
                "Remove from favorites"
            } else {
                "Add to favorites"
            })
            .to_owned(),
            false,
            toggle_favorite,
            "ctx-favorite",
        ))
        .child(el().h(1.0).mx(4.0).my(3.0).fill(c.border_muted))
        .child(item(
            &ui::ARCHIVE,
            t("Archive").to_owned(),
            false,
            |s, id| {
                if leave_note(s)
                    && s.store
                    .write(|connection| vestra_core::archive_note(connection, id))
                    .is_some()
                    && s.note == Some(id)
                {
                    super::notes::close_note(s);
                }
            },
            "ctx-archive",
        ))
        .child(item(
            &ui::TRASH,
            t("Move to trash").to_owned(),
            true,
            ask_delete_note,
            "ctx-trash",
        ));
    layer.push(
        el().absolute(0.0, 0.0)
            .w_full()
            .h_full()
            .key("ctx-menu-host")
            .child(menu),
    );
}

/// What waits for the shared delete confirm dialog.
#[derive(Clone, Debug, PartialEq)]
pub enum PendingDelete {
    Note(i64),
    Task(i64),
    /// An archived note (true) or task (false) that goes to Trash.
    Archived(bool, i64),
    /// Archived items picked in Archive, moved to Trash together.
    ArchivedMany(Vec<(bool, i64)>),
    Template(String),
    Image(i64),
    Reminder(i64),
    Session(i64),
    View(String),
}

/// Asks before a note goes to Trash, from the toolbar or the sidebar's right-click menu.
pub fn ask_delete_note(s: &mut App, id: i64) {
    s.ctx_menu = None;
    ask_delete(s, PendingDelete::Note(id));
}

/// Opens the confirm dialog; nothing is deleted until Hapus is pressed.
pub fn ask_delete(s: &mut App, what: PendingDelete) {
    s.delete_ask = Some(what);
}

fn cancel_delete(s: &mut App) {
    s.delete_ask = None;
}

fn named(title: &str, fallback: &str) -> String {
    if title.trim().is_empty() {
        t(fallback).to_owned()
    } else {
        title.to_owned()
    }
}

/// The name the dialog shows and whether the delete is permanent; None when the item is gone.
fn describe(s: &App, what: &PendingDelete) -> Option<(String, bool)> {
    Some(match what {
        PendingDelete::Note(id) => (named(&s.store.note(*id)?.title, "Untitled"), false),
        PendingDelete::Task(id) => (named(&s.store.task(*id)?.title, "Untitled"), false),
        PendingDelete::Archived(note, id) => {
            let title = if *note {
                s.store.note(*id)?.title.clone()
            } else {
                s.store.task(*id)?.title.clone()
            };
            (named(&title, "Untitled"), false)
        }
        PendingDelete::ArchivedMany(items) => {
            let count = items.len();
            let name = if count == 1 {
                format!("1 {}", t("item"))
            } else {
                format!("{count} {}", t("items"))
            };
            (name, false)
        }
        PendingDelete::Template(id) => {
            let list = super::templates_mine::load(s);
            (named(&list.iter().find(|item| &item.id == id)?.name, "Template"), true)
        }
        PendingDelete::Image(id) => {
            let name = parts(&s.note_body.text)
                .iter()
                .filter(|part| part.what == What::Picture(*id))
                .find_map(|part| {
                    super::notes_images::reference(&s.note_body.text[part.range.clone()])
                        .map(|(name, _)| name.to_owned())
                })?;
            (named(&name, "Picture"), false)
        }
        PendingDelete::Reminder(id) => {
            let words = super::notch::reminders(s)
                .into_iter()
                .find(|item| item.0 == *id)?
                .1;
            (named(&words, "Reminder"), true)
        }
        PendingDelete::Session(id) => {
            let block = s.store.planned.iter().find(|block| block.id == *id)?;
            (named(&block.title, "Session"), true)
        }
        PendingDelete::View(name) => (named(name, "Saved view"), true),
    })
}

fn archive_to_trash(s: &mut App, note: bool, id: i64) {
    let what = if note {
        super::archive::What::Page
    } else {
        super::archive::What::Task
    };
    super::archive::remove(s, what, id);
}

/// Deletes what waits in the confirm dialog, the same way its button did before.
fn confirm_delete(s: &mut App) {
    let Some(what) = s.delete_ask.take() else { return };
    match what {
        PendingDelete::Note(id) => {
            if leave_note(s)
                && s.store
                    .write(|connection| vestra_core::delete_note(connection, id))
                    .is_some()
                && s.note == Some(id)
            {
                super::notes::close_note(s);
            }
        }
        PendingDelete::Task(id) => {
            if s.store
                .write(|connection| vestra_core::delete_task(connection, id))
                .is_some()
            {
                super::task_detail::dismiss(s);
            }
        }
        PendingDelete::Archived(note, id) => archive_to_trash(s, note, id),
        PendingDelete::ArchivedMany(items) => {
            for (note, id) in items {
                archive_to_trash(s, note, id);
            }
            s.lib.picked.clear();
        }
        PendingDelete::Template(id) => {
            super::templates_mine::remove(s, &id);
            s.lib.preview = None;
        }
        PendingDelete::Image(id) => {
            super::notes_images::remove(s, id);
            s.nv.zoom = None;
        }
        PendingDelete::Reminder(id) => super::notch::remove_reminder(s, id),
        PendingDelete::Session(id) => {
            s.store.write(|db| {
                db.execute("DELETE FROM work_blocks WHERE id=?1", [id])
                    .map_err(|e| e.to_string())
            });
        }
        PendingDelete::View(name) => {
            let mut list = super::task_views::saved(s);
            list.retain(|item| item.name != name);
            super::task_views::store(s, &list);
        }
    }
}

/// The confirm dialog for every delete: Batal holds the focus and Esc, Hapus is red.
pub fn note_delete_dialog(s: &App, k: &Kit, layer: &mut Vec<El>) {
    let Some(what) = &s.delete_ask else {
        return;
    };
    let Some((title, permanent)) = describe(s, what) else {
        return;
    };
    let about = match what {
        PendingDelete::Image(_) => "Remove from note",
        _ if permanent => "Delete permanently",
        _ => "Move to trash",
    };
    use super::parts::{Look, btn};
    rune_kit::Dialog::new("note-delete", t("Delete {0}?").replace("{0}", &title))
        .description(t(about))
        .width(400.0)
        .fit()
        .open(true)
        .click_outside(false)
        .close_button(false)
        .on_close(cancel_delete)
        .footer(
            row()
                .gap(8.0)
                .child(
                    btn(None, t("Cancel"), Look::Outline, false, k)
                        .key("note-delete-cancel")
                        .autofocus()
                        .on_press(cancel_delete),
                )
                .child(
                    btn(None, t("Delete"), Look::Danger, false, k)
                        .key("note-delete-confirm")
                        .on_press(confirm_delete),
                ),
        )
        .build(k, layer);
}
