use super::*;
use crate::bots::routine::When;
use crate::pages::bot_requests::{Outcome, exact, handle};
use crate::pages::migration_gate_tests::{ENV, fixture_workspace, start};
use rune::{Env, Runtime};

fn settle(rt: &mut Runtime<App>) {
    for _ in 0..30 {
        rt.frame(1.0 / 60.0);
    }
}

fn held(app: &App) -> &Outcome {
    app.chat.outcomes.last().unwrap()
}

fn typed(app: &mut App, words: &str) {
    assert!(handle(app, words), "{words}");
}

#[test]
fn a_routine_from_one_sentence_is_shaped_in_words_and_starts_on_a_yes() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let _dir = fixture_workspace();
    let mut app = start();
    typed(&mut app, "setiap hari jam 08.30 WITA cari lowongan supply chain Bali dan kabari aku");
    let first = held(&app).job.clone().unwrap();
    assert!(held(&app).pending && app.bot_ui.fleet.jobs.is_empty());
    assert_eq!(first.ask().unwrap().web.as_deref(), Some("lowongan supply chain Bali"));
    assert_eq!((first.when(), first.zone), (Some(When::Days(127, 510)), Some(480)));

    // The words change the one that waits instead of making a second one.
    typed(&mut app, "jam 9 aja");
    let moved = held(&app).job.clone().unwrap();
    assert_eq!((moved.id, moved.when(), moved.zone), (0, Some(When::Days(127, 540)), Some(480)));
    assert_eq!(moved.ask(), first.ask());
    // Words that could mean either leave it waiting.
    for unclear in ["jadi", "sekarang", "ya tapi yang remote", ""] {
        assert!(!crate::pages::bot_requests::settle_card(&mut app, unclear) && held(&app).pending, "{unclear}");
    }
    typed(&mut app, "ya, aktifkan");
    assert_eq!(app.bot_ui.fleet.jobs.len(), 1);
    assert!(!held(&app).pending);
    // The same words later are a message like any other.
    assert!(!exact(&mut app, "ya"));

    let id = app.bot_ui.fleet.jobs[0].id;
    typed(&mut app, "ubah rutinitas supply chain: tiap senin jam 7");
    assert_eq!(app.bot_ui.fleet.jobs[0].when(), Some(When::Days(127, 540)), "nothing is saved yet");
    typed(&mut app, "batal");
    assert_eq!(app.bot_ui.fleet.jobs[0].when(), Some(When::Days(127, 540)));
    typed(&mut app, "ubah rutinitas supply chain: tiap senin jam 7");
    typed(&mut app, "ok");
    let changed = &app.bot_ui.fleet.jobs[0];
    assert_eq!((changed.id, changed.when(), changed.zone), (id, Some(When::Days(1, 420)), Some(480)));
    assert_eq!(app.bot_ui.fleet.jobs.len(), 1);
}

#[test]
fn a_change_of_a_routine_that_is_gone_brings_nothing_back() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let _dir = fixture_workspace();
    let mut app = start();
    typed(&mut app, "setiap hari jam 8 cari berita kopi");
    typed(&mut app, "aktifkan");
    typed(&mut app, "ubah rutinitas kopi: jam 9");
    let id = app.bot_ui.fleet.jobs[0].id;
    crate::pages::bot_view::change(&mut app, |fleet, db| fleet.delete_job(db, id)).unwrap();
    typed(&mut app, "ya");
    assert!(app.bot_ui.fleet.jobs.is_empty());
    assert_eq!(app.chat.error.as_deref(), Some(t("This routine was deleted meanwhile.")));
}

#[test]
fn the_card_and_its_button_stand_in_the_chat() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let _dir = fixture_workspace();
    let mut app = start();
    crate::pages::bot_view::change(&mut app, |_, db| vestra_core::write_setting(db, "native.onboarded", "1")).unwrap();
    app.page = crate::Page::Assistant;
    crate::pages::bot_view::show_chat(&mut app);
    typed(&mut app, "setiap hari jam 08.30 cari lowongan supply chain Bali");
    let turn = held(&app).turn;
    let mut rt = Runtime::new(app, crate::view, (1280., 860.), Env::new(true, 1.0));
    settle(&mut rt);
    rt.click("bot-confirm");
    settle(&mut rt);
    assert_eq!(rt.state.bot_ui.fleet.jobs.len(), 1);
    assert!(rt.find("bot-confirm").is_none());
    rt.click(&format!("routine-work-{turn}"));
    settle(&mut rt);
    assert!(rt.find("routine-run").is_some());
}
