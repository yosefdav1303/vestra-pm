//! Scrum and Projects.

use rune::{El, Tx, col, row, text};
use rune_kit::{Button, ButtonVariant, Kit, SelectOption, TextInput};
use vestra_core::Task;

use crate::i18n::t;
use crate::ui::{self, is_open};
use crate::{App, select};

fn add_row(
    edit: &rune::TextEdit,
    placeholder: &str,
    access: fn(&mut App) -> &mut rune::TextEdit,
    submit: fn(&mut App, &mut Tx),
    action: &str,
    k: &Kit,
) -> El {
    row()
        .w_full()
        .gap(8.0)
        .center_y()
        .child(
            row().grow(1.0).child(
                TextInput::new(edit)
                    .placeholder(placeholder)
                    .large()
                    .width(None)
                    .on_edit(access)
                    .on_submit(submit)
                    .build(k),
            ),
        )
        .child(
            Button::new(action)
                .variant(ButtonVariant::Outline)
                .on_press_tx(submit)
                .build(k),
        )
}

/// The status a card's button moves it to, following `vestra_core::transition_allowed`.
fn next_status(status: &str) -> &'static str {
    match status {
        "todo" | "blocked" => "in_progress",
        "in_progress" => "done",
        _ => "todo",
    }
}

fn card(s: &App, task: &Task, k: &Kit) -> El {
    let id = task.id;
    let next = next_status(&task.status);
    let mut meta = row()
        .gap(8.0)
        .center_y()
        .child(ui::label(ui::priority_label(&task.priority), k));
    if let Some(project) = s.store.project_name(task.project_id) {
        meta = meta.child(ui::label(project, k));
    }
    ui::card(k)
        .key(format!("card-{id}"))
        .w_full()
        .padding(12.0)
        .gap(8.0)
        .child(
            text(task.title.clone())
                .font(k.ty.ui)
                .color(k.c.text_base)
                .wrap()
                .on_press(move |s: &mut App| s.edit_task(id)),
        )
        .child(meta)
        .child(
            row().child(
                Button::new(format!("→ {}", ui::status_label(next)))
                    .variant(ButtonVariant::GhostMuted)
                    .on_press(move |s: &mut App| {
                        s.store.write(|connection| {
                            vestra_core::set_task_status(connection, id, next.into())
                        });
                    })
                    .build(k),
            ),
        )
}

fn add_sprint(s: &mut App, _: &mut Tx) {
    let name = s.new_sprint.text.trim().to_owned();
    if name.is_empty() {
        return;
    }
    if let Some(sprint) = s
        .store
        .write(|connection| vestra_core::create_sprint(connection, name, String::new(), None))
    {
        s.sprint = Some(sprint.id);
        s.new_sprint = rune::TextEdit::new("");
    }
}

pub fn scrum(s: &App, k: &Kit, layer: &mut Vec<El>, body: El) -> El {
    let body = body.child(add_row(
        &s.new_sprint,
        t("New sprint name"),
        |s| &mut s.new_sprint,
        add_sprint,
        t("Add sprint"),
        k,
    ));
    let Some(sprint) = s
        .sprint
        .and_then(|id| s.store.sprints.iter().find(|sprint| sprint.id == id))
        .or(s.store.sprints.first())
    else {
        return body.child(ui::muted(t("No sprints yet"), k));
    };
    let sprint_id = sprint.id;
    let current = sprint_id.to_string();
    let options = s
        .store
        .sprints
        .iter()
        .map(|sprint| SelectOption::new(sprint.id.to_string(), sprint.name.clone()))
        .collect();
    let in_sprint: Vec<&Task> = s
        .store
        .tasks
        .iter()
        .filter(|task| task.status != "cancelled" && task.sprint_id == Some(sprint_id))
        .collect();
    let done = in_sprint
        .iter()
        .filter(|task| task.status == "done")
        .count();
    let head = row()
        .w_full()
        .gap(16.0)
        .center_y()
        .child(
            select(s, "sprint", options, Some(&current), |s, value| {
                s.sprint = value.parse().ok()
            })
            .build(k, layer),
        )
        .child(ui::label(
            format!("{done}/{} {}", in_sprint.len(), t("tasks done")),
            k,
        ))
        .child(row().grow(1.0).child(ui::bar(done, in_sprint.len(), k)));
    let mut columns = row().w_full().gap(12.0).equal_columns(ui::STATUSES.len());
    for status in ui::STATUSES {
        let cards: Vec<&&Task> = in_sprint
            .iter()
            .filter(|task| task.status == status)
            .collect();
        let mut column = col()
            .key(format!("column-{status}"))
            .min_w(0.0)
            .gap(8.0)
            .child(
                row()
                    .gap(8.0)
                    .center_y()
                    .child(
                        rune::el()
                            .size(8.0, 8.0)
                            .radius(4.0)
                            .fill(ui::status_color(status, k)),
                    )
                    .child(ui::heading(ui::status_label(status), cards.len(), k)),
            );
        if cards.is_empty() {
            column = column.child(ui::label(t("Nothing here"), k));
        }
        columns = columns.child(
            cards
                .into_iter()
                .fold(column, |column, task| column.child(card(s, task, k))),
        );
    }
    let backlog: Vec<&Task> = s
        .store
        .tasks
        .iter()
        .filter(|task| task.sprint_id.is_none() && is_open(task))
        .collect();
    let mut list = col().w_full().gap(4.0);
    for task in &backlog {
        let id = task.id;
        list = list.child(
            row()
                .key(format!("backlog-{id}"))
                .w_full()
                .h(40.0)
                .px(12.0)
                .gap(12.0)
                .center_y()
                .radius(k.radius.md)
                .fill(k.c.layer_01)
                .border(1.0, k.c.border_muted)
                .child(
                    text(task.title.clone())
                        .font(k.ty.ui)
                        .color(k.c.text_base)
                        .grow(1.0)
                        .on_press(move |s: &mut App| s.edit_task(id)),
                )
                .child(
                    Button::new(format!("→ {}", sprint.name))
                        .variant(ButtonVariant::GhostMuted)
                        .on_press(move |s: &mut App| {
                            s.store.write(|connection| {
                                vestra_core::set_task_sprint(connection, id, Some(sprint_id))
                            });
                        })
                        .build(k),
                ),
        );
    }
    let mut body = body.child(head).child(columns);
    if !backlog.is_empty() {
        body = body.child(
            col()
                .w_full()
                .gap(8.0)
                .child(ui::heading(t("Backlog"), backlog.len(), k))
                .child(list),
        );
    }
    body
}

fn add_project(s: &mut App, _: &mut Tx) {
    let name = s.new_project.text.trim().to_owned();
    if name.is_empty() {
        return;
    }
    if s.store
        .write(|connection| vestra_core::create_project(connection, name, String::new(), None))
        .is_some()
    {
        s.new_project = rune::TextEdit::new("");
    }
}

fn project_status_label(status: &str) -> &'static str {
    match status {
        "planned" => t("Planned"),
        "paused" => t("Paused"),
        "done" => t("Done"),
        _ => t("Active"),
    }
}

pub fn projects(s: &App, k: &Kit, layer: &mut Vec<El>, body: El) -> El {
    let mut body = body.child(add_row(
        &s.new_project,
        t("New project name"),
        |s| &mut s.new_project,
        add_project,
        t("Add project"),
        k,
    ));
    let live: Vec<_> = s
        .store
        .projects
        .iter()
        .filter(|project| project.status != "archived")
        .collect();
    if live.is_empty() && s.store.error.is_none() {
        return body.child(ui::muted(t("No projects yet"), k));
    }
    for project in live {
        let id = project.id;
        let tasks: Vec<&Task> = s
            .store
            .tasks
            .iter()
            .filter(|task| task.status != "cancelled" && task.project_id == Some(id))
            .collect();
        let done = tasks.iter().filter(|task| task.status == "done").count();
        let statuses = ["planned", "active", "paused", "done"]
            .iter()
            .map(|status| SelectOption::new(*status, project_status_label(status)))
            .collect();
        let head = row()
            .w_full()
            .gap(12.0)
            .center_y()
            .child(
                rune::el()
                    .size(10.0, 10.0)
                    .radius(5.0)
                    .fill(rune::color::hex(&project.color).unwrap_or(k.c.icon_faint)),
            )
            .child(
                text(project.name.clone())
                    .font(k.ty.ui_medium)
                    .color(k.c.text_base)
                    .grow(1.0),
            )
            .child(
                select(
                    s,
                    &format!("project-status-{id}"),
                    statuses,
                    Some(&project.status),
                    move |s, value| {
                        let status = value.to_owned();
                        s.store.write(|connection| {
                            vestra_core::set_project_status(connection, id, status)
                        });
                    },
                )
                .build(k, layer),
            )
            .child(
                Button::new(t("Archive"))
                    .variant(ButtonVariant::GhostMuted)
                    .on_press(move |s: &mut App| {
                        s.store
                            .write(|connection| vestra_core::archive_project(connection, id));
                    })
                    .build(k),
            );
        let mut block = ui::card(k)
            .key(format!("project-{id}"))
            .w_full()
            .padding(16.0)
            .gap(12.0)
            .child(head);
        if !project.description.is_empty() {
            block = block.child(
                text(project.description.clone())
                    .font(k.ty.ui)
                    .color(k.c.text_muted)
                    .wrap(),
            );
        }
        body = body.child(block.child(ui::bar(done, tasks.len(), k)).child(ui::label(
            format!("{done}/{} {}", tasks.len(), t("tasks done")),
            k,
        )));
    }
    body
}
