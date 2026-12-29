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

/// Runs `check` on a fresh app in English, then again in Indonesian. `speaking` is per thread,
/// so other tests keep their language, and the runtime is built inside it so the first frame
/// already uses that language.
fn in_both_languages(check: fn(bool)) {
    crate::i18n::speaking(Some(false), || check(false));
    crate::i18n::speaking(Some(true), || check(true));
}

/// A saved note `title`, open on the Notes page, in the language of the current thread.
fn open_titled(title: &str) -> (tempfile::TempDir, Runtime<crate::App>, i64) {
    let dir = tempfile::tempdir().unwrap();
    let mut app = crate::test_app(dir.path());
    app.store
        .write(|db| vestra_core::write_setting(db, "native.onboarded", "1"))
        .unwrap();
    crate::pages::new_note(&mut app, title, "", "", "isi");
    let id = app.note.expect("the new note is open");
    app.page = crate::Page::Notes;
    let mut rt = Runtime::new(app, crate::view, (1280.0, 860.0), rune::Env::new(true, 1.0));
    frames(&mut rt);
    (dir, rt, id)
}

/// Texts drawn inside the confirm dialog only (not the sidebar or the editor).
fn dialog_texts(rt: &Runtime<crate::App>) -> Vec<String> {
    rt.elements()
        .iter()
        .filter(|el| !el.exiting && el.path.contains("note-delete-dialog"))
        .filter_map(|el| el.text.clone())
        .collect()
}

/// The index of a dialog button and the text element drawn on it.
fn button_text(rt: &Runtime<crate::App>, key: &str) -> Option<usize> {
    let els = rt.elements();
    let at = els.iter().position(|el| el.key.as_deref() == Some(key) && !el.exiting)?;
    els.iter().position(|el| el.parent == Some(at) && el.text.is_some() && !el.exiting)
}

/// The label and the drawn text of a dialog button.
fn button_words(rt: &Runtime<crate::App>, key: &str) -> (Option<String>, Option<String>) {
    let els = rt.elements();
    let label = els
        .iter()
        .find(|el| el.key.as_deref() == Some(key) && !el.exiting)
        .and_then(|el| el.label.clone());
    let drawn = button_text(rt, key).and_then(|i| els[i].text.clone());
    (label, drawn)
}

/// The colour of the text drawn on a dialog button.
fn button_ink(rt: &Runtime<crate::App>, key: &str) -> Option<rune::Color> {
    button_text(rt, key).and_then(|i| rt.elements()[i].text_color)
}

fn dialog_label(rt: &Runtime<crate::App>) -> Option<String> {
    rt.elements()
        .iter()
        .find(|el| el.key.as_deref() == Some("note-delete-dialog") && !el.exiting)
        .and_then(|el| el.label.clone())
}

fn check_dialog_title(indonesian: bool) {
    let (_dir, mut rt, id) = open_titled("Rencana liburan");
    press(&mut rt, "trash-note");
    assert!(dialog_open(&rt), "clicking trash opens the confirm dialog");
    let want = if indonesian { "Hapus Rencana liburan?" } else { "Delete Rencana liburan?" };
    let texts = dialog_texts(&rt);
    assert!(texts.iter().any(|text| text == want), "dialog title is exactly {want:?}, got {texts:?}");
    assert_eq!(dialog_label(&rt).as_deref(), Some(want), "dialog label is exactly {want:?}");
    escape(&mut rt);

    // Right-click on another note names that note, not the open one.
    crate::pages::new_note(&mut rt.state, "Belanja mingguan", "", "", "telur");
    frames(&mut rt);
    context_trash(&mut rt, id);
    let texts = dialog_texts(&rt);
    assert!(texts.iter().any(|text| text == want), "right-click dialog title is exactly {want:?}, got {texts:?}");
    escape(&mut rt);

    // A note without a title.
    rt.state
        .store
        .write(|db| db.execute("UPDATE notes SET title = '' WHERE id = ?1", [id]).map_err(|e| e.to_string()))
        .unwrap();
    rt.state.store.reload();
    frames(&mut rt);
    assert_eq!(rt.state.store.note(id).map(|n| n.title.clone()).as_deref(), Some(""), "note A has no title");
    context_trash(&mut rt, id);
    let want = if indonesian { "Hapus Tanpa judul?" } else { "Delete Untitled?" };
    let texts = dialog_texts(&rt);
    assert!(texts.iter().any(|text| text == want), "untitled dialog title is exactly {want:?}, got {texts:?}");
}

#[test]
fn the_dialog_title_names_the_note_in_english_and_indonesian() {
    in_both_languages(check_dialog_title);
}

fn check_button_labels(indonesian: bool) {
    let (_dir, mut rt, _id) = open_titled("Rencana liburan");
    press(&mut rt, "trash-note");
    assert!(dialog_open(&rt));
    let (cancel, confirm) = if indonesian { ("Batal", "Hapus") } else { ("Cancel", "Delete") };
    let got_cancel = button_words(&rt, "note-delete-cancel");
    let got_confirm = button_words(&rt, "note-delete-confirm");
    assert_eq!(got_cancel, (Some(cancel.to_owned()), Some(cancel.to_owned())), "the cancel button reads {cancel:?}");
    assert_eq!(got_confirm, (Some(confirm.to_owned()), Some(confirm.to_owned())), "the confirm button reads {confirm:?}");
}

#[test]
fn the_dialog_buttons_have_their_labels() {
    in_both_languages(check_button_labels);
}

#[test]
fn hapus_is_the_danger_button() {
    let (_dir, mut rt, _id) = open_note();
    press(&mut rt, "trash-note");
    assert!(dialog_open(&rt));
    let danger = crate::kit_of(&rt.state).c.danger.fg;
    let confirm = button_ink(&rt, "note-delete-confirm").expect("Hapus draws its label");
    let cancel = button_ink(&rt, "note-delete-cancel").expect("Batal draws its label");
    assert_eq!(confirm, danger, "Hapus is drawn in the danger colour");
    assert_ne!(confirm, cancel, "Hapus looks different from Batal");
}

#[test]
fn batal_holds_the_autofocus() {
    let (_dir, mut rt, id) = open_note();
    press(&mut rt, "trash-note");
    assert!(dialog_open(&rt));
    assert!(focused(&rt, "note-delete-cancel"), "Batal has the focus when the dialog opens");
    assert!(!focused(&rt, "note-delete-confirm"), "Hapus does not have the focus when the dialog opens");
    rt.key(rune::KeyEvent { key: rune::Key::Enter, mods: rune::Mods::default() });
    frames(&mut rt);
    assert!(!dialog_open(&rt), "Enter presses the focused Batal and closes the dialog");
    assert!(kept(&rt, id), "Enter on the focused Batal keeps the note");
}

/// Opens note B while note A stays in the sidebar, then deletes A from its right-click menu.
#[test]
fn right_clicking_another_note_deletes_that_note() {
    let (_dir, mut rt, a) = open_note();
    crate::pages::new_note(&mut rt.state, "Belanja mingguan", "", "", "telur");
    let b = rt.state.note.expect("note B is open");
    frames(&mut rt);
    assert_ne!(a, b);
    assert!(rect(&rt, &format!("page-{a}")).is_some(), "note A is in the sidebar");
    context_trash(&mut rt, a);
    assert!(dialog_open(&rt), "the context menu opens the confirm dialog");
    press(&mut rt, "note-delete-confirm");
    assert!(trashed(&rt, a), "Hapus moves the right-clicked note A to Trash");
    assert!(kept(&rt, b), "the open note B stays");
    assert!(!trashed(&rt, b), "the open note B is not in Trash");
    assert_eq!(rt.state.note, Some(b), "note B stays open");
}
