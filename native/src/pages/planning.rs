//! Local calendar time, separate work sessions and due dates.
use super::{
    calendar::{Span, clock, long_label},
    notch::reminders,
    parts::{Look, btn, face},
};
use crate::{
    App, Page,
    i18n::t,
    ui::{self, day_of, is_open, today},
};
use chrono::{Local, NaiveDate, NaiveTime, TimeZone, Timelike};
use rune::{El, TextEdit, col, el, row, text};
use rune_kit::{Kit, TextInput};
use rusqlite::Connection;

pub struct Draft {
    task: i64,
    original: Option<i64>,
    date: rune_kit::DateFieldState,
    time: TextEdit,
    end: Option<TextEdit>,
    remind: bool,
}

pub(super) fn on_date(day: NaiveDate, before: Option<i64>) -> Option<i64> {
    let Some(at) = before else {
        return ui::noon(day);
    };
    let local = Local.timestamp_opt(at, 0).single()?;
    if local.date_naive() == day {
        return Some(at);
    }
    day.and_time(local.time())
        .and_local_timezone(Local)
        .earliest()
        .map(|v| v.timestamp())
}

pub(super) fn insert_task(
    tx: &rusqlite::Transaction<'_>,
    title: &str,
    project: Option<i64>,
    due: Option<i64>,
) -> Result<i64, String> {
    tx.execute(
        "INSERT INTO tasks(title,status,priority,project_id,due_date,needs_triage,created_at,updated_at)
         VALUES(?1,'backlog','medium',?2,?3,0,?4,?4)",
        rusqlite::params![title, project, due, Local::now().timestamp()],
    ).map_err(|e| e.to_string())?;
    let id = tx.last_insert_rowid();
    vestra_core::add_task_activity(tx, id, "Task created")?;
    Ok(id)
}

pub(super) fn change_due(db: &Connection, id: i64, due: Option<i64>) -> Result<(), String> {
    let task = vestra_core::get_task(db, id)?;
    vestra_core::update_task(
        db,
        id,
        task.title,
        task.description,
        task.priority,
        task.owner,
        task.estimate,
        task.requirement,
        task.project_id,
        task.sprint_id,
        due,
        task.start_date,
        None,
    )?;
    Ok(())
}

pub(super) fn at(day: NaiveDate, time: &str) -> Option<i64> {
    let time = NaiveTime::parse_from_str(time.trim(), "%H:%M").ok()?;
    Some(
        day.and_time(time)
            .and_local_timezone(Local)
            .earliest()?
            .timestamp(),
    )
}

fn collision(tasks: &[vestra_core::Task], id: i64, when: i64) -> Option<&str> {
    tasks
        .iter()
        .find(|other| {
            other.id != id
                && is_open(other)
                && other
                    .due_date
                    .is_some_and(|due| due.div_euclid(60) == when.div_euclid(60))
        })
        .map(|task| task.title.as_str())
}

fn move_due(db: &mut Connection, id: i64, original: Option<i64>, time: i64) -> Result<(), String> {
    let tx = db.transaction().map_err(|e| e.to_string())?;
    let task = vestra_core::get_task(&tx, id)?;
    if task.due_date != original || task.deleted_at.is_some() {
        return Err(t("Task changed. Review it again.").into());
    }
    change_due(&tx, id, Some(time))?;
    tx.commit().map_err(|e| e.to_string())
}

pub(super) fn drop_on(s: &mut App, id: i64, day: NaiveDate) {
    let due = s.store.task(id).and_then(|t| t.due_date);
    if let Some(time) =
        on_date(day, due).filter(|time| collision(&s.store.tasks, id, *time).is_none())
    {
        if s.store.write(|db| move_due(db, id, due, time)).is_some() && s.page == Page::Calendar {
            s.cal.selected = day;
        }
    } else {
        reschedule(s, id, day);
    }
}

fn open(s: &mut App, id: i64, day: NaiveDate, time: String, end: Option<TextEdit>) {
    s.cal.selected = day;
    s.month = day;
    s.cal.span = Span::Day;
    s.cal.hand.days.clear();
    s.page = Page::Calendar;
    s.cal.plan = Some(Draft {
        task: id,
        original: s.store.task(id).and_then(|task| task.due_date),
        date: rune_kit::DateFieldState::new(Some(super::date_picker::value(day))),
        time: TextEdit::new(time),
        end,
        remind: true,
    });
}

pub(super) fn reschedule(s: &mut App, id: i64, day: NaiveDate) {
    let time = s
        .store
        .task(id)
        .and_then(|task| task.due_date)
        .map(clock)
        .unwrap_or_else(|| "12:00".into());
    open(s, id, day, time, None);
}

fn free(s: &App, start: i64, end: i64) -> bool {
    !s.store
        .planned
        .iter()
        .any(|b| b.start < end && b.end > start)
}

const SESSION_SECONDS: i64 = 45 * 60;

fn slot(s: &App, day: NaiveDate, before: Option<i64>) -> Option<i64> {
    let now = Local::now().timestamp();
    let alerts = reminders(s);
    (0..96)
        .filter_map(|n| at(day, &format!("{:02}:{:02}", n / 4, n % 4 * 15)))
        .filter(|&start| {
            start >= now
                && day_of(start + SESSION_SECONDS) == Some(day)
                && before.is_none_or(|due| start + SESSION_SECONDS <= due)
        })
        .find(|&start| {
            let end = start + SESSION_SECONDS;
            free(s, start, end)
                && !alerts
                    .iter()
                    .any(|r| r.2.is_some_and(|v| (start..end).contains(&v)))
                && !s.store.tasks.iter().any(|task| {
                    is_open(task) && task.due_date.is_some_and(|v| (start..end).contains(&v))
                })
        })
}

pub(super) fn start(s: &mut App, id: i64, day: NaiveDate) {
    let due = s.store.task(id).and_then(|t| t.due_date);
    let day = day.max(today());
    let start = slot(s, day, due).or_else(|| slot(s, day, None));
    let (day, time, end) = match start {
        Some(start) => (day, clock(start), clock(start + SESSION_SECONDS)),
        None => (
            day.succ_opt().unwrap_or(day),
            "09:00".to_owned(),
            "09:45".to_owned(),
        ),
    };
    open(s, id, day, time, Some(TextEdit::new(end)));
}

pub(super) fn suggestion(s: &App, k: &Kit) -> Option<El> {
    let now = Local::now().timestamp();
    let time = slot(s, today(), None)?;
    let task = s
        .store
        .tasks
        .iter()
        .filter(|task| {
            is_open(task)
                && task
                    .due_date
                    .is_some_and(|at| day_of(at) == Some(today()) && at >= time + SESSION_SECONDS)
                && !s
                    .store
                    .planned
                    .iter()
                    .any(|b| b.task == task.id && b.end > now)
        })
        .min_by_key(|task| task.due_date)?;
    let id = task.id;
    Some(
        col()
            .w_full()
            .padding(12.0)
            .gap(8.0)
            .radius(14.0)
            .fill(k.c.layer_01)
            .border(1.0, k.c.border_base)
            .child(
                text(format!(
                    "{} · {} – {}",
                    t("Suggested work time"),
                    clock(time),
                    clock(time + SESSION_SECONDS)
                ))
                .font(face(12.0, 500.0))
                .color(k.c.text_muted),
            )
            .child(
                text(task.title.clone())
                    .font(face(14.0, 500.0))
                    .color(k.c.text_base)
                    .truncate(),
            )
            .child(
                row()
                    .gap(8.)
                    .child(
                        btn(None, t("Schedule"), Look::Primary, true, k)
                            .key("accept-block")
                            .on_press(move |s: &mut App| {
                                save_block(s, id, time, time + SESSION_SECONDS, false)
                            }),
                    )
                    .child(
                        btn(None, t("Change time"), Look::Ghost, true, k)
                            .key("adjust-block")
                            .on_press(move |s: &mut App| start(s, id, today())),
                    ),
            ),
    )
}

fn insert_block(
    db: &Connection,
    id: i64,
    start: i64,
    end: i64,
    remind: bool,
) -> Result<(), String> {
    let tx = db.unchecked_transaction().map_err(|e| e.to_string())?;
    let count=tx.execute(
        "INSERT INTO work_blocks(task_id,starts_at,ends_at,remind)
        SELECT id,?2,?3,?4 FROM tasks WHERE id=?1 AND deleted_at IS NULL AND status NOT IN ('done','cancelled')
        AND NOT EXISTS (SELECT 1 FROM work_blocks b JOIN tasks other ON b.task_id=other.id
         WHERE b.starts_at < ?3 AND b.ends_at > ?2 AND other.deleted_at IS NULL AND other.status NOT IN ('done','cancelled'))",
        rusqlite::params![id,start,end,remind],
    ).map_err(|e|e.to_string())?;
    if count == 0 {
        return Err(t("This time is no longer available.").into());
    }
    tx.execute(
        "DELETE FROM work_blocks WHERE starts_at < ?2 AND ends_at > ?1
         AND task_id IN (SELECT id FROM tasks WHERE deleted_at IS NOT NULL OR status IN ('done','cancelled'))",
        [start, end],
    ).map_err(|e| e.to_string())?;
    tx.commit().map_err(|e| e.to_string())
}

fn save_block(s: &mut App, id: i64, start: i64, end: i64, remind: bool) {
    if start < Local::now().timestamp() {
        s.store.error = Some(t("This time is no longer available.").into());
        return;
    }
    if s.store
        .write(|db| insert_block(db, id, start, end, remind))
        .is_some()
    {
        s.cal.plan = None;
        s.cal.selected = day_of(start).unwrap_or(s.cal.selected);
        s.month = s.cal.selected;
    }
}

fn field(
    edit: &TextEdit,
    label: &'static str,
    key: &'static str,
    get: fn(&mut App) -> &mut TextEdit,
    k: &Kit,
) -> El {
    col()
        .grow(1.)
        .w(0.)
        .gap(6.)
        .child(text(t(label)).font(face(12.0, 500.0)).color(k.c.text_muted))
        .child(
            TextInput::new(edit)
                .width(None)
                .on_edit(get)
                .build(k)
                .key(key)
                .label(t(label)),
        )
}

pub(super) fn panel(s: &App, k: &Kit, layer: &mut Vec<El>) -> Option<El> {
    let d = s.cal.plan.as_ref()?;
    let id = d.task;
    let task = s.store.task(id)?;
    let session = d.end.is_some();
    let date = super::date_picker::selected(&d.date);
    let start = date.and_then(|day| at(day, &d.time.text));
    let end = date.and_then(|day| at(day, &d.end.as_ref()?.text));
    let mut pane = col()
        .w(315.)
        .h_full()
        .padding(22.)
        .gap(18.)
        .fill(k.c.layer_01)
        .scroll(rune::ScrollSpec::default())
        .child(
            text(if session {
                t("Work session")
            } else {
                t("Change due date")
            })
            .font(ui::display(19., 500.0))
            .color(k.c.text_base),
        )
        .child(
            text(task.title.clone())
                .font(face(17.0, 500.0))
                .color(k.c.text_base)
                .w_full()
                .wrap(),
        );
    if let Some(original) = task.due_date {
        pane = pane.child(
            text(format!(
                "{} · {} {}",
                t("Due"),
                super::date_picker::display(day_of(original)?),
                clock(original)
            ))
            .font(face(12.0, 500.0))
            .color(k.c.text_muted),
        );
    }
    let mut times = row().w_full().gap(10.).child(field(
        &d.time,
        "Time",
        "plan-time",
        |s| &mut s.cal.plan.as_mut().unwrap().time,
        k,
    ));
    if let Some(end) = &d.end {
        times = times.child(field(
            end,
            "End",
            "plan-end",
            |s| s.cal.plan.as_mut().unwrap().end.as_mut().unwrap(),
            k,
        ));
    }
    pane = pane
        .child(super::date_picker::field(
            &d.date,
            "plan-date",
            t("Date"),
            super::date_picker::Style::Required,
            |s| &mut s.cal.plan.as_mut().unwrap().date,
            k,
            layer,
        ))
        .child(times);
    let mut valid = start.is_some();
    let mut info = t("Enter a valid date and time (HH:MM).").to_owned();
    if let (Some(day), Some(start)) = (date, start) {
        info = format!("{} · {}", long_label(day), clock(start));
        if session {
            valid = end.is_some_and(|end| end > start && free(s, start, end))
                && start >= Local::now().timestamp();
            if !valid {
                info = t("Choose a free time in the future with the end after the start.").into()
            } else if task.due_date.is_some_and(|due| end.unwrap() > due) {
                info = t("This session ends after the deadline.").into()
            }
            let label = if d.remind {
                t("Reminder · 5 minutes before")
            } else {
                t("Reminder off")
            };
            pane = pane
                .child(
                    btn(Some(&ui::BELL), label, Look::Outline, false, k)
                        .key("plan-alert")
                        .on_press(|s: &mut App| {
                            if let Some(p) = &mut s.cal.plan {
                                p.remind = !p.remind;
                            }
                        }),
                )
                .child(
                    text(t("Scheduling a session keeps the original due date."))
                        .font(face(13.0, 400.0))
                        .color(k.c.text_muted)
                        .wrap()
                        .w_full(),
                );
        } else if let Some(conflict) = collision(&s.store.tasks, id, start) {
            let mut options = row().gap(8.);
            for delta in [-5400, 3600] {
                let alt = start + delta;
                if day_of(alt) == date && collision(&s.store.tasks, id, alt).is_none() {
                    options = options.child(
                        btn(None, &clock(alt), Look::Outline, false, k)
                            .key(format!("alt-{delta}"))
                            .on_press(move |s: &mut App| {
                                if let Some(d) = &mut s.cal.plan {
                                    d.time = TextEdit::new(clock(alt))
                                }
                            }),
                    );
                }
            }
            pane = pane
                .child(
                    text(format!("{} · {}", t("Possible time conflict"), conflict))
                        .font(face(14.0, 500.0))
                        .color(ui::rgb("#edbe5a"))
                        .w_full()
                        .wrap(),
                )
                .child(options);
        }
    }
    pane = pane
        .child(
            text(info)
                .font(face(13.0, 500.0))
                .color(if valid { k.c.text_base } else { k.c.danger.fg })
                .w_full()
                .wrap(),
        )
        .child(el().grow(1.));
    if let Some(start) = start.filter(|_| valid) {
        let remind = d.remind;
        let original = d.original;
        let label = if session {
            t("Save session").to_owned()
        } else {
            format!("{} · {}", t("Move"), clock(start))
        };
        pane = pane.child(
            btn(None, &label, Look::Primary, false, k)
                .key("plan-save")
                .on_press(move |s: &mut App| {
                    if let Some(end) = end {
                        save_block(s, id, start, end, remind)
                    } else if s
                        .store
                        .write(|db| move_due(db, id, original, start))
                        .is_some()
                    {
                        s.cal.plan = None;
                        s.cal.selected = day_of(start).unwrap_or(s.cal.selected);
                        s.month = s.cal.selected;
                    }
                }),
        );
    }
    Some(
        pane.children(
            s.store
                .error
                .as_ref()
                .map(|e| text(e.clone()).color(k.c.danger.fg).wrap().w_full()),
        )
        .child(
            btn(None, t("Cancel"), Look::Ghost, false, k)
                .key("plan-cancel")
                .on_press(|s: &mut App| s.cal.plan = None),
        ),
    )
}

pub(super) fn timeline(s: &App, day: NaiveDate, k: &Kit) -> El {
    let mut events: Vec<(i64, El)> = Vec::new();
    let line = |time: i64, label: String, badge: El| {
        row()
            .w_full()
            .min_h(40.)
            .gap(12.)
            .center_y()
            .child(
                text(clock(time))
                    .font(face(12.0, 500.0))
                    .color(k.c.text_muted)
                    .w(38.),
            )
            .child(
                row()
                    .grow(1.)
                    .w(0.)
                    .min_h(40.)
                    .pl(8.)
                    .pr(12.)
                    .gap(8.)
                    .center_y()
                    .radius(10.)
                    .fill(k.c.layer_01)
                    .border(1., k.c.border_muted)
                    .child(badge)
                    .child(
                        text(label)
                            .font(face(13.0, 500.0).lh(18.))
                            .color(k.c.text_base)
                            .truncate()
                            .grow(1.)
                            .w(0.),
                    ),
            )
    };
    let badge = |glyph, tone: usize| ui::tile(glyph, ui::tone(tone), 20.);
    if s.page != Page::Calendar || s.cal.tasks {
        for task in s
            .store
            .tasks
            .iter()
            .filter(|t| is_open(t) && t.due_date.and_then(day_of) == Some(day))
        {
            let time = task.due_date.unwrap();
            let id = task.id;
            events.push((
                time,
                line(
                    time,
                    format!("{} · {}", t("Due"), task.title),
                    s.store
                        .projects
                        .iter()
                        .find(|project| Some(project.id) == task.project_id)
                        .map_or_else(
                            || badge(&ui::FLAG, 5),
                            |project| ui::project_tile(project, 20.),
                        ),
                )
                .key(format!("deadline-{id}"))
                .role("button")
                .label(task.title.clone())
                .focusable(true)
                .press_on_return()
                .on_press(move |s: &mut App| s.edit_task(id)),
            ));
        }
    }
    for session in s
        .store
        .focus
        .iter()
        .filter(|v| day_of(v.started_at) == Some(day))
    {
        let title = session
            .task_id
            .and_then(|id| s.store.task(id))
            .map_or("Focus", |t| t.title.as_str());
        events.push((
            session.started_at,
            line(
                session.started_at,
                format!("{}, {} {}", title, session.seconds / 60, t("min")),
                badge(&ui::TIMER, 3),
            ),
        ));
    }
    for (_, words, when) in reminders(s)
        .into_iter()
        .filter(|_| s.page == Page::Calendar)
    {
        if let Some(time) = when.filter(|&time| day_of(time) == Some(day)) {
            events.push((time, line(time, words, badge(&ui::BELL, 2))));
        }
    }
    for block in s
        .store
        .planned
        .iter()
        .filter(|b| day_of(b.start) == Some(day))
    {
        let (id, task) = (block.id, block.task);
        events.push((
            block.start,
            line(
                block.start,
                format!("{} · {} {}", block.title, t("until"), clock(block.end)),
                badge(&ui::TIMER, 4),
            )
            .child(
                btn(Some(&ui::TIMER), "Focus", Look::Ghost, true, k)
                    .key(format!("run-block-{id}"))
                    .on_press(move |s: &mut App| focus(s, task)),
            )
            .child(
                super::parts::tool(&ui::TRASH, t("Remove session"), false, k)
                    .key(format!("remove-block-{id}"))
                    .on_press(move |s: &mut App| {
                        s.store.write(|db| {
                            db.execute("DELETE FROM work_blocks WHERE id=?1", [id])
                                .map_err(|e| e.to_string())
                        });
                    }),
            ),
        ));
    }
    if day == today() && !events.is_empty() {
        let now = Local::now().timestamp();
        let tone = ui::rgb("#ff9f5a");
        events.push((
            now,
            row()
                .w_full()
                .h(20.)
                .gap(12.)
                .center_y()
                .child(text(clock(now)).font(face(12.0, 500.0)).color(tone).w(38.))
                .child(
                    row()
                        .grow(1.)
                        .center_y()
                        .child(el().size(8., 8.).radius(4.).fill(tone))
                        .child(el().grow(1.).h(1.).fill(tone)),
                ),
        ));
    }
    events.sort_by_key(|e| e.0);
    let calendar = s.page == Page::Calendar;
    let mut list = col().w_full().gap(7.);
    let hour_line = |hour: u32| {
        row()
            .w_full()
            .h(35.)
            .center_y()
            .gap(14.)
            .child(ui::muted(format!("{hour:02}:00"), k))
            .child(el().grow(1.).h(1.).fill(k.c.border_muted))
    };
    if calendar {
        list = list
            .grow(1.)
            .min_h(0.)
            .px(25.)
            .py(16.)
            .scroll(rune::ScrollSpec::default())
            .child(
                text(long_label(day))
                    .font(ui::display(18., 500.0))
                    .color(k.c.text_base),
            );
    }
    if events.is_empty() {
        list = list.child(ui::muted(t("Nothing scheduled on this date."), k));
    }
    let mut hour = 8;
    for (time, event) in events {
        let h = Local
            .timestamp_opt(time, 0)
            .single()
            .map_or(0, |d| d.hour());
        if calendar {
            while hour < h.min(19) {
                list = list.child(hour_line(hour));
                hour += 1;
            }
            hour = hour.max(h + 1);
        }
        list = list.child(event);
    }
    if calendar {
        for hour in hour..19 {
            list = list.child(hour_line(hour));
        }
    }
    list
}

pub(super) fn focus(s: &mut App, id: i64) {
    if s.timer.running.is_none() && s.timer.paused.is_none() {
        s.timer.task = Some(id);
        s.timer.on_break = false;
        s.timer.start();
    }
    s.page = Page::Focus;
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn moving_preserves_local_time_even_across_a_month() {
        let day = NaiveDate::from_ymd_opt(2026, 12, 31).unwrap();
        for time in ["00:00", "12:00", "16:30", "23:59"] {
            let next = day.succ_opt().unwrap();
            assert_eq!(on_date(next, at(day, time)), at(next, time));
        }
        assert_eq!(on_date(day, None), ui::noon(day));
    }
    #[test]
    fn collision_checks_open_deadlines_within_the_same_minute() {
        let mut task = vestra_core::Task {
            id: 1,
            title: "Submit".into(),
            due_date: Some(121),
            ..Default::default()
        };
        assert_eq!(
            collision(std::slice::from_ref(&task), 2, 179),
            Some("Submit")
        );
        assert_eq!(collision(std::slice::from_ref(&task), 1, 120), None);
        assert_eq!(collision(std::slice::from_ref(&task), 2, 180), None);
        task.status = "done".into();
        assert_eq!(collision(&[task], 2, 120), None);
    }
    #[test]
    fn planning_never_changes_due_or_counts_as_completed_focus() {
        let mut db = vestra_core::open_database(std::path::Path::new(":memory:")).unwrap();
        let id = vestra_core::create_task(
            &mut db,
            "Design".into(),
            "".into(),
            "medium".into(),
            None,
            None,
        )
        .unwrap()
        .id;
        move_due(&mut db, id, None, 9000).unwrap();
        assert!(move_due(&mut db, id, None, 9500).is_err());
        insert_block(&db, id, 600, 3300, true).unwrap();
        assert!(insert_block(&db, id, 1200, 3900, false).is_err());
        insert_block(&db, id, 3300, 6000, false).unwrap();
        assert_eq!(vestra_core::get_task(&db, id).unwrap().due_date, Some(9000));
        assert!(vestra_core::list_focus_sessions(&db).unwrap().is_empty());
        let other = vestra_core::create_task(
            &mut db,
            "New".into(),
            "".into(),
            "medium".into(),
            None,
            None,
        )
        .unwrap();
        db.execute("UPDATE tasks SET status='done' WHERE id=?1", [id])
            .unwrap();
        insert_block(&db, other.id, 600, 3300, false).unwrap();
        db.execute("UPDATE tasks SET status='todo' WHERE id=?1", [id])
            .unwrap();
        let slots: i64 = db
            .query_row(
                "SELECT COUNT(*) FROM work_blocks WHERE task_id=?1",
                [id],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(slots, 1);
    }
}
