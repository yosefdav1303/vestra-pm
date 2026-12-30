//! Reminders and reports in the Notch: when their card comes, and that only the user closes it.

use chrono::Local;

use super::migration_gate_tests::{ENV, fixture_workspace, start};
use super::notch::{self, add_note, add_reminder_at, claim_reminder_alerts, fast_notes, reminders, update_note};
use super::notch_alert::{What, close, current, snooze};
use crate::{App, Page};

const DAY: i64 = 86_400;

fn now() -> i64 {
    Local::now().timestamp()
}

fn saved(app: &mut App, items: serde_json::Value) {
    let write = |db: &mut rusqlite::Connection| vestra_core::write_setting(db, "notch.reminders", &items.to_string());
    app.store.write(write).unwrap();
}

fn words(app: &App, at: i64) -> Option<(String, usize)> {
    current(app, at).map(|card| (card.words, card.more))
}

#[test]
fn a_reminder_shows_at_its_time_and_stays_until_it_is_closed() {
    let _env = ENV.lock().unwrap_or_else(|error| error.into_inner());
    let _dir = fixture_workspace();
    let mut app = start();
    saved(&mut app, serde_json::json!([]));
    let at = now() + 3_600;
    assert!(add_reminder_at(&mut app, "Call Sam".into(), Some(at)));
    assert_eq!(words(&app, at - 1), None, "not before its time");
    let card = current(&app, at).expect("a card at its time");
    assert_eq!((card.words.as_str(), card.at, card.more), ("Call Sam", at, 0));
    // The Windows notification goes by itself. The card does not.
    assert_eq!(claim_reminder_alerts(&mut app, at), ["Call Sam"]);
    for later in [1, 600, 3 * DAY] {
        assert_eq!(current(&app, at + later).map(|card| card.what), Some(card.what));
    }
    close(&mut app, card.what);
    assert_eq!(words(&app, at + 1), None);
    assert!(reminders(&app).is_empty(), "a closed reminder is gone from every list");
}

#[test]
fn one_that_came_while_the_computer_was_off_still_shows() {
    let _env = ENV.lock().unwrap_or_else(|error| error.into_inner());
    let _dir = fixture_workspace();
    let mut app = start();
    let (now, missed) = (now(), now() - 3 * DAY);
    saved(
        &mut app,
        serde_json::json!([
            { "id": 1, "text": "Announced by an earlier version", "at": now - 50, "alerted": true },
            { "id": 2, "text": "Missed", "at": missed },
            { "id": 3, "text": "No time", "at": null },
        ]),
    );
    assert_eq!(words(&app, now), Some(("Missed".into(), 0)));
    assert!(claim_reminder_alerts(&mut app, now).is_empty(), "no notification days later");
    assert_eq!(words(&app, now), Some(("Missed".into(), 0)));
    assert_eq!(reminders(&app).len(), 3);
}

#[test]
fn the_latest_comes_first_and_the_others_wait_behind_it() {
    let _env = ENV.lock().unwrap_or_else(|error| error.into_inner());
    let _dir = fixture_workspace();
    let mut app = start();
    saved(&mut app, serde_json::json!([]));
    let now = now();
    for (words, at) in [("First", now - 60), ("Third", now - 1), ("Second", now - 30), ("Later", now + 90)] {
        assert!(add_reminder_at(&mut app, words.into(), Some(at)));
    }
    for (expected, more) in [("Third", 2), ("Second", 1), ("First", 0)] {
        let card = current(&app, now).unwrap();
        assert_eq!((card.words.as_str(), card.more), (expected, more));
        close(&mut app, card.what);
    }
    assert_eq!(words(&app, now), None);
    assert_eq!(words(&app, now + 90), Some(("Later".into(), 0)));
}

#[test]
fn a_snoozed_reminder_comes_back_with_its_notification() {
    let _env = ENV.lock().unwrap_or_else(|error| error.into_inner());
    let _dir = fixture_workspace();
    let mut app = start();
    saved(&mut app, serde_json::json!([]));
    let now = now();
    add_reminder_at(&mut app, "Drink water".into(), Some(now - 5));
    assert_eq!(claim_reminder_alerts(&mut app, now), ["Drink water"]);
    let Some(What::Reminder(id)) = current(&app, now).map(|card| card.what) else {
        panic!("a reminder waits");
    };
    snooze(&mut app, id);
    assert_eq!(words(&app, now + 500), None, "quiet for ten minutes");
    assert!(claim_reminder_alerts(&mut app, now + 500).is_empty());
    assert_eq!(words(&app, now + 610), Some(("Drink water".into(), 0)));
    assert_eq!(claim_reminder_alerts(&mut app, now + 610), ["Drink water"]);
}

#[test]
fn closing_the_card_of_a_fast_note_keeps_the_note() {
    let _env = ENV.lock().unwrap_or_else(|error| error.into_inner());
    let _dir = fixture_workspace();
    let mut app = start();
    saved(&mut app, serde_json::json!([]));
    let now = now();
    add_note(&mut app, "Minutes of the 14:30 call".into(), Some(now - 5), None);
    let card = current(&app, now).unwrap();
    close(&mut app, card.what);
    assert_eq!(words(&app, now), None);
    assert!(reminders(&app).is_empty());
    let notes = fast_notes(&app);
    assert_eq!(notes.len(), 1, "the words the user wrote stay in the widget");
    // Another time in the words sets it again.
    update_note(&mut app, notes[0].id, "Minutes of the 15:45 call".into(), None);
    let at = fast_notes(&app)[0].at.unwrap();
    assert!(at > now);
    assert_eq!(words(&app, at), Some(("Minutes of the 15:45 call".into(), 0)));
}

#[test]
fn a_number_is_never_given_to_a_second_reminder() {
    let _env = ENV.lock().unwrap_or_else(|error| error.into_inner());
    let _dir = fixture_workspace();
    let mut app = start();
    saved(&mut app, serde_json::json!([{ "id": 4, "text": "Kept", "at": null }]));
    let first = notch::remind_about(&mut app, "First".into(), now() + 60, None).unwrap();
    notch::remove_reminder(&mut app, first);
    std::thread::sleep(std::time::Duration::from_millis(5));
    let second = notch::remind_about(&mut app, "Second".into(), now() + 60, None).unwrap();
    assert!(first > 4 && second != first);
    // Undo of the first one, long gone, leaves the second alone.
    notch::remove_reminder(&mut app, first);
    assert_eq!(reminders(&app).len(), 2);
}

#[test]
fn a_new_report_waits_in_the_notch_until_it_is_closed_or_opened() {
    let _env = ENV.lock().unwrap_or_else(|error| error.into_inner());
    let _dir = fixture_workspace();
    let mut app = start();
    saved(&mut app, serde_json::json!([]));
    let mut fleet = std::mem::take(&mut app.bot_ui.fleet);
    let mut scheduled = |app: &mut App, title: &str, quiet: bool| {
        let id = app
            .store
            .with_bots(|db| {
                db.execute(
                    "INSERT INTO bot_runs(bot,title,body,at,status) VALUES(0,?,'Body',?,'pending')",
                    rusqlite::params![format!("{title} · Mon 09:00"), Local::now().timestamp_millis()],
                )
                .unwrap();
                let id = db.last_insert_rowid();
                fleet.has_news();
                let mut read = crate::bots::Fleet::load(db).unwrap();
                read.news(db, quiet).unwrap();
                fleet = read;
                id
            })
            .unwrap();
        id
    };
    let first = scheduled(&mut app, "Rates", false);
    // A schedule also shows while the user has the bot page open.
    let second = scheduled(&mut app, "Prices", true);
    let card = current(&app, now()).unwrap();
    assert_eq!((card.words.as_str(), card.more, card.what), ("Prices", 1, What::Report(second)));
    close(&mut app, card.what);
    assert_eq!(current(&app, now()).map(|card| card.what), Some(What::Report(first)));
    super::bot_view::load(&mut app);
    let new = |app: &App, id| app.bot_ui.fleet.runs.iter().any(|run| run.id == id && run.unread());
    assert!(new(&app, second), "closing the card does not call the report read");
    super::bot_remind::open_report(&mut app, first);
    assert!(app.page == Page::Assistant && !new(&app, first));
    assert_eq!(current(&app, now()), None);
}

#[test]
fn a_run_the_user_started_and_watches_needs_no_card() {
    let _env = ENV.lock().unwrap_or_else(|error| error.into_inner());
    let _dir = fixture_workspace();
    let mut app = start();
    saved(&mut app, serde_json::json!([]));
    for (watching, shows) in [(true, false), (false, true)] {
        app.store
            .with_bots(|db| {
                let mut fleet = crate::bots::Fleet::load(db).unwrap();
                fleet.run_now(db, 0).unwrap();
                assert!(fleet.has_news());
                fleet.news(db, watching).unwrap();
                assert!(!fleet.has_news() && fleet.runs[0].unread());
            })
            .unwrap();
        assert_eq!(current(&app, now()).is_some(), shows, "watching: {watching}");
    }
}

/// M1-2: the real Notch alert poll should publish a local brief at its configured
/// time without modifying the source note or reminder.
#[test]
fn morning_brief_at_configured_time_is_a_local_notch_card() {
    use chrono::Timelike;
    let root = tempfile::tempdir().unwrap();
    let mut app = crate::test_app(root.path());
    super::bot_view::load(&mut app);
    let local = Local::now();
    let minute = local.hour() * 60 + local.minute();
    let config = serde_json::json!({
        "enabled":true,"minute":minute,"weekdays":false,
        "quiet_start":0,"quiet_end":0,"catchup_end":1439
    }).to_string();
    let body = "- [ ] Check the invoice\n- [ ] Review the report\n- [ ] Call the supplier\n- [x] Finished";
    let note = app.store.write(|db| {
        vestra_core::write_setting(db,"native.onboarded","1")?;
        vestra_core::write_setting(db,"native.morning-brief.config",&config)?;
        vestra_core::create_note(db,"Synthetic priorities".into(),"Inbox".into(),String::new(),body.into(),None,None)
    }).expect("synthetic note").id;
    app.store.reload();
    app.notch = true;
    super::notch_alert::tick(&mut app, &mut rune::Tx::default());
    let alert = current(&app, local.timestamp() + 1);
    assert!(alert.as_ref().is_some_and(|a| a.words.contains(crate::i18n::t("Morning Brief"))),
        "local Morning Brief should become a real Notch alert at its configured minute: {alert:?}");
    let stored = app.store.reader().and_then(|db|vestra_core::get_note(db,note).ok()).unwrap();
    assert_eq!(stored.body,body,"assembling the brief never modifies source notes");
    let mut rt = rune::Runtime::new(app,crate::view,(780.,330.),rune::Env::new(true,1.));
    for _ in 0..30 { rt.frame(1./60.); }
    assert!(rt.find("notch-brief-open").is_some(),"the real Notch offers a local Morning Brief card");
}
