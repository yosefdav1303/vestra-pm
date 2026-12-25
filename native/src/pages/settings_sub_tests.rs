use super::*;
use crate::pages::migration_gate_tests::{ENV, fixture_workspace, start as open};

fn status(signed_in: bool, models: &[&str]) -> AiStatus {
    let model = |id: &&str| AiModel {
        id: (*id).to_owned(),
        name: id.to_uppercase(),
    };
    AiStatus {
        signed_in,
        models: models.iter().map(model).collect(),
        current: models.first().map_or(String::new(), |id| (*id).to_owned()),
    }
}

/// An app whose ChatGPT account was just connected.
fn connected(models: &[&str]) -> App {
    let mut app = open();
    land(&mut app, 0, Reply::Connected(Ok(status(true, models))));
    account(&mut app, 0).seen.installed = true;
    app
}

fn news(app: &App, index: usize) -> &str {
    app.set.ai.subs.account(index).news.as_deref().unwrap_or("")
}

#[test]
fn the_first_connection_becomes_the_default_and_later_ones_wait() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let _dir = fixture_workspace();
    let mut app = open();
    app.set.ai.choice = String::new();
    assert_eq!(ai::default_model(&app), None);
    land(&mut app, 0, Reply::Connected(Ok(status(true, &["a", "b"]))));
    account(&mut app, 0).seen.installed = true;
    assert_eq!(app.set.ai.choice, "chatgpt:subscription");
    assert_eq!(app.store.setting(ai::CHOICE).as_deref(), Some("chatgpt:subscription"));
    assert_eq!(ai::default_model(&app).unwrap().provider, "chatgpt");
    assert!(news(&app, 0).starts_with("Every bot"));

    land(&mut app, 1, Reply::Connected(Ok(status(true, &["x"]))));
    assert_eq!(app.set.ai.choice, "chatgpt:subscription");
    assert!(news(&app, 1).contains("Make default"));

    // Connecting the default account again leaves it the default.
    land(&mut app, 0, Reply::Connected(Ok(status(true, &["a", "b"]))));
    assert!(news(&app, 0).starts_with("Every bot"));
}

#[test]
fn a_signed_out_account_stays_the_choice() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let _dir = fixture_workspace();
    let mut app = connected(&["a"]);
    assert!(signed(&app, 0));
    land(&mut app, 0, Reply::Read(Ok(AiStatus::default())));
    assert!(!signed(&app, 0) && app.set.ai.subs.known(0));
    assert_eq!(app.set.ai.choice, "chatgpt:subscription");
    // Another connected account never takes over by itself.
    land(&mut app, 1, Reply::Connected(Ok(status(true, &["x"]))));
    assert_eq!(app.set.ai.choice, "chatgpt:subscription");
}

#[test]
fn new_models_are_named_and_the_chosen_one_stays() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let _dir = fixture_workspace();
    let mut app = connected(&["a", "b"]);
    let setting = ai::subscription_model_setting("chatgpt");
    super::super::settings_ai::write(&mut app, &setting, "b");
    account(&mut app, 0).news = None;
    land(&mut app, 0, Reply::Read(Ok(status(true, &["a", "b"]))));
    assert_eq!(news(&app, 0), "");
    land(&mut app, 0, Reply::Read(Ok(status(true, &["c", "a", "b"]))));
    assert_eq!(news(&app, 0), "New models: C");
    let subs = &app.set.ai.subs;
    assert!(subs.is_new(0, "c") && !subs.is_new(0, "a"));
    assert_eq!(picked(&app, 0), "b");
    assert_eq!(ai::default_model(&app).unwrap().model, "b");
}

#[test]
fn a_list_that_cannot_be_read_again_keeps_the_account() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let _dir = fixture_workspace();
    let mut app = connected(&["a"]);
    land(&mut app, 0, Reply::Read(Err("fetch failed".to_owned())));
    assert!(signed(&app, 0));
    assert_eq!(app.set.ai.subs.models(0).len(), 1);
    assert_eq!(app.set.ai.subs.account(0).trouble, None);

    // The first check has nothing to keep, so it says what is wrong.
    land(&mut app, 1, Reply::Read(Err("fetch failed".to_owned())));
    let (words, detail) = app.set.ai.subs.account(1).trouble.clone().unwrap();
    assert_eq!((words.as_str(), detail), (errors::OFFLINE, None));
    // A bot may still try, since nobody said the account is signed out.
    assert!(!app.set.ai.subs.known(1));
}

#[test]
fn a_look_that_finds_something_newer_says_so_and_a_refused_one_is_remembered() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let _dir = fixture_workspace();
    let mut app = connected(&["a"]);
    account(&mut app, 0).news = None;
    land(&mut app, 0, Reply::Looked(false, Ok(Found::Waiting)));
    assert!(app.set.ai.subs.account(0).waiting);
    assert_eq!(news(&app, 0), "");

    let newer = status(true, &["a", "z"]);
    land(&mut app, 0, Reply::Looked(true, Ok(Found::Renewed(newer))));
    assert_eq!(news(&app, 0), "New models: Z");
    assert!(!app.set.ai.subs.account(0).waiting);
    assert!(time_of(&app, "renewed", 0) > 0);

    land(&mut app, 0, Reply::Looked(true, Ok(Found::Refused("3.0.0".into()))));
    assert_eq!(news(&app, 0), errors::KEPT);
    assert_eq!(app.store.setting("ai.refused.chatgpt").as_deref(), Some("3.0.0"));
    assert!(signed(&app, 0));

    land(&mut app, 0, Reply::Looked(true, Ok(Found::Newest(Some(status(true, &["a", "z"]))))));
    assert_eq!(news(&app, 0), "You have the newest models.");
}

#[test]
fn a_look_without_internet_only_speaks_up_when_asked() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let _dir = fixture_workspace();
    let mut app = connected(&["a"]);
    account(&mut app, 0).news = None;
    land(&mut app, 0, Reply::Looked(false, Err(errors::REGISTRY.to_owned())));
    assert_eq!(news(&app, 0), "");
    land(&mut app, 0, Reply::Looked(true, Err(errors::OFFLINE.to_owned())));
    assert_eq!(news(&app, 0), errors::REGISTRY);
    assert_eq!(app.set.ai.subs.account(0).trouble, None);
}

#[test]
fn a_look_is_due_after_its_time_and_after_the_clock_was_set_back() {
    let now = 100 * DAY;
    assert!(due(now, 0, WEEK));
    assert!(!due(now, now - DAY + 1, DAY));
    assert!(due(now, now - DAY, DAY));
    assert!(due(now, now + DAY, WEEK));
}

#[test]
fn an_account_choice_names_its_card() {
    assert_eq!(chosen("chatgpt:subscription"), Some(0));
    assert_eq!(chosen("claude:subscription"), Some(1));
    assert_eq!(chosen("claude"), None);
    assert_eq!(chosen("off"), None);
}
