//! Archive and Trash, as one table.

use std::collections::HashSet;

use rune::{El, col, row, spacer, text};
use rune_kit::{Kit, TextInput};

use super::notes::ARCHIVE_FOLDER;
use super::parts::{Look, ago, btn, cell, dim, face, search, segment, segments, strong, th, title};
use crate::App;
use crate::i18n::t;
use crate::ui::{self, Finish};

#[derive(Default)]
pub struct LibraryView {
    pub tpl_tab: usize,
    /// The template being previewed: `builtin-<index>` or a saved template's id.
    pub preview: Option<String>,
    pub adding: bool,
    pub source: Option<i64>,
    pub term: rune::TextEdit,
    /// 0 all, 1 pages, 2 tasks, 3 projects.
    pub kind: usize,
    pub picked: HashSet<String>,
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum What {
    Page,
    Task,
    Project,
}

impl What {
    fn key(self, id: i64) -> String {
        let name = match self {
            What::Page => "note",
            What::Task => "task",
            What::Project => "project",
        };
        format!("{name}-{id}")
    }
}

struct Entry {
    what: What,
    id: i64,
    name: String,
    origin: String,
    at: i64,
}

fn entries(s: &App, trash: bool) -> Vec<Entry> {
    let entry = |what, id, name, project_id, at| Entry {
        what,
        id,
        name,
        origin: match what {
            What::Page => "Pages".to_owned(),
            What::Task => s.store.project_name(project_id).unwrap_or("Tasks").to_owned(),
            What::Project => t("Projects").to_owned(),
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
                    if item.note { What::Page } else { What::Task },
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
        .map(|note| entry(What::Page, note.id, note.title.clone(), None, note.updated_at));
    let tasks = s
        .store
        .tasks
        .iter()
        .filter(|task| task.status == "cancelled")
        .map(|task| {
            entry(
                What::Task,
                task.id,
                task.title.clone(),
                task.project_id,
                task.updated_at,
            )
        });
    let projects = s
        .store
        .projects
        .iter()
        .filter(|project| project.status == "archived")
        .map(|project| entry(What::Project, project.id, project.name.clone(), None, project.updated_at));
    let mut rows: Vec<Entry> = notes.chain(tasks).chain(projects).collect();
    rows.sort_by_key(|entry| std::cmp::Reverse(entry.at));
    rows
}

/// An archived note returns to Inbox with the same content; a task returns to To do and a project
/// to the Projects page.
fn restore(s: &mut App, what: What, id: i64) {
    if what == What::Project {
        s.store.write(|connection| vestra_core::restore_project(connection, id));
        return;
    }
    let note = what == What::Page;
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

/// Moves an archived item to Trash. A project stays, because its tasks belong to it.
pub(super) fn remove(s: &mut App, what: What, id: i64) {
    s.store.write(|connection| match what {
        What::Page => vestra_core::delete_note(connection, id),
        What::Task => vestra_core::delete_task(connection, id),
        What::Project => Ok(()),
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
        .key("empty")
        .on_focus_change(|s: &mut App, focused, _| {
            if !focused {
                s.confirm = None;
            }
        })
        .on_press(|s: &mut App| {
            s.confirm = None;
            for entry in entries(s, true) {
                purge(s, entry.what == What::Page, entry.id);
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
    let count = if trash { trashed.len() } else { archived.len() };
    let items = if count == 1 { t("item") } else { t("items") };
    let about = if trash {
        format!("{count} {items}, {}", t("deleted for good after 3 days"))
    } else {
        format!("{count} {items}, {}", t("kept until you delete them"))
    };
    let trash_name = if trashed.is_empty() {
        t("Trash").to_owned()
    } else {
        format!("{} {}", t("Trash"), trashed.len())
    };
    let mut strip = segments(k);
    for (index, name) in ["Archive", &trash_name].into_iter().enumerate() {
        strip = strip.child(
            segment(name, usize::from(trash) == index, k)
                .key(format!("archive-tab-{index}"))
                .on_press(move |s: &mut App| {
                    s.trash_tab = index == 1;
                    s.lib.picked.clear();
                    s.confirm = None;
                }),
        );
    }
    let head = row()
        .w_full()
        .gap(8.0)
        .items_end()
        .child(title(if trash { t("Trash") } else { "Archive" }, &about, k))
        .child(spacer())
        .child(strip);
    let mut tools = row().w_full().gap(8.0).center_y().child(search(
        k,
        320.0,
        TextInput::new(&s.lib.term)
            .plain()
            .placeholder(t("Search the archive"))
            .width(None)
            .on_edit(|s: &mut App| &mut s.lib.term)
            .build(k)
            .key("archive-search"),
    ));
    for (index, name) in [t("All types"), t("Pages"), t("Tasks"), t("Projects")]
        .into_iter()
        .enumerate()
    {
        let look = if s.lib.kind == index {
            Look::Outline
        } else {
            Look::Ghost
        };
        tools = tools.child(
            btn(None, name, look, true, k)
                .key(format!("archive-kind-{index}"))
                .on_press(move |s: &mut App| s.lib.kind = index),
        );
    }
    tools = tools.child(spacer());
    if trash {
        tools = tools.child(empty);
    }
    let needle = s.lib.term.text.trim().to_lowercase();
    let rows: Vec<Entry> = if trash { trashed } else { archived }
        .into_iter()
        .filter(|entry| match s.lib.kind {
            1 => entry.what == What::Page,
            2 => entry.what == What::Task,
            3 => entry.what == What::Project,
            _ => true,
        })
        .filter(|entry| needle.is_empty() || entry.name.to_lowercase().contains(&needle))
        .collect();
    let body = body.gap(14.0).child(head).child(tools);
    if rows.is_empty() {
        let (shape, words) = if trash {
            (crate::illus::Shape::Cube, t("Trash is empty."))
        } else {
            (crate::illus::Shape::Drawer, t("Nothing archived."))
        };
        return body.child(
            col()
                .w_full()
                .py(28.0)
                .items_center()
                .radius(14.0)
                .surface(k)
                .child(crate::illus::iso(shape, ui::tone(1), 116.0))
                .child(
                    text(words)
                        .font(ui::display(15.0, 500.0))
                        .color(c.text_base),
                )
                .child(
                    text(if trash {
                        t("Deleted pages and tasks wait here for 3 days.")
                    } else {
                        t("Archived pages, archived projects and cancelled tasks are kept here.")
                    })
                    .font(face(13.0, 400.0))
                    .color(c.text_muted)
                    .pt(2.0),
                ),
        );
    }
    let mut table = ui::bezel(k).w_full().child(
        ui::table_head(k)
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
    for (index, entry) in rows.iter().enumerate() {
        let (what, id) = (entry.what, entry.id);
        let (note, key) = (what == What::Page, what.key(id));
        let on = s.lib.picked.contains(&key);
        let pick = key.clone();
        let check = ui::tick(on, k)
            .key(format!("pick-{key}"))
            .label(entry.name.clone())
            .on_press(move |s: &mut App| {
                if !s.lib.picked.remove(&pick) {
                    s.lib.picked.insert(pick.clone());
                }
            });
        let delete = if !trash {
            let (look, words) = (Look::Ghost, t("Delete"));
            btn(None, words, look, true, k).on_press(move |s: &mut App| {
                super::notes_tools::ask_delete(
                    s,
                    super::notes_tools::PendingDelete::Archived(note, id),
                )
            })
        } else if s.confirm.as_deref() == Some(&key) {
            btn(None, t("Really delete permanently?"), Look::Danger, true, k)
                .on_focus_change(|s: &mut App, focused, _| {
                    if !focused {
                        s.confirm = None;
                    }
                })
                .on_press(move |s: &mut App| {
                    s.confirm = None;
                    purge(s, note, id);
                })
        } else {
            let asked = key.clone();
            btn(None, t("Delete permanently"), Look::Ghost, true, k)
                .on_press(move |s: &mut App| s.confirm = Some(asked.clone()))
        };
        let mut line = row()
            .key(format!("entry-{key}"))
            .w_full()
            .hover_fill(c.hover);
        if index > 0 {
            line = line.border_sides([1.0, 0.0, 0.0, 0.0], c.border_muted);
        }
        if on {
            line = line.fill(ui::sunk(k));
        }
        table = table.child(
            line.child(cell(34.0, 47.0, false, k).child(check))
                .child(
                    cell(0.0, 47.0, false, k)
                        .child(match what {
                            What::Page => ui::tile(&ui::NOTES, ui::tone(5), 24.0),
                            What::Task => ui::tile(&ui::SQUARE_CHECK, ui::tone(0), 24.0),
                            What::Project => s.store.projects.iter().find(|project| project.id == id).map_or_else(rune::el, |project| ui::project_tile(project, 24.0)),
                        })
                        .child(strong(entry.name.clone(), k)),
                )
                .child(
                    cell(119.0, 47.0, false, k)
                        .child(dim(t(match what { What::Page => "Page", What::Task => "Task", What::Project => "Project" }).to_owned(), k)),
                )
                .child(cell(204.0, 47.0, false, k).child(dim(entry.origin.clone(), k)))
                .child(cell(128.0, 47.0, false, k).child(dim(ago(entry.at), k)))
                .child(
                    cell(210.0, 47.0, true, k)
                        .child(
                            btn(None, t("Restore"), Look::Outline, true, k)
                                .key("restore")
                                .on_press(move |s: &mut App| {
                                    s.confirm = None;
                                    restore(s, what, id);
                                }),
                        )
                        .children((what != What::Project).then(|| delete.key("remove"))),
                ),
        );
    }
    let mut body = body.child(table);
    let chosen: Vec<(What, i64)> = rows
        .iter()
        .filter(|entry| s.lib.picked.contains(&entry.what.key(entry.id)))
        .map(|entry| (entry.what, entry.id))
        .collect();
    if !chosen.is_empty() {
        let chosen_any = chosen.iter().any(|(what, _)| *what != What::Project);
        let again = chosen.clone();
        let mut bulk = row()
            .h(46.0)
            .px(14.0)
            .gap(8.0)
            .center_y()
            .radius(12.0)
            .floating(k)
            .child(
                text(format!("{} {}", chosen.len(), t("selected")))
                    .font(face(13.0, 500.0))
                    .color(c.text_base)
                    .pr(4.0),
            )
            .child(
                btn(Some(&ui::UNDO), t("Restore"), Look::Outline, true, k)
                    .key("bulk-restore")
                    .on_press(move |s: &mut App| {
                        for (what, id) in &chosen {
                            restore(s, *what, *id);
                        }
                        s.lib.picked.clear();
                    }),
            );
        if !trash && chosen_any {
            bulk = bulk.child(
                btn(Some(&ui::TRASH), t("Move to trash"), Look::Outline, true, k)
                    .key("bulk-trash")
                    .on_press(move |s: &mut App| {
                        let items = again
                            .iter()
                            .filter(|(what, _)| *what != What::Project)
                            .map(|(what, id)| (*what == What::Page, *id))
                            .collect();
                        super::notes_tools::ask_delete(
                            s,
                            super::notes_tools::PendingDelete::ArchivedMany(items),
                        );
                    }),
            );
        }
        bulk = bulk.child(
            super::parts::tool(&ui::CLOSE, t("Clear selection"), false, k)
                .key("bulk-clear")
                .on_press(|s: &mut App| s.lib.picked.clear()),
        );
        body = body.child(row().w_full().justify_center().child(bulk));
    }
    body
}
