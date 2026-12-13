//! The Quick add sheet behind "New": a note, a task or files, as the React app offers them.

use rune::{El, Key, KeyEvent, TextEdit, Tx, col, el, icon, row, text};
use rune_kit::{Button, ButtonVariant, Dialog, Kit, SelectOption, TextArea, TextInput};

use super::parts::{face, square_chip};
use crate::i18n::t;
use crate::{App, Page, select, ui};

const NOTE_FOLDERS: [&str; 4] = ["Work", "Personal", "Research", "Inbox"];
const FILE_FOLDERS: [&str; 4] = ["Files", "Projects", "Notes", "Exports"];

#[derive(Clone, Copy, Default, PartialEq)]
pub enum Tab {
    #[default]
    Note,
    Task,
    File,
}

pub struct Sheet {
    pub open: bool,
    pub tab: Tab,
    pub title: TextEdit,
    pub tags: TextEdit,
    pub body: TextEdit,
    pub folder: String,
    pub task: TextEdit,
    due: rune_kit::DateFieldState,
    suggested_day: Option<rune_kit::DateValue>,
    pub about: TextEdit,
    pub priority: String,
    pub project: Option<i64>,
    pub sprint: Option<i64>,
    pub files: String,
}

impl Default for Sheet {
    fn default() -> Self {
        Sheet {
            open: false,
            tab: Tab::Note,
            title: TextEdit::new(""),
            tags: TextEdit::new(""),
            body: TextEdit::new(""),
            folder: "Work".into(),
            task: TextEdit::new(""),
            due: Default::default(),
            suggested_day: None,
            about: TextEdit::new(""),
            priority: "medium".into(),
            project: None,
            sprint: None,
            files: "Files".into(),
        }
    }
}

/// Opens the sheet empty on `tab`, with `title` as the task's first words.
pub fn open(s: &mut App, tab: Tab, title: &str) {
    s.open = None;
    s.sheet = Sheet {
        open: true,
        tab,
        task: TextEdit::new(title),
        ..Sheet::default()
    };
    sync_due(&mut s.sheet);
    match tab {
        Tab::Note => s.sheet.title.focused = true,
        Tab::Task => s.sheet.task.focused = true,
        Tab::File => {}
    }
}

fn close(s: &mut App) {
    s.sheet.open = false;
    s.open = None;
}

fn save_note(s: &mut App, _: &mut Tx) {
    let body = s.sheet.body.text.clone();
    let first = body.trim().lines().next().unwrap_or("").trim();
    let typed = s.sheet.title.text.trim();
    let title: String = if typed.is_empty() { first } else { typed }
        .chars()
        .take(80)
        .collect();
    if title.is_empty() {
        return;
    }
    let (folder, tags) = (s.sheet.folder.clone(), s.sheet.tags.text.trim().to_owned());
    close(s);
    super::new_note(s, &title, &folder, &tags, &body);
}

fn sync_due(sheet: &mut Sheet) {
    // The picker takes precedence once the user changes or clears a suggested date.
    if sheet.due.value() != sheet.suggested_day {
        return;
    }
    let parsed = super::quickadd::parse(&sheet.task.text, chrono::Local::now());
    sheet.due = super::date_picker::from_timestamp(parsed.due);
    sheet.suggested_day = sheet.due.value();
}

/// Keep a parsed time when the calendar changes the day.
fn read(sheet: &Sheet) -> (super::quickadd::Quick, bool) {
    let typed = sheet.task.text.trim();
    let mut quick = super::quickadd::parse(typed, chrono::Local::now());
    let said_priority = quick.priority != "medium"
        || typed.to_lowercase().split_whitespace().any(|word| {
            matches!(
                word,
                "priority" | "prioritas" | "mendesak" | "penting" | "p0" | "p1" | "p2" | "p3"
            )
        });
    let parsed =
        quick.title != typed || quick.due.is_some() || !quick.repeat.is_empty() || said_priority;
    quick.due = super::date_picker::selected(&sheet.due)
        .and_then(|day| super::planning::on_date(day, quick.due));
    if quick.title.is_empty() {
        quick.title = typed.to_owned();
    }
    if !said_priority {
        quick.priority = match sheet.priority.as_str() {
            "low" => "low",
            "high" => "high",
            "urgent" => "urgent",
            _ => "medium",
        };
    }
    (quick, parsed)
}

fn save_task(s: &mut App, _: &mut Tx) {
    let (quick, _) = read(&s.sheet);
    if quick.title.is_empty() {
        return;
    }
    let about = s.sheet.about.text.trim().to_owned();
    let (project, sprint) = (s.sheet.project, s.sheet.sprint);
    let made = s.store.write(|connection| {
        let task = vestra_core::create_task(
            connection,
            quick.title,
            about,
            quick.priority.into(),
            project,
            sprint,
        )?;
        if quick.due.is_some() {
            vestra_core::update_task(
                connection,
                task.id,
                task.title.clone(),
                task.description.clone(),
                task.priority.clone(),
                task.owner.clone(),
                task.estimate.clone(),
                task.requirement.clone(),
                task.project_id,
                task.sprint_id,
                quick.due,
                None,
                None,
            )?;
        }
        if !quick.repeat.is_empty() {
            vestra_core::set_task_recurrence(connection, task.id, quick.repeat.into())?;
        }
        Ok(())
    });
    if made.is_some() {
        close(s);
    }
}

fn add_files(s: &mut App, tx: &mut Tx) {
    let folder = s.sheet.files.clone();
    tx.open_files(
        rune::FileDialogOptions::new(),
        move |s: &mut App, picked: rune::FileDialogFilesResult, _: &mut Tx| {
            let paths = match picked {
                Ok(Some(paths)) => paths,
                Ok(None) => return,
                Err(error) => return s.store.error = Some(error.0),
            };
            let Some(root) = s.store.root.clone() else {
                return;
            };
            let added = s.store.write(|connection| {
                vestra_core::add_file_paths(&root, connection, &paths, &folder, None)
            });
            if added.is_some() {
                close(s);
                s.page = Page::Files;
            }
        },
    );
}

fn field(name: &str, control: El, k: &Kit) -> El {
    col()
        .grow(1.0)
        .w(0.0)
        .min_w(0.0)
        .gap(6.0)
        .child(
            text(name.to_owned())
                .font(face(12.5, 600.0))
                .color(k.c.text_base),
        )
        .child(control)
}

fn hint(words: &str, k: &Kit) -> El {
    text(words.to_owned())
        .font(face(11.0, 400.0))
        .color(k.c.text_muted)
        .wrap()
        .w_full()
}

fn tab(s: &App, tab: Tab, glyph: &'static rune::Icon, name: &'static str, k: &Kit) -> El {
    let on = s.sheet.tab == tab;
    let mut item = row()
        .key(format!("sheet-tab-{name}"))
        .grow(1.0)
        .w(0.0)
        .h(28.0)
        .gap(6.0)
        .center()
        .radius(7.0)
        .role("tab")
        .label(name)
        .focusable(true)
        .press_on_return()
        .child(icon(glyph, 14.0).color(if on { k.c.text_base } else { k.c.text_muted }))
        .child(text(name).font(face(12.0, 600.0)).color(if on {
            k.c.text_base
        } else {
            k.c.text_muted
        }))
        .on_press(move |s: &mut App| {
            s.sheet.tab = tab;
            s.open = None;
        });
    if on {
        item = item.fill(k.c.layer_01).border(1.0, k.c.border_muted);
    }
    item
}

fn note(s: &App, k: &Kit, menus: &mut Vec<El>) -> El {
    let folders = NOTE_FOLDERS
        .iter()
        .map(|folder| SelectOption::new(*folder, *folder))
        .collect();
    col()
        .w_full()
        .gap(12.0)
        .child(
            row().w_full().child(field(
                t("Title"),
                TextInput::new(&s.sheet.title)
                    .large()
                    .width(None)
                    .placeholder(t("What's on your mind?"))
                    .on_edit(|s: &mut App| &mut s.sheet.title)
                    .on_submit(save_note)
                    .build(k)
                    .key("sheet-note-title"),
                k,
            )),
        )
        .child(
            row()
                .w_full()
                .gap(12.0)
                .child(field(
                    "Folder",
                    select(
                        s,
                        "sheet-folder",
                        folders,
                        Some(&s.sheet.folder),
                        |s, value| s.sheet.folder = value.to_owned(),
                    )
                    .build(k, menus),
                    k,
                ))
                .child(field(
                    "Tags",
                    TextInput::new(&s.sheet.tags)
                        .width(None)
                        .placeholder("Product, decision")
                        .on_edit(|s: &mut App| &mut s.sheet.tags)
                        .build(k)
                        .key("sheet-note-tags"),
                    k,
                )),
        )
        .child(
            row().w_full().child(field(
                t("Body"),
                TextArea::new(&s.sheet.body)
                    .rows(5)
                    .placeholder(t("Context, a decision, or a short observation…"))
                    .on_edit(|s: &mut App| &mut s.sheet.body)
                    .on_key(|s: &mut App, key: &KeyEvent, tx: &mut Tx| {
                        let saves = key.key == Key::Enter && (key.mods.ctrl || key.mods.cmd);
                        if saves {
                            save_note(s, tx);
                        }
                        saves
                    })
                    .build(k)
                    .key("sheet-note-body")
                    .w_full(),
                k,
            )),
        )
        .child(hint(
            t("The title can stay empty. Ctrl+Enter saves and opens the note in the editor."),
            k,
        ))
        .child(
            Button::new(t("Save note"))
                .variant(ButtonVariant::Submit)
                .on_press_tx(save_note)
                .build(k)
                .w_full(),
        )
}

fn task(s: &App, k: &Kit, menus: &mut Vec<El>) -> El {
    let (quick, parsed) = read(&s.sheet);
    let priorities = ui::PRIORITIES
        .iter()
        .map(|level| SelectOption::new(*level, ui::priority_label(level)))
        .collect();
    let mut sprints = vec![SelectOption::new("", t("No sprint"))];
    sprints.extend(
        s.store
            .sprints
            .iter()
            .map(|sprint| SelectOption::new(sprint.id.to_string(), sprint.name.clone())),
    );
    let (project, sprint) = (
        s.sheet.project.map(|id| id.to_string()),
        s.sheet.sprint.map(|id| id.to_string()),
    );
    let mut form = col().w_full().gap(12.0).child(
        row().w_full().child(field(
            t("Title"),
            TextInput::new(&s.sheet.task)
                .large()
                .width(None)
                .placeholder(t("What needs to move forward?"))
                .on_edit(|s: &mut App| &mut s.sheet.task)
                .on_change(|s: &mut App, _| sync_due(&mut s.sheet))
                .on_submit(save_task)
                .build(k)
                .key("sheet-task-title"),
            k,
        )),
    );
    if parsed {
        let mut chips = row()
            .w_full()
            .px(8.0)
            .py(6.0)
            .gap(6.0)
            .center_y()
            .flex_wrap()
            .radius(9.0)
            .fill(k.c.layer_02)
            .border(1.0, k.c.border_muted)
            .child(
                text(t("Parsed"))
                    .font(face(10.5, 600.0))
                    .color(k.c.text_muted),
            )
            .child(square_chip(quick.title.clone(), k));
        if let Some(due) = quick.due {
            chips = chips.child(square_chip(super::calendar::clock(due), k));
        }
        chips = chips.child(square_chip(
            ui::priority_label(quick.priority).to_owned(),
            k,
        ));
        if !quick.repeat.is_empty() {
            chips = chips.child(square_chip(
                t("Repeats {0}").replace("{0}", quick.repeat),
                k,
            ));
        }
        form = form.child(chips);
    }
    form.child(
        row()
            .w_full()
            .gap(12.0)
            .child(field(
                t("Priority"),
                select(
                    s,
                    "sheet-priority",
                    priorities,
                    Some(&s.sheet.priority),
                    |s, value| s.sheet.priority = value.to_owned(),
                )
                .build(k, menus),
                k,
            ))
            .child(field(
                t("Project"),
                select(
                    s,
                    "sheet-project",
                    super::project_options(s, t("No project")),
                    Some(project.as_deref().unwrap_or("")),
                    |s, value| s.sheet.project = value.parse().ok(),
                )
                .build(k, menus),
                k,
            ))
            .child(field(
                "Sprint",
                select(
                    s,
                    "sheet-sprint",
                    sprints,
                    Some(sprint.as_deref().unwrap_or("")),
                    |s, value| s.sheet.sprint = value.parse().ok(),
                )
                .build(k, menus),
                k,
            )),
    )
    .child(super::date_picker::field(
        &s.sheet.due,
        "sheet-due",
        t("Add due date"),
        super::date_picker::Style::Optional,
        |s| &mut s.sheet.due,
        k,
        menus,
    ))
    .child(
        row().w_full().child(field(
            t("Description"),
            TextArea::new(&s.sheet.about)
                .rows(3)
                .placeholder(t("Definition of done, sources, or notes…"))
                .on_edit(|s: &mut App| &mut s.sheet.about)
                .build(k)
                .key("sheet-task-about")
                .w_full(),
            k,
        )),
    )
    .child(hint(t("New tasks show up in Tasks as Todo."), k))
    .child(
        Button::new(t("Create task"))
            .variant(ButtonVariant::Submit)
            .on_press_tx(save_task)
            .build(k)
            .w_full(),
    )
}

fn file(s: &App, k: &Kit, menus: &mut Vec<El>) -> El {
    let folders = FILE_FOLDERS
        .iter()
        .map(|folder| SelectOption::new(*folder, *folder))
        .collect();
    col()
        .w_full()
        .gap(12.0)
        .child(
            row().w_full().child(field(
                t("Destination folder"),
                select(
                    s,
                    "sheet-files",
                    folders,
                    Some(&s.sheet.files),
                    |s, value| s.sheet.files = value.to_owned(),
                )
                .build(k, menus),
                k,
            )),
        )
        .child(
            col()
                .key("sheet-file-pick")
                .w_full()
                .h(96.0)
                .gap(8.0)
                .center()
                .radius(9.0)
                .border(1.0, k.c.border_base)
                .role("button")
                .label(t("Choose files (max 50 MB each)"))
                .focusable(true)
                .press_on_return()
                .child(icon(&ui::UPLOAD_CLOUD, 20.0).color(k.c.text_base))
                .child(
                    text(t("Choose files (max 50 MB each)"))
                        .font(face(12.0, 600.0))
                        .color(k.c.text_base),
                )
                .on_press_tx(add_files),
        )
}

pub fn sheet(s: &App, k: &Kit, layer: &mut Vec<El>) {
    if !s.sheet.open {
        return;
    }
    let mut menus = Vec::new();
    let tabs = row()
        .w_full()
        .padding(3.0)
        .gap(2.0)
        .radius(9.0)
        .fill(k.c.layer_02)
        .role("tablist")
        .child(tab(s, Tab::Note, &ui::NOTES, "Note", k))
        .child(tab(s, Tab::Task, &ui::SQUARE_CHECK, "Task", k))
        .child(tab(s, Tab::File, &ui::UPLOAD_CLOUD, "File", k));
    let form = match s.sheet.tab {
        Tab::Note => note(s, k, &mut menus),
        Tab::Task => task(s, k, &mut menus),
        Tab::File => file(s, k, &mut menus),
    };
    Dialog::new("quick-sheet", t("Quick add"))
        .description(t(
            "Everything created here goes straight into local SQLite.",
        ))
        .width(512.0)
        .fit()
        .open(true)
        .on_close(close)
        .child(
            col()
                .w_full()
                .padding(16.0)
                .gap(16.0)
                .child(tabs)
                .child(form)
                .child(el()),
        )
        .build(k, layer);
    layer.append(&mut menus);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pages::{date_picker, planning};

    #[test]
    fn typed_time_uses_the_calendar_day() {
        let mut sheet = Sheet::default();
        let day = ui::today() + chrono::Duration::days(7);
        sheet.due.set_value(Some(date_picker::value(day)));
        for time in ["14:30", "16:45"] {
            sheet.task = TextEdit::new(format!("Revisi harga jam {time}"));
            sync_due(&mut sheet);
            assert_eq!(read(&sheet).0.due, planning::at(day, time));
        }
    }

    #[test]
    fn clearing_a_suggested_date_survives_title_edits() {
        let mut sheet = Sheet {
            task: TextEdit::new("Revisi harga besok"),
            ..Sheet::default()
        };
        sync_due(&mut sheet);
        assert!(read(&sheet).0.due.is_some());
        sheet.due.set_value(None);
        sheet.task = TextEdit::new("Revisi harga besok jam 14:30");
        sync_due(&mut sheet);
        assert_eq!(read(&sheet).0.due, None);
    }
}
