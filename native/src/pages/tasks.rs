//! Today, Tasks and the task dialog.

use chrono::Duration;
use rune::{El, Tx, col, el, row, text};
use rune_kit::{Button, ButtonVariant, Checkbox, Dialog, Kit, SelectOption, TextArea, TextInput};
use vestra_core::Task;

use crate::i18n::t;
use crate::ui::{self, day_of, is_open};
use crate::{App, select};

/// The table's columns after the task's name, as the desktop app's task table.
const COLUMNS: [(&str, f32); 5] = [
    ("Status", 130.0),
    ("Priority", 96.0),
    ("Due", 84.0),
    ("Owner", 96.0),
    ("Estimate", 84.0),
];

fn chip(words: &str, ink: rune::Color, k: &Kit) -> El {
    row()
        .h(19.0)
        .px(7.0)
        .gap(4.0)
        .center()
        .radius(9.5)
        .fill(ink.alpha(0.14))
        .child(
            text(words.to_owned())
                .font(rune::TextStyle::new(10.5, 650.0))
                .color(ink),
        )
        .key(words.to_owned())
        .border(0.0, k.c.border_muted)
}

fn cell(width: f32, inner: El) -> El {
    row().w(width).h_full().px(10.0).center_y().child(inner)
}

fn head(k: &Kit) -> El {
    let name = |words: &'static str| {
        text(t(words))
            .font(rune::TextStyle::new(11.0, 650.0))
            .color(k.c.text_muted)
    };
    let mut line = row()
        .w_full()
        .h(30.0)
        .center_y()
        .border_sides([1.0, 0.0, 1.0, 0.0], k.c.border_muted)
        .child(el().w(34.0))
        .child(cell(84.0, name("ID")))
        .child(cell(0.0, name("Task")).grow(1.0));
    for (words, width) in COLUMNS {
        line = line.child(cell(width, name(words)));
    }
    line
}

pub fn task_row(_: &App, task: &Task, k: &Kit) -> El {
    let c = &k.c;
    let id = task.id;
    let due = task.due_date.and_then(day_of);
    let late = is_open(task) && due.is_some_and(|day| day < ui::today());
    let plain = |words: String, ink| {
        text(words)
            .font(rune::TextStyle::new(12.0, 400.0))
            .color(ink)
    };
    let or_dash = |words: &str| {
        plain(
            if words.is_empty() {
                "—".into()
            } else {
                words.to_owned()
            },
            c.text_muted,
        )
    };
    let code = if task.requirement.is_empty() {
        format!("TSK-{id:03}")
    } else {
        task.requirement.clone()
    };
    let title = text(task.title.clone())
        .font(rune::TextStyle::new(12.5, 700.0))
        .color(if is_open(task) {
            c.text_base
        } else {
            c.text_faint
        })
        .on_press(move |s: &mut App| s.edit_task(id));
    let priority = match task.priority.as_str() {
        "urgent" => c.danger.fg,
        "high" => c.warning.fg,
        _ => c.info.fg,
    };
    row()
        .key(format!("task-{id}"))
        .w_full()
        .h(34.0)
        .center_y()
        .hover_fill(c.hover)
        .border_sides([0.0, 0.0, 1.0, 0.0], c.border_muted)
        .child(
            row().w(34.0).center().child(
                Checkbox::new(task.status == "done")
                    .label(task.title.clone())
                    .hide_label()
                    .on_toggle(move |s: &mut App| s.toggle_done(id))
                    .build(k),
            ),
        )
        .child(cell(84.0, plain(code, c.text_muted)))
        .child(cell(0.0, title).grow(1.0))
        .child(cell(
            COLUMNS[0].1,
            chip(
                ui::status_label(&task.status),
                ui::status_color(&task.status, k),
                k,
            ),
        ))
        .child(cell(
            COLUMNS[1].1,
            chip(ui::priority_label(&task.priority), priority, k),
        ))
        .child(cell(
            COLUMNS[2].1,
            plain(
                due.map_or("—".into(), |day| day.format("%-d %b").to_string()),
                if late { c.danger.fg } else { c.text_muted },
            ),
        ))
        .child(cell(COLUMNS[3].1, or_dash(&task.owner)))
        .child(cell(COLUMNS[4].1, or_dash(&task.estimate)))
}

fn section(s: &App, title: &str, tasks: &[&Task], k: &Kit) -> Option<El> {
    if tasks.is_empty() {
        return None;
    }
    // A group's own line: its name and how many tasks it holds.
    let group = row()
        .w_full()
        .h(32.0)
        .px(10.0)
        .gap(8.0)
        .center_y()
        .fill(k.c.hover)
        .border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_muted)
        .child(
            text(title.to_owned())
                .font(rune::TextStyle::new(11.5, 700.0))
                .color(k.c.text_base),
        )
        .child(
            text(tasks.len().to_string())
                .font(rune::TextStyle::new(11.5, 600.0))
                .color(k.c.text_muted),
        );
    let rows = tasks
        .iter()
        .fold(col().w_full().child(group), |list, task| {
            list.child(task_row(s, task, k))
        });
    Some(rows.key(format!("section-{title}")))
}

fn sections(s: &App, k: &Kit, mut body: El, groups: Vec<(&str, Vec<&Task>)>, empty: &str) -> El {
    let mut table = col().w_full().child(head(k));
    let mut any = false;
    for (title, group) in &groups {
        if let Some(block) = section(s, title, group, k) {
            table = table.child(block);
            any = true;
        }
    }
    if any {
        // Narrower than its columns, the table scrolls sideways instead of losing them.
        return body.child(
            row()
                .w_full()
                .scroll_x()
                .child(table.grow(1.0).min_w(760.0)),
        );
    }
    if s.store.error.is_none() {
        body = body.child(ui::muted(empty, k));
    }
    body
}

pub fn today_page(s: &App, k: &Kit, body: El) -> El {
    let now = ui::today();
    let due_on = |task: &Task| task.due_date.and_then(day_of);
    let pick = |keep: &dyn Fn(&Task) -> bool| {
        s.store
            .tasks
            .iter()
            .filter(|task| keep(task))
            .collect::<Vec<_>>()
    };
    let groups = vec![
        (
            t("Overdue"),
            pick(&|task| is_open(task) && due_on(task).is_some_and(|day| day < now)),
        ),
        (
            t("Due today"),
            pick(&|task| is_open(task) && due_on(task) == Some(now)),
        ),
        (
            t("In progress"),
            pick(&|task| {
                task.status == "in_progress" && !due_on(task).is_some_and(|day| day <= now)
            }),
        ),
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
    let project = s.project_filter.filter(|id| {
        s.store
            .projects
            .iter()
            .any(|project| project.id == *id && project.status != "archived")
    });
    let made = s.store.write(|connection| {
        vestra_core::create_task(
            connection,
            title,
            String::new(),
            "medium".into(),
            project,
            None,
        )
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
            row()
                .grow(1.0)
                .h(36.0)
                .center_y()
                .radius(12.0)
                .fill(ui::rgb("#171a21"))
                .border(1.0, k.c.border_muted)
                .child(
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
            select(
                s,
                "task-filter",
                project_options(s, t("All projects")),
                Some(filter.as_deref().unwrap_or("")),
                |s, value| {
                    s.project_filter = value.parse().ok();
                },
            )
            .build(k, layer),
        );
    let shown = |task: &&Task| s.project_filter.is_none() || task.project_id == s.project_filter;
    // Grouped by project, as the desktop app's default view, with done tasks in a group of their own.
    let open = |task: &&Task| matches!(task.status.as_str(), "todo" | "in_progress" | "blocked");
    let mut groups: Vec<(&str, Vec<&Task>)> = s
        .store
        .projects
        .iter()
        .map(|project| {
            (
                project.name.as_str(),
                s.store
                    .tasks
                    .iter()
                    .filter(open)
                    .filter(shown)
                    .filter(|task| task.project_id == Some(project.id))
                    .collect(),
            )
        })
        .collect();
    groups.insert(
        0,
        (
            t("No project"),
            s.store
                .tasks
                .iter()
                .filter(open)
                .filter(shown)
                .filter(|task| task.project_id.is_none())
                .collect(),
        ),
    );
    groups.push((
        t("Done"),
        s.store
            .tasks
            .iter()
            .filter(|task| task.status == "done")
            .filter(shown)
            .collect(),
    ));
    sections(s, k, body.child(top), groups, t("No tasks yet"))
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
