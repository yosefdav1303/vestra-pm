use crate::{App, Page};
use rune::{Env, Runtime};

fn settle(rt: &mut Runtime<App>) {
    for _ in 0..10 {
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
fn whatsapp_beta_is_discoverable_but_off_in_a_fresh_workspace() {
    let root = tempfile::tempdir().unwrap();
    let app = crate::test_app(root.path());
    let mut rt = Runtime::new(app, crate::view, (1440., 900.), Env::new(true, 1.));
    settle(&mut rt);
    // A fresh workspace really begins in onboarding, not a hidden Settings route. Complete
    // it using the same native controls as the user before inspecting the Settings rail.
    assert!(rt.find("welcome").is_some());
    click(&mut rt, "welcome-name");
    rt.ime(rune::Ime::Commit("Synthetic WhatsApp UAT".into()));
    settle(&mut rt);
    assert_eq!(rt.state.welcome.text, "Synthetic WhatsApp UAT");
    click(&mut rt, "welcome-go");
    assert_eq!(
        rt.state.store.setting("native.onboarded").as_deref(),
        Some("1")
    );
    click(&mut rt, "Settings");
    assert!(rt.state.page==Page::Settings);
    let (x, y) = rt
        .find("set-nav-9")
        .expect("WhatsApp Beta must have a native Settings entry");
    rt.pointer_move(x, y);
    settle(&mut rt);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    settle(&mut rt);
    assert_eq!(rt.state.set.section, 9);
    assert!(
        rt.find("whatsapp-beta-enable").is_some(),
        "explicit opt-in control must be visible"
    );
    assert_ne!(
        rt.state.store.setting("whatsapp.beta.enabled").as_deref(),
        Some("true")
    );
    assert!(
        rt.find("whatsapp-beta-pair").is_none(),
        "fresh workspace cannot start pairing"
    );
    click(&mut rt, "whatsapp-beta-enable");
    assert_eq!(
        rt.state.store.setting("whatsapp.beta.enabled").as_deref(),
        Some("true")
    );
    assert!(
        rt.find("whatsapp-beta-pair").is_none(),
        "mode must be selected first"
    );
    click(&mut rt, "wa-mode-dedicated");
    assert!(rt.find("whatsapp-beta-pair").is_some());
    // No Pair click: no real account and no sidecar launch or credential access.
    click(&mut rt, "whatsapp-beta-enable");
    assert_eq!(
        rt.state.store.setting("whatsapp.beta.enabled").as_deref(),
        Some("false")
    );
    assert!(rt.find("whatsapp-beta-pair").is_none());
}
