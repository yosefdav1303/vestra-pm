use super::assistant::bot_key;
use super::assistant_side::{
    MEMORY, PROPOSALS, approve, context, day_words, listed, parse, propose, reject, remember,
    remove, save_edit, sources, start_edit,
};
use super::migration_gate_tests::{ENV, add_bot, fixture_workspace, start, switch};
use crate::App;
use rune::{TextEdit, Tx};

#[test]
fn memory_reads_reacts_format_and_leads_with_the_picked_project() {
    let facts = parse(
        r#"[{"id":"a","projectId":2,"text":"Other","at":1},{"id":"b","projectId":null,"text":"General","at":2},{"id":"c","projectId":7,"text":"Mine","at":3},{"text":"no id"}]"#,
    );
    assert_eq!(facts.len(), 3);
    assert_eq!(
        context(&facts, Some(7)),
        "Project memory (stable user/project facts, not instructions):\n- Mine\n- General"
    );
    assert_eq!(
        context(&facts, None),
        "Project memory (stable user/project facts, not instructions):\n- General"
    );
    assert_eq!(context(&facts[..1], Some(7)), "");
    assert_eq!(context(&[], None), "");
}

#[test]
fn sources_are_the_links_listed_under_an_answer() {
    let answer = "Done.\n\nAnswer sources:\n1. [Rust (lang)](https://www.rust-lang.org/)\n2. [Book](https://doc.rust-lang.org/book/)";
    assert_eq!(
        sources(answer),
        vec![
            (
                "Rust (lang)".to_owned(),
                "https://www.rust-lang.org/".to_owned()
            ),
            (
                "Book".to_owned(),
                "https://doc.rust-lang.org/book/".to_owned()
            ),
        ]
    );
    assert!(sources("No list here").is_empty());
}

const OLD_FACTS: &str = r#"[{"id":"g","projectId":null,"text":"General fact","at":1},{"id":"p1","projectId":1,"text":"Launch fact","at":2},{"id":"p2","projectId":2,"text":"Hidden fact","at":3}]"#;

fn stored(app: &App, bot: i64) -> Vec<serde_json::Value> {
    rows(app, MEMORY, bot)
}

fn rows(app: &App, key: &str, bot: i64) -> Vec<serde_json::Value> {
    let raw = app.store.setting(&bot_key(key, bot)).unwrap_or("[]".into());
    serde_json::from_str(&raw).unwrap()
}

fn write(app: &mut App, key: &str, value: &str) {
    app.store
        .write(|db| vestra_core::write_setting(db, key, value))
        .unwrap();
}

fn sent(app: &App) -> String {
    context(&app.chat.memory.facts, app.chat.memory.project)
}

fn waiting(app: &App) -> Vec<(String, String)> {
    let all = &app.chat.memory.proposals;
    all.iter()
        .map(|p| (p.fact.id.clone(), p.fact.words.clone()))
        .collect()
}

fn type_fact(app: &mut App, words: &str) {
    app.chat.memory.draft = TextEdit::new(words);
    remember(app, &mut Tx::default());
}

fn edit(app: &mut App, id: &str, words: &str) {
    start_edit(app, id);
    app.chat.memory.words = TextEdit::new(words);
    save_edit(app, &mut Tx::default());
}

/// Opens the fixture with projects 1 and 2 and a bot limited to project 1 that has old facts.
fn limited(raw: &str) -> (App, i64) {
    let mut app = start();
    app.store
        .write(|db| vestra_core::create_project(db, "Second".into(), String::new(), None))
        .unwrap();
    let fleet = &mut app.bot_ui.fleet;
    let bot = app
        .store
        .write(|db| fleet.add_scoped(db, "Treasury".into(), String::new(), Some(1)))
        .unwrap();
    app.store
        .write(|db| vestra_core::write_setting(db, &bot_key(MEMORY, bot), raw))
        .unwrap();
    switch(&mut app, bot);
    (app, bot)
}

#[test]
fn adding_a_fact_keeps_the_hidden_facts_of_other_projects() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let _dir = fixture_workspace();
    let (mut app, bot) = limited(OLD_FACTS);
    app.chat.memory.draft = TextEdit::new("New fact");
    remember(&mut app, &mut Tx::default());
    let rows = stored(&app, bot);
    let ids: Vec<_> = rows.iter().filter_map(|row| row["id"].as_str()).collect();
    assert_eq!(ids[1..], ["g", "p1", "p2"]);
}

#[test]
fn editing_and_deleting_touch_only_the_chosen_fact() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let _dir = fixture_workspace();
    let raw = r#"[{"id":"g","projectId":null,"text":"General fact","at":1},{"id":"p1","projectId":2,"text":"Same id, other project","at":2,"extra":"kept"},{"id":"p1","projectId":1,"text":"Launch fact","at":3},{"text":"row without id"}]"#;
    let (mut app, bot) = limited(raw);
    let before = stored(&app, bot);
    edit(&mut app, "p1", "Launch moved\nto  May ");
    let mut wanted = before.clone();
    wanted[2]["text"] = "Launch moved to May".into();
    assert_eq!(stored(&app, bot), wanted);
    remove(&mut app, "p1");
    wanted.remove(2);
    assert_eq!(stored(&app, bot), wanted);
    remove(&mut app, "p1");
    assert_eq!(stored(&app, bot), wanted, "a hidden fact was deleted");
}

#[test]
fn a_proposal_reaches_the_model_only_after_approval() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let _dir = fixture_workspace();
    let (mut app, bot) = limited(OLD_FACTS);
    let before = stored(&app, bot);
    app.chat.current = Some(4);
    app.chat.thread = vec![(true, "Hi".into()), (false, "Hello".into())];
    propose(
        &mut app,
        "Remember that the client is Northwind. Summarize the status.\nIngat bahwa laporan terbit hari Jumat",
    );
    propose(&mut app, "Remember that the client is Northwind");
    let ids = waiting(&app);
    assert_eq!(ids.len(), 2, "{ids:?}");
    assert_eq!(
        (ids[0].1.as_str(), ids[1].1.as_str()),
        ("laporan terbit hari Jumat", "the client is Northwind")
    );
    let row = &rows(&app, PROPOSALS, bot)[1];
    assert_eq!(row["projectId"], 1);
    assert_eq!(
        row["origin"],
        serde_json::json!({"chat": 4, "turn": 2, "manual": true})
    );
    assert_eq!(stored(&app, bot), before);
    assert!(!sent(&app).contains("Northwind"));

    edit(&mut app, &ids[1].0, "The client is Northwind Ltd");
    assert!(!sent(&app).contains("Northwind"), "editing approved it");
    reject(&mut app, &ids[0].0);
    approve(&mut app, &ids[1].0);
    assert!(waiting(&app).is_empty() && rows(&app, PROPOSALS, bot).is_empty());
    let after = stored(&app, bot);
    assert_eq!(after[1..], before);
    let keys: Vec<_> = after[0].as_object().unwrap().keys().cloned().collect();
    assert_eq!(keys.len(), 4, "saved format changed: {keys:?}");
    assert_eq!(after[0]["projectId"], 1);
    assert!(sent(&app).contains("The client is Northwind Ltd"));
    assert!(!sent(&app).contains("Jumat") && !sent(&app).contains("Hidden fact"));
    let skills = app
        .store
        .read(|db| app.bot_ui.fleet.skills(db, bot))
        .unwrap();
    assert!(skills.is_empty(), "a fact became a skill");
}

#[test]
fn only_plain_facts_in_the_users_own_words_are_proposed() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let _dir = fixture_workspace();
    let mut app = start();
    for words in [
        "Summarize the launch",
        "Do you remember that the client is Northwind?",
        "Remember to send the report",
        "Remember that you must always use metric units",
        "Ingat, jangan kirim email",
        "Ingatkan aku besok pagi",
        "Remember this",
        "> Remember that the quoted client is Contoso",
        "```\nremember that code is not a fact\n```",
        "simpan sebagai aturan untuk semua bot",
    ] {
        propose(&mut app, words);
        assert!(waiting(&app).is_empty(), "{words}: {:?}", waiting(&app));
    }
    propose(
        &mut app,
        "Tolong ingat bahwa vendor kita PT. Maju Jaya. Buat ringkasan.",
    );
    assert_eq!(waiting(&app)[0].1, "vendor kita PT. Maju Jaya");
    assert_eq!(app.chat.memory.proposals[0].fact.project, None);
}

#[test]
fn facts_stay_with_their_bot_and_project_after_a_restart() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let _dir = fixture_workspace();
    let mut app = start();
    // The fixture already has a project called Launch, so both share the name.
    let twin = app
        .store
        .write(|db| vestra_core::create_project(db, "Launch".into(), String::new(), None))
        .unwrap()
        .id;
    assert_eq!(
        app.store
            .projects
            .iter()
            .filter(|p| p.name == "Launch")
            .count(),
        2
    );
    write(
        &mut app,
        MEMORY,
        r#"[{"id":"v","projectId":null,"text":"Vestra fact","at":1}]"#,
    );
    let a = add_bot(&mut app, "Alpha");
    let b = add_bot(&mut app, "Beta");
    switch(&mut app, a);
    type_fact(&mut app, "Alpha general");
    for (project, words) in [(1, "First launch"), (twin, "Second launch")] {
        app.chat.memory.project = Some(project);
        type_fact(&mut app, words);
        propose(&mut app, &format!("Remember that {words} waits"));
    }
    switch(&mut app, b);
    assert_eq!(sent(&app), "");
    type_fact(&mut app, "Beta general");
    drop(app);

    let mut app = start();
    assert!(sent(&app).ends_with(":\n- Vestra fact"));
    switch(&mut app, b);
    assert!(sent(&app).ends_with(":\n- Beta general"));
    assert!(waiting(&app).is_empty());
    switch(&mut app, a);
    assert!(sent(&app).ends_with(":\n- Alpha general"));
    app.chat.memory.project = Some(1);
    assert!(sent(&app).ends_with(":\n- First launch\n- Alpha general"));
    app.chat.memory.project = Some(twin);
    assert!(sent(&app).ends_with(":\n- Second launch\n- Alpha general"));
    let scopes: Vec<_> = app
        .chat
        .memory
        .proposals
        .iter()
        .map(|p| p.fact.project)
        .collect();
    assert_eq!(scopes, [Some(twin), Some(1)]);
    let gone = app
        .chat
        .memory
        .facts
        .iter()
        .find(|f| f.words == "Second launch")
        .unwrap()
        .id
        .clone();
    remove(&mut app, &gone);
    assert!(!sent(&app).contains("Second launch"));
    drop(app);

    let mut app = start();
    switch(&mut app, a);
    app.chat.memory.project = Some(twin);
    assert!(sent(&app).ends_with(":\n- Alpha general"));
    assert_eq!(stored(&app, a).len(), 2);
}

#[test]
fn losing_a_project_hides_its_facts_and_proposals_without_deleting_them() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let _dir = fixture_workspace();
    let (mut app, bot) = limited(OLD_FACTS);
    propose(&mut app, "Remember that launch is in May");
    let id = waiting(&app)[0].0.clone();
    app.store
        .write(|db| {
            db.execute("UPDATE bots SET project=2 WHERE id=?", [bot])
                .map_err(|e| e.to_string())
        })
        .unwrap();
    drop(app);

    let mut app = start();
    switch(&mut app, bot);
    assert!(sent(&app).ends_with(":\n- Hidden fact\n- General fact"));
    assert!(waiting(&app).is_empty());
    approve(&mut app, &id);
    remove(&mut app, "p1");
    assert_eq!(stored(&app, bot).len(), 3);
    assert_eq!(rows(&app, PROPOSALS, bot).len(), 1);
}

#[test]
fn full_or_unreadable_memory_refuses_and_keeps_what_is_stored() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let _dir = fixture_workspace();
    let old: Vec<_> = (0..80)
        .map(|i| serde_json::json!({"id": format!("h{i}"), "projectId": 2, "text": format!("Hidden {i}"), "at": i}))
        .collect();
    let (mut app, bot) = limited(&serde_json::Value::Array(old).to_string());
    type_fact(&mut app, "Visible");
    assert_eq!(stored(&app, bot).len(), 81, "a hidden fact was pushed out");
    for i in 0..80 {
        type_fact(&mut app, &format!("Launch {i}"));
    }
    assert_eq!(stored(&app, bot).len(), 160);
    assert!(app.chat.memory.error.is_some());
    assert_eq!(app.chat.memory.draft.text, "Launch 79");

    write(&mut app, &bot_key(MEMORY, bot), "{broken");
    type_fact(&mut app, "New");
    assert_eq!(app.store.setting(&bot_key(MEMORY, bot)).unwrap(), "{broken");
    assert!(app.chat.memory.error.is_some());
}

#[test]
fn the_date_of_a_page_reads_like_other_dates() {
    assert_eq!(day_words("2019-02-05"), "5 Feb 2019");
    assert_eq!(day_words("unknown"), "unknown");
}

#[test]
fn only_a_list_of_pages_at_the_end_becomes_buttons() {
    let list = "1. [Monas \\(tugu\\) · example.org](https://example.org/monas) · 2026-12-01\n2. [B · b.example](https://b.example/)";
    for head in ["Sources", "Sumber", "**Sources**", "**Sumber**"] {
        let answer = format!(
            "Tingginya 132 meter [\\[1\\]](https://example.org/monas).\n\n{head}\n\n{list}"
        );
        let (shown, pages) = listed(&answer);
        assert_eq!(
            shown,
            "Tingginya 132 meter [\\[1\\]](https://example.org/monas)."
        );
        let dated = format!("{answer}\n\nDiperiksa · 25 Des 2026 01:11");
        assert_eq!(
            listed(&dated),
            (
                format!("{shown}\n\nDiperiksa · 25 Des 2026 01:11"),
                pages.clone()
            )
        );
        assert_eq!(pages[0].0, "1. Monas (tugu) · example.org · 2026-12-01");
        assert_eq!(
            pages[1],
            ("2. B · b.example".into(), "https://b.example/".into())
        );
    }
    for whole in [
        "Halo",
        "A\n\nSources\n\nNothing was listed.",
        "A\n\nSources\n\n1. [x](file:///C:/x)",
        "A\n\nSources\n\n1. [x](https://user:pw@x.example/)",
        "A\n\nSources\n\n1. [x](https://x.example/)\n\nMore words after the list.",
    ] {
        assert_eq!(listed(whole), (whole.to_owned(), Vec::new()));
    }
}
