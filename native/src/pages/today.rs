//! Today: the day's tasks beside the schedule of focus sessions, as the desktop app's Today page.

use super::{
    calendar,
    parts::{Look, btn},
    planning,
};
use chrono::{Duration, Local};
use rune::{El, Icon, TextStyle, Tx, col, el, icon, row, text};
use rune_kit::{Kit, TextInput};
use vestra_core::Task;

use super::notch::{add_reminder_at, moment_in, reminders};
use crate::i18n::t;
use crate::ui::{self, day_of, is_open};
use crate::{App, Page};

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

fn note(words: impl Into<String>, k: &Kit) -> El {
    text(words.into())
        .font(face(12.0, 400.0))
        .color(k.c.text_faint)
}

fn button(words: String, k: &Kit) -> El {
    btn(None, &words, Look::Outline, false, k)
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
    ui::tick(task.status == "done", k)
        .label(task.title.clone())
        .on_press(move |s: &mut App| s.toggle_done(id))
        .key(format!("today-check-{id}"))
}

/// The due column, as wide in every group so the rows of the page line up.
const WHEN: f32 = 88.0;

fn priority(task: &Task, k: &Kit) -> El {
    row().w(72.0).child(ui::pill(
        ui::priority_label(&task.priority),
        ui::priority_tone(&task.priority),
        k,
    ))
}

fn focus_tool(task: &Task, focusing: bool, k: &Kit) -> El {
    let id = task.id;
    if focusing {
        return el().size(24.0, 24.0);
    }
    tool(
        &ui::TIMER,
        format!("{} · {}", t("Start focus"), task.title),
        k,
    )
    .on_press(move |s: &mut App| planning::focus(s, id))
    .key(format!("today-focus-{id}"))
}

fn card(s: &App, task: &Task, late: bool, wide: bool, k: &Kit) -> El {
    let id = task.id;
    let focusing = s.timer.running.is_some() && s.timer.task == Some(id);
    let project = s
        .store
        .projects
        .iter()
        .find(|project| Some(project.id) == task.project_id);
    let about = [
        project.map(|project| project.name.clone()).unwrap_or_default(),
        super::estimate::summary(task),
    ];
    let about: Vec<String> = about.into_iter().filter(|part| !part.is_empty()).collect();
    let when = if late {
        match task
            .due_date
            .and_then(day_of)
            .map_or(0, |day| (ui::today() - day).num_days())
        {
            1 => t("1 day late").to_owned(),
            days => format!("{days} {}", t("days late")),
        }
    } else {
        task.due_date.map(calendar::clock).unwrap_or_default()
    };
    let mut name = col()
        .grow(1.)
        .w(0.)
        .child(
            text(task.title.clone())
                .font(face(14.0, 500.0).lh(20.0))
                .color(k.c.text_base)
                .truncate()
                .w_full(),
        )
        .role("button")
        .label(task.title.clone())
        .focusable(true)
        .press_on_return()
        .on_press(move |s: &mut App| s.edit_task(id));
    // Without a project or an estimate the title stands alone, level with its tick box.
    if !about.is_empty() {
        name = name.child(
            text(about.join(" · "))
                .font(face(12.0, 400.0).lh(17.0))
                .color(k.c.text_faint)
                .truncate()
                .w_full(),
        );
    }
    let mut line = ui::line(false, 56.0, k)
        .child(check(task, k))
        .child(ui::task_tile(project, 24.0))
        .child(name);
    if focusing {
        line = line.child(ui::pill_with(
            Some(&ui::TIMER),
            super::focus::clock(s.timer.shown),
            Some(ui::rgb(super::focus::CLOCK)),
            k,
        ));
    }
    // A narrow window keeps the room for the title; the task itself still names its owner.
    if wide && !task.owner.trim().is_empty() {
        line = line.child(ui::avatar(&task.owner, 24.0, k));
    }
    line = line.child(priority(task, k)).child(
        text(when)
            .font(face(13.0, if late { 500.0 } else { 400.0 }))
            .color(if late { k.c.danger.fg } else { k.c.text_muted })
            .w(WHEN)
            .truncate(),
    );
    if wide {
        line = line.child(focus_tool(task, focusing, k));
    }
    let mover = if late {
        btn(None, t("Reschedule"), Look::Outline, true, k)
            .on_press(move |s: &mut App| planning::reschedule(s, id, ui::today()))
    } else {
        btn(None, t("Tomorrow"), Look::Outline, true, k)
            .on_press(move |s: &mut App| planning::drop_on(s, id, ui::today() + Duration::days(1)))
    };
    line.child(mover.w(96.0).key(format!("today-move-{id}")))
        .key(format!("today-task-{id}"))
}

fn main_column(s: &App, wide: bool, k: &Kit) -> El {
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
    let head = row()
        .w_full()
        .pb(4.0)
        .gap(16.0)
        .center_y()
        .child(
            col()
                .gap(2.0)
                .child(
                    text(t("Today"))
                        .font(ui::display(26.0, 500.0))
                        .color(k.c.text_base),
                )
                .child(
                    text(calendar::long_label(now))
                        .font(face(14.0, 400.0).lh(20.0))
                        .color(k.c.text_muted),
                ),
        )
        .child(el().grow(1.0))
        .child(
            row()
                .gap(12.0)
                .center_y()
                .child(
                    text(format!("{} {} {total} {}", done.len(), t("of"), t("done")))
                        .font(face(13.0, 400.0))
                        .color(k.c.text_muted),
                )
                .child(el().w(120.0).child(ui::bar(done.len(), total, k))),
        )
        .child(
            btn(Some(&ui::MOON), t("Close the day"), Look::Outline, false, k)
                .key("today-review")
                .on_press(|s: &mut App| s.day.closing = true),
        );
    let mut body = col()
        .grow(1.0)
        .min_w(0.0)
        .h_full()
        .w(0.)
        .px(28.0)
        .py(24.0)
        .gap(12.0)
        .child(head);
    let tasks = |count: usize| {
        format!(
            "{count} {}",
            if count == 1 { t("task") } else { t("tasks") }
        )
    };
    if !overdue.is_empty() {
        let mut late = ui::group(t("Late"), &tasks(overdue.len()), k.c.danger.fg, k);
        for task in overdue.iter() {
            late = late.child(card(s, task, true, wide, k));
        }
        body = body.child(late);
    }
    if !today.is_empty() {
        let mut list = ui::group(t("Today"), &tasks(today.len()), k.c.text_base, k);
        for task in today.iter() {
            list = list.child(card(s, task, false, wide, k));
        }
        body = body.child(list);
    }
    body = body.children(super::bot_remind::untouched(s, k));
    // What is due in the next days fits here too, once today is done.
    let mut later: Vec<&Task> = s
        .store
        .tasks
        .iter()
        .filter(|task| {
            is_open(task)
                && due(task).is_some_and(|day| day > now && day <= now + Duration::days(7))
        })
        .collect();
    later.sort_by_key(|task| task.due_date);
    if !later.is_empty() {
        let mut list = ui::group(t("Can wait"), &tasks(later.len()), k.c.text_base, k);
        for task in later.iter().take(4) {
            list = list.child(waiting(s, task, wide, k));
        }
        body = body.child(list);
    }
    let line = row()
        .w_full()
        .h(40.0)
        .gap(12.0)
        .px(16.0)
        .center_y()
        .radius(10.0);
    body = body.child(if s.day.adding {
        line.fill(k.c.layer_01)
            .border(1.0, k.c.border_base)
            .child(icon(&ui::PLUS, 15.0).color(k.c.text_faint))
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
        line.border(1.0, k.c.border_base)
            .border_dash(4.0, 3.0)
            .hover_fill(k.c.hover)
            .child(icon(&ui::PLUS, 15.0).color(k.c.text_muted))
            .child(
                text(t("Add a task for today"))
                    .font(face(14.0, 400.0))
                    .color(k.c.text_muted),
            )
            .role("button")
            .label(t("Add a task for today"))
            .focusable(true)
            .press_on_return()
            .on_press(|s: &mut App| s.day.adding = true)
            .key("today-add")
    });
    for task in done {
        let id = task.id;
        let at = task
            .completed_at
            .and_then(|at| chrono::DateTime::from_timestamp(at, 0))
            .map_or(String::new(), |at| {
                format!(
                    "{} {}",
                    t("Done at"),
                    at.with_timezone(&Local).format("%H:%M")
                )
            });
        body = body.child(
            row()
                .w_full()
                .h(24.0)
                .gap(12.0)
                .px(16.0)
                .center_y()
                .child(check(task, k))
                .child(
                    el().grow(1.0)
                        .min_w(0.0)
                        .child(
                            text(task.title.clone())
                                .font(face(14.0, 400.0))
                                .color(k.c.text_faint)
                                .strike(0, task.title.len(), None)
                                .truncate(),
                        )
                        .role("button")
                        .label(task.title.clone())
                        .focusable(true)
                        .press_on_return()
                        .on_press(move |s: &mut App| s.edit_task(id)),
                )
                .child(note(at, k))
                .key(format!("today-done-{id}")),
        );
    }
    body.child(week_ahead(s, k))
}

/// A task due later this week, with a press to pull it into today.
fn waiting(s: &App, task: &Task, wide: bool, k: &Kit) -> El {
    let id = task.id;
    let project = s
        .store
        .projects
        .iter()
        .find(|project| Some(project.id) == task.project_id);
    let when = task
        .due_date
        .and_then(day_of)
        .map(super::date_picker::short_day)
        .unwrap_or_default();
    let focusing = s.timer.running.is_some() && s.timer.task == Some(id);
    let line = ui::line(false, 48.0, k)
        .child(check(task, k))
        .child(ui::task_tile(project, 24.0))
        .child(
            text(task.title.clone())
                .font(face(14.0, 500.0).lh(20.0))
                .color(k.c.text_base)
                .truncate()
                .grow(1.0)
                .w(0.0)
                .role("button")
                .label(task.title.clone())
                .focusable(true)
                .press_on_return()
                .on_press(move |s: &mut App| s.edit_task(id)),
        )
        .child(priority(task, k))
        .child(
            text(format!("{} {when}", t("Due")))
                .font(face(13.0, 400.0))
                .color(k.c.text_muted)
                .w(WHEN)
                .truncate(),
        )
        .children(wide.then(|| focus_tool(task, focusing, k)));
    line        .child(
            btn(None, t("Today"), Look::Outline, true, k)
                .w(96.0)
                .label(format!("{}: {}", t("Move to today"), task.title))
                .on_press(move |s: &mut App| planning::drop_on(s, id, ui::today()))
                .key(format!("today-pull-{id}")),
        )
        .key(format!("today-later-{id}"))
}

/// The next four days in a line: how much is due, and a sprint that ends.
fn week_ahead(s: &App, k: &Kit) -> El {
    let mut days = row()
        .w_full()
        .pt(12.0)
        .gap(24.0)
        .border_sides([1.0, 0.0, 0.0, 0.0], k.c.border_muted);
    for step in 1..=4 {
        let day = ui::today() + Duration::days(step);
        let due = s
            .store
            .tasks
            .iter()
            .filter(|task| is_open(task) && task.due_date.and_then(day_of) == Some(day))
            .count();
        let ends = s
            .store
            .sprints
            .iter()
            .find(|sprint| sprint.status == "active" && sprint.ends_at.and_then(day_of) == Some(day));
        let (about, ink) = match (ends, due) {
            (Some(sprint), _) => (format!("{} {}", sprint.name, t("ends")), ui::rgb("#35b9cf")),
            (None, 0) => (t("Nothing due").to_owned(), k.c.text_faint),
            (None, due) => (format!("{due} {}", t("due")), k.c.text_faint),
        };
        days = days.child(
            col()
                .gap(1.0)
                .role("button")
                .label(calendar::long_label(day))
                .focusable(true)
                .press_on_return()
                .key(format!("today-day-{step}"))
                .on_press(move |s: &mut App| {
                    (s.cal.selected, s.month) = (day, day);
                    s.cal.span = calendar::Span::Day;
                    s.page = Page::Calendar;
                })
                .child(
                    text(if step == 1 {
                        t("Tomorrow").to_owned()
                    } else {
                        super::date_picker::short_day(day)
                    })
                    .font(face(12.0, 500.0).lh(17.0))
                    .color(k.c.text_muted),
                )
                .child(text(about).font(face(12.0, 400.0).lh(17.0)).color(ink)),
        );
    }
    days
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
            format!("{} · {}", t("Daily review"), super::date_picker::display(date)),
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
                        .font(ui::display(28., 500.0))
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
                        .font(face(17.0, 500.0))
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
        if checked {
            selected.push((id, original));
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
                .child(ui::tick(checked, k).focusable(false))
                .child(
                    col()
                        .grow(1.)
                        .w(0.)
                        .gap(4.)
                        .child(
                            text(task.title.clone())
                                .font(face(14.0, 500.0))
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
                        .font(face(13.0, 500.0))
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
    let at = moment_in(&words);
    if add_reminder_at(s, words, at) {
        s.day.reminder = rune::TextEdit::new("");
        s.day.reminding = false;
    }
}

fn side_column(s: &App, wide: bool, k: &Kit) -> El {
    let title = |words: &'static str| {
        text(t(words))
            .font(TextStyle {
                tracking: -0.15,
                ..ui::display(16.0, 500.0)
            })
            .color(k.c.text_base)
    };
    let mut side =
        col()
            .w(if wide { 356.0 } else { 280.0 })
            .h_full()
            .px(16.0)
            .py(18.0)
            .fill(ui::side())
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
                        btn(None, t("Add reminder"), Look::Outline, true, k)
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
            list = list.child(el().pt(6.0).child(ui::eyebrow(t("Upcoming"), k)));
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
                .h(40.0)
                .pl(12.0)
                .pr(6.0)
                .center_y()
                .radius(10.0)
                .fill(k.c.layer_01)
                .border(1.0, k.c.border_muted)
                .child(icon(&ui::BELL, 14.0).color(k.c.text_muted))
                .child(text(when).font(face(13.0, 500.0)).color(k.c.text_base))
                .child(
                    el().grow(1.0).min_w(0.0).child(
                        text(words.clone())
                            .font(face(13.0, 400.0))
                            .color(k.c.text_base)
                            .truncate(),
                    ),
                )
                .child(
                    tool(&ui::TRASH, format!("{}: {words}", t("Delete reminder")), k)
                        .on_press(move |s: &mut App| {
                            super::notes_tools::ask_delete(
                                s,
                                super::notes_tools::PendingDelete::Reminder(id),
                            )
                        })
                        .key(format!("today-reminder-delete-{id}")),
                )
                .key(format!("today-reminder-{index}-{id}")),
        );
    }
    side.child(list)
}

/// The Today page, edge to edge under the top bar.
pub fn today(s: &App, k: &Kit, room: f32) -> El {
    if s.day.closing {
        return review(s, k);
    }
    let wide = room >= 1080.0;
    row()
        .key("page")
        .w_full()
        .h_full()
        .child(main_column(s, wide, k).scroll(rune::ScrollSpec::default()))
        .child(side_column(s, wide, k).scroll(rune::ScrollSpec::default()))
}
