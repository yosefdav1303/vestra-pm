//! Reviewer entry-point test: no provider or active skill before explicit review configuration.
use crate::pages::migration_gate_tests::{ENV, fixture_workspace};
use crate::pages::test_model::{nothing, open_with, receiver, talk};
use crate::pages::{bot_learn, bot_view};
use rune::{Env, Runtime};

#[test]
fn automatic_candidates_offer_an_explicit_independent_reviewer_without_activating() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let dir = fixture_workspace();
    let (base, inbox) = receiver();
    let mut app = open_with(&dir, &base, "author");
    app.store.write(|db| vestra_core::write_setting(db, "native.onboarded", "1")).unwrap();
    bot_learn::set_mode(&mut app, bot_learn::Mode::Auto);
    for (request, correction) in [
        ("Summarize vendor meeting", "always use exactly 3 bullets"),
        ("Summarize planning meeting", "always write exactly 3 bullets"),
        ("Summarize project meeting", "from now on use exactly 3 bullets"),
    ] {
        talk(&mut app, &inbox, request, "- First\n- Second");
        talk(&mut app, &inbox, correction, "- First\n- Second\n- Third");
    }
    assert_eq!(bot_learn::pending(&app), Some(1));
    assert!(bot_learn::kept(&app).is_empty());
    nothing(&inbox);
    bot_view::enter(&mut app, true);
    bot_view::profile(&mut app);
    let mut rt = Runtime::new(app, crate::view, (1440.0, 900.0), Env::new(true, 1.0));
    for _ in 0..24 {
        rt.frame(1.0 / 60.0);
    }
    assert!(rt.find("bot-skill-reviewer").is_some(),
        "pending automatic skill requires explicit independent reviewer settings and a synthetic retest");
}
