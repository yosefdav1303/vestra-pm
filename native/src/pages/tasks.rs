//! Today, Tasks and the task dialog.

use chrono::Duration;
use rune::{El, Tx, col, row, text};
use rune_kit::{Button, ButtonVariant, Checkbox, Dialog, Kit, SelectOption, TextArea, TextInput};
use vestra_core::Task;

use crate::i18n::t;
use crate::ui::{self, day_of, is_open};
use crate::{App, select};

pub fn task_row(s: &App, task: &Task, k: &Kit) -> El {
    let c = &k.c;
    let id = task.id;
    let due = task.due_date.and_then(day_of);
    let late = is_open(task) && due.is_some_and(|day| day < ui::today());
    let title = text(task.title.clone())
        .font(k.ty.ui)
        .color(if is_open(task) { c.text_base } else { c.text_faint })
        .grow(1.0)
        .on_press(move |s: &mut App| s.edit_task(id));
    let mut line = row()
        .key(format!("task-{id}"))
        .w_full()
        .h(40.0)
        .px(12.0)
        .gap(12.0)
        .center_y()
        .radius(k.radius.md)
        .fill(c.layer_01)
        .border(1.0, c.border_muted)
        .child(
            Checkbox::new(task.status == "done")
                .label(task.title.clone())
                .hide_label()
                .on_toggle(move |s: &mut App| s.toggle_done(id))
                .build(k),
        )
        .child(title)
        .child(ui::label(s.store.project_name(task.project_id).unwrap_or(t("No project")), k));
    if matches!(task.priority.as_str(), "high" | "urgent") {
        line = line.child(text(ui::priority_label(&task.priority)).font(k.ty.small_medium).color(c.warning.fg));
    }
    if let Some(day) = due {
        line = line.child(
            text(day.format("%d %b").to_string()).font(k.ty.small).color(if late { c.danger.fg } else { c.text_muted }),
        );
    }
    line
}

fn section(s: &App, title: &str, tasks: &[&Task], k: &Kit) -> Option<El> {
    if tasks.is_empty() {
        return None;
    }
    let rows = tasks.iter().fold(col().w_full().gap(4.0), |list, task| list.child(task_row(s, task, k)));
    Some(col().key(format!("section-{title}")).w_full().gap(8.0).child(ui::heading(title, tasks.len(), k)).child(rows))
}

fn sections(s: &App, k: &Kit, mut body: El, groups: Vec<(&str, Vec<&Task>)>, empty: &str) -> El {
    let mut any = false;
    for (title, group) in &groups {
        if let Some(block) = section(s, title, group, k) {
            body = body.child(block);
            any = true;
        }
    }
    if !any && s.store.error.is_none() {
        body = body.child(ui::muted(empty, k));
    }
    body
}

pub fn today_page(s: &App, k: &Kit, body: El) -> El {
    let now = ui::today();
    let due_on = |task: &Task| task.due_date.and_then(day_of);
    let pick = |keep: &dyn Fn(&Task) -> bool| s.store.tasks.iter().filter(|task| keep(task)).collect::<Vec<_>>();
    let groups = vec![
        (t("Overdue"), pick(&|task| is_open(task) && due_on(task).is_some_and(|day| day < now))),
        (t("Due today"), pick(&|task| is_open(task) && due_on(task) == Some(now))),
        (t("In progress"), pick(&|task| task.status == "in_progress" && !due_on(task).is_some_and(|day| day <= now))),
    ];
    sections(s, k, body, groups, t("Nothing due today"))
}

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

fn add_task(s: &mut App, _: &mut Tx) {
    let title = s.new_task.text.trim().to_owned();
    if title.is_empty() {
        return;
    }
    let project = s.project_filter.filter(|id| s.store.projects.iter().any(|project| project.id == *id && project.status != "archived"));
    let made = s.store.write(|connection| {
        vestra_core::create_task(connection, title, String::new(), "medium".into(), project, None)
    });
    if made.is_some() {
        s.new_task = rune::TextEdit::new("");
    }
}

pub fn tasks(s: &App, k: &Kit, layer: &mut Vec<El>, body: El) -> El {
    let filter = s.project_filter.map(|id| id.to_string());
    let top = row()
        .w_full()
        .gap(12.0)
        .center_y()
        .child(
            row().grow(1.0).child(
                TextInput::new(&s.new_task)
                    .placeholder(t("Add a task and press Enter"))
                    .large()
                    .width(None)
                    .on_edit(|s: &mut App| &mut s.new_task)
                    .on_submit(add_task)
                    .build(k),
            ),
        )
        .child(
            select(s, "task-filter", project_options(s, t("All projects")), Some(filter.as_deref().unwrap_or("")), |s, value| {
                s.project_filter = value.parse().ok();
            })
            .build(k, layer),
        );
    let shown = |task: &&Task| s.project_filter.is_none() || task.project_id == s.project_filter;
    let groups = ["in_progress", "todo", "blocked", "done"]
        .into_iter()
        .map(|status| {
            (ui::status_label(status), s.store.tasks.iter().filter(|task| task.status == status).filter(shown).collect())
        })
        .collect();
    sections(s, k, body.child(top), groups, t("No tasks yet"))
}

fn field(name: &str, control: El, k: &Kit) -> El {
    col().w_full().gap(6.0).child(ui::label(name, k)).child(control)
}

fn save(s: &mut App) {
    let Some(detail) = s.detail.take() else { return };
    // Fields this dialog does not edit are sent back as the database holds them now.
    s.store.reload();
    let Some(task) = s.store.task(detail.id) else { return };
    let (owner, estimate, requirement) = (task.owner.clone(), task.estimate.clone(), task.requirement.clone());
    let start = task.start_date;
    let (title, description) = (s.detail_title.text.clone(), s.detail_description.text.clone());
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
    let Some(task) = s.store.task(detail.id) else { return };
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
    let due_text = detail
        .due
        .and_then(day_of)
        .map_or_else(|| t("No due date").to_owned(), |day| day.format("%d %b %Y").to_string());
    let project = detail.project_id.map(|id| id.to_string());
    let sprint = detail.sprint_id.map(|id| id.to_string());
    let mut sprints = vec![SelectOption::new("", t("No sprint"))];
    sprints.extend(s.store.sprints.iter().map(|sprint| SelectOption::new(sprint.id.to_string(), sprint.name.clone())));
    let statuses = ui::STATUSES.iter().map(|status| SelectOption::new(*status, ui::status_label(status))).collect();
    let priorities = ui::PRIORITIES.iter().map(|level| SelectOption::new(*level, ui::priority_label(level))).collect();
    let pickers = row()
        .w_full()
        .gap(16.0)
        .child(field(
            t("Status"),
            select(s, "detail-status", statuses, Some(&task.status), move |s, value| {
                let next = value.to_owned();
                s.store.write(|connection| vestra_core::set_task_status(connection, id, next));
            })
            .build(k, &mut menus),
            k,
        ))
        .child(field(
            t("Priority"),
            select(s, "detail-priority", priorities, Some(&detail.priority), |s, value| {
                if let Some(detail) = &mut s.detail {
                    detail.priority = value.to_owned();
                }
            })
            .build(k, &mut menus),
            k,
        ))
        .child(field(
            t("Project"),
            select(s, "detail-project", project_options(s, t("No project")), Some(project.as_deref().unwrap_or("")), |s, value| {
                if let Some(detail) = &mut s.detail {
                    detail.project_id = value.parse().ok();
                }
            })
            .build(k, &mut menus),
            k,
        ))
        .child(field(
            "Sprint",
            select(s, "detail-sprint", sprints, Some(sprint.as_deref().unwrap_or("")), |s, value| {
                if let Some(detail) = &mut s.detail {
                    detail.sprint_id = value.parse().ok();
                }
            })
            .build(k, &mut menus),
            k,
        ));
    let dates = row()
        .gap(8.0)
        .center_y()
        .child(text(due_text).font(k.ty.ui).color(k.c.text_base).w(120.0))
        .child(due(|| ui::noon(ui::today()), "Today"))
        .child(due(|| ui::noon(ui::today() + Duration::days(1)), t("Tomorrow")))
        .child(due(|| ui::noon(ui::today() + Duration::days(7)), t("Next week")))
        .child(due(|| None, t("Clear")));
    let actions = row()
        .w_full()
        .gap(8.0)
        .center_y()
        .child(
            Button::new(t("Move to trash"))
                .variant(ButtonVariant::Danger)
                .on_press(move |s: &mut App| {
                    if s.store.write(|connection| vestra_core::delete_task(connection, id)).is_some() {
                        s.detail = None;
                    }
                })
                .build(k),
        )
        .child(
            Button::new(t("Archive"))
                .variant(ButtonVariant::Outline)
                .on_press(move |s: &mut App| {
                    if s.store.write(|connection| vestra_core::archive_task(connection, id)).is_some() {
                        s.detail = None;
                    }
                })
                .build(k),
        )
        .child(rune::el().grow(1.0))
        .child(Button::new(t("Save")).variant(ButtonVariant::Submit).on_press(save).build(k));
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
