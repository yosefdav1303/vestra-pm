//! Faults an independent review found. Each test states the right behaviour.
use super::super::parse_at;
use super::*;

fn now() -> DateTime<Local> {
    Local.with_ymd_and_hms(2026, 6, 10, 9, 0, 0).unwrap()
}

#[test]
fn review_a_one_time_reminder_is_not_a_change_of_the_daily_one() {
    let mut wrong = Vec::new();
    for words in [
        "ingetin gue besok jam 3 ambil barang yang ketinggalan di kantor",
        "ingatkan saya jam 5 sore soal invoice yang tidak selesai",
        "remind me at 5pm to finish the unfinished report",
        "remind me tomorrow at 9 to call the stuck courier",
    ] {
        if let Some(found) = wish(words) {
            wrong.push(format!("{words} -> {found:?}"));
        }
    }
    let _ = parse_at;
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn review_a_quiet_reminder_does_not_write_on_every_tick() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.db");
    let mut db = vestra_core::open_database(&path).unwrap();
    let mut fleet = Fleet::load(&db).unwrap();
    fleet.seed_reminder(&db).unwrap();
    fleet.set_builtins(&mut db, 0, &[Builtin::Schedules]).unwrap();
    // Another window holds the write lock for a moment.
    let other = vestra_core::open_database(&path).unwrap();
    db.busy_timeout(std::time::Duration::from_millis(50)).unwrap();
    other.execute_batch("BEGIN IMMEDIATE").unwrap();
    let first = fleet.remind_at(&mut db, now());
    let later = fleet.remind_at(&mut db, now() + chrono::Duration::hours(3));
    other.execute_batch("ROLLBACK").unwrap();
    assert!(first.is_ok() && later.is_ok(), "nothing is due, yet the write lock was asked for: {first:?} {later:?}");
}

#[test]
fn review_an_idle_routine_never_takes_the_write_lock() {
    use super::super::{Job, routine::{Ask, When}};
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.db");
    let mut db = vestra_core::open_database(&path).unwrap();
    let mut fleet = Fleet::load(&db).unwrap();
    let ask = Ask { what: "Tell a story".into(), ..Default::default() };
    let mut job = Job::asking(0, ask, When::Days(0b1111111, 20 * 60), now()).unwrap();
    job.approve(now());
    fleet.save_job(&mut db, &job).unwrap();
    let other = vestra_core::open_database(&path).unwrap();
    db.busy_timeout(std::time::Duration::from_millis(50)).unwrap();
    other.execute_batch("BEGIN IMMEDIATE").unwrap();
    let found = fleet.claim_at(&mut db, now()).map(|found| found.0.is_some());
    other.execute_batch("ROLLBACK").unwrap();
    assert_eq!(found, Ok(false), "nothing is due for eleven hours");
}
