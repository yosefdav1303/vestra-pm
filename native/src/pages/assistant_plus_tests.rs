//! The search behind the + of the composer, pressed and typed into as a user does.

use super::*;
use rune::{KeyEvent, Mods, Runtime};

fn frames(rt: &mut Runtime<App>) {
    for _ in 0..6 {
        rt.frame(1.0 / 60.0);
    }
}

fn setup() -> (tempfile::TempDir, Runtime<App>) {
    let dir = tempfile::tempdir().unwrap();
    let mut app = crate::test_app(dir.path());
    crate::pages::bot_view::load(&mut app);
    crate::pages::load_chats(&mut app);
    app.store
        .write(|db| {
            vestra_core::write_setting(db, "native.onboarded", "1")?;
            let project = vestra_core::create_project(db, "Treasury Upgrade".into(), String::new(), None)?.id;
            vestra_core::create_note(db, "Catatan interview treasury".into(), "Inbox".into(), String::new(), "Tanya soal OPICS.".into(), None, None)?;
            vestra_core::create_note(db, "Resep rendang".into(), "Inbox".into(), String::new(), "Santan.".into(), None, None)?;
            vestra_core::create_task(db, "Treasury report".into(), "Minta data ke tim.".into(), "high".into(), Some(project), None)?;
            Ok(())
        })
        .unwrap();
    app.store.reload();
    crate::pages::bot_view::enter(&mut app, true);
    let mut rt = Runtime::new(app, crate::view, (1280.0, 860.0), rune::Env::new(true, 1.0));
    frames(&mut rt);
    (dir, rt)
}

fn rect(rt: &Runtime<App>, key: &str) -> Option<[f32; 4]> {
    rt.elements().into_iter().find(|el| el.key.as_deref() == Some(key)).map(|el| el.rect)
}

fn press(rt: &mut Runtime<App>, key: &str) {
    let [x, y, w, h] = rect(rt, key).unwrap_or_else(|| panic!("{key} is drawn"));
    let (x, y) = (x + w / 2.0, y + h / 2.0);
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    frames(rt);
}

fn key(rt: &mut Runtime<App>, key: Key) {
    rt.key(KeyEvent { key, mods: Mods::default() });
    frames(rt);
}

fn write(rt: &mut Runtime<App>, words: &str) {
    words.chars().for_each(|c| key(rt, Key::Text(c.to_string())));
}

fn names(rt: &Runtime<App>) -> Vec<String> {
    found(&rt.state).into_iter().map(|row| row.name).collect()
}

#[test]
fn a_press_on_plus_opens_the_search_and_enter_takes_the_first_row() {
    let (_dir, mut rt) = setup();
    press(&mut rt, "bot-tools");
    assert!(rt.state.bot_ui.tools && rect(&rt, INPUT).is_some());
    // The menu stands above the + and inside the window.
    let (plus, first) = (rect(&rt, "bot-tools").unwrap(), rect(&rt, "chat-plus-0").unwrap());
    assert!(first[1] >= 0.0 && first[1] + first[3] <= plus[1], "{first:?} {plus:?}");
    assert!(!names(&rt).is_empty(), "the latest things show before anything is typed");
    write(&mut rt, "treas");
    assert_eq!(rt.state.chat.prompt.text, "", "the letters go to the search");
    let found = names(&rt);
    assert_eq!(found.len(), 3, "{found:?}");
    assert!(found[..2].iter().all(|name| name.starts_with("Treasury")) && found[2] == "Catatan interview treasury");
    key(&mut rt, Key::Down);
    key(&mut rt, Key::Down);
    key(&mut rt, Key::Enter);
    assert!(!rt.state.bot_ui.tools && rt.state.chat.docs.len() == 1);
    assert_eq!(rt.state.chat.docs[0].name, "Catatan interview treasury");
    assert!(rt.state.chat.docs[0].text.contains("Tanya soal OPICS."));
    assert!(rect(&rt, "chat-detach-0").is_some(), "it hangs on the message");
    // The next letters are the message again.
    write(&mut rt, "ok");
    assert_eq!(rt.state.chat.prompt.text, "ok");
}

#[test]
fn an_at_sign_opens_the_same_search_and_stays_when_nothing_is_picked() {
    let (_dir, mut rt) = setup();
    press(&mut rt, "chat-input");
    write(&mut rt, "cek ");
    write(&mut rt, "@");
    assert!(rt.state.bot_ui.tools);
    write(&mut rt, "treasury rep");
    key(&mut rt, Key::Enter);
    assert_eq!(rt.state.chat.prompt.text, "cek ");
    assert_eq!(rt.state.chat.docs[0].name, "Treasury report");
    let text = &rt.state.chat.docs[0].text;
    assert!(text.contains("Priority: high") && text.contains("Minta data ke tim."), "{text}");
    // The same task hangs on the message once.
    write(&mut rt, "@");
    write(&mut rt, "treasury rep");
    key(&mut rt, Key::Enter);
    assert_eq!(rt.state.chat.docs.len(), 1);
    // Someone who writes a handle keeps what was typed.
    write(&mut rt, "@");
    write(&mut rt, "budi");
    key(&mut rt, Key::Escape);
    assert!(!rt.state.bot_ui.tools);
    assert_eq!(rt.state.chat.prompt.text, "cek @budi");
    // An address is no order to search.
    write(&mut rt, " a");
    write(&mut rt, "@");
    assert!(!rt.state.bot_ui.tools);
    assert_eq!(rt.state.chat.prompt.text, "cek @budi a@");
}

#[test]
fn a_project_is_picked_for_the_chat_and_the_actions_stand_under_the_search() {
    let (_dir, mut rt) = setup();
    press(&mut rt, "bot-tools");
    write(&mut rt, "treasury up");
    assert_eq!(names(&rt), ["Treasury Upgrade"]);
    for n in 1..=4 {
        assert!(rect(&rt, &format!("chat-plus-{n}")).is_some(), "action {n}");
    }
    key(&mut rt, Key::Enter);
    assert!(crate::pages::assistant_side::project(&rt.state).is_some());
    assert!(rt.state.chat.docs.is_empty());
    press(&mut rt, "bot-tools");
    write(&mut rt, "zzz");
    assert!(names(&rt).is_empty() && rect(&rt, "chat-plus-0").is_some(), "the actions stay");
    // A press on the cross closes it.
    press(&mut rt, "bot-tools");
    assert!(!rt.state.bot_ui.tools);
}

#[test]
fn a_deleted_or_archived_note_is_not_offered() {
    let (_dir, mut rt) = setup();
    let id = rt.state.store.notes.iter().find(|note| note.title == "Resep rendang").unwrap().id;
    rt.state.bot_ui.plus.find = TextEdit::new("rendang");
    assert_eq!(names(&rt), ["Resep rendang"]);
    rt.state.store.write(|db| vestra_core::delete_note(db, id)).unwrap();
    rt.state.store.reload();
    assert!(names(&rt).is_empty());
}
