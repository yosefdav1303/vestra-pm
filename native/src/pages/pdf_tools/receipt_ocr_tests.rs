use crate::{App, Page};
use rune::{Env, Runtime};

fn settle(rt: &mut Runtime<App>) {
    for _ in 0..15 { rt.frame(1.0 / 60.0); }
}
fn click(rt: &mut Runtime<App>, key: &str) {
    let (x, y) = rt.find(key).unwrap_or_else(|| panic!("missing {key}"));
    rt.pointer_move(x, y); settle(rt);
    rt.pointer_down(x, y); rt.pointer_up(x, y); settle(rt);
}

#[test]
fn receipt_ocr_local_preview_is_discoverable_without_workspace_write() {
    let root = tempfile::tempdir().unwrap();
    let app = crate::test_app(root.path());
    let mut rt = Runtime::new(app, crate::view, (1440., 900.), Env::new(true, 1.));
    settle(&mut rt);
    assert!(rt.find("welcome").is_some());
    click(&mut rt, "welcome-name");
    rt.ime(rune::Ime::Commit("Synthetic receipt OCR fixture".into()));
    settle(&mut rt); click(&mut rt, "welcome-go");
    assert_eq!(rt.state.store.setting("native.onboarded").as_deref(), Some("1"));
    click(&mut rt, "Files");
    assert!(rt.state.page == Page::Files);
    click(&mut rt, "files-pdf-tools");
    assert!(rt.find("pdf-receipt-ocr").is_some(),
        "Receipt OCR must be discoverable in the actual native PDF tools gallery");
    click(&mut rt, "pdf-receipt-ocr");
    assert!(rt.find("receipt-ocr-pick").is_some(), "read-only local image selection must be visible");
    click(&mut rt, "receipt-ocr-pick");
    assert!(rt.file_dialog().is_some(), "explicit native picker, not hidden file access");
    rt.resolve_file_dialog(None).unwrap();
    assert!(rt.state.store.notes.is_empty() && rt.state.store.tasks.is_empty() && rt.state.store.files.is_empty(), "discovery and cancellation must not write any workspace record");
}
