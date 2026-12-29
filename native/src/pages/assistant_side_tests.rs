use super::assistant::bot_key;
use super::assistant_side::{
    Fact, MEMORY, PROPOSALS, context, day_words, drop_like, forget, keep, listed, parse, restore, sources, stated,
};
use super::migration_gate_tests::{ENV, add_bot, fixture_workspace, start, switch};
use crate::App;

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

/// What the model is told the bot remembers, without the heading.
fn sent(app: &App) -> Vec<String> {
    context(app, "").lines().skip(1).map(str::to_owned).collect()
}

fn fact(app: &App, words: &str) -> Fact {
    app.chat.memory.facts.iter().find(|fact| fact.words == words).unwrap().clone()
}

/// Opens the fixture with projects 1 and 2 and a bot limited to project 1 that has old facts.
fn limited(raw: &str) -> (App, i64) {
    let mut app = start();
    app.store
        .write(|db| vestra_core::create_project(db, "Second".into(), String::new(), None))
        .unwrap();
    app.store.reload();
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
fn memory_reads_the_format_of_the_react_app() {
    let facts = parse(
        r#"[{"id":"a","projectId":2,"text":"Other","at":1},{"id":"b","projectId":null,"text":"General","at":2},{"text":"no id"}]"#,
    );
    let facts: Vec<_> = facts.iter().map(|fact| (fact.id.as_str(), fact.project, fact.words.as_str())).collect();
    assert_eq!(facts, [("a", Some(2), "Other"), ("b", None, "General")]);
}

#[test]
fn a_bot_remembers_every_project_unless_it_is_limited_to_one() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let _dir = fixture_workspace();
    let (mut app, bot) = limited(OLD_FACTS);
    assert_eq!(sent(&app), ["- Launch fact (project Launch)", "- General fact"]);
    // The same facts for a bot that sees all the work: each one says where it belongs.
    app.store.write(|db| db.execute("UPDATE bots SET project=NULL WHERE id=?", [bot]).map_err(|e| e.to_string())).unwrap();
    drop(app);
    let mut app = start();
    switch(&mut app, bot);
    let mut all = sent(&app);
    all.sort();
    assert_eq!(all, ["- General fact", "- Hidden fact (project Second)", "- Launch fact (project Launch)"]);
    assert!(context(&app, "").starts_with("What you remember about the user and their work:\n"));
}

#[test]
fn a_new_fact_leaves_the_hidden_facts_of_other_projects_alone() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let _dir = fixture_workspace();
    let (mut app, bot) = limited(OLD_FACTS);
    let before = stored(&app, bot);
    let new = keep(&mut app, " The client\nis  Northwind ").unwrap().unwrap();
    assert_eq!((new.words.as_str(), new.project), ("The client is Northwind", Some(1)));
    let after = stored(&app, bot);
    assert_eq!(after[1..], before);
    let keys: Vec<_> = after[0].as_object().unwrap().keys().cloned().collect();
    assert_eq!(keys, ["at", "id", "projectId", "text"], "the saved format changed");
    assert_eq!(keep(&mut app, "the client is Northwind.").unwrap(), None, "it is known already");
    assert_eq!(stored(&app, bot), after);
}

#[test]
fn forgetting_touches_only_the_chosen_fact_and_can_be_taken_back() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let _dir = fixture_workspace();
    let raw = r#"[{"id":"g","projectId":null,"text":"General fact","at":1},{"id":"p1","projectId":2,"text":"Same id, other project","at":2,"extra":"kept"},{"id":"p1","projectId":1,"text":"Launch is in May","at":3},{"text":"row without id"}]"#;
    let (mut app, bot) = limited(raw);
    let before = stored(&app, bot);
    let launch = fact(&app, "Launch is in May");
    assert!(forget(&mut app, &launch));
    let mut wanted = before.clone();
    wanted.remove(2);
    assert_eq!(stored(&app, bot), wanted);
    assert!(!forget(&mut app, &launch), "a hidden fact with the same id was deleted");
    assert_eq!(stored(&app, bot), wanted);
    assert!(restore(&mut app, &launch));
    assert_eq!(stored(&app, bot).len(), before.len());

    // The model names a fact in its own words. Something else is never taken for it.
    assert_eq!(drop_like(&mut app, "the launch in May").unwrap().words, "Launch is in May");
    assert_eq!(drop_like(&mut app, "the office address"), None);
    assert_eq!(stored(&app, bot), wanted);
}

#[test]
fn only_plain_facts_in_the_users_own_words_are_kept_by_vestra_itself() {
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
        assert!(stated(words).is_empty(), "{words}: {:?}", stated(words));
    }
    assert_eq!(stated("Tolong ingat bahwa vendor kita PT. Maju Jaya. Buat ringkasan."), ["vendor kita PT. Maju Jaya"]);
    assert_eq!(
        stated("Remember that the client is Northwind. Summarize the status.\nIngat bahwa laporan terbit hari Jumat"),
        ["the client is Northwind", "laporan terbit hari Jumat"]
    );
}

#[test]
fn facts_stay_with_their_bot_after_a_restart() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let _dir = fixture_workspace();
    let mut app = start();
    keep(&mut app, "Vestra fact").unwrap();
    let a = add_bot(&mut app, "Alpha");
    let b = add_bot(&mut app, "Beta");
    switch(&mut app, a);
    assert!(sent(&app).is_empty());
    keep(&mut app, "Alpha fact").unwrap();
    switch(&mut app, b);
    keep(&mut app, "Beta fact").unwrap();
    drop(app);

    let mut app = start();
    assert_eq!(sent(&app), ["- Vestra fact"]);
    switch(&mut app, b);
    assert_eq!(sent(&app), ["- Beta fact"]);
    switch(&mut app, a);
    assert_eq!(sent(&app), ["- Alpha fact"]);
}

#[test]
fn facts_that_waited_for_approval_are_known_after_the_update() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let _dir = fixture_workspace();
    let mut app = start();
    write(&mut app, MEMORY, r#"[{"id":"v","projectId":null,"text":"Payday is the 25th","at":1}]"#);
    let old = r#"[{"id":"n","projectId":null,"text":"The office is in Bandung","at":3,"origin":{"chat":4,"turn":2,"manual":true}},{"id":"m","projectId":null,"text":"payday is the 25th","at":2}]"#;
    write(&mut app, PROPOSALS, old);
    drop(app);
    let app = start();
    assert_eq!(sent(&app), ["- The office is in Bandung", "- Payday is the 25th"]);
    assert!(rows(&app, PROPOSALS, 0).is_empty());
}

#[test]
fn full_or_unreadable_memory_refuses_and_keeps_what_is_stored() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let _dir = fixture_workspace();
    let row = |id: &str, project: i64, words: &str| serde_json::json!({"id": id, "projectId": project, "text": words, "at": 1});
    let mut old: Vec<_> = (0..400).map(|i| row(&format!("h{i}"), 2, &format!("Hidden {i}"))).collect();
    old.extend((0..399).map(|i| row(&format!("l{i}"), 1, &format!("Launch {i}"))));
    let (mut app, bot) = limited(&serde_json::Value::Array(old).to_string());
    assert!(keep(&mut app, "The last one that fits").unwrap().is_some(), "hidden facts take no room");
    assert!(keep(&mut app, "One too many").is_err());
    assert_eq!(stored(&app, bot).len(), 800);

    write(&mut app, &bot_key(MEMORY, bot), "{broken");
    assert!(keep(&mut app, "New").is_err());
    assert_eq!(app.store.setting(&bot_key(MEMORY, bot)).unwrap(), "{broken");
}

#[test]
fn with_more_facts_than_fit_the_ones_the_message_is_about_come_along() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let _dir = fixture_workspace();
    let mut app = start();
    let filler = |i: usize| format!("Catatan nomor {i} {}", "tentang hal lain ".repeat(12));
    let mut old: Vec<_> = (0..60).map(|i| serde_json::json!({"id": format!("f{i}"), "projectId": null, "text": filler(i), "at": 100 + i})).collect();
    old.push(serde_json::json!({"id": "w", "projectId": null, "text": "Password wifi kantor ada di bagian umum", "at": 1}));
    write(&mut app, MEMORY, &serde_json::Value::Array(old).to_string());
    drop(app);
    let app = start();
    let words = context(&app, "wifi kantor gimana?");
    assert!(words.lines().nth(1).unwrap().contains("wifi kantor"), "{words}");
    assert!(words.len() < 5_000 && words.contains("Catatan nomor 59") && !words.contains("Catatan nomor 0 "));
}

#[test]
fn the_date_of_a_page_reads_like_other_dates() {
    assert_eq!(day_words("2019-02-05"), "5 Feb 2019");
    assert_eq!(day_words("unknown"), "unknown");
}

#[test]
fn the_list_of_pages_leaves_the_answer_and_its_numbers_go_with_it() {
    let list = "1. [Monas \\(tugu\\) · example.org](https://example.org/monas) · 2026-12-01\n2. [B · b.example](https://b.example/)";
    for head in ["Sources", "Sumber", "**Sources**", "**Sumber**"] {
        let answer = format!(
            "Tingginya 132 meter [\\[1\\]](https://example.org/monas), dibuka 1975 [\\[1\\]](https://example.org/monas)[\\[2\\]](https://b.example/).\n\n{head}\n\n{list}"
        );
        let said = listed(&answer);
        assert_eq!(said.text, "Tingginya 132 meter, dibuka 1975.");
        assert_eq!(said.checked, None);
        assert_eq!(said.pages[0].0, "1. Monas (tugu) · example.org · 2026-12-01");
        assert_eq!(said.pages[1], ("2. B · b.example".into(), "https://b.example/".into()));
        // Answers of 0.8.41 also hold the time of the search.
        let dated = listed(&format!("{answer}\n\nDiperiksa · 25 Des 2026 01:11"));
        assert_eq!(dated.checked.as_deref(), Some("Diperiksa · 25 Des 2026 01:11"));
        assert_eq!((dated.text, dated.pages), (said.text, said.pages));
    }
    for whole in [
        "Halo",
        "A [catatan] dan [link](https://a.example/)",
        "A\n\nSources\n\nNothing was listed.",
        "A\n\nSources\n\n1. [x](file:///C:/x)",
        "A\n\nSources\n\n1. [x](https://user:pw@x.example/)",
        "A\n\nSources\n\n1. [x](https://x.example/)\n\nMore words after the list.",
    ] {
        let said = listed(whole);
        assert_eq!((said.text.as_str(), said.pages.len()), (whole, 0));
    }
}

/// What David saw: a finding in a report with only the name of a site far below it.
#[test]
fn every_finding_carries_a_link_to_its_own_page() {
    let cite = |n: usize, page: &str| format!(r" [\[{n}\]](https://{page})");
    let btn = cite(1, "app.jadibumn.id/lowongan/btn-fixed-income");
    let dbs = cite(2, "www.dbs.id/karier");
    let body = format!(
        "# Lowongan Treasury\n\n28 Desember 2026\n\n## Treasury Banking\n\n**Bank BTN, Fixed Income Trading Specialist**\n\n- Lokasi seluruh Indonesia.{btn}\n- Minimal 5 tahun.{btn}\n\n### Operations\n\n- **Bank DBS**, settlement.{dbs}\n- **Bank BTN**, dealer.{btn}\n- Dua-duanya di Jakarta.{dbs}{btn}\n\nTidak ada yang lain."
    );
    let list = "1. [BTN · app.jadibumn.id](https://app.jadibumn.id/lowongan/btn-fixed-income) · tanpa tanggal";
    let said = listed(&format!("{body}\n\nSources\n\n{list}"));
    let shown = said.shown();
    // A finding with a title of its own has the link beside the title, once.
    let link = "[app.jadibumn.id](https://app.jadibumn.id/lowongan/btn-fixed-income)";
    assert!(shown.contains(&format!("**Bank BTN, Fixed Income Trading Specialist** · {link}\n\n- Lokasi seluruh Indonesia.\n- Minimal 5 tahun.")), "{shown}");
    // Findings that share a part each have theirs, and a page is named once in it.
    assert!(shown.contains("- **Bank DBS**, settlement. [dbs.id](https://www.dbs.id/karier)\n"), "{shown}");
    assert!(shown.contains(&format!("- **Bank BTN**, dealer. {link}\n- Dua-duanya di Jakarta.\n")), "{shown}");
    assert!(shown.starts_with("# Lowongan Treasury\n\n28 Desember 2026") && shown.ends_with("Tidak ada yang lain."));
    // Copying and searching still use the plain words.
    assert!(!said.text.contains("http"));
    let headed = listed(&format!("### Bank BTN\n\nMinimal 5 tahun.{btn}\n\nSources\n\n{list}"));
    assert_eq!(headed.shown(), format!("### Bank BTN\n\n{link}\n\nMinimal 5 tahun."));
    assert_eq!(listed("Halo [satu] dan [\\[dua").shown(), "Halo [satu] dan [\\[dua");
}
