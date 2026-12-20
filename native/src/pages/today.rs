//! Today: the day's tasks beside the schedule of focus sessions, as the desktop app's Today page.

use super::{
    calendar,
    parts::{Look, btn},
    planning,
};
use chrono::{Duration, Local};
use rune::{Color, El, Icon, TextStyle, Tx, col, el, icon, row, text};
use rune_kit::{Kit, TextInput};
use vestra_core::Task;

use super::notch::{add_reminder_at, reminders, remove_reminder, time_in};
use crate::i18n::t;
use crate::ui::{self, day_of, is_open};
use crate::{App, Page};

const RED: &str = "#f2716b";
const BLUE: &str = "#6bbfe8";
const AMBER: &str = "#edbe5a";

/// What the Today page has open.
#[derive(Default)]
pub struct Day {
    pub adding: bool,
    pub closing: bool,
    pub chosen: std::collections::HashMap<i64, i64>,
    pub note: rune::TextEdit,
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
        .focusable(true)
        .press_on_return()
        .label(name)
}

fn add(s: &mut App, _: &mut Tx) {
    let title = s.new_task.text.trim().to_owned();
    if title.is_empty() {
        return;
    }
    let made = s.store.write(|connection| {
        vestra_core::create_capture_task(
            connection,
            title,
            "medium".into(),
            ui::noon(ui::today()),
            String::new(),
        )
    });
    if made.is_some() {
        s.new_task = rune::TextEdit::new("");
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
            col()
                .grow(1.)
                .min_w(0.)
                .gap(4.)
                .child(
                    text(task.title.clone())
                        .font(face(14., 600.))
                        .color(k.c.text_base)
                        .truncate(),
                )
                .child(note(s.store.project_name(task.project_id).unwrap_or(""), k))
                .role("button")
                .label(task.title.clone())
                .focusable(true)
                .press_on_return()
                .on_press(move |s: &mut App| s.edit_task(id)),
        )
        .child(
            text(task.due_date.map(calendar::clock).unwrap_or_default())
                .font(face(12., 500.))
                .color(if late { k.c.danger.fg } else { k.c.text_muted }),
        );
    line = if focusing {
        line.child(chip(super::focus::clock(s.timer.shown), ui::rgb(AMBER)))
    } else {
        line.child(
            tool(
                &ui::TIMER,
                format!("{} · {}", t("Start focus"), task.title),
                k,
            )
            .on_press(move |s: &mut App| planning::focus(s, id))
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
        let words = ui::priority_label(&task.priority).to_owned();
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
    let summary = super::estimate::summary(task);
    if !summary.is_empty() {
        line = line.child(
            text(summary)
                .max_w(110.)
                .truncate()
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
            .on_press(move |s: &mut App| planning::reschedule(s, id, ui::today()))
    } else {
        small("Tomorrow")
            .child(words("Tomorrow"))
            .on_press(move |s: &mut App| planning::drop_on(s, id, ui::today() + Duration::days(1)))
    };
    line.child(mover.key(format!("today-move-{id}")))
        .key(format!("today-task-{id}"))
}

fn main_column(s: &App, k: &Kit) -> El {
    let now = ui::today();
    let due = |task: &Task| task.due_date.and_then(day_of);
    let mut overdue: Vec<&Task> = s
        .store
        .tasks
        .iter()
        .filter(|task| is_open(task) && due(task).is_some_and(|day| day < now))
        .collect();
    let mut today: Vec<&Task> = s
        .store
        .tasks
        .iter()
        .filter(|task| is_open(task) && due(task) == Some(now))
        .collect();
    today.sort_by_key(|t| t.due_date);
    overdue.sort_by_key(|t| t.due_date);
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
                .child(eyebrow(&calendar::long_label(now), k.c.text_faint))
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
        .w(0.)
        .px(30.0)
        .py(28.0)
        .gap(6.0)
        .child(
            head.center_y().gap(10.).flex_wrap().child(
                button(t("Close the day").into(), k)
                    .key("today-review")
                    .on_press(|s: &mut App| s.day.closing = true),
            ),
        );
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
    body
}

fn finish(
    db: &mut rusqlite::Connection,
    selected: &[(i64, i64)],
    date: chrono::NaiveDate,
    body: &str,
) -> Result<(), String> {
    let tx = db.transaction().map_err(|e| e.to_string())?;
    for &(id, original) in selected {
        let task = vestra_core::get_task(&tx, id)?;
        if task.deleted_at.is_some() || !is_open(&task) || task.due_date != Some(original) {
            return Err(t("Task changed. Review it again.").into());
        }
        let time = planning::on_date(date + Duration::days(1), Some(original))
            .ok_or_else(|| t("Invalid local time").to_owned())?;
        planning::change_due(&tx, id, Some(time))?;
    }
    if !body.trim().is_empty() {
        vestra_core::create_note(
            &tx,
            format!(
                "{} · {}",
                t("Daily review"),
                super::date_picker::display(date)
            ),
            String::new(),
            String::new(),
            body.trim().to_owned(),
            None,
            None,
        )?;
    }
    tx.commit().map_err(|e| e.to_string())
}

fn review(s: &App, k: &Kit) -> El {
    let now = ui::today();
    let tomorrow = now + Duration::days(1);
    let mut tasks: Vec<_> = s
        .store
        .tasks
        .iter()
        .filter(|task| is_open(task) && task.due_date.and_then(day_of).is_some_and(|d| d <= now))
        .collect();
    tasks.sort_by_key(|task| task.due_date);
    let minutes = s
        .store
        .focus
        .iter()
        .filter(|v| day_of(v.started_at) == Some(now))
        .map(|v| v.seconds)
        .sum::<i64>()
        / 60;
    let done = s
        .store
        .tasks
        .iter()
        .filter(|v| v.status == "done" && v.completed_at.and_then(day_of) == Some(now))
        .count();
    let mut page = col()
        .key("page")
        .w_full()
        .h_full()
        .px(68.)
        .py(36.)
        .gap(14.)
        .scroll(rune::ScrollSpec::default())
        .child(note(calendar::long_label(now), k))
        .child(
            row()
                .w_full()
                .center_y()
                .child(
                    text(t("Close the day"))
                        .font(ui::display(28., 750.))
                        .color(k.c.text_base),
                )
                .child(el().grow(1.))
                .child(
                    button(t("Back to Today").into(), k)
                        .key("back-today")
                        .on_press(|s: &mut App| s.day.closing = false),
                ),
        )
        .child(ui::muted(
            format!(
                "{done} {}     ·     {minutes} {}     ·     {} {}",
                t("done"),
                t("min of focus"),
                tasks.len(),
                t("remaining tasks")
            ),
            k,
        ))
        .child(el().h(1.).w_full().fill(k.c.border_muted))
        .child(
            row()
                .w_full()
                .center_y()
                .child(
                    text(t("Move to tomorrow"))
                        .font(face(17., 700.))
                        .color(k.c.text_base),
                )
                .child(el().grow(1.))
                .child(ui::muted(calendar::long_label(tomorrow), k)),
        );
    let mut selected = Vec::new();
    for task in tasks {
        let id = task.id;
        let original = task.due_date.unwrap();
        let checked = s.day.chosen.get(&id) == Some(&original);
        let mut mark = el()
            .size(16., 16.)
            .radius(4.)
            .center()
            .border(1., k.c.text_muted);
        if checked {
            selected.push((id, original));
            mark = mark
                .fill(k.c.text_base)
                .child(icon(&ui::CHECK, 12.).color(k.c.page));
        }
        let dest = if checked {
            format!("{} · {}", t("Tomorrow"), calendar::clock(original))
        } else {
            t("Keep due date").into()
        };
        page = page.child(
            row()
                .w_full()
                .min_h(54.)
                .center_y()
                .gap(12.)
                .border_sides([0., 0., 1., 0.], k.c.border_muted)
                .key(format!("review-{id}"))
                .role("checkbox")
                .label(task.title.clone())
                .focusable(true)
                .press_on_return()
                .on_press(move |s: &mut App| {
                    if checked {
                        s.day.chosen.remove(&id);
                    } else {
                        s.day.chosen.insert(id, original);
                    }
                })
                .child(mark)
                .child(
                    col()
                        .grow(1.)
                        .w(0.)
                        .gap(4.)
                        .child(
                            text(task.title.clone())
                                .font(face(14., 600.))
                                .color(k.c.text_base)
                                .truncate(),
                        )
                        .child(note(s.store.project_name(task.project_id).unwrap_or(""), k)),
                )
                .child(
                    ui::muted(
                        format!(
                            "{} · {}",
                            super::date_picker::display(day_of(original).unwrap()),
                            calendar::clock(original)
                        ),
                        k,
                    )
                    .w(180.),
                )
                .child(
                    text(dest)
                        .font(face(13., 550.))
                        .color(if checked {
                            k.c.text_base
                        } else {
                            k.c.text_muted
                        })
                        .w(165.),
                ),
        );
    }
    let body = s.day.note.text.trim().to_owned();
    let n = selected.len();
    let caption = match (n, body.is_empty()) {
        (0, _) => t("Save note").to_owned(),
        (_, true) => format!(
            "{} {n} {}",
            t("Move"),
            if n == 1 {
                t("task")
            } else {
                t("selected tasks")
            }
        ),
        _ => format!(
            "{} {n} {} {}",
            t("Move"),
            if n == 1 {
                t("task")
            } else {
                t("selected tasks")
            },
            t("and save note")
        ),
    };
    let mut actions = row().w_full().gap(10.).child(el().grow(1.)).child(
        button(t("Cancel").into(), k)
            .key("today-close-cancel")
            .on_press(|s: &mut App| {
                s.day.closing = false;
                s.day.chosen.clear();
                s.day.note = Default::default();
            }),
    );
    if n != s.day.chosen.len() {
        page = page.child(text(t("Task changed. Review it again.")).color(k.c.danger.fg));
        actions = actions.child(
            button(t("Reset selection").into(), k)
                .key("review-reset")
                .on_press(|s: &mut App| s.day.chosen.clear()),
        );
    } else if n > 0 || !body.is_empty() {
        actions = actions.child(
            btn(Some(&ui::CHECK), &caption, Look::Primary, false, k)
                .key("today-close-move")
                .on_press(move |s: &mut App| {
                    if s.store
                        .write(|db| finish(db, &selected, now, &body))
                        .is_some()
                    {
                        s.day.closing = false;
                        s.day.chosen.clear();
                        s.day.note = Default::default();
                    }
                }),
        );
    }
    page.child(ui::label(t("Daily note (optional)"), k))
        .child(
            rune_kit::TextArea::new(&s.day.note)
                .rows(3)
                .on_edit(|s: &mut App| &mut s.day.note)
                .build(k)
                .w_full()
                .key("review-note"),
        )
        .children(
            s.store
                .error
                .as_ref()
                .map(|error| text(error.clone()).color(k.c.danger.fg).wrap()),
        )
        .child(actions)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn review_moves_only_selected_and_rolls_back_on_stale_date() {
        let mut db = vestra_core::open_database(std::path::Path::new(":memory:")).unwrap();
        let day = chrono::NaiveDate::from_ymd_opt(2026, 12, 13).unwrap();
        let due = ui::noon(day).unwrap() + 9000;
        let mut add = || {
            let task = vestra_core::create_task(
                &mut db,
                "Review".into(),
                "".into(),
                "medium".into(),
                None,
                None,
            )
            .unwrap();
            planning::change_due(&db, task.id, Some(due)).unwrap();
            task.id
        };
        let (a, b) = (add(), add());
        assert!(finish(&mut db, &[(a, due), (b, due + 60)], day, "Test").is_err());
        assert_eq!(vestra_core::get_task(&db, a).unwrap().due_date, Some(due));
        finish(&mut db, &[(a, due)], day, " ").unwrap();
        assert_eq!(
            vestra_core::get_task(&db, a).unwrap().due_date,
            planning::on_date(day.succ_opt().unwrap(), Some(due))
        );
        assert_eq!(vestra_core::get_task(&db, b).unwrap().due_date, Some(due));
        assert!(vestra_core::list_notes(&db, false).unwrap().is_empty());
        finish(&mut db, &[], day, "Tomorrow").unwrap();
        assert_eq!(
            vestra_core::list_notes(&db, false).unwrap()[0].body,
            "Tomorrow"
        );
    }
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
    let mut side =
        col()
            .w(356.0)
            .h_full()
            .px(16.0)
            .py(18.0)
            .border_sides([0.0, 0.0, 0.0, 1.0], k.c.border_muted)
            .child(
                row()
                    .w_full()
                    .center_y()
                    .child(title("Work schedule"))
                    .child(el().grow(1.0))
                    .child(button("Calendar".into(), k).key("today-cal").on_press(
                        |s: &mut App| {
                            s.cal.selected = ui::today();
                            s.month = s.cal.selected;
                            s.cal.span = calendar::Span::Day;
                            s.cal.plan = None;
                            s.cal.hand.days.clear();
                            s.page = Page::Calendar;
                        },
                    )),
            )
            .children(planning::suggestion(s, k).map(|e| el().w_full().pt(12.).child(e)))
            .child(planning::timeline(s, ui::today(), k).pt(14.))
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
    if s.day.closing {
        return review(s, k);
    }
    row()
        .key("page")
        .w_full()
        .h_full()
        .child(main_column(s, k).scroll(rune::ScrollSpec::default()))
        .child(side_column(s, k).scroll(rune::ScrollSpec::default()))
}
