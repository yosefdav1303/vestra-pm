//! Today: the day's tasks beside the schedule of focus sessions, as the desktop app's Today page.

use chrono::{Duration, Local, Timelike};
use rune::{Color, El, Icon, TextStyle, Tx, col, el, icon, row, text};
use rune_kit::{Kit, TextInput};
use vestra_core::Task;

use super::notch::{add_reminder_at, reminders, remove_reminder, time_in};
use crate::i18n::t;
use crate::ui::{self, day_of, is_open};
use crate::{App, Page};

const ROW: f32 = 66.0;
const ROWS: i64 = 10;
const RED: &str = "#f2716b";
const BLUE: &str = "#6bbfe8";
const AMBER: &str = "#edbe5a";
const OK: &str = "#4fcf8c";

/// What the Today page has open.
#[derive(Default)]
pub struct Day {
    pub adding: bool,
    pub closing: bool,
    pub reminding: bool,
    pub reminder: rune::TextEdit,
}

fn face(size: f32, weight: f32) -> TextStyle {
    TextStyle::new(size, weight)
}

fn eyebrow(words: &str, ink: Color) -> El {
    text(words.to_uppercase())
        .font(face(10.0, 700.0).tracking(1.2))
        .color(ink)
}

fn note(words: impl Into<String>, k: &Kit) -> El {
    text(words.into())
        .font(face(11.5, 400.0))
        .color(k.c.text_faint)
}

fn button(words: String, k: &Kit) -> El {
    row()
        .h(28.0)
        .px(10.0)
        .gap(6.0)
        .center()
        .radius(7.0)
        .border(1.0, k.c.text_base.alpha(0.16))
        .hover_fill(k.c.hover)
        .child(
            text(words.clone())
                .font(face(12.0, 650.0))
                .color(k.c.text_base),
        )
        .role("button")
        .label(words)
        .focusable(true)
        .press_on_return()
}

fn chip(words: String, ink: Color) -> El {
    el().h(19.0)
        .px(7.0)
        .center()
        .radius(9.5)
        .fill(ink.alpha(0.14))
        .child(text(words).font(face(10.5, 650.0)).color(ink))
}

fn tool(glyph: &'static Icon, name: String, k: &Kit) -> El {
    el().size(24.0, 24.0)
        .radius(6.0)
        .center()
        .hover_fill(k.c.hover)
        .child(icon(glyph, 14.0).color(k.c.text_muted))
        .role("button")
        .label(name)
}

/// Moves a task's due date to noon of today plus `days`, keeping its other fields.
fn move_to(s: &mut App, id: i64, days: i64) {
    s.store.reload();
    let Some(task) = s.store.task(id) else {
        return;
    };
    let task = (
        task.title.clone(),
        task.description.clone(),
        task.priority.clone(),
        task.owner.clone(),
        task.estimate.clone(),
        task.requirement.clone(),
        task.project_id,
        task.sprint_id,
        task.start_date,
    );
    let due = ui::noon(ui::today() + Duration::days(days));
    s.store.write(|connection| {
        vestra_core::update_task(
            connection, id, task.0, task.1, task.2, task.3, task.4, task.5, task.6, task.7, due,
            task.8, None,
        )
    });
}

fn add(s: &mut App, _: &mut Tx) {
    let title = s.new_task.text.trim().to_owned();
    if title.is_empty() {
        return;
    }
    let made = s.store.write(|connection| {
        vestra_core::create_task(
            connection,
            title,
            String::new(),
            "medium".into(),
            None,
            None,
        )
    });
    if let Some(task) = made {
        s.new_task = rune::TextEdit::new("");
        move_to(s, task.id, 0);
    }
}

fn check(task: &Task, k: &Kit) -> El {
    let id = task.id;
    let done = task.status == "done";
    let mut mark = el()
        .size(15.0, 15.0)
        .radius(4.5)
        .center()
        .border(1.5, if done { k.c.success.fg } else { k.c.text_faint })
        .role("checkbox")
        .label(task.title.clone())
        .on_press(move |s: &mut App| s.toggle_done(id))
        .key(format!("today-check-{id}"));
    if done {
        mark = mark
            .fill(k.c.success.fg)
            .child(icon(&ui::CHECK, 10.0).color(k.c.page));
    }
    mark
}

fn card(s: &App, task: &Task, late: bool, k: &Kit) -> El {
    let id = task.id;
    let focusing = s.timer.running.is_some() && s.timer.task == Some(id);
    let mut line = row()
        .min_h(42.0)
        .gap(10.0)
        .px(8.0)
        .py(4.0)
        .mx(-8.0)
        .center_y()
        .radius(12.0)
        .hover_group()
        .fill(if focusing {
            ui::rgb(AMBER).alpha(0.15)
        } else {
            k.c.layer_01.alpha(0.55)
        })
        .border(
            1.0,
            if focusing {
                ui::rgb(AMBER).alpha(0.38)
            } else {
                Color::TRANSPARENT
            },
        )
        .hover_border(k.c.border_muted)
        .child(check(task, k))
        .child(
            el().grow(1.0)
                .min_w(0.0)
                .child(
                    text(task.title.clone())
                        .font(face(12.5, 600.0))
                        .color(k.c.text_base)
                        .truncate(),
                )
                .on_press(move |s: &mut App| s.edit_task(id)),
        );
    line = if focusing {
        line.child(chip(
            format!("{} {}", t("focus"), super::focus::clock(s.timer.shown)),
            ui::rgb(AMBER),
        ))
    } else {
        line.child(
            tool(
                &ui::TIMER,
                format!("{}: {}", t("Start focus"), task.title),
                k,
            )
            .on_press(move |s: &mut App| {
                if s.timer.running.is_none() {
                    s.timer.task = Some(id);
                    s.page = Page::Focus;
                }
            })
            .group_opacity(0.0, 1.0)
            .key(format!("today-focus-{id}")),
        )
    };
    line = if late {
        let days = task
            .due_date
            .and_then(day_of)
            .map_or(0, |day| (ui::today() - day).num_days());
        let unit = if crate::i18n::is_indonesian() {
            "hari"
        } else if days == 1 {
            "day"
        } else {
            "days"
        };
        line.child(chip(format!("{days} {unit}"), ui::rgb(RED)))
    } else {
        // The React chip prints the stored priority as is.
        let words = task.priority.clone();
        match task.priority.as_str() {
            "urgent" => line.child(chip(words, ui::rgb(RED))),
            "high" => line.child(chip(words, ui::rgb(AMBER))),
            "medium" => line.child(chip(words, ui::rgb(BLUE))),
            _ => line.child(
                el().h(19.0)
                    .px(7.0)
                    .center()
                    .radius(9.5)
                    .fill(k.c.layer_02)
                    .child(text(words).font(face(10.5, 650.0)).color(k.c.text_muted)),
            ),
        }
    };
    if !task.estimate.is_empty() {
        line = line.child(
            text(format!("{} {}", task.estimate, t("points")))
                .font(face(12.5, 400.0))
                .color(k.c.text_muted),
        );
    }
    let small = |words: &'static str| {
        row()
            .h(24.0)
            .px(8.0)
            .gap(6.0)
            .center()
            .radius(7.0)
            .border(1.0, k.c.text_base.alpha(0.16))
            .hover_fill(k.c.hover)
            .role("button")
            .label(t(words))
            .focusable(true)
            .press_on_return()
    };
    let words = |words: &'static str| text(t(words)).font(face(11.5, 650.0)).color(k.c.text_base);
    let mover = if late {
        small("Reschedule")
            .child(icon(&ui::CALENDAR_PLAIN, 15.0).color(k.c.text_base))
            .child(words("Reschedule"))
            .on_press(move |s: &mut App| move_to(s, id, 0))
    } else {
        small("Tomorrow")
            .child(words("Tomorrow"))
            .group_opacity(0.0, 1.0)
            .on_press(move |s: &mut App| move_to(s, id, 1))
    };
    line.child(mover.key(format!("today-move-{id}")))
        .key(format!("today-task-{id}"))
}

fn main_column(s: &App, k: &Kit) -> El {
    let now = ui::today();
    let due = |task: &Task| task.due_date.and_then(day_of);
    let overdue: Vec<&Task> = s
        .store
        .tasks
        .iter()
        .filter(|task| is_open(task) && due(task).is_some_and(|day| day < now))
        .collect();
    let today: Vec<&Task> = s
        .store
        .tasks
        .iter()
        .filter(|task| is_open(task) && due(task) == Some(now))
        .collect();
    let mut done: Vec<&Task> = s
        .store
        .tasks
        .iter()
        .filter(|task| task.status == "done" && task.completed_at.and_then(day_of) == Some(now))
        .collect();
    done.sort_by_key(|task| std::cmp::Reverse(task.completed_at));
    let open = overdue.len() + today.len();
    let total = open + done.len();
    let share = if total == 0 {
        0.0
    } else {
        done.len() as f32 / total as f32
    };
    let head = row()
        .w_full()
        .pb(8.0)
        .child(
            col()
                .gap(4.0)
                .child(eyebrow(
                    &Local::now().format("%A, %-d %B").to_string(),
                    k.c.text_faint,
                ))
                .child(
                    text(t("Today"))
                        .font(TextStyle {
                            tracking: -0.78,
                            ..ui::display(26.0, 800.0).lh(31.2)
                        })
                        .color(k.c.text_base),
                ),
        )
        .child(el().grow(1.0))
        .child(
            row()
                .gap(10.0)
                .center_y()
                .child(
                    text(format!("{} {} {total} {}", done.len(), t("of"), t("done")))
                        .font(face(12.5, 400.0))
                        .color(k.c.text_muted),
                )
                .child(
                    el().size(120.0, 5.0).radius(2.5).fill(k.c.layer_02).child(
                        el().size(120.0 * share, 5.0)
                            .radius(2.5)
                            .fill(k.c.success.fg),
                    ),
                ),
        );
    let mut body = col()
        .grow(1.0)
        .min_w(0.0)
        .h_full()
        .px(34.0)
        .py(28.0)
        .gap(6.0)
        .child(head.center_y());
    if !overdue.is_empty() {
        body = body.child(el().pt(6.0).child(eyebrow(t("Overdue"), k.c.text_faint)));
        for task in overdue.iter() {
            body = body.child(card(s, task, true, k));
        }
    }
    body = body.child(el().pt(12.0).child(eyebrow(t("Today"), k.c.text_faint)));
    for task in today.iter() {
        body = body.child(card(s, task, false, k));
    }
    let line = row().w_full().min_h(34.0).gap(10.0).px(10.0).center_y();
    body = body.child(if s.day.adding {
        line.min_h(42.0)
            .radius(12.0)
            .fill(k.c.layer_01)
            .border(1.0, k.c.border_muted)
            .child(icon(&ui::PLUS, 14.0).color(k.c.text_faint))
            .child(
                el().grow(1.0).min_w(0.0).child(
                    TextInput::new(&s.new_task)
                        .placeholder(t("Task title, then Enter"))
                        .plain()
                        .width(None)
                        .on_edit(|s: &mut App| &mut s.new_task)
                        .on_submit(add)
                        .build(k),
                ),
            )
            .key("today-add-form")
    } else {
        line.radius(8.0)
            .hover_fill(k.c.hover)
            .child(icon(&ui::PLUS, 15.0).color(k.c.text_base))
            .child(
                text(t("Add a task for today"))
                    .font(face(13.5, 500.0))
                    .color(k.c.text_base),
            )
            .role("button")
            .label(t("Add a task for today"))
            .focusable(true)
            .press_on_return()
            .on_press(|s: &mut App| s.day.adding = true)
            .key("today-add")
    });
    if !done.is_empty() {
        body = body.child(el().pt(12.0).child(eyebrow(t("Done"), k.c.text_faint)));
        for task in done {
            let id = task.id;
            let at = task
                .completed_at
                .and_then(|at| chrono::DateTime::from_timestamp(at, 0))
                .map_or(String::new(), |at| {
                    at.with_timezone(&Local).format("%H:%M").to_string()
                });
            body = body.child(
                row()
                    .w_full()
                    .min_h(34.0)
                    .gap(10.0)
                    .px(10.0)
                    .center_y()
                    .child(check(task, k))
                    .child(
                        el().grow(1.0)
                            .min_w(0.0)
                            .child(
                                text(task.title.clone())
                                    .font(face(12.5, 400.0))
                                    .color(k.c.text_muted)
                                    .strike(0, task.title.len(), None)
                                    .truncate(),
                            )
                            .on_press(move |s: &mut App| s.edit_task(id)),
                    )
                    .child(note(at, k))
                    .key(format!("today-done-{id}")),
            );
        }
    }
    let mut close = row()
        .w_full()
        .gap(10.0)
        .px(16.0)
        .py(17.0)
        .center_y()
        .radius(12.0)
        .fill(k.c.layer_01)
        .border(1.0, k.c.border_muted)
        .child(icon(&ui::MOON, 15.0).color(k.c.text_muted))
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .child(
                    text(t("Close the day"))
                        .font(face(12.5, 700.0))
                        .color(k.c.text_base),
                )
                .child(
                    note(
                        t("Move the remaining tasks to tomorrow and write a short note."),
                        k,
                    )
                    .wrap(),
                ),
        );
    if s.day.closing {
        let ids: Vec<i64> = overdue.iter().chain(&today).map(|task| task.id).collect();
        let words = format!("{} {} {}", t("Move"), ids.len(), t("tasks to tomorrow"));
        close = close
            .child(
                button(t("Cancel").to_owned(), k)
                    .border(1.0, k.c.page.alpha(0.0))
                    .on_press(|s: &mut App| s.day.closing = false)
                    .key("today-close-cancel"),
            )
            .child(
                row()
                    .h(28.0)
                    .px(10.0)
                    .center()
                    .radius(7.0)
                    .fill(ui::rgb("#e5e5e5"))
                    .child(text(words.clone()).font(face(12.0, 650.0)).color(k.c.page))
                    .role("button")
                    .label(words)
                    .on_press(move |s: &mut App| {
                        for id in &ids {
                            move_to(s, *id, 1);
                        }
                        s.day.closing = false;
                        super::new_note(s, "Untitled", "", "", "");
                    })
                    .key("today-close-move"),
            );
    } else {
        close = close.child(
            button(t("Start review").to_owned(), k)
                .on_press(|s: &mut App| s.day.closing = true)
                .key("today-review"),
        );
    }
    body.child(el().grow(1.0).min_h(8.0)).child(close)
}

fn schedule(s: &App, k: &Kit) -> El {
    let now = Local::now();
    let today = now.date_naive();
    let now_hours = now.hour() as f32 + now.minute() as f32 / 60.0;
    let hours_of = |at: i64| {
        chrono::DateTime::from_timestamp(at, 0).map(|at| {
            let at = at.with_timezone(&Local);
            at.hour() as f32 + at.minute() as f32 / 60.0
        })
    };
    let hhmm = |at: i64| {
        chrono::DateTime::from_timestamp(at, 0).map_or(String::new(), |at| {
            at.with_timezone(&Local).format("%H:%M").to_string()
        })
    };
    let sessions: Vec<_> = s
        .store
        .focus
        .iter()
        .filter(|session| day_of(session.started_at) == Some(today))
        .collect();
    let earliest = sessions
        .iter()
        .filter_map(|session| hours_of(session.started_at))
        .fold(now_hours, f32::min);
    let first = (earliest.min(9.0).floor() as i64).clamp(0, 24 - ROWS);
    let rows = (now_hours.floor() as i64 + 2 - first)
        .max(ROWS)
        .min(24 - first);
    let top = |hours: f32| (hours - first as f32) * ROW;
    let mut grid = col().w_full();
    for hour in first..first + rows {
        grid = grid.child(
            row()
                .w_full()
                .h(ROW)
                .border_sides([1.0, 0.0, 0.0, 0.0], k.c.border_muted)
                .child(el().w(44.0).pt(4.0).child(note(format!("{hour:02}:00"), k))),
        );
    }
    let block = |title: String, sub: String, at: f32, seconds: i64, ink: Color, key: String| {
        let height = (seconds as f32 / 3600.0 * ROW - 4.0).max(30.0);
        let name = text(title)
            .font(face(12.0, 700.0))
            .color(k.c.text_base)
            .truncate();
        // A block too short for two lines puts its time beside the title.
        let inner = if height >= 44.0 {
            col().py(6.0).child(name).child(note(sub, k).truncate())
        } else {
            row()
                .gap(8.0)
                .center_y()
                .child(name)
                .child(note(sub, k).truncate())
        };
        row()
            .absolute(48.0, top(at) + 2.0)
            .w(346.0)
            .h(height)
            .radius(8.0)
            .clip_corners([8.0; 4])
            .fill(ink.alpha(0.14))
            .child(el().w(3.0).h_full().fill(ink))
            .child(inner.grow(1.0).min_w(0.0).px(10.0))
            .key(key)
    };
    let mut sched = el().w_full().child(grid);
    for session in sessions {
        let Some(at) = hours_of(session.started_at) else {
            continue;
        };
        let title = session.task_id.and_then(|id| s.store.task(id)).map_or_else(
            || t("Focus session without a task").to_owned(),
            |task| task.title.clone(),
        );
        let sub = format!(
            "{} – {} · {}",
            hhmm(session.started_at),
            hhmm(session.started_at + session.seconds),
            t("done")
        );
        sched = sched.child(block(
            title,
            sub,
            at,
            session.seconds,
            ui::rgb(OK),
            format!("today-session-{}", session.id),
        ));
    }
    if let Some((_, started_at)) = s.timer.running {
        if let Some(at) = hours_of(started_at) {
            let title = s
                .timer
                .task
                .and_then(|id| s.store.task(id))
                .map_or_else(|| t("Focus session").to_owned(), |task| task.title.clone());
            let sub = format!(
                "{} · {} {}",
                hhmm(started_at),
                super::focus::clock(s.timer.shown),
                t("left")
            );
            sched = sched.child(block(
                title,
                sub,
                at,
                s.timer.minutes * 60,
                ui::rgb(AMBER),
                "today-session-live".into(),
            ));
        }
    }
    let line = top(now_hours);
    if (0.0..=rows as f32 * ROW).contains(&line) {
        sched = sched
            .child(
                el().absolute(44.0, line)
                    .w(354.0)
                    .h(1.5)
                    .fill(ui::rgb(RED))
                    .key("today-now"),
            )
            .child(
                el().absolute(40.0, line - 3.0)
                    .size(8.0, 8.0)
                    .radius(4.0)
                    .fill(ui::rgb(RED))
                    .key("today-now-dot"),
            );
    }
    sched
}

fn add_reminder(s: &mut App, _: &mut Tx) {
    let words = s.day.reminder.text.trim().to_owned();
    if words.is_empty() {
        return;
    }
    let at = time_in(&words);
    if add_reminder_at(s, words, at) {
        s.day.reminder = rune::TextEdit::new("");
        s.day.reminding = false;
    }
}

fn side_column(s: &App, k: &Kit) -> El {
    let title = |words: &'static str| {
        text(t(words))
            .font(TextStyle {
                tracking: -0.15,
                ..ui::display(15.0, 750.0).lh(19.5)
            })
            .color(k.c.text_base)
    };
    let mut side = col()
        .w(430.0)
        .h_full()
        .px(16.0)
        .py(18.0)
        .border_sides([0.0, 0.0, 0.0, 1.0], k.c.border_muted)
        .child(
            row()
                .w_full()
                .center_y()
                .child(title("Schedule"))
                .child(el().grow(1.0))
                .child(note(t("focus sessions today"), k)),
        )
        .child(el().w_full().pt(10.0).child(schedule(s, k)))
        .child(
            row()
                .w_full()
                .pt(14.0)
                .center_y()
                .child(title("Today's reminders"))
                .child(el().grow(1.0))
                .child(
                    button(t("Add reminder").to_owned(), k)
                        .h(24.0)
                        .px(8.0)
                        .on_press(|s: &mut App| s.day.reminding = true)
                        .key("today-remind"),
                ),
        );
    if s.day.reminding {
        side = side.child(
            el().w_full().pt(8.0).child(
                TextInput::new(&s.day.reminder)
                    .placeholder(t("Remind me to… (add 14:30 for a time)"))
                    .width(None)
                    .on_edit(|s: &mut App| &mut s.day.reminder)
                    .on_submit(add_reminder)
                    .build(k)
                    .key("today-reminder-input"),
            ),
        );
    }
    let end = (ui::today() + Duration::days(1))
        .and_hms_opt(0, 0, 0)
        .and_then(|at| at.and_local_timezone(Local).single())
        .map_or(i64::MAX, |at| at.timestamp());
    let mut items = reminders(s);
    items.sort_by_key(|item| item.2.unwrap_or(i64::MAX));
    let (shown, later): (Vec<_>, Vec<_>) = items
        .into_iter()
        .partition(|item| item.2.is_none_or(|at| at < end));
    let mut list = col().w_full().gap(6.0).pt(8.0);
    if shown.is_empty() && !s.day.reminding {
        list = list.child(note(t("No reminders for today."), k));
    }
    let mut first_later = true;
    for (index, (id, words, at)) in shown
        .into_iter()
        .chain(later.into_iter().take(8))
        .enumerate()
    {
        let upcoming = at.is_some_and(|at| at >= end);
        if upcoming && first_later {
            first_later = false;
            list = list.child(el().pt(6.0).child(eyebrow(t("Upcoming"), k.c.text_faint)));
        }
        let when = at
            .and_then(|at| chrono::DateTime::from_timestamp(at, 0))
            .map_or(String::new(), |at| {
                at.with_timezone(&Local)
                    .format(if upcoming { "%-d %b %H:%M" } else { "%H:%M" })
                    .to_string()
            });
        list = list.child(
            row()
                .w_full()
                .gap(8.0)
                .px(11.0)
                .py(9.0)
                .center_y()
                .radius(9.0)
                .fill(k.c.layer_01)
                .border(1.0, k.c.border_muted)
                .child(icon(&ui::BELL, 14.0).color(k.c.text_muted))
                .child(text(when).font(face(12.5, 700.0)).color(k.c.text_base))
                .child(
                    el().grow(1.0).min_w(0.0).child(
                        text(words.clone())
                            .font(face(12.5, 400.0))
                            .color(k.c.text_base)
                            .truncate(),
                    ),
                )
                .child(
                    tool(&ui::TRASH, format!("{}: {words}", t("Delete reminder")), k)
                        .on_press(move |s: &mut App| remove_reminder(s, id))
                        .key(format!("today-reminder-delete-{id}")),
                )
                .key(format!("today-reminder-{index}-{id}")),
        );
    }
    side.child(list)
}

/// The Today page, edge to edge under the top bar.
pub fn today(s: &App, k: &Kit) -> El {
    row()
        .key("page")
        .w_full()
        .h_full()
        .child(main_column(s, k).scroll(rune::ScrollSpec::default()))
        .child(side_column(s, k).scroll(rune::ScrollSpec::default()))
}
