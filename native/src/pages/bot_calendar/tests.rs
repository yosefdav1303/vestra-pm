use super::*;
use chrono::{NaiveDate, TimeZone};

fn at(day: u32, hour: u32, minute: u32) -> i64 {
    Local
        .with_ymd_and_hms(2026, 12, day, hour, minute, 0)
        .single()
        .unwrap()
        .timestamp()
}

fn fixture() -> Connection {
    let db = vestra_core::open_database(std::path::Path::new(":memory:")).unwrap();
    for name in ["Toko", "Kantor"] {
        vestra_core::create_project(&db, name.into(), String::new(), None).unwrap();
    }
    db.execute_batch(
        "INSERT INTO tasks(id,title,project_id,created_at,updated_at,duration_minutes,estimate)
         VALUES(1,'Invoice',1,0,0,45,''),(2,'Design',1,0,0,NULL,'1 hour'),
               (3,'Call',1,0,0,NULL,'3'),(4,'Review',1,0,0,NULL,''),(5,'Private',2,0,0,NULL,'');",
    )
    .unwrap();
    db
}

fn blocks(db: &Connection) -> i64 {
    db.query_row("SELECT count(*) FROM work_blocks", [], |row| row.get(0))
        .unwrap()
}

#[test]
fn schedule_intent_keeps_the_named_day_exclusive() {
    let now = Local.timestamp_opt(at(23, 13, 20), 0).single().unwrap();
    for words in [
        "susun waktu buat tiga prioritas itu sebelum jumat.",
        "find time for those three priorities before friday",
        "schedule these tasks before friday",
    ] {
        assert!(request(words));
        assert_eq!(deadline(words, now), Some(at(25, 0, 0)));
        assert_eq!(duration(words), None);
    }
    assert!(!request("besok jam 9 ada tugas apa?"));
    assert!(!request(
        "schedule a daily report for my priorities every friday"
    ));
    assert!(!request("jadwalkan tugas cek invoice besok jam 9"));
    assert_eq!(
        duration("atur waktu 3 prioritas masing-masing 30 menit"),
        Some(30)
    );
    assert_eq!(
        duration("schedule these tasks for 1.5 hours each"),
        Some(90)
    );
    assert_eq!(deadline("by friday", now), Some(at(26, 0, 0)));
    assert_eq!(
        ui::day_of(at(25, 0, 0)),
        NaiveDate::from_ymd_opt(2026, 12, 25)
    );
}

#[test]
fn sessions_skip_conflicts_and_only_save_selected_items_after_review() {
    let db = fixture();
    let now = at(23, 8, 20);
    let due = at(23, 10, 30);
    db.execute("UPDATE tasks SET due_date=?1 WHERE id=1", [due])
        .unwrap();
    db.execute(
        "INSERT INTO work_blocks(task_id,starts_at,ends_at,remind) VALUES(4,?1,?2,1)",
        [at(23, 9, 30), at(23, 10, 0)],
    )
    .unwrap();
    let reminders = serde_json::json!([
        {"id":1,"text":"Lunch","project_id":1,"at":at(23,11,0)},
        {"id":2,"text":"Private","project_id":2,"at":at(23,11,10)}
    ]);
    vestra_core::write_setting(&db, "notch.reminders", &reminders.to_string()).unwrap();
    assert_eq!(
        notch::reminder_times(&db, Some(1)).unwrap(),
        vec![at(23, 11, 0)]
    );
    let mut plan = Plan::new(&db, &[1, 2, 3], Some(1), now, Some(at(25, 0, 0)), None).unwrap();
    assert!(plan.needs_duration());
    assert_eq!(plan.items[0].slot.unwrap().start, at(23, 11, 1));
    assert_eq!(plan.items[1].slot.unwrap().start, at(23, 11, 46));
    assert!(!plan.ready());
    assert!(plan.create(&db, Some(1), now).is_err());
    assert_eq!(blocks(&db), 1);
    plan.set_duration(30);
    plan.items[1].selected = false;
    plan.refresh(&db, Some(1), now).unwrap();
    assert_eq!(plan.items[0].minutes, Some(45));
    assert_eq!(plan.items[1].minutes, Some(60));
    assert_eq!(plan.items[2].slot.unwrap().start, at(23, 10, 0));
    assert!(plan.ready());
    assert_eq!(blocks(&db), 1);
    let mut stale = plan.clone();
    plan.create(&db, Some(1), now).unwrap();
    assert!(stale.create(&db, Some(1), now).is_err());
    assert!(plan.create(&db, Some(1), now).is_err());
    assert_eq!(blocks(&db), 3);
    assert_eq!(vestra_core::get_task(&db, 1).unwrap().due_date, Some(due));
    stale.refresh(&db, Some(1), now).unwrap();
    assert_eq!(stale.count(), 0);
    let mut reopened: Plan = serde_json::from_str(&serde_json::to_string(&plan).unwrap()).unwrap();
    reopened.undo(&db, Some(1), now).unwrap();
    assert_eq!(blocks(&db), 1);
    assert_eq!(
        db.query_row("SELECT task_id FROM work_blocks", [], |r| r
            .get::<_, i64>(0))
            .unwrap(),
        4
    );
}

#[test]
fn stale_approval_and_undo_roll_back_the_whole_batch() {
    let db = fixture();
    let now = at(23, 8, 0);
    let before = Some(at(25, 0, 0));
    assert!(Plan::new(&db, &[5], Some(1), now, before, None).is_err());
    let mut plan = Plan::new(&db, &[1, 2], Some(1), now, before, None).unwrap();
    assert!(plan.create(&db, Some(2), now).is_err());
    assert!(plan.create(&db, Some(1), at(23, 9, 2)).is_err());
    db.execute("UPDATE tasks SET duration_minutes=40 WHERE id=2", [])
        .unwrap();
    assert!(plan.create(&db, Some(1), now).is_err());
    assert_eq!(blocks(&db), 0);
    plan.refresh(&db, Some(1), now).unwrap();
    db.execute(
        "UPDATE tasks SET due_date=?1, recurrence='daily' WHERE id=4",
        [at(22, 10, 0)],
    )
    .unwrap();
    assert!(plan.create(&db, Some(1), now).is_err());
    assert_eq!(blocks(&db), 0);
    plan.refresh(&db, Some(1), now).unwrap();
    assert_eq!(plan.items[1].slot.unwrap().start, at(23, 10, 1));
    plan.create(&db, Some(1), now).unwrap();
    db.execute("UPDATE work_blocks SET remind=1 WHERE task_id=2", [])
        .unwrap();
    assert!(plan.undo(&db, Some(1), now).is_err());
    assert_eq!(blocks(&db), 2);
}

#[test]
fn a_short_window_prompts_for_a_duration_and_never_overruns_the_boundary() {
    let db = fixture();
    let now = at(24, 16, 30);
    let mut plan = Plan::new(&db, &[3], None, now, Some(at(25, 0, 0)), None).unwrap();
    assert!(plan.needs_duration());
    plan.set_duration(45);
    plan.refresh(&db, None, now).unwrap();
    assert!(!plan.ready());
    plan.set_duration(30);
    plan.refresh(&db, None, now).unwrap();
    assert!(plan.ready());
    assert_eq!(plan.items[0].slot.unwrap().end, at(24, 17, 0));
    plan.state = State::Cancelled;
    assert!(plan.create(&db, None, now).is_err());
    assert_eq!(blocks(&db), 0);
}

/// Books time in the project a bot limited to project 1 may not read.
fn book_private(db: &Connection, start: i64, end: i64) {
    db.execute_batch(
        "INSERT OR IGNORE INTO tasks(id,title,project_id,created_at,updated_at,estimate)
         VALUES(876543,'Merger talks',2,0,0,'');",
    )
    .unwrap();
    db.execute(
        "INSERT INTO work_blocks(task_id,starts_at,ends_at,remind) VALUES(876543,?1,?2,1)",
        [start, end],
    )
    .unwrap();
}

fn assert_private(plan: &Plan, error: &str) {
    let saved = serde_json::to_string(plan).unwrap();
    for text in [saved.as_str(), &plan.message(), error] {
        for secret in ["Merger talks", "876543", "Kantor"] {
            assert!(!text.contains(secret), "{secret} in {text}");
        }
    }
    assert_eq!(plan.scope, Some(1));
    assert!(plan.items.iter().all(|i| i.task.project == Some(1)));
}

#[test]
fn a_slot_taken_in_another_project_is_not_offered() {
    let db = fixture();
    let now = at(23, 8, 0);
    book_private(&db, at(23, 9, 0), at(23, 10, 0));
    let mut plan = Plan::new(&db, &[1], Some(1), now, Some(at(25, 0, 0)), None).unwrap();
    assert_private(&plan, "");
    let offered = plan.items[0].slot.unwrap().start;
    let saved = plan.create(&db, Some(1), now);
    assert_eq!((offered, saved), (at(23, 10, 0), Ok(())));
    assert_private(&plan, "");
    plan.undo(&db, Some(1), now).unwrap();
    assert_eq!(blocks(&db), 1);
}

#[test]
fn a_session_without_a_project_blocks_a_project_bot() {
    let db = fixture();
    let now = at(23, 8, 0);
    db.execute("UPDATE tasks SET project_id=NULL WHERE id=5", [])
        .unwrap();
    db.execute(
        "INSERT INTO work_blocks(task_id,starts_at,ends_at,remind) VALUES(5,?1,?2,0)",
        [at(23, 9, 0), at(23, 10, 0)],
    )
    .unwrap();
    let mut plan = Plan::new(&db, &[1], Some(1), now, Some(at(25, 0, 0)), None).unwrap();
    assert_eq!(plan.items[0].slot.unwrap().start, at(23, 10, 0));
    plan.create(&db, Some(1), now).unwrap();
}

#[test]
fn a_slot_may_touch_sessions_in_another_project_on_both_sides() {
    let db = fixture();
    let now = at(23, 8, 0);
    book_private(&db, at(23, 9, 0), at(23, 10, 0));
    book_private(&db, at(23, 10, 45), at(23, 17, 0));
    let mut plan = Plan::new(&db, &[1], Some(1), now, Some(at(25, 0, 0)), None).unwrap();
    let slot = plan.items[0].slot.unwrap();
    assert_eq!((slot.start, slot.end), (at(23, 10, 0), at(23, 10, 45)));
    plan.create(&db, Some(1), now).unwrap();
    assert_eq!(blocks(&db), 3);
}

#[test]
fn a_replacement_saves_after_another_project_takes_the_previewed_slot() {
    let db = fixture();
    let now = at(23, 8, 0);
    let mut plan = Plan::new(&db, &[1, 2], Some(1), now, Some(at(25, 0, 0)), None).unwrap();
    assert_eq!(plan.items[1].slot.unwrap().start, at(23, 9, 45));
    book_private(&db, at(23, 10, 0), at(23, 11, 0));
    let error = plan.create(&db, Some(1), now).unwrap_err();
    assert_eq!(error, changed());
    assert_private(&plan, &error);
    assert_eq!(blocks(&db), 1);

    plan.refresh(&db, Some(1), now).unwrap();
    assert_private(&plan, "");
    let mut cancelled = plan.clone();
    cancelled.state = State::Cancelled;
    assert!(cancelled.create(&db, Some(1), now).is_err());
    assert_eq!(blocks(&db), 1);

    assert_eq!(plan.items[0].slot.unwrap().start, at(23, 9, 0));
    assert_eq!(plan.items[1].slot.unwrap().start, at(23, 11, 0));
    plan.create(&db, Some(1), now).unwrap();
    assert_eq!(blocks(&db), 3);
    plan.undo(&db, Some(1), now).unwrap();
    assert_eq!(blocks(&db), 1);
}
