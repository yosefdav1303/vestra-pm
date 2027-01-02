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
    assert!(rt.find("bot-control-stop").is_none(), "Disabled control must not expose Stop");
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
    assert!(rt.find("bot-control-stop").is_none(), "Revoked control must not expose Stop");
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
    assert!(rt.find("bot-control-stop").is_none());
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
    click(&mut rt,"bot-profile-advanced",size);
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
    click(&mut main,"bot-profile-advanced",main_size);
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


// Emergency Stop must stay accessible when the profile contents scroll; it
// must never require hunting through settings while an owned lab is active.
#[cfg(all(windows, not(feature = "store")))]
#[test]
fn main_control_stop_is_fixed_and_unique_at_both_compact_scroll_extremes() {
    use crate::bots::control;
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let _control = control::CONTROL_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let _root = fixture_workspace();
    let mut app = start();
    bot_view::enter(&mut app, true);
    bot_view::profile(&mut app);
    app.store.write(|db| control::set_enabled(db, 0, true)).unwrap();
    let mut rt = rune::Runtime::new(app, crate::view, (1000., 680.), rune::Env::new(true, 1.));
    let frames = |rt: &mut rune::Runtime<crate::App>| { for _ in 0..48 { rt.frame(1./60.); } };
    let fixed_rect = |rt: &rune::Runtime<crate::App>| {
        let elements = rt.elements();
        let body = elements.iter().find(|e| !e.exiting && e.key.as_deref()==Some("bot-profile-body")).expect("profile scroll area");
        let stops: Vec<_> = elements.iter().filter(|e| !e.exiting && e.key.as_deref()==Some("bot-control-stop")).collect();
        assert_eq!(stops.len(), 1, "Exactly one main Stop");
        let stop = stops[0];
        assert!(!stop.path.starts_with(&format!("{}/", body.path)), "Emergency Stop must be outside profile scrolling body");
        let [x,y,w,h]=stop.rect;
        assert!(x>=0. && y>=0. && x+w<=1000. && y+h<=680. && w>0. && h>0., "Stop outside compact viewport: {:?}", stop.rect);
        assert!(rt.contains("bot-control-stop", x+w/2., y+h/2.), "Stop center must remain reachable");
        // Footer must preserve existing settings actions, with no overlap.
        for key in ["bot-cancel", "bot-create"] {
            let a=elements.iter().find(|e| !e.exiting && e.key.as_deref()==Some(key)).expect("existing footer action");
            let [ax,ay,aw,ah]=a.rect;
            assert!(ax>=0. && ay>=0. && ax+aw<=1000. && ay+ah<=680. && aw>0. && ah>0., "{key} outside viewport");
            assert!(x+w<=ax || ax+aw<=x || y+h<=ay || ay+ah<=y, "Stop overlaps {key}");
        }
        (stop.rect, body.rect)
    };
    frames(&mut rt);
    assert_eq!(rt.scroll_at_bottom("bot-profile-body"), Some(false), "compact profile begins with actual scrolled content below");
    let (initial, body)=fixed_rect(&rt);
    let (x,y)=(body[0]+body[2]/2.,body[1]+body[3]/2.);
    rt.wheel(x,y,-10000.);
    frames(&mut rt);
    assert_eq!(rt.scroll_at_bottom("bot-profile-body"),Some(true),"actual profile scrolled to bottom");
    assert_eq!(fixed_rect(&rt).0, initial, "Stop moves with profile scroll");
    rt.wheel(x,y,10000.);
    frames(&mut rt);
    assert_eq!(rt.scroll_at_bottom("bot-profile-body"),Some(false));
    assert_eq!(fixed_rect(&rt).0, initial);
}

// No synthetic OS child is launched. A real Rune pointer-down must call the
// same guarded host handler, fence the pending review, and record exactly one
// redacted receipt before the pointer is released.
#[cfg(all(windows, not(feature = "store")))]
#[test]
fn main_control_stop_fences_on_pointer_down_before_release_without_duplicate() {
    use crate::bots::control;
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let _control = control::CONTROL_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let root = fixture_workspace();
    let mut app = start();
    bot_view::enter(&mut app, true);
    bot_view::profile(&mut app);
    app.store.write(|db| control::set_enabled(db,0,true)).unwrap();
    let chat = app.chat.current.unwrap_or(1);
    let review=app.store.write(|db|control::synthetic_review(db,root.path(),0,chat)).unwrap();
    let state_epoch=|app:&crate::App|{
        app.store.read(|db|db.query_row("SELECT state,stop_epoch FROM bot_control_audit WHERE id=?",[review.id()],|r|Ok((r.get::<_,String>(0)?,r.get::<_,i64>(1)?))).map_err(|e|e.to_string())).unwrap()
    };
    let stops=|app:&crate::App|{
        app.store.read(|db|db.query_row("SELECT COUNT(*),COALESCE(MAX(stop_epoch),-1) FROM bot_control_audit WHERE bot=0 AND chat=0 AND action='stop' AND target='workspace' AND state='stopped' AND reason='physical_stop'",[],|r|Ok((r.get::<_,i64>(0)?,r.get::<_,i64>(1)?))).map_err(|e|e.to_string())).unwrap()
    };
    let (pending,epoch)=state_epoch(&app);
    assert_eq!(pending,"waiting");
    assert_eq!(stops(&app).0,0);
    // A tall viewport isolates pointer-down vs release even on the old
    // scrolling implementation, rather than masking this test by clipping.
    let mut rt=rune::Runtime::new(app,crate::view,(1440.,3000.),rune::Env::new(true,1.));
    let frames=|rt:&mut rune::Runtime<crate::App>|{for _ in 0..24{rt.frame(1./60.);}};
    frames(&mut rt);
    let (x,y)=rt.find("bot-control-stop").expect("enabled main Stop");
    assert!(x>=0. && x<1440. && y>=0. && y<3000. && rt.contains("bot-control-stop",x,y),"main Stop center must be reachable in tall view");
    rt.pointer_move(x,y);
    frames(&mut rt);
    rt.pointer_down(x,y);
    frames(&mut rt);
    assert_eq!(state_epoch(&rt.state).0,"stopped","Main Stop must fence the exact pending review before pointer-up");
    let (count,next_epoch)=stops(&rt.state);
    assert_eq!(count,1,"exactly one fresh redacted physical Stop receipt before pointer-up");
    assert!(next_epoch>epoch,"Stop epoch must advance");
    rt.pointer_move(1.,1.);
    rt.pointer_up(1.,1.);
    frames(&mut rt);
    assert_eq!(stops(&rt.state),(count,next_epoch),"release outside must not duplicate Stop");
    assert!(control::reviews(root.path()).is_empty());
    assert!(rt.state.store.read(|db|control::decide_ui(db,root.path(),&review,control::Decision::Accept)).is_err(),"stopped review can never resume");
}

#[cfg(all(windows, not(feature = "store")))]
#[test]
fn advanced_profile_collapses_idle_lab_but_keeps_safety_controls_and_requires_explicit_action() {
    use crate::bots::control;
    use crate::bots::local_fixture;
    let _env=ENV.lock().unwrap_or_else(|e|e.into_inner());
    let _control=control::CONTROL_TEST_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let _root=fixture_workspace();
    let mut app=start();
    bot_view::enter(&mut app,true);
    app.store.write(|db|control::set_enabled(db,0,true)).unwrap();
    app.store.write(|db|local_fixture::set_enabled(db,0,true)).unwrap();
    bot_view::profile(&mut app);
    let chat=app.chat.current;
    let mut rt=rune::Runtime::new(app,crate::view,(1000.,680.),rune::Env::new(true,1.));
    let frames=|rt:&mut rune::Runtime<crate::App>|{for _ in 0..24 {rt.frame(1./60.);}};
    frames(&mut rt);
    assert!(rt.find("bot-fixture-launch").is_none(),"idle synthetic lab launch must be hidden by default");
    assert!(rt.find("bot-local-fixture-patch").is_none(),"idle fixture patch must be hidden by default");
    assert!(rt.find("bot-control-disable").is_some() && rt.find("bot-local-fixture-disable").is_some(),"active opt-outs remain visible");
    assert!(rt.find("bot-control-stop").is_some() && rt.find("bot-create").is_some() && rt.find("bot-cancel").is_some());
    assert!(rt.find("bot-instructions").is_some());
    let before=rt.state.store.read(|db|control::recent(db,0)).unwrap().len();
    let local_before=rt.state.store.read(|db|local_fixture::recent(db,0)).unwrap().len();
    let (x,y)=rt.find("bot-profile-body").unwrap();
    // Stay at the actual scroll pane center (same physical mechanism as
    // the passing marketplace test), with full rectangle containment.
    for _ in 0..12 {
        let ([bx,by,bw,bh],_)=rt.presented("bot-profile-body").unwrap();
        let ([ax,ay,aw,ah],_)=rt.presented("bot-profile-advanced").expect("Advanced disclosure");
        if ax>=bx && ax+aw<=bx+bw && ay>=by && ay+ah<=by+bh && rt.contains("bot-profile-advanced",ax+aw/2.,ay+ah/2.) {break;}
        rt.wheel(x,y,(by+bh/2.-ay-ah/2.).clamp(-500.,500.));
        frames(&mut rt);
    }
    let (ax,ay)=rt.find("bot-profile-advanced").expect("Advanced disclosure");
    assert!(rt.contains("bot-profile-advanced",ax,ay));
    rt.click("bot-profile-advanced");
    frames(&mut rt);
    assert!(rt.find("bot-fixture-launch").is_some() && rt.find("bot-local-fixture-patch").is_some());
    assert!(rt.find("bot-control-stop").is_some());
    assert_eq!(rt.state.store.read(|db|control::recent(db,0)).unwrap().len(),before);
    assert_eq!(rt.state.store.read(|db|local_fixture::recent(db,0)).unwrap().len(),local_before);
    assert!(rt.state.store.read(|db|control::enabled(db,0)).unwrap());
    assert!(rt.state.store.read(|db|local_fixture::enabled(db,0)).unwrap());
    rt.click("bot-cancel");
    frames(&mut rt);
    assert_eq!(rt.state.chat.current,chat);
    rt.update(|s,_|bot_view::profile(s));
    frames(&mut rt);
    assert!(rt.find("bot-profile-panel").is_some());
    assert!(rt.find("bot-fixture-launch").is_none());
    assert!(rt.find("bot-local-fixture-patch").is_none());
    assert!(rt.find("bot-control-disable").is_some());
}

#[cfg(all(windows, not(feature = "store")))]
#[test]
fn control_stop_is_fixed_and_reachable_in_actual_skill_marketplace_subview() {
    use crate::bots::control;
    let _env=ENV.lock().unwrap_or_else(|e|e.into_inner());
    let _control=control::CONTROL_TEST_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let _root=fixture_workspace();
    let mut app=start();
    bot_view::enter(&mut app,true);
    app.store.write(|db|control::set_enabled(db,0,true)).unwrap();
    bot_view::profile(&mut app);
    let mut rt=rune::Runtime::new(app,crate::view,(1000.,680.),rune::Env::new(true,1.));
    let frames=|rt:&mut rune::Runtime<crate::App>|{for _ in 0..48 {rt.frame(1./60.);}};
    frames(&mut rt);
    let (x,y)=rt.find("bot-profile-body").unwrap();
    for _ in 0..12 {
        let ([_,y0,_,h],_)=rt.presented("bot-marketplace-open").expect("existing marketplace entry");
        if y0>=50.&&y0+h<=610. {break;}
        rt.wheel(x,y,(340.-y0-h/2.).clamp(-500.,500.));
        frames(&mut rt);
    }
    let (mx,my)=rt.find("bot-marketplace-open").unwrap();
    assert!(rt.contains("bot-marketplace-open",mx,my));
    rt.click("bot-marketplace-open");
    frames(&mut rt);
    assert!(rt.find("bot-marketplace-back").is_some(),"actual marketplace must be open");
    let elements=rt.elements();
    let body=elements.iter().find(|e|!e.exiting&&e.key.as_deref()==Some("bot-profile-body")).unwrap();
    let stops:Vec<_>=elements.iter().filter(|e|!e.exiting&&e.key.as_deref()==Some("bot-control-stop")).collect();
    assert_eq!(stops.len(),1,"enabled owner must retain exactly one fixed emergency Stop inside skill marketplace");
    assert!(!stops[0].path.starts_with(&format!("{}/",body.path)));
    let [sx,sy,w,h]=stops[0].rect;
    assert!(sx>=0.&&sy>=0.&&sx+w<=1000.&&sy+h<=680.&&rt.contains("bot-control-stop",sx+w/2.,sy+h/2.));
}
