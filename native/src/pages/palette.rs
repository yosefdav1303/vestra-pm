//! The command palette: search across the workspace, quick commands, and page shortcuts.

use rune::{El, Icon, Key, KeyEvent, Tx, col, el, icon, row, spacer, text};
use rune_kit::{Kit, TextInput};

use super::parts::{face, page_icon};
use crate::i18n::t;
use crate::{App, PAGES, Page, ui};

#[derive(Default)]
pub struct PaletteView {
    pub open: bool,
    /// All, pages, tasks, files.
    pub scope: u8,
    pub index: usize,
}

#[derive(Clone)]
enum Run {
    Note(i64),
    Task(i64),
    Go(Page),
    CreateTask,
    NewPage,
    Ask,
}

struct Entry {
    group: &'static str,
    glyph: &'static Icon,
    label: String,
    hint: String,
    kbd: &'static str,
    run: Run,
}

const SCOPES: [&str; 4] = ["All", "Pages", "Task", "File"];
const HITS: usize = 8;

pub fn open_palette(s: &mut App, tx: &mut Tx) {
    s.palette.open = true;
    s.palette.scope = 0;
    s.palette.index = 0;
    s.query = rune::TextEdit::new("");
    tx.focus("palette-input", false);
}

fn entries(s: &App) -> Vec<Entry> {
    let needle = s.query.text.trim();
    let lower = needle.to_lowercase();
    let has = |words: &str| words.to_lowercase().contains(&lower);
    let scope = s.palette.scope;
    let mut out = Vec::new();
    if !lower.is_empty() {
        if scope == 0 || scope == 2 {
            out.extend(
                s.store
                    .tasks
                    .iter()
                    .filter(|task| {
                        task.deleted_at.is_none() && (has(&task.title) || has(&task.description))
                    })
                    .take(HITS)
                    .map(|task| Entry {
                        group: "Task",
                        glyph: &ui::TASKS,
                        label: task.title.clone(),
                        hint: "Task".into(),
                        kbd: "",
                        run: Run::Task(task.id),
                    }),
            );
        }
        if scope == 0 || scope == 1 {
            out.extend(
                s.store
                    .notes
                    .iter()
                    .filter(|note| {
                        note.deleted_at.is_none()
                            && (has(&note.title) || has(&note.body) || has(&note.tags))
                    })
                    .take(HITS)
                    .map(|note| Entry {
                        group: "Pages",
                        glyph: &ui::NOTES,
                        label: note.title.clone(),
                        hint: t("Pages").into(),
                        kbd: "",
                        run: Run::Note(note.id),
                    }),
            );
        }
        if scope == 0 || scope == 3 {
            out.extend(
                s.store
                    .files
                    .iter()
                    .filter(|file| has(&file.name))
                    .take(HITS)
                    .map(|file| Entry {
                        group: "File",
                        glyph: &ui::FILES,
                        label: file.name.clone(),
                        hint: "File".into(),
                        kbd: "",
                        run: Run::Go(Page::Files),
                    }),
            );
        }
        if scope == 0 {
            out.extend(
                s.store
                    .projects
                    .iter()
                    .filter(|project| has(&project.name))
                    .take(HITS)
                    .map(|project| Entry {
                        group: "Project",
                        glyph: &ui::PROJECTS,
                        label: project.name.clone(),
                        hint: "Project".into(),
                        kbd: "",
                        run: Run::Go(Page::Projects),
                    }),
            );
        }
    }
    if scope != 0 {
        return out;
    }
    out.push(Entry {
        group: "Commands",
        glyph: &ui::PLUS,
        label: if needle.is_empty() {
            t("Create task").to_owned()
        } else {
            format!("{} \"{needle}\"", t("Create task"))
        },
        hint: String::new(),
        kbd: "Ctrl Enter",
        run: Run::CreateTask,
    });
    out.push(Entry {
        group: "Commands",
        glyph: &ui::NOTES,
        label: t("New page").to_owned(),
        hint: String::new(),
        kbd: "",
        run: Run::NewPage,
    });
    out.push(Entry {
        group: "Commands",
        glyph: &ui::WAND,
        label: if needle.is_empty() {
            t("Ask Assistant").to_owned()
        } else {
            format!("{} \"{needle}\"", t("Ask Assistant about"))
        },
        hint: String::new(),
        kbd: "Tab",
        run: Run::Ask,
    });
    for (page, name, glyph, _) in PAGES
        .iter()
        .filter(|entry| !matches!(entry.0, Page::Search | Page::Scrum | Page::Timeline))
    {
        let label = t(name);
        if !lower.is_empty() && !has(label) {
            continue;
        }
        out.push(Entry {
            group: "Open",
            glyph,
            label: format!("{} {label}", t("Open")),
            hint: String::new(),
            kbd: "",
            run: Run::Go(*page),
        });
    }
    out
}

fn run(s: &mut App, action: Run) {
    let needle = s.query.text.trim().to_owned();
    s.palette.open = false;
    s.query = rune::TextEdit::new("");
    match action {
        Run::Note(id) => {
            super::open_note(s, id);
            s.page = Page::Notes;
        }
        Run::Task(id) => s.edit_task(id),
        Run::Go(page) => {
            super::flush_note(s);
            s.page = page;
        }
        Run::CreateTask => {
            if needle.is_empty() {
                s.page = Page::Tasks;
                return;
            }
            let made = s.store.write(|connection| {
                vestra_core::create_task(
                    connection,
                    needle,
                    String::new(),
                    "medium".into(),
                    None,
                    None,
                )
            });
            if let Some(task) = made {
                s.edit_task(task.id);
            }
        }
        Run::NewPage => super::new_note(s, "Untitled", "Inbox", "", ""),
        Run::Ask => {
            s.chat.prompt = rune::TextEdit::new(&needle);
            s.page = Page::Assistant;
        }
    }
}

fn keys(s: &mut App, key: &KeyEvent, _: &mut Tx) -> bool {
    let list = entries(s);
    let pick = |kbd: &str| {
        list.iter()
            .find(|entry| entry.kbd == kbd)
            .map(|e| e.run.clone())
    };
    match &key.key {
        Key::Escape => s.palette.open = false,
        Key::Down => s.palette.index = (s.palette.index + 1).min(list.len().saturating_sub(1)),
        Key::Up => s.palette.index = s.palette.index.saturating_sub(1),
        Key::Tab => {
            if let Some(action) = pick("Tab") {
                run(s, action);
            }
        }
        Key::Enter => {
            let action = if key.mods.cmd || key.mods.ctrl {
                pick("Ctrl Enter")
            } else {
                list.get(s.palette.index).map(|entry| entry.run.clone())
            };
            if let Some(action) = action {
                run(s, action);
            }
        }
        _ => return false,
    }
    true
}

fn kbd(words: &str, k: &Kit) -> El {
    el().px(5.0)
        .py(3.0)
        .radius(5.0)
        .fill(k.c.text_base.alpha(0.04))
        .border(1.0, k.c.text_base.alpha(0.16))
        .child(
            text(words.to_owned())
                .font(face(10.0, 600.0).lh(10.0))
                .color(k.c.text_muted),
        )
}

pub fn palette(s: &App, k: &Kit, layer: &mut Vec<El>) {
    if !s.palette.open {
        return;
    }
    let c = &k.c;
    let list = entries(s);
    let scopes =
        SCOPES
            .iter()
            .enumerate()
            .fold(row().gap(5.0).center_y(), |line, (index, name)| {
                let on = usize::from(s.palette.scope) == index;
                let mut chip = el()
                    .h(19.0)
                    .px(7.0)
                    .center()
                    .radius(5.0)
                    .role("button")
                    .label(t(name))
                    .focusable(true)
                    .key(format!("palette-scope-{index}"))
                    .child(text(t(name)).font(face(10.5, 650.0)).color(if on {
                        c.text_base
                    } else {
                        c.text_muted
                    }))
                    .on_press_tx(move |s: &mut App, tx: &mut Tx| {
                        s.palette.scope = index as u8;
                        s.palette.index = 0;
                        tx.focus("palette-input", false);
                    });
                if on {
                    chip = chip.fill(c.text_base.alpha(0.14));
                }
                line.child(chip)
            });
    let input = row()
        .w_full()
        .h(50.0)
        .px(16.0)
        .gap(10.0)
        .center_y()
        .border_sides([0.0, 0.0, 1.0, 0.0], c.border_muted)
        .child(icon(&ui::SEARCH, 15.0).color(c.text_muted))
        .child(
            row().grow(1.0).w(0.0).child(
                TextInput::new(&s.query)
                    .plain()
                    .text_style(face(15.0, 400.0))
                    .placeholder(t("Search or run a command"))
                    .width(None)
                    .on_edit(|s: &mut App| {
                        s.palette.index = 0;
                        &mut s.query
                    })
                    .build(k)
                    .key("palette-input")
                    .autofocus(),
            ),
        )
        .child(scopes);
    let mut rows = col().w_full().padding(6.0);
    let mut last = "";
    for (index, entry) in list.iter().enumerate() {
        if entry.group != last {
            last = entry.group;
            rows = rows.child(
                el().px(10.0)
                    .pt(if index == 0 { 8.0 } else { 10.0 })
                    .pb(4.0)
                    .child(ui::eyebrow(t(entry.group), k)),
            );
        }
        let on = index == s.palette.index;
        let action = entry.run.clone();
        let mut item = row()
            .key(format!("palette-item-{index}"))
            .w_full()
            .h(34.0)
            .px(8.0)
            .gap(10.0)
            .center_y()
            .radius(7.0)
            .hover_fill(c.hover)
            .role("button")
            .label(entry.label.clone())
            .child(page_icon(entry.glyph, k))
            .child(
                text(entry.label.clone())
                    .font(face(12.5, 400.0))
                    .color(c.text_base)
                    .truncate()
                    .grow(1.0)
                    .w(0.0),
            )
            .on_press(move |s: &mut App| run(s, action.clone()));
        if !entry.hint.is_empty() {
            item = item.child(
                text(entry.hint.clone())
                    .font(face(11.5, 400.0))
                    .color(c.text_faint),
            );
        }
        if on {
            item = item.fill(c.hover).child(kbd("Enter", k));
        } else if !entry.kbd.is_empty() {
            item = item.child(kbd(entry.kbd, k));
        }
        rows = rows.child(item);
    }
    let hint = |keys: &[&str], words: &'static str| {
        keys.iter()
            .fold(row().gap(5.0).center_y(), |line, key| {
                line.child(kbd(key, k))
            })
            .child(text(t(words)).font(face(11.5, 400.0)).color(c.text_faint))
    };
    let foot = row()
        .w_full()
        .h(36.0)
        .px(14.0)
        .gap(12.0)
        .center_y()
        .border_sides([1.0, 0.0, 0.0, 0.0], c.border_muted)
        .child(hint(&["↑", "↓"], "select"))
        .child(hint(&["Enter"], "open"))
        .child(hint(&["Tab"], "ask"))
        .child(hint(&["Esc"], "close"))
        .child(spacer())
        .child(
            text(format!("{} {}", list.len(), t("results · local")))
                .font(face(11.5, 400.0))
                .color(c.text_faint),
        );
    let panel = col()
        .w(640.0)
        .radius(12.0)
        .fill(c.layer_01)
        .border(1.0, c.text_base.alpha(0.16))
        .shadow(24.0, 60.0, rune::Color::BLACK.alpha(0.5))
        .on_key_preview(keys)
        .child(input)
        .child(
            col()
                .w_full()
                .max_h(420.0)
                .scroll(rune::ScrollSpec::default())
                .child(rows),
        )
        .child(foot);
    rune_kit::headless::Dialog::new("palette")
        .open(true)
        .modal(true)
        .click_outside(true)
        .label(t("Search"))
        .scrim(el().fill(rune::Color::BLACK.alpha(0.55)))
        .layer_box(col().pt(134.0).pl(236.0).items_center())
        .content(panel)
        .on_close(|s: &mut App| s.palette.open = false)
        .build(layer);
}
