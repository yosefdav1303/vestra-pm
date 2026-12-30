//! #311 red-first safety substrate. No OS control, real screen, or user data.
use crate::pages::migration_gate_tests::{ENV,fixture_workspace,start,add_bot};
use crate::pages::bot_view;

#[test]
fn control_storage_is_durable_and_every_bot_starts_disabled() {
    let _env=ENV.lock().unwrap_or_else(|e|e.into_inner());
    let _root=fixture_workspace();
    let mut app=start();
    let other=add_bot(&mut app,"Synthetic control bot");
    let tables=app.store.read(|db|db.query_row("SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name IN ('bot_control_permissions','bot_control_audit')",[],|r|r.get::<_,i64>(0)).map_err(|e|e.to_string())).unwrap();
    assert_eq!(tables,2,"control permission and audit storage must exist before any actuator is connected");
    let enabled=app.store.read(|db|db.query_row("SELECT COUNT(*) FROM bot_control_permissions WHERE bot IN (0,?1) AND enabled=1",[other],|r|r.get::<_,i64>(0)).map_err(|e|e.to_string())).unwrap();
    assert_eq!(enabled,0,"new bots and installations must be OFF");
}

#[cfg(all(windows,not(feature="store")))]
#[test]
fn control_profile_is_per_bot_off_by_default_and_explicitly_reversible() {
    let _env=ENV.lock().unwrap_or_else(|e|e.into_inner());
    let _root=fixture_workspace();
    let mut app=start();
    let other=add_bot(&mut app,"Synthetic control bot");
    bot_view::enter(&mut app,true);
    bot_view::profile(&mut app);
    let mut rt=rune::Runtime::new(app,crate::view,(1440.0,2000.0),rune::Env::new(true,1.0));
    for _ in 0..24 {rt.frame(1.0/60.0);}
    assert!(rt.find("bot-control-enable").is_some(),"OFF by default requires an explicit control opt-in on the profile");
    rt.click("bot-control-enable");
    for _ in 0..24 {rt.frame(1.0/60.0);}
    let enabled=|app:&crate::App,id:i64|app.store.read(|db|db.query_row("SELECT EXISTS(SELECT 1 FROM bot_control_permissions WHERE bot=?1 AND enabled=1)",[id],|r|r.get::<_,bool>(0)).map_err(|e|e.to_string())).unwrap();
    assert!(enabled(&rt.state,0));
    assert!(!enabled(&rt.state,other),"one bot cannot authorize another");
    assert!(rt.find("bot-control-disable").is_some());
    rt.click("bot-control-disable");
    for _ in 0..24 {rt.frame(1.0/60.0);}
    assert!(!enabled(&rt.state,0),"revoke must take effect immediately without Save");
}

#[cfg(feature="store")]
#[test]
fn store_build_has_no_control_opt_in() {
    let _env=ENV.lock().unwrap_or_else(|e|e.into_inner());
    let _root=fixture_workspace();
    let mut app=start();
    bot_view::enter(&mut app,true);
    bot_view::profile(&mut app);
    let mut rt=rune::Runtime::new(app,crate::view,(1440.0,2000.0),rune::Env::new(true,1.0));
    for _ in 0..24 {rt.frame(1.0/60.0);}
    assert!(rt.find("bot-control-enable").is_none()&&rt.find("bot-control-disable").is_none());
}
