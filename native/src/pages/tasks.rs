//! Today, Tasks and the task dialog.

use chrono::Duration;
use rune::{El, col, row, text};
use rune_kit::{Button, ButtonVariant, Dialog, Kit, SelectOption, TextArea, TextInput};

use crate::i18n::t;
use crate::ui::{self, day_of};
use crate::{App, select};

pub fn project_options(s: &App, none: &'static str) -> Vec<SelectOption> {
    let mut options = vec![SelectOption::new("", none)];
    options.extend(
        s.store
            .projects
            .iter()
            .filter(|project| project.status != "archived")
            .map(|project| SelectOption::new(project.id.to_string(), project.name.clone())),
    );
    options
}

fn field(name: &str, control: El, k: &Kit) -> El {
    col()
        .w_full()
        .gap(6.0)
        .child(ui::label(name, k))
        .child(control)
}

fn save(s: &mut App) {
    let Some(detail) = s.detail.take() else {
        return;
    };
    // Fields this dialog does not edit are sent back as the database holds them now.
    s.store.reload();
    let Some(task) = s.store.task(detail.id) else {
        return;
    };
    let (owner, estimate, requirement) = (
        task.owner.clone(),
        task.estimate.clone(),
        task.requirement.clone(),
    );
    let start = task.start_date;
    let (title, description) = (
        s.detail_title.text.clone(),
        s.detail_description.text.clone(),
    );
    let saved = s.store.write(|connection| {
        vestra_core::update_task(
            connection,
            detail.id,
            title,
            description,
            detail.priority.clone(),
            owner,
            estimate,
            requirement,
            detail.project_id,
            detail.sprint_id,
            detail.due,
            start,
            None,
        )
    });
    if saved.is_none() {
        s.detail = Some(detail);
    }
}

pub fn detail_dialog(s: &App, k: &Kit, layer: &mut Vec<El>) {
    let Some(detail) = &s.detail else { return };
    let Some(task) = s.store.task(detail.id) else {
        return;
    };
    let id = detail.id;
    // Menus join the layer after the dialog so they draw above it.
    let mut menus = Vec::new();
    let due = |pick: fn() -> Option<i64>, name: &'static str| {
        Button::new(name)
            .variant(ButtonVariant::Outline)
            .on_press(move |s: &mut App| {
                if let Some(detail) = &mut s.detail {
                    detail.due = pick();
                }
            })
            .build(k)
            .key(name)
    };
    let due_text = detail.due.and_then(day_of).map_or_else(
        || t("No due date").to_owned(),
        |day| day.format("%d %b %Y").to_string(),
    );
    let project = detail.project_id.map(|id| id.to_string());
    let sprint = detail.sprint_id.map(|id| id.to_string());
    let mut sprints = vec![SelectOption::new("", t("No sprint"))];
    sprints.extend(
        s.store
            .sprints
            .iter()
            .map(|sprint| SelectOption::new(sprint.id.to_string(), sprint.name.clone())),
    );
    // The current status and the ones it can move to, so no choice fails on save.
    let statuses = ["todo", "in_progress", "blocked", "done", "cancelled"]
        .iter()
        .filter(|status| {
            **status == task.status || vestra_core::transition_allowed(&task.status, status)
        })
        .filter(|status| **status != "cancelled" || task.status == "cancelled")
        .map(|status| SelectOption::new(*status, ui::status_label(status)))
        .collect();
    let priorities = ui::PRIORITIES
        .iter()
        .map(|level| SelectOption::new(*level, ui::priority_label(level)))
        .collect();
    let shared = |field: El| field.grow(1.0).w(0.0).min_w(0.0);
    let pickers = row()
        .w_full()
        .gap(16.0)
        .child(shared(field(
            t("Status"),
            select(
                s,
                "detail-status",
                statuses,
                Some(&task.status),
                move |s, value| {
                    let next = value.to_owned();
                    s.store
                        .write(|connection| vestra_core::set_task_status(connection, id, next));
                },
            )
            .build(k, &mut menus),
            k,
        )))
        .child(shared(field(
            t("Priority"),
            select(
                s,
                "detail-priority",
                priorities,
                Some(&detail.priority),
                |s, value| {
                    if let Some(detail) = &mut s.detail {
                        detail.priority = value.to_owned();
                    }
                },
            )
            .build(k, &mut menus),
            k,
        )));
    let placing = row()
        .w_full()
        .gap(16.0)
        .child(shared(field(
            t("Project"),
            select(
                s,
                "detail-project",
                project_options(s, t("No project")),
                Some(project.as_deref().unwrap_or("")),
                |s, value| {
                    if let Some(detail) = &mut s.detail {
                        detail.project_id = value.parse().ok();
                    }
                },
            )
            .build(k, &mut menus),
            k,
        )))
        .child(shared(field(
            "Sprint",
            select(
                s,
                "detail-sprint",
                sprints,
                Some(sprint.as_deref().unwrap_or("")),
                |s, value| {
                    if let Some(detail) = &mut s.detail {
                        detail.sprint_id = value.parse().ok();
                    }
                },
            )
            .build(k, &mut menus),
            k,
        )));
    let dates = row()
        .gap(8.0)
        .center_y()
        .child(text(due_text).font(k.ty.ui).color(k.c.text_base).w(120.0))
        .child(due(|| ui::noon(ui::today()), "Today"))
        .child(due(
            || ui::noon(ui::today() + Duration::days(1)),
            t("Tomorrow"),
        ))
        .child(due(
            || ui::noon(ui::today() + Duration::days(7)),
            t("Next week"),
        ))
        .child(due(|| None, t("Clear")));
    let actions = row()
        .w_full()
        .gap(8.0)
        .center_y()
        .child(
            Button::new(t("Move to trash"))
                .variant(ButtonVariant::Danger)
                .on_press(move |s: &mut App| {
                    if s.store
                        .write(|connection| vestra_core::delete_task(connection, id))
                        .is_some()
                    {
                        s.detail = None;
                    }
                })
                .build(k),
        )
        .child(
            Button::new(t("Archive"))
                .variant(ButtonVariant::Outline)
                .on_press(move |s: &mut App| {
                    if s.store
                        .write(|connection| vestra_core::archive_task(connection, id))
                        .is_some()
                    {
                        s.detail = None;
                    }
                })
                .build(k),
        )
        .child(rune::el().grow(1.0))
        .child(
            Button::new(t("Save"))
                .variant(ButtonVariant::Submit)
                .on_press(save)
                .build(k),
        );
    let form = col()
        .w_full()
        .padding(16.0)
        .gap(16.0)
        .child(field(
            t("Title"),
            TextInput::new(&s.detail_title)
                .large()
                .width(None)
                .on_edit(|s: &mut App| &mut s.detail_title)
                .build(k),
            k,
        ))
        .child(field(
            t("Description"),
            TextArea::new(&s.detail_description)
                .on_edit(|s: &mut App| &mut s.detail_description)
                .build(k),
            k,
        ))
        .child(pickers)
        .child(placing)
        .child(field(t("Due date"), dates, k))
        .child(actions);
    Dialog::new("task-detail", t("Edit task"))
        .width(640.0)
        .fit()
        .open(true)
        .on_close(|s: &mut App| {
            s.detail = None;
            s.open = None;
        })
        .child(form)
        .build(k, layer);
    layer.append(&mut menus);
}
