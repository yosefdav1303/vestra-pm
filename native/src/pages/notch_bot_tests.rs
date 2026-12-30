use super::*;
static SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());

const BUSY: Told = Told { busy: true, failed: false, asks: false, seen: false };
const IDLE: Told = Told { busy: false, ..BUSY };

#[test]
fn an_answer_while_the_user_is_elsewhere_shows_for_five_seconds() {
    let thinks = next(None, BUSY, 100);
    assert_eq!(thinks, Some((Stage::Thinks, 100)));
    assert_eq!(next(thinks, BUSY, 9000), thinks, "the start does not move while the bot works");
    let done = next(thinks, IDLE, 9000);
    assert_eq!(done, Some((Stage::Done, 9000)));
    assert_eq!(next(done, IDLE, 9000 + DONE - 1), done);
    assert_eq!(next(done, IDLE, 9000 + DONE), None);
}

#[test]
fn nothing_shows_for_a_chat_in_view_or_an_answer_that_came_at_once() {
    let thinks = next(None, BUSY, 0);
    assert_eq!(next(thinks, Told { seen: true, ..IDLE }, 9000), None);
    assert_eq!(next(thinks, IDLE, PATIENCE - 1), None);
    assert_eq!(next(None, Told { failed: true, asks: true, ..IDLE }, 9000), None, "an old error is no news");
}

#[test]
fn a_failure_and_a_question_stay_until_the_chat_is_opened() {
    let thinks = next(None, BUSY, 0);
    for (told, stage) in [
        (Told { failed: true, ..IDLE }, Stage::Failed),
        (Told { asks: true, ..IDLE }, Stage::Asks),
    ] {
        let mark = next(thinks, told, 9000);
        assert_eq!(mark, Some((stage, 9000)));
        assert_eq!(next(mark, told, 9_000_000), mark);
        assert_eq!(next(mark, Told { seen: true, ..told }, 9_000_000), None);
        assert_eq!(next(mark, BUSY, 9_000_000), Some((Stage::Thinks, 9_000_000)), "sent again");
    }
}

fn mark(bot: i64, stage: Stage, since: u64) -> Mark {
    Mark { bot, name: "Bot".into(), animal: Animal::Fox, color: None, stage, since, seen: false, steps: Vec::new(), make:None }
}

#[test]
fn the_pill_waits_a_second_and_puts_what_waits_for_the_user_first() {
    let marks = [mark(0, Stage::Thinks, 0), mark(1, Stage::Done, 500), mark(2, Stage::Thinks, 900)];
    let (shown, wait) = visible(&marks, 1000);
    assert_eq!(shown.iter().map(|mark| mark.bot).collect::<Vec<_>>(), [1, 0]);
    assert_eq!(wait, Some(900), "until the third bot has thought for a second");
    let (shown, wait) = visible(&marks, 500 + DONE);
    assert_eq!(shown.iter().map(|mark| mark.bot).collect::<Vec<_>>(), [0, 2]);
    assert_eq!(wait, None);
    let seen = Mark { seen: true, ..mark(0, Stage::Thinks, 0) };
    assert!(visible(&[seen], 9000).0.is_empty());
}

#[test]
fn the_main_window_tells_the_notch_and_a_press_opens_that_chat() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let dir = tempfile::tempdir().unwrap();
    let mut s = crate::test_app(dir.path());
    s.page = Page::Home;
    let (_reply, inbox) = std::sync::mpsc::channel();
    s.chat.waiting = Some((inbox, super::super::assistant_make::Want::Chat));
    share(&s);
    let begun = MARKS.lock().unwrap().clone();
    assert_eq!(begun.iter().map(|mark| (mark.bot, mark.stage)).collect::<Vec<_>>(), [(0, Stage::Thinks)]);

    // The answer comes after more than a second.
    MARKS.lock().unwrap()[0].since = 0;
    s.chat.waiting = None;
    share(&s);
    assert_eq!(MARKS.lock().unwrap()[0].stage, Stage::Done);

    s.island.bots.shown = vec![mark(0, Stage::Done, 0)];
    assert_eq!(waiting(&s), Some(0));
    assert!(!fresh(&s), "this mark is old");
    s.island.bots.shown[0].since = mascot::clock();
    assert!(fresh(&s) && waiting(&s).is_none(), "the pill holds still, and a press at once was not for it");
    assert!(label(&s).starts_with("Bot"));

    // Opening the chat is all it takes to clear the mark.
    crate::pages::bot_view::open_chat(&mut s, 0);
    assert!(s.page == Page::Assistant);
    share(&s);
    assert!(MARKS.lock().unwrap().is_empty());
}

/// Installed Windows UAT clicked a visibly completed Make pill immediately;
/// ordinary settle protection opened Today instead of the committed output.
#[test]
fn a_new_make_completion_is_immediately_clickable_but_normal_marks_still_settle() {
    use std::sync::{Arc, atomic::{AtomicU64, Ordering}};
    let dir = tempfile::tempdir().unwrap();
    let mut s = crate::test_app(dir.path());
    let time = Arc::new(AtomicU64::new(10_000));
    s.island.bots.clock = Clock::Manual(time.clone());
    let mut done = mark(7, Stage::Done, 10_000);
    done.make = Some((42, [9; 32]));
    s.island.bots.shown = vec![done.clone()];
    assert_eq!(waiting(&s), Some(7), "a displayed Make output must be clickable even inside the ordinary 700ms settle interval");
    assert!(jump_for_bot(&s, 7) == NotchJump::Make(42, [9; 32]), "carry the exact receipt and workspace, not the active chat or latest output");
    assert!(jump_for_bot(&s, 9) == NotchJump::Chat(9), "never use another bot's Make target");
    s.island.bots.shown[0].make = None;
    assert_eq!(waiting(&s), None, "ordinary completion still honors settle");
    time.store(10_000 + SETTLE, Ordering::Relaxed);
    assert_eq!(waiting(&s), Some(7));
    s.island.bots.shown = vec![done.clone()];
    time.store(10_000 + DONE, Ordering::Relaxed);
    assert_eq!(waiting(&s), None, "expired Make mark cannot hand off stale output");
    assert!(jump_for_bot(&s, 7) == NotchJump::Chat(7));
    time.store(10_000, Ordering::Relaxed);
    done.seen = true;
    s.island.bots.shown = vec![done];
    assert_eq!(waiting(&s), None, "a seen Make mark cannot be replayed");
}

#[test]
fn every_state_fits_its_pill() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = crate::test_app(dir.path());
    assert_eq!(width(&s), None);
    let mut wide = |stages: &[Stage]| {
        s.island.bots.shown = stages.iter().zip(0..).map(|(stage, bot)| mark(bot, *stage, 0)).collect();
        width(&s).unwrap()
    };
    let one = wide(&[Stage::Thinks]);
    assert!(one > 102 && one < 140, "close to the pill at rest, not {one}");
    assert!(wide(&[Stage::Done]) <= one);
    let three = wide(&[Stage::Thinks; 3]);
    assert!(three > one && wide(&[Stage::Thinks; 4]) > three);
    assert_eq!(wide(&[Stage::Thinks; 4]), wide(&[Stage::Thinks; 9]), "more bots are a number");
    assert!(wide(&[Stage::Done; 9]) < 262, "never wider than a task");
}

#[test]
fn what_the_pill_says_stays_inside_it() {
    use Stage::{Asks, Done, Failed, Thinks};
    for (clock, still, timer) in [(true, false, false), (false, false, false), (true, true, false), (true, false, true)] {
        for stages in [&[Thinks][..], &[Done], &[Failed], &[Asks, Thinks], &[Done, Thinks, Thinks], &[Thinks; 5]] {
            let dir = tempfile::tempdir().unwrap();
            let mut s = crate::test_app(dir.path());
            s.notch = true;
            s.island.shell.prefs.idle_text = clock;
            s.island.bots.shown = stages.iter().zip(0..).map(|(stage, bot)| mark(bot, *stage, 0)).collect();
            if timer {
                s.timer.start();
            }
            let mut rt = rune::Runtime::new(s, crate::view, (780.0, 330.0), rune::Env::new(true, 1.0));
            rt.set_system_reduced_motion(still);
            for _ in 0..4 {
                rt.frame(1.0 / 60.0);
            }
            let said = label(&rt.state);
            let wide = f32::from(width(&rt.state).unwrap());
            let all = rt.elements();
            let pill = all.iter().find(|el| el.role == "button" && el.label.as_deref() == Some(said.as_str())).unwrap();
            assert_eq!(pill.target[2], wide, "{stages:?} {clock} {still} {timer}");
            let line = all.iter().find(|el| el.key.as_deref() == Some("notch-bots")).unwrap();
            let (left, right) = (line.target[0] - pill.target[0], pill.target[0] + wide - line.target[0] - line.target[2]);
            let room = left.min(right);
            assert!((8.0..=40.0).contains(&room), "{room} beside {stages:?} {clock} {still} {timer}");
        }
    }
}

#[test]
fn thinking_real_steps_rotate_and_stop_waking_when_done() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    MARKS.lock().unwrap().clear();
    let dir = tempfile::tempdir().unwrap();
    let mut s = crate::test_app(dir.path());
    s.page = Page::Home;
    let (_reply, inbox) = std::sync::mpsc::channel();
    s.chat.waiting = Some((inbox, super::super::assistant_make::Want::Chat));
    let (work, report) = super::super::bot_work::Work::start([
        super::super::bot_work::Step::Sources(vec!["Tasks".into()]),
        super::super::bot_work::Step::Writing,
    ]);
    drop(report);
    s.chat.work = Some(work);
    share(&s);

    let shared = MARKS.lock().unwrap().clone();
    assert_eq!(shared.len(), 1);
    assert_eq!(shared[0].stage, Stage::Thinks);
    assert_eq!(shared[0].steps.len(), 2, "T02: real steps from Work must be forwarded");

    // Put mark in shown and confirm status_caption returns only real steps.
    s.island.bots.shown = shared;
    let cap0 = status_caption(&s).unwrap().to_owned();
    assert!(s.island.bots.shown[0].steps.contains(&cap0));

    // Once thinking ends and resets, status_caption disappears and zero avatar wakes remain.
    s.chat.waiting = None;
    s.island.bots.shown.clear();
    s.island.bots.thinking.reset();
    assert_eq!(status_caption(&s), None);
    assert!(!s.island.bots.thinking.springs_active());
    assert!(!s.island.bots.thinking.is_active());
}

/// T01/T02 (QA-MUT-4 + window height fix):
/// Status caption renders below the pill and fits inside the Notch window without clipping,
/// while idle window height remains 36 px.
#[test]
fn thinking_status_caption_fits_inside_notch_window_and_idle_stays_36px() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = crate::test_app(dir.path());
    s.notch = true;

    let idle_win = s.island.shell.window(super::super::island::pill(&s));
    assert_eq!(idle_win.1, 36.0, "idle Notch window height must stay 36px");

    let mut m = mark(0, Stage::Thinks, 0);
    m.steps = vec!["Looking through your notes and tasks".to_owned()];
    s.island.bots.shown = vec![m];

    let (win_w, win_h) = s.island.shell.window(super::super::island::pill(&s));
    assert!(
        win_h > 36.0,
        "T01/T02: Notch window must grow while thinking caption is shown (got {win_h})"
    );

    let mut rt = rune::Runtime::new(s, crate::view, (win_w, win_h), rune::Env::new(true, 1.0));
    for _ in 0..4 {
        rt.frame(1.0 / 60.0);
    }
    let all = rt.elements();
    let cap = all
        .iter()
        .find(|el| el.key.as_deref() == Some("notch-bot-status"))
        .expect("T01/T02 (QA-MUT-4): status caption must render in notch()");
    assert!(cap.target[2] > 0.0 && cap.target[3] > 0.0, "caption must have non-zero size");
    assert!(
        cap.target[1] >= 30.0,
        "caption must sit below the 30px pill (y={})",
        cap.target[1]
    );
    assert!(
        cap.target[1] + cap.target[3] <= win_h + 0.5,
        "T01/T02: caption bottom ({}) must fit inside window height ({win_h})",
        cap.target[1] + cap.target[3]
    );
    let has_text = all
        .iter()
        .any(|el| el.text.as_deref() == Some("Looking through your notes and tasks"));
    assert!(has_text, "T02: real step text must appear in rendered elements");

    // Once thinking ends, window height returns to 36 px.
    rt.state.island.bots.shown.clear();
    let after_win = rt.state.island.shell.window(super::super::island::pill(&rt.state));
    assert_eq!(after_win.1, 36.0, "Notch window must return to 36px after thinking");
}

/// T01/T05 (QA-MUT-6): 3 thinking dots render distinct pulsing alphas and freeze at 0.55 under reduced motion.
#[test]
fn thinking_dots_render_distinct_pulsing_shades_and_freeze_on_reduced_motion() {
    let render_dots = |still: bool| {
        let dir = tempfile::tempdir().unwrap();
        let mut s = crate::test_app(dir.path());
        s.notch = true;
        s.island.reduced_motion.set(still);
        s.island.bots.shown = vec![mark(0, Stage::Thinks, 0)];
        s.island.bots.thinking.set_thinking(true, 0, still);
        s.island.bots.thinking.tick(300, 1, still);
        let mut rt = rune::Runtime::new(s, crate::view, (300.0, 100.0), rune::Env::new(true, 1.0));
        rt.set_system_reduced_motion(still);
        for _ in 0..4 {
            rt.frame(1.0 / 60.0);
        }
        rt.elements()
            .into_iter()
            .filter(|el| {
                (el.target[2] - 4.0).abs() < 0.1
                    && (el.target[3] - 4.0).abs() < 0.1
                    && (el.radius - 2.0).abs() < 0.1
            })
            .map(|el| el.fill.a)
            .collect::<Vec<_>>()
    };

    let moving = render_dots(false);
    assert_eq!(moving.len(), 3, "T01: expected 3 thinking dots");
    let min_a = moving.iter().copied().fold(f32::INFINITY, f32::min);
    let max_a = moving.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    assert!(
        max_a - min_a > 0.1,
        "T01 (QA-MUT-6): 3 dots must pulse with distinct shades, got {moving:?}"
    );

    let frozen = render_dots(true);
    assert_eq!(frozen.len(), 3);
    assert!(
        frozen.iter().all(|&a| (a - 0.55).abs() < 0.02),
        "T05: reduced motion dots must stay static at 0.55, got {frozen:?}"
    );
}

/// T01/T06 (QA-MUT-8): notch_bot::tick must schedule avatar wakes while thinking.
#[test]
fn notch_bot_tick_schedules_avatar_wake_while_thinking() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    MARKS.lock().unwrap().clear();
    let dir = tempfile::tempdir().unwrap();
    let mut s = crate::test_app(dir.path());
    s.notch = true;
    s.island.shell.prefs.bot = true;
    // since = 0 so PATIENCE has elapsed and visible() itself schedules no wake.
    MARKS.lock().unwrap().push(mark(0, Stage::Thinks, 0));

    let mut rt = rune::Runtime::new(s, |_, _| rune::el(), (140.0, 60.0), rune::Env::new(true, 1.0));
    rt.poll = Some(|s, _clock, tx| tick(s, tx));
    rt.frame(1.0 / 60.0);
    assert!(
        rt.wake_deadline().is_some(),
        "T01 (QA-MUT-8): notch_bot::tick must call tx.wake_after for thinking avatar"
    );
    MARKS.lock().unwrap().clear();
}

/// T02 (QA-MUT-9): share() must never invent fake steps when chat.work is None.
#[test]
fn share_does_not_invent_steps_when_work_is_none() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    MARKS.lock().unwrap().clear();
    let dir = tempfile::tempdir().unwrap();
    let mut s = crate::test_app(dir.path());
    s.page = Page::Home;
    let (_reply, inbox) = std::sync::mpsc::channel();
    s.chat.waiting = Some((inbox, super::super::assistant_make::Want::Chat));
    s.chat.work = None;
    s.chat.local_search = None;
    share(&s);

    let shared = MARKS.lock().unwrap().clone();
    assert_eq!(shared.len(), 1);
    assert_eq!(shared[0].stage, Stage::Thinks);
    assert!(
        shared[0].steps.is_empty(),
        "T02 (QA-MUT-9): share() must not invent steps when work is None, got {:?}",
        shared[0].steps
    );
    MARKS.lock().unwrap().clear();
}

/// Pressing Stop while unseen after >= 1s shows Done, as #318 expects (Stop is not idle).
#[test]
fn stop_while_unseen_after_patience_shows_done() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    for with_work in [true, false] {
        MARKS.lock().unwrap().clear();
        let dir = tempfile::tempdir().unwrap();
        let mut s = crate::test_app(dir.path());
        s.page = Page::Home; // unseen
        let (_reply, inbox) = std::sync::mpsc::channel();
        s.chat.waiting = Some((inbox, super::super::assistant_make::Want::Chat));
        if with_work {
            let (work, _report) = super::super::bot_work::Work::start([
                super::super::bot_work::Step::Thinking,
            ]);
            s.chat.work = Some(work);
        }
        share(&s);
        assert_eq!(MARKS.lock().unwrap().len(), 1);
        assert_eq!(MARKS.lock().unwrap()[0].stage, Stage::Thinks);

        // Simulate >= 1s elapsed before user stops the request.
        MARKS.lock().unwrap()[0].since = 0;
        super::super::assistant::stop(&mut s);
        share(&s);
        let after = MARKS.lock().unwrap().clone();
        let stages: Vec<_> = after.iter().map(|mark| mark.stage).collect();
        assert!(
            !stages.contains(&Stage::Thinks),
            "Stop (with_work={with_work}) must leave thinking; got {stages:?}"
        );
        assert_eq!(stages, [Stage::Done], "Stop (with_work={with_work}) must show Done");
    }
}

/// QA gap 1: after thinking ends, the Notch window goes back to 36 px while the Bot pill
/// still shows Done, Failed or Asks.
#[test]
fn window_returns_to_36px_after_done_failed_and_asks() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = crate::test_app(dir.path());
    s.notch = true;
    s.island.shell.prefs.bot = true;

    let mut thinking = mark(0, Stage::Thinks, 0);
    thinking.steps = vec!["Looking through your notes and tasks".to_owned()];
    s.island.bots.shown = vec![thinking.clone()];
    let during = s.island.shell.window(super::super::island::pill(&s));
    assert!(during.1 > 36.0, "window must grow while the thinking caption shows, got {}", during.1);

    for stage in [Stage::Done, Stage::Failed, Stage::Asks] {
        // Steps stay on the mark, as they can after thinking; only Thinks shows a caption.
        let mut after = thinking.clone();
        after.stage = stage;
        s.island.bots.shown = vec![after];
        let pill = super::super::island::pill(&s);
        assert!(matches!(pill, super::super::island::Pill::Bot(..)), "{stage:?} must still show the Bot pill, got {pill:?}");
        let win = s.island.shell.window(pill);
        assert_eq!(win.1, 36.0, "Notch window must return to 36px after {stage:?}, got {}", win.1);
    }
}

/// QA gap 3: while the EXIT spring settles after thinking, bot() must pass the exit frame
/// (with its EXIT progress) to face(). A non-Fox face is laid out `size * scale`, so the
/// rendered width/height ratio shows the squash face() received.
#[test]
fn exit_frame_progress_reaches_face_after_thinking() {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU64, Ordering};

    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    // Independent solution of the POP spring at 230 ms followed by the EXIT spring.
    let frames: [(u64, f32, f32); 4] = [
        (0, 1.077963, 1.127635),
        (16, 1.022606, 1.127635),
        (32, 0.916475, 1.106120),
        (48, 0.789585, 1.077706),
    ];
    for stage in [Stage::Done, Stage::Failed, Stage::Asks] {
        MARKS.lock().unwrap().clear();
        let dir = tempfile::tempdir().unwrap();
        let mut s = crate::test_app(dir.path());
        s.notch = true;
        s.island.shell.prefs.bot = true;
        // This fixture exercises the bot's exit animation, not a scheduled brief.
        // The independent coexistence test below keeps the brief enabled.
        s.store.write(|db| vestra_core::write_setting(db, "native.morning-brief.config", r#"{"enabled":false}"#)).unwrap();
        let now = 100_000; // The system clock starts at 10 seconds.
        let time = Arc::new(AtomicU64::new(now));
        s.island.bots.clock = Clock::Manual(time.clone());
        let mut m = mark(0, Stage::Thinks, 0);
        m.animal = Animal::Bear;
        MARKS.lock().unwrap().push(m.clone());
        // Think until the squash wave is near its peak (~227 ms).
        let start = now - 230;
        s.island.bots.thinking.set_thinking(true, start, false);
        s.island.bots.thinking.tick(start, 1, false);
        s.island.bots.thinking.tick(now, 1, false);
        MARKS.lock().unwrap().clear();
        m.stage = stage;
        m.since = now;
        MARKS.lock().unwrap().push(m);

        let mut rt = rune::Runtime::new(s, crate::view, (400.0, 120.0), rune::Env::new(true, 1.0));
        rt.poll = Some(|s, _c, tx| super::super::island::tick(s, tx));
        for (elapsed, progress, expected) in frames {
            time.store(now + elapsed, Ordering::Relaxed);
            rt.frame(1.0 / 60.0);
            let thinking = &rt.state.island.bots.thinking;
            assert!(thinking.springs_active(), "{stage:?}: exit spring must still be active at {elapsed} ms");
            let f = thinking.frame();
            assert!(
                (f.progress - progress).abs() < 0.001,
                "{stage:?}: exit progress at {elapsed} ms must be {progress}, got {}",
                f.progress
            );
            assert!(rt.wake_deadline().is_some(), "{stage:?}: an active exit spring must schedule another frame");

            // Look only inside the face: the neighboring clock text changes width with the time of day.
            let elements = rt.elements();
            let face = elements
                .iter()
                .find(|e| e.key.as_deref() == Some("notch-bot-face-0"))
                .expect("the Notch shows the bot's face");
            let inside = format!("{}/", face.path);
            let rendered = elements
                .iter()
                .filter(|e| e.path.starts_with(&inside))
                .map(|e| e.target)
                .filter(|t| t[2] > 15.0 && t[3] > 15.0 && t[2] < 32.0 && t[3] < 32.0)
                .map(|t| t[2] / t[3])
                .max_by(|a, b| (a - 1.0).abs().total_cmp(&(b - 1.0).abs()))
                .unwrap_or(1.0);
            assert!(
                (rendered - expected).abs() < 0.01,
                "{stage:?}: face() must receive the EXIT frame (progress {}, ratio {expected}), rendered ratio {rendered}",
                f.progress
            );

            // Redrawing without advancing the clock keeps the same animation frame.
            let before = rt.state.island.bots.thinking.frame().clone();
            rt.frame(1.0 / 60.0);
            assert_eq!(&before, rt.state.island.bots.thinking.frame(), "{stage:?}: only the clock advances the exit");
        }

        time.store(now + 1000, Ordering::Relaxed);
        rt.frame(1.0 / 60.0);
        let thinking = &mut rt.state.island.bots.thinking;
        assert!(!thinking.springs_active(), "{stage:?}: exit spring must settle");
        assert_eq!(thinking.frame().progress, 0.0);
        assert_eq!(thinking.tick(now + 1000, 0, false).1, None, "{stage:?}: a settled exit must not request animation wakes");
    }
    MARKS.lock().unwrap().clear();
}

/// Q7: the Notch pill as the real app fills it, through `share()` (not `show_for_test`).
#[test]
fn q7_notch_pill_via_share_uses_the_saved_colour() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    MARKS.lock().unwrap().clear();
    let dir = tempfile::tempdir().unwrap();
    let mut s = crate::test_app(dir.path());
    crate::pages::bot_view::load(&mut s);
    let db = s.store.reader().unwrap();
    db.execute("INSERT INTO bots(id,name,instructions,animal,color) VALUES(1,'Hijau','x','bear','#3fc777')", [])
        .unwrap();
    drop(db);
    crate::pages::bot_view::load(&mut s);
    s.bot_ui.active = 1;
    s.page = Page::Home;
    let (_reply, inbox) = std::sync::mpsc::channel();
    s.chat.waiting = Some((inbox, super::super::assistant_make::Want::Chat));
    share(&s);
    let marks = MARKS.lock().unwrap().clone();
    assert_eq!(
        marks.iter().map(|m| (m.bot, m.stage, m.color)).collect::<Vec<_>>(),
        [(1, Stage::Thinks, Some([0x3f, 0xc7, 0x77]))],
        "share() tells the Notch the saved colour"
    );

    let mut notch = crate::test_app(dir.path());
    crate::pages::bot_view::load(&mut notch);
    notch.notch = true;
    notch.island.shell.prefs.bot = true;
    notch.island.bots.shown = marks;
    let mut rt = rune::Runtime::new(notch, crate::view, (780.0, 330.0), rune::Env::new(true, 1.0));
    for _ in 0..150 {
        rt.frame(1.0 / 60.0);
    }
    let px = rt.capture_subtree_pixels("notch-bot-face-1").expect("notch face").to_rgba().unwrap().2;
    let green = px
        .chunks(4)
        .filter(|p| {
            p[3] > 230
                && ((p[0].abs_diff(0x3f) <= 10 && p[1].abs_diff(0xc7) <= 10 && p[2].abs_diff(0x77) <= 10)
                    || (p[0].abs_diff(0x75) <= 12 && p[1].abs_diff(0xd7) <= 12 && p[2].abs_diff(0x9d) <= 12)
                    || (p[0].abs_diff(0x31) <= 12 && p[1].abs_diff(0x9b) <= 12 && p[2].abs_diff(0x5d) <= 12))
        })
        .count();
    assert!(green > 10, "notch pill face shows the saved colour via share(), got {green}");
    MARKS.lock().unwrap().clear();
}

/// Stop ends the request, so the pill stops thinking: after more than a second it shows done.
#[test]
fn stop_takes_the_pill_out_of_thinking() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    MARKS.lock().unwrap().clear();
    let dir = tempfile::tempdir().unwrap();
    let mut s = crate::test_app(dir.path());
    s.page = Page::Home;
    let (_reply, inbox) = std::sync::mpsc::channel();
    s.chat.waiting = Some((inbox, super::super::assistant_make::Want::Chat));
    share(&s);
    let stages: Vec<_> = MARKS.lock().unwrap().iter().map(|mark| mark.stage).collect();
    assert_eq!(stages, [Stage::Thinks]);

    MARKS.lock().unwrap()[0].since = 0;
    super::super::assistant::stop(&mut s);
    share(&s);
    let stages: Vec<_> = MARKS.lock().unwrap().iter().map(|mark| mark.stage).collect();
    assert!(!stages.contains(&Stage::Thinks), "still thinking after Stop: {stages:?}");
    assert_eq!(stages, [Stage::Done]);
}

/// A request that fails while the user is elsewhere shows failed in the pill, told by the
/// main window itself.
#[test]
fn a_failed_request_shows_failed_in_the_pill() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    MARKS.lock().unwrap().clear();
    let dir = tempfile::tempdir().unwrap();
    let mut s = crate::test_app(dir.path());
    s.page = Page::Home;
    let (_reply, inbox) = std::sync::mpsc::channel();
    s.chat.waiting = Some((inbox, super::super::assistant_make::Want::Chat));
    share(&s);
    let stage = MARKS.lock().unwrap()[0].stage;
    assert_eq!(stage, Stage::Thinks);

    MARKS.lock().unwrap()[0].since = 0;
    s.chat.waiting = None;
    s.chat.error = Some("The provider did not answer.".to_owned());
    share(&s);
    let stages: Vec<_> = MARKS.lock().unwrap().iter().map(|mark| mark.stage).collect();
    assert_eq!(stages, [Stage::Failed]);
}

#[test]
fn morning_brief_waits_while_bot_needs_consent() {
    let _serial=SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let dir=tempfile::tempdir().unwrap();
    let mut s=crate::test_app(dir.path());
    s.notch=true;
    s.island.shell.prefs.bot=true;
    s.store.write(|db| vestra_core::write_setting(db,"native.morning-brief.config",
        r#"{"enabled":true,"minute":0,"weekdays":false,"quiet_start":0,"quiet_end":0,"catchup_end":1439}"#)).unwrap();
    s.island.bots.shown=vec![mark(1,Stage::Asks,0)];
    let now=chrono::Local::now();
    assert!(super::super::morning_brief::poll(&mut s,now,&mut rune::Tx::default()));
    assert!(super::super::morning_brief::ready(&s),"local brief still accessible from Today");
    assert!(super::super::notch_alert::current(&s,now.timestamp()).is_none(),"brief must not hide the Bot consent pill");
    s.island.bots.shown.clear();
    assert_eq!(super::super::notch_alert::current(&s,now.timestamp()).unwrap().what,super::super::notch_alert::What::Brief);
}
