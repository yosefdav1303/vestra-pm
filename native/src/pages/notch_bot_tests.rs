use super::*;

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
    Mark { bot, name: "Bot".into(), animal: Animal::Fox, color: None, stage, since, seen: false }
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

/// Q7: the Notch pill as the real app fills it, through `share()` (not `show_for_test`).
#[test]
fn q7_notch_pill_via_share_uses_the_saved_colour() {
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
}

/// Stop ends the request, so the pill stops thinking: after more than a second it shows done.
#[test]
fn stop_takes_the_pill_out_of_thinking() {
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
