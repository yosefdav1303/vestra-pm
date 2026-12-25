use super::*;
use crate::pages::migration_gate_tests::{ENV, fixture_workspace, start as open};

fn list(ids: &[&str]) -> Vec<ModelInfo> {
    ids.iter()
        .map(|id| ModelInfo {
            id: (*id).to_owned(),
            name: (*id).to_owned(),
            context: None,
        })
        .collect()
}

/// An app that just stored an API key on the Claude card.
fn with_key() -> App {
    let mut app = open();
    app.set.ai.choice = String::new();
    app.set.ai.held[1] = true;
    app.set.ai.saved[1] = true;
    app
}

#[test]
fn a_key_starts_with_the_newest_middle_model_and_becomes_the_default() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let _dir = fixture_workspace();
    let mut app = with_key();
    assert_eq!(ai::default_model(&app), None);
    offered(&mut app, 1, Ok(list(&["claude-opus-5-6", "claude-sonnet-5-6", "claude-sonnet-4-5"])));
    let to = ai::default_model(&app).unwrap();
    assert_eq!((to.via.as_str(), to.model.as_str()), ("key", "claude-sonnet-5-6"));
    assert!(app.set.ai.key_said[1].as_ref().unwrap().0);

    // A later list never replaces the model the user has.
    offered(&mut app, 1, Ok(list(&["claude-sonnet-6"])));
    assert_eq!(key_model(&app, 1), "claude-sonnet-5-6");
}

#[test]
fn a_refused_key_says_so_and_never_becomes_the_default() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let _dir = fixture_workspace();
    let mut app = with_key();
    offered(&mut app, 1, Err(NoList::Key));
    assert_eq!(ai::default_model(&app), None);
    let (fine, words) = app.set.ai.key_said[1].clone().unwrap();
    assert!(!fine && words.contains("did not accept"), "{words}");
}

#[test]
fn a_key_saved_without_internet_is_used_with_the_model_named_in_the_code() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let _dir = fixture_workspace();
    let mut app = with_key();
    offered(&mut app, 1, Err(NoList::Unreached));
    assert_eq!(ai::default_model(&app).unwrap().model, MAKERS[1].model);
}

#[test]
fn turning_the_default_off_leaves_bots_without_an_ai_until_the_next_connection() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let _dir = fixture_workspace();
    let mut app = with_key();
    offered(&mut app, 1, Err(NoList::Unreached));
    write(&mut app, "provider.kind", "ollama");
    write(&mut app, "provider.model", "llama3.1");
    make_default(&mut app, OFF);
    assert_eq!(ai::default_model(&app), None);
    assert_eq!(app.set.ai.using, None);
    assert!(choose_first(&mut app, "claude"));
    assert_eq!(ai::default_model(&app).unwrap().provider, "claude");
    assert!(!choose_first(&mut app, "chatgpt"));
}
