//! The Notes list and the page view, drawn after the React client.

use chrono::Local;
use rune::{Color, El, Icon, TextEdit, TextStyle, Tx, col, el, icon, row, text};
use rune_kit::{Dialog, Kit, SelectOption, TextInput};
use vestra_core::Note;

use super::notes::{
    ARCHIVE_FOLDER, close_note, discard_untouched_note, edited, flush_note, leave_note, open_note,
};
use super::notes_code::{looks_like_sql, sql_block};
use super::notes_live as live;
use super::notes_text as doc;
use super::notes_tools as tools;
use super::parts::{Look, btn};
use crate::i18n::t;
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
    pub const ALL: [Self; 3] = [Self::Plain, Self::Serif, Self::Mono];

    pub fn saved(s: &App) -> Self {
        match s.store.setting(Self::SETTING).as_deref() {
            Some("serif") => Self::Serif,
            Some("mono") => Self::Mono,
            _ => Self::Plain,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Plain => "Default font",
            _ => self.short(),
        }
    }

    pub fn short(self) -> &'static str {
        match self {
            Self::Plain => "Default",
            Self::Serif => "Serif",
            Self::Mono => "Mono",
        }
    }

    /// Uses this typeface for every page from now on.
    pub fn keep(self, s: &mut App) {
        s.nv.font = self;
        let saved = match self {
            Self::Plain => "default",
            Self::Serif => "serif",
            Self::Mono => "mono",
        };
        s.store
            .write(|connection| vestra_core::write_setting(connection, Self::SETTING, saved));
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
    pub(super) read: super::notes::Read,
    pub query: TextEdit,
    pub folder: Option<&'static str>,
    pub live: super::notes_live::Live,
    /// The table cell being typed in: the note's line it is on, its column, and its text.
    pub block: Option<usize>,
    pub cell: Option<usize>,
    pub(super) widths: super::notes_table::Widths,
    pub(super) calc: Option<super::notes_table::CalcPanel>,
    pub(super) calc_receipts: Vec<super::notes_table::CalcReceipt>,
    pub(super) calc_receipt_open: Option<String>,
    export_status: Option<String>,
    pub line: TextEdit,
    pub font: Font,
    pub titling: bool,
    pub rail_hidden: bool,
    pub tools: super::notes_tools::Tools,
    /// The picture file being previewed large, when one is.
    pub zoom: Option<super::notes_images::Zoom>,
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
        _ => String::new(),
    }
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

/// The note's lines, tables and pictures as they are written.
pub(super) fn lines(s: &App) -> Vec<String> {
    s.note_body.text.split('\n').map(str::to_owned).collect()
}

/// Writes the lines back as one step to undo, with the caret where it was.
pub(super) fn set_body(s: &mut App, lines: &[String]) {
    doc::rewrite(&mut s.note_body, &lines.join("\n"));
    edited(s);
}

/// Everything the clipboard can offer a note, richest first: HTML keeps paragraphs, tables
/// and pictures; a copied picture carries its own pixels; picture files paste as pictures.
/// False leaves a plain line to the field.
pub(super) fn paste_content(s: &mut App, content: &rune::ClipboardContent) -> bool {
    let done = paste_rich(s, content);
    if done {
        s.nv.live.close();
        edited(s);
    }
    done
}

fn paste_rich(s: &mut App, content: &rune::ClipboardContent) -> bool {
    let body = &mut s.note_body;
    let all = doc::parts(&body.text);
    let part = &all[doc::at(&all, body.focus)];
    let text = content.text();
    if part.what.is_code() {
        // Code takes the words as they are.
        if text.is_empty() {
            return false;
        }
        doc::paste(body, text);
        return true;
    }
    if !text.is_empty() && content.image().is_none() && content.files().is_empty() {
        let blank =
            part.words().is_empty() || body.range() == (part.words().start, part.words().end);
        let text = text.replace("\r\n", "\n").replace('\r', "\n");
        if (blank || text.contains('\n')) && looks_like_sql(&text) {
            doc::paste(body, &sql_block(&text));
            return true;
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
    if text.is_empty() {
        return false;
    }
    if let Some(table) = super::notes_paste::tab_table(text) {
        doc::paste(&mut s.note_body, &table.join("\n"));
        return true;
    }
    doc::paste(&mut s.note_body, text);
    super::notes_images::load(s);
    true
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
    doc::paste(&mut s.note_body, &made.join("\n"));
    super::notes_images::load(s);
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
    let mut about = row()
        .gap(8.0)
        .center_y()
        .child(ui::pill(folder_name(note), None, k));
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
        .child(
            about.child(
                text(format!("{} {}", t("Edited"), ago(note.updated_at)))
                    .font(face(12.0, 400.0))
                    .color(c.text_faint),
            ),
        );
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
                    text(format!("{done} {} {todos} {}", t("of"), t("to-dos done")))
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
            if notes.len() == 1 {
                t("page")
            } else {
                t("pages")
            }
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
    let looked =
        s.nv.peek
            .and_then(|id| notes.iter().find(|note| note.id == id))
            .or(notes.first());
    if wide && let Some(note) = looked {
        page = page.child(peek(s, note, k));
    }
    page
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

/// A property's menu behind the mark of what is picked, its words in line with the other values.
fn picked(mark: Option<El>, menu: El) -> El {
    let reach = if mark.is_some() { -2.0 } else { -8.0 };
    row().center_y().children(mark).child(menu.ml(reach))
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
            .on_submit(|s: &mut App, tx: &mut Tx| {
                // Enter goes on to the text.
                s.nv.titling = false;
                s.note_body.set_caret(0);
                doc::settle(&mut s.note_body);
                tx.focus(live::FIELD, false);
            })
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
    let (glyph, tone) = ui::folder_mark(&note.folder);
    let project_mark = note
        .project_id
        .and_then(|id| s.store.projects.iter().find(|project| project.id == id))
        .map(|project| ui::project_tile(project, 18.0));
    let props = col()
        .w_full()
        .pt(10.0)
        .child(property(
            &ui::FILES,
            t("Folder"),
            picked(
                Some(ui::tile(glyph, tone, 18.0)),
                select(s, "note-folder", folders, Some(&folder), move |s, value| {
                    let next = value.to_owned();
                    update(s, id, |note| note.folder = next);
                })
                .label(t("Folder"))
                .build(k, layer),
            ),
            k,
        ))
        .child(property(
            &ui::ENTER,
            t("Inside"),
            picked(
                None,
                select(
                    s,
                    "note-parent",
                    parents,
                    Some(parent.as_deref().unwrap_or("")),
                    move |s, value| tools::set_parent(s, id, value.parse().ok()),
                )
                .label(t("Inside"))
                .build(k, layer),
            ),
            k,
        ))
        .child(property(
            &ui::PROJECTS,
            "Project",
            picked(
                project_mark,
                select(
                    s,
                    "note-project",
                    projects,
                    Some(project.as_deref().unwrap_or("")),
                    move |s, value| {
                        let next = value.parse().ok();
                        s.store.write(|connection| {
                            vestra_core::set_note_project(connection, id, next)
                        });
                    },
                )
                .label(t("Project"))
                .build(k, layer),
            ),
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
    let body = live::body(s, k, window_h);
    // The window's own height below the text takes a click anywhere under it.
    let below = el()
        .w_full()
        .min_h((window_h - 120.0).max(60.0))
        .key("note-below")
        .cursor(rune::Cursor::Text)
        .on_press_tx(live::below);
    let margin = if compact || s.nv.meeting.is_some() {
        24.0
    } else {
        68.0
    };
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
                .child(body)
                .child(below),
        )
}

/// What a page is written on: white by day, the window's own black by night.
pub(super) fn paper(k: &Kit) -> Color {
    if ui::theme().light {
        k.c.layer_01
    } else {
        k.c.page
    }
}

/// The Contents control belongs to the panel, not the window toolbar. Keep the
/// same button at the right edge when the panel is collapsed.
fn details_toggle(hidden: bool, k: &Kit) -> El {
    let (glyph, label) = if hidden {
        (&ui::PANEL_RIGHT_OPEN, t("Show page details"))
    } else {
        (&ui::PANEL_RIGHT_CLOSE, t("Hide page details"))
    };
    tool(glyph, label, k)
        .key("note-rail")
        .on_press(|s: &mut App| s.nv.rail_hidden = !s.nv.rail_hidden)
}

fn details_frame(width: f32, k: &Kit) -> El {
    col()
        .w(width)
        .h_full()
        .fill(ui::side())
        .border_sides([0.0, 0.0, 0.0, 1.0], k.c.border_muted)
}

fn details_header(hidden: bool, k: &Kit) -> El {
    row()
        .w_full()
        .h(42.0)
        .pl(if hidden { 8.0 } else { 14.0 })
        .pr(8.0)
        .center_y()
        .children((!hidden).then(|| ui::eyebrow(t("Contents"), k)))
        .child(rune::spacer())
        .child(details_toggle(hidden, k))
}

fn collapsed_details(k: &Kit) -> El {
    details_frame(44.0, k)
        .key("note-details-collapsed")
        .child(details_header(true, k))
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
    // Scroll only the outline, keeping its header and collapse control visible.
    let mut side = col()
        .key("note-contents-scroll")
        .w_full()
        .h(0.0)
        .grow(1.0)
        .min_h(0.0)
        .px(14.0)
        .pb(16.0)
        .scroll(rune::ScrollSpec::default())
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
    let all = doc::parts(&s.note_body.text);
    let (mut todos, mut done) = (0, 0);
    for (index, part) in all.iter().enumerate() {
        let level = match part.what {
            doc::What::Head(level) => level,
            doc::What::Todo(checked) => {
                todos += 1;
                done += usize::from(checked);
                continue;
            }
            _ => continue,
        };
        let words = &s.note_body.text[part.words()];
        side = side.child(
            row()
                .w_full()
                .min_h(28.0)
                .pl(8.0 + 12.0 * f32::from(level))
                .pr(10.0)
                .center_y()
                .radius(8.0)
                .hover_fill(c.hover)
                .key(format!("toc-{index}"))
                .on_press_tx(move |s: &mut App, tx: &mut rune::Tx| {
                    let all = doc::parts(&s.note_body.text);
                    if let Some(part) = all.get(index) {
                        s.note_body.set_caret(part.words().end);
                    }
                    tx.focus(live::FIELD, false);
                    // A far-away heading is no use highlighted offscreen, so bring it in.
                    tx.scroll_into_view(format!("block-{index}"));
                })
                .child(
                    text(super::notes_inline::plain(words))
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
    details_frame(236.0, k)
        .child(details_header(false, k))
        .child(side.child(el().grow(1.0).min_h(12.0)).child(note_text(
            t("Click anywhere and type. Press / for blocks and fonts.").to_owned(),
        )))
}

fn compact_document(s: &App, width: f32) -> bool {
    width < if s.slim { 920. } else { 1104. }
}

/// Rune delivers a paste without a focused input to the window root.
pub fn paste_note(s: &mut App, content: &rune::ClipboardContent, width: f32) {
    if s.page != Page::Notes
        || s.nv.extract.is_some()
        || s.nv.zoom.is_some()
        || s.nv
            .meeting
            .as_ref()
            .is_some_and(|draft| draft.editing.is_some() || compact_document(s, width))
        || s.note.and_then(|id| s.store.note(id)).is_none()
        || s.sheet.open
        || s.palette.open
        || s.open.is_some()
    {
        return;
    }
    paste_content(s, content);
}

/// What the runtime knows of the page's field this frame: the caret, and the selected lines.
pub struct Spots {
    pub caret: Option<[f32; 4]>,
    pub picked: Vec<[f32; 4]>,
}

impl Spots {
    pub fn read(s: &App, cx: &rune::Cx<App>) -> Self {
        let on = s.page == Page::Notes && s.note.is_some();
        Self {
            caret: on.then(|| cx.caret(live::FIELD)).flatten(),
            picked: if on {
                cx.field_selection_rects(live::FIELD)
            } else {
                Vec::new()
            },
        }
    }
}

pub fn notes(s: &App, k: &Kit, layer: &mut Vec<El>, window: (f32, f32), spots: &Spots) -> El {
    let (width, window_h) = window;
    let Some(note) = s.note.and_then(|id| s.store.note(id)) else {
        return list(s, k, width);
    };
    let review = super::meeting::panel(s, k);
    let compact = compact_document(s, width);
    if compact && let Some(panel) = review {
        return panel.w_full();
    }
    let mut page = row()
        .key(format!("note-doc-{}", note.id))
        .w_full()
        .h_full()
        .child(
            el().grow(1.0)
                .w(0.0)
                .h_full()
                .child(document(s, note, k, layer, window_h, compact))
                .children(
                    s.nv.source
                        .as_ref()
                        .map(|search| super::notes_source::find_bar(s, search, k)),
                ),
        );
    if s.open.is_none() && s.nv.zoom.is_none() && !s.palette.open && s.detail.is_none() {
        live::bar(s, &spots.picked, window, k, layer);
        tools::menus(s, spots.caret, window, k, layer);
    }
    if let Some(panel) = review.or_else(|| super::checklist::panel(s, k, layer)) {
        page = page.child(panel);
    } else if s.nv.rail_hidden {
        page = page.child(collapsed_details(k));
    } else {
        page = page.child(rail(s, note, k).key("note-details"));
    }
    if let Some(open) = &s.nv.zoom {
        zoom(s, open, k, layer, window);
    }
    live::flow_editor(s, k, layer, width);
    page
}

fn zoom(
    s: &App,
    open: &super::notes_images::Zoom,
    k: &Kit,
    layer: &mut Vec<El>,
    window: (f32, f32),
) {
    let id = open.id;
    // Keep the controls inside even a narrow Notes window. The dialog itself adds 16pt
    // margins. The canvas is clipped independently, so magnifying never enlarges the dialog.
    let panel_w = (window.0 - 32.0).clamp(1.0, 900.0);
    let pane = [(panel_w - 24.0).max(1.0), (window.1 - 192.0).clamp(64.0, 720.0)];
    let mut body = col().w_full().h(pane[1]).center().child(
        text(t("This picture is no longer in Files.").to_owned())
            .font(face(13.0, 400.0))
            .color(k.c.text_muted),
    );
    let mut zoom_tools = None;
    // The page's smaller picture stands in while the full one decodes.
    let full = open.full().filter(|image| image.intrinsic_size().is_some());
    let shown = full.or_else(|| s.nv.tools.pictures.get(id));
    if let Some((image, size)) = shown.and_then(|image| super::notes_images::view_size(image).map(|size| (image, size))) {
        const PAD: f32 = 8.0;
        let fit = ((pane[0] - PAD * 2.0).max(1.0) / size[0])
            .min((pane[1] - PAD * 2.0).max(1.0) / size[1]);
        let view = rune_kit::Canvas::new(
            |s: &mut App| &mut s.nv.zoom.as_mut().expect("open picture").view,
            size,
            el().key(format!("zoom-picture-{id}"))
                .pixels_fit(image.pixels(), rune::SurfaceFit::Fit),
        )
            .key("note-image-viewport")
            .label(t("Picture"))
            .padding(PAD)
            .min_scale(fit * 0.25)
            .max_scale(fit * 8.0)
            .grows(true)
            .build(&open.view, pane);
        body = col().w_full().h(pane[1]).child(view);
        // Report magnification relative to Fit, so it stays meaningful for any pixel dimensions.
        let level = format!("{}%", (open.view.scale() / open.view.geom().fit_scale() * 100.0).round());
        zoom_tools = Some(row().w_full().center_y().gap(6.0)
            .child(rune::spacer())
            .child(tool(&ui::MINUS, t("Zoom out"), k).key("note-image-zoom-out")
                .on_press_tx(|s: &mut App, tx: &mut Tx| {
                    if let Some(open) = &mut s.nv.zoom {
                        open.view.zoom_by(1.0 / rune_kit::zoom_pan::ZOOM_STEP, tx);
                    }
                }))
            .child(text(level).key("note-image-zoom-level")
                .font(face(12.0, 500.0)).color(k.c.text_muted).w(52.0).align(rune::Align::Center))
            .child(tool(&ui::PLUS, t("Zoom in"), k).key("note-image-zoom-in")
                .on_press_tx(|s: &mut App, tx: &mut Tx| {
                    if let Some(open) = &mut s.nv.zoom {
                        open.view.zoom_by(rune_kit::zoom_pan::ZOOM_STEP, tx);
                    }
                }))
            .child(tool(&ui::FIT, t("Fit to window"), k).key("note-image-fit")
                .on_press_tx(|s: &mut App, tx: &mut Tx| {
                    if let Some(open) = &mut s.nv.zoom { open.view.fit(tx); }
                }))
            .child(rune::spacer()));
    } else if shown.is_some() || open.loading() {
        // Decoding is asynchronous: leave the same space for the incoming picture.
        body = col().w_full().h(pane[1]).center().child(
            text(t("Loading preview…")).font(face(13.0, 400.0)).color(k.c.text_muted));
    }
    let action = |glyph: &'static Icon, label: &str, k: &Kit| {
        if panel_w < 400.0 { tool(glyph, label, k) }
        else { btn(Some(glyph), label, Look::Outline, true, k) }
    };
    let mut actions = row().w_full().gap(8.0).center_y();
    // Copy always uses the original decoded image, regardless of magnification or pan.
    if full.is_some() {
        actions = actions.child(action(&ui::COPY, t("Copy image"), k)
            .key("note-image-copy").on_press_tx(|s: &mut App, tx: &mut Tx| {
                if let Some(image) = s.nv.zoom.as_ref().and_then(|zoom| zoom.full()) {
                    tx.copy_image(image);
                }
            }));
    }
    actions = actions
        .child(el().grow(1.0))
        .child(action(&ui::TRASH, t("Delete image"), k).key("note-image-delete")
            .on_press(move |s: &mut App| {
                super::notes_tools::ask_delete(s, super::notes_tools::PendingDelete::Image(id));
            }));
    Dialog::new("note-zoom", t("Picture"))
        .open(true)
        .width(panel_w)
        .fit()
        .on_close(|s: &mut App| s.nv.zoom = None)
        .child(col().w_full().px(12.0).pb(10.0).gap(6.0)
            .child(body).children(zoom_tools).child(actions))
        .build(k, layer);
}

fn top_button(glyph: &'static Icon, label: &str, primary: bool, k: &Kit) -> El {
    let look = if primary {
        Look::Primary
    } else {
        Look::Outline
    };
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
/// Write the chosen snapshot, never a possibly stale database row or a changed note.
fn write_docx(mut path: std::path::PathBuf, bytes: &[u8]) -> std::io::Result<std::path::PathBuf> {
    use std::io::Write;
    if !path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("docx")) {
        path.as_mut_os_string().push(".docx");
    }
    let folder = path.parent().ok_or(std::io::ErrorKind::InvalidInput)?;
    let mut file = tempfile::NamedTempFile::new_in(folder)?;
    file.write_all(bytes)?;
    file.as_file().sync_all()?;
    file.persist_noclobber(&path).map_err(|error| error.error)?;
    Ok(path)
}

fn export_warning(body: &str) -> bool {
    ["![", "](vestra-file:", "](vestra-note:", "[[", "```mermaid"].iter().any(|mark| body.contains(mark))
}

fn export_docx(s: &mut App, tx: &mut Tx) {
    let title = s.note_title.text.clone();
    let body = s.note_body.text.clone();
    let warn = export_warning(&body);
    let bytes = match vestra_core::docx_bytes(&title, &body) {
        Ok(bytes) => bytes,
        Err(_) => {
            s.nv.export_status = Some(t("Could not prepare the Word document.").to_owned());
            return;
        }
    };
    let mut options = rune::FileDialogOptions::new().add_to_recent(false).filter("Word document", &["docx"]);
    options.file_name = Some(format!("{}.docx", vestra_core::file_name(&title)));
    tx.save_file(options, move |s: &mut App, picked, _| {
        let saved = match picked {
            Ok(Some(path)) => write_docx(path, &bytes),
            Ok(None) => return,
            Err(_) => Err(std::io::ErrorKind::Other.into()),
        };
        s.nv.export_status = Some(match saved {
            Ok(path) => {
                let mut status = t("Saved as {0}.").replace("{0}", &path.file_name().unwrap_or_default().to_string_lossy());
                if warn {
                    status.push_str("\n\n");
                    status.push_str(t("Images, attachments, internal links and diagrams are included as source or reference text, not embedded media."));
                }
                status
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => t("That name is already in use. Save with a different name.").to_owned(),
            Err(_) => t("Could not save here. Choose a writable folder with enough space.").to_owned(),
        });
    });
}

pub fn notes_actions(s: &App, k: &Kit, layer: &mut Vec<El>, available: f32) -> El {
    if s.page != Page::Notes {
        return el();
    }
    if let Some(status) = &s.nv.export_status {
        Dialog::new("note-export-result", t("Export to Word"))
            .open(true)
            .width(420.0)
            .fit()
            .on_close(|s: &mut App| s.nv.export_status = None)
            .child(col().w_full().gap(12.0)
                .child(text(status.clone()).font(face(13.0, 400.0)).color(k.c.text_base).wrap().w_full())
                .child(row().w_full().child(rune::spacer())
                    .child(btn(None, t("Close"), Look::Outline, false, k)
                        .key("note-export-close")
                        .on_press(|s: &mut App| s.nv.export_status = None))))
            .build(k, layer);
    }
    let new_page = top_button(&ui::PLUS, t("New page"), true, k)
        .key("notes-new")
        .on_press(|s: &mut App| {
            if super::new_note(s, "Untitled", "", "", "") {
                s.nv.block = None;
                s.nv.titling = true;
                s.note_title.focused = true;
            }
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
            let failed = s.note_dirty.is_some() && s.store.error.is_some();
            text(if failed {
                t("Not saved. Trying again")
            } else if s.note_dirty.is_some() {
                t("Saving…")
            } else {
                t("Saved automatically")
            })
            .font(face(12.0, if failed { 500.0 } else { 400.0 }))
            .color(if failed { k.c.danger.fg } else { k.c.text_faint })
            .key("note-autosave")
        }))
        .child(
            tool(&ui::LIST, t("All notes"), k)
                .key("note-back")
                .on_press(|s: &mut App| {
                    if leave_note(s) {
                        discard_untouched_note(s);
                        close_note(s);
                    }
                }),
        );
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
                Font::ALL[at].keep(s);
            },
        },
    );
    actions
        .child(
            if s.nv.extract.is_some()
                || s.note_body
                    .text
                    .lines()
                    .any(|line| matches!(kind(line.trim_start()).0, Kind::Todo(false)))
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
            },
        )
        .child(font_menu)
        .child(
            if available >= 845.0 {
                top_button(&ui::DOWNLOAD, t("Word (.docx)"), false, k)
            } else {
                tool(&ui::DOWNLOAD, t("Export to Word"), k)
            }.key("note-export-word")
                .preserve_focus_on_press(true)
                .on_press_tx(export_docx)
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
                    if leave_note(s)
                        && s.store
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
                .on_press(move |s: &mut App| tools::ask_delete_note(s, id)),
        )
}

#[cfg(test)]
mod tests {
    use super::{Kind, kind, next_prefix};

    #[test]
    fn a_code_marker_is_known_in_any_case_and_doubled() {
        for prefix in ["```sql ", "```SQL ", "```sql ```sql "] {
            assert_eq!(
                kind(&format!("{prefix}SELECT 1")),
                (Kind::Code, prefix.len())
            );
        }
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
