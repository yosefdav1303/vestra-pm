//! End-to-end tests for Vestra Bot chat reminders without an AI model.

use super::{held_job, notch_reminder_pending_for_test};
use crate::Page;
use crate::pages::migration_gate_tests::{ENV, fixture_workspace, start};
use crate::pages::notch;
use crate::pages::test_model::submit;
use crate::ui;
use chrono::{DateTime, Duration, Local, Timelike};

fn local_dt(ts: i64) -> DateTime<Local> {
    DateTime::from_timestamp(ts, 0)
        .expect("valid timestamp")
        .with_timezone(&Local)
}

#[test]
fn no_model_chat_reminder_creates_reminder_not_task() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let _dir = fixture_workspace();
    let mut app = start();
    let tasks_before = app.store.tasks.len();
    let tomorrow = ui::today() + Duration::days(1);

    let cases = [
        ("ingetin aku jam 3 telpon ibu", "telpon ibu", None, 15, 0),
        ("ingatkan saya besok jam 2 siang telepon Budi", "telepon Budi", Some(tomorrow), 14, 0),
        ("remind me tomorrow 9am standup", "standup", Some(tomorrow), 9, 0),
    ];

    for (prompt, want_title, want_day, want_hour, want_min) in cases {
        submit(&mut app, prompt);
        assert_eq!(
            app.store.tasks.len(),
            tasks_before,
            "prompt {prompt:?} must not create a task"
        );
        assert!(
            app.chat.acts.is_empty(),
            "prompt {prompt:?} must not propose a task approval card: {:?}",
            app.chat.acts
        );
        let (mine, reply) = app.chat.thread.last().expect("bot confirmation reply");
        assert!(!mine, "last turn for {prompt:?} must be from bot");
        assert!(
            reply.to_lowercase().contains(&want_title.to_lowercase()),
            "confirmation for {prompt:?} must name {want_title:?}, got: {reply:?}"
        );
        assert!(
            !reply.contains("Nothing is saved until you accept")
                && !reply.contains("Belum ada yang disimpan sebelum disetujui")
                && !reply.to_lowercase().contains("create this task")
                && !reply.to_lowercase().contains("membuat tugas"),
            "confirmation for {prompt:?} must confirm saved reminder, not a task card: {reply:?}"
        );

        let reminders = notch::reminders(&app);
        let found = reminders
            .iter()
            .find(|(_, text, _)| text.eq_ignore_ascii_case(want_title))
            .unwrap_or_else(|| {
                panic!("expected reminder {want_title:?} for {prompt:?}, got: {reminders:?}")
            });
        let at = found.2.expect("reminder must have a timestamp");
        let dt = local_dt(at);
        if let Some(day) = want_day {
            assert_eq!(dt.date_naive(), day, "wrong day for {prompt:?}: {dt}");
        }
        assert_eq!(
            (dt.hour(), dt.minute()),
            (want_hour, want_min),
            "wrong clock for {prompt:?}: {dt}"
        );
    }
}

#[test]
fn no_model_duplicate_reminder_is_not_stored_twice() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let _dir = fixture_workspace();
    let mut app = start();
    let tasks_before = app.store.tasks.len();

    submit(&mut app, "remind me tomorrow 9am standup");
    submit(&mut app, "remind me tomorrow 9am standup");

    assert_eq!(app.store.tasks.len(), tasks_before, "no tasks should be created");
    let standups: Vec<_> = notch::reminders(&app)
        .into_iter()
        .filter(|(_, text, _)| text.eq_ignore_ascii_case("standup"))
        .collect();
    assert_eq!(
        standups.len(),
        1,
        "repeated reminder chat must not duplicate reminders: {standups:?}"
    );

    // Direct remind_about path (used by assistant_act and bot_do) also deduplicates.
    let at = standups[0].2.unwrap();
    let first = notch::remind_about(&mut app, "standup".into(), at, None);
    let second = notch::remind_about(&mut app, "Standup".into(), at, None);
    assert_eq!(first, second, "duplicate remind_about should return existing id");
    let after: Vec<_> = notch::reminders(&app)
        .into_iter()
        .filter(|(_, text, _)| text.eq_ignore_ascii_case("standup"))
        .collect();
    assert_eq!(after.len(), 1, "still only one standup reminder: {after:?}");
}

#[test]
fn recurring_reminder_phrasing_stays_routine_regression_264() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let _dir = fixture_workspace();

    // Exact #264 Indonesian recurring prompt.
    {
        let mut app = start();
        let tasks_before = app.store.tasks.len();
        let prompt = "ingetin saya tiap senin jam 9 soal apa aja yang perlu di siapkan di hari itu , informasi kurs, harga bonds, harga mm dll ya";
        submit(&mut app, prompt);
        assert_eq!(app.store.tasks.len(), tasks_before, "recurring prompt must not create a task");
        assert!(
            notch::reminders(&app).is_empty(),
            "recurring prompt must not create a one-shot reminder: {:?}",
            notch::reminders(&app)
        );
        assert!(
            notch_reminder_pending_for_test(&app).is_some(),
            "expected pending routine card for #264 prompt: {:?}",
            app.chat.thread
        );
        let job = held_job(&app).expect("expected held routine job");
        let ask = job.ask().expect("expected AI routine ask");
        let what = ask.what.to_lowercase();
        assert!(
            what.contains("kurs") && what.contains("bonds") && what.contains("mm"),
            "expected #264 instruction preserved, got: {}",
            ask.what
        );
    }

    // English recurring prompt.
    {
        let mut app = start();
        let tasks_before = app.store.tasks.len();
        submit(&mut app, "remind me every Monday 9am standup");
        assert_eq!(app.store.tasks.len(), tasks_before, "recurring prompt must not create a task");
        assert!(
            notch::reminders(&app).is_empty(),
            "recurring English prompt must not create a one-shot reminder: {:?}",
            notch::reminders(&app)
        );
        assert!(
            notch_reminder_pending_for_test(&app).is_some(),
            "expected pending routine card for recurring English prompt: {:?}",
            app.chat.thread
        );
        let job = held_job(&app).expect("expected held routine job");
        let ask = job.ask().expect("expected AI routine ask");
        assert!(
            ask.what.to_lowercase().contains("standup"),
            "expected standup preserved in routine, got: {}",
            ask.what
        );
    }
}

#[test]
fn tomorrow_chat_reminder_in_today_upcoming_not_notch_today() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let _dir = fixture_workspace();
    let mut app = start();

    submit(&mut app, "remind me tomorrow 9am standup");

    let all = notch::reminders(&app);
    let (id, text, at) = all
        .iter()
        .find(|(_, text, _)| text.eq_ignore_ascii_case("standup"))
        .cloned()
        .unwrap_or_else(|| panic!("expected tomorrow standup reminder, got: {all:?}"));
    let tomorrow = ui::today() + Duration::days(1);
    assert_eq!(local_dt(at.unwrap()).date_naive(), tomorrow);

    // Must NOT appear in Notch Today (#269).
    let notch_today = notch::today_reminders(&app);
    assert!(
        !notch_today.iter().any(|item| item.0 == id || item.1.eq_ignore_ascii_case(&text)),
        "tomorrow reminder must stay out of Notch Today: {notch_today:?}"
    );

    // Must appear in Today -> Upcoming when rendered.
    app.page = Page::Today;
    let mut rt = rune::Runtime::new(app, crate::view, (1280.0, 820.0), rune::Env::new(true, 1.0));
    for _ in 0..3 {
        rt.frame(1.0 / 60.0);
    }
    let key = format!("today-reminder-0-{id}");
    assert!(
        rt.elements().iter().any(|el| el.key.as_deref() == Some(key.as_str())),
        "expected tomorrow reminder {key} to render in Today -> Upcoming"
    );
}

#[test]
fn extra_reminder_triggers_require_parsed_time_or_date() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let _dir = fixture_workspace();

    // Extra triggers without a parsed time/date must NOT create a reminder or trap the user
    // in the reminder time-clarification prompt.
    for prompt in ["jangan lupa bikin laporan", "don't forget the report", "buat pengingat beli susu"] {
        let mut app = start();
        let tasks_before = app.store.tasks.len();
        submit(&mut app, prompt);
        assert_eq!(app.store.tasks.len(), tasks_before, "{prompt:?} must not create a task");
        assert!(
            notch::reminders(&app).is_empty(),
            "{prompt:?} without a time/date must not create a reminder: {:?}",
            notch::reminders(&app)
        );
        let (_, reply) = app.chat.thread.last().expect("bot reply");
        assert!(
            !reply.contains("When should I remind you")
                && !reply.contains("Kapan aku harus mengingatkan"),
            "{prompt:?} without a time/date must not enter reminder time-prompt: {reply:?}"
        );
        assert!(
            app.chat.outcomes.last().and_then(|o| o.wants.as_ref()).is_none(),
            "{prompt:?} without a time/date must not set reminder follow-up wants"
        );
        assert!(
            app.chat.connect,
            "{prompt:?} without a time/date should fall through to normal no-model chat path"
        );
    }

    // Extra trigger WITH a parsed date/time still creates a reminder.
    {
        let mut app = start();
        let tomorrow = ui::today() + Duration::days(1);
        submit(&mut app, "jangan lupa besok jam 9 standup");
        let reminders = notch::reminders(&app);
        let found = reminders
            .iter()
            .find(|(_, text, _)| text.eq_ignore_ascii_case("standup"))
            .unwrap_or_else(|| panic!("expected standup reminder, got: {reminders:?}"));
        let dt = local_dt(found.2.expect("timestamp"));
        assert_eq!(dt.date_naive(), tomorrow);
        assert_eq!((dt.hour(), dt.minute()), (9, 0));
    }

    // Core trigger ("ingetin") without a time keeps asking when to remind.
    {
        let mut app = start();
        let before = notch::reminders(&app).len();
        submit(&mut app, "ingetin gue ganti oli");
        assert_eq!(notch::reminders(&app).len(), before);
        assert!(
            app.chat.outcomes.last().and_then(|o| o.wants.as_ref()).is_some(),
            "core ingetin without time should still ask when to remind"
        );
    }
}

#[test]
fn no_model_reminder_undo_button_removes_reminder_and_marks_undone() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let _dir = fixture_workspace();
    let mut app = start();
    app.page = Page::Assistant;

    submit(&mut app, "remind me tomorrow 9am standup");
    let turn = app.chat.thread.len() - 1;
    let reminders = notch::reminders(&app);
    assert_eq!(reminders.len(), 1, "expected 1 saved reminder: {reminders:?}");

    let mut rt = rune::Runtime::new(app, crate::view, (1280.0, 820.0), rune::Env::new(true, 1.0));
    for _ in 0..3 {
        rt.frame(1.0 / 60.0);
    }
    let undo_key = format!("bot-did-undo-{turn}");
    let rect = rt
        .elements()
        .iter()
        .find(|el| el.key.as_deref() == Some(undo_key.as_str()))
        .unwrap_or_else(|| panic!("missing Undo button {undo_key} under reminder confirmation"))
        .rect;

    let (x, y) = (rect[0] + rect[2] * 0.5, rect[1] + rect[3] * 0.5);
    rt.pointer_move(x, y);
    rt.frame(1.0 / 60.0);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    for _ in 0..3 {
        rt.frame(1.0 / 60.0);
    }

    assert!(
        notch::reminders(&rt.state).is_empty(),
        "clicking Undo must remove the reminder: {:?}",
        notch::reminders(&rt.state)
    );
    assert!(
        rt.state
            .chat
            .deeds
            .iter()
            .any(|d| d.turn == turn && d.state == crate::pages::bot_do::State::Undone),
        "deed must be marked Undone after clicking Undo: {:?}",
        rt.state.chat.deeds
    );
    assert!(
        !rt.elements().iter().any(|el| el.key.as_deref() == Some(undo_key.as_str())),
        "Undo button must disappear after undoing"
    );
}
