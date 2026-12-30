//! #311 red-first safety substrate. No OS control, real screen, or user data.
use crate::pages::bot_view;
use crate::pages::migration_gate_tests::{ENV, add_bot, fixture_workspace, start};

#[test]
fn control_storage_is_durable_and_every_bot_starts_disabled() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let _control = crate::bots::control::CONTROL_TEST_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let _root = fixture_workspace();
    let mut app = start();
    let other = add_bot(&mut app, "Synthetic control bot");
    let tables=app.store.read(|db|db.query_row("SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name IN ('bot_control_permissions','bot_control_audit')",[],|r|r.get::<_,i64>(0)).map_err(|e|e.to_string())).unwrap();
    assert_eq!(
        tables, 2,
        "control permission and audit storage must exist before any actuator is connected"
    );
    let enabled = app
        .store
        .read(|db| {
            db.query_row(
                "SELECT COUNT(*) FROM bot_control_permissions WHERE bot IN (0,?1) AND enabled=1",
                [other],
                |r| r.get::<_, i64>(0),
            )
            .map_err(|e| e.to_string())
        })
        .unwrap();
    assert_eq!(enabled, 0, "new bots and installations must be OFF");
}

#[cfg(all(windows, not(feature = "store")))]
#[test]
fn control_profile_is_per_bot_off_by_default_and_explicitly_reversible() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let _root = fixture_workspace();
    let mut app = start();
    let other = add_bot(&mut app, "Synthetic control bot");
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
        rt.find("bot-control-enable").is_some(),
        "OFF by default requires an explicit control opt-in on the profile"
    );
    rt.click("bot-control-enable");
    for _ in 0..24 {
        rt.frame(1.0 / 60.0);
    }
    let enabled = |app: &crate::App, id: i64| {
        app.store.read(|db|db.query_row("SELECT EXISTS(SELECT 1 FROM bot_control_permissions WHERE bot=?1 AND enabled=1)",[id],|r|r.get::<_,bool>(0)).map_err(|e|e.to_string())).unwrap()
    };
    assert!(enabled(&rt.state, 0));
    assert!(
        !enabled(&rt.state, other),
        "one bot cannot authorize another"
    );
    assert!(rt.find("bot-control-disable").is_some());
    rt.click("bot-control-disable");
    for _ in 0..24 {
        rt.frame(1.0 / 60.0);
    }
    assert!(
        !enabled(&rt.state, 0),
        "revoke must take effect immediately without Save"
    );
}

#[cfg(feature = "store")]
#[test]
fn store_build_has_no_control_opt_in() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let _root = fixture_workspace();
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
    assert!(rt.find("bot-control-enable").is_none() && rt.find("bot-control-disable").is_none());
}

#[cfg(all(windows, not(feature = "store")))]
#[test]
fn exact_synthetic_notch_review_requires_its_button_and_stop_is_terminal() {
    use crate::bots::control;
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let _control = control::CONTROL_TEST_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let root = fixture_workspace();
    let mut app = start();
    app.store
        .write(|db| control::set_enabled(db, 0, true))
        .unwrap();
    let chat = app.chat.current.unwrap_or(1);
    let review = app
        .store
        .write(|db| control::synthetic_review(db, root.path(), 0, chat))
        .unwrap();
    let state = |app: &crate::App, id: i64| {
        app.store
            .read(|db| {
                db.query_row(
                    "SELECT state FROM bot_control_audit WHERE id=?",
                    [id],
                    |r| r.get::<_, String>(0),
                )
                .map_err(|e| e.to_string())
            })
            .unwrap()
    };
    assert_eq!(state(&app, review.id()), "waiting");
    // Typed assent is not the computer-control authorization surface.
    app.chat.prompt = rune::TextEdit::new("yes");
    super::assistant::ask(&mut app, false);
    assert_eq!(state(&app, review.id()), "waiting");
    app.notch = true;
    app.island.shell.mode = super::island::Mode::Open;
    app.island.reduced_motion.set(true);
    let mut rt = rune::Runtime::new(app, crate::view, (850.0, 400.0), rune::Env::new(true, 1.0));
    for _ in 0..24 {
        rt.frame(1.0 / 60.0);
    }
    assert!(rt.find("notch-control-accept").is_some() && rt.find("notch-control-reject").is_some());
    assert!(rt.find("notch-control-stop").is_some());
    rt.click("notch-control-accept");
    for _ in 0..24 {
        rt.frame(1.0 / 60.0);
    }
    assert_eq!(state(&rt.state, review.id()), "completed"); // only the cfg(test) fake can complete
    assert!(
        rt.state
            .store
            .read(|db| control::decide_ui(db, root.path(), &review, control::Decision::Accept))
            .is_err()
    );
    let reject = rt
        .state
        .store
        .write(|db| control::synthetic_review(db, root.path(), 0, chat))
        .unwrap();
    for _ in 0..24 {
        rt.frame(1.0 / 60.0);
    }
    rt.click("notch-control-reject");
    for _ in 0..24 {
        rt.frame(1.0 / 60.0);
    }
    assert_eq!(state(&rt.state, reject.id()), "rejected");
    let stop = rt
        .state
        .store
        .write(|db| control::synthetic_review(db, root.path(), 0, chat))
        .unwrap();
    for _ in 0..24 {
        rt.frame(1.0 / 60.0);
    }
    rt.click("notch-control-stop");
    for _ in 0..24 {
        rt.frame(1.0 / 60.0);
    }
    assert_eq!(state(&rt.state, stop.id()), "stopped");
    assert!(control::reviews(root.path()).is_empty());
    let stops = rt.state.store.read(|db| db.query_row("SELECT COUNT(*) FROM bot_control_audit WHERE bot=0 AND action='stop' AND target='workspace' AND reason='physical_stop' AND state='stopped'", [], |r| r.get::<_,i64>(0)).map_err(|e| e.to_string())).unwrap();
    assert_eq!(stops, 1, "physical Stop records one redacted event");

    assert!(
        rt.state
            .store
            .read(|db| control::decide_ui(db, root.path(), &stop, control::Decision::Accept))
            .is_err()
    );
}

// #373 test-first. The local fixture capability must have its own default-OFF
// permission and durable audit, rather than borrowing the desktop control grant.
#[test]
fn local_fixture_command_patch_has_independent_off_by_default_storage() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let _root = fixture_workspace();
    let app = start();
    let tables=app.store.read(|db|db.query_row("SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name IN ('bot_local_fixture_permissions','bot_local_fixture_audit')",[],|r|r.get::<_,i64>(0)).map_err(|e|e.to_string())).unwrap();
    assert_eq!(tables, 2, "local command/patch fixture needs independent durable permission and redacted review ledger");
    let grants=app.store.read(|db|db.query_row("SELECT COUNT(*) FROM bot_local_fixture_permissions WHERE enabled=1",[],|r|r.get::<_,i64>(0)).map_err(|e|e.to_string())).unwrap();
    assert_eq!(grants, 0, "local command/patch capability is independently OFF by default");
}
