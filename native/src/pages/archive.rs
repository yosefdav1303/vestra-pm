//! Files and Archive.

use rune::{El, col, row, text};
use rune_kit::{Button, ButtonVariant, Kit, SegmentedControl};

use super::notes::ARCHIVE_FOLDER;
use crate::App;
use crate::i18n::t;
use crate::ui::{self, day_of};

fn size(bytes: i64) -> String {
    match bytes {
        ..1024 => format!("{bytes} B"),
        ..1_048_576 => format!("{:.1} KB", bytes as f64 / 1024.0),
        _ => format!("{:.1} MB", bytes as f64 / 1_048_576.0),
    }
}

fn open_file(s: &mut App, relative: &str) {
    let Some(root) = &s.store.root else { return };
    let opened = vestra_core::file_asset_path(root, relative)
        .and_then(|path| vestra_core::open_in_os(&path));
    if let Err(error) = opened {
        s.store.error = Some(error);
    }
}

pub fn files(s: &App, k: &Kit, mut body: El) -> El {
    let c = &k.c;
    if s.store.files.is_empty() && s.store.error.is_none() {
        return body.child(ui::muted(t("No files yet"), k));
    }
    body = body.child(ui::heading(t("Files"), s.store.files.len(), k));
    let mut list = col().w_full().gap(4.0);
    for file in &s.store.files {
        let missing = file.availability != "available";
        let relative = file.relative_path.clone();
        let mut line = row()
            .key(format!("file-{}", file.id))
            .w_full()
            .min_h(48.0)
            .px(12.0)
            .gap(12.0)
            .center_y()
            .radius(k.radius.md)
            .fill(c.layer_01)
            .border(1.0, c.border_muted)
            .child(
                col()
                    .grow(1.0)
                    .min_w(0.0)
                    .child(
                        text(file.name.clone())
                            .font(k.ty.ui)
                            .color(c.text_base)
                            .truncate(),
                    )
                    .child(
                        text(file.location.clone())
                            .font(k.ty.small)
                            .color(c.text_muted)
                            .truncate(),
                    ),
            )
            .child(ui::label(file.folder.clone(), k))
            .child(ui::label(size(file.size_bytes), k));
        line = if missing {
            line.child(
                text(t("Missing"))
                    .font(k.ty.small_medium)
                    .color(c.warning.fg),
            )
        } else {
            line.child(
                Button::new(t("Open"))
                    .variant(ButtonVariant::Outline)
                    .on_press(move |s: &mut App| open_file(s, &relative))
                    .build(k),
            )
        };
        list = list.child(line);
    }
    body.child(list)
}

struct Entry {
    note: bool,
    id: i64,
    name: String,
    origin: String,
    at: i64,
}

fn entries(s: &App) -> Vec<Entry> {
    let note = |note: &vestra_core::Note| Entry {
        note: true,
        id: note.id,
        name: note.title.clone(),
        origin: note.folder.clone(),
        at: note.deleted_at.unwrap_or(note.updated_at),
    };
    let task = |task: &vestra_core::Task| Entry {
        note: false,
        id: task.id,
        name: task.title.clone(),
        origin: s
            .store
            .project_name(task.project_id)
            .unwrap_or("—")
            .to_owned(),
        at: task.deleted_at.unwrap_or(task.updated_at),
    };
    let mut rows: Vec<Entry> = if s.trash_tab {
        s.store
            .trashed_notes
            .iter()
            .map(note)
            .chain(s.store.trashed_tasks.iter().map(task))
            .collect()
    } else {
        let notes = s
            .store
            .notes
            .iter()
            .filter(|note| note.folder == ARCHIVE_FOLDER)
            .map(note);
        notes
            .chain(
                s.store
                    .tasks
                    .iter()
                    .filter(|task| task.status == "cancelled")
                    .map(task),
            )
            .collect()
    };
    rows.sort_by_key(|entry| std::cmp::Reverse(entry.at));
    rows
}

/// An archived note returns to Inbox with the same content; a task returns to To do.
fn restore(s: &mut App, note: bool, id: i64) {
    if !note {
        s.store
            .write(|connection| vestra_core::restore_task(connection, id));
    } else if s.trash_tab {
        s.store
            .write(|connection| vestra_core::restore_note(connection, id));
    } else {
        s.store.write(|connection| {
            let now = vestra_core::get_note(connection, id)?;
            vestra_core::update_note(
                connection,
                id,
                now.title,
                "Inbox".into(),
                now.tags,
                now.body,
            )
        });
    }
}

/// From Archive an item goes to Trash; from Trash it is deleted for good.
fn remove(s: &mut App, note: bool, id: i64) {
    let purge = s.trash_tab;
    s.store.write(|connection| match (note, purge) {
        (true, false) => vestra_core::delete_note(connection, id),
        (false, false) => vestra_core::delete_task(connection, id),
        (true, true) => vestra_core::immediate_write(connection, |connection| {
            vestra_core::purge_note_row(connection, id)
        }),
        (false, true) => vestra_core::purge_task(connection, id),
    });
}

pub fn archive(s: &App, k: &Kit, mut body: El) -> El {
    let c = &k.c;
    body = body.child(
        SegmentedControl::new(&[t("Archived"), t("Trash")], Some(usize::from(s.trash_tab)))
            .label(t("View"))
            .on_pick(|s: &mut App, index, _| {
                s.trash_tab = index == 1;
                s.confirm = None;
            })
            .build(k),
    );
    let rows = entries(s);
    if rows.is_empty() && s.store.error.is_none() {
        return body.child(ui::muted(
            if s.trash_tab {
                t("Trash is empty")
            } else {
                t("Nothing archived")
            },
            k,
        ));
    }
    let mut list = col().w_full().gap(4.0);
    for entry in rows {
        let (note, id) = (entry.note, entry.id);
        let key = format!("{}-{id}", if note { "note" } else { "task" });
        let asked = s.confirm.as_deref() == Some(&key);
        let when = day_of(entry.at)
            .map(|day| day.format("%d %b %Y").to_string())
            .unwrap_or_default();
        let delete = if !s.trash_tab {
            t("Move to trash")
        } else if asked {
            t("Confirm delete")
        } else {
            t("Delete forever")
        };
        let confirm_key = key.clone();
        let needs_confirm = s.trash_tab && !asked;
        list = list.child(
            row()
                .key(format!("entry-{key}"))
                .w_full()
                .min_h(44.0)
                .px(12.0)
                .gap(12.0)
                .center_y()
                .radius(k.radius.md)
                .fill(c.layer_01)
                .border(1.0, c.border_muted)
                .child(ui::label(if note { t("Note") } else { t("Task") }, k).w(48.0))
                .child(
                    text(entry.name)
                        .font(k.ty.ui)
                        .color(c.text_base)
                        .truncate()
                        .grow(1.0)
                        .min_w(0.0),
                )
                .child(ui::label(entry.origin, k))
                .child(ui::label(when, k))
                .child(
                    Button::new(t("Restore"))
                        .variant(ButtonVariant::Outline)
                        .on_press(move |s: &mut App| {
                            s.confirm = None;
                            restore(s, note, id);
                        })
                        .build(k)
                        .key("restore"),
                )
                .child(
                    Button::new(delete)
                        .variant(ButtonVariant::Danger)
                        .on_press(move |s: &mut App| {
                            if needs_confirm {
                                s.confirm = Some(confirm_key.clone());
                            } else {
                                s.confirm = None;
                                remove(s, note, id);
                            }
                        })
                        .build(k)
                        .key("remove"),
                ),
        );
    }
    body.child(list)
}
