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

/// Old Tasks, Notes, settings (including the old Vestra chat), projects, workspace meta and canvas.
fn old_data(db: &Connection) -> [Rows; 7] {
    [
        rows(db, "SELECT * FROM tasks ORDER BY id"),
        rows(db, "SELECT * FROM notes ORDER BY id"),
        rows(
            db,
            "SELECT * FROM settings WHERE key NOT LIKE 'native.chats%' ORDER BY key",
        ),
        rows(db, "SELECT * FROM projects ORDER BY id"),
        rows(db, "SELECT * FROM workspace_meta ORDER BY key"),
        rows(db, "SELECT * FROM canvases ORDER BY id"),
        rows(db, "SELECT * FROM canvas_items ORDER BY id"),
    ]
}

/// Every saved chat of the open bot: title, folder and each message (who spoke, text) in order.
type Chats = Vec<(String, String, Vec<(bool, String)>)>;

fn chats(app: &App) -> Chats {
    app.chat
        .chats
        .iter()
        .map(|c| (c.title.clone(), c.folder.clone(), c.turns.clone()))
        .collect()
}

fn chat(
    title: &str,
    folder: &str,
    turns: &[(bool, &str)],
) -> (String, String, Vec<(bool, String)>) {
    (
        title.to_owned(),
        folder.to_owned(),
        turns
            .iter()
            .map(|(me, text)| (*me, (*text).to_owned()))
            .collect(),
    )
}

fn said(text: &str) -> (String, String, Vec<(bool, String)>) {
    chat(
        text,
        "",
        &[(true, text), (false, &format!("Reply: {text}"))],
    )
}

fn old_vestra_chats() -> Chats {
    vec![chat("Greeting", "", &[(true, "Plan the launch"), (false, "Here is a plan."), (true, "Hello"), (false, "Hi there.")])]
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

fn bot_tables(db: &Connection) -> [Rows; 3] {
    [
        rows(db, "SELECT * FROM bots ORDER BY id"),
        rows(db, "SELECT * FROM bot_jobs ORDER BY id"),
        rows(db, "SELECT * FROM bot_runs ORDER BY id"),
    ]
}

#[test]
fn migration_keeps_old_workspace_data_and_is_idempotent() {
    let _guard = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let dir = fixture_workspace();
    let path = vestra_core::database_path(dir.path());
    let before = old_data(&Connection::open(&path).unwrap());
    let raw_chat = vestra_core::read_setting(&Connection::open(&path).unwrap(), "native.chats").unwrap().unwrap();
    assert_eq!(before[0].len(), 3);
    assert_eq!(before[1].len(), 2);
    assert_eq!(before[3].len(), 1, "fixture has a project");
    assert_eq!(before[4].len(), 1, "fixture has workspace meta");
    assert_eq!(before[5].len(), 1, "fixture has a canvas");
    assert_eq!(before[6].len(), 3, "fixture has canvas items");

    let mut snapshots = Vec::new();
    for _ in 0..3 {
        let app = start();
        let db = app.store.reader().unwrap();
        assert_eq!(vestra_core::read_setting(db, "native.chats.before-single-timeline").unwrap().as_deref(), Some(raw_chat.as_str()));
        assert_eq!(chats(&app), old_vestra_chats());
        assert_eq!(
            old_data(db),
            before,
            "old Tasks/Notes/chat/projects/meta/canvas changed"
        );
        assert_eq!(
            rows(db, "SELECT id, name FROM bots ORDER BY id"),
            [vec!["0".to_owned(), "Vestra".to_owned()]]
        );
        snapshots.push(bot_tables(db));
    }
    assert!(snapshots.windows(2).all(|w| w[0] == w[1]), "{snapshots:?}");
}

/// bot_jobs and bot_runs that already hold data survive reopening without duplicates or edits.
#[test]
fn filled_bot_jobs_and_runs_stay_the_same_when_reopened() {
    let _guard = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let dir = fixture_workspace();
    let path = vestra_core::database_path(dir.path());
    let before = old_data(&Connection::open(&path).unwrap());

    let mut app = start();
    let a = add_bot(&mut app, "Alpha");
    // A job written by the first Vestra Bot version, and a report saved to Notes.
    let old_job = r#"{"id":0,"bot":0,"enabled":true,"request":"Tasks","project":null,"task":null,"last":null,"original":"Tasks","project_name":"","task_name":"","trigger":{"Regular":[127,540]},"output":"Brief","filter":"","draft":false,"start":"2026-06-01","zone":null,"legacy":false,"period":null}"#;
    app.store
        .write(|db| {
            db.execute(
                "INSERT INTO bot_jobs(bot,config,identity,enabled,period) VALUES(0,?1,'old',1,'2026-06-01')",
                [old_job],
            )
            .map_err(|e| e.to_string())
        })
        .expect("old job seeded");
    app.store
        .write(|db| {
            db.execute_batch(&format!(
                "INSERT INTO bot_runs(bot,title,body,at,status) VALUES
                   (0,'Daily review','Old review',1700000500,'saved'),
                   ({a},'Daily review','Alpha review',1700000600,'pending'),
                   ({a},'Due date changes','Alpha watch',1700000700,'dismissed');"
            ))
            .map_err(|e| e.to_string())
        })
        .expect("runs seeded");
    drop(app);

    let seeded = bot_tables(&Connection::open(&path).unwrap());
    assert_eq!(seeded[0].len(), 2, "Vestra and Alpha");
    assert_eq!(seeded[1].len(), 1, "one seeded job");
    assert_eq!(seeded[2].len(), 3, "three seeded runs");

    for _ in 0..2 {
        let app = start();
        let db = app.store.reader().unwrap();
        assert_eq!(bot_tables(db), seeded, "bots/bot_jobs/bot_runs changed");
        assert_eq!(old_data(db), before, "old workspace data changed");
    }
}

#[test]
fn old_chat_stays_with_vestra_and_bot_chats_stay_separate() {
    let _guard = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let dir = fixture_workspace();
    let before = old_data(&Connection::open(vestra_core::database_path(dir.path())).unwrap());
    let mut app = start();
    assert_eq!(app.bot_ui.active, 0);
    assert_eq!(chats(&app), old_vestra_chats());

    let a = add_bot(&mut app, "Alpha");
    let b = add_bot(&mut app, "Beta");
    for bot in [a, b] {
        switch(&mut app, bot);
        assert!(app.chat.chats.is_empty(), "new bot {bot} starts with chat");
    }

    switch(&mut app, a);
    say(&mut app, "Alpha question");
    switch(&mut app, b);
    assert!(chats(&app).is_empty(), "bot B sees bot A chat");
    say(&mut app, "Beta question");
    switch(&mut app, a);
    assert_eq!(chats(&app), [said("Alpha question")]);
    switch(&mut app, 0);
    assert_eq!(chats(&app), old_vestra_chats());
    drop(app);

    // Restart: same ownership and same messages after reopening the workspace.
    let mut app = start();
    assert_eq!(chats(&app), old_vestra_chats());
    switch(&mut app, a);
    assert_eq!(chats(&app), [said("Alpha question")]);
    switch(&mut app, b);
    assert_eq!(chats(&app), [said("Beta question")]);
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
            vec!["native.chats.before-single-timeline".to_owned()],
            vec![format!("native.chats.bot.{a}")],
            vec![format!("native.chats.bot.{b}")],
            vec!["native.chats.single-timeline-map".to_owned()],
        ]
    );
}

#[test]
fn saved_bot_result_appears_once_in_notes_after_restart() {
    let _guard = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let dir = fixture_workspace();
    let old_notes =
        old_data(&Connection::open(vestra_core::database_path(dir.path())).unwrap())[1].clone();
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

fn columns(db: &Connection, table: &str) -> Vec<String> {
    rows(
        db,
        &format!("SELECT name FROM pragma_table_info('{table}')"),
    )
    .into_iter()
    .map(|mut r| r.remove(0))
    .collect()
}

/// #261 adds routines, reminders, skills and bot profile columns outside schema_migrations.
/// A v22 workspace gets them on open, empty and with sane defaults, and reopening changes nothing.
#[test]
fn old_workspace_upgrades_to_the_latest_bot_schema() {
    let _guard = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let dir = fixture_workspace();
    let path = vestra_core::database_path(dir.path());
    let raw = Connection::open(&path).unwrap();
    let before = old_data(&raw);
    for table in ["bot_reminders", "bot_asks", "bot_skills"] {
        assert!(
            rows(
                &raw,
                &format!("SELECT name FROM sqlite_master WHERE name='{table}'")
            )
            .is_empty(),
            "fixture already has {table}"
        );
    }
    drop(raw);

    let new_tables = [
        "bots",
        "bot_jobs",
        "bot_runs",
        "bot_reminders",
        "bot_reminded",
        "bot_asks",
        "bot_ask_days",
        "bot_skills",
        "bot_skill_versions",
        "bot_skill_rejections",
    ];
    let mut snapshots = Vec::new();
    for _ in 0..3 {
        let app = start();
        let db = app.store.reader().unwrap();
        for table in new_tables {
            assert_eq!(
                rows(
                    db,
                    &format!(
                        "SELECT name FROM sqlite_master WHERE type='table' AND name='{table}'"
                    )
                )
                .len(),
                1,
                "missing table {table}"
            );
        }
        for (table, column) in [
            ("bots", "project"),
            ("bots", "archived"),
            ("bots", "model"),
            ("bots", "animal"),
            ("bots", "motion"),
            ("bots", "builtins_off"),
            ("bot_runs", "sources"),
            ("bot_runs", "job"),
            ("bot_runs", "note"),
            ("bot_runs", "mark"),
            ("bot_runs", "extra"),
        ] {
            assert!(
                columns(db, table).iter().any(|c| c == column),
                "missing column {table}.{column}"
            );
        }
        // Defaults: only Vestra, active, no profile chosen yet, nothing scheduled or reminded.
        assert_eq!(
            rows(
                db,
                "SELECT id, name, archived, model, animal, motion, builtins_off FROM bots ORDER BY id"
            ),
            [vec![
                "0".to_owned(),
                "Vestra".to_owned(),
                "0".to_owned(),
                "NULL".to_owned(),
                "NULL".to_owned(),
                "NULL".to_owned(),
                "NULL".to_owned()
            ]]
        );
        // Vestra reminds from the start: one default reminder, on, every day at 09:00, stale after 3 days.
        assert_eq!(
            rows(
                db,
                "SELECT bot, enabled, days, minute, stale, last FROM bot_reminders ORDER BY bot"
            ),
            [vec!["0", "1", "127", "540", "3", "NULL"]
                .into_iter()
                .map(str::to_owned)
                .collect::<Vec<_>>()]
        );
        for table in [
            "bot_jobs",
            "bot_runs",
            "bot_reminded",
            "bot_asks",
            "bot_ask_days",
            "bot_skills",
            "bot_skill_versions",
            "bot_skill_rejections",
        ] {
            assert!(
                rows(db, &format!("SELECT * FROM {table}")).is_empty(),
                "{table} not empty after upgrade"
            );
        }
        assert_eq!(
            rows(db, "SELECT MAX(version) FROM schema_migrations"),
            [vec!["22".to_owned()]]
        );
        assert_eq!(old_data(db), before, "old workspace data changed");
        assert_eq!(chats(&app), old_vestra_chats());
        let mut schema = rows(
            db,
            "SELECT type, name, tbl_name, sql FROM sqlite_master ORDER BY type, name",
        );
        schema.extend(rows(db, "SELECT * FROM schema_migrations ORDER BY version"));
        snapshots.push(schema);
    }
    assert!(
        snapshots.windows(2).all(|w| w[0] == w[1]),
        "schema changed on reopen"
    );
}
