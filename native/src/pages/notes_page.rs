//! The Notes list and the page view, drawn after the React client.

use chrono::Local;
use rune::{Color, El, Icon, TextEdit, TextStyle, Tx, col, el, icon, row, text};
use rune_kit::{CodeEditor, Dialog, Kit, SelectOption, TextInput};
use vestra_core::Note;

use super::notes::{
    ARCHIVE_FOLDER, close_note, discard_untouched_note, edited, flush_note, open_note,
};
use super::notes_code::{blocks, looks_like_sql, query, sql_block};
use super::notes_tools as tools;
use crate::i18n::t;
use super::parts::{Look, btn};
use crate::ui;
use crate::{App, Page, select};

const FOLDERS: [&str; 6] = [
    "Decision", "Work", "Meeting", "Research", "Personal", "Inbox",
];

/// The typeface of a page's text, kept per workspace.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub enum Font {
    #[default]
    Plain,
    Serif,
    Mono,
}

impl Font {
    const SETTING: &str = "notes.font";
    const ALL: [Self; 3] = [Self::Plain, Self::Serif, Self::Mono];

    pub fn saved(s: &App) -> Self {
        match s.store.setting(Self::SETTING).as_deref() {
            Some("serif") => Self::Serif,
            Some("mono") => Self::Mono,
            _ => Self::Plain,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Plain => "Default font",
            Self::Serif => "Serif",
            Self::Mono => "Mono",
        }
    }

    /// The style in this typeface; headings keep their own size.
    pub(super) fn on(self, style: TextStyle, body: bool) -> TextStyle {
        match self {
            Self::Plain => style,
            Self::Serif => TextStyle {
                family: rune::Family::Named(
                    "Georgia, Iowan Old Style, Times New Roman, DejaVu Serif, Liberation Serif",
                ),
                ..style
            },
            Self::Mono => TextStyle {
                family: rune::Family::Named(
                    "JetBrains Mono, Cascadia Code, Consolas, DejaVu Sans Mono",
                ),
                size: if body { 13.0 } else { style.size },
                ..style
            },
        }
    }
}

#[derive(Default)]
pub struct NotesView {
    pub(super) meeting: Option<super::meeting_data::Draft>,
    pub(super) source: Option<Box<super::notes_source::Search>>,
    pub(super) extract: Option<super::checklist::Extract>,
    pub query: TextEdit,
    pub folder: Option<&'static str>,
    /// The line being edited, the Markdown marker it keeps, and its text.
    pub block: Option<usize>,
    pub prefix: String,
    pub line: TextEdit,
    /// The table column being typed in, when the edited line is a table row.
    pub cell: Option<usize>,
    pub font: Font,
    pub titling: bool,
    pub rail_hidden: bool,
    pub tools: super::notes_tools::Tools,
    /// Every block is selected: the next Backspace clears the note, Ctrl+C copies it whole.
    pub selecting_all: bool,
    /// The picture file being previewed large, when one is.
    pub zoom: Option<super::notes_images::Zoom>,
    /// A mouse-drag block selection: the two ends, unordered, inclusive.
    pub drag_sel: Option<[usize; 2]>,
    /// The page under the pointer in the list, shown beside it.
    pub peek: Option<i64>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Text,
    H1,
    H2,
    H3,
    Todo(bool),
    Bullet,
    Number,
    Quote,
    Code,
    Divider,
    Table,
}

/// A line's block kind and how many bytes of it are the Markdown marker.
pub fn kind(line: &str) -> (Kind, usize) {
    for (marker, found) in [
        ("### ", Kind::H3),
        ("## ", Kind::H2),
        ("# ", Kind::H1),
        ("- [ ] ", Kind::Todo(false)),
        ("- [x] ", Kind::Todo(true)),
        ("- [X] ", Kind::Todo(true)),
        ("- ", Kind::Bullet),
        ("> ", Kind::Quote),
    ] {
        if line.starts_with(marker) {
            return (found, marker.len());
        }
    }
    if line == "---" {
        return (Kind::Divider, 0);
    }
    if line.starts_with("```") {
        // Older pastes could stack SQL markers. Hide them without rewriting the note.
        let sql = line.trim_start_matches("```sql ");
        if sql.len() != line.len() {
            return (Kind::Code, line.len() - sql.len());
        }
        let rest = &line[3..];
        let marker = match rest.find(' ') {
            Some(space) => 3 + space + 1,
            None => line.len(),
        };
        return (Kind::Code, marker);
    }
    if line.starts_with('|') {
        return (Kind::Table, 0);
    }
    let digits = line.bytes().take_while(u8::is_ascii_digit).count();
    if digits > 0 && line[digits..].starts_with(". ") {
        return (Kind::Number, digits + 2);
    }
    (Kind::Text, 0)
}

/// The marker the next line starts with after Enter on a line with `prefix`.
pub fn next_prefix(prefix: &str) -> String {
    match kind(prefix).0 {
        Kind::Todo(_) => "- [ ] ".to_owned(),
        Kind::Bullet => "- ".to_owned(),
        Kind::Number => {
            let number: u32 = prefix.trim_end_matches(". ").parse().unwrap_or(0);
            format!("{}. ", number + 1)
        }
        Kind::Code if !is_sql(prefix) => prefix.to_owned(),
        _ => String::new(),
    }
}

fn is_sql(prefix: &str) -> bool {
    super::notes_code::lang(prefix).is_some_and(|tag| tag.eq_ignore_ascii_case("sql"))
}

pub(super) fn face(size: f32, weight: f32) -> TextStyle {
    TextStyle::new(size, weight)
}

fn ago(at: i64) -> String {
    let minutes = (Local::now().timestamp() - at).max(0) / 60;
    match minutes {
        0 => t("just now").to_owned(),
        1..=59 => format!("{minutes} {}", t("m ago")),
        60..=1439 => format!("{} {}", minutes / 60, t("h ago")),
        _ => format!("{} {}", minutes / 1440, t("d ago")),
    }
}

pub(super) fn set_body(s: &mut App, lines: &[String]) {
    s.note_body = TextEdit::new(super::notes_code::join_blocks(lines));
    edited(s);
}

/// Whether the mouse-drag selection covers this block.
fn in_drag_sel(s: &App, index: usize) -> bool {
    let Some([a, b]) = s.nv.drag_sel else {
        return false;
    };
    index >= a.min(b) && index <= a.max(b)
}

/// Drop the selected range, leaving one empty block where it was.
fn delete_drag_sel(s: &mut App) {
    let Some([a, b]) = s.nv.drag_sel else {
        return;
    };
    let (lo, hi) = (a.min(b), a.max(b));
    let mut all = lines(s);
    all.splice(lo..=hi, [String::new()]);
    set_body(s, &all);
    edit_block(s, lo);
    s.nv.drag_sel = None;
}

/// A mouse drag starting on this block: movement past the first block grows a range
/// selection; letting go keeps it and hands the row the keyboard.
fn drag_block(s: &mut App, index: usize, drag: &mut rune::Drag, tx: &mut Tx) {
    match drag.phase {
        rune::Phase::Down => {}
        rune::Phase::Move => {
            let at = drag.window_point();
            let end = tools::row_at(&s.nv.tools.rows, at[1]).unwrap_or(index);
            let start = match s.nv.drag_sel {
                Some([st, _]) => st,
                None => index,
            };
            if end != start {
                s.nv.drag_sel = Some([start, end]);
                s.nv.block = None;
                s.nv.selecting_all = false;
            }
        }
        rune::Phase::Up => {
            if drag.cancelled() {
                s.nv.drag_sel = None;
                return;
            }
            if let Some([a, b]) = s.nv.drag_sel {
                if a != b {
                    tx.focus(format!("block-{index}"), false);
                }
            }
        }
    }
}

pub(super) fn lines(s: &App) -> Vec<String> {
    blocks(&s.note_body.text)
}

pub(super) fn edit_block(s: &mut App, index: usize) {
    let all = lines(s);
    let Some(line) = all.get(index) else { return };
    let (found, marker) = kind(line);
    s.nv.cell = None;
    if found == Kind::Table {
        return super::notes_table::edit_cell(s, index, 0);
    }
    let marker = if matches!(found, Kind::Table | Kind::Divider) {
        0
    } else {
        marker.min(line.len())
    };
    if let Some(sql) = query(line) {
        s.nv.prefix = "```sql ".into();
        s.nv.line = TextEdit::new(sql);
    } else {
        s.nv.prefix = line[..marker].to_owned();
        s.nv.line = TextEdit::new(&line[marker..]);
    }
    s.nv.line.focused = true;
    s.nv.block = Some(index);
    s.nv.titling = false;
    s.nv.tools.menu = None;
}

pub(super) fn typed(s: &mut App) {
    s.nv.tools.pick = 0;
    let Some(index) = s.nv.block else { return };
    let mut all = lines(s);
    if index >= all.len() {
        return;
    }
    if is_sql(&s.nv.prefix) {
        all[index] = sql_block(&s.nv.line.text);
        set_body(s, &all);
        return;
    }
    let raw = format!("{}{}", s.nv.prefix, s.nv.line.text);
    // A marker typed at the start of a plain line turns it into that block.
    if s.nv.prefix.is_empty() {
        let (found, marker) = kind(&raw);
        if marker > 0 && (found != Kind::Code || raw.contains(' ')) {
            s.nv.prefix = raw[..marker].to_owned();
            s.nv.line = TextEdit::new(&raw[marker..]);
            s.nv.line.focused = true;
        }
    }
    all[index] = raw;
    set_body(s, &all);
}

/// The lines a multi-line paste turns one block into: the first pasted line joins the text
/// before the caret, the last joins the text after it, the rest stand alone. Also the index
/// of the line the caret lands in and the caret's byte inside it.
pub fn split_paste(
    prefix: &str,
    text: &str,
    lo: usize,
    hi: usize,
    pasted: &str,
) -> (Vec<String>, usize, usize) {
    let before = text.get(..lo).unwrap_or("");
    let after = text.get(hi..).unwrap_or("");
    let pasted = pasted.replace("\r\n", "\n");
    if prefix.is_empty()
        && let Some(sql) = query(&pasted)
    {
        let mut result = Vec::new();
        if !before.is_empty() {
            result.push(before.to_owned());
        }
        let target = result.len();
        result.push(pasted);
        if !after.is_empty() {
            result.push(after.to_owned());
        }
        return (result, target, sql.len());
    }
    let parts: Vec<&str> = pasted.split('\n').collect();
    let first = if is_sql(prefix) {
        parts[0].trim_start_matches("```sql ")
    } else {
        parts[0]
    };
    // A one-line paste has no middle and no separate last line: first and last are the same
    // line, so it joins both sides into one block instead of slicing parts[1..0].
    if parts.len() == 1 {
        let merged = format!("{prefix}{before}{first}{after}");
        let end = prefix.len() + before.len() + first.len();
        let caret = end.saturating_sub(kind(&merged).1);
        return (vec![merged], 0, caret);
    }
    let last = parts[parts.len() - 1];
    let mut made: Vec<String> = vec![format!("{prefix}{before}{first}")];
    made.extend(
        parts[1..parts.len() - 1]
            .iter()
            .map(|part| (*part).to_owned()),
    );
    made.push(format!("{last}{after}"));
    let caret = last.len().saturating_sub(kind(last).1);
    let made = blocks(&made.join("\n"));
    let target = made.len() - 1;
    let caret = query(&made[target]).map_or(caret, |sql| sql.len());
    (made, target, caret)
}

/// Pastes of several lines become several blocks. Without this a pasted document collapses
/// into one unreadable single-line block.
pub(super) fn paste_lines(s: &mut App, pasted: &str) {
    let mut all = lines(s);
    let (index, split) = if let Some(index) = s.nv.block {
        if index >= all.len() {
            return;
        }
        let lo = s.nv.line.anchor.min(s.nv.line.focus);
        let hi = s.nv.line.anchor.max(s.nv.line.focus);
        (
            index,
            split_paste(&s.nv.prefix, &s.nv.line.text, lo, hi, pasted),
        )
    } else {
        // A page paste starts a new block after any existing prose.
        if all.last().is_some_and(|line| !line.is_empty()) {
            all.push(String::new());
        }
        (all.len() - 1, split_paste("", "", 0, 0, pasted))
    };
    let (made, target, caret) = split;
    all.splice(index..=index, made);
    set_body(s, &all);
    edit_block(s, index + target);
    s.nv.line.set_caret(caret);
}

/// Everything the clipboard can offer a note, richest first: HTML keeps paragraphs, tables
/// and pictures; a copied picture carries its own pixels; picture files paste as pictures.
/// Shared by the editing block's paste hook and the page's paste when no block is focused.
fn paste_content(s: &mut App, content: &rune::ClipboardContent) -> bool {
    let text = content.text();
    if !text.is_empty() && content.image().is_none() && content.files().is_empty() {
        if s.nv.block.is_some() && is_sql(&s.nv.prefix) {
            let text = text.replace("\r\n", "\n").replace('\r', "\n");
            let sql = query(&text).unwrap_or(text);
            s.nv.line.insert_user(&sql);
            typed(s);
            return true;
        }
        let replacing = s.nv.line.range() == (0, s.nv.line.text.len());
        if s.nv.block.is_none() || (s.nv.prefix.is_empty() && (replacing || text.contains('\n'))) {
            let text = text.replace("\r\n", "\n").replace('\r', "\n");
            if let Some(sql) = query(&text).or_else(|| looks_like_sql(&text).then_some(text)) {
                paste_lines(s, &sql_block(&sql));
                return true;
            }
        }
    }
    if let Some(html) = content.html() {
        let pieces = super::notes_paste::html_pieces(html);
        let rich = pieces.iter().any(|piece| {
            matches!(
                piece,
                super::notes_paste::Piece::Image(_) | super::notes_paste::Piece::Table(_)
            )
        }) || pieces.len() > 1;
        if rich && html_paste(s, &pieces) {
            return true;
        }
    }
    // A copied picture (a screenshot, a browser's copy-image) brings its pixels along;
    // they matter more than whatever alt text or link came with them.
    if let Some(image) = content.image() {
        if super::notes_images::paste(s, image.png()) {
            return true;
        }
    }
    for path in content.files() {
        let ext = path
            .extension()
            .and_then(|ext| ext.to_str())
            .unwrap_or_default()
            .to_lowercase();
        let mime = match ext.as_str() {
            "png" => "image/png",
            "jpg" | "jpeg" => "image/jpeg",
            "gif" => "image/gif",
            "webp" => "image/webp",
            "bmp" => "image/bmp",
            _ => continue,
        };
        let Ok(bytes) = std::fs::read(path) else {
            continue;
        };
        if let Some((name, id)) = super::notes_images::import(s, &bytes, mime, &ext) {
            super::notes_images::insert(s, &name, id);
            return true;
        }
    }
    if let Some(table) = super::notes_paste::tab_table(content.text()) {
        paste_lines(s, &table.join("\n"));
        return true;
    }
    if content.text().contains('\n') {
        paste_lines(s, content.text());
        return true;
    }
    false
}

/// Turns the pieces of copied HTML into blocks, fetching the pictures into Files first.
/// False when nothing usable came out of it, so the plain-text paste can take over.
fn html_paste(s: &mut App, pieces: &[super::notes_paste::Piece]) -> bool {
    let mut made: Vec<String> = Vec::new();
    for piece in pieces {
        match piece {
            super::notes_paste::Piece::Line(text) => made.push(text.clone()),
            super::notes_paste::Piece::Image(src) => {
                if let Some((bytes, mime, ext)) = super::notes_paste::fetch_image(src) {
                    if let Some((name, id)) = super::notes_images::import(s, &bytes, &mime, &ext) {
                        made.push(super::notes_images::image_line(&name, id));
                    }
                }
            }
            super::notes_paste::Piece::Table(rows) => {
                made.extend(super::notes_table::written(rows));
            }
        }
    }
    if made.is_empty() {
        return false;
    }
    paste_lines(s, &made.join("\n"));
    super::notes_images::load(s);
    true
}

fn enter(s: &mut App, shift: bool) {
    if super::notes_tools::enter_picks(s) {
        return;
    }
    let Some(index) = s.nv.block else { return };
    let mut all = lines(s);
    if index >= all.len() {
        return;
    }
    if shift && is_sql(&s.nv.prefix) {
        s.nv.line.insert_user("\n");
        typed(s);
        return;
    }
    if !s.nv.prefix.is_empty() && s.nv.line.text.is_empty() {
        all[index] = String::new();
        set_body(s, &all);
        edit_block(s, index);
        return;
    }
    let prefix = next_prefix(&s.nv.prefix);
    all.insert(index + 1, prefix);
    set_body(s, &all);
    edit_block(s, index + 1);
}

fn edit_key(s: &mut App, key: &rune::KeyEvent, tx: &mut Tx) -> bool {
    // With everything selected the keys mean something else:
    // Backspace clears the note, Ctrl+C copies it whole, Escape and
    // plain typing drop the selection.
    if s.nv.selecting_all {
        match key.key {
            rune::Key::Backspace | rune::Key::Delete => {
                set_body(s, &[String::new()]);
                edit_block(s, 0);
                s.nv.selecting_all = false;
                return true;
            }
            rune::Key::Escape => {
                s.nv.selecting_all = false;
                return true;
            }
            _ if key.is_command('c') => {
                tx.copy(lines(s).join("\n"));
                return true;
            }
            _ if key.is_command('a') => return true,
            _ => {
                s.nv.selecting_all = false;
                return false;
            }
        }
    }
    if key.is_command('a') {
        if is_sql(&s.nv.prefix) {
            return false;
        }
        s.nv.selecting_all = true;
        return true;
    }
    if key.is_command('f') {
        super::notes_source::open(s, tx);
        return true;
    }
    if key.key == rune::Key::Escape {
        // Escape steps out of the block, back to reading the note.
        s.nv.block = None;
        return true;
    }
    if key.key != rune::Key::Enter {
        return false;
    }
    enter(s, key.mods.shift);
    true
}

/// A page's own tile: the glyph and colour of its folder.
fn page_tile(note: &Note, size: f32) -> El {
    let (glyph, tone) = ui::folder_mark(&note.folder);
    ui::tile(glyph, tone, size)
}

fn folder_name(note: &Note) -> String {
    if note.folder.is_empty() {
        "Inbox".to_owned()
    } else {
        note.folder.clone()
    }
}

fn title_of(note: &Note) -> String {
    if note.title.trim().is_empty() {
        t("Untitled").to_owned()
    } else {
        note.title.clone()
    }
}

/// The page's first words, without headings, pictures or Markdown marks.
fn excerpt(note: &Note, most: usize) -> String {
    note.body
        .lines()
        .filter(|line| !line.trim().is_empty())
        .filter(|line| {
            !matches!(
                kind(line).0,
                Kind::H1 | Kind::H2 | Kind::H3 | Kind::Divider | Kind::Table | Kind::Code
            ) && super::notes_images::reference(line).is_none()
        })
        .map(|line| line[kind(line).1..].replace("**", ""))
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(most)
        .collect()
}

/// Pages whose text links to this one, by name or by reference.
fn linking<'a>(s: &'a App, note: &Note) -> Vec<&'a Note> {
    let link = format!("[[{}]]", note.title);
    let reference = format!("](vestra-note:{})", note.id);
    s.store
        .notes
        .iter()
        .filter(|other| {
            other.id != note.id
                && ((!note.title.is_empty() && other.body.contains(&link))
                    || (other.body.contains(&reference)
                        && tools::note_references(&other.body)
                            .iter()
                            .any(|r| r.id == note.id)))
        })
        .collect()
}

fn shown(s: &App) -> Vec<&Note> {
    let query = s.nv.query.text.trim().to_lowercase();
    s.store
        .notes
        .iter()
        .filter(|note| note.folder != ARCHIVE_FOLDER && note.deleted_at.is_none())
        .filter(|note| {
            s.nv.folder.is_none_or(|folder| {
                note.folder == folder || (folder == "Inbox" && note.folder.is_empty())
            })
        })
        .filter(|note| {
            query.is_empty()
                || note.title.to_lowercase().contains(&query)
                || note.body.to_lowercase().contains(&query)
        })
        .collect()
}

fn list_row(s: &App, note: &Note, first: bool, k: &Kit) -> El {
    let c = &k.c;
    let id = note.id;
    let title = title_of(note);
    let mut name = row().w_full().gap(6.0).center_y().child(
        text(title.clone())
            .font(face(14.0, 500.0).lh(20.0))
            .color(c.text_base)
            .truncate(),
    );
    if note.favorite {
        name = name.child(icon(&ui::STAR, 13.0).color(c.text_faint));
    }
    let mut line = ui::line(first, 52.0, k)
        .key(format!("note-{id}"))
        .role("button")
        .label(title)
        .focusable(true)
        .press_on_return()
        .on_hover(move |s: &mut App| s.nv.peek = Some(id))
        .on_press(move |s: &mut App| {
            open_note(s, id);
            s.nv.block = None;
        })
        .child(page_tile(note, 28.0))
        .child(
            // An empty page has no second line, so its title stays level with its tile.
            col().grow(1.0).w(0.0).child(name).children(
                Some(excerpt(note, 140))
                    .filter(|words| !words.is_empty())
                    .map(|words| {
                        text(words)
                            .font(face(12.0, 400.0).lh(17.0))
                            .color(c.text_faint)
                            .truncate()
                            .w_full()
                    }),
            ),
        );
    if let Some(project) = s.store.project_name(note.project_id) {
        line = line.child(
            text(project.to_owned())
                .font(face(13.0, 400.0))
                .color(c.text_faint),
        );
    }
    line.child(ui::pill(folder_name(note), None, k)).child(
        row().w(64.0).child(rune::spacer()).child(
            text(ago(note.updated_at))
                .font(face(12.0, 400.0))
                .color(c.text_faint),
        ),
    )
}

/// The page under the pointer, or the newest one, beside the list.
fn peek(s: &App, note: &Note, k: &Kit) -> El {
    let c = &k.c;
    let id = note.id;
    let (_, tone) = ui::folder_mark(&note.folder);
    let project = s
        .store
        .projects
        .iter()
        .find(|project| Some(project.id) == note.project_id);
    let shape = if matches!(note.folder.as_str(), "Decision" | "Decisions") {
        crate::illus::Shape::Card
    } else {
        crate::illus::Shape::Sheets
    };
    let mut about = row().gap(8.0).center_y().child(ui::pill(folder_name(note), None, k));
    if let Some(project) = project {
        about = about.child(ui::project_tile(project, 18.0)).child(
            text(project.name.clone())
                .font(face(13.0, 400.0))
                .color(c.text_muted),
        );
    }
    let mut side = col()
        .key("notes-peek")
        .w(356.0)
        .h_full()
        .px(18.0)
        .py(18.0)
        .gap(12.0)
        .fill(ui::side())
        .border_sides([0.0, 0.0, 0.0, 1.0], c.border_muted)
        .scroll(rune::ScrollSpec::default())
        .child(
            row()
                .w_full()
                .center_y()
                .child(ui::eyebrow(t("Preview"), k))
                .child(rune::spacer())
                .child(
                    btn(None, t("Open page"), Look::Outline, true, k)
                        .child(icon(&ui::ARROW_UP_RIGHT, 14.0).color(c.text_base))
                        .key("notes-peek-open")
                        .on_press(move |s: &mut App| {
                            open_note(s, id);
                            s.nv.block = None;
                        }),
                ),
        )
        .child(crate::illus::stage(shape, tone, 124.0, k))
        .child(
            text(title_of(note))
                .font(ui::display(20.0, 500.0))
                .color(c.text_base)
                .w_full()
                .wrap(),
        )
        .child(about.child(
            text(format!("{} {}", t("Edited"), ago(note.updated_at)))
                .font(face(12.0, 400.0))
                .color(c.text_faint),
        ));
    let words = excerpt(note, 420);
    side = side.child(
        text(if words.is_empty() {
            t("This page is still empty.").to_owned()
        } else {
            words
        })
        .font(face(14.0, 400.0).lh(22.0))
        .color(c.text_muted)
        .w_full()
        .wrap(),
    );
    let (mut todos, mut done) = (0, 0);
    for line in note.body.lines() {
        if let Kind::Todo(checked) = kind(line).0 {
            todos += 1;
            done += usize::from(checked);
        }
    }
    if todos > 0 {
        side = side.child(
            ui::inset(k)
                .w_full()
                .padding(12.0)
                .gap(8.0)
                .child(
                    text(format!(
                        "{done} {} {todos} {}",
                        t("of"),
                        t("to-dos done")
                    ))
                    .font(face(13.0, 500.0))
                    .color(c.text_base),
                )
                .child(ui::bar(done, todos, k)),
        );
    }
    let linked = linking(s, note);
    if !linked.is_empty() {
        side = side.child(el().pt(6.0).child(ui::eyebrow(t("Connected"), k)));
    }
    for other in linked.into_iter().take(6) {
        let id = other.id;
        side = side.child(
            row()
                .w_full()
                .h(28.0)
                .gap(8.0)
                .center_y()
                .key(format!("peek-link-{id}"))
                .role("button")
                .label(title_of(other))
                .focusable(true)
                .press_on_return()
                .on_press(move |s: &mut App| open_note(s, id))
                .child(page_tile(other, 20.0))
                .child(
                    text(title_of(other))
                        .font(face(13.0, 500.0))
                        .color(c.text_base)
                        .truncate()
                        .grow(1.0)
                        .w(0.0),
                )
                .child(
                    text(t("links here"))
                        .font(face(12.0, 400.0))
                        .color(c.text_faint),
                ),
        );
    }
    side
}

fn list(s: &App, k: &Kit, width: f32) -> El {
    let c = &k.c;
    let notes = shown(s);
    let total = s
        .store
        .notes
        .iter()
        .filter(|note| note.folder != ARCHIVE_FOLDER)
        .count();
    let head = row()
        .gap(10.0)
        .center_y()
        .child(
            text("Notes")
                .font(ui::display(22.0, 500.0))
                .color(c.text_base),
        )
        .child(
            text(format!("{total} {}", t("pages")))
                .font(face(13.0, 400.0))
                .color(c.text_muted),
        );
    let room = width - if s.slim { 52.0 } else { 236.0 };
    let wide = room >= 1080.0;
    let search = super::parts::search(
        k,
        if wide { 260.0 } else { 200.0 },
        TextInput::new(&s.nv.query)
            .plain()
            .placeholder(t("Search notes…"))
            .width(None)
            .on_edit(|s: &mut App| &mut s.nv.query)
            .build(k)
            .key("notes-search"),
    );
    let mut filters = row().w_full().gap(6.0).flex_wrap().center_y().child(search);
    for folder in std::iter::once(None).chain(FOLDERS.into_iter().map(Some)) {
        let on = s.nv.folder == folder;
        let name = folder.unwrap_or_else(|| t("All"));
        let mut item = row()
            .h(24.0)
            .px(9.0)
            .gap(6.0)
            .center()
            .radius(12.0)
            .fill(if on { c.bg_contrast } else { c.layer_02 })
            .key(format!("notes-folder-{name}"))
            .role("button")
            .label(name)
            .focusable(true)
            .press_on_return()
            .on_press(move |s: &mut App| s.nv.folder = folder);
        if let Some(folder) = folder {
            item = item.child(
                el().size(6.0, 6.0)
                    .radius(3.0)
                    .fill(ui::solid(ui::folder_mark(folder).1)),
            );
        }
        filters = filters.child(item.child(text(name).font(face(12.0, 500.0)).color(if on {
            c.text_contrast
        } else {
            c.text_muted
        })));
    }
    // This week first, then everything older.
    let week = chrono::Local::now().timestamp() - 7 * 86400;
    let (recent, older): (Vec<&Note>, Vec<&Note>) =
        notes.iter().partition(|note| note.updated_at >= week);
    let mut rows = col().w_full().gap(12.0);
    if notes.is_empty() {
        rows = rows.child(ui::muted(t("No notes match this filter."), k).py(14.0));
    }
    for (name, notes) in [(t("This week"), recent), (t("Earlier"), older)] {
        if notes.is_empty() {
            continue;
        }
        let count = format!(
            "{} {}",
            notes.len(),
            if notes.len() == 1 { t("page") } else { t("pages") }
        );
        let mut group = ui::group(name, &count, c.text_base, k).pb(4.0);
        for (index, note) in notes.into_iter().enumerate() {
            group = group.child(list_row(s, note, index == 0, k));
        }
        rows = rows.child(group);
    }
    let main = col()
        .grow(1.0)
        .w(0.0)
        .h_full()
        .px(24.0)
        .pt(22.0)
        .gap(12.0)
        .child(head)
        .child(filters)
        .child(tools::quick_add(s, k))
        .child(
            rows.pb(20.0)
                .grow(1.0)
                .min_h(0.0)
                .scroll(rune::ScrollSpec::default()),
        );
    let mut page = row().key("page").w_full().h_full().child(main);
    let looked = s
        .nv
        .peek
        .and_then(|id| notes.iter().find(|note| note.id == id))
        .or(notes.first());
    if wide && let Some(note) = looked {
        page = page.child(peek(s, note, k));
    }
    page
}

/// A heading's text style, shown alike while the line is edited and once it is not.
fn heading(found: Kind) -> Option<TextStyle> {
    match found {
        Kind::H1 => Some(TextStyle {
            tracking: -0.52,
            ..ui::display(26.0, 500.0).lh(32.5)
        }),
        Kind::H2 => Some(ui::display(19.0, 500.0).lh(24.7)),
        Kind::H3 => Some(ui::display(15.5, 500.0).lh(21.7)),
        _ => None,
    }
}

/// The field over the line being typed in, in the look the line is read in.
fn field(s: &App, index: usize, language: &str, style: TextStyle, k: &Kit) -> El {
    let empty = s.nv.prefix.is_empty() && language.is_empty();
    let input = CodeEditor::new(&s.nv.line)
        .language_opt((!language.is_empty()).then(|| language.to_owned()))
        .style(style)
        .plain()
        .placeholder(if empty { t("Type / for blocks") } else { "" })
        .line_numbers(false)
        .highlight_active_line(false)
        .highlight_matching_brackets(false)
        .auto_close_pairs(!language.is_empty())
        .auto_indent(!language.is_empty())
        .indent_with_tab(!language.is_empty())
        .wrap(true)
        .rows(1)
        .width(None)
        .reveal_caret_on_focus(true)
        .on_edit(|s: &mut App| &mut s.nv.line)
        .on_change(|s: &mut App, tx| {
            typed(s);
            // At the foot of the page the menu would open below the window.
            if s.nv.prefix.is_empty() && tools::slash(&s.nv.line.text).is_some() {
                tx.scroll_into_view("slash-menu");
            }
        })
        .on_key(edit_key)
        .on_submit(|s: &mut App, _| enter(s, false))
        .on_input_paste(|s: &mut App, content, _| paste_content(s, content))
        .field_menu(super::notes_files::extend_menu, super::notes_files::menu_pick)
        .build(k)
        .autofocus()
        .key(format!("block-input-{index}"));
    if !language.is_empty() {
        return input;
    }
    // The editor pads its text; pull it back so the words don't move when a line is clicked.
    col().w_full().child(
        row()
            .mx(-10.0)
            .my(-8.0)
            .child(el().grow(1.0).w(0.0).child(input)),
    )
}

/// The row of the line being typed in, laid out as every other row, with the `/` menu under it.
fn edited_row(index: usize, line: El, s: &App, menu: bool, k: &Kit) -> El {
    let line = row()
        .ml(-22.0)
        .gap(4.0)
        .py(if menu { 2.0 } else { 0.0 })
        .child(tools::grip(index, true, k))
        .child(el().grow(1.0).w(0.0).child(line));
    col()
        .key(format!("block-{index}"))
        .w_full()
        .gap(4.0)
        .on_layout(move |s: &mut App, rect| tools::placed(s, index, rect))
        .on_key_preview(
            |s: &mut App, key: &rune::KeyEvent, _: &mut Tx| match key.key {
                rune::Key::Down => tools::arrows(s, true),
                rune::Key::Up => tools::arrows(s, false),
                _ => false,
            },
        )
        .child(line)
        .children(menu.then(|| tools::under(s, k)).flatten())
        .children((s.nv.tools.menu == Some(index)).then(|| tools::block_menu(index, k)))
}

fn block(
    s: &App,
    index: usize,
    line: &str,
    number: usize,
    reference: Option<&tools::NoteReference<'_>>,
    k: &Kit,
) -> El {
    let c = &k.c;
    let soft = c.text_base.alpha(0.86);
    let sql = query(line);
    let (found, marker) = if sql.is_some() {
        (Kind::Code, 0)
    } else {
        kind(line)
    };
    let picture = super::notes_images::reference(line).map(|(_, id)| id);
    let words = sql.as_deref().unwrap_or(&line[marker..]);
    if found == Kind::Table && super::notes_table::is_rule(line) {
        return el().key(format!("block-{index}"));
    }
    let editing = s.nv.block == Some(index) && found != Kind::Table;
    if editing && is_sql(&s.nv.prefix) {
        let mono = TextStyle {
            family: rune::Family::Named(
                "JetBrains Mono, Cascadia Code, Consolas, DejaVu Sans Mono",
            ),
            ..face(13.0, 400.0).lh(20.0)
        };
        let line = row()
            .w_full()
            .fill(c.layer_02)
            .child(el().grow(1.0).w(0.0).child(field(s, index, "sql", mono, k)));
        return edited_row(index, line, s, false, k);
    }
    let plain = |style: TextStyle, ink: Color| {
        let style = s.nv.font.on(
            style,
            !matches!(found, Kind::H1 | Kind::H2 | Kind::H3 | Kind::Code),
        );
        // The line being typed in keeps the look it is read in: only a caret is new.
        if editing {
            return field(s, index, "", style, k);
        }
        let (styled, hidden) = if found == Kind::Code {
            Default::default()
        } else {
            super::notes_inline::inline(words)
        };
        let mut spans: Vec<rune::Span> = styled
            .into_iter()
            .map(|(range, how)| {
                let mut span = rune::Span::new(range.start, range.end);
                match how {
                    super::notes_inline::Style::Bold => span.weight = Some(600.0),
                    super::notes_inline::Style::Italic => span.italic = true,
                    super::notes_inline::Style::Code => {
                        span.mono = true;
                        span.bg = Some(c.text_base.alpha(0.08));
                        span.bg_pad = 2.0;
                    }
                }
                span
            })
            .collect();
        if found == Kind::Code {
            if let Some(lang) = sql
                .as_ref()
                .map(|_| "sql")
                .or_else(|| super::notes_code::lang(line))
            {
                let theme = rune_kit::syntax::SyntaxTheme::from_kit(k);
                spans = theme.spans(&rune_kit::syntax::highlight(Some(lang), words), 0);
            }
        }
        rune::rich(words.to_owned(), spans)
            .conceal(hidden)
            .font(style)
            .color(ink)
            .w_full()
            .wrap()
    };
    let body = match found {
        _ if editing && matches!(found, Kind::Divider | Kind::Text) => {
            plain(face(14.0, 400.0).lh(24.0), soft)
        }
        _ if super::notes_files::reference(line).is_some() => {
            super::notes_files::card(s, line, k)
        }
        _ if super::notes_images::reference(line).is_some() => {
            super::notes_images::picture(s, line, k)
        }
        Kind::H1 | Kind::H2 | Kind::H3 => el()
            .w_full()
            .pt(match found {
                Kind::H1 => 8.0,
                Kind::H2 => 6.0,
                _ => 4.0,
            })
            .child(plain(heading(found).unwrap_or(face(14.0, 400.0).lh(24.0)), c.text_base)),
        Kind::Todo(done) => {
            let check = ui::tick(done, k)
                .key(format!("block-check-{index}"))
                .label(words.to_owned())
                .on_press(move |s: &mut App| {
                    let mut all = lines(s);
                    if let Some(line) = all.get_mut(index) {
                        let rest = line.get(6..).unwrap_or("").to_owned();
                        *line = format!("- [{}] {rest}", if done { ' ' } else { 'x' });
                        set_body(s, &all);
                    }
                });
            let mut label = plain(
                face(14.0, 400.0).lh(24.0),
                if done { c.text_faint } else { soft },
            );
            if done && !editing {
                label = label.strike(0, words.len(), None);
            }
            row()
                .w_full()
                .gap(9.0)
                .child(el().pt(5.0).child(check))
                .child(el().grow(1.0).w(0.0).child(label))
        }
        Kind::Bullet | Kind::Number => {
            let lead = if found == Kind::Bullet {
                "•".to_owned()
            } else {
                format!("{number}.")
            };
            row()
                .w_full()
                .gap(9.0)
                .child(
                    el().min_w(15.0)
                        .child(text(lead).font(face(14.0, 400.0).lh(24.0)).color(soft)),
                )
                .child(
                    el().grow(1.0)
                        .w(0.0)
                        .child(plain(face(14.0, 400.0).lh(24.0), soft)),
                )
        }
        Kind::Quote => el()
            .w_full()
            .px(14.0)
            .py(12.0)
            .radius(10.0)
            .fill(ui::sunk(k))
            .border(1.0, c.border_muted)
            .child(plain(face(14.0, 400.0).lh(21.0), soft)),
        Kind::Code => el()
            .w_full()
            .px(12.0)
            .py(4.0)
            .fill(c.layer_02)
            .child(plain(
                TextStyle {
                    family: rune::Family::Named(
                        "JetBrains Mono, Cascadia Code, Consolas, DejaVu Sans Mono",
                    ),
                    ..face(13.0, 400.0).lh(20.0)
                },
                soft,
            )),
        Kind::Divider => el()
            .w_full()
            .py(10.0)
            .child(el().w_full().h(1.0).fill(c.border_muted)),
        Kind::Table => super::notes_table::view(s, index, line, k),
        Kind::Text => {
            if let Some(reference) = reference {
                let (label, id) = (reference.label, reference.id);
                ui::muted(
                    if s.store.note(id).is_some() {
                        label
                    } else {
                        t("In trash")
                    },
                    k,
                )
            } else if words.is_empty() {
                el().w_full().h(24.0)
            } else {
                plain(face(14.0, 400.0).lh(24.0), soft)
            }
        }
    };
    if editing {
        return edited_row(index, body, s, true, k);
    }
    let is_document = super::notes_files::reference(line).is_some();
    row()
        .key(format!("block-{index}"))
        .ml(-22.0)
        .gap(4.0)
        .py(if matches!(found, Kind::Table | Kind::Code) {
            0.0
        } else {
            2.0
        })
        .hover_group()
        .fill(if s.nv.selecting_all || in_drag_sel(s, index) {
            ui::rgb("#3d5a99").alpha(0.28)
        } else {
            Color::TRANSPARENT
        })
        .focusable(true)
        .on_key(|s: &mut App, key: &rune::KeyEvent, tx: &mut Tx| {
            let Some([a, b]) = s.nv.drag_sel else {
                return false;
            };
            match key.key {
                rune::Key::Backspace | rune::Key::Delete => {
                    delete_drag_sel(s);
                    true
                }
                rune::Key::Escape => {
                    s.nv.drag_sel = None;
                    true
                }
                _ if key.is_command('c') => {
                    let (lo, hi) = (a.min(b), a.max(b));
                    let all = lines(s);
                    let end = hi.min(all.len().saturating_sub(1));
                    tx.copy(all[lo.min(end)..=end].join("\n"));
                    true
                }
                _ if key.is_command('a') => {
                    s.nv.drag_sel = None;
                    s.nv.selecting_all = true;
                    true
                }
                _ => {
                    s.nv.drag_sel = None;
                    false
                }
            }
        })
        .on_drag(move |s: &mut App, drag: &mut rune::Drag, tx: &mut Tx| {
            drag_block(s, index, drag, tx)
        })
        .opacity(if tools::held(s, index) { 0.35 } else { 1.0 })
        .border_sides(
            [2.0, 0.0, 0.0, 0.0],
            if tools::lands(s, index) {
                c.text_base
            } else {
                Color::TRANSPARENT
            },
        )
        .on_layout(move |s: &mut App, rect| tools::placed(s, index, rect))
        .child(tools::grip(index, false, k))
        .child(
            col()
                .grow(1.0)
                .w(0.0)
                .on_drag(move |s: &mut App, drag: &mut rune::Drag, tx: &mut Tx| {
                    drag_block(s, index, drag, tx)
                })
                .on_press(move |s: &mut App| {
                    s.nv.selecting_all = false;
                    if s.nv.drag_sel.is_some() {
                        s.nv.drag_sel = None;
                        return;
                    }
                    if found == Kind::Table {
                        return;
                    }
                    if let Some(id) = picture {
                        s.nv.zoom = Some(super::notes_images::Zoom::open(s, id));
                        return;
                    }
                    if is_document {
                        return;
                    }
                    edit_block(s, index);
                })
                .child(body)
                .children(tools::link_chips(s, line, reference.map(|r| r.id), k))
                .children((s.nv.tools.menu == Some(index)).then(|| tools::block_menu(index, k))),
        )
}

fn property(glyph: &'static Icon, name: &str, value: El, k: &Kit) -> El {
    row()
        .w_full()
        .h(28.0)
        .center_y()
        .child(
            row()
                .w(130.0)
                .gap(7.0)
                .center_y()
                .child(icon(glyph, 14.0).color(k.c.text_faint))
                .child(
                    text(name.to_owned())
                        .font(face(13.0, 400.0))
                        .color(k.c.text_faint),
                ),
        )
        .child(value)
}

/// Writes the note's folder, tags or project on top of what the database holds now.
fn update(s: &mut App, id: i64, change: impl FnOnce(&mut Note)) {
    flush_note(s);
    s.store.write(|connection| {
        let mut now = vestra_core::get_note(connection, id)?;
        change(&mut now);
        vestra_core::update_note(connection, id, now.title, now.folder, now.tags, now.body)
    });
}

fn document(
    s: &App,
    note: &Note,
    k: &Kit,
    layer: &mut Vec<El>,
    window_h: f32,
    compact: bool,
) -> El {
    let c = &k.c;
    let id = note.id;
    let title = if s.nv.titling {
        TextInput::new(&s.note_title)
            .plain()
            .text_style(ui::display(32.0, 500.0).lh(40.0))
            .width(None)
            .autofocus()
            .placeholder(t("Untitled"))
            .on_edit(|s: &mut App| &mut s.note_title)
            .on_change(|s: &mut App, _| edited(s))
            .on_submit(|s: &mut App, _: &mut Tx| s.nv.titling = false)
            .build(k)
            .key("note-title-input")
    } else {
        let typed = s.note_title.text.trim();
        el().w_full()
            .key("note-title")
            .on_press(|s: &mut App| {
                s.nv.titling = true;
                s.note_title.focused = true;
                s.nv.block = None;
            })
            .child(
                text(if typed.is_empty() {
                    t("Untitled").to_owned()
                } else {
                    typed.to_owned()
                })
                .font(TextStyle {
                    tracking: -0.48,
                    ..ui::display(32.0, 500.0).lh(40.0)
                })
                .color(if typed.is_empty() {
                    c.text_faint
                } else {
                    c.text_base
                })
                .w_full()
                .wrap(),
            )
    };
    let folder = if note.folder.is_empty() {
        "Inbox".to_owned()
    } else {
        note.folder.clone()
    };
    let mut folders: Vec<SelectOption> = FOLDERS
        .iter()
        .map(|name| SelectOption::new(*name, *name))
        .collect();
    if !FOLDERS.contains(&folder.as_str()) {
        folders.push(SelectOption::new(folder.clone(), folder.clone()));
    }
    let mut parents = vec![SelectOption::new("", t("Top level"))];
    parents.extend(
        s.store
            .notes
            .iter()
            .filter(|other| other.id != id && other.folder != ARCHIVE_FOLDER)
            .map(|other| {
                SelectOption::new(
                    other.id.to_string(),
                    if other.title.trim().is_empty() {
                        t("Untitled").to_owned()
                    } else {
                        other.title.clone()
                    },
                )
            }),
    );
    let mut projects = vec![SelectOption::new("", t("No project"))];
    projects.extend(
        s.store
            .projects
            .iter()
            .map(|project| SelectOption::new(project.id.to_string(), project.name.clone())),
    );
    let parent = note.parent_id.map(|parent| parent.to_string());
    let project = note.project_id.map(|project| project.to_string());
    let props = col()
        .w_full()
        .pt(10.0)
        .child(property(
            &ui::FILES,
            t("Folder"),
            select(s, "note-folder", folders, Some(&folder), move |s, value| {
                let next = value.to_owned();
                update(s, id, |note| note.folder = next);
            })
            .label(t("Folder"))
            .build(k, layer),
            k,
        ))
        .child(property(
            &ui::ENTER,
            t("Inside"),
            select(
                s,
                "note-parent",
                parents,
                Some(parent.as_deref().unwrap_or("")),
                move |s, value| tools::set_parent(s, id, value.parse().ok()),
            )
            .label(t("Inside"))
            .build(k, layer),
            k,
        ))
        .child(property(
            &ui::PROJECTS,
            "Project",
            select(
                s,
                "note-project",
                projects,
                Some(project.as_deref().unwrap_or("")),
                move |s, value| {
                    let next = value.parse().ok();
                    s.store
                        .write(|connection| vestra_core::set_note_project(connection, id, next));
                },
            )
            .label(t("Project"))
            .build(k, layer),
            k,
        ))
        .child(property(&ui::HASH, "Tag", tools::tags(s, note, k), k))
        .child(property(
            &ui::HISTORY,
            t("Modified"),
            text(ago(note.updated_at))
                .font(face(13.0, 400.0))
                .color(c.text_muted),
            k,
        ));
    let mut body = col().w_full();
    let mut number = 0;
    let all = lines(s);
    let references = tools::note_references(&s.note_body.text);
    let mut offset = 0;
    for (index, line) in all.iter().enumerate() {
        number = if kind(line).0 == Kind::Number {
            number + 1
        } else {
            0
        };
        let reference = references
            .binary_search_by_key(&offset, |r| r.range.start)
            .ok()
            .map(|i| &references[i]);
        body = body.child(block(s, index, line, number, reference, k));
        offset += line.len() + 1;
    }
    let end = all.len();
    body = body.child(
        // A scroll column gives its children their natural height, so grow means nothing
        // here: the filler spans the window itself for the click-anywhere-below feel.
        el().w_full()
            .min_h((window_h - 120.0).max(60.0))
            .key("block-new")
            .on_press(move |s: &mut App| {
                let mut all = lines(s);
                if all.last().is_some_and(|last| !last.is_empty()) || all.is_empty() {
                    all.push(String::new());
                    set_body(s, &all);
                }
                edit_block(s, lines(s).len().max(1) - 1);
            })
            .child(if s.note_body.text.is_empty() && s.nv.block.is_none() {
                text(t("Type / for blocks"))
                    .font(face(14.0, 400.0).lh(24.0))
                    .color(c.text_faint)
            } else {
                el().key(format!("block-end-{end}"))
            }),
    );
    let margin = if compact || s.nv.meeting.is_some() {
        24.0
    } else {
        68.0
    };
    let (_, tone) = ui::folder_mark(&note.folder);
    let band = row()
        .w_full()
        .h(96.0)
        .px(margin)
        .fill(ui::sunk(k))
        .border_sides([0.0, 0.0, 1.0, 0.0], c.border_muted)
        .child(rune::spacer())
        .child(crate::illus::iso(crate::illus::Shape::Sheets, tone, 96.0));
    col()
        .key("notes-main")
        .grow(1.0)
        .w(0.0)
        .h_full()
        .fill(paper(k))
        .scroll(rune::ScrollSpec::default())
        .child(band)
        .child(
            row()
                .w_full()
                .px(margin)
                .mt(-24.0)
                .items_end()
                .gap(8.)
                .pb(14.0)
                .child(
                    el().padding(3.0)
                        .radius(14.0)
                        .fill(paper(k))
                        .child(page_tile(note, 46.0).radius(11.0)),
                )
                .child(rune::spacer()),
        )
        .child(
            col()
                .w_full()
                .px(margin)
                .pb(34.0)
                .child(title)
                .child(props)
                .child(
                    el().w_full()
                        .pt(8.0)
                        .pb(12.0)
                        .child(el().w_full().h(1.0).fill(c.border_muted)),
                )
                .child(body),
        )
}

/// What a page is written on: white by day, the window's own black by night.
fn paper(k: &Kit) -> Color {
    if ui::theme().light {
        k.c.layer_01
    } else {
        k.c.page
    }
}

fn rail(s: &App, note: &Note, k: &Kit) -> El {
    let c = &k.c;
    let note_text = |words: String| {
        text(words)
            .font(face(12.0, 400.0).lh(16.0))
            .color(c.text_faint)
            .w_full()
            .wrap()
    };
    let title = if note.title.trim().is_empty() {
        t("Untitled").to_owned()
    } else {
        s.note_title.text.trim().to_owned()
    };
    let mut side = col()
        .w(236.0)
        .h_full()
        .px(14.0)
        .py(16.0)
        .fill(ui::side())
        .border_sides([0.0, 0.0, 0.0, 1.0], c.border_muted)
        .scroll(rune::ScrollSpec::default())
        .child(el().pb(8.0).child(ui::eyebrow(t("Contents"), k)))
        .child(
            row()
                .w_full()
                .min_h(28.0)
                .px(10.0)
                .center_y()
                .radius(8.0)
                .fill(c.hover)
                .child(
                    text(title)
                        .font(face(13.0, 400.0))
                        .color(c.text_base)
                        .truncate(),
                ),
        );
    let all = lines(s);
    let (mut todos, mut done) = (0, 0);
    for (index, line) in all.iter().enumerate() {
        let (found, marker) = kind(line);
        let indent = match found {
            Kind::H1 => 20.0,
            Kind::H2 => 32.0,
            Kind::H3 => 44.0,
            Kind::Todo(checked) => {
                todos += 1;
                done += usize::from(checked);
                continue;
            }
            _ => continue,
        };
        side = side.child(
            row()
                .w_full()
                .min_h(28.0)
                .pl(indent)
                .pr(10.0)
                .center_y()
                .radius(8.0)
                .hover_fill(c.hover)
                .key(format!("toc-{index}"))
                .on_press_tx(move |s: &mut App, tx: &mut rune::Tx| {
                    edit_block(s, index);
                    // A far-away heading is no use highlighted offscreen — bring it in.
                    tx.scroll_into_view(format!("block-{index}"));
                })
                .child(
                    text(line[marker..].to_owned())
                        .font(face(13.0, 400.0))
                        .color(c.text_muted)
                        .truncate(),
                ),
        );
    }
    let linking = linking(s, note);
    side = side.child(
        el().pt(18.0)
            .pb(8.0)
            .child(ui::eyebrow(&format!("Backlink · {}", linking.len()), k)),
    );
    if linking.is_empty() {
        side = side.child(note_text(t("No pages link here yet.").to_owned()));
    }
    for other in linking {
        let id = other.id;
        side = side.child(
            row()
                .w_full()
                .min_h(30.0)
                .px(4.0)
                .gap(10.0)
                .center_y()
                .radius(8.0)
                .hover_fill(c.hover)
                .key(format!("backlink-{id}"))
                .on_press(move |s: &mut App| open_note(s, id))
                .child(page_tile(other, 20.0))
                .child(
                    text(other.title.clone())
                        .font(face(13.0, 400.0))
                        .color(c.text_base)
                        .truncate(),
                ),
        );
    }
    side = tools::rail_sections(s, note, side, k);
    if todos > 0 {
        let percent = done * 100 / todos;
        side = side
            .child(el().pt(18.0).pb(8.0).child(ui::eyebrow(
                &format!("{} · {todos}", t("To-dos on this page")),
                k,
            )))
            .child(
                row()
                    .w_full()
                    .pb(6.0)
                    .center_y()
                    .child(
                        text(format!("{done} {} {todos} {}", t("of"), t("done")))
                            .font(face(13.0, 400.0))
                            .color(c.text_muted),
                    )
                    .child(el().grow(1.0))
                    .child(
                        text(format!("{percent}%"))
                            .font(face(13.0, 500.0))
                            .color(c.success.fg),
                    ),
            )
            .child(ui::bar(done, todos, k));
    }
    side.child(el().grow(1.0).min_h(12.0)).child(note_text(
        t("Click a block to edit it. Enter adds a block; changes save automatically.").to_owned(),
    ))
}

fn compact_document(s: &App, width: f32) -> bool {
    width < if s.slim { 920. } else { 1104. }
}

/// Rune delivers a paste without a focused input to the window root.
pub fn paste_note(s: &mut App, content: &rune::ClipboardContent, width: f32) {
    if s.page != Page::Notes
        || s.nv.source.is_some()
        || s.nv.extract.is_some()
        || s.nv.meeting.as_ref().is_some_and(|draft| {
            draft.editing.is_some() || compact_document(s, width)
        })
        || s.note.and_then(|id| s.store.note(id)).is_none()
        || s.sheet.open
        || s.palette.open
        || s.open.is_some()
    {
        return;
    }
    s.nv.block = None;
    if !paste_content(s, content) && !content.text().is_empty() {
        paste_lines(s, content.text());
    }
}

pub fn notes(s: &App, k: &Kit, layer: &mut Vec<El>, window: (f32, f32)) -> El {
    let (width, window_h) = window;
    let Some(note) = s.note.and_then(|id| s.store.note(id)) else {
        return list(s, k, width);
    };
    if let Some(search) = &s.nv.source {
        return super::notes_source::editor(s, search, window_h, k);
    }
    let review = super::meeting::panel(s, k);
    let compact = compact_document(s, width);
    if compact && let Some(panel) = review {
        return panel.w_full();
    }
    let mut page = row()
        .key(format!("note-doc-{}", note.id))
        .w_full()
        .h_full()
        .child(document(s, note, k, layer, window_h, compact));
    if let Some(panel) = review.or_else(|| super::checklist::panel(s, k, layer)) {
        page = page.child(panel);
    } else if !s.nv.rail_hidden {
        page = page.child(rail(s, note, k).key("note-details"));
    }
    if let Some(open) = &s.nv.zoom {
        zoom(s, open, k, layer);
    }
    page
}

fn zoom(s: &App, open: &super::notes_images::Zoom, k: &Kit, layer: &mut Vec<El>) {
    let id = open.id;
    let mut body = col().w_full().center().child(
        text(t("This picture is no longer in Files.").to_owned())
            .font(face(13.0, 400.0))
            .color(k.c.text_muted),
    );
    // The page's smaller picture stands in while the full one decodes.
    let shown = open.full().or_else(|| s.nv.tools.pictures.get(id));
    if let Some(image) = shown {
        body = col().w_full().center().child(
            el().key(format!("zoom-picture-{id}"))
                .w_full()
                .pixels(image.pixels()),
        );
    }
    let action = |glyph: &'static Icon, label: &str, k: &Kit| {
        btn(Some(glyph), label, Look::Outline, true, k)
    };
    let mut actions = row().w_full().pt(10.0).gap(8.0).center_y();
    // Copying a picture that is still decoding would leave the clipboard as it was.
    if open.full().is_some() {
        actions = actions.child(
            action(&ui::COPY, t("Copy image"), k).on_press_tx(move |s: &mut App, tx: &mut Tx| {
                if let Some(image) = s.nv.zoom.as_ref().and_then(|zoom| zoom.full()) {
                    tx.copy_image(image);
                }
            }),
        );
    }
    actions = actions.child(el().grow(1.0)).child(
        action(&ui::TRASH, t("Delete image"), k).on_press(move |s: &mut App| {
            super::notes_images::remove(s, id);
            s.nv.zoom = None;
        }),
    );
    Dialog::new("note-zoom", t("Picture"))
        .open(true)
        .width(900.0)
        .fit()
        .on_close(|s: &mut App| s.nv.zoom = None)
        .child(col().w_full().child(body).child(actions))
        .build(k, layer);
}

fn top_button(glyph: &'static Icon, label: &str, primary: bool, k: &Kit) -> El {
    let look = if primary { Look::Primary } else { Look::Outline };
    btn(Some(glyph), label, look, true, k)
}

fn tool(glyph: &'static Icon, label: &str, k: &Kit) -> El {
    el().size(26.0, 26.0)
        .center()
        .radius(7.0)
        .hover_fill(k.c.hover)
        .role("button")
        .label(label.to_owned())
        .focusable(true)
        .press_on_return()
        .child(icon(glyph, 14.0).color(k.c.text_muted))
}

/// What Notes adds to the top bar: the list's buttons, or the open page's tools.
pub fn notes_actions(s: &App, k: &Kit, layer: &mut Vec<El>, available: f32) -> El {
    if s.page != Page::Notes {
        return el();
    }
    let new_page = top_button(&ui::PLUS, t("New page"), true, k)
        .key("notes-new")
        .on_press(|s: &mut App| {
            super::new_note(s, "Untitled", "", "", "");
            s.nv.block = None;
            s.nv.titling = true;
            s.note_title.focused = true;
        });
    let Some(id) = s.note.filter(|id| s.store.note(*id).is_some()) else {
        return row()
            .gap(8.0)
            .center_y()
            .child(
                top_button(&ui::UPLOAD_CLOUD, t("Import"), false, k)
                    .key("notes-import")
                    .on_press_tx(|_: &mut App, tx: &mut Tx| {
                        super::settings_backup::pick(
                            tx,
                            "Markdown",
                            &["md", "markdown", "txt"],
                            super::settings_backup::import_pages,
                        )
                    }),
            )
            .child(
                top_button(&ui::TEMPLATES, t("From template"), false, k)
                    .key("notes-template")
                    .on_press(|s: &mut App| s.page = Page::Templates),
            )
            .child(new_page);
    };
    let actions = row()
        .gap(6.0)
        .center_y()
        .children((available >= 845. || s.note_dirty.is_some()).then(|| {
            text(if s.note_dirty.is_some() {
                t("Saving…")
            } else {
                t("Saved automatically")
            })
            .font(face(12.0, 400.0))
            .color(k.c.text_faint)
            .key("note-autosave")
        }))
        .child(
            tool(&ui::LIST, t("All notes"), k)
                .key("note-back")
                .on_press(|s: &mut App| {
                    flush_note(s);
                    if s.note_dirty.is_none() {
                        discard_untouched_note(s);
                        close_note(s);
                    }
                }),
        );
    if s.nv.source.is_some() {
        return actions.child(new_page);
    }
    let favorite = s.store.note(id).is_some_and(|note| note.favorite);
    let font_menu = super::menu::menu(
        s,
        k,
        layer,
        el().h(26.0)
            .px(8.0)
            .center()
            .radius(7.0)
            .border(1.0, k.c.border_base)
            .hover_fill(k.c.hover)
            .key("note-font")
            .role("button")
            .label(t("Font for notes"))
            .focusable(true)
            .child(
                text(t(s.nv.font.name()).to_owned())
                    .font(face(12.0, 500.0))
                    .color(k.c.text_muted),
            ),
        super::menu::Menu {
            key: "note-font-menu",
            label: t("Font for notes"),
            choices: Font::ALL
                .iter()
                .map(|font| (t(font.name()).to_owned(), *font == s.nv.font))
                .collect(),
            pick: |s, at| {
                s.nv.font = Font::ALL[at];
                let saved = match s.nv.font {
                    Font::Plain => "default",
                    Font::Serif => "serif",
                    Font::Mono => "mono",
                };
                s.store.write(|connection| {
                    vestra_core::write_setting(connection, Font::SETTING, saved)
                });
            },
        },
    );
    actions
        .child(if s.nv.extract.is_some()
            || s.note_body.text.lines().any(|line| matches!(kind(line.trim_start()).0, Kind::Todo(false)))
        {
            btn(
                Some(&ui::LIST_CHECKS),
                t("Checklist tasks"),
                Look::Outline,
                true,
                k,
            )
                .key("note-extract")
                .on_press(move |s: &mut App| {
                    if s.nv.extract.is_some() {
                        s.nv.extract = None;
                    } else {
                        super::checklist::open(s, id)
                    }
                })
        } else {
            tool(&ui::LIST_CHECKS, t("Turn into task"), k)
                .key("note-to-task")
                .on_press(move |s: &mut App| tools::to_task(s, id))
        })
        .child(font_menu)
        .child(
            tool(&ui::PANEL, t("Toggle page details"), k)
                .key("note-rail")
                .on_press(|s: &mut App| s.nv.rail_hidden = !s.nv.rail_hidden),
        )
        .child(
            el().child(icon(&ui::STAR, 14.0).color(if favorite {
                ui::rgb("#edbe5a")
            } else {
                k.c.text_faint
            }))
            .size(26.0, 26.0)
            .center()
            .radius(7.0)
            .hover_fill(k.c.hover)
            .key("note-favorite")
            .role("button")
            .label(t("Favorite"))
            .focusable(true)
            .press_on_return()
            .on_press(move |s: &mut App| tools::toggle_favorite(s, id)),
        )
        .child(
            tool(&ui::ARCHIVE, t("Archive"), k)
                .key("archive-note")
                .on_press(move |s: &mut App| {
                    flush_note(s);
                    if s.store
                        .write(|connection| vestra_core::archive_note(connection, id))
                        .is_some()
                    {
                        close_note(s);
                    }
                }),
        )
        .child(
            tool(&ui::TRASH, t("Move to trash"), k)
                .key("trash-note")
                .on_press(move |s: &mut App| {
                    flush_note(s);
                    if s.store
                        .write(|connection| vestra_core::delete_note(connection, id))
                        .is_some()
                    {
                        close_note(s);
                    }
                }),
        )
}

#[cfg(test)]
mod tests {
    use super::{Kind, kind, next_prefix, split_paste};

    #[test]
    fn a_multiline_paste_splits_into_blocks_around_the_caret() {
        let (made, target, caret) = split_paste("", "beforeafter", 6, 6, "one\ntwo\nthree");
        assert_eq!(made, vec!["beforeone", "two", "threeafter"]);
        assert_eq!(target, 2);
        assert_eq!(caret, 5);
    }

    #[test]
    fn a_single_line_paste_merges_into_one_block() {
        // The DBeaver force-close: one pasted line sliced parts[1..0] and panicked.
        let (made, target, caret) = split_paste("", "beforeafter", 6, 6, "SELECT * FROM t");
        assert_eq!(made, vec!["beforeSELECT * FROM tafter"]);
        assert_eq!(target, 0);
        assert_eq!(caret, 21);
    }

    #[test]
    fn pasted_sql_has_one_editor_for_the_entire_query() {
        let query = "SELECT t.id,\n  t.name,\n  t.amount\nFROM transactions t\nWHERE t.id = 42;";
        let stored = super::sql_block(query);
        let (blocks, target, caret) = split_paste("", "", 0, 0, &stored);
        assert_eq!(blocks, [stored]);
        assert_eq!((target, caret), (0, query.len()));
        let (blocks, target, caret) =
            split_paste("", "BeforeAfter", 6, 6, &super::sql_block(query));
        assert_eq!(
            blocks,
            [
                "Before".to_owned(),
                super::sql_block(query),
                "After".to_owned()
            ]
        );
        assert_eq!((target, caret), (1, query.len()));
    }

    #[test]
    fn pasting_a_query_into_sql_keeps_one_marker_and_a_visible_caret() {
        let (made, target, caret) = split_paste("```sql ", "", 0, 0, "```sql SELECT 1");
        assert_eq!(made, vec!["```sql SELECT 1"]);
        assert_eq!(target, 0);
        assert_eq!(caret, 8);
        let (_, _, caret) = split_paste("", "", 0, 0, "```sql SELECT 1\n```sql FROM t");
        assert_eq!(caret, "SELECT 1\nFROM t".len());
    }

    #[test]
    fn enter_leaves_sql_and_legacy_duplicate_markers_stay_out_of_the_editor() {
        for prefix in ["```sql ", "```SQL ", "```sql ```sql "] {
            assert_eq!(next_prefix(prefix), "");
            assert_eq!(
                kind(&format!("{prefix}SELECT 1")),
                (Kind::Code, prefix.len())
            );
        }
        assert_eq!(next_prefix("```rust "), "```rust ");
    }

    #[test]
    fn a_multiline_paste_into_an_empty_block_stays_in_place() {
        let (made, target, caret) = split_paste("", "", 0, 0, "first\nsecond");
        assert_eq!(made, vec!["first", "second"]);
        assert_eq!(target, 1);
        assert_eq!(caret, 6);
    }

    #[test]
    fn a_paste_over_a_selection_replaces_it() {
        let (made, _, _) = split_paste("", "abcdef", 1, 4, "X\nY");
        assert_eq!(made, vec!["aX", "Yef"]);
    }

    #[test]
    fn windows_line_endings_split_the_same_way() {
        let (made, _, _) = split_paste("", "", 0, 0, "one\r\ntwo");
        assert_eq!(made, vec!["one", "two"]);
    }

    #[test]
    fn lines_split_into_marker_and_text() {
        assert_eq!(kind("## Plan"), (Kind::H2, 3));
        assert_eq!(kind("- [x] done"), (Kind::Todo(true), 6));
        assert_eq!(kind("- item"), (Kind::Bullet, 2));
        assert_eq!(kind("12. item"), (Kind::Number, 4));
        assert_eq!(kind("12.5 apples"), (Kind::Text, 0));
        assert_eq!(kind("| a | b |"), (Kind::Table, 0));
        assert_eq!(kind("---"), (Kind::Divider, 0));
    }

    #[test]
    fn enter_continues_a_list() {
        assert_eq!(next_prefix("- [x] "), "- [ ] ");
        assert_eq!(next_prefix("9. "), "10. ");
        assert_eq!(next_prefix("# "), "");
    }
}
