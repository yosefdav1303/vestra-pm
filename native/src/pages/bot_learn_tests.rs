//! Sends real requests to a receiver on this computer, so routes, context and skills are
//! judged by what left the app instead of by an answer that happens to be right.

use super::*;
use crate::bots::ModelRef;
use crate::pages::assistant_attach::Doc;
use crate::pages::migration_gate_tests::{ENV, add_bot, fixture_workspace, start as open, switch};
use crate::pages::{assistant, load_chats, settings_ai};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

const FIRST: &str = "Rekonsiliasi kedua berkas ini";
const CORRECTION: &str = "Untuk rekonsiliasi, pakai nomor referensi dulu. Hanya kalau referensi bank kosong, gunakan tanggal dan nominal. Kalau kandidatnya lebih dari satu, minta aku periksa.";
const RULE: &str = "Cocokkan nomor referensi lebih dulu";

pub(in crate::pages) struct Call {
    body: serde_json::Value,
    pub(in crate::pages) reply: Sender<String>,
}

impl Call {
    fn model(&self) -> &str {
        self.body["model"].as_str().unwrap()
    }
    pub(in crate::pages) fn system(&self) -> &str {
        self.body["messages"][0]["content"].as_str().unwrap()
    }
    pub(in crate::pages) fn all(&self) -> String {
        self.body.to_string()
    }
}

/// Hands each request to the test and answers only when the test says so.
pub(in crate::pages) fn receiver() -> (String, Receiver<Call>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let (calls, inbox) = channel();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let calls = calls.clone();
            std::thread::spawn(move || {
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let (mut size, mut line) = (0, String::new());
                while reader.read_line(&mut line).unwrap() > 2 {
                    let lower = line.to_lowercase();
                    if let Some(value) = lower.strip_prefix("content-length:") {
                        size = value.trim().parse().unwrap();
                    }
                    line.clear();
                }
                let mut body = vec![0; size];
                reader.read_exact(&mut body).unwrap();
                let (reply, words) = channel::<String>();
                let body = serde_json::from_slice(&body).unwrap();
                if calls.send(Call { body, reply }).is_err() {
                    return;
                }
                let Ok(words) = words.recv() else { return };
                let data = serde_json::json!({"choices":[{"message":{"content":words}}]}).to_string();
                let mut stream = stream;
                write!(stream, "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{data}", data.len()).ok();
            });
        }
    });
    (base, inbox)
}

fn write(app: &mut App, key: &str, value: &str) {
    app.store
        .write(|db| vestra_core::write_setting(db, key, value))
        .unwrap();
}

/// Opens a workspace whose shared provider was set up before bots had models of their own.
pub(in crate::pages) fn open_with(dir: &tempfile::TempDir, base: &str, model: &str) -> App {
    let db = rusqlite::Connection::open(vestra_core::database_path(dir.path())).unwrap();
    for (key, value) in [
        ("provider.kind", "ollama"),
        ("provider.name", "QA"),
        ("provider.url", base),
        ("provider.model", model),
    ] {
        vestra_core::write_setting(&db, key, value).unwrap();
    }
    std::mem::drop(db);
    open()
}

fn give(app: &mut App, bot: i64, base: &str, model: &str) {
    let to = ModelRef {
        provider: "custom".into(),
        via: "custom".into(),
        model: model.into(),
        base: Some(base.into()),
    };
    crate::pages::bot_view::change(app, |fleet, db| fleet.set_model(db, bot, Some(&to))).unwrap();
}

pub(in crate::pages) fn submit(app: &mut App, words: &str) {
    app.chat.prompt = TextEdit::new(words);
    assistant::ask(app, false);
}

pub(in crate::pages) fn next(inbox: &Receiver<Call>) -> Call {
    inbox.recv_timeout(Duration::from_secs(20)).expect("a request")
}

pub(in crate::pages) fn nothing(inbox: &Receiver<Call>) {
    assert!(inbox.recv_timeout(Duration::from_millis(400)).is_err());
}

pub(in crate::pages) fn settle(app: &mut App, mut done: impl FnMut(&App) -> bool) {
    let until = Instant::now() + Duration::from_secs(20);
    while !done(app) {
        assert!(Instant::now() < until, "no answer landed: {:?}", app.chat.error);
        assistant::poll_chat(app, &mut rune::Tx::default());
        std::thread::sleep(Duration::from_millis(10));
    }
}

pub(in crate::pages) fn answer(app: &mut App, call: &Call, words: &str) {
    call.reply.send(words.into()).unwrap();
    settle(app, |app| !app.chat.busy());
    assert_eq!(app.chat.error, None);
}

fn csv(name: &str, rows: &str) -> Doc {
    Doc {
        name: name.into(),
        text: format!("id,reference,date,amount\n{rows}"),
        image: None,
        source: None,
    }
}

fn set_a() -> Vec<Doc> {
    vec![
        csv("bank-a.csv", "A1,R11,2026-12-01,100\nA2,,2026-12-02,200"),
        csv("book-a.csv", "X1,R11,2026-12-01,100\nX2,R12,2026-12-02,200"),
    ]
}

fn set_b() -> Vec<Doc> {
    vec![
        csv("bank-b.csv", "B1,R31,2026-12-11,310\nB2,,2026-12-12,450\nB3,,2026-12-13,600\nB4,R99,2026-12-14,720"),
        csv("book-b.csv", "Y1,R31,2026-12-11,310\nY2,R32,2026-12-12,450\nY3,R33,2026-12-13,600\nY4,R34,2026-12-13,600\nY5,R35,2026-12-14,720"),
    ]
}

fn block(step: &str) -> String {
    let body = serde_json::json!({
        "name": "Rekonsiliasi transaksi", "purpose": "Cara mencocokkan bank dan buku",
        "triggers": ["rekonsiliasi dua berkas"], "steps": [step],
        "limits": ["Tanggal dan nominal hanya saat referensi kosong"],
        "stops": ["Ada lebih dari satu kandidat"],
    });
    format!("```vestra-skill\n{body}\n```")
}

#[test]
fn each_bot_asks_its_own_model_and_answers_return_to_their_owner() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let dir = fixture_workspace();
    let (base, inbox) = receiver();
    let mut app = open_with(&dir, &base, "one");
    let other = add_bot(&mut app, "Projects Manager");
    assert!(app.bot_ui.fleet.bots[1].model.is_none());

    // A bot without a choice of its own follows the default from Settings.
    switch(&mut app, other);
    submit(&mut app, "Tell me about birds");
    let call = next(&inbox);
    assert_eq!(call.model(), "one");
    answer(&mut app, &call, "About birds");
    super::super::assistant_view::new_chat(&mut app);

    give(&mut app, other, &base, "two");
    switch(&mut app, 0);
    submit(&mut app, "Tell me about cats");
    let first = next(&inbox);
    switch(&mut app, other);
    submit(&mut app, "Tell me about dogs");
    let second = next(&inbox);
    assert_eq!((first.model(), second.model()), ("one", "two"));
    assert!(second.system().contains("Projects Manager"));
    assert!(!second.all().contains("cats"));
    first.reply.send("About cats".into()).unwrap();
    settle(&mut app, |app| !app.bot_ui.parked[&0].busy());
    assert!(!app.chat.thread.iter().any(|(_, w)| w.contains("cats")));
    answer(&mut app, &second, "About dogs");
    switch(&mut app, 0);
    assert_eq!(app.chat.thread.last().unwrap().1, "About cats");

    // Choosing for a bot leaves the choice Settings and Notch use, and survives a restart.
    let shared = crate::pages::ai::shared(&app).unwrap();
    assert_eq!(shared.model, "one");
    let mut app = open();
    settings_ai::read_choice(&mut app);
    switch(&mut app, other);
    submit(&mut app, "Tell me about fish");
    let call = next(&inbox);
    assert_eq!(call.model(), "two");
    answer(&mut app, &call, "About fish");

    // Another address under the same provider never receives this bot's work.
    let (moved, elsewhere) = receiver();
    write(&mut app, "provider.url", &moved);
    submit(&mut app, "Tell me about owls");
    assert!(app.chat.error.is_some());
    assert_eq!(app.chat.prompt.text, "Tell me about owls");
    nothing(&inbox);
    nothing(&elsewhere);
}

#[test]
fn a_correction_becomes_a_skill_for_that_bot_only_after_approval() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let dir = fixture_workspace();
    let (base, inbox) = receiver();
    let mut app = open_with(&dir, &base, "one");
    let treasury = add_bot(&mut app, "Treasury");
    let manager = add_bot(&mut app, "Projects Manager");
    give(&mut app, treasury, &base, "one");
    give(&mut app, manager, &base, "one");

    switch(&mut app, treasury);
    app.chat.docs = set_a();
    submit(&mut app, FIRST);
    let call = next(&inbox);
    assert!(call.all().contains("A1,R11") && call.all().contains("X2,R12"));
    assert!(!call.system().contains("vestra-skill"));
    answer(&mut app, &call, "A1 → X1. A2 belum terpecahkan.");

    app.chat.docs = set_a();
    submit(&mut app, CORRECTION);
    let call = next(&inbox);
    assert!(call.system().contains("vestra-skill"));
    answer(&mut app, &call, &format!("A1 → X1, A2 → X2\n\n{}", block(RULE)));
    nothing(&inbox);
    assert_eq!(app.chat.thread.last().unwrap().1, "A1 → X1, A2 → X2");
    let Some(Mark::Drafted { skill, version, .. }) = app.chat.learn.marks.last().cloned() else {
        panic!("no proposal");
    };

    // Not approved yet, so a new chat works without it.
    let ask_b = |app: &mut App| {
        super::super::assistant_view::new_chat(app);
        app.chat.docs = set_b();
        submit(app, FIRST);
        next(&inbox)
    };
    let call = ask_b(&mut app);
    assert!(!call.all().contains(RULE));
    answer(&mut app, &call, "Selesai");

    for _ in 0..2 {
        crate::pages::bot_view::change(&mut app, |fleet, db| {
            fleet.approve_skill(db, treasury, skill, version)
        })
        .unwrap();
    }
    let mut app = open();
    switch(&mut app, treasury);
    give(&mut app, treasury, &base, "another");
    let call = ask_b(&mut app);
    assert_eq!(call.model(), "another");
    assert!(call.system().contains(RULE) && call.system().contains("lebih dari satu kandidat"));
    assert!(!call.all().contains("A1,R11") && !call.all().contains("bank-a.csv"));
    answer(&mut app, &call, "B1 → Y1");
    assert!(matches!(
        app.chat.learn.marks.as_slice(),
        [Mark::Used { version: v, .. }] if *v == version
    ));

    // The record of what was used is kept with the chat.
    load_chats(&mut app);
    assert!(app.chat.chats[0].marks.iter().any(|m| matches!(m, Mark::Used { .. })));

    switch(&mut app, manager);
    let call = ask_b(&mut app);
    assert!(!call.all().contains(RULE));
    answer(&mut app, &call, "Selesai");
    assert!(app.chat.learn.marks.is_empty());

    switch(&mut app, treasury);
    // An unclear action asks first and keeps the files.
    super::super::assistant_view::new_chat(&mut app);
    app.chat.docs = set_b();
    submit(&mut app, "Cocokkan kedua berkas ini");
    nothing(&inbox);
    assert!(app.chat.learn.pick.is_some());
    assert_eq!(app.chat.docs.len(), 2);
    choose(&mut app, Some(skill));
    let call = next(&inbox);
    assert!(call.system().contains(RULE) && call.all().contains("B4,R99"));
    answer(&mut app, &call, "Selesai");

    crate::pages::bot_view::change(&mut app, |fleet, db| {
        fleet.pause_skill(db, treasury, skill, true)
    })
    .unwrap();
    let call = ask_b(&mut app);
    assert!(!call.all().contains(RULE));
    answer(&mut app, &call, "Selesai");
}

#[test]
fn a_broken_or_unsafe_proposal_keeps_the_answer() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let dir = fixture_workspace();
    let (base, inbox) = receiver();
    let mut app = open_with(&dir, &base, "one");
    for bad in [
        "```vestra-skill\n{\"name\":".to_owned(),
        format!("{}\n{}", block(RULE), block("Tandai kandidat ganda")),
        block("Cocokkan R11 dengan X1"),
        block("Baca bank-a.csv dulu"),
    ] {
        super::super::assistant_view::new_chat(&mut app);
        app.chat.thread = vec![(true, FIRST.into()), (false, "A1 → X1".into())];
        app.chat.docs = set_a();
        submit(&mut app, CORRECTION);
        let call = next(&inbox);
        answer(&mut app, &call, &format!("A2 → X2\n{bad}"));
        assert_eq!(app.chat.thread.last().unwrap().1, "A2 → X2", "{bad}");
        assert!(app.chat.learn.marks.is_empty(), "{bad}");
    }
    let skills = app.store.read(|db| app.bot_ui.fleet.skills(db, 0)).unwrap();
    assert!(skills.is_empty());

    // A bare complaint is answered with a question and no request.
    submit(&mut app, "Hasilnya salah");
    nothing(&inbox);
    assert!(!app.chat.thread.last().unwrap().0);
}

#[test]
fn a_stopped_request_adds_nothing_when_its_reply_arrives() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let dir = fixture_workspace();
    let (base, inbox) = receiver();
    let mut app = open_with(&dir, &base, "one");
    app.chat.thread = vec![(true, FIRST.into()), (false, "A1 → X1".into())];
    submit(&mut app, CORRECTION);
    let call = next(&inbox);
    assistant::stop(&mut app);
    let turns = app.chat.thread.len();
    // The user is told that Stop cannot take the request back from the provider.
    let cost = t("The provider may still finish this request and count its usage.");
    assert!(app.chat.thread.last().unwrap().1.ends_with(cost));
    call.reply.send(format!("Late\n{}", block(RULE))).unwrap();
    for _ in 0..30 {
        assistant::poll_chat(&mut app, &mut rune::Tx::default());
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(app.chat.thread.len(), turns);
    assert!(app.chat.learn.marks.is_empty());
    let skills = app.store.read(|db| app.bot_ui.fleet.skills(db, 0)).unwrap();
    assert!(skills.is_empty());
}

fn saved_rule(app: &mut App) -> i64 {
    let raw = block(RULE);
    let body = raw.trim_start_matches("```vestra-skill").trim_end_matches("```");
    let body: Procedure = serde_json::from_str(body).unwrap();
    let origin = Origin {
        chat: None,
        turn: None,
        manual: true,
    };
    crate::pages::bot_view::change(app, |fleet, db| {
        let Proposed::Waiting { skill, version } = fleet.propose_skill(db, 0, None, body, origin)?
        else {
            panic!("not proposed");
        };
        fleet.approve_skill(db, 0, skill, version)?;
        Ok(skill)
    })
    .unwrap()
}

#[test]
fn a_failed_request_sent_again_takes_the_skill_the_user_picks() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let dir = fixture_workspace();
    let (base, inbox) = receiver();
    let mut app = open_with(&dir, &base, "one");
    app.chat.docs = set_b();
    // No local handler takes this one, and with the skill saved it is unclear if it fits.
    submit(&mut app, "Tinjau kedua berkas ini");
    std::mem::drop(next(&inbox));
    settle(&mut app, |app| !app.chat.busy());
    assert!(app.chat.can_retry(), "{:?}", app.chat.thread);

    let skill = saved_rule(&mut app);
    app.chat.prompt = TextEdit::new("A newer draft");
    assistant::retry(&mut app);
    nothing(&inbox);
    assert!(app.chat.learn.pick.is_some());
    choose(&mut app, Some(skill));
    let call = next(&inbox);
    assert!(call.system().contains(RULE) && call.all().contains("B4,R99"));
    assert_eq!(app.chat.prompt.text, "A newer draft");
    answer(&mut app, &call, "Selesai");

    // A pick with nothing to send does not reach the next request.
    app.chat.prompt = TextEdit::new("");
    choose(&mut app, Some(skill));
    submit(&mut app, "Tell me about birds");
    let call = next(&inbox);
    assert!(!call.system().contains(RULE));
    answer(&mut app, &call, "Birds");
}

#[test]
fn a_proposal_with_figures_from_an_earlier_file_is_dropped() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let dir = fixture_workspace();
    let (base, inbox) = receiver();
    let mut app = open_with(&dir, &base, "one");
    for (step, kept) in [
        ("Mulai dari R11 lalu baris lain", false),
        ("Baca bank-a.csv lebih dulu", false),
        (RULE, true),
    ] {
        super::super::assistant_view::new_chat(&mut app);
        app.chat.docs = set_a();
        submit(&mut app, FIRST);
        let call = next(&inbox);
        answer(&mut app, &call, "Sudah cocok.");
        submit(&mut app, "Tell me about birds");
        let call = next(&inbox);
        answer(&mut app, &call, "Birds");
        submit(&mut app, CORRECTION);
        let call = next(&inbox);
        answer(&mut app, &call, &format!("Baik\n{}", block(step)));
        let drafted = app.chat.learn.marks.iter().any(|m| matches!(m, Mark::Drafted { .. }));
        assert_eq!(drafted, kept, "{step}");
    }
}

#[test]
fn bots_follow_the_default_from_settings_until_they_get_their_own() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let dir = fixture_workspace();
    let (base, inbox) = receiver();
    let mut app = open_with(&dir, &base, "one");
    let other = add_bot(&mut app, "Other");
    assert!(app.bot_ui.fleet.bots.iter().all(|bot| bot.model.is_none()), "nothing is copied");
    let asked = |app: &mut App| {
        submit(app, "Tell me about birds");
        let call = next(&inbox);
        answer(app, &call, "Birds");
        call.model().to_owned()
    };
    assert_eq!(asked(&mut app), "one");
    write(&mut app, "provider.model", "two");
    switch(&mut app, other);
    assert_eq!(asked(&mut app), "two");
    give(&mut app, other, &base, "three");
    assert_eq!(asked(&mut app), "three");
    switch(&mut app, 0);
    assert_eq!(asked(&mut app), "two");

    // Picking the first entry of the list gives the choice back to Settings.
    switch(&mut app, other);
    let (picks, current) = super::super::assistant_view::model_picks(&app);
    assert_ne!(current, picks[0].0);
    super::super::assistant_view::pick_model(&mut app, &picks[0].0);
    assert_eq!(asked(&mut app), "two");
    assert_eq!(super::super::assistant_view::model_picks(&app).1, picks[0].0);
}

#[test]
fn the_chat_names_the_ai_in_front_of_its_model() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let _dir = fixture_workspace();
    let app = open();
    let words = |provider: &str, via: &str, model: &str| {
        let to = crate::bots::ModelRef {
            provider: provider.into(),
            via: via.into(),
            model: model.into(),
            base: None,
        };
        super::super::assistant_view::maker_and_model(&app, &to)
    };
    assert_eq!(words("claude", "subscription", "Opus 5.6"), "Claude · Opus 5.6");
    assert_eq!(words("claude", "subscription", ""), "Claude", "no model picked yet");
    assert_eq!(words("claude", "subscription", "Default (recommended)"), "Claude");
    assert_eq!(words("chatgpt", "key", "gpt-a"), "ChatGPT · gpt-a");
    assert_eq!(words("custom", "custom", "llama"), "llama");
}

#[test]
fn without_a_connection_the_chat_leads_to_settings() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let _dir = fixture_workspace();
    let mut app = open();
    assert!(super::super::assistant_view::model_picks(&app).0.is_empty());
    submit(&mut app, "Tulis puisi tentang hujan");
    let said = t("No AI is connected yet, so only your workspace was searched. Connect Claude, ChatGPT or an API in Settings for other questions.");
    assert_eq!(app.chat.said.as_deref(), Some(said));
    assert!(app.chat.connect);
    submit(&mut app, "Tugas apa yang terlambat?");
    assert!(!app.chat.connect, "a local answer needs no connection");

    // A provider that was only half filled in is no default yet.
    for (key, value) in [("provider.kind", "openai"), ("provider.model", "one")] {
        write(&mut app, key, value);
    }
    crate::pages::load_ai(&mut app);
    assert!(crate::pages::bot_model::of(&app, 0).is_none());
}

#[test]
fn files_without_an_ai_say_what_a_connection_adds() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let _dir = fixture_workspace();
    let mut app = open();
    app.chat.docs = vec![Doc {
        name: "bank.csv".into(),
        text: "id,ref\nA1,R11".into(),
        image: None,
        source: None,
    }];
    submit(&mut app, "Rekonsiliasi berkas ini");
    assert_eq!(app.chat.said.as_deref(), Some(t(assistant::NO_AI_FILES)));
    assert!(app.chat.connect);
    let (_, said) = app.chat.thread.last().unwrap();
    assert!(said.contains("rekonsiliasi") && !said.contains(t("Not found")), "{said}");
}

#[test]
fn a_model_that_cannot_answer_is_named_and_nothing_else_is_asked() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let dir = fixture_workspace();
    let (base, inbox) = receiver();
    let mut app = open_with(&dir, &base, "one");
    give(&mut app, 0, "http://127.0.0.1:9", "gone");
    submit(&mut app, "Tell me about birds");
    let error = app.chat.error.clone().expect("a reason");
    assert!(error.contains("gone") && app.chat.connect, "{error}");
    nothing(&inbox);
}

#[test]
fn an_open_conversation_has_no_moving_face_until_the_bot_works() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let dir = fixture_workspace();
    let (base, inbox) = receiver();
    let mut app = open_with(&dir, &base, "one");
    app.page = crate::Page::Assistant;
    app.island.reduced_motion.set(false);
    let moving = |app: &App| crate::pages::mascot::moving(app).is_some();
    submit(&mut app, "Tell me about birds");
    assert!(moving(&app));
    let call = next(&inbox);
    answer(&mut app, &call, "Birds");
    assert!(!moving(&app));
    crate::pages::bot_view::profile(&mut app);
    assert!(moving(&app));
}

fn workbook(dir: &std::path::Path) -> crate::pages::assistant_attach::DocRef {
    let path = dir.join("stock.xlsx");
    let mut book = umya_spreadsheet::new_file();
    let sheet = book.active_sheet_mut();
    sheet.set_name("Data");
    sheet.cell_mut("A1").set_value_string("Item");
    umya_spreadsheet::writer::xlsx::write(&book, &path).unwrap();
    crate::pages::assistant_attach::DocRef {
        name: "stock.xlsx".into(),
        path,
    }
}

#[test]
fn a_stopped_excel_edit_writes_no_copy() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let dir = fixture_workspace();
    let work = tempfile::tempdir().unwrap();
    let (base, inbox) = receiver();
    let mut app = open_with(&dir, &base, "one");
    let plan = r#"{"summary":"Done","operations":[{"type":"set_cell","sheet":"Data","cell":"A2","value":"Box"}]}"#;
    let count = || std::fs::read_dir(work.path()).unwrap().count();
    for (stopped, files) in [(true, 1), (false, 2)] {
        app.chat.attachments = vec![workbook(work.path())];
        submit(&mut app, "tambahkan Box di excelnya");
        let call = next(&inbox);
        if stopped {
            assistant::stop(&mut app);
        }
        call.reply.send(plan.into()).unwrap();
        if stopped {
            std::thread::sleep(Duration::from_millis(1500));
            assistant::poll_chat(&mut app, &mut rune::Tx::default());
        } else {
            settle(&mut app, |app| !app.chat.busy());
        }
        assert_eq!(count(), files, "stopped: {stopped}, {:?}", app.chat.error);
    }
}

#[test]
fn a_first_open_job_waits_for_the_main_window() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let _dir = fixture_workspace();
    let mut app = open();
    let job = crate::bots::parse(
        "Tiap pagi siapin prioritas gue.",
        0,
        &app.store.projects,
        &app.store.tasks,
        None,
    )
    .unwrap()
    .unwrap();
    crate::pages::bot_view::change(&mut app, |fleet, db| {
        let id = fleet.save_job(db, &job)?;
        db.execute(
            "UPDATE bot_jobs SET period=NULL,config=json_set(config,'$.start','2026-01-01') WHERE id=?",
            [id],
        )
        .map_err(|e| e.to_string())
    })
    .unwrap();
    let runs = |app: &App| {
        app.store
            .read(|db| {
                db.query_row("SELECT COUNT(*) FROM bot_runs WHERE job IS NOT NULL", [], |r| {
                    r.get::<_, i64>(0)
                })
                .map_err(|e| e.to_string())
            })
            .unwrap()
    };
    let before = runs(&app);
    app.bot_ui = Default::default();
    crate::tick_bots_in_tray(&mut app, &mut rune::Tx::default());
    assert!(!app.bot_ui.fleet.bots.is_empty());
    assert_eq!(runs(&app), before, "ran without the main window");
    app.bot_ui = Default::default();
    crate::pages::bot_view::load(&mut app);
    crate::pages::bot_view::poll(&mut app, &mut rune::Tx::default());
    assert_eq!(runs(&app), before + 1);
}

#[test]
fn a_skill_leaves_a_plain_comparison_on_this_device() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let dir = fixture_workspace();
    let (base, inbox) = receiver();
    let mut app = open_with(&dir, &base, "one");
    let skill = saved_rule(&mut app);
    for picked in [None, Some(skill)] {
        super::super::assistant_view::new_chat(&mut app);
        app.chat.docs = set_b();
        submit(&mut app, "Bandingkan kedua berkas ini");
        nothing(&inbox);
        assert!(app.chat.learn.pick.is_some(), "the skill is offered first");
        choose(&mut app, picked);
        if picked.is_some() {
            let call = next(&inbox);
            assert!(call.system().contains(RULE));
            answer(&mut app, &call, "Selesai");
        } else {
            nothing(&inbox);
            assert!(!app.chat.busy() && !app.chat.thread.is_empty());
        }
    }
    // A request the skill clearly fits is not taken by the local comparison.
    super::super::assistant_view::new_chat(&mut app);
    app.chat.docs = set_b();
    submit(&mut app, FIRST);
    let call = next(&inbox);
    assert!(call.system().contains(RULE));
    answer(&mut app, &call, "Selesai");
}

#[test]
fn a_limited_bot_has_no_skill_outside_its_project() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let _dir = fixture_workspace();
    let mut app = open();
    saved_rule(&mut app);
    app.store
        .write(|db| {
            db.execute("UPDATE bots SET project=1 WHERE id=0", [])
                .map_err(|e| e.to_string())
        })
        .unwrap();
    let count = |project| {
        app.store
            .read(|db| app.bot_ui.fleet.usable_skills(db, 0, project))
            .unwrap()
            .len()
    };
    assert_eq!([count(Some(1)), count(None), count(Some(2))], [1, 0, 0]);
}

#[test]
fn a_picked_project_decides_which_notes_leave_and_survives_a_restart() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let dir = fixture_workspace();
    let (base, inbox) = receiver();
    let db = rusqlite::Connection::open(vestra_core::database_path(dir.path())).unwrap();
    db.execute_batch("INSERT INTO projects(id,name,created_at,updated_at) VALUES(841,'Toko',1,1),(842,'Toko',1,1);
        INSERT INTO notes(title,body,updated_at,project_id) VALUES('Saldo zebra','NOTE_GENERAL',1,NULL),('Saldo zebra','NOTE_P1',1,841),('Saldo zebra','NOTE_P2',1,842);").unwrap();
    std::mem::drop(db);
    let mut app = open_with(&dir, &base, "one");
    let sent = |app: &mut App| {
        super::super::assistant_view::new_chat(app);
        submit(app, "Jelaskan saldo zebra");
        let call = next(&inbox);
        answer(app, &call, "ok");
        let all = call.all();
        ["NOTE_GENERAL", "NOTE_P1", "NOTE_P2"].map(|tag| all.contains(tag))
    };
    assert_eq!(sent(&mut app), [true, false, false]);
    write(&mut app, "assistant.memory_project", "841");
    std::mem::drop(app);
    let mut app = open();
    assert_eq!(sent(&mut app), [true, true, false]);
    // A project that no longer exists is not kept as the choice.
    write(&mut app, "assistant.memory_project", "999");
    std::mem::drop(app);
    let mut app = open();
    assert_eq!(crate::pages::assistant_side::project(&app), None);
    app.store
        .write(|db| {
            db.execute("UPDATE bots SET project=842 WHERE id=0", [])
                .map_err(|e| e.to_string())
        })
        .unwrap();
    std::mem::drop(app);
    assert_eq!(sent(&mut open()), [false, false, true]);
}

#[test]
fn a_draft_is_asked_for_without_reading_the_workspace() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let dir = fixture_workspace();
    let (base, inbox) = receiver();
    let mut app = open_with(&dir, &base, "one");
    submit(&mut app, "Ringkas rapat ini jadi keputusan dan tugas");
    let call = next(&inbox);
    answer(&mut app, &call, "Keputusan: lanjut.");
    app.chat.prompt = TextEdit::new("A newer draft");
    ask_for_draft(&mut app);
    let call = next(&inbox);
    assert!(call.system().contains("vestra-skill"));
    assert!(app.chat.used.is_empty());
    answer(&mut app, &call, &format!("Merapikan data.\n{}", block(RULE)));
    assert_eq!(app.chat.prompt.text, "A newer draft");
    let drafted = |mark: &Mark| matches!(mark, Mark::Drafted { .. });
    assert!(app.chat.learn.marks.iter().any(drafted), "{:?}", app.chat.said);
    // Nothing is in force before the user approves it.
    let usable = app
        .store
        .read(|db| app.bot_ui.fleet.usable_skills(db, 0, None))
        .unwrap();
    assert!(usable.is_empty());
}

#[test]
fn a_built_in_that_is_off_does_nothing_and_says_so() {
    use crate::bots::Builtin;
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let dir = fixture_workspace();
    let (base, inbox) = receiver();
    let mut app = open_with(&dir, &base, "one");
    let set = |app: &mut App, off: &[Builtin]| {
        crate::pages::bot_view::change(app, |fleet, db| fleet.set_builtins(db, 0, off)).unwrap()
    };
    for (what, words) in [
        (Builtin::Reports, "Buat laporan mingguan"),
        (Builtin::Reports, "Follow-ups:\n- Send the invoice"),
        (Builtin::Schedules, "Cek tugas terlambat setiap Senin pukul 08.45"),
        (Builtin::Calendar, "Cari waktu untuk tugas ini besok"),
        (Builtin::Workspace, "Cari di catatan saya tentang anggaran"),
        (Builtin::Web, "Cari di web harga kopi"),
    ] {
        super::super::assistant_view::new_chat(&mut app);
        set(&mut app, &[what]);
        submit(&mut app, words);
        nothing(&inbox);
        let said = &app.chat.thread.last().expect(words).1;
        assert_eq!(*said, crate::pages::bot_requests::off_words(what), "{words}");
        assert!(!app.chat.busy() && app.chat.drafts.is_empty() && app.chat.slots.is_empty());
    }
    // The choice survives a restart, and nothing of the workspace leaves with a question.
    set(&mut app, &[Builtin::Workspace]);
    std::mem::drop(app);
    let mut app = open();
    app.store
        .write(|db| {
            db.execute("INSERT INTO notes(title,body,updated_at) VALUES('Saldo zebra','NOTE_GENERAL',1)", [])
                .map_err(|e| e.to_string())
        })
        .unwrap();
    app.store.reload();
    submit(&mut app, "Jelaskan saldo zebra");
    let call = next(&inbox);
    assert!(!call.all().contains("NOTE_GENERAL"));
    answer(&mut app, &call, "ok");
    // Turned on again it works as before.
    set(&mut app, &[]);
    super::super::assistant_view::new_chat(&mut app);
    submit(&mut app, "Jelaskan saldo zebra");
    let call = next(&inbox);
    assert!(call.all().contains("NOTE_GENERAL"));
    answer(&mut app, &call, "ok");
}

#[test]
fn a_fixed_format_is_not_held_back_by_a_skill_question() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let dir = fixture_workspace();
    let (base, inbox) = receiver();
    let mut app = open_with(&dir, &base, "one");
    for name in ["Ringkasan satu", "Ringkasan dua"] {
        let raw = serde_json::json!({"name": name, "purpose": "", "triggers": ["ringkas rapat"],
            "steps": [format!("Tulis {name} lebih dulu")], "stops": ["Catatan kosong"]});
        let body: Procedure = serde_json::from_value(raw).unwrap();
        crate::pages::bot_view::change(&mut app, |fleet, db| {
            let Proposed::Waiting { skill, version } =
                fleet.propose_skill(db, 0, None, body, Origin::default())?
            else {
                panic!("not proposed");
            };
            fleet.approve_skill(db, 0, skill, version)
        })
        .unwrap();
    }
    submit(&mut app, "ringkas rapat");
    nothing(&inbox);
    let pick = app.chat.learn.pick.as_ref().expect("a plain request asks which one");
    let only: Vec<_> = pick.options.iter().map(|fit| fit.only.join("|")).collect();
    assert_eq!(only, ["Tulis Ringkasan satu lebih dulu", "Tulis Ringkasan dua lebih dulu"]);
    submit(&mut app, "/diagram ringkas rapat");
    let call = next(&inbox);
    assert!(app.chat.learn.pick.is_none() && !call.all().contains("lebih dulu"));
    assert!(app.chat.said.is_some(), "the user is told no skill was used");
}

#[test]
fn a_bot_without_a_model_says_why_it_only_searched() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let _dir = fixture_workspace();
    let mut app = open();
    submit(&mut app, "Tulis puisi tentang hujan");
    assert!(app.chat.said.is_some());
}

#[test]
fn a_skill_does_not_take_a_comparison_away_from_a_bot_without_a_model() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let _dir = fixture_workspace();
    let mut app = open();
    saved_rule(&mut app);
    app.chat.docs = set_b();
    submit(&mut app, "Bandingkan kedua berkas ini");
    assert!(app.chat.learn.pick.is_none(), "there is no model to use the skill");
    let result = &app.chat.thread.last().expect("an answer").1;
    assert!(result.starts_with(t("Proposal comparison")), "{result}");
}

#[test]
fn without_a_model_the_user_writes_the_skill_under_the_answer() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let dir = fixture_workspace();
    let (base, inbox) = receiver();
    let mut app = open();
    const REQUEST: &str = "Bandingkan kedua berkas ini";
    app.chat.docs = set_a();
    submit(&mut app, REQUEST);
    assert!(crate::pages::bot_requests::made_here(&app));
    submit(&mut app, CORRECTION);
    let turn = app.chat.thread.len() - 1;
    let offer = t("This result was made on this device, so no model can draft a skill from it. You can write it yourself.");
    assert_eq!(app.chat.thread[turn], (false, offer.to_owned()));

    write_here(&mut app, turn);
    let edit = app.chat.learn.edit.as_mut().unwrap();
    let body = edit.body();
    assert_eq!(body.triggers, [REQUEST]);
    assert_eq!(body.steps.len(), 3, "one step for each sentence: {:?}", body.steps);
    edit.name = TextEdit::new("Rekonsiliasi");
    save_edit(&mut app);
    assert!(app.bot_ui.error.is_some() && app.chat.learn.marks.is_empty(), "a stop is needed");
    app.chat.learn.edit.as_mut().unwrap().lists[3] = TextEdit::new("Kandidat lebih dari satu");
    save_edit(&mut app);
    let Some(Mark::Drafted { turn: at, skill, version }) = app.chat.learn.marks.last().cloned()
    else {
        panic!("no draft: {:?}", app.bot_ui.error);
    };
    assert_eq!(at, turn);
    let held = |app: &App| app.store.read(|db| app.bot_ui.fleet.skills(db, 0)).unwrap();
    assert!(held(&app)[0].active.is_none(), "it waits like a model's draft");
    assert!(held(&app)[0].versions[0].origin.manual);

    // Dropping what the user wrote does not keep it from being written again.
    drop(&mut app, skill, version, DISCARD);
    assert!(held(&app).is_empty() && app.chat.learn.marks.is_empty());
    write_here(&mut app, turn);
    let edit = app.chat.learn.edit.as_mut().unwrap();
    edit.name = TextEdit::new("Rekonsiliasi");
    edit.lists[3] = TextEdit::new("Kandidat lebih dari satu");
    save_edit(&mut app);
    let Some(Mark::Drafted { skill, version, .. }) = app.chat.learn.marks.last().cloned() else {
        panic!("no second draft: {:?}", app.bot_ui.error);
    };
    crate::pages::bot_view::change(&mut app, |fleet, db| {
        fleet.approve_skill(db, 0, skill, version)
    })
    .unwrap();

    // Without a model the comparison stays on this device and leads to where one is connected.
    super::super::assistant_view::new_chat(&mut app);
    app.chat.docs = set_b();
    submit(&mut app, REQUEST);
    assert!(app.chat.thread[1].1.starts_with(t("Proposal comparison")));
    assert_eq!(app.chat.said.as_deref(), Some(t(NO_MODEL)));
    assert!(app.chat.connect);
    nothing(&inbox);

    // With a model the same request follows what the user wrote.
    std::mem::drop(app);
    let mut app = open_with(&dir, &base, "one");
    super::super::assistant_view::new_chat(&mut app);
    app.chat.docs = set_b();
    submit(&mut app, REQUEST);
    let call = next(&inbox);
    assert!(call.system().contains("pakai nomor referensi dulu"));
    answer(&mut app, &call, "Selesai");
}

#[test]
fn a_rule_without_a_model_is_offered_as_a_skill_not_searched_for() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let _dir = fixture_workspace();
    let mut app = open();
    const RULE_ONLY: &str = "Selalu tulis jawaban dalam poin pendek";
    let offer = t("No model is available for this bot, so it can’t draft a skill from your words. You can write it yourself.");
    submit(&mut app, RULE_ONLY);
    assert!(app.chat.thread.last().is_none_or(|(_, said)| said != offer), "nothing to correct yet");
    submit(&mut app, "Tugas apa yang terlambat?");
    submit(&mut app, RULE_ONLY);
    assert_eq!(app.chat.thread.last().unwrap().1, offer);
    let turn = app.chat.thread.len() - 1;
    write_here(&mut app, turn);
    assert_eq!(app.chat.learn.edit.as_ref().unwrap().body().steps, [RULE_ONLY]);
}

#[test]
fn a_complaint_about_a_local_result_asks_which_part() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let dir = fixture_workspace();
    let (base, inbox) = receiver();
    let mut app = open_with(&dir, &base, "one");
    app.chat.docs = set_a();
    submit(&mut app, "Bandingkan kedua berkas ini");
    submit(&mut app, "Hasilnya salah");
    let ask = t("Which part should I correct? Tell me what to change and when it applies.");
    assert_eq!(app.chat.thread.last().unwrap().1, ask);
    nothing(&inbox);
}
