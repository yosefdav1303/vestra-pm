//! Project evidence is read only while the weekly view is visible.
use super::date_picker::short_day;
use super::meeting_data::{self, Mode};
use super::parts::{Look, btn, face};
use super::project_page::{Sums, Tab, go, panel};
use crate::{App, Page, i18n::t, ui};
use chrono::{Datelike, Duration, Local, NaiveDate, TimeZone};
use rune::{El, col, icon, row, spacer, text};
use rune_kit::Kit;
use rusqlite::{Connection, params};
use std::collections::HashMap;

pub(super) struct Digest {
    revision: (u64, u64, Option<i64>),
    first: NaiveDate,
    changes: Vec<Event>,
    blocked: HashMap<i64, i64>,
    questions: Option<(i64, Vec<String>)>,
}

fn read(
    s: &App,
    db: &Connection,
    id: i64,
    first: NaiveDate,
    end: NaiveDate,
) -> rusqlite::Result<Digest> {
    let changes = events(db, id, start(first), start(end))?;
    let mut query = db.prepare_cached(
        "SELECT t.id, MAX(c.created_at) FROM tasks t JOIN task_comments c ON c.task_id=t.id
         WHERE t.project_id=?1 AND t.status='blocked' AND t.deleted_at IS NULL
           AND c.kind='activity' AND c.body LIKE 'Status changed from % to blocked'
         GROUP BY t.id",
    )?;
    let blocked = query
        .query_map([id], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let mut sources = db.prepare_cached(
        "SELECT id FROM notes WHERE project_id=?1 AND deleted_at IS NULL AND folder!=?2
         AND NOT EXISTS (SELECT 1 FROM meeting_outputs WHERE note_id=notes.id)
         ORDER BY updated_at DESC,id DESC",
    )?;
    let mut questions = None;
    for row in sources.query_map(params![id, super::ARCHIVE_FOLDER], |r| r.get::<_, i64>(0))? {
        let Some(note) = s.store.note(row?) else {
            continue;
        };
        let lines = meeting_data::parse(&note.body).questions;
        if !lines.is_empty() {
            questions = Some((note.id, lines));
            break;
        }
    }
    Ok(Digest {
        revision: s.store.revision(),
        first,
        changes,
        blocked,
        questions,
    })
}

struct Event {
    at: i64,
    id: i64,
    kind: String,
}

fn bounds(today: NaiveDate, previous: bool) -> (NaiveDate, NaiveDate) {
    let offset = today.weekday().num_days_from_monday() as i64 + if previous { 7 } else { 0 };
    let monday = today - Duration::days(offset);
    (monday, monday + Duration::days(7))
}

fn start(day: NaiveDate) -> i64 {
    // Some time zones skip midnight on a daylight saving transition.
    (0..24)
        .find_map(|hour| {
            Local
                .from_local_datetime(&day.and_hms_opt(hour, 0, 0)?)
                .earliest()
        })
        .map(|t| t.timestamp())
        .unwrap_or_default()
}

fn events(db: &Connection, project: i64, from: i64, until: i64) -> rusqlite::Result<Vec<Event>> {
    let mut query = db.prepare_cached(
        "WITH active AS (SELECT id,created_at,completed_at FROM tasks
            WHERE project_id=?1 AND deleted_at IS NULL AND status!='cancelled')
         SELECT created_at AS at,id,'new' FROM active WHERE created_at>=?2 AND created_at<?3
         UNION ALL
         SELECT completed_at,id,'done' FROM active WHERE completed_at>=?2 AND completed_at<?3
         UNION ALL
         SELECT c.created_at,c.task_id,c.body FROM task_comments c JOIN active a ON a.id=c.task_id
            WHERE c.kind='activity' AND c.created_at>=?2 AND c.created_at<?3
            AND c.body LIKE 'Status changed from % to %'
            AND NOT (c.body LIKE '% to done' AND c.created_at IS a.completed_at)
         UNION ALL
         SELECT m.created_at,n.id,'decision' FROM meeting_outputs m JOIN notes n ON n.id=m.note_id
            WHERE n.project_id=?1 AND n.deleted_at IS NULL AND m.kind='decision'
            AND m.created_at>=?2 AND m.created_at<?3
         ORDER BY at DESC,2 DESC LIMIT 101",
    )?;
    query
        .query_map(params![project, from, until], |r| {
            Ok(Event {
                at: r.get(0)?,
                id: r.get(1)?,
                kind: r.get(2)?,
            })
        })?
        .collect()
}

fn entry(s: &App, e: &Event, k: &Kit) -> Option<El> {
    let id = e.id;
    let date = short_day(ui::day_of(e.at)?);
    let decision = e.kind == "decision";
    let (label, source) = if decision {
        let n = s.store.note(id)?;
        (
            meeting_data::parse(&n.body)
                .decisions
                .into_iter()
                .next()
                .unwrap_or_else(|| n.title.clone()),
            "Notes".to_owned(),
        )
    } else {
        let task = s.store.task(id)?;
        let label = if e.kind == "new" {
            t("New task")
        } else {
            ui::status_label(
                e.kind
                    .rsplit_once(" to ")
                    .map_or(e.kind.as_str(), |(_, status)| status),
            )
        };
        (format!("{label} · {}", task.title), format!("TSK-{id:03}"))
    };
    Some(
        row()
            .w_full()
            .center_y()
            .gap(10.)
            .py(10.)
            .hover_fill(k.c.hover)
            .border_sides([0., 0., 1., 0.], k.c.border_muted)
            .role("button")
            .label(label.clone())
            .focusable(true)
            .press_on_return()
            .on_press(move |s: &mut App| {
                if decision {
                    super::open_note(s, id);
                    s.page = Page::Notes;
                } else {
                    s.edit_task(id);
                }
            })
            .child(ui::label(date, k).w(58.))
            .child(
                text(label)
                    .font(face(13., 520.))
                    .color(k.c.text_base)
                    .grow(1.)
                    .w(0.)
                    .wrap(),
            )
            .child(ui::label(source, k))
            .child(icon(&ui::ARROW_UP_RIGHT, 13.).color(k.c.text_muted)),
    )
}

pub(super) fn view(s: &App, id: i64, sum: &Sums, k: &Kit) -> El {
    let previous = s.projects.page.previous_week;
    let (first, end) = bounds(ui::today(), previous);
    let mut timeline = col()
        .key(format!("weekly-{first}"))
        .w(0.)
        .grow(1.)
        .gap(8.)
        .child(
            text(t("Weekly digest"))
                .font(ui::display(26., 750.))
                .color(k.c.text_base),
        )
        .child(
            row()
                .w_full()
                .center_y()
                .gap(8.)
                .child(ui::muted(
                    format!(
                        "{} – {}",
                        short_day(first),
                        short_day(end - Duration::days(1))
                    ),
                    k,
                ))
                .child(
                    btn(
                        None,
                        if previous {
                            t("This week")
                        } else {
                            t("Last week")
                        },
                        Look::Outline,
                        true,
                        k,
                    )
                    .key("weekly-switch")
                    .on_press(move |s: &mut App| s.projects.page.previous_week = !previous),
                ),
        );
    let Some(db) = s.store.reader() else {
        return timeline;
    };
    let mut cache = s.projects.page.digest.borrow_mut();
    if cache
        .as_ref()
        .is_none_or(|d| d.first != first || d.revision != s.store.revision())
    {
        match read(s, db, id, first, end) {
            Ok(digest) => *cache = Some(digest),
            Err(e) => return timeline.child(ui::muted(e.to_string(), k)),
        }
    }
    let Some(digest) = cache.as_ref() else {
        return timeline;
    };
    let changes = &digest.changes;
    if changes.is_empty() {
        timeline = timeline.child(ui::muted(t("No changes in this period."), k));
    }
    for e in changes.iter().take(100) {
        timeline = timeline.children(entry(s, e, k));
    }
    if changes.len() > 100 {
        timeline = timeline.child(ui::label(t("Showing the latest 100 changes."), k));
    }
    let mut progress = panel(k)
        .w(235.)
        .gap(12.)
        .child(ui::eyebrow(t("Current progress"), k))
        .child(ui::bar(sum.done.len(), sum.items.len(), k));
    for (status, color) in [
        ("todo", "#6bbfe8"),
        ("in_progress", "#edbe5a"),
        ("blocked", "#f2716b"),
        ("review", "#a78bfa"),
        ("done", "#4fcf8c"),
    ] {
        let count = sum
            .items
            .iter()
            .filter(|task| task.status == status)
            .count();
        progress = progress.child(
            row()
                .w_full()
                .center_y()
                .gap(8.)
                .child(rune::el().size(7., 7.).radius(4.).fill(ui::rgb(color)))
                .child(ui::muted(ui::status_label(status), k))
                .child(spacer())
                .child(
                    text(count.to_string())
                        .font(face(14., 660.))
                        .color(k.c.text_base),
                ),
        );
    }
    progress = progress.child(
        btn(Some(&ui::KANBAN), t("Open Board"), Look::Outline, false, k)
            .key("weekly-board")
            .on_press(|s: &mut App| go(s, Tab::Board)),
    );
    if previous {
        return row().w_full().gap(22.).child(timeline).child(progress);
    }
    for task in sum.open.iter().filter(|t| t.status == "blocked") {
        let task_id = task.id;
        let since = digest.blocked.get(&task_id).copied().and_then(ui::day_of);
        let label = since.map_or_else(
            || t("Blocked").to_owned(),
            |day| format!("{} {}", t("Blocked since"), short_day(day)),
        );
        timeline = timeline.child(
            col()
                .w_full()
                .gap(5.)
                .padding(12.)
                .radius(9.)
                .fill(ui::rgb("#edbe5a").alpha(0.09))
                .role("button")
                .label(task.title.clone())
                .focusable(true)
                .press_on_return()
                .key(format!("weekly-blocked-{task_id}"))
                .on_press(move |s: &mut App| s.edit_task(task_id))
                .child(text(label).font(face(12., 600.)).color(ui::rgb("#edbe5a")))
                .child(
                    text(task.title.clone())
                        .font(face(14., 600.))
                        .color(k.c.text_base)
                        .w_full()
                        .wrap(),
                ),
        );
    }
    if let Some((note, questions)) = &digest.questions {
        let note = *note;
        timeline = timeline.child(ui::eyebrow(t("Open questions"), k).pt(10.));
        if let Some(source) = s.store.note(note) {
            timeline = timeline.child(ui::label(source.title.clone(), k).w_full().truncate());
        }
        for line in questions {
            timeline = timeline.child(ui::muted(line.clone(), k).w_full().wrap());
        }
        timeline = timeline.child(
            row().w_full().child(
                btn(
                    Some(&ui::NOTES),
                    t("Prepare agenda"),
                    Look::Primary,
                    false,
                    k,
                )
                .key("weekly-agenda")
                .on_press(move |s: &mut App| super::meeting::open(s, note, Mode::Agenda)),
            ),
        );
    }
    row().w_full().gap(22.).child(timeline).child(progress)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weeks_cross_years_and_include_only_dated_project_activity() {
        let sunday = NaiveDate::from_ymd_opt(2027, 1, 3).unwrap();
        let (first, end) = bounds(sunday, false);
        assert_eq!(first, NaiveDate::from_ymd_opt(2026, 12, 28).unwrap());
        assert_eq!(bounds(sunday, true).1, first);
        let from = start(first);
        let until = start(end);
        let mut db = vestra_core::open_database(std::path::Path::new(":memory:")).unwrap();
        let project = vestra_core::create_project(&db, "OPICS".into(), String::new(), None)
            .unwrap()
            .id;
        let id = vestra_core::create_task(
            &mut db,
            "Verify".into(),
            String::new(),
            "medium".into(),
            Some(project),
            None,
        )
        .unwrap()
        .id;
        db.execute(
            "UPDATE tasks SET created_at=?1,completed_at=?2,status='done' WHERE id=?3",
            params![from, until, id],
        )
        .unwrap();
        db.execute("INSERT INTO task_comments(task_id,kind,body,created_at) VALUES(?1,'activity','Status changed from todo to blocked',?2)",params![id,until-1]).unwrap();
        let changes = events(&db, project, from, until).unwrap();
        assert_eq!(changes.len(), 2);
        assert!(changes[0].kind.ends_with("to blocked"));
        assert_eq!(changes[1].kind, "new");
        assert_eq!(
            events(&db, project, until, until + 1).unwrap()[0].kind,
            "done"
        );
        assert!(events(&db, project + 1, from, until).unwrap().is_empty());
    }
}
