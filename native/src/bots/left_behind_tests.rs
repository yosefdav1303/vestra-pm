use super::super::parse_at;
use super::*;

fn db() -> Connection {
    vestra_core::open_database(":memory:".as_ref()).unwrap()
}

/// June 2026 starts on a Monday.
fn at(day: u32, hour: u32, minute: u32) -> DateTime<Local> {
    Local
        .with_ymd_and_hms(2026, 6, day, hour, minute, 0)
        .unwrap()
}

fn seeded(db: &Connection) -> Fleet {
    let mut fleet = Fleet::load(db).unwrap();
    fleet.seed_reminder(db).unwrap();
    fleet
}

fn task(
    db: &Connection,
    title: &str,
    status: &str,
    due: Option<DateTime<Local>>,
    changed: DateTime<Local>,
) -> i64 {
    db.execute(
        "INSERT INTO tasks(title,status,due_date,created_at,updated_at) VALUES(?1,?2,?3,?4,?4)",
        params![title, status, due.map(|d| d.timestamp()), changed.timestamp()],
    )
    .unwrap();
    db.last_insert_rowid()
}

fn reasons(fleet: &Fleet) -> Vec<Reason> {
    match &fleet.runs[0].extra {
        Extra::Reminder { reasons, .. } => reasons.clone(),
        other => panic!("{other:?}"),
    }
}

#[test]
fn says_why_each_task_is_left_behind_most_urgent_first() {
    let mut db = db();
    let mut fleet = seeded(&db);
    let still = task(&db, "Still", "in_progress", None, at(6, 8, 0));
    let today = task(&db, "Today", "todo", Some(at(10, 17, 0)), at(9, 8, 0));
    let late = task(&db, "Late", "backlog", Some(at(8, 17, 0)), at(9, 8, 0));
    task(&db, "Moving", "in_progress", None, at(8, 8, 0));
    task(&db, "Started today", "in_progress", Some(at(10, 17, 0)), at(9, 8, 0));
    task(&db, "Waiting", "todo", None, at(1, 8, 0));
    task(&db, "Closed", "done", Some(at(8, 17, 0)), at(1, 8, 0));
    task(&db, "Cancelled", "cancelled", Some(at(8, 17, 0)), at(1, 8, 0));
    let gone = task(&db, "Deleted", "todo", Some(at(8, 17, 0)), at(1, 8, 0));
    db.execute("UPDATE tasks SET deleted_at=1 WHERE id=?", [gone])
        .unwrap();
    assert!(fleet.tick_at(&mut db, at(10, 9, 0)).unwrap());
    let run = &fleet.runs[0];
    assert_eq!(run.tasks, [late, today, still]);
    assert_eq!(
        reasons(&fleet),
        [Reason::Late(2), Reason::Today, Reason::Untouched(4)]
    );
    assert!(run.bot == 0 && run.job.is_none());
    assert_eq!((run.unread(), fleet.unread(0)), (false, 0), "a reminder is not a report of the bot");
    fleet.news(&mut db, false).unwrap();
    assert_eq!(super::super::news::waiting(&db).len(), 1, "it waits in the Notch");
}

#[test]
fn every_report_is_new_only_until_it_is_opened() {
    let mut db = db();
    let mut fleet = seeded(&db);
    task(&db, "Late", "todo", Some(at(8, 17, 0)), at(9, 8, 0));
    fleet.tick_at(&mut db, at(10, 9, 0)).unwrap();
    let id = fleet.runs[0].id;
    let mut run = fleet.runs[0].clone();
    fleet.seen(&mut db, id).unwrap();
    let mut read = fleet.runs[0].clone();
    for extra in [Extra::Plain, Extra::Failed(super::super::Fix::Again), Extra::Answer] {
        (run.extra, read.extra) = (extra.clone(), extra);
        assert!(run.unread() && !read.unread());
    }
}

#[test]
fn the_number_of_new_reports_falls_once_for_each_and_all_at_once_for_one_bot() {
    let mut db = db();
    let mut fleet = seeded(&db);
    let other = fleet.add_scoped(&mut db, "Riset".into(), String::new(), None).unwrap();
    for bot in [0, 0, 0, other] {
        super::super::news::add(&db, bot, None, None, at(10, 9, 0), "Harga", "Isi", &[], &Extra::Plain).unwrap();
    }
    fleet.refresh(&db).unwrap();
    fleet.news(&mut db, false).unwrap();
    assert_eq!((fleet.unread(0), fleet.unread(other)), (3, 1));
    let id = fleet.runs.iter().find(|run| run.bot == 0).unwrap().id;
    for _ in 0..2 {
        fleet.seen(&mut db, id).unwrap();
        assert_eq!(fleet.unread(0), 2, "opened twice");
    }
    fleet.seen_all(&mut db, 0).unwrap();
    assert_eq!((fleet.unread(0), fleet.unread(other)), (0, 1));
    assert_eq!(super::super::news::waiting(&db).len(), 1, "their cards in the Notch are closed too");
}

#[test]
fn every_kind_of_change_counts_as_touching_a_task() {
    let mut db = db();
    let mut fleet = seeded(&db);
    let old = at(1, 8, 0);
    let fresh = at(9, 8, 0).timestamp();
    let left = task(&db, "Left", "in_progress", None, old);
    let comment = task(&db, "Comment", "in_progress", None, old);
    let parent = task(&db, "Parent", "in_progress", None, old);
    let focused = task(&db, "Focused", "in_progress", None, old);
    db.execute(
        "INSERT INTO task_comments(task_id,body,created_at) VALUES(?,'Hi',?)",
        [comment, fresh],
    )
    .unwrap();
    db.execute(
        "INSERT INTO tasks(title,parent_id,created_at,updated_at) VALUES('Child',?1,?2,?2)",
        [parent, fresh],
    )
    .unwrap();
    db.execute(
        "INSERT INTO focus_sessions(task_id,started_at,seconds) VALUES(?,?,60)",
        [focused, fresh],
    )
    .unwrap();
    assert!(fleet.tick_at(&mut db, at(10, 9, 0)).unwrap());
    assert_eq!(fleet.runs[0].tasks, [left]);
}

#[test]
fn lists_five_and_brings_the_rest_the_next_day() {
    let mut db = db();
    let mut fleet = seeded(&db);
    let ids: Vec<_> = (0..7)
        .map(|n| task(&db, &format!("T{n}"), "todo", Some(at(5, 9, 0)), at(1, 8, 0)))
        .collect();
    db.execute("UPDATE tasks SET priority='urgent' WHERE id=?", [ids[6]])
        .unwrap();
    fleet.tick_at(&mut db, at(10, 9, 0)).unwrap();
    let run = &fleet.runs[0];
    assert_eq!(run.tasks, [ids[6], ids[0], ids[1], ids[2], ids[3]]);
    assert!(matches!(run.extra, Extra::Reminder { more: 2, .. }));
    assert!(run.body.contains(&others(2)));
    fleet.tick_at(&mut db, at(11, 9, 0)).unwrap();
    assert_eq!(fleet.runs[0].tasks, [ids[4], ids[5]]);
}

#[test]
fn reminds_once_a_day_across_windows_and_restarts() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.db");
    let mut one = vestra_core::open_database(&path).unwrap();
    let mut two = vestra_core::open_database(&path).unwrap();
    let mut first = seeded(&one);
    let mut second = seeded(&two);
    task(&one, "Late", "todo", Some(at(8, 9, 0)), at(1, 8, 0));
    assert!(!first.tick_at(&mut one, at(10, 8, 59)).unwrap());
    assert!(first.tick_at(&mut one, at(10, 9, 0)).unwrap());
    assert!(!second.tick_at(&mut two, at(10, 9, 0)).unwrap());
    assert!(!seeded(&one).tick_at(&mut one, at(10, 18, 0)).unwrap());
    task(&one, "New", "todo", Some(at(8, 9, 0)), at(10, 10, 0));
    assert!(!first.tick_at(&mut one, at(10, 19, 0)).unwrap());
    assert!(first.tick_at(&mut one, at(11, 9, 0)).unwrap());
    assert_eq!(first.runs.len(), 2);
}

#[test]
fn a_missed_time_catches_up_once_when_the_app_opens() {
    let mut db = db();
    let mut fleet = seeded(&db);
    task(&db, "Late", "todo", Some(at(1, 9, 0)), at(1, 8, 0));
    fleet.tick_at(&mut db, at(3, 9, 0)).unwrap();
    let mut fleet = seeded(&db);
    assert!(fleet.tick_at(&mut db, at(10, 16, 0)).unwrap());
    assert!(!fleet.tick_at(&mut db, at(10, 16, 1)).unwrap());
    assert_eq!(fleet.runs.len(), 2);

    // Mondays only, closed on Monday the 15th, opened on Tuesday morning.
    let mut weekly = fleet.reminder(0).unwrap().clone();
    weekly.days = 1;
    fleet.set_reminder(&mut db, &weekly, at(12, 10, 0)).unwrap();
    assert!(fleet.tick_at(&mut db, at(16, 7, 0)).unwrap());
    assert!(!fleet.tick_at(&mut db, at(17, 9, 0)).unwrap());
    assert_eq!(fleet.runs.len(), 3);
}

#[test]
fn repeats_an_unchanged_task_only_after_three_days() {
    let mut db = db();
    let mut fleet = seeded(&db);
    let id = task(&db, "Late", "todo", Some(at(8, 9, 0)), at(1, 8, 0));
    assert!(fleet.tick_at(&mut db, at(10, 9, 0)).unwrap());
    assert!(!fleet.tick_at(&mut db, at(11, 9, 0)).unwrap());
    assert!(!fleet.tick_at(&mut db, at(12, 9, 0)).unwrap());
    assert!(fleet.tick_at(&mut db, at(13, 9, 0)).unwrap());
    db.execute(
        "UPDATE tasks SET updated_at=? WHERE id=?",
        [at(13, 12, 0).timestamp(), id],
    )
    .unwrap();
    assert!(fleet.tick_at(&mut db, at(14, 9, 0)).unwrap());
    assert_eq!(fleet.runs.len(), 3);
}

#[test]
fn a_snoozed_task_returns_tomorrow_even_on_a_free_day() {
    let mut db = db();
    let mut fleet = seeded(&db);
    let mut weekly = Reminder::new(0);
    weekly.days = 1 << 2;
    fleet.set_reminder(&mut db, &weekly, at(9, 10, 0)).unwrap();
    let one = task(&db, "One", "todo", Some(at(8, 9, 0)), at(1, 8, 0));
    task(&db, "Two", "todo", Some(at(8, 9, 0)), at(1, 8, 0));
    assert!(fleet.tick_at(&mut db, at(10, 9, 0)).unwrap());
    fleet.snooze(&mut db, 0, one, at(10, 9, 5)).unwrap();
    assert!(fleet.snoozed(0, one, at(10, 9, 6)));
    assert!(!fleet.tick_at(&mut db, at(11, 8, 0)).unwrap());
    assert!(fleet.tick_at(&mut db, at(11, 9, 0)).unwrap());
    assert_eq!(fleet.runs[0].tasks, [one]);
    assert!(!fleet.snoozed(0, one, at(11, 9, 1)));
}

#[test]
fn a_choice_survives_seeding_and_a_new_time_waits_for_its_turn() {
    let mut db = db();
    let mut fleet = seeded(&db);
    task(&db, "Late", "todo", Some(at(8, 9, 0)), at(1, 8, 0));
    let mut off = fleet.reminder(0).unwrap().clone();
    off.enabled = false;
    fleet.set_reminder(&mut db, &off, at(10, 8, 0)).unwrap();
    let mut fleet = seeded(&db);
    assert!(!fleet.reminder(0).unwrap().enabled);
    assert!(!fleet.tick_at(&mut db, at(10, 9, 0)).unwrap());
    let on = Reminder::new(0);
    fleet.set_reminder(&mut db, &on, at(10, 12, 0)).unwrap();
    assert!(!fleet.tick_at(&mut db, at(10, 12, 1)).unwrap());
    assert!(fleet.tick_at(&mut db, at(11, 9, 0)).unwrap());
    for broken in [
        Reminder { days: 0, ..on.clone() },
        Reminder { minute: 24 * 60, ..on.clone() },
        Reminder { stale: 0, ..on },
    ] {
        assert!(fleet.set_reminder(&mut db, &broken, at(11, 12, 0)).is_err());
    }
}

#[test]
fn a_project_bot_reminds_about_its_project_only() {
    let mut db = db();
    let project = vestra_core::create_project(&db, "Toko".into(), String::new(), None).unwrap();
    let mut fleet = Fleet::load(&db).unwrap();
    let bot = fleet
        .add_scoped(&mut db, "Rani".into(), String::new(), Some(project.id))
        .unwrap();
    let inside = task(&db, "Inside", "todo", Some(at(8, 9, 0)), at(1, 8, 0));
    db.execute(
        "UPDATE tasks SET project_id=? WHERE id=?",
        [project.id, inside],
    )
    .unwrap();
    task(&db, "Outside", "todo", Some(at(8, 9, 0)), at(1, 8, 0));
    fleet
        .set_reminder(&mut db, &Reminder::new(bot), at(10, 8, 0))
        .unwrap();
    assert!(fleet.tick_at(&mut db, at(10, 9, 0)).unwrap());
    let run = &fleet.runs[0];
    assert_eq!((run.bot, run.tasks.as_slice()), (bot, [inside].as_slice()));
    assert!(run.title.contains("Toko"));
}

#[test]
fn bots_that_see_the_same_tasks_remind_of_each_only_once() {
    let mut db = db();
    let mut fleet = seeded(&db);
    for name in ["Treasury", "Riset"] {
        let bot = fleet.add_scoped(&mut db, name.into(), String::new(), None).unwrap();
        fleet.set_reminder(&mut db, &Reminder::new(bot), at(10, 8, 0)).unwrap();
    }
    // More than one reminder lists, so the rest must not come up in the next bot either.
    for n in 0..MOST + 2 {
        task(&db, &format!("Late {n}"), "todo", Some(at(8, 9, 0)), at(1, 8, 0));
    }
    assert!(fleet.tick_at(&mut db, at(10, 9, 0)).unwrap());
    let owners: Vec<_> = fleet.runs.iter().map(|run| run.bot).collect();
    assert_eq!(owners, [0]);
    // The next day brings the two that were left out, again from one bot.
    assert!(fleet.tick_at(&mut db, at(11, 9, 0)).unwrap());
    let owners: Vec<_> = fleet.runs.iter().map(|run| (run.bot, run.tasks.len())).collect();
    assert_eq!(owners, [(0, 2), (0, MOST)]);
    assert!(!fleet.tick_at(&mut db, at(12, 9, 0)).unwrap());
}

#[test]
fn schedules_turned_off_keep_the_reminder_quiet() {
    let mut db = db();
    let mut fleet = seeded(&db);
    task(&db, "Late", "todo", Some(at(8, 9, 0)), at(1, 8, 0));
    fleet
        .set_builtins(&mut db, 0, &[Builtin::Schedules])
        .unwrap();
    assert!(!fleet.tick_at(&mut db, at(10, 9, 0)).unwrap());
    fleet.set_builtins(&mut db, 0, &[]).unwrap();
    assert!(fleet.tick_at(&mut db, at(10, 9, 1)).unwrap());
}

#[test]
fn a_clock_that_ran_ahead_does_not_silence_later_days() {
    let mut db = db();
    seeded(&db);
    task(&db, "Late", "todo", Some(at(8, 9, 0)), at(1, 8, 0));
    db.execute("UPDATE bot_reminders SET last='2031-01-01'", [])
        .unwrap();
    let mut held = Fleet::load(&db).unwrap();
    assert!(held.tick_at(&mut db, at(10, 9, 0)).unwrap());
    let mut fleet = Fleet::load(&db).unwrap();
    assert!(!fleet.tick_at(&mut db, at(10, 9, 1)).unwrap());
}

#[test]
fn a_reminder_never_writes_to_the_tasks() {
    let mut db = db();
    let mut fleet = seeded(&db);
    let id = task(&db, "Late", "todo", Some(at(8, 9, 0)), at(1, 8, 0));
    let row = |db: &Connection| -> (String, i64) {
        db.query_row("SELECT status,updated_at FROM tasks WHERE id=?", [id], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })
        .unwrap()
    };
    let before = row(&db);
    fleet.tick_at(&mut db, at(10, 9, 0)).unwrap();
    fleet.snooze(&mut db, 0, id, at(10, 9, 1)).unwrap();
    assert_eq!(row(&db), before);
}

#[test]
fn typed_wishes_change_the_reminder() {
    let on = |days, minute, stale| Some(Ok(Wish::On { days, minute, stale }));
    for (words, wanted) in [
        ("ingatkan kalau ada task yang nggak dilanjut", on(None, None, None)),
        ("Remind me about stalled tasks", on(None, None, None)),
        ("ingatkan jam 8 aja", on(None, Some(8 * 60), None)),
        ("ingetin jam 4 sore", on(None, Some(16 * 60), None)),
        (
            "Remind me about tasks left behind on weekdays at 7:30",
            on(Some(WEEKDAYS), Some(7 * 60 + 30), None),
        ),
        (
            "ingatkan tugas yang tidak disentuh 5 hari",
            on(None, None, Some(5)),
        ),
        ("nyalakan pengingat", on(None, None, None)),
        ("jangan ingatkan lagi", Some(Ok(Wish::Off))),
        ("Stop reminding me", Some(Ok(Wish::Off))),
        ("matikan pengingat", Some(Ok(Wish::Off))),
        ("jangan ingatkan soal invoice", None),
        ("ingatkan besok bayar listrik", None),
        ("ingatkan aku", None),
        ("remind me to call Budi at 9", None),
        ("tugas apa yang terbengkalai?", None),
    ] {
        assert_eq!(wish(words), wanted, "{words}");
    }
}

#[test]
fn reports_from_before_this_version_are_not_news() {
    let mut db = db();
    let mut fleet = Fleet::load(&db).unwrap();
    fleet.run_now(&mut db, 0).unwrap();
    db.execute_batch(
        "ALTER TABLE bot_runs DROP COLUMN mark; ALTER TABLE bot_runs DROP COLUMN extra;",
    )
    .unwrap();
    let mut fleet = Fleet::load(&db).unwrap();
    assert!(!fleet.runs[0].unread());
    assert_eq!(fleet.runs[0].extra, Extra::Plain);
    assert_eq!(fleet.news(&mut db, false).unwrap(), None);
}

#[test]
fn one_window_tells_about_new_reports_and_combines_them() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.db");
    let mut one = vestra_core::open_database(&path).unwrap();
    let mut two = vestra_core::open_database(&path).unwrap();
    let mut first = seeded(&one);
    task(&one, "Late", "todo", Some(at(8, 9, 0)), at(1, 8, 0));
    first.tick_at(&mut one, at(10, 9, 0)).unwrap();
    let mut second = seeded(&two);
    let (title, body) = first.news(&mut one, false).unwrap().unwrap();
    assert_eq!(title, "Task reminder", "a reminder names no bot");
    assert!(body.contains("Late"), "{body}");
    assert_eq!(second.news(&mut two, false).unwrap(), None);
    assert_eq!(first.news(&mut one, false).unwrap(), None);
    assert!(first.runs[0].waits());
    let id = first.runs[0].id;
    first.seen(&mut one, id).unwrap();
    assert!(!first.runs[0].waits());

    let job = parse_at("Overdue tasks", 0, &[], &[], None, at(2, 7, 0));
    let job = job.unwrap().unwrap();
    for _ in 0..2 {
        first.run_job(&mut one, &job).unwrap();
    }
    let (title, body) = first.news(&mut one, false).unwrap().unwrap();
    assert!(title.contains('2') && body.lines().count() == 2);
    first.run_job(&mut one, &job).unwrap();
    assert_eq!(first.news(&mut one, true).unwrap(), None);
    assert_eq!(first.news(&mut one, false).unwrap(), None);
}
