use crate::{App, Page};
use rune::{Env, Runtime};

fn settle(rt: &mut Runtime<App>) {
    for _ in 0..10 {
        rt.frame(1.0 / 60.0);
    }
}

#[test]
fn whatsapp_beta_is_discoverable_but_off_in_a_fresh_workspace() {
    let root = tempfile::tempdir().unwrap();
    let mut app = crate::test_app(root.path());
    app.page = Page::Settings;
    crate::pages::load_settings(&mut app);
    let mut rt = Runtime::new(app, crate::view, (1440., 900.), Env::new(true, 1.));
    settle(&mut rt);
    let (x, y) = rt
        .find("set-nav-9")
        .expect("WhatsApp Beta must have a native Settings entry");
    rt.pointer_move(x, y);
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
    let click = |rt: &mut Runtime<App>, key: &str| {
        let (x, y) = rt.find(key).unwrap_or_else(|| panic!("missing {key}"));
        rt.pointer_move(x, y);
        settle(rt);
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        settle(rt);
    };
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
