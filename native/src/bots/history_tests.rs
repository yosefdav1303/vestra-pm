use super::super::routine::{Ask, Ended, Settled, When};
use super::super::{Fleet, Job};
use super::*;
use chrono::{Datelike, Duration, Timelike};

const WORKDAYS: When = When::Days(0b0011111, 8 * 60 + 45);

fn db() -> Connection {
    vestra_core::open_database(":memory:".as_ref()).unwrap()
}

/// June 2026 starts on a Monday.
fn at(day: u32, hour: u32, minute: u32) -> DateTime<Local> {
    Local.with_ymd_and_hms(2026, 6, day, hour, minute, 0).unwrap()
}

fn saved(fleet: &mut Fleet, db: &mut Connection, when: When) -> i64 {
    let eve = at(1, 0, 0) - Duration::hours(4);
    let ask = Ask { what: "Jobs".into(), ..Default::default() };
    let mut job = Job::asking(0, ask, when, eve).unwrap();
    job.approve(eve);
    fleet.save_job(db, &job).unwrap()
}

fn answer() -> Ended {
    Ended::Answer { body: "Two new".into(), tasks: Vec::new() }
}

fn offline() -> Ended {
    Ended::Failed { words: "No connection".into(), connection: true }
}

#[test]
fn a_run_leaves_its_time_its_cost_and_its_report() {
    let mut db = db();
    let mut fleet = Fleet::load(&db).unwrap();
    let id = saved(&mut fleet, &mut db, WORKDAYS);
    let mut claim = fleet.claim_at(&mut db, at(1, 8, 45)).unwrap().0.unwrap();
    assert_eq!(fleet.executions[0].came, Came::Running);
    claim.cost = Cost::call(Some(1420));
    let Settled::Told(run) = fleet.settle(&mut db, claim, answer(), at(1, 8, 47)).unwrap() else { panic!() };
    let fleet = Fleet::load(&db).unwrap();
    let [one] = &fleet.executions[..] else { panic!("{:?}", fleet.executions) };
    assert_eq!((one.job, one.came, one.run, one.hand), (id, Came::Sent, Some(run), false));
    assert_eq!(one.at, at(1, 8, 45).timestamp_millis());
    assert_eq!(one.ended, Some(at(1, 8, 47).timestamp_millis()));
    assert_eq!(one.planned, Some(at(1, 8, 45).timestamp_millis()));
    assert_eq!(one.cost, Some(Cost { calls: 1, tokens: Some(1420) }));
    assert!(!one.late());
}

#[test]
fn another_try_goes_on_in_the_same_row_and_counts() {
    let mut db = db();
    let mut fleet = Fleet::load(&db).unwrap();
    let id = saved(&mut fleet, &mut db, WORKDAYS);
    let mut claim = fleet.claim_at(&mut db, at(1, 8, 45)).unwrap().0.unwrap();
    claim.cost = Cost::call(None);
    fleet.settle(&mut db, claim, offline(), at(1, 8, 46)).unwrap();
    let one = &fleet.executions[0];
    assert_eq!((one.came, one.words.as_str(), one.run), (Came::Failed, "No connection", None));
    assert_eq!(one.next, Some(at(1, 9, 1).timestamp_millis()));
    let mut fleet = Fleet::load(&db).unwrap();
    let mut claim = fleet.claim_at(&mut db, at(1, 9, 1)).unwrap().0.unwrap();
    claim.cost = Cost::call(Some(900));
    fleet.settle(&mut db, claim, answer(), at(1, 9, 2)).unwrap();
    let all = of(&db, id, 10);
    assert_eq!(all.len(), 1);
    assert_eq!((all[0].came, all[0].tries, all[0].next), (Came::Sent, 2, None));
    // The first call never said what it took, so the sum is unknown too.
    assert_eq!(all[0].cost, Some(Cost { calls: 2, tokens: None }));
}

#[test]
fn days_vestra_was_closed_are_listed_once_and_run_once() {
    let mut db = db();
    let mut fleet = Fleet::load(&db).unwrap();
    let id = saved(&mut fleet, &mut db, WORKDAYS);
    let claim = fleet.claim_at(&mut db, at(1, 8, 45)).unwrap().0.unwrap();
    fleet.settle(&mut db, claim, answer(), at(1, 8, 46)).unwrap();
    // Closed from Monday to the next Monday at ten.
    let mut fleet = Fleet::load(&db).unwrap();
    let claim = fleet.claim_at(&mut db, at(8, 10, 0)).unwrap().0.unwrap();
    fleet.settle(&mut db, claim, answer(), at(8, 10, 1)).unwrap();
    assert!(fleet.claim_at(&mut db, at(8, 10, 2)).unwrap().0.is_none());
    let all = of(&db, id, 20);
    let missed: Vec<_> = all.iter().filter(|one| one.came == Came::Missed).collect();
    let days: Vec<_> = missed
        .iter()
        .map(|one| Local.timestamp_millis_opt(one.at).unwrap())
        .map(|at| (at.day(), at.hour(), at.minute()))
        .collect();
    assert_eq!(days, [(5, 8, 45), (4, 8, 45), (3, 8, 45), (2, 8, 45)]);
    assert!(all[0].late() && all[0].came == Came::Sent);
    assert_eq!(fleet.runs.len(), 2, "one report for everything that was missed");
}

#[test]
fn days_a_job_was_paused_are_not_missed() {
    let mut db = db();
    let mut fleet = Fleet::load(&db).unwrap();
    let now = Local::now();
    let start = (now - Duration::days(9)).date_naive().to_string();
    let mut job = Job::asking(0, Ask { what: "Jobs".into(), ..Default::default() }, When::Days(0b1111111, 0), now).unwrap();
    job.start = start;
    let id = fleet.save_job(&mut db, &job).unwrap();
    assert!(!fleet.jobs[0].skipped(&now.date_naive().to_string()).is_empty());
    fleet.enable_job(&mut db, id, false).unwrap();
    let mut fleet = Fleet::load(&db).unwrap();
    assert!(!fleet.jobs[0].enabled, "a pause survives a restart");
    assert!(fleet.claim_at(&mut db, now).unwrap().0.is_none());
    fleet.enable_job(&mut db, id, true).unwrap();
    let fleet = Fleet::load(&db).unwrap();
    assert!(fleet.jobs[0].enabled);
    assert!(fleet.jobs[0].skipped(&now.date_naive().to_string()).is_empty());
}

#[test]
fn a_run_by_hand_is_no_second_planned_one() {
    let mut db = db();
    let mut fleet = Fleet::load(&db).unwrap();
    let id = saved(&mut fleet, &mut db, WORKDAYS);
    let claim = fleet.claim_at(&mut db, at(1, 8, 45)).unwrap().0.unwrap();
    fleet.settle(&mut db, claim, answer(), at(1, 8, 46)).unwrap();
    let claim = fleet.claim_now(&mut db, id, at(1, 9, 30)).unwrap();
    fleet.settle(&mut db, claim, answer(), at(1, 9, 31)).unwrap();
    assert!(fleet.claim_at(&mut db, at(1, 23, 0)).unwrap().0.is_none());
    let hands: Vec<_> = of(&db, id, 9).iter().map(|one| one.hand).collect();
    assert_eq!(hands, [true, false]);
}

#[test]
fn reports_of_an_earlier_version_become_history_with_an_unknown_cost() {
    let mut db = db();
    let mut fleet = Fleet::load(&db).unwrap();
    let id = saved(&mut fleet, &mut db, WORKDAYS);
    let claim = fleet.claim_at(&mut db, at(1, 8, 45)).unwrap().0.unwrap();
    fleet.settle(&mut db, claim, answer(), at(1, 8, 46)).unwrap();
    db.execute_batch("DROP TABLE bot_executions").unwrap();
    for _ in 0..2 {
        let fleet = Fleet::load(&db).unwrap();
        let [one] = &fleet.executions[..] else { panic!() };
        assert_eq!((one.job, one.came, one.cost), (id, Came::Sent, None));
        assert_eq!(one.run, Some(fleet.runs[0].id));
    }
}

#[test]
fn a_deleted_job_takes_its_history_along() {
    let mut db = db();
    let mut fleet = Fleet::load(&db).unwrap();
    let id = saved(&mut fleet, &mut db, WORKDAYS);
    let claim = fleet.claim_at(&mut db, at(1, 8, 45)).unwrap().0.unwrap();
    fleet.settle(&mut db, claim, answer(), at(1, 8, 46)).unwrap();
    fleet.delete_job(&mut db, id).unwrap();
    assert!(of(&db, id, 9).is_empty() && fleet.executions.is_empty());
    assert_eq!(fleet.runs.len(), 1, "its reports stay");
}
