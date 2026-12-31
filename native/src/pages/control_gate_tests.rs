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
    assert!(rt.find("bot-local-fixture-enable").is_none());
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

#[cfg(all(windows,not(feature="store")))]
#[test]
fn local_fixture_physical_profile_notch_only_patch_and_reject() {
    use crate::bots::{local_fixture as fixture,control};
    let _env=ENV.lock().unwrap_or_else(|e|e.into_inner());
    let _control=control::CONTROL_TEST_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let root=fixture_workspace();let mut app=start();
    bot_view::enter(&mut app,true);bot_view::profile(&mut app);
    fn frames(rt:&mut rune::Runtime<crate::App>){for _ in 0..24{rt.frame(1./60.);}}
    fn click(rt:&mut rune::Runtime<crate::App>,key:&str,size:(f32,f32)){
        let e=rt.elements().into_iter().find(|e|!e.exiting&&e.key.as_deref()==Some(key)).unwrap_or_else(||panic!("missing {key}"));
        let [x,y,w,h]=e.rect;let (x,y)=(x+w/2.,y+h/2.);
        assert!(x>=0.&&x<size.0&&y>=0.&&y<size.1,"{key} outside viewport {:?}",e.rect);
        rt.pointer_move(x,y);frames(rt);rt.pointer_down(x,y);rt.pointer_up(x,y);frames(rt);
    }
    let size=(1440.,2500.);
    let mut rt=rune::Runtime::new(app,crate::view,size,rune::Env::new(true,1.));frames(&mut rt);
    assert!(rt.find("bot-local-fixture-enable").is_some());
    assert!(rt.find("bot-local-fixture-patch").is_none());
    click(&mut rt,"bot-local-fixture-enable",size);
    assert!(rt.state.store.read(|db|fixture::enabled(db,0)).unwrap());
    click(&mut rt,"bot-local-fixture-patch",size);
    let pending=fixture::review(root.path()).unwrap();
    assert!(!pending.scratch.join("result.txt").exists());
    // Ordinary typed assent has no access to the host-only fixture card.
    rt.state.chat.prompt=rune::TextEdit::new("ya");
    super::assistant::ask(&mut rt.state,false);
    assert_eq!(fixture::review(root.path()).unwrap().id,pending.id);
    assert!(!pending.scratch.join("result.txt").exists());
    drop(rt);let mut app=start();app.notch=true;app.island.shell.mode=super::island::Mode::Open;app.island.reduced_motion.set(true);
    let size=(850.,400.);let mut rt=rune::Runtime::new(app,crate::view,size,rune::Env::new(true,1.));frames(&mut rt);
    assert!(rt.find("local-fixture-exact-preview").is_some());
    click(&mut rt,"notch-local-fixture-reject",size);
    assert!(!pending.scratch.join("result.txt").exists());
    assert_eq!(std::fs::read(pending.scratch.join("source.txt")).unwrap(),b"status=old\n");
    let state=rt.state.store.read(|db|db.query_row("SELECT state FROM bot_local_fixture_audit WHERE id=?",[pending.id],|r|r.get::<_,String>(0)).map_err(|e|e.to_string())).unwrap();
    assert_eq!(state,"rejected");
    // Returning to the profile and reopening Notch mirrors a real second
    // review (a rejected card can collapse the shell immediately).
    drop(rt);let mut app=start();bot_view::enter(&mut app,true);bot_view::profile(&mut app);
    let main_size=(1440.,2500.);let mut main=rune::Runtime::new(app,crate::view,main_size,rune::Env::new(true,1.));frames(&mut main);
    click(&mut main,"bot-local-fixture-patch",main_size);
    let accepted=fixture::review(root.path()).expect("second physical profile action must create a fresh review");
    assert_ne!(accepted.id,pending.id);
    drop(main);let mut app=start();app.notch=true;app.island.shell.mode=super::island::Mode::Open;app.island.reduced_motion.set(true);
    let mut rt=rune::Runtime::new(app,crate::view,size,rune::Env::new(true,1.));frames(&mut rt);
    click(&mut rt,"notch-local-fixture-accept",size);
    let until=std::time::Instant::now()+std::time::Duration::from_secs(5);
    loop{
        // The standalone Rune Runtime drives hit testing; the installed app
        // invokes this same production worker poll from its main/notch tick.
        bot_view::poll(&mut rt.state,&mut rune::Tx::default());
        frames(&mut rt);
        let state=rt.state.store.read(|db|db.query_row("SELECT state FROM bot_local_fixture_audit WHERE id=?",[accepted.id],|r|r.get::<_,String>(0)).map_err(|e|e.to_string())).unwrap();
        if state=="completed"{break;}
        assert!(std::time::Instant::now()<until,"physical Accept did not commit: {state}");
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert_eq!(std::fs::read(accepted.scratch.join("result.txt")).unwrap(),b"status=ready\n");
    assert_eq!(std::fs::read(accepted.scratch.join("source.txt")).unwrap(),b"status=old\n");
    assert!(rt.state.store.write(|db|fixture::decide(db,root.path(),&accepted,true)).is_none());
    for path in [pending.scratch,accepted.scratch]{let _=std::fs::remove_dir_all(path);}
}
