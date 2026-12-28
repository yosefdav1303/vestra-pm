//! Deleting a note asks first: the toolbar trash and the sidebar's right-click menu open a
//! confirm dialog, and the note only goes when Hapus is pressed.

use rune::Runtime;

fn frames(rt: &mut Runtime<crate::App>) {
    for _ in 0..4 {
        rt.frame(1.0 / 60.0);
    }
}

/// A saved note "Rencana liburan", open on the Notes page.
fn open_note() -> (tempfile::TempDir, Runtime<crate::App>, i64) {
    let dir = tempfile::tempdir().unwrap();
    let mut app = crate::test_app(dir.path());
    app.store
        .write(|db| vestra_core::write_setting(db, "native.onboarded", "1"))
        .unwrap();
    crate::pages::new_note(&mut app, "Rencana liburan", "", "", "ke Bali");
    let id = app.note.expect("the new note is open");
    app.page = crate::Page::Notes;
    let mut rt = Runtime::new(app, crate::view, (1280.0, 860.0), rune::Env::new(true, 1.0));
    frames(&mut rt);
    (dir, rt, id)
}

fn rect(rt: &Runtime<crate::App>, key: &str) -> Option<[f32; 4]> {
    rt.elements()
        .iter()
        .find(|el| el.key.as_deref() == Some(key) && !el.exiting)
        .map(|el| el.rect)
}

fn center(rt: &Runtime<crate::App>, key: &str) -> (f32, f32) {
    let [x, y, w, h] = rect(rt, key).unwrap_or_else(|| panic!("missing {key}"));
    (x + w / 2.0, y + h / 2.0)
}

fn press(rt: &mut Runtime<crate::App>, key: &str) {
    let (x, y) = center(rt, key);
    rt.pointer_move(x, y);
    rt.frame(1.0 / 60.0);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    frames(rt);
}

fn right_click(rt: &mut Runtime<crate::App>, key: &str) {
    let (x, y) = center(rt, key);
    rt.pointer_move(x, y);
    rt.frame(1.0 / 60.0);
    rt.secondary_down(x, y);
    rt.secondary_up(x, y);
    frames(rt);
}

fn escape(rt: &mut Runtime<crate::App>) {
    rt.key(rune::KeyEvent { key: rune::Key::Escape, mods: rune::Mods::default() });
    frames(rt);
}

/// The note is still in the notes list, not in Trash.
fn kept(rt: &Runtime<crate::App>, id: i64) -> bool {
    rt.state.store.note(id).is_some()
}

fn trashed(rt: &Runtime<crate::App>, id: i64) -> bool {
    rt.state.store.note(id).is_none() && rt.state.store.trash.iter().any(|item| item.note && item.id == id)
}

fn dialog_open(rt: &Runtime<crate::App>) -> bool {
    rect(rt, "note-delete-dialog").is_some()
}

fn shows(rt: &Runtime<crate::App>, words: &str) -> bool {
    rt.elements().iter().any(|el| {
        !el.exiting && (el.text.as_deref() == Some(words) || el.label.as_deref() == Some(words))
    })
}

fn focused(rt: &Runtime<crate::App>, key: &str) -> bool {
    rt.elements()
        .iter()
        .any(|el| el.key.as_deref() == Some(key) && el.focused)
}

/// Opens the sidebar context menu of the note and picks "Move to trash".
fn context_trash(rt: &mut Runtime<crate::App>, id: i64) {
    right_click(rt, &format!("page-{id}"));
    assert!(rect(rt, "ctx-trash").is_some(), "the right-click menu is open");
    press(rt, "ctx-trash");
}

#[test]
fn the_toolbar_trash_asks_before_the_note_goes() {
    let (_dir, mut rt, id) = open_note();
    press(&mut rt, "trash-note");
    assert!(kept(&rt, id), "the note stays until the delete is confirmed");
    assert!(dialog_open(&rt), "clicking trash opens the confirm dialog");
    assert!(shows(&rt, "Rencana liburan") || shows(&rt, &crate::i18n::t("Delete {0}?").replace("{0}", "Rencana liburan")));
    assert!(rect(&rt, "note-delete-cancel").is_some() && rect(&rt, "note-delete-confirm").is_some());
}

#[test]
fn cancel_is_focused_and_keeps_the_note() {
    let (_dir, mut rt, id) = open_note();
    press(&mut rt, "trash-note");
    assert!(dialog_open(&rt));
    assert!(focused(&rt, "note-delete-cancel"), "Batal is the default button");
    press(&mut rt, "note-delete-cancel");
    assert!(!dialog_open(&rt));
    assert!(kept(&rt, id), "Batal keeps the note");
}

#[test]
fn escape_cancels_the_delete() {
    let (_dir, mut rt, id) = open_note();
    press(&mut rt, "trash-note");
    assert!(dialog_open(&rt));
    escape(&mut rt);
    assert!(!dialog_open(&rt), "Esc closes the dialog");
    assert!(kept(&rt, id), "Esc keeps the note");
}

#[test]
fn hapus_moves_the_note_to_trash() {
    let (_dir, mut rt, id) = open_note();
    press(&mut rt, "trash-note");
    assert!(dialog_open(&rt));
    press(&mut rt, "note-delete-confirm");
    assert!(!dialog_open(&rt));
    assert!(trashed(&rt, id), "Hapus moves the note to Trash");
}

#[test]
fn the_context_menu_trash_asks_before_the_note_goes() {
    let (_dir, mut rt, id) = open_note();
    context_trash(&mut rt, id);
    assert!(kept(&rt, id), "the note stays until the delete is confirmed");
    assert!(dialog_open(&rt), "the context menu opens the confirm dialog");
    escape(&mut rt);
    assert!(kept(&rt, id), "Esc keeps the note");
    context_trash(&mut rt, id);
    press(&mut rt, "note-delete-confirm");
    assert!(trashed(&rt, id), "Hapus from the context menu moves the note to Trash");
}

/// The keyboard way into the sidebar menu: the Menu key (or Shift+F10) on the note row.
#[test]
fn the_keyboard_menu_trash_asks_before_the_note_goes() {
    let (_dir, mut rt, id) = open_note();
    // Clicking the row opens the note and leaves the focus on it.
    press(&mut rt, &format!("page-{id}"));
    rt.key(rune::KeyEvent { key: rune::Key::ContextMenu, mods: rune::Mods::default() });
    frames(&mut rt);
    assert!(rect(&rt, "ctx-trash").is_some(), "Menu key opens the note menu");
    press(&mut rt, "ctx-trash");
    assert!(kept(&rt, id), "the note stays until the delete is confirmed");
    assert!(dialog_open(&rt), "the keyboard menu opens the confirm dialog");
}
