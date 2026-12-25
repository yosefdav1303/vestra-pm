//! Vestra Bot V1 release gate: migration and data separation on a copy of a pre-Vestra-Bot workspace.

use crate::App;
use rusqlite::{Connection, types::ValueRef};

const FIXTURE: &str = include_str!("fixtures/pre_vestra_bot_workspace.sql");

/// The workspace root comes from a process-wide env var, so gate tests run one at a time.
pub(super) static ENV: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Copies the fixture into a fresh workspace folder and points the app at it.
pub(super) fn fixture_workspace() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let path = vestra_core::database_path(dir.path());
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    Connection::open(&path)
        .unwrap()
        .execute_batch(FIXTURE)
        .unwrap();
    unsafe { std::env::set_var("VESTRA_WORKSPACE_ROOT", dir.path()) };
    dir
}

/// Opens the workspace the way the app does at startup: store, bots, then chats.
pub(super) fn start() -> App {
    let mut app = crate::workspace(false);
    assert!(app.store.error.is_none(), "{:?}", app.store.error);
    crate::pages::bot_view::load(&mut app);
    assert!(app.bot_ui.error.is_none(), "{:?}", app.bot_ui.error);
    crate::pages::load_chats(&mut app);
    app
}

type Rows = Vec<Vec<String>>;

fn rows(db: &Connection, sql: &str) -> Rows {
    let mut stmt = db.prepare(sql).unwrap();
    let n = stmt.column_count();
    stmt.query_map([], |r| {
        (0..n)
            .map(|i| {
                Ok(match r.get_ref(i)? {
                    ValueRef::Null => "NULL".to_owned(),
                    ValueRef::Integer(v) => v.to_string(),
                    ValueRef::Real(v) => v.to_string(),
                    ValueRef::Text(v) => String::from_utf8_lossy(v).into_owned(),
                    ValueRef::Blob(v) => format!("{v:?}"),
                })
            })
            .collect()
    })
    .unwrap()
    .collect::<rusqlite::Result<_>>()
    .unwrap()
}

/// Old Tasks, Notes and settings, including the old Vestra chat.
fn old_data(db: &Connection) -> [Rows; 3] {
    [
        rows(db, "SELECT * FROM tasks ORDER BY id"),
        rows(db, "SELECT * FROM notes ORDER BY id"),
        rows(
            db,
            "SELECT * FROM settings WHERE key NOT LIKE 'native.chats.bot.%' ORDER BY key",
        ),
    ]
}

fn chat_titles(app: &App) -> Vec<String> {
    app.chat.chats.iter().map(|c| c.title.clone()).collect()
}

pub(super) fn add_bot(app: &mut App, name: &str) -> i64 {
    let fleet = &mut app.bot_ui.fleet;
    app.store
        .write(|db| fleet.add(db, name.into(), String::new()))
        .expect("bot saved")
}

pub(super) fn switch(app: &mut App, bot: i64) {
    crate::pages::assistant::switch_bot(app, bot);
}

/// Sends one message in the open bot chat and saves it, like the chat does.
fn say(app: &mut App, text: &str) {
    app.chat.thread = vec![(true, text.to_owned()), (false, format!("Reply: {text}"))];
    app.chat.current = None;
    crate::pages::assistant::save_chats(app);
}

#[test]
fn migration_keeps_old_workspace_data_and_is_idempotent() {
    let _guard = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let dir = fixture_workspace();
    let path = vestra_core::database_path(dir.path());
    let before = old_data(&Connection::open(&path).unwrap());
    assert_eq!(before[0].len(), 3);
    assert_eq!(before[1].len(), 2);

    let mut snapshots = Vec::new();
    for _ in 0..3 {
        let app = start();
        let db = app.store.reader().unwrap();
        assert_eq!(old_data(db), before, "old Tasks/Notes/chat changed");
        assert_eq!(
            rows(db, "SELECT id, name FROM bots ORDER BY id"),
            [vec!["0".to_owned(), "Vestra".to_owned()]]
        );
        snapshots.push((
            rows(db, "SELECT * FROM bots ORDER BY id"),
            rows(db, "SELECT * FROM bot_jobs ORDER BY id"),
            rows(db, "SELECT * FROM bot_runs ORDER BY id"),
        ));
    }
    assert!(snapshots.windows(2).all(|w| w[0] == w[1]), "{snapshots:?}");
}

#[test]
fn old_chat_stays_with_vestra_and_bot_chats_stay_separate() {
    let _guard = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let dir = fixture_workspace();
    let before = old_data(&Connection::open(vestra_core::database_path(dir.path())).unwrap());
    let mut app = start();
    assert_eq!(app.bot_ui.active, 0);
    assert_eq!(chat_titles(&app), ["Launch plan", "Greeting"]);

    let a = add_bot(&mut app, "Alpha");
    let b = add_bot(&mut app, "Beta");
    for bot in [a, b] {
        switch(&mut app, bot);
        assert!(app.chat.chats.is_empty(), "new bot {bot} starts with chat");
    }

    switch(&mut app, a);
    say(&mut app, "Alpha question");
    switch(&mut app, b);
    assert!(app.chat.chats.is_empty(), "bot B sees bot A chat");
    say(&mut app, "Beta question");
    switch(&mut app, a);
    assert_eq!(chat_titles(&app), ["Alpha question"]);
    switch(&mut app, 0);
    assert_eq!(chat_titles(&app), ["Launch plan", "Greeting"]);
    drop(app);

    // Restart: same ownership after reopening the workspace.
    let mut app = start();
    assert_eq!(chat_titles(&app), ["Launch plan", "Greeting"]);
    switch(&mut app, a);
    assert_eq!(chat_titles(&app), ["Alpha question"]);
    switch(&mut app, b);
    assert_eq!(chat_titles(&app), ["Beta question"]);
    let db = app.store.reader().unwrap();
    assert_eq!(old_data(db), before, "old Tasks/Notes/chat changed");
    let keys = rows(
        db,
        "SELECT key FROM settings WHERE key LIKE 'native.chats%' ORDER BY key",
    );
    assert_eq!(
        keys,
        [
            vec!["native.chats".to_owned()],
            vec![format!("native.chats.bot.{a}")],
            vec![format!("native.chats.bot.{b}")],
        ]
    );
}

#[test]
fn saved_bot_result_appears_once_in_notes_after_restart() {
    let _guard = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let dir = fixture_workspace();
    let old_notes = old_data(&Connection::open(vestra_core::database_path(dir.path())).unwrap())[1].clone();
    let mut app = start();
    let a = add_bot(&mut app, "Alpha");
    let fleet = &mut app.bot_ui.fleet;
    app.store
        .write(|db| fleet.run_now(db, a))
        .expect("report queued");
    let run = app.bot_ui.fleet.runs[0].id;
    let fleet = &mut app.bot_ui.fleet;
    app.store
        .write(|db| fleet.resolve(db, run, true))
        .expect("report saved");
    // Saving the same report again is refused and adds no note.
    let fleet = &mut app.bot_ui.fleet;
    assert!(app.store.write(|db| fleet.resolve(db, run, true)).is_none());
    drop(app);

    for _ in 0..2 {
        let app = start();
        let db = app.store.reader().unwrap();
        let saved = rows(
            db,
            &format!("SELECT id, title FROM notes WHERE title LIKE 'Alpha · %' ORDER BY id"),
        );
        assert_eq!(saved.len(), 1, "{saved:?}");
        assert_eq!(
            rows(db, &format!("SELECT note FROM bot_runs WHERE id={run}")),
            [vec![saved[0][0].clone()]]
        );
        let notes = rows(db, "SELECT * FROM notes ORDER BY id");
        for old in &old_notes {
            assert!(notes.contains(old), "old note changed: {old:?}");
        }
        assert_eq!(notes.len(), old_notes.len() + 1);
    }
}
