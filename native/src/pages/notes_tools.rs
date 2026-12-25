//! What the page editor has beyond typing, after the React client: the `/` block menu, `[[`
//! page links, block reordering, tags, favorites, subpages, version history, quick add.

use rune::{Drag, El, Icon, Phase, TextEdit, Tx, col, el, icon, row, text};
use rune_kit::{Kit, TextInput};
use vestra_core::{Note, NoteVersion};

use super::notes::{flush_note, open_note};
use super::notes_page::{edit_block, face, lines, set_body, typed};
use crate::i18n::t;
use crate::ui::{self, Finish};
use crate::{App, Page};

/// A block being dragged to another place on the page.
#[derive(Default)]
pub enum Grab {
    #[default]
    Idle,
    Held {
        from: usize,
        at: [f32; 2],
    },
}

#[derive(Default)]
pub struct Tools {
    pub tagging: bool,
    pub tags: TextEdit,
    pub grab: Grab,
    /// Where each block sits in the window, as layout last reported it.
    pub rows: Vec<[f32; 4]>,
    /// The open page's saved versions, once asked for.
    pub history: Option<Vec<NoteVersion>>,
    pub quick: TextEdit,
    pub pictures: super::notes_images::Pictures,
    /// The `/` menu row the arrow keys are on.
    pub pick: usize,
    /// The block whose grip menu is open.
    pub menu: Option<usize>,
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

/// The block kinds a line starting with `/` asks for, or None when the line is not a command.
pub fn slash(typed: &str) -> Option<Vec<usize>> {
    let query = typed.strip_prefix('/')?.trim().to_lowercase();
    Some(
        (0..SLASH.len())
            .filter(|index| {
                let item = &SLASH[*index];
                item.label.to_lowercase().contains(&query) || item.words.contains(&query)
            })
            .collect(),
    )
}

/// Where an unfinished `[[` starts and what was typed after it.
pub fn link_query(typed: &str) -> Option<(usize, &str)> {
    let at = typed.rfind("[[")?;
    let rest = &typed[at + 2..];
    (!rest.contains("]]") && !rest.contains('\n')).then_some((at, rest))
}

/// The page titles a line links to with `[[Title]]`.
pub fn links(line: &str) -> Vec<&str> {
    let mut found = Vec::new();
    let mut rest = line;
    while let Some(start) = rest.find("[[") {
        let after = &rest[start + 2..];
        let Some(end) = after.find("]]") else { break };
        if end > 0 {
            found.push(&after[..end]);
        }
        rest = &after[end + 2..];
    }
    found
}

/// Moves the line at `from` so it ends up at `to`.
pub fn moved(lines: &mut Vec<String>, from: usize, to: usize) {
    if from >= lines.len() || from == to {
        return;
    }
    let line = lines.remove(from);
    lines.insert(to.min(lines.len()), line);
}

/// The block whose vertical span holds the pointer; past the last one, the last.
pub fn row_at(rows: &[[f32; 4]], y: f32) -> Option<usize> {
    let found = rows
        .iter()
        .position(|rect| rect[3] > 0.0 && y >= rect[1] && y < rect[1] + rect[3]);
    found.or_else(|| {
        let last = rows.iter().rposition(|rect| rect[3] > 0.0)?;
        (y >= rows[last][1] + rows[last][3]).then_some(last)
    })
}

/// Turns the edited block into the chosen kind and drops the typed command.
pub fn choose(s: &mut App, item: usize) {
    let Some(index) = s.nv.block else { return };
    let mut all = lines(s);
    if index >= all.len() {
        return;
    }
    let marker = SLASH[item].marker;
    let next = match marker {
        DIVIDER => {
            all[index] = DIVIDER.to_owned();
            all.insert(index + 1, String::new());
            index + 1
        }
        TABLE => {
            let made = [
                format!("| {} 1 | {} 2 |", t("Column"), t("Column")),
                "| --- | --- |".to_owned(),
                "|  |  |".to_owned(),
                String::new(),
            ];
            all.splice(index..=index, made);
            index + 2
        }
        _ => {
            all[index] = marker.to_owned();
            index
        }
    };
    set_body(s, &all);
    edit_block(s, next);
}

/// Enter with the `/` menu open picks its first item.
pub fn enter_picks(s: &mut App) -> bool {
    if !s.nv.prefix.is_empty() {
        return false;
    }
    match slash(&s.nv.line.text) {
        Some(found) if !found.is_empty() => {
            let at = s.nv.tools.pick.min(found.len() - 1);
            s.nv.tools.pick = 0;
            choose(s, found[at]);
            true
        }
        _ => false,
    }
}

/// Up and down move through the `/` menu while it is open; true when the key was taken.
pub fn arrows(s: &mut App, down: bool) -> bool {
    if !s.nv.prefix.is_empty() {
        return false;
    }
    let Some(found) = slash(&s.nv.line.text).filter(|found| !found.is_empty()) else {
        return false;
    };
    let at = s.nv.tools.pick.min(found.len() - 1);
    s.nv.tools.pick = if down {
        (at + 1) % found.len()
    } else {
        (at + found.len() - 1) % found.len()
    };
    true
}

fn menu(k: &Kit) -> El {
    col()
        .w(280.0)
        .px(4.0)
        .py(4.0)
        .radius(10.0)
        .fill(k.c.layer_02)
        .border(1.0, k.c.border_muted)
}

fn item(glyph: &'static Icon, label: String, hint: String, k: &Kit) -> El {
    row()
        .w_full()
        .min_h(30.0)
        .px(8.0)
        .gap(9.0)
        .center_y()
        .radius(7.0)
        .hover_fill(k.c.hover)
        .role("button")
        .label(label.clone())
        .child(icon(glyph, 14.0).color(k.c.text_muted))
        .child(text(label).font(face(13.0, 500.0)).color(k.c.text_base))
        .child(el().grow(1.0))
        .child(
            text(hint)
                .font(face(12.0, 400.0))
                .color(k.c.text_faint)
                .truncate(),
        )
}

/// The menu under the edited block: block kinds after `/`, pages after `[[`.
pub fn under(s: &App, k: &Kit) -> Option<El> {
    if s.nv.prefix.is_empty()
        && let Some(found) = slash(&s.nv.line.text)
    {
        let mut list = menu(k).key("slash-menu");
        if found.is_empty() {
            list = list.child(
                el().px(8.0).py(6.0).child(
                    text(t("No block matches."))
                        .font(face(12.0, 400.0))
                        .color(k.c.text_faint),
                ),
            );
        }
        let picked = s.nv.tools.pick.min(found.len().saturating_sub(1));
        for (place, index) in found.into_iter().enumerate() {
            let entry = &SLASH[index];
            list = list.child(
                item(
                    entry.glyph,
                    t(entry.label).to_owned(),
                    t(entry.hint).to_owned(),
                    k,
                )
                .fill(if place == picked {
                    k.c.hover
                } else {
                    rune::Color::TRANSPARENT
                })
                .key(format!("slash-{index}"))
                .on_press(move |s: &mut App| choose(s, index)),
            );
        }
        return Some(list);
    }
    let (at, query) = link_query(&s.nv.line.text)?;
    let query = query.to_lowercase();
    let mut list = menu(k).key("link-menu");
    let pages = s
        .store
        .notes
        .iter()
        .filter(|note| Some(note.id) != s.note && !note.title.trim().is_empty())
        .filter(|note| note.title.to_lowercase().contains(&query))
        .take(6);
    let mut any = false;
    for note in pages {
        any = true;
        let title = note.title.clone();
        list = list.child(
            item(&ui::NOTES, note.title.clone(), note.folder.clone(), k)
                .key(format!("link-{}", note.id))
                .on_press(move |s: &mut App| {
                    let kept = s.nv.line.text[..at.min(s.nv.line.text.len())].to_owned();
                    s.nv.line = TextEdit::new(format!("{kept}[[{title}]] "));
                    s.nv.line.focused = true;
                    typed(s);
                }),
        );
    }
    if !any {
        list = list.child(
            el().px(8.0).py(6.0).child(
                text(t("No page with that name."))
                    .font(face(12.0, 400.0))
                    .color(k.c.text_faint),
            ),
        );
    }
    Some(list)
}

fn shift(s: &mut App, index: usize, to: usize) {
    let mut all = lines(s);
    if to >= all.len() {
        return;
    }
    moved(&mut all, index, to);
    set_body(s, &all);
    s.nv.block = None;
    s.nv.tools.menu = Some(to);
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

/// Duplicate, move and delete for one block, opened with a press on its grip.
pub fn block_menu(index: usize, k: &Kit) -> El {
    let entry = |glyph, label: &'static str, hint: &str| item(glyph, t(label).to_owned(), hint.to_owned(), k);
    menu(k)
        .key("block-menu")
        .child(
            entry(&ui::ARROW_UP, "Move up", "")
                .key("block-up")
                .on_press(move |s: &mut App| shift(s, index, index.saturating_sub(1))),
        )
        .child(
            entry(&ui::CHEVRON_DOWN, "Move down", "")
                .key("block-down")
                .on_press(move |s: &mut App| shift(s, index, index + 1)),
        )
        .child(
            entry(&ui::LAYERS, "Duplicate", "")
                .key("block-copy")
                .on_press(move |s: &mut App| {
                    s.nv.tools.menu = None;
                    let mut all = lines(s);
                    if let Some(line) = all.get(index).cloned() {
                        all.insert(index + 1, line);
                        set_body(s, &all);
                    }
                }),
        )
        .child(
            entry(&ui::TRASH, "Delete block", "")
                .key("block-delete")
                .on_press(move |s: &mut App| {
                    s.nv.tools.menu = None;
                    let mut all = lines(s);
                    if index < all.len() {
                        all.remove(index);
                        s.nv.block = None;
                        set_body(s, &all);
                    }
                }),
        )
}

/// The grip that shows beside a hovered block, or the one being edited (`shown`); dragging it moves the block.
pub fn grip(index: usize, shown: bool, k: &Kit) -> El {
    el().w(18.0)
        .h(24.0)
        .center()
        .radius(5.0)
        .group_opacity(if shown { 1.0 } else { 0.0 }, 1.0)
        .hover_fill(k.c.hover)
        .key(format!("block-grip-{index}"))
        .label(t("Drag to move, press for more"))
        .role("button")
        .on_press(move |s: &mut App| {
            let open = s.nv.tools.menu == Some(index);
            s.nv.tools.menu = (!open).then_some(index);
        })
        .child(icon(&ui::GRIP, 13.0).color(k.c.text_faint))
        .on_drag(
            move |s: &mut App, drag: &mut Drag, tx: &mut Tx| match drag.phase {
                Phase::Down => {}
                Phase::Move => {
                    s.nv.block = None;
                    s.nv.tools.menu = None;
                    s.nv.tools.grab = Grab::Held {
                        from: index,
                        at: drag.window_point(),
                    };
                    tx.instant();
                }
                Phase::Up => {
                    let Grab::Held { from, at } = std::mem::take(&mut s.nv.tools.grab) else {
                        return;
                    };
                    if drag.cancelled() {
                        return;
                    }
                    if let Some(to) = row_at(&s.nv.tools.rows, at[1]) {
                        let mut all = lines(s);
                        moved(&mut all, from, to);
                        set_body(s, &all);
                    }
                }
            },
        )
}

/// Whether the dragged block would land on this one.
pub fn lands(s: &App, index: usize) -> bool {
    match s.nv.tools.grab {
        Grab::Held { from, at } => from != index && row_at(&s.nv.tools.rows, at[1]) == Some(index),
        Grab::Idle => false,
    }
}

pub fn held(s: &App, index: usize) -> bool {
    matches!(s.nv.tools.grab, Grab::Held { from, .. } if from == index)
}

pub fn placed(s: &mut App, index: usize, rect: [f32; 4]) {
    let rows = &mut s.nv.tools.rows;
    if rows.len() <= index {
        rows.resize(index + 1, [0.0; 4]);
    }
    rows[index] = rect;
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

/// The pages a block links to, as chips that open them.
pub fn link_chips(s: &App, line: &str, target: Option<i64>, k: &Kit) -> Option<El> {
    let mut chips = row().pt(2.0).gap(6.0).flex_wrap();
    let mut any = false;
    let named = links(line)
        .into_iter()
        .filter_map(|title| s.store.notes.iter().find(|note| note.title == title));
    let reference = target.and_then(|id| s.store.note(id));
    for note in named.chain(reference) {
        let title = &note.title;
        any = true;
        let id = note.id;
        chips = chips.child(
            row()
                .h(20.0)
                .px(7.0)
                .gap(5.0)
                .center_y()
                .radius(6.0)
                .fill(k.c.layer_02)
                .hover_fill(k.c.hover)
                .key(format!("open-link-{id}"))
                .role("link")
                .label(title.to_owned())
                .on_press(move |s: &mut App| open_note(s, id))
                .child(icon(&ui::ARROW_UP_RIGHT, 11.0).color(k.c.text_muted))
                .child(
                    text(title.to_owned())
                        .font(face(12.0, 500.0))
                        .color(k.c.text_base),
                ),
        );
    }
    any.then_some(chips)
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
    flush_note(s);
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
        s.nv.titling = true;
        s.note_title.focused = true;
    }
}

pub fn to_task(s: &mut App, id: i64) {
    flush_note(s);
    if s.note_dirty.is_some() {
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
    flush_note(s);
    let back = s
        .store
        .write(|connection| vestra_core::restore_note_version(connection, id, version));
    if let Some(note) = back {
        s.note_title = TextEdit::new(note.title);
        s.note_body = TextEdit::new(note.body);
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
        .child(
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
        )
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
        el()
            .absolute(0.0, 0.0)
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
        .child(item(&ui::NOTES, t("Open").to_owned(), false, |s, id| {
            s.page = crate::Page::Notes;
            super::notes::open_note(s, id);
        }, "ctx-open"))
        .child(item(&ui::ASSISTANT, t("Ask Vestra").to_owned(), false, |s, id| {
            super::bot_view::enter(s, false);
            super::bot_actions::from_note(s, id);
        }, "ctx-ask-vestra"))
        .child(item(&ui::PLUS, t("New subpage").to_owned(), false, subpage, "ctx-subpage"))
        .child(item(
            &ui::STAR,
            t(if favorite { "Remove from favorites" } else { "Add to favorites" }).to_owned(),
            false,
            toggle_favorite,
            "ctx-favorite",
        ))
        .child(el().h(1.0).mx(4.0).my(3.0).fill(c.border_muted))
        .child(item(&ui::ARCHIVE, t("Archive").to_owned(), false, |s, id| {
            flush_note(s);
            if s.store
                .write(|connection| vestra_core::archive_note(connection, id))
                .is_some()
                && s.note == Some(id)
            {
                super::notes::close_note(s);
            }
        }, "ctx-archive"))
        .child(item(&ui::TRASH, t("Move to trash").to_owned(), true, |s, id| {
            flush_note(s);
            if s.store
                .write(|connection| vestra_core::delete_note(connection, id))
                .is_some()
                && s.note == Some(id)
            {
                super::notes::close_note(s);
            }
        }, "ctx-trash"));
    layer.push(
        el().absolute(0.0, 0.0)
            .w_full()
            .h_full()
            .key("ctx-menu-host")
            .child(menu),
    );
}
