//! Task editor anchored to the right edge of the workspace.

use chrono::{Datelike, Local, NaiveDate, TimeZone};
use rune::{El, Key, KeyEvent, TextEdit, Tx, col, el, row, text};
use rune_kit::{
    Button, ButtonVariant, DateField, DateValue, Kit, SelectOption, TextArea, TextInput,
};
use vestra_core::{Task, TaskComment};

use super::project_options;
use crate::i18n::t;
use crate::ui::{self, day_of};
use crate::{App, select};

const STATUSES: [&str; 4] = ["todo", "in_progress", "blocked", "done"];
const REPEATS: [(&str, &str); 5] = [
    ("", "Does not repeat"),
    ("daily", "Daily"),
    ("weekdays", "Weekdays"),
    ("weekly", "Weekly"),
    ("monthly", "Monthly"),
];

/// The typed fields of the open task, and what was read for it.
#[derive(Default)]
pub struct Edits {
    original: Task,
    pub start: rune_kit::DateFieldState,
    pub due: rune_kit::DateFieldState,
    pub owner: TextEdit,
    pub estimate: TextEdit,
    pub duration: TextEdit,
    pub due_time: TextEdit,
    pub status: String,
    pub recurrence: String,
    pub requirement: TextEdit,
    pub custom: TextEdit,
    pub subtask: TextEdit,
    pub comment: TextEdit,
    pub comments: Vec<TaskComment>,
}

fn date_value(timestamp: Option<i64>) -> Option<DateValue> {
    let day = timestamp.and_then(day_of)?;
    DateValue::new(day.year(), day.month() as u8, day.day() as u8)
}

fn naive_date(value: DateValue) -> Option<NaiveDate> {
    NaiveDate::from_ymd_opt(value.year(), value.month().into(), value.day().into())
}

/// Clearing the date clears the timestamp. A new date keeps the local time.
pub fn picked_date(value: Option<DateValue>, before: Option<i64>) -> Option<i64> {
    let day = value.and_then(naive_date)?;
    super::planning::on_date(day, before)
}

/// `client: Acme` lines for a custom fields object.
pub fn custom_lines(json: &str) -> String {
    let Ok(serde_json::Value::Object(map)) = serde_json::from_str(json) else {
        return String::new();
    };
    map.iter()
        .map(|(key, value)| match value {
            serde_json::Value::String(words) => format!("{key}: {words}"),
            other => format!("{key}: {other}"),
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// The custom fields object for `client: Acme` lines; lines without a key are dropped.
pub fn custom_json(lines: &str) -> String {
    let map: serde_json::Map<String, serde_json::Value> = lines
        .lines()
        .filter_map(|line| line.split_once(':'))
        .map(|(key, value)| (key.trim().to_owned(), value.trim().into()))
        .filter(|(key, _)| !key.is_empty())
        .collect();
    serde_json::Value::Object(map).to_string()
}

/// A start after the due date moves the due date to it.
pub fn ordered(start: Option<i64>, due: Option<i64>) -> (Option<i64>, Option<i64>) {
    match (start, due) {
        (Some(from), Some(to)) if from > to => (start, start),
        _ => (start, due),
    }
}

pub fn edits(s: &App, task: &Task) -> Edits {
    Edits {
        original: task.clone(),
        start: rune_kit::DateFieldState::new(date_value(task.start_date)),
        due: rune_kit::DateFieldState::new(date_value(task.due_date)),
        owner: TextEdit::new(task.owner.clone()),
        estimate: TextEdit::new(
            super::estimate::points(&task.estimate)
                .map(|v| v.to_string())
                .unwrap_or_default(),
        ),
        duration: TextEdit::new(
            super::estimate::duration(task)
                .map(|v| v.to_string())
                .unwrap_or_default(),
        ),
        due_time: TextEdit::new(
            task.due_date
                .map(super::calendar::clock)
                .unwrap_or_else(|| "12:00".into()),
        ),
        status: task.status.clone(),
        recurrence: task.recurrence.clone(),
        requirement: TextEdit::new(task.requirement.clone()),
        custom: TextEdit::new(custom_lines(&task.custom_fields)),
        comments: s.store.comments(task.id),
        ..Edits::default()
    }
}

/// Writes the dialog's fields. An empty title keeps the task's own.
pub(super) fn save(s: &mut App) -> bool {
    let Some(detail) = &s.detail else {
        return true;
    };
    let id = detail.id;
    let task = &s.edits.original;
    let title = match s.detail_title.text.trim() {
        "" => task.title.clone(),
        typed => typed.to_owned(),
    };
    let duration = super::estimate::minutes(&s.edits.duration.text);
    let points = s.edits.estimate.text.trim();
    if (!s.edits.duration.text.trim().is_empty() && duration.is_none())
        || (!points.is_empty() && super::estimate::points(points).is_none())
    {
        s.store.error = Some(t("Enter numeric points and a duration in minutes or hours.").into());
        return false;
    }
    let status = (s.edits.status != task.status).then(|| s.edits.status.clone());
    let recurrence = (s.edits.recurrence != task.recurrence).then(|| s.edits.recurrence.clone());
    let start = picked_date(s.edits.start.value(), task.start_date);
    let mut due = picked_date(s.edits.due.value(), task.due_date);
    if let Some(day) = s.edits.due.value().and_then(naive_date) {
        if due.map(super::calendar::clock).as_deref() != Some(s.edits.due_time.text.trim()) {
            due = super::planning::at(day, &s.edits.due_time.text);
        }
        if due.is_none() {
            s.store.error = Some(t("Enter a valid date and time (HH:MM).").into());
            return false;
        }
    }
    if s.edits.start.value().is_some() && start.is_none() {
        s.store.error = Some(t("Invalid local time").into());
        return false;
    }
    let (start, due) = if start == task.start_date && due != task.due_date {
        (start, due)
    } else {
        ordered(start, due)
    };
    let custom = custom_json(&s.edits.custom.text);
    let custom_changed = custom_lines(&task.custom_fields) != custom_lines(&custom);
    let description = s.detail_description.text.clone();
    let (priority, project, sprint) =
        (detail.priority.clone(), detail.project_id, detail.sprint_id);
    let (owner, estimate, requirement) = (
        s.edits.owner.text.clone(),
        super::estimate::stored_estimate(&task.estimate, points, duration),
        s.edits.requirement.text.clone(),
    );
    s.store
        .write(|db| {
            let tx = db.transaction().map_err(|e| e.to_string())?;
            if vestra_core::get_task(&tx, id)? != *task {
                return Err(t("Task changed. Review it again.").to_owned());
            }
            let connection = &tx;
            vestra_core::update_task(
                connection,
                id,
                title,
                description,
                priority,
                owner,
                estimate,
                requirement,
                project,
                sprint,
                due,
                start,
                None,
            )?;
            if custom_changed {
                vestra_core::set_task_custom_fields(connection, id, custom)?;
            }
            connection
                .execute(
                    "UPDATE tasks SET duration_minutes=?1 WHERE id=?2",
                    rusqlite::params![duration, id],
                )
                .map_err(|e| e.to_string())?;
            if let Some(value) = recurrence {
                vestra_core::set_task_recurrence(connection, id, value)?;
            }
            if let Some(value) = status {
                vestra_core::set_status_in(&tx, id, value)?;
            }
            tx.commit().map_err(|e| e.to_string())
        })
        .is_some()
}

fn close(s: &mut App) {
    if save(s) {
        s.detail = None;
        s.open = None;
    }
}

fn add_subtask(s: &mut App, _: &mut Tx) {
    let Some(id) = s.detail.as_ref().map(|detail| detail.id) else {
        return;
    };
    let title = s.edits.subtask.text.clone();
    if s.store
        .write(|connection| vestra_core::create_subtask(connection, id, title))
        .is_some()
    {
        s.edits.subtask = TextEdit::new("");
    }
}

fn post(s: &mut App, _: &mut Tx) {
    let Some(id) = s.detail.as_ref().map(|detail| detail.id) else {
        return;
    };
    let body = s.edits.comment.text.clone();
    if body.trim().is_empty() {
        return;
    }
    if s.store
        .write(|connection| vestra_core::add_task_comment(connection, id, body))
        .is_some()
    {
        s.edits.comment = TextEdit::new("");
        s.edits.comments = s.store.comments(id);
    }
}

fn field(name: &str, control: El, k: &Kit) -> El {
    col()
        .grow(1.0)
        .w(0.0)
        .min_w(0.0)
        .gap(6.0)
        .child(ui::label(name, k))
        .child(control)
}

fn pair(left: El, right: El) -> El {
    row().w_full().gap(12.0).child(left).child(right)
}

fn chip(words: String, k: &Kit) -> El {
    row()
        .h(20.0)
        .px(8.0)
        .center_y()
        .radius(10.0)
        .fill(k.c.hover)
        .child(
            text(words)
                .font(rune::TextStyle::new(9.5, 700.0))
                .color(k.c.text_muted),
        )
}

fn subtasks(s: &App, task: &Task, k: &Kit) -> El {
    let children: Vec<&Task> = s
        .store
        .tasks
        .iter()
        .filter(|item| item.parent_id == Some(task.id) && item.status != "cancelled")
        .collect();
    let done = children.iter().filter(|item| item.status == "done").count();
    let mut list = col().w_full().gap(4.0);
    for item in &children {
        let (id, finished) = (item.id, item.status == "done");
        list = list.child(
            row()
                .w_full()
                .gap(8.0)
                .center_y()
                .child(
                    el().key(format!("subtask-{id}"))
                        .size(14.0, 14.0)
                        .radius(7.0)
                        .border(
                            1.0,
                            if finished {
                                ui::rgb("#34d399")
                            } else {
                                k.c.text_faint
                            },
                        )
                        .fill(if finished {
                            ui::rgb("#34d399")
                        } else {
                            rune::Color::TRANSPARENT
                        })
                        .role("checkbox")
                        .label(item.title.clone())
                        .on_press(move |s: &mut App| {
                            let next = if finished { "todo" } else { "done" }.to_owned();
                            s.store.write(|connection| {
                                vestra_core::set_task_status(connection, id, next)
                            });
                        }),
                )
                .child(
                    text(item.title.clone())
                        .font(k.ty.ui)
                        .color(if finished {
                            k.c.text_faint
                        } else {
                            k.c.text_base
                        })
                        .grow(1.0)
                        .min_w(0.0)
                        .truncate(),
                ),
        );
    }
    if children.is_empty() {
        list = list.child(ui::muted(t("No subtasks yet"), k));
    }
    col()
        .w_full()
        .gap(8.0)
        .child(
            row()
                .w_full()
                .gap(8.0)
                .center_y()
                .child(ui::label(t("Subtasks"), k))
                .child(ui::muted(format!("{done}/{}", children.len()), k)),
        )
        .child(list)
        .child(
            row()
                .w_full()
                .gap(8.0)
                .center_y()
                .child(
                    TextInput::new(&s.edits.subtask)
                        .width(None)
                        .placeholder(t("Add subtask"))
                        .on_edit(|s: &mut App| &mut s.edits.subtask)
                        .on_submit(add_subtask)
                        .build(k)
                        .key("detail-subtask")
                        .grow(1.0)
                        .min_w(0.0),
                )
                .child(
                    Button::new(t("Add"))
                        .variant(ButtonVariant::Outline)
                        .on_press_tx(add_subtask)
                        .build(k)
                        .key("detail-subtask-add"),
                ),
        )
}

fn moves(s: &App, task: &Task, k: &Kit) -> El {
    let mut chips = row().w_full().gap(6.0).wrap();
    for status in STATUSES {
        let active = s.edits.status == status;
        let allowed = active
            || task.status == status
            || vestra_core::transition_allowed(&task.status, status);
        let mut button = row()
            .key(format!("detail-move-{status}"))
            .h(28.0)
            .px(10.0)
            .center_y()
            .radius(7.0)
            .border(
                1.0,
                if active {
                    k.c.text_muted
                } else {
                    k.c.border_muted
                },
            )
            .role("button")
            .label(ui::status_label(status))
            .child(
                text(ui::status_label(status))
                    .font(rune::TextStyle::new(12.0, 600.0))
                    .color(if active {
                        k.c.text_base
                    } else if allowed {
                        k.c.text_muted
                    } else {
                        k.c.text_faint
                    }),
            );
        if active {
            button = button.fill(k.c.hover);
        } else if allowed {
            button = button
                .focusable(true)
                .press_on_return()
                .hover_fill(k.c.hover)
                .on_press(move |s: &mut App| s.edits.status = status.to_owned());
        }
        chips = chips.child(button);
    }
    chips
}

fn comments(s: &App, k: &Kit) -> El {
    let mut list = col()
        .key("detail-comments")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .gap(8.0)
        .scroll(rune::ScrollSpec::default());
    if s.edits.comments.is_empty() {
        list = list.child(
            ui::muted(
                t("No comments yet. Write progress, blockers, or decisions here."),
                k,
            )
            .w_full()
            .wrap(),
        );
    }
    for comment in &s.edits.comments {
        let activity = comment.kind == "activity";
        let mut when = Local
            .timestamp_opt(comment.created_at, 0)
            .single()
            .map(|at| at.format("%d %b, %H:%M").to_string())
            .unwrap_or_default();
        if activity {
            when = format!("{when} · {}", t("Activity"));
        }
        list = list.child(
            col()
                .w_full()
                .padding(10.0)
                .gap(4.0)
                .radius(8.0)
                .border(1.0, k.c.border_muted)
                .fill(if activity { k.c.hover } else { k.c.layer_01 })
                .child(
                    text(comment.body.clone())
                        .font(k.ty.ui)
                        .color(k.c.text_base)
                        .wrap(),
                )
                .child(ui::muted(when, k)),
        );
    }
    col()
        .w_full()
        .h(325.)
        .padding(16.0)
        .gap(12.0)
        .child(
            row()
                .gap(8.0)
                .center_y()
                .child(ui::label(t("Comments"), k))
                .child(ui::muted(s.edits.comments.len().to_string(), k)),
        )
        .child(list)
        .child(
            TextArea::new(&s.edits.comment)
                .rows(2)
                .placeholder(t("Write a progress comment…"))
                .on_edit(|s: &mut App| &mut s.edits.comment)
                .on_key(|s: &mut App, key: &KeyEvent, tx: &mut Tx| {
                    let posts = key.key == Key::Enter && !key.mods.shift;
                    if posts {
                        post(s, tx);
                    }
                    posts
                })
                .build(k)
                .key("detail-comment")
                .w_full(),
        )
        .child(
            row().w_full().child(el().grow(1.0)).child(
                Button::new(t("Post"))
                    .variant(ButtonVariant::Submit)
                    .on_press_tx(post)
                    .build(k)
                    .key("detail-post"),
            ),
        )
}

fn input(
    edit: &TextEdit,
    key: &'static str,
    hint: &str,
    on: fn(&mut App) -> &mut TextEdit,
    k: &Kit,
) -> El {
    TextInput::new(edit)
        .width(None)
        .placeholder(hint)
        .on_edit(on)
        .build(k)
        .key(key)
}

pub fn detail_dialog(s: &App, k: &Kit, layer: &mut Vec<El>) {
    let Some(detail) = &s.detail else { return };
    let Some(task) = s.store.task(detail.id) else {
        return;
    };
    let id = detail.id;
    // Menus join the layer after the dialog so they draw above it.
    let mut menus = Vec::new();
    let project = detail.project_id.map(|id| id.to_string());
    let sprint = detail.sprint_id.map(|id| id.to_string());
    let mut sprints = vec![SelectOption::new("", t("No sprint"))];
    sprints.extend(
        s.store
            .sprints
            .iter()
            .map(|sprint| SelectOption::new(sprint.id.to_string(), sprint.name.clone())),
    );
    let priorities = ui::PRIORITIES
        .iter()
        .map(|level| SelectOption::new(*level, ui::priority_label(level)))
        .collect();
    let repeats = REPEATS
        .iter()
        .map(|(value, name)| SelectOption::new(*value, t(name)))
        .collect();
    let mut chips = row().gap(6.0).child(chip(format!("TASK-{id}"), k));
    if !task.requirement.is_empty() {
        chips = chips.child(chip(task.requirement.clone(), k));
    }
    let mut fields = col().w_full().gap(14.0).child(chips).child(
        TextInput::new(&s.detail_title)
            .large()
            .width(None)
            .on_edit(|s: &mut App| &mut s.detail_title)
            .build(k)
            .key("detail-title"),
    );
    if s.detail_title.text.trim().is_empty() {
        fields = fields.child(ui::muted(
            t("A title is required — the previous title is kept when saving"),
            k,
        ));
    }
    if let Some(parent) = task.parent_id.and_then(|parent| s.store.task(parent)) {
        fields = fields.child(ui::muted(
            format!("{} {}", t("Subtask of"), parent.title),
            k,
        ));
    }
    let fields = fields
        .child(
            col()
                .w_full()
                .gap(6.0)
                .child(ui::label(t("Description"), k))
                .child(
                    TextArea::new(&s.detail_description)
                        .rows(3)
                        .placeholder(t("Context, scenarios, recovery path…"))
                        .on_edit(|s: &mut App| &mut s.detail_description)
                        .build(k)
                        .key("detail-description")
                        .w_full(),
                ),
        )
        .child(
            col()
                .w_full()
                .gap(6.0)
                .child(ui::label(t("Move to"), k))
                .child(moves(s, task, k)),
        )
        .child(pair(
            field(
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
            ),
            field(
                t("Repeat"),
                select(
                    s,
                    "detail-repeat",
                    repeats,
                    Some(&s.edits.recurrence),
                    |s, value| s.edits.recurrence = value.to_owned(),
                )
                .build(k, &mut menus),
                k,
            ),
        ))
        .child(pair(
            field(
                t("Start date"),
                DateField::new(&s.edits.start)
                    .width(None)
                    .today(date_value(Some(Local::now().timestamp())).unwrap())
                    .on_edit(|s: &mut App| &mut s.edits.start)
                    .key("detail-start")
                    .build(k, &mut menus),
                k,
            ),
            field(
                t("Due date"),
                DateField::new(&s.edits.due)
                    .width(None)
                    .today(date_value(Some(Local::now().timestamp())).unwrap())
                    .on_edit(|s: &mut App| &mut s.edits.due)
                    .key("detail-due")
                    .build(k, &mut menus),
                k,
            ),
        ))
        .child(pair(
            field(
                t("Owner"),
                input(
                    &s.edits.owner,
                    "detail-owner",
                    t("not set"),
                    |s| &mut s.edits.owner,
                    k,
                ),
                k,
            ),
            field(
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
            ),
        ))
        .child(pair(
            field(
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
            ),
            field(
                t("Due time"),
                input(
                    &s.edits.due_time,
                    "detail-due-time",
                    "HH:MM",
                    |s| &mut s.edits.due_time,
                    k,
                ),
                k,
            ),
        ))
        .child(pair(
            field(
                t("Scrum points"),
                input(
                    &s.edits.estimate,
                    "detail-estimate",
                    "—",
                    |s| &mut s.edits.estimate,
                    k,
                ),
                k,
            ),
            field(
                t("Duration (minutes)"),
                input(
                    &s.edits.duration,
                    "detail-duration",
                    "—",
                    |s| &mut s.edits.duration,
                    k,
                ),
                k,
            ),
        ))
        .children(
            (!task.estimate.is_empty() && super::estimate::points(&task.estimate).is_none()).then(
                || {
                    ui::muted(format!("{} · {}", t("Previous estimate"), task.estimate), k)
                        .wrap()
                        .w_full()
                },
            ),
        )
        .child(pair(
            field(
                t("Requirement"),
                input(
                    &s.edits.requirement,
                    "detail-requirement",
                    "REQ-014",
                    |s| &mut s.edits.requirement,
                    k,
                ),
                k,
            ),
            field(
                t("Custom fields"),
                TextArea::new(&s.edits.custom)
                    .rows(2)
                    .placeholder(t("One per line: client: Acme"))
                    .on_edit(|s: &mut App| &mut s.edits.custom)
                    .build(k)
                    .key("detail-custom")
                    .w_full(),
                k,
            ),
        ));
    let manage = row()
        .w_full()
        .px(16.0)
        .py(10.0)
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
        );
    let fields = fields
        .children(super::checklist::source(s, id, k))
        .child(subtasks(s, task, k))
        .child(comments(s, k))
        .child(manage);
    let actions = row()
        .w_full()
        .gap(8.)
        .padding(16.)
        .child(
            super::parts::btn(None, t("Cancel"), super::parts::Look::Ghost, false, k)
                .key("detail-cancel")
                .on_press(|s: &mut App| {
                    s.detail = None;
                    s.open = None;
                }),
        )
        .child(el().grow(1.))
        .child(
            super::parts::btn(
                Some(&ui::CHECK),
                t("Save changes"),
                super::parts::Look::Primary,
                false,
                k,
            )
            .key("detail-done")
            .on_press(close),
        );
    let panel = col()
        .w(458.)
        .h_full()
        .fill(k.c.layer_01)
        .border_sides([0., 0., 0., 1.], k.c.border_muted)
        .child(
            col()
                .key("detail-fields")
                .grow(1.)
                .min_h(0.)
                .w_full()
                .padding(21.)
                .scroll(rune::ScrollSpec::default())
                .child(fields),
        )
        .children(
            s.store
                .error
                .as_ref()
                .map(|e| text(e.clone()).px(16.).color(k.c.danger.fg).w_full().wrap()),
        )
        .child(actions);
    rune_kit::headless::Dialog::new("task-detail")
        .open(true)
        .label(t("Task details"))
        .layer_box(row().justify_end())
        .content(panel)
        .click_outside(false)
        .on_close(|s: &mut App| {
            s.detail = None;
            s.open = None;
        })
        .build(layer);
    layer.append(&mut menus);
}

#[cfg(test)]
#[path = "task_detail_tests.rs"]
mod tests;
