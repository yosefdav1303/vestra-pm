//! The + of the composer. It opens on a search over the user's files, notes, tasks and projects:
//! type, Enter, and the thing hangs on the message. "@" in the message opens the same search.
//! Files of the computer, a copied picture, a design and the skills stand under it.

use rune::{El, Icon, Key, KeyEvent, TextEdit, Tx, col, el, icon, row, text};
use rune_kit::{Kit, Popover, TextInput};
use rune_kit::Placement;

use super::assistant_attach::{self as attach, Doc};
use super::assistant_view::{ask_latest, tool};
use super::parts::face;
use crate::i18n::t;
use crate::{App, ui};

/// Rows of the search, and how much of them shows before anything is typed.
const FOUND: usize = 8;
const RECENT: usize = 5;
const INPUT: &str = "chat-plus-find";

pub(super) struct Plus {
    find: TextEdit,
    at: usize,
    /// It was opened with "@", which goes back into the message when nothing is picked.
    typed: bool,
}

impl Default for Plus {
    fn default() -> Self {
        Plus { find: TextEdit::new(""), at: 0, typed: false }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Pick {
    File(i64),
    Note(i64),
    Task(i64),
    Project(i64),
    Computer,
    Paste,
    Design,
    Skills,
    Browser,
}

struct Row {
    pick: Pick,
    glyph: &'static Icon,
    name: String,
    kind: &'static str,
}

/// What the search finds, the best name first. A bot that only works in one project finds the
/// things of that project only.
fn found(s: &App) -> Vec<Row> {
    let find = s.bot_ui.plus.find.text.trim().to_lowercase();
    let limit = super::bot_view::scope(s);
    let ours = |project: Option<i64>| limit.is_none() || project == limit;
    // The lower the number, the higher the row. None for a name without the words.
    let fit = |name: &str| {
        let name = name.to_lowercase();
        if name.starts_with(&find) {
            return Some(0);
        }
        let inside = name.split(|c: char| !c.is_alphanumeric()).any(|word| !find.is_empty() && word.starts_with(&find));
        let all = find.split_whitespace().all(|word| name.contains(word));
        if inside { Some(1) } else { all.then_some(2) }
    };
    let mut rows: Vec<(u8, i64, Row)> = Vec::new();
    let mut add = |name: &str, at: i64, pick: Pick, glyph: &'static Icon, kind: &'static str| {
        if let Some(rank) = fit(name) {
            rows.push((rank, -at, Row { pick, glyph, name: name.to_owned(), kind }));
        }
    };
    for file in s.store.files.iter().filter(|file| ours(file.project_id)) {
        add(&file.name, file.updated_at, Pick::File(file.id), &ui::FILES, "File");
    }
    let kept = |note: &&vestra_core::Note| note.deleted_at.is_none() && note.folder != super::ARCHIVE_FOLDER;
    for note in s.store.notes.iter().filter(kept).filter(|note| ours(note.project_id)) {
        add(&note.title, note.updated_at, Pick::Note(note.id), &ui::NOTES, "Note");
    }
    for task in s.store.tasks.iter().filter(|task| task.deleted_at.is_none() && ours(task.project_id)) {
        add(&task.title, task.updated_at, Pick::Task(task.id), &ui::TASKS, "Task");
    }
    if !find.is_empty() && limit.is_none() {
        for project in s.store.projects.iter().filter(|project| project.status != "archived") {
            add(&project.name, 0, Pick::Project(project.id), &ui::PROJECTS, "Project");
        }
    }
    rows.sort_by_key(|(rank, at, _)| (*rank, *at));
    rows.truncate(if find.is_empty() { RECENT } else { FOUND });
    rows.into_iter().map(|(_, _, row)| row).collect()
}

fn actions() -> Vec<Row> {
    [
        (Pick::Computer, &ui::PAPERCLIP, "From computer"),
        (Pick::Paste, &ui::IMAGE, "Paste image"),
        (Pick::Design, &ui::CANVAS, "Design on Canvas"),
        (Pick::Skills, &ui::BOOK, "Skills and guides"),
        (Pick::Browser, &ui::MARK_GLOBE, "Browser"),
    ]
    .into_iter()
    .map(|(pick, glyph, name)| Row { pick, glyph, name: t(name).to_owned(), kind: "" })
    .collect()
}

fn open(s: &mut App, typed: bool, tx: &mut Tx) {
    s.bot_ui.plus = Plus { typed, ..Plus::default() };
    s.bot_ui.tools = true;
    tx.focus(INPUT, false);
}

/// Closes the search. Someone who only wanted to write "@" keeps it, with what came after it.
pub(super) fn close(s: &mut App) {
    s.bot_ui.tools = false;
    let plus = std::mem::take(&mut s.bot_ui.plus);
    if plus.typed {
        s.chat.prompt.insert(&format!("@{}", plus.find.text));
    }
}

/// "@" at the start of a word in the message opens the search. "nama@toko.id" does not.
pub(super) fn typed(s: &mut App, key: &KeyEvent, tx: &mut Tx) -> bool {
    let edit = &s.chat.prompt;
    let free = edit.anchor == edit.focus
        && edit.text.get(..edit.focus).is_some_and(|before| before.chars().next_back().is_none_or(char::is_whitespace));
    if s.bot_ui.tools || !free || !matches!(&key.key, Key::Text(words) if words == "@") {
        return false;
    }
    open(s, true, tx);
    true
}

/// Hangs what was picked on the message, or does what the row says.
fn take(s: &mut App, pick: Pick, tx: &mut Tx) {
    s.bot_ui.plus.typed = false;
    close(s);
    s.chat.error = None;
    tx.focus("chat-input", false);
    match pick {
        Pick::File(id) => {
            let place = s.store.files.iter().find(|file| file.id == id).map(|file| std::path::PathBuf::from(&file.location));
            if let Some(place) = place {
                attach::add_paths(s, &[place]);
            }
        }
        Pick::Note(id) => {
            let doc = s.store.note(id).map(|note| written(&note.title, format!("# {}\n\n{}", note.title, note.body)));
            hang(s, doc);
        }
        Pick::Task(id) => {
            let doc = s.store.task(id).map(|task| {
                let due = task.due_date.and_then(|at| chrono::DateTime::from_timestamp(at, 0));
                let due = due.map(|at| format!("\nDue: {}", at.with_timezone(&chrono::Local).format("%Y-%m-%d"))).unwrap_or_default();
                let about = format!("Task #{}: {}\nStatus: {}\nPriority: {}{due}\n\n{}", task.id, task.title, task.status, task.priority, task.description);
                written(&task.title, about)
            });
            hang(s, doc);
        }
        Pick::Project(id) => super::assistant_side::pick_project(s, &id.to_string()),
        Pick::Computer => attach::pick(s, tx),
        Pick::Paste => tx.read_clipboard(|s: &mut App, content, _| {
            if !attach::paste(s, content) {
                s.chat.error = Some(t("There is no picture or file on the clipboard.").to_owned());
            }
        }),
        Pick::Design => ask_latest(s, tx, true),
        Pick::Skills => {
            super::open_palette(s, tx);
            s.query = TextEdit::new("/");
        }
        Pick::Browser => super::bot_browser::show(s),
    }
}

fn written(name: &str, text: String) -> Doc {
    Doc { name: name.to_owned(), text, image: None, source: None }
}

/// The same thing hangs on a message only once.
fn hang(s: &mut App, doc: Option<Doc>) {
    let Some(doc) = doc else { return };
    if !s.chat.docs.iter().any(|held| held.name == doc.name && held.text == doc.text) {
        attach::push_doc(s, Ok(doc));
    }
}

fn keys(s: &mut App, key: &KeyEvent, tx: &mut Tx) -> bool {
    let rows: Vec<Pick> = found(s).into_iter().chain(actions()).map(|row| row.pick).collect();
    let at = &mut s.bot_ui.plus.at;
    match &key.key {
        Key::Down => *at = (*at + 1).min(rows.len() - 1),
        Key::Up => *at = at.saturating_sub(1),
        Key::Enter => {
            let pick = rows[(*at).min(rows.len() - 1)];
            take(s, pick, tx);
        }
        Key::Escape => {
            close(s);
            tx.focus("chat-input", false);
        }
        // The "@" goes too when nothing is left behind it.
        Key::Backspace if s.bot_ui.plus.typed && s.bot_ui.plus.find.text.is_empty() => {
            s.bot_ui.plus.typed = false;
            close(s);
            tx.focus("chat-input", false);
        }
        _ => return false,
    }
    true
}

/// The + with the search over it while it is open.
pub(super) fn button(s: &App, k: &Kit, layer: &mut Vec<El>) -> El {
    let on = s.bot_ui.tools;
    let trigger = tool(if on { &ui::CLOSE } else { &ui::PLUS }, t("Files and tools"), k)
        .size(32.0, 32.0)
        .radius(16.0)
        .expanded(on)
        .press_on_return()
        .key("bot-tools")
        .on_press_tx(|s: &mut App, tx: &mut Tx| if s.bot_ui.tools { close(s) } else { open(s, false, tx) });
    let menu = Popover::new("chat-plus")
        .trigger(trigger)
        .open(on)
        .padding(6.0)
        .placement(Placement::TopStart)
        .on_close(close)
        .label(t("Files and tools"))
        .width(340.0);
    if !on {
        return menu.build(k, layer);
    }
    let rows = found(s);
    let (count, at) = (rows.len(), s.bot_ui.plus.at);
    let line = |n: usize, item: Row| {
        let pick = item.pick;
        row()
            .key(if pick == Pick::Browser { "vestra-browser".to_owned() } else { format!("chat-plus-{n}") })
            .w_full()
            .h(32.0)
            .px(8.0)
            .gap(9.0)
            .center_y()
            .radius(7.0)
            .fill(if n == at { k.c.hover } else { rune::Color::TRANSPARENT })
            .hover_fill(k.c.hover)
            .role("option")
            .label(item.name.clone())
            .on_press_tx(move |s: &mut App, tx: &mut Tx| take(s, pick, tx))
            .child(icon(item.glyph, 15.0).color(k.c.text_muted))
            .child(text(item.name).font(face(13.0, 500.0)).color(k.c.text_base).truncate().grow(1.0).w(0.0))
            .children((!item.kind.is_empty()).then(|| text(t(item.kind)).font(face(12.0, 400.0)).color(k.c.text_faint)))
    };
    let mut list = col().w_full().role("listbox").label(t("Files and tools"));
    if count == 0 {
        list = list.child(el().w_full().px(8.0).py(8.0).child(ui::muted(t("No results"), k)));
    }
    for (n, item) in rows.into_iter().enumerate() {
        list = list.child(line(n, item));
    }
    list = list.child(el().w_full().h(1.0).my(5.0).fill(k.c.border_muted));
    for (n, item) in actions().into_iter().enumerate() {
        list = list.child(line(count + n, item));
    }
    let field = row()
        .w_full()
        .h(34.0)
        .px(8.0)
        .gap(9.0)
        .center_y()
        .child(icon(&ui::SEARCH, 15.0).color(k.c.text_faint))
        .child(
            TextInput::new(&s.bot_ui.plus.find)
                .plain()
                .text_style(face(13.5, 400.0))
                .placeholder(t("Search files, notes, tasks, and projects"))
                .label(t("Search files, notes, tasks, and projects"))
                .width(None)
                .on_edit(|s: &mut App| &mut s.bot_ui.plus.find)
                .on_change(|s: &mut App, _: &mut Tx| s.bot_ui.plus.at = 0)
                .on_key(keys)
                .build(k)
                .key(INPUT)
                .autofocus()
                .grow(1.0),
        );
    menu.child(field).child(list).build(k, layer)
}

#[cfg(test)]
#[path = "assistant_plus_tests.rs"]
mod tests;
