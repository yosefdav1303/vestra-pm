//! Bulk edits on the ticked tasks: status (previewed, then undoable), sprint, archive.

use std::collections::HashSet;

use rune::{El, col, el, row, text};
use rune_kit::Kit;
use vestra_core::Task;

use super::menu::{Menu, menu};
use super::parts::face;
use crate::App;
use crate::i18n::t;
use crate::ui;

/// What a task was before a bulk status change, and what the change left it as.
pub struct Snapshot {
    pub id: i64,
    pub status: String,
    pub completed_at: Option<i64>,
    pub target: &'static str,
    pub target_completed_at: Option<i64>,
}

/// The ticked tasks that may move to `status`.
pub fn eligible<'a>(tasks: &'a [Task], picked: &HashSet<i64>, status: &str) -> Vec<&'a Task> {
    tasks
        .iter()
        .filter(|task| picked.contains(&task.id))
        .filter(|task| vestra_core::transition_allowed(&task.status, status))
        .collect()
}

/// Whether `task` is still as the bulk edit left it, so undo may put it back.
pub fn untouched(task: &Task, snapshot: &Snapshot) -> bool {
    task.status == snapshot.target && task.completed_at == snapshot.target_completed_at
}

fn apply(s: &mut App) {
    let Some(status) = s.tasks.bulk.take() else {
        return;
    };
    let before: Vec<(i64, String, Option<i64>)> = eligible(&s.store.tasks, &s.tasks.picked, status)
        .into_iter()
        .map(|task| (task.id, task.status.clone(), task.completed_at))
        .collect();
    let mut undo = Vec::new();
    for (id, was, completed_at) in before {
        let moved = s
            .store
            .write(|connection| vestra_core::set_task_status(connection, id, status.to_owned()));
        if let Some(task) = moved {
            undo.push(Snapshot {
                id,
                status: was,
                completed_at,
                target: status,
                target_completed_at: task.completed_at,
            });
        }
    }
    if !undo.is_empty() {
        s.tasks.picked.clear();
        s.tasks.undo = undo;
    }
}

/// Marks one task done and keeps what is needed to take that back.
pub fn finish(s: &mut App, id: i64) -> Option<Snapshot> {
    let (status, completed_at) = s
        .store
        .task(id)
        .map(|task| (task.status.clone(), task.completed_at))?;
    let task = s
        .store
        .write(|connection| vestra_core::set_task_status(connection, id, "done".to_owned()))?;
    Some(Snapshot {
        id,
        status,
        completed_at,
        target: "done",
        target_completed_at: task.completed_at,
    })
}

pub fn restore(s: &mut App, snapshot: Snapshot) {
    if !s
        .store
        .task(snapshot.id)
        .is_some_and(|task| untouched(task, &snapshot))
    {
        return;
    }
    s.store.write(|connection| {
        vestra_core::restore_task_state(
            connection,
            snapshot.id,
            snapshot.status,
            snapshot.completed_at,
        )
    });
}

fn undo(s: &mut App) {
    for snapshot in std::mem::take(&mut s.tasks.undo) {
        restore(s, snapshot);
    }
}

fn button(k: &Kit, key: &'static str, label: &'static str, primary: bool) -> El {
    let c = &k.c;
    let (fill, ink) = if primary {
        (c.text_base, c.page)
    } else {
        (c.layer_01, c.text_base)
    };
    row()
        .key(key)
        .h(26.0)
        .px(10.0)
        .gap(6.0)
        .center()
        .radius(7.0)
        .fill(fill)
        .border(1.0, c.border_base)
        .role("button")
        .label(label)
        .focusable(true)
        .press_on_return()
        .child(text(label).font(face(12.0, 500.0)).color(ink))
}

/// The pending status change with Cancel and Apply, when one is being previewed.
pub fn preview(s: &App, k: &Kit) -> Option<El> {
    let c = &k.c;
    let status = s.tasks.bulk?;
    let tasks = eligible(&s.store.tasks, &s.tasks.picked, status);
    let titles: Vec<&str> = tasks.iter().map(|task| task.title.as_str()).collect();
    let line = |label: String, ink| {
        text(label)
            .font(face(11.0, 400.0))
            .color(ink)
            .w_full()
            .truncate()
    };
    Some(
        el().w_full().px(18.0).pb(6.0).child(
            row()
                .key("bulk-preview")
                .w_full()
                .px(10.0)
                .py(9.0)
                .gap(8.0)
                .center_y()
                .radius(12.0)
                .fill(c.layer_01)
                .border(1.0, ui::rgb("#f5a524").alpha(0.32))
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .gap(2.0)
                        .child(
                            text(t("Preview bulk edit"))
                                .font(face(11.0, 700.0))
                                .color(c.text_base),
                        )
                        .child(line(
                            format!(
                                "{} {} → {}",
                                tasks.len(),
                                if tasks.len() == 1 { "task" } else { "tasks" },
                                t(ui::status_label(status))
                            ),
                            c.text_muted,
                        ))
                        .child(line(titles.join(", "), c.text_faint)),
                )
                .child(
                    button(k, "bulk-cancel", t("Cancel"), false)
                        .on_press(|s: &mut App| s.tasks.bulk = None),
                )
                .child(button(k, "bulk-apply", t("Apply"), true).on_press(apply)),
        ),
    )
}

/// The footer's bulk controls for the ticked tasks, and Undo after a status change.
pub fn actions(s: &App, k: &Kit, layer: &mut Vec<El>) -> Vec<El> {
    let mut out = Vec::new();
    if !s.tasks.picked.is_empty() {
        out.push(menu(
            s,
            k,
            layer,
            button(k, "bulk-status", t("Change status"), false),
            Menu {
                key: "bulk-status-menu",
                label: t("Change status"),
                choices: ui::STATUSES
                    .iter()
                    .map(|status| (t(ui::status_label(status)).to_owned(), false))
                    .collect(),
                pick: |s, at| {
                    let status = ui::STATUSES[at];
                    if !eligible(&s.store.tasks, &s.tasks.picked, status).is_empty() {
                        s.tasks.bulk = Some(status);
                    }
                },
            },
        ));
        let mut sprints = vec![(t("Backlog").to_owned(), false)];
        sprints.extend(
            s.store
                .sprints
                .iter()
                .map(|sprint| (sprint.name.clone(), false)),
        );
        out.push(menu(
            s,
            k,
            layer,
            button(k, "bulk-sprint", t("Move sprint"), false),
            Menu {
                key: "bulk-sprint-menu",
                label: t("Move sprint"),
                choices: sprints,
                pick: |s, at| {
                    let sprint = at
                        .checked_sub(1)
                        .and_then(|at| s.store.sprints.get(at))
                        .map(|sprint| sprint.id);
                    let ids: Vec<i64> = s.tasks.picked.iter().copied().collect();
                    for id in ids {
                        s.store.write(|connection| {
                            vestra_core::set_task_sprint(connection, id, sprint)
                        });
                    }
                },
            },
        ));
        out.push(
            button(k, "bulk-archive", t("Archive"), false).on_press(|s: &mut App| {
                let ids: Vec<i64> = s.tasks.picked.iter().copied().collect();
                for id in ids {
                    let archived = s
                        .store
                        .write(|connection| vestra_core::archive_task(connection, id));
                    // A task that could not be archived stays ticked for another try.
                    if archived.is_some() {
                        s.tasks.picked.remove(&id);
                    }
                }
            }),
        );
    }
    if !s.tasks.undo.is_empty() {
        out.push(button(k, "bulk-undo", t("Undo last bulk edit"), false).on_press(undo));
    }
    out
}

#[cfg(test)]
#[path = "task_bulk_tests.rs"]
mod tests;
