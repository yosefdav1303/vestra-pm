use crate::{App, Page};
use rune::{Env, Runtime};

fn settle(rt: &mut Runtime<App>) {
    for _ in 0..12 {
        rt.frame(1.0 / 60.0);
    }
}
fn click(rt: &mut Runtime<App>, key: &str) {
    let (x, y) = rt.find(key).unwrap_or_else(|| panic!("missing {key}"));
    rt.pointer_move(x, y);
    settle(rt);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    settle(rt);
}

#[test]
fn phone_capture_requires_explicit_local_opt_in_before_loopback_pairing() {
    let root = tempfile::tempdir().unwrap();
    let app = crate::test_app(root.path());
    let mut rt = Runtime::new(app, crate::view, (1440., 900.), Env::new(true, 1.));
    settle(&mut rt);
    assert!(rt.find("welcome").is_some());
    click(&mut rt, "welcome-name");
    rt.ime(rune::Ime::Commit("Synthetic phone fixture".into()));
    settle(&mut rt);
    click(&mut rt, "welcome-go");
    assert_eq!(
        rt.state.store.setting("native.onboarded").as_deref(),
        Some("1")
    );
    click(&mut rt, "Settings");
    assert!(rt.state.page == Page::Settings);
    assert!(
        rt.find("set-nav-26").is_some(),
        "Phone capture must have a native Settings entry, not just a backend endpoint"
    );
    click(&mut rt, "set-nav-26");
    assert_eq!(rt.state.set.section, 26);
    assert!(
        rt.find("phone-capture-enable").is_some(),
        "explicit session opt-in is visible"
    );
    assert!(
        rt.find("phone-capture-start").is_none(),
        "fresh workspace has no reachable pairing action"
    );
    assert!(rt.find("phone-capture-qr").is_none());
    click(&mut rt, "phone-capture-enable");
    assert!(
        rt.find("phone-capture-start").is_none(),
        "choose role explicitly first"
    );
    click(&mut rt, "phone-role-owner");
    assert!(rt.find("phone-capture-start").is_some());
    click(&mut rt, "phone-capture-start");
    assert!(
        rt.find("phone-capture-qr").is_some(),
        "native QR for disposable loopback challenge"
    );
    let accessibility = rt.accessibility_json().to_string();
    assert!(
        accessibility.contains("127.0.0.1:"),
        "only local loopback address shown"
    );
    assert!(
        rt.state.store.notes.is_empty() && rt.state.store.tasks.is_empty(),
        "pairing cannot write workspace actions"
    );
    click(&mut rt, "phone-capture-enable");
    assert!(rt.find("phone-capture-qr").is_none() && rt.find("phone-capture-start").is_none());
}
