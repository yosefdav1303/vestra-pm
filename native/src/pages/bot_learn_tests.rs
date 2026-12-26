//! Ways of working that 0.8.41 saved keep working after the update, where they belong.

use super::*;
use crate::bots::stored_skill as stored;
use crate::pages::bot_view::change;
use crate::pages::migration_gate_tests::{ENV, add_bot, fixture_workspace, switch};
use crate::pages::test_model::{open_with, receiver, talk};

const ASKED: &str = "Summarize a meeting with the vendor";

fn saved(app: &mut App, bot: i64, project: Option<i64>, step: &str, approved: bool) -> i64 {
    app.store.write(|db| Ok(stored(db, bot, project, step, approved))).unwrap()
}

#[test]
fn a_saved_way_of_working_still_goes_along_until_the_user_removes_it() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let dir = fixture_workspace();
    let (base, inbox) = receiver();
    let mut app = open_with(&dir, &base, "one");
    let id = saved(&mut app, 0, None, "Decisions first", true);
    saved(&mut app, 0, None, "Never approved", false);
    let call = talk(&mut app, &inbox, ASKED, "Done.");
    assert!(call.system().contains("Decisions first") && !call.system().contains("Never approved"));
    let call = talk(&mut app, &inbox, "Write a poem about rain", "Rain.");
    assert!(!call.system().contains("Decisions first"), "it belongs to other work");
    // The bot's settings list it, and removing it there ends it.
    assert_eq!(kept(&app).iter().map(|skill| skill.id).collect::<Vec<_>>(), [id]);
    forget(&mut app, id);
    assert!(kept(&app).is_empty());
    let call = talk(&mut app, &inbox, ASKED, "Done.");
    assert!(!call.system().contains("Decisions first"));

    // Another bot never had it.
    saved(&mut app, 0, None, "Decisions first", true);
    let other = add_bot(&mut app, "Other");
    switch(&mut app, other);
    assert!(kept(&app).is_empty() && rule(&app, ASKED).is_none());
}

#[test]
fn a_way_of_working_for_one_project_stays_out_of_the_others() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let dir = fixture_workspace();
    let (base, _inbox) = receiver();
    let mut app = open_with(&dir, &base, "one");
    let other = app.store.write(|db| vestra_core::create_project(db, "Second".into(), String::new(), None)).unwrap().id;
    app.store.reload();
    let bot = change(&mut app, |fleet, db| fleet.add_scoped(db, "Treasury".into(), String::new(), Some(1))).unwrap();
    saved(&mut app, bot, Some(1), "Decisions first", true);
    saved(&mut app, bot, Some(other), "Risks first", true);
    switch(&mut app, bot);
    let rule = rule(&app, ASKED).unwrap();
    assert!(rule.contains("Decisions first") && !rule.contains("Risks first"), "{rule}");
}
