//! #312: the real broker must remain opt-in and bound to a synthetic lab.
#[cfg(all(windows, not(feature = "store")))]
#[test]
fn fixture_launch_is_a_fresh_notch_review_and_never_an_auto_action() {
    use crate::pages::bot_view;
    use crate::pages::migration_gate_tests::{ENV, fixture_workspace, start};
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let _control = crate::bots::control::CONTROL_TEST_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let root = fixture_workspace();
    let mut app = start();
    bot_view::enter(&mut app, true);
    bot_view::profile(&mut app);
    let mut rt = rune::Runtime::new(
        app,
        crate::view,
        (1440.0, 2000.0),
        rune::Env::new(true, 1.0),
    );
    for _ in 0..24 {
        rt.frame(1.0 / 60.0);
    }
    assert!(
        rt.find("bot-fixture-launch").is_none(),
        "lab unavailable while permission OFF"
    );
    rt.click("bot-control-enable");
    for _ in 0..24 {
        rt.frame(1.0 / 60.0);
    }
    assert!(
        rt.find("bot-fixture-launch").is_some(),
        "the real fixture launch must have a fixed entry point, not a generic OS target"
    );
    rt.click("bot-fixture-launch");
    for _ in 0..24 {
        rt.frame(1.0 / 60.0);
    }
    let reviews = crate::bots::control::reviews(root.path());
    assert_eq!(
        reviews.len(),
        1,
        "physical profile proposal must only stage one exact review"
    );
    assert_eq!(reviews[0].action(), "Open app: Vestra synthetic lab");
    assert!(reviews[0].target().contains("synthetic lab"));
    let count=rt.state.store.read(|db| db.query_row("SELECT COUNT(*) FROM bot_control_audit WHERE action='open_app' AND state='waiting'",[],|r|r.get::<_,i64>(0)).map_err(|e|e.to_string())).unwrap();
    assert_eq!(count, 1);
    // Deliberately do not click Accept in installed/non-fixture native unit tests.
    // Cancelling the proposal must not leave a real process or replayable review.
    crate::bots::control::stop_now();
    rt.state
        .store
        .write(|db| crate::bots::control::recover(db, root.path()))
        .unwrap();
    assert!(crate::bots::control::reviews(root.path()).is_empty());
}
