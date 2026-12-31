//! RED #313: only a fixed synthetic browser entry, never general URLs.
#[cfg(all(windows, not(feature = "store")))]
#[test]
fn browser_lab_entry_is_opt_in_and_stages_one_physical_review() {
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
    let mut rt = rune::Runtime::new(app, crate::view, (1440., 2000.), rune::Env::new(true, 1.));
    for _ in 0..24 {
        rt.frame(1. / 60.);
    }
    assert!(
        rt.find("bot-browser-lab-launch").is_none(),
        "browser lab is OFF by default"
    );
    rt.click("bot-control-enable");
    for _ in 0..24 {
        rt.frame(1. / 60.);
    }
    assert!(
        rt.find("bot-browser-lab-launch").is_some(),
        "fixed browser lab launch review entry required"
    );
    rt.click("bot-browser-lab-launch");
    for _ in 0..24 {
        rt.frame(1. / 60.);
    }
    let reviews = crate::bots::control::reviews(root.path());
    if crate::control_fixture::safe_standard() {
        assert_eq!(reviews.len(), 1, "one exact review, no auto action");
        assert!(reviews[0].action().contains("synthetic browser"));
    } else {
        assert!(
            reviews.is_empty(),
            "elevated/unknown process denies browser review"
        );
    }
    crate::bots::control::stop_now();
    rt.state
        .store
        .write(|db| crate::bots::control::recover(db, root.path()))
        .unwrap();
    assert!(crate::bots::control::reviews(root.path()).is_empty());
}

#[cfg(all(windows, not(feature = "store")))]
#[test]
fn browser_fixture_rejects_wrong_chat_route_and_unowned_action() {
    use crate::bots::control::{BrowserOp, LabAction, Origin};
    use crate::pages::migration_gate_tests::{ENV, fixture_workspace, start};
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let _control = crate::bots::control::CONTROL_TEST_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let root = fixture_workspace();
    let mut app = start();
    crate::pages::assistant::save_chats(&mut app);
    let chat = app.chat.current.unwrap();
    app.store
        .write(|db| crate::bots::control::set_enabled(db, 0, true))
        .unwrap();
    let wrong = Origin {
        bot: 0,
        chat,
        route: "not-a-browser-route".into(),
    };
    assert!(crate::control_browser_lab::attest(root.path(), &wrong, BrowserOp::Launch).is_none());
    assert!(
        app.store
            .write(|db| crate::bots::control::fixture_propose(
                db,
                root.path(),
                0,
                chat + 999,
                LabAction::Browser(BrowserOp::Launch)
            ))
            .is_none()
    );
    assert!(
        app.store
            .write(|db| crate::bots::control::fixture_propose(
                db,
                root.path(),
                0,
                chat,
                LabAction::Browser(BrowserOp::Click)
            ))
            .is_none()
    );
    assert!(crate::bots::control::reviews(root.path()).is_empty());
    assert!(!crate::control_browser_lab::has_worker(root.path()));
}
#[cfg(feature = "store")]
#[test]
fn browser_fixture_store_entry_and_worker_are_unavailable() {
    use crate::pages::migration_gate_tests::{ENV, fixture_workspace, start};
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let root = fixture_workspace();
    let mut app = start();
    crate::pages::bot_view::enter(&mut app, true);
    crate::pages::bot_view::profile(&mut app);
    let mut rt = rune::Runtime::new(app, crate::view, (1440., 2000.), rune::Env::new(true, 1.));
    for _ in 0..24 {
        rt.frame(1. / 60.);
    }
    assert!(rt.find("bot-browser-lab-launch").is_none());
    assert!(!crate::control_browser_lab::has_worker(root.path()));
}
