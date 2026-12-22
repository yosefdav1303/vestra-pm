//! Archive and Trash, as one table.

use std::collections::HashSet;

use rune::{El, col, el, icon, row, spacer, text};
use rune_kit::{Kit, TextInput};

use super::notes::ARCHIVE_FOLDER;
use super::parts::{
    Look, ago, btn, cell, dim, face, page_icon, search, square_chip, strong, tab, tabs, th, title,
};
use crate::App;
use crate::i18n::t;
use crate::ui;

#[derive(Default)]
pub struct LibraryView {
    pub tpl_tab: usize,
    /// The template being previewed: `builtin-<index>` or a saved template's id.
    pub preview: Option<String>,
    pub adding: bool,
    pub source: Option<i64>,
    pub term: rune::TextEdit,
    /// 0 all, 1 pages, 2 tasks.
    pub kind: usize,
    pub picked: HashSet<String>,
}

struct Entry {
    note: bool,
    id: i64,
    name: String,
    origin: String,
    at: i64,
}

fn entries(s: &App, trash: bool) -> Vec<Entry> {
    let entry = |note, id, name, project_id, at| Entry {
        note,
        id,
        name,
        origin: if note {
            "Pages".to_owned()
        } else {
            s.store
                .project_name(project_id)
                .unwrap_or("Tasks")
                .to_owned()
        },
        at,
    };
    if trash {
        return s
            .store
            .trash
            .iter()
            .map(|item| {
                entry(
                    item.note,
                    item.id,
                    item.title.clone(),
                    item.project_id,
                    item.deleted_at,
                )
            })
            .collect();
    }
    let notes = s
        .store
        .notes
        .iter()
        .filter(|note| note.folder == ARCHIVE_FOLDER)
        .map(|note| entry(true, note.id, note.title.clone(), None, note.updated_at));
    let tasks = s
        .store
        .tasks
        .iter()
        .filter(|task| task.status == "cancelled")
        .map(|task| {
            entry(
                false,
                task.id,
                task.title.clone(),
                task.project_id,
                task.updated_at,
            )
        });
    let mut rows: Vec<Entry> = notes.chain(tasks).collect();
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

/// Moves an archived item to Trash.
fn remove(s: &mut App, note: bool, id: i64) {
    s.store.write(|connection| {
        if note {
            vestra_core::delete_note(connection, id)
        } else {
            vestra_core::delete_task(connection, id)
        }
    });
}

/// Deletes a trashed item for good.
fn purge(s: &mut App, note: bool, id: i64) {
    s.store.write(|connection| {
        if note {
            vestra_core::immediate_write(connection, |connection| {
                vestra_core::purge_note_row(connection, id)
            })
        } else {
            vestra_core::purge_task(connection, id)
        }
    });
}

pub fn archive(s: &App, k: &Kit, body: El) -> El {
    let c = &k.c;
    let trash = s.trash_tab;
    let (archived, trashed) = (entries(s, false), entries(s, true));
    let emptying = s.confirm.as_deref() == Some("empty");
    let empty = if emptying {
        btn(
            Some(&ui::TRASH),
            &format!(
                "{} {} {}",
                t("Delete permanently"),
                trashed.len(),
                t("items?")
            ),
            Look::Danger,
            false,
            k,
        )
        .key("empty-confirm")
        .on_press(|s: &mut App| {
            s.confirm = None;
            for entry in entries(s, true) {
                purge(s, entry.note, entry.id);
            }
        })
    } else {
        let item = btn(Some(&ui::TRASH), t("Empty trash"), Look::Outline, false, k).key("empty");
        if trashed.is_empty() {
            item.opacity(0.5)
        } else {
            item.on_press(|s: &mut App| {
                s.trash_tab = true;
                s.lib.picked.clear();
                s.confirm = Some("empty".into());
            })
        }
    };
    let head = row()
        .w_full()
        .gap(8.0)
        .center_y()
        .child(title(
            "Archive",
            t("Items in Trash are deleted permanently after 3 days"),
            k,
        ))
        .child(spacer())
        .child(search(
            k,
            230.0,
            TextInput::new(&s.lib.term)
                .plain()
                .placeholder(t("Search the archive"))
                .width(None)
                .on_edit(|s: &mut App| &mut s.lib.term)
                .build(k)
                .key("archive-search"),
        ))
        .child(empty);
    let mut strip = tabs(k);
    for (index, (name, count)) in [(t("Archived"), archived.len()), (t("Trash"), trashed.len())]
        .into_iter()
        .enumerate()
    {
        strip = strip.child(
            tab(name, count, usize::from(trash) == index, k)
                .key(format!("archive-tab-{index}"))
                .on_press(move |s: &mut App| {
                    s.trash_tab = index == 1;
                    s.lib.picked.clear();
                    s.confirm = None;
                }),
        );
    }
    strip = strip.child(spacer());
    let mut kinds = row().gap(8.0).pb(5.0).center_y();
    for (index, name) in [t("All types"), t("Pages"), "Task"].into_iter().enumerate() {
        let look = if s.lib.kind == index {
            Look::Outline
        } else {
            Look::Ghost
        };
        kinds = kinds.child(
            btn(None, name, look, true, k)
                .key(format!("archive-kind-{index}"))
                .on_press(move |s: &mut App| s.lib.kind = index),
        );
    }
    strip = strip.child(kinds);
    let needle = s.lib.term.text.trim().to_lowercase();
    let rows: Vec<Entry> = if trash { trashed } else { archived }
        .into_iter()
        .filter(|entry| match s.lib.kind {
            1 => entry.note,
            2 => !entry.note,
            _ => true,
        })
        .filter(|entry| needle.is_empty() || entry.name.to_lowercase().contains(&needle))
        .collect();
    let body = body.gap(12.0).child(head).child(strip);
    if rows.is_empty() {
        return body.child(
            el().px(4.0).py(6.0).child(
                text(if trash {
                    t("Trash is empty.")
                } else {
                    t("Nothing archived.")
                })
                .font(face(12.5, 400.0))
                .color(c.text_muted),
            ),
        );
    }
    let mut table = col().w_full().child(
        row()
            .w_full()
            .child(th("", 34.0, false, k))
            .child(th(t("Name"), 0.0, false, k))
            .child(th(t("Type"), 119.0, false, k))
            .child(th(t("Original location"), 204.0, false, k))
            .child(th(
                if trash { t("Deleted") } else { t("Archived") },
                128.0,
                false,
                k,
            ))
            .child(th("", 210.0, true, k)),
    );
    for entry in &rows {
        let (note, id) = (entry.note, entry.id);
        let key = format!("{}-{id}", if note { "note" } else { "task" });
        let on = s.lib.picked.contains(&key);
        let pick = key.clone();
        let mut check = el()
            .size(15.0, 15.0)
            .radius(4.0)
            .center()
            .border(
                1.5,
                if on {
                    c.text_base
                } else {
                    c.text_base.alpha(0.28)
                },
            )
            .key(format!("pick-{key}"))
            .role("checkbox")
            .label(entry.name.clone())
            .on_press(move |s: &mut App| {
                if !s.lib.picked.remove(&pick) {
                    s.lib.picked.insert(pick.clone());
                }
            });
        if on {
            check = check
                .fill(c.text_base)
                .child(icon(&ui::CHECK, 10.0).color(c.page));
        }
        let delete = if !trash {
            let (look, words) = (Look::Ghost, t("Delete"));
            btn(None, words, look, true, k).on_press(move |s: &mut App| remove(s, note, id))
        } else if s.confirm.as_deref() == Some(&key) {
            btn(None, t("Really delete permanently?"), Look::Danger, true, k).on_press(
                move |s: &mut App| {
                    s.confirm = None;
                    purge(s, note, id);
                },
            )
        } else {
            let asked = key.clone();
            btn(None, t("Delete permanently"), Look::Ghost, true, k)
                .on_press(move |s: &mut App| s.confirm = Some(asked.clone()))
        };
        let mut line = row()
            .key(format!("entry-{key}"))
            .w_full()
            .hover_fill(c.text_base.alpha(0.025));
        if on {
            line = line.fill(c.text_base.alpha(0.04));
        }
        table = table.child(
            line.child(cell(34.0, 35.0, false, k).child(check))
                .child(
                    cell(0.0, 35.0, false, k)
                        .child(page_icon(
                            if note { &ui::NOTES } else { &ui::SQUARE_CHECK },
                            k,
                        ))
                        .child(strong(entry.name.clone(), k)),
                )
                .child(cell(119.0, 35.0, false, k).child(square_chip(
                    if note { t("Pages") } else { "Task" }.to_owned(),
                    k,
                )))
                .child(cell(204.0, 35.0, false, k).child(dim(entry.origin.clone(), k)))
                .child(cell(128.0, 35.0, false, k).child(dim(ago(entry.at), k)))
                .child(
                    cell(210.0, 35.0, true, k)
                        .child(
                            btn(None, t("Restore"), Look::Outline, true, k)
                                .key("restore")
                                .on_press(move |s: &mut App| {
                                    s.confirm = None;
                                    restore(s, note, id);
                                }),
                        )
                        .child(delete.key("remove")),
                ),
        );
    }
    let mut body = body.child(table);
    let chosen: Vec<(bool, i64)> = rows
        .iter()
        .filter(|entry| {
            s.lib.picked.contains(&format!(
                "{}-{}",
                if entry.note { "note" } else { "task" },
                entry.id
            ))
        })
        .map(|entry| (entry.note, entry.id))
        .collect();
    if !chosen.is_empty() {
        let again = chosen.clone();
        let mut bulk = row()
            .gap(8.0)
            .center_y()
            .child(
                text(format!("{} {}", chosen.len(), t("selected")))
                    .font(face(12.0, 400.0))
                    .color(c.text_muted),
            )
            .child(
                btn(Some(&ui::UNDO), t("Restore"), Look::Outline, true, k)
                    .key("bulk-restore")
                    .on_press(move |s: &mut App| {
                        for (note, id) in &chosen {
                            restore(s, *note, *id);
                        }
                        s.lib.picked.clear();
                    }),
            );
        if !trash {
            bulk = bulk.child(
                btn(Some(&ui::TRASH), t("Move to trash"), Look::Danger, true, k)
                    .key("bulk-trash")
                    .on_press(move |s: &mut App| {
                        for (note, id) in &again {
                            remove(s, *note, *id);
                        }
                        s.lib.picked.clear();
                    }),
            );
        }
        body = body.child(bulk);
    }
    body
}
