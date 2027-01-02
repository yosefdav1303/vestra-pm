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
    rt.click("bot-profile-advanced");
    for _ in 0..24 {rt.frame(1./60.);}
    assert!(
        rt.find("bot-fixture-launch").is_some(),
        "the real fixture launch must have a fixed entry point, not a generic OS target"
    );
    rt.click("bot-fixture-launch");
    for _ in 0..24 {
        rt.frame(1.0 / 60.0);
    }
    let reviews = crate::bots::control::reviews(root.path());
    // Windows CI may execute as Administrator. The positive approval oracle
    // remains exact for a standard token; an elevated or unverified token
    // must fail before any worker starts. Installed QA uses a verified
    // standard token and must exercise the positive actual path.
    if !crate::control_fixture::safe_standard() {
        assert!(reviews.is_empty());
        assert!(!crate::control_fixture::has_worker(root.path()));
        let deny=rt.state.store.read(|db|db.query_row("SELECT COUNT(*) FROM bot_control_audit WHERE action='open_app' AND state='denied' AND reason='uac_or_elevated'",[],|r|r.get::<_,i64>(0)).map_err(|e|e.to_string())).unwrap();
        assert_eq!(deny, 1, "elevated/unknown process must deny exact launch");
        return;
    }

    assert_eq!(
        reviews.len(),
        1,
        "physical profile proposal must only stage one exact review"
    );
    assert_eq!(reviews[0].action(), "Open app: Vestra synthetic lab");
    assert!(reviews[0].target().contains("synthetic lab"));
    let count=rt.state.store.read(|db| db.query_row("SELECT COUNT(*) FROM bot_control_audit WHERE action='open_app' AND state='waiting'",[],|r|r.get::<_,i64>(0)).map_err(|e|e.to_string())).unwrap();
    assert_eq!(count, 1);
    assert!(
        !crate::control_fixture::has_worker(root.path()),
        "no child before fresh physical Accept"
    );
    // Deliberately do not click Accept in installed/non-fixture native unit tests.
    // Cancelling the proposal must not leave a real process or replayable review.
    crate::bots::control::stop_now();
    rt.state
        .store
        .write(|db| crate::bots::control::recover(db, root.path()))
        .unwrap();
    assert!(crate::bots::control::reviews(root.path()).is_empty());
}

#[cfg(all(windows, not(feature = "store")))]
#[test]
fn fixture_refuses_arbitrary_target_wrong_chat_and_unowned_actions() {
    use crate::bots::control::{Action, LabAction, Origin};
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
    use sha2::{Digest, Sha256};
    let unknown = Origin {
        bot: 0,
        chat,
        route: "not-an-authorized-route".into(),
    };
    assert!(
        crate::control_fixture::attest(
            root.path(),
            &unknown,
            &Action::OpenApp(crate::control_fixture::LAB.into())
        )
        .is_none()
    );
    let origin = Origin {
        bot: 0,
        chat,
        route: format!("{:x}", Sha256::digest(b"vestra-synthetic-control-host-v1")),
    };
    for action in [
        Action::OpenApp("Notepad".into()),
        Action::Type("password: example".into()),
        Action::Type("123456".into()),
        Action::Click { i: 1, j: 1 },
        Action::Screenshot,
    ] {
        assert!(crate::control_fixture::attest(root.path(), &origin, &action).is_none());
    }
    assert!(
        app.store
            .write(|db| crate::bots::control::fixture_propose(
                db,
                root.path(),
                0,
                chat + 999,
                LabAction::Launch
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
                LabAction::Type
            ))
            .is_none()
    );
    assert!(crate::bots::control::reviews(root.path()).is_empty());
    assert!(!crate::control_fixture::has_worker(root.path()));
    if crate::control_fixture::safe_standard() {
        let other = crate::pages::migration_gate_tests::add_bot(&mut app, "Synthetic second bot");
        app.store
            .write(|db| {
                crate::bots::control::fixture_propose(db, root.path(), 0, chat, LabAction::Launch)
            })
            .unwrap();
        assert_eq!(crate::bots::control::reviews(root.path()).len(), 1);
        crate::pages::assistant::switch_bot(&mut app, other);
        app.store
            .write(|db| crate::bots::control::recover(db, root.path()))
            .unwrap();
        assert!(
            crate::bots::control::reviews(root.path()).is_empty(),
            "bot switch fences the old fixture review"
        );
        assert!(!crate::control_fixture::has_worker(root.path()));
    }
}

#[cfg(feature = "store")]
#[test]
fn store_fixture_worker_and_profile_entry_are_unavailable() {
    use crate::pages::bot_view;
    use crate::pages::migration_gate_tests::{ENV, fixture_workspace, start};
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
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
    assert!(rt.find("bot-fixture-launch").is_none() && rt.find("bot-fixture-click").is_none());
    assert!(!crate::control_fixture::safe_standard());
    assert!(!crate::control_fixture::has_worker(root.path()));
}
