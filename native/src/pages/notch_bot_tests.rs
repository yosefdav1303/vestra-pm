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
    Mark { bot, name: "Bot".into(), animal: Animal::Fox, stage, since, seen: false, steps: Vec::new() }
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
