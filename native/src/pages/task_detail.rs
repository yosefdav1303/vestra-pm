//! The task detail dialog: every field on the left, subtasks and comments beside them, as the
//! React task sheet. Edits are written when the dialog closes.

use chrono::{Datelike, Local, NaiveDate, TimeZone};
use rune::{El, Key, KeyEvent, TextEdit, Tx, col, el, row, text};
use rune_kit::{
    Button, ButtonVariant, DateField, DateValue, Dialog, Kit, SelectOption, TextArea, TextInput,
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
    pub start: rune_kit::DateFieldState,
    pub due: rune_kit::DateFieldState,
    pub owner: TextEdit,
    pub estimate: TextEdit,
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

/// The timestamp for a picked date. An empty field clears it and the same day keeps
/// `before`'s time of day.
pub fn picked_date(value: Option<DateValue>, before: Option<i64>) -> Option<i64> {
    let day = value.and_then(naive_date)?;
    if before.and_then(day_of) == Some(day) {
        return before;
    }
    ui::noon(day)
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
        start: rune_kit::DateFieldState::new(date_value(task.start_date)),
        due: rune_kit::DateFieldState::new(date_value(task.due_date)),
        owner: TextEdit::new(task.owner.clone()),
        estimate: TextEdit::new(task.estimate.clone()),
        requirement: TextEdit::new(task.requirement.clone()),
        custom: TextEdit::new(custom_lines(&task.custom_fields)),
        comments: s.store.comments(task.id),
        ..Edits::default()
    }
}

/// Writes the dialog's fields. An empty title keeps the task's own.
fn save(s: &mut App) -> bool {
    let Some(detail) = &s.detail else {
        return true;
    };
    let id = detail.id;
    let Some(task) = s.store.task(id) else {
        return true;
    };
    let title = match s.detail_title.text.trim() {
        "" => task.title.clone(),
        typed => typed.to_owned(),
    };
    let (start, due) = ordered(
        picked_date(s.edits.start.value(), task.start_date),
        picked_date(s.edits.due.value(), task.due_date),
    );
    let custom = custom_json(&s.edits.custom.text);
    let custom_changed = custom_lines(&task.custom_fields) != custom_lines(&custom);
    let description = s.detail_description.text.clone();
    let (priority, project, sprint) =
        (detail.priority.clone(), detail.project_id, detail.sprint_id);
    let (owner, estimate, requirement) = (
        s.edits.owner.text.clone(),
        s.edits.estimate.text.clone(),
        s.edits.requirement.text.clone(),
    );
    s.store
        .write(|connection| {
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
            Ok(())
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

fn moves(task: &Task, k: &Kit) -> El {
    let id = task.id;
    let mut chips = row().w_full().gap(6.0).wrap();
    for status in STATUSES {
        let active = task.status == status;
        let allowed = active || vestra_core::transition_allowed(&task.status, status);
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
            button = button.hover_fill(k.c.hover).on_press(move |s: &mut App| {
                s.store.write(|connection| {
                    vestra_core::set_task_status(connection, id, status.to_owned())
                });
                s.edits.comments = s.store.comments(id);
            });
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
        .w(340.0)
        .h_full()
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
        .child(subtasks(s, task, k))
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
                .child(moves(task, k)),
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
                    Some(&task.recurrence),
                    move |s, value| {
                        let next = value.to_owned();
                        s.store.write(|connection| {
                            vestra_core::set_task_recurrence(connection, id, next)
                        });
                    },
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
                t("Estimate"),
                input(
                    &s.edits.estimate,
                    "detail-estimate",
                    t("5 hours"),
                    |s| &mut s.edits.estimate,
                    k,
                ),
                k,
            ),
        ))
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
    let actions = row()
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
        )
        .child(el().grow(1.0))
        .child(ui::muted(t("Saved when this closes"), k))
        .child(
            Button::new(t("Done"))
                .variant(ButtonVariant::Submit)
                .on_press(close)
                .build(k)
                .key("detail-done"),
        );
    let body = row()
        .w_full()
        .h(520.0)
        .child(
            col()
                .key("detail-fields")
                .grow(1.0)
                .w(0.0)
                .min_w(0.0)
                .h_full()
                .padding(16.0)
                .scroll(rune::ScrollSpec::default())
                .child(fields),
        )
        .child(el().w(1.0).h_full().fill(k.c.border_muted))
        .child(comments(s, k));
    Dialog::new("task-detail", t("Task details"))
        .width(1080.0)
        .fit()
        .open(true)
        .on_close(close)
        .child(
            col()
                .w_full()
                .child(body)
                .child(el().w_full().h(1.0).fill(k.c.border_muted))
                .child(actions),
        )
        .build(k, layer);
    layer.append(&mut menus);
}

#[cfg(test)]
#[path = "task_detail_tests.rs"]
mod tests;
