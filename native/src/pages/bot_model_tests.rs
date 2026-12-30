//! Which model a message reaches, what it is told about, and what the user reads when none can
//! answer. Each test looks at the request that left the app.

use crate::i18n::t;
use crate::pages::assistant_attach::{Doc, DocRef};
use crate::pages::assistant_view::{maker_and_model, model_picks, new_chat, pick_model};
use crate::pages::bot_view::change;
use crate::pages::migration_gate_tests::{ENV, add_bot, fixture_workspace, start, switch};
use crate::pages::test_model::{answer, give, last, next, nothing, open_with, receiver, settle, submit, talk, write};
use crate::pages::{assistant, settings_ai};
use crate::{App, Page};
use rune::TextEdit;
use std::time::Duration;

fn doc(name: &str, text: &str) -> Doc {
    Doc { name: name.into(), text: text.into(), image: None, source: None }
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
    let call = talk(&mut app, &inbox, "Tell me about birds", "About birds");
    assert_eq!(call.model(), "one");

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
    assert_eq!(last(&app), "About cats");

    // Choosing for a bot leaves the choice Settings and Notch use, and survives a restart.
    let shared = crate::pages::ai::shared(&app).unwrap();
    assert_eq!(shared.model, "one");
    let mut app = start();
    settings_ai::read_choice(&mut app);
    switch(&mut app, other);
    let call = talk(&mut app, &inbox, "Tell me about fish", "About fish");
    assert_eq!(call.model(), "two");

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
fn bots_follow_the_default_from_settings_until_they_get_their_own() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let dir = fixture_workspace();
    let (base, inbox) = receiver();
    let mut app = open_with(&dir, &base, "one");
    let other = add_bot(&mut app, "Other");
    assert!(app.bot_ui.fleet.bots.iter().all(|bot| bot.model.is_none()), "nothing is copied");
    let asked = |app: &mut App| talk(app, &inbox, "Tell me about birds", "Birds").model().to_owned();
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
    let (picks, current) = model_picks(&app);
    assert_ne!(current, picks[0].0);
    pick_model(&mut app, &picks[0].0);
    assert_eq!(asked(&mut app), "two");
    assert_eq!(model_picks(&app).1, picks[0].0);
}

#[test]
fn the_chat_names_the_ai_in_front_of_its_model() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let _dir = fixture_workspace();
    let app = start();
    let words = |provider: &str, via: &str, model: &str| {
        let to = crate::bots::ModelRef {
            provider: provider.into(),
            via: via.into(),
            model: model.into(),
            base: None,
        };
        maker_and_model(&app, &to)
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
    let mut app = start();
    assert!(model_picks(&app).0.is_empty());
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
    assert!(super::of(&app, 0).is_none());
}

#[test]
fn files_without_an_ai_say_what_a_connection_adds() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let _dir = fixture_workspace();
    let mut app = start();
    app.chat.docs = vec![doc("bank.csv", "id,ref\nA1,R11")];
    submit(&mut app, "Rekonsiliasi berkas ini");
    assert_eq!(app.chat.said.as_deref(), Some(t(assistant::NO_AI_FILES)));
    assert!(app.chat.connect);
    let said = last(&app);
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
fn a_failed_request_is_sent_again_with_its_files_and_keeps_a_newer_draft() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let dir = fixture_workspace();
    let (base, inbox) = receiver();
    let mut app = open_with(&dir, &base, "one");
    app.chat.docs = vec![doc("bank.csv", "id,ref\nB4,R99")];
    submit(&mut app, "Tinjau berkas ini");
    std::mem::drop(next(&inbox));
    settle(&mut app, |app| !app.chat.busy());
    assert!(app.chat.can_retry(), "{:?}", app.chat.thread);
    app.chat.prompt = TextEdit::new("A newer draft");
    assistant::retry(&mut app);
    let call = next(&inbox);
    assert!(call.all().contains("B4,R99"));
    assert_eq!(app.chat.prompt.text, "A newer draft");
    answer(&mut app, &call, "Selesai");
    assert_eq!((app.chat.thread.len(), last(&app)), (2, "Selesai"));
}

/// An agent words a full model as its answer. It must neither stand in the chat as one nor
/// lose what was asked.
#[test]
fn a_full_model_keeps_the_question_and_its_files_for_another_try() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let dir = fixture_workspace();
    let (base, inbox) = receiver();
    let mut app = open_with(&dir, &base, "one");
    app.chat.docs = vec![doc("bank.csv", "id,ref\nB4,R99")];
    submit(&mut app, "Tinjau berkas ini");
    for words in [
        "Selected model is at capacity. Please try a different model.",
        "API Error: 529 {\"type\":\"error\",\"error\":{\"type\":\"overloaded_error\"}}",
    ] {
        next(&inbox).reply.send(words.into()).unwrap();
        settle(&mut app, |app| !app.chat.busy());
        assert!(app.chat.error.as_deref().is_some_and(crate::acp::errors::says_full), "{words}: {:?}", app.chat.error);
        assert_eq!(app.chat.thread.len(), 1, "{:?}", app.chat.thread);
        assert!(app.chat.can_retry());
        let saved = &app.chat.chats[0].turns;
        assert!(saved.len() == 1 && saved[0].0, "{saved:?}");
        assistant::retry(&mut app);
    }
    let call = next(&inbox);
    assert!(call.all().contains("B4,R99"));
    answer(&mut app, &call, "Selesai");
    assert_eq!((app.chat.thread.len(), last(&app)), (2, "Selesai"));
}

/// Stop closes the request. What the model still sends is not shown, and nothing of it is done.
#[test]
fn a_stopped_request_adds_nothing_when_its_reply_arrives() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let dir = fixture_workspace();
    let (base, inbox) = receiver();
    let mut app = open_with(&dir, &base, "one");
    submit(&mut app, "buatin task bayar listrik");
    let call = next(&inbox);
    assistant::stop(&mut app);
    let (turns, tasks) = (app.chat.thread.len(), app.store.tasks.len());
    // The user is told that Stop cannot take the request back from the provider.
    let cost = t("The provider may still finish this request and count its usage.");
    assert!(last(&app).ends_with(cost), "{}", last(&app));
    let late = "Siap.\n```vestra\n{\"do\":\"task\",\"title\":\"Bayar listrik\"}\n```";
    call.reply.send(late.into()).unwrap();
    for _ in 0..30 {
        assistant::poll_chat(&mut app, &mut rune::Tx::default());
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!((app.chat.thread.len(), app.store.tasks.len()), (turns, tasks));
    assert!(app.chat.deeds.is_empty());
}

#[test]
fn an_open_conversation_has_no_moving_face_until_the_bot_works() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let dir = fixture_workspace();
    let (base, inbox) = receiver();
    let mut app = open_with(&dir, &base, "one");
    app.page = Page::Assistant;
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

/// A bot that may see everything reads the notes of every project. A bot that was limited to
/// one project reads only what belongs to it.
#[test]
fn the_limit_of_a_bot_decides_which_notes_leave() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let dir = fixture_workspace();
    let (base, inbox) = receiver();
    let db = rusqlite::Connection::open(vestra_core::database_path(dir.path())).unwrap();
    db.execute_batch("INSERT INTO projects(id,name,created_at,updated_at) VALUES(841,'Toko',1,1),(842,'Toko',1,1);
        INSERT INTO notes(title,body,updated_at,project_id) VALUES('Saldo zebra','NOTE_GENERAL',1,NULL),('Saldo zebra','NOTE_P1',1,841),('Saldo zebra','NOTE_P2',1,842);").unwrap();
    std::mem::drop(db);
    let mut app = open_with(&dir, &base, "one");
    let sent = |app: &mut App| {
        let all = talk(app, &inbox, "Jelaskan semua catatan berjudul saldo zebra", "ok").all();
        ["NOTE_GENERAL", "NOTE_P1", "NOTE_P2"].map(|tag| all.contains(tag))
    };
    assert_eq!(sent(&mut app), [true, true, true]);
    // A picked project is kept over a restart, and one that no longer exists is not.
    write(&mut app, "assistant.memory_project", "841");
    std::mem::drop(app);
    let mut app = start();
    assert_eq!(crate::pages::assistant_side::project(&app), Some(841));
    assert_eq!(sent(&mut app), [true, true, true]);
    write(&mut app, "assistant.memory_project", "999");
    std::mem::drop(app);
    let mut app = start();
    assert_eq!(crate::pages::assistant_side::project(&app), None);
    app.store
        .write(|db| db.execute("UPDATE bots SET project=842 WHERE id=0", []).map_err(|e| e.to_string()))
        .unwrap();
    std::mem::drop(app);
    assert_eq!(sent(&mut start()), [false, false, true]);
}

fn workbook(dir: &std::path::Path) -> DocRef {
    let path = dir.join("stock.xlsx");
    let mut book = umya_spreadsheet::new_file();
    let sheet = book.active_sheet_mut();
    sheet.set_name("Data");
    sheet.cell_mut("A1").set_value_string("Item");
    umya_spreadsheet::writer::xlsx::write(&book, &path).unwrap();
    DocRef { name: "stock.xlsx".into(), path }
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
    // A historical file reference is not permission to send its contents again.
    // Explicitly reattach to both actual planner requests before testing Stop/Approve.
    let historical=workbook(work.path());
    app.chat.attachments=vec![historical.clone()];
    submit(&mut app, "tambahkan Box di excelnya");
    nothing(&inbox);
    assert!(app.chat.error.is_some() && count()==1);
    for stopped in [true, false] {
        app.chat.docs=vec![super::super::assistant_attach::read(&historical.path).unwrap()];
        submit(&mut app, "tambahkan Box di excelnya");
        let call = next(&inbox);
        if stopped {
            assistant::stop(&mut app);
        }
        call.reply.send(plan.into()).unwrap();
        if stopped {
            std::thread::sleep(Duration::from_millis(1500));
            assistant::poll_chat(&mut app, &mut rune::Tx::default());
            assert_eq!(count(), 1, "stopped edit must write no copy");
        } else {
            settle(&mut app, |app| !app.chat.busy());
            // M1-6 + #358: no copy is written until the user explicitly approves the proposal card.
            assert_eq!(count(), 1, "unapproved edit must write no copy, {:?}", app.chat.error);
            let turn = app.chat.thread.len() - 1;
            let expected = app.chat.deeds.iter().find(|d| d.turn == turn).expect("proposal deed").kind.clone();
            let chat = app.chat.current;
            let bot = app.bot_ui.active;
            super::super::bot_do::proposal_decision(&mut app, turn, 0, chat, bot, &expected, true);
            assert_eq!(count(), 2, "approved edit must write one copy");
        }
    }
}

#[test]
fn a_first_open_job_waits_for_the_main_window() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let _dir = fixture_workspace();
    let mut app = start();
    let job = crate::bots::parse(
        "Tiap pagi siapin prioritas gue.",
        0,
        &app.store.projects,
        &app.store.tasks,
        None,
    )
    .unwrap()
    .unwrap();
    change(&mut app, |fleet, db| {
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
fn attached_excel_exact_review_rejects_stale_source_then_approves_only_requested_cells() {
    let _env=ENV.lock().unwrap_or_else(|e|e.into_inner());
    let dir=fixture_workspace();let work=tempfile::tempdir().unwrap();
    let (base,inbox)=receiver();let mut app=open_with(&dir,&base,"one");
    let target=workbook(work.path());
    let prompt="Update file excel ini. Pada sheet Data, set E5 menjadi =B5-C5, dan F7 menjadi =E7-D7. Tidak perlu memperbaiki sel lain.";
    let plan=r#"{"operations":[{"type":"set_cell","sheet":"Data","cell":"E5","value":"=B5-C5"},{"type":"set_cell","sheet":"Data","cell":"F7","value":"=E7-D7"}]}"#;
    for stale in [true,false] {
        app.chat.docs=vec![super::super::assistant_attach::read(&target.path).unwrap()];
        submit(&mut app,prompt);
        let call=next(&inbox);
        assert!(call.system().contains("HOST AUTHORIZATION"),"Excel dispatch didn't use exact planner: {}",call.system());
        assert!(call.prompt().contains("Vestra XLSX extract v2"));
        call.reply.send(plan.into()).unwrap();
        settle(&mut app,|app|!app.chat.busy());
        let turn=app.chat.thread.len()-1;
        assert!(super::super::bot_do::proposal_waits(&app,turn),"{:?}",app.chat.error);
        assert_eq!(std::fs::read_dir(work.path()).unwrap().count(),1);
        let expected=app.chat.deeds.iter().find(|d|d.turn==turn).unwrap().kind.clone();
        if stale{
            let mut source=umya_spreadsheet::reader::xlsx::read(&target.path).unwrap();
            source.sheet_by_name_mut("Data").unwrap().cell_mut("B2").set_value_number(77);
            umya_spreadsheet::writer::xlsx::write(&source,&target.path).unwrap();
        }
        let bytes=std::fs::read(&target.path).unwrap();
        let chat=app.chat.current;let bot=app.bot_ui.active;
        super::super::bot_do::proposal_decision(&mut app,turn,0,chat,bot,&expected,true);
        assert_eq!(std::fs::read(&target.path).unwrap(),bytes);
        assert_eq!(std::fs::read_dir(work.path()).unwrap().count(),if stale{1}else{2});
        if stale{
            assert!(app.chat.deeds.iter().any(|d|d.turn==turn&&matches!(d.state,super::super::bot_do::State::Failed(_))));
        }else{
            let out=work.path().join("stock_fixed.xlsx");
            let result=umya_spreadsheet::reader::xlsx::read(out).unwrap();
            let ws=result.sheet_by_name("Data").unwrap();
            assert_eq!(ws.cell("E5").unwrap().formula(),"B5-C5");
            assert_eq!(ws.cell("F7").unwrap().formula(),"E7-D7");
            assert_eq!(ws.value("B2"),"77");
            assert!(ws.cell("A8").is_none());
        }
    }
}

#[test]
fn actual_chat_sales_forecast_and_generic_pptx_wait_for_exact_approval(){
 let _env=ENV.lock().unwrap_or_else(|e|e.into_inner());
 let dir=fixture_workspace();let work=tempfile::tempdir().unwrap();
 let (base,inbox)=receiver();let mut app=open_with(&dir,&base,"one");
 let source=work.path().join("sales.xlsx");let original=include_bytes!("fixtures/company_sales_30m_forecast.xlsx");std::fs::write(&source,original).unwrap();
 let exports=dir.path().join("Exports");
 let count=||std::fs::read_dir(&exports).map(|r|r.count()).unwrap_or(0);
 for approved in [false,true]{
  app.chat.docs=vec![super::super::assistant_attach::read(&source).unwrap()];
  submit(&mut app,"Buatkan presentasi PPTX forecast penjualan dari Excel ini");
  settle(&mut app,|a|!a.chat.busy());
  assert!(inbox.try_recv().is_err(),"local forecast sent to provider");
  let turn=app.chat.thread.len()-1;
  assert!(super::super::bot_do::proposal_waits(&app,turn),"{:?}",app.chat.error);
  assert_eq!(count(),0);
  let expected=app.chat.deeds.iter().find(|d|d.turn==turn).unwrap().kind.clone();
  let chat=app.chat.current;let bot=app.bot_ui.active;
  super::super::bot_do::proposal_decision(&mut app,turn,0,chat,bot,&expected,approved);
  assert_eq!(count(),usize::from(approved));
  assert_eq!(std::fs::read(&source).unwrap(),original);
 }
 let out=std::fs::read_dir(&exports).unwrap().next().unwrap().unwrap().path();
 let zip=zip::ZipArchive::new(std::fs::File::open(out).unwrap()).unwrap();
 assert!(zip.file_names().any(|n|n.ends_with("data1.xlsx")));
 submit(&mut app,"Buatkan proposal penjualan dalam PPTX");
 let call=next(&inbox);assert!(call.system().contains("presentation draft"));
 call.reply.send("# Sales proposal\n## Scope\n- One branch".into()).unwrap();
 settle(&mut app,|a|!a.chat.busy());
 let turn=app.chat.thread.len()-1;
 assert!(super::super::bot_do::proposal_waits(&app,turn),"{:?}",app.chat.error);
 assert_eq!(count(),1);
 let expected=app.chat.deeds.iter().find(|d|d.turn==turn).unwrap().kind.clone();
 let chat=app.chat.current;let bot=app.bot_ui.active;
 super::super::bot_do::proposal_decision(&mut app,turn,0,chat,bot,&expected,true);
 assert_eq!(count(),2);
}

#[test]
fn actual_chat_calculations_use_engine_and_never_send_workbook_values(){
 let _env=ENV.lock().unwrap_or_else(|e|e.into_inner());
 let dir=fixture_workspace();let work=tempfile::tempdir().unwrap();
 let (base,inbox)=receiver();let mut app=open_with(&dir,&base,"one");
 let path=work.path().join("synthetic.xlsx");
 let mut book=umya_spreadsheet::new_file();let sheet=book.active_sheet_mut();sheet.set_name("Data");
 sheet.cell_mut("A1").set_value_string("Revenue");sheet.cell_mut("B1").set_value_string("Cost");
 sheet.cell_mut("A2").set_value_number(123456789_i32);sheet.cell_mut("A3").set_value_number(77);
 sheet.cell_mut("B2").set_value_number(5);sheet.cell_mut("B3").set_value_number(2);
 umya_spreadsheet::writer::xlsx::write(&book,&path).unwrap();
 let original=std::fs::read(&path).unwrap();
 for model in [false,true]{
  app.chat.docs=vec![super::super::assistant_attach::read(&path).unwrap()];
  submit(&mut app,if model{"Hitung total Revenue dari workbook ini"}else{"/calc sum | Revenue | A2:A3"});
  if model{
   let call=next(&inbox);assert!(call.system().contains("single local calculation"));assert!(!call.prompt().contains("123456789"),"raw values leaked to planning call");
   call.reply.send(r#"{"op":"sum","column":"Revenue","sheet":"Data","range":"A2:A3"}"#.into()).unwrap();
  }
  settle(&mut app,|app|!app.chat.busy());
  if !model{assert!(inbox.try_recv().is_err());}
  let last=app.chat.thread.last().unwrap();assert!(last.1.contains("123456866"),"{} {:?}",last.1,app.chat.error);
  let deed=app.chat.deeds.iter().find(|d|d.turn==app.chat.thread.len()-1).unwrap();
  assert!(matches!(deed.kind,super::super::bot_do::Kind::Calculation));
  let serialized=serde_json::to_value(deed).unwrap();let details=serialized["note"].as_str().unwrap();
  assert!(details.contains("=SUM(A2:A3)"));
  assert!(details.contains("SHA256"));
  assert_eq!(std::fs::read(&path).unwrap(),original);
  assert_eq!(std::fs::read_dir(dir.path().join("Exports")).map(|files|files.count()).unwrap_or(0),0,"read-only calculation created an export");
 }
 let before=app.chat.deeds.len();
 app.chat.docs=vec![super::super::assistant_attach::read(&path).unwrap()];
 submit(&mut app,"Hitung total Revenue dan rata-rata Cost");
 let call=next(&inbox);
 call.reply.send(r#"{"op":"sum","column":"Revenue","sheet":"Data","range":"A2:A3"}"#.into()).unwrap();
 settle(&mut app,|app|!app.chat.busy());
 assert_eq!(app.chat.deeds.len(),before,"multi-metric request was silently partially calculated");
 assert!(app.chat.error.as_deref().unwrap_or("").contains("Clarify one exact calculation"));
 assert_eq!(std::fs::read(&path).unwrap(),original);
}

#[test]
fn same_sales_and_journal_fixtures_drive_chat_engine_and_explicit_excel_formula_copy(){
 let _env=ENV.lock().unwrap_or_else(|e|e.into_inner());
 let dir=fixture_workspace();let work=tempfile::tempdir().unwrap();
 let(base,inbox)=receiver();let mut app=open_with(&dir,&base,"one");
 let sales=work.path().join("sales.xlsx");let sales_bytes=include_bytes!("fixtures/company_sales_30m_forecast.xlsx");std::fs::write(&sales,sales_bytes).unwrap();
 app.chat.docs=vec![super::super::assistant_attach::read(&sales).unwrap()];
 submit(&mut app,r#"/calc {"op":"sum","column":"Omzet_IDR","sheet":"Penjualan_Bulanan","range":"B2:B31"}"#);
 settle(&mut app,|a|!a.chat.busy());
 assert!(app.chat.thread.last().unwrap().1.contains("8118700000"),"{:?}",app.chat.error);
 assert!(inbox.try_recv().is_err(),"explicit local result must not call provider");
 let calc=app.chat.deeds.last().unwrap();let saved=serde_json::to_value(calc).unwrap();
 assert!(saved["note"].as_str().unwrap().contains("=SUM(B2:B31)"));
 assert_eq!(std::fs::read(&sales).unwrap(),sales_bytes);
 app.chat.docs=vec![super::super::assistant_attach::read(&sales).unwrap()];
 submit(&mut app,"Update file excel ini. Pada sheet Penjualan_Bulanan, set Z2 menjadi =SUM(B2:B31). Tidak perlu memperbaiki sel lain.");
 let call=next(&inbox);assert!(call.system().contains("HOST AUTHORIZATION"));
 call.reply.send(r#"{"operations":[{"type":"set_cell","sheet":"Penjualan_Bulanan","cell":"Z2","value":"=SUM(B2:B31)"}]}"#.into()).unwrap();
 settle(&mut app,|a|!a.chat.busy());
 let turn=app.chat.thread.len()-1;assert!(super::super::bot_do::proposal_waits(&app,turn),"{:?}",app.chat.error);
 assert_eq!(std::fs::read_dir(work.path()).unwrap().count(),1);
 let expected=app.chat.deeds.iter().find(|d|d.turn==turn).unwrap().kind.clone();
 let chat=app.chat.current;let bot=app.bot_ui.active;
 super::super::bot_do::proposal_decision(&mut app,turn,0,chat,bot,&expected,true);
 assert_eq!(std::fs::read(&sales).unwrap(),sales_bytes);
 let output=work.path().join("sales_fixed.xlsx");
 let book=umya_spreadsheet::reader::xlsx::read(&output).unwrap();let sheet=book.sheet_by_name("Penjualan_Bulanan").unwrap();
 assert_eq!(sheet.cell("Z2").unwrap().formula(),"SUM(B2:B31)");
 let sum:f64=(2u32..=31).map(|r|{let cell=sheet.cell((2u32,r)).unwrap();cell.value_number().or_else(||super::super::calc_engine::parse_number(cell.value().as_ref())).unwrap()}).sum();
 assert_eq!(sum,8118700000.0);
 let journal=work.path().join("journal.xlsx");let journal_bytes=include_bytes!("fixtures/finance_jurnal_kas_error.xlsx");std::fs::write(&journal,journal_bytes).unwrap();
 app.chat.docs=vec![super::super::assistant_attach::read(&journal).unwrap()];
 submit(&mut app,r#"/calc {"op":"reconcile","column":"Debit","other_column":"Kredit","sheet":"Jurnal_Kas_Q4_2026","range":"E2:E10"}"#);
 settle(&mut app,|a|!a.chat.busy());
 let result=&app.chat.thread.last().unwrap().1;
 assert!(result.contains("258000000")&&result.contains("68000000")&&result.contains("190000000"),"{result} {:?}",app.chat.error);
 assert_eq!(std::fs::read(&journal).unwrap(),journal_bytes);
}

#[test]
fn broad_cash_journal_composer_fixes_four_classes_locally_after_exact_review(){
 let _env=ENV.lock().unwrap_or_else(|e|e.into_inner());
 let dir=fixture_workspace();let work=tempfile::tempdir().unwrap();
 let (base,inbox)=receiver();let mut app=open_with(&dir,&base,"one");
 let path=work.path().join("finance_jurnal_kas_error.xlsx");
 let original=include_bytes!("fixtures/finance_jurnal_kas_error.xlsx");std::fs::write(&path,original).unwrap();
 for approved in [false,true]{
  app.chat.docs=vec![super::super::assistant_attach::read(&path).unwrap()];
  submit(&mut app,"benerin file excel ini");
  let until=std::time::Instant::now()+Duration::from_secs(20);
  while app.chat.busy(){
   assert!(inbox.try_recv().is_err(),"broad cash-journal repair must use local deterministic audit, not model guessing");
   assert!(std::time::Instant::now()<until,"no local review: {:?}",app.chat.error);
   assistant::poll_chat(&mut app,&mut rune::Tx::default());std::thread::sleep(Duration::from_millis(10));
  }
  assert!(inbox.try_recv().is_err());
  let turn=app.chat.thread.len()-1;
  assert!(super::super::bot_do::proposal_waits(&app,turn),"no actual composer review: {:?}",app.chat.error);
  let review=&app.chat.thread[turn].1;
  assert!(review.contains("Row 5")&&review.contains("Row 4"),"must disclose exact deleted and retained source row");
  assert!(review.contains("INV-2026-102")&&review.contains("254500000")&&review.contains("59000000")&&review.contains("195500000"));
  assert_eq!(std::fs::read_dir(work.path()).unwrap().count(),1);
  assert_eq!(std::fs::read(&path).unwrap(),original);
  let kind=app.chat.deeds.iter().find(|d|d.turn==turn).unwrap().kind.clone();let chat=app.chat.current;let bot=app.bot_ui.active;
  super::super::bot_do::proposal_decision(&mut app,turn,0,chat,bot,&kind,approved);
  assert_eq!(std::fs::read_dir(work.path()).unwrap().count(),if approved{2}else{1});
  super::super::bot_do::proposal_decision(&mut app,turn,0,chat,bot,&kind,true);
  assert_eq!(std::fs::read_dir(work.path()).unwrap().count(),if approved{2}else{1},"no repeated approval");
  assert_eq!(std::fs::read(&path).unwrap(),original);
 }
 let out=work.path().join("finance_jurnal_kas_error_fixed.xlsx");
 let book=umya_spreadsheet::reader::xlsx::read(out).unwrap();let ws=book.sheet_by_name("Jurnal_Kas_Q4_2026").unwrap();
 assert_eq!((2..=ws.highest_row()).filter(|r|ws.value((4,*r)).contains("INV-2026-102")).count(),1);
 assert_eq!(ws.cell("F6").unwrap().value_number(),Some(28_000_000.0));
 assert_eq!(ws.cell("E7").unwrap().value_number(),Some(0.0));assert_eq!(ws.cell("F7").unwrap().value_number(),Some(3_500_000.0));
 assert_eq!(ws.cell("E10").unwrap().formula(),"SUM(E2:E9)");assert_eq!(ws.cell("F10").unwrap().formula(),"SUM(F2:F9)");assert_eq!(ws.cell("G10").unwrap().formula(),"E10-F10");
 assert_eq!(ws.cell("G7").unwrap().formula(),"SUM(E2:E7)-SUM(F2:F7)");
 let log=book.sheet_by_name("Change Log").unwrap();let kinds:Vec<_>=(2..=log.highest_row()).map(|r|log.value((5,r))).collect();
 for kind in ["delete_duplicate","normalize_number","swap_debit_credit","replace_hardcoded_total"]{assert!(kinds.iter().any(|k|k==kind),"{kind}");}
}

fn large_cash_journal(path:&std::path::Path){
 let mut book=umya_spreadsheet::new_file();let ws=book.active_sheet_mut();ws.set_name("Jurnal_Kas_UAT_Large");
 for(i,h)in ["No","Tanggal","Kode_Akun","Keterangan","Debit","Kredit","Saldo_Baris"].iter().enumerate(){ws.cell_mut((i as u32+1,1)).set_value_string(*h);}
 let mut balance=0i64;
 for n in 1u32..=520{
  let r=n+1;let debit=if n==1{1_000_000_000i64}else{0};let credit=if n==1{0}else{10000+n as i64};balance+=debit-credit;
  ws.cell_mut((1,r)).set_value_number(n);
  ws.cell_mut((2,r)).set_value_string("2026-10-01");
  ws.cell_mut((3,r)).set_value_string(if n==1{"1101"}else{"5101"});
  ws.cell_mut((4,r)).set_value_string(if n==1{"Saldo Awal Kas".to_owned()}else{format!("Pembelian bahan operasional harian bukti unik INV-LARGE-{n:04} untuk audit lengkap; deskripsi sintetis panjang")});
  ws.cell_mut((5,r)).set_value_number(debit as f64);
  if n%4==0{ws.cell_mut((6,r)).set_value_string(format!("Rp {credit}"));}else{ws.cell_mut((6,r)).set_value_number(credit as f64);}
  ws.cell_mut((7,r)).set_value_number(balance as f64);
 }
 ws.cell_mut("C522").set_value_string("TOTAL");ws.cell_mut("D522").set_value_string("Total hardcoded salah");
 for c in ["E522","F522","G522"]{ws.cell_mut(c).set_value_number(1);}
 umya_spreadsheet::writer::xlsx::write(&book,path).unwrap();
}
#[test]
fn broad_large_cash_journal_actual_composer_reviews_every_tail_change_over_old_limits(){
 let _env=ENV.lock().unwrap_or_else(|e|e.into_inner());
 let dir=fixture_workspace();let work=tempfile::tempdir().unwrap();
 let(base,inbox)=receiver();let mut app=open_with(&dir,&base,"one");
 let path=work.path().join("large_journal.xlsx");large_cash_journal(&path);
 let original=std::fs::read(&path).unwrap();
 let doc=super::super::assistant_attach::read(&path).unwrap();
 assert!(doc.text.chars().count()>24_000 && doc.text.contains("INV-LARGE-0520"));
 app.chat.docs=vec![doc];submit(&mut app,"rapikan file excel ini");
 let until=std::time::Instant::now()+Duration::from_secs(30);
 while app.chat.busy(){
  assert!(inbox.try_recv().is_err(),"large local audit must not clip/send workbook to provider");
  assert!(std::time::Instant::now()<until,"no local review");assistant::poll_chat(&mut app,&mut rune::Tx::default());std::thread::sleep(Duration::from_millis(10));
 }
 let turn=app.chat.thread.len()-1;assert!(super::super::bot_do::proposal_waits(&app,turn),"large composer refused: {:?}",app.chat.error);
 let review=&app.chat.thread[turn].1;
 for n in (4u32..=520).step_by(4){assert!(review.contains(&format!("F{}:",n+1)),"missing full diff row {}",n+1);}
 assert!(review.contains("520")&&review.contains("130")&&review.contains("F521"),"tail not covered");
 assert_eq!(std::fs::read_dir(work.path()).unwrap().count(),1);assert_eq!(std::fs::read(&path).unwrap(),original);
 let kind=app.chat.deeds.iter().find(|d|d.turn==turn).unwrap().kind.clone();let chat=app.chat.current;let bot=app.bot_ui.active;
 super::super::bot_do::proposal_decision(&mut app,turn,0,chat,bot,&kind,true);
 assert_eq!(std::fs::read(&path).unwrap(),original);
 let out=work.path().join("large_journal_fixed.xlsx");let book=umya_spreadsheet::reader::xlsx::read(out).unwrap();let ws=book.sheet_by_name("Jurnal_Kas_UAT_Large").unwrap();
 assert_eq!(ws.highest_row(),522);assert!(ws.value("D521").contains("INV-LARGE-0520"));
 for n in 2u32..=520{assert_eq!(ws.cell((6,n+1)).unwrap().value_number(),Some((10000+n) as f64));}
 assert_eq!(ws.cell("E522").unwrap().formula(),"SUM(E2:E521)");assert_eq!(ws.cell("F522").unwrap().formula(),"SUM(F2:F521)");
 let log=book.sheet_by_name("Change Log").unwrap();assert_eq!(log.highest_row(),134,"130 normalizations and 3 total formulas plus header");
}

#[test]
fn broad_journal_unsupported_ambiguous_and_changed_source_never_guesses_or_calls_provider(){
 let _env=ENV.lock().unwrap_or_else(|e|e.into_inner());let dir=fixture_workspace();let work=tempfile::tempdir().unwrap();
 let(base,inbox)=receiver();let mut app=open_with(&dir,&base,"one");
 let plain=workbook(work.path());
 app.chat.docs=vec![super::super::assistant_attach::read(&plain.path).unwrap()];submit(&mut app,"benerin file excel ini");
 settle(&mut app,|a|!a.chat.busy());assert!(inbox.try_recv().is_err());
 assert!(app.chat.error.as_deref().unwrap_or("").contains("Supported local repair"));
 assert!(app.chat.deeds.is_empty());
 let path=work.path().join("journal.xlsx");let original=include_bytes!("fixtures/finance_jurnal_kas_error.xlsx");
 for ambiguous in ["conflicting_invoice","unmarked_direction","missing_value"]{
  std::fs::write(&path,original).unwrap();let mut book=umya_spreadsheet::reader::xlsx::read(&path).unwrap();let ws=book.active_sheet_mut();
  match ambiguous{
   "conflicting_invoice"=>{ws.cell_mut("B5").set_value_string("2026-10-06");}
   "unmarked_direction"=>{ws.cell_mut("D8").set_value_string("Biaya Listrik & Air");}
   _=>{ws.cell_mut("F7").set_blank();}
  }
  umya_spreadsheet::writer::xlsx::write(&book,&path).unwrap();let bytes=std::fs::read(&path).unwrap();
  app.chat.docs=vec![super::super::assistant_attach::read(&path).unwrap()];submit(&mut app,"benerin file excel ini");
  settle(&mut app,|a|!a.chat.busy());assert!(inbox.try_recv().is_err());assert!(app.chat.error.is_some(),"{ambiguous}");
  assert!(app.chat.deeds.is_empty());assert_eq!(std::fs::read(&path).unwrap(),bytes);
 }
 std::fs::write(&path,original).unwrap();
 app.chat.docs=vec![super::super::assistant_attach::read(&path).unwrap()];
 let mut book=umya_spreadsheet::reader::xlsx::read(&path).unwrap();
 book.active_sheet_mut().cell_mut("B2").set_value_string("2026-10-02");umya_spreadsheet::writer::xlsx::write(&book,&path).unwrap();
 let bytes=std::fs::read(&path).unwrap();
 submit(&mut app,"benerin file excel ini");settle(&mut app,|a|!a.chat.busy());
 assert!(app.chat.error.as_deref().unwrap_or("").contains("changed after attachment"));
 assert!(inbox.try_recv().is_err());assert!(app.chat.deeds.is_empty());assert_eq!(std::fs::read(&path).unwrap(),bytes);
 std::fs::write(&path,original).unwrap();
 app.chat.docs=vec![super::super::assistant_attach::read(&path).unwrap()];
 submit(&mut app,"benerin file excel ini");settle(&mut app,|a|!a.chat.busy());
 let turn=app.chat.thread.len()-1;assert!(super::super::bot_do::proposal_waits(&app,turn));
 let kind=app.chat.deeds.iter().find(|d|d.turn==turn).unwrap().kind.clone();
 let mut book=umya_spreadsheet::reader::xlsx::read(&path).unwrap();book.active_sheet_mut().cell_mut("B2").set_value_string("2026-10-02");umya_spreadsheet::writer::xlsx::write(&book,&path).unwrap();
 let latest=std::fs::read(&path).unwrap();let chat=app.chat.current;let bot=app.bot_ui.active;
 super::super::bot_do::proposal_decision(&mut app,turn,0,chat,bot,&kind,true);
 assert!(!work.path().join("journal_fixed.xlsx").exists());assert_eq!(std::fs::read(&path).unwrap(),latest);
 assert!(app.chat.deeds.iter().any(|d|d.turn==turn&&matches!(d.state,super::super::bot_do::State::Failed(_))));
}

#[test]
fn actual_chat_sales_docx_chart_requires_review_before_any_file(){
 let _env=ENV.lock().unwrap_or_else(|e|e.into_inner());
 let dir=fixture_workspace();let work=tempfile::tempdir().unwrap();
 let (base,inbox)=receiver();let mut app=open_with(&dir,&base,"one");
 let source=work.path().join("sales.xlsx");let original=include_bytes!("fixtures/company_sales_30m_forecast.xlsx");std::fs::write(&source,original).unwrap();
 let exports=dir.path().join("Exports");
 let count=||std::fs::read_dir(&exports).map(|r|r.count()).unwrap_or(0);
 app.chat.docs=vec![super::super::assistant_attach::read(&source).unwrap()];
 submit(&mut app,"Buatkan laporan DOCX forecast penjualan dan grafik dari Excel ini");
 let called=inbox.recv_timeout(std::time::Duration::from_secs(3)).ok();
 if let Some(call)=called {call.reply.send("# Laporan\n\nModel text, not calculated.".into()).unwrap();panic!("deterministic DOCX forecast incorrectly sent workbook to provider");}
 settle(&mut app,|a|!a.chat.busy());
 let turn=app.chat.thread.len()-1;
 assert!(super::super::bot_do::proposal_waits(&app,turn),"{:?}",app.chat.error);
 assert_eq!(count(),0,"before approval neither plain text nor chart DOCX may be written");
 let expected=app.chat.deeds.iter().find(|d|d.turn==turn).unwrap().kind.clone();
 let chat=app.chat.current;let bot=app.bot_ui.active;
 super::super::bot_do::proposal_decision(&mut app,turn,0,chat,bot,&expected,true);
 assert_eq!(count(),1);assert_eq!(std::fs::read(&source).unwrap(),original);
 let out=std::fs::read_dir(&exports).unwrap().next().unwrap().unwrap().path();
 assert_eq!(out.extension().and_then(|p|p.to_str()),Some("docx"));
 let zip=zip::ZipArchive::new(std::fs::File::open(out).unwrap()).unwrap();
 assert!(zip.file_names().any(|n|n.starts_with("word/media/")&&n.ends_with(".png")),"the actual Chat approval must embed the chart");
}

#[test]
fn reviewed_sales_docx_cancel_stale_copy_and_source_receipt_survive_restart() {
    use super::super::{bot_do, bot_pptx, assistant_attach};
    use crate::bots::orders::Order;
    use sha2::{Digest, Sha256};
    use std::io::Read;
    let _env=ENV.lock().unwrap_or_else(|e|e.into_inner());
    let dir=fixture_workspace(); let work=tempfile::tempdir().unwrap();
    let (base,inbox)=receiver(); let mut app=open_with(&dir,&base,"one");
    let source=work.path().join("sales.xlsx");
    let original=include_bytes!("fixtures/company_sales_30m_forecast.xlsx");
    std::fs::write(&source,original).unwrap();
    let exports=dir.path().join("Exports");
    let count=||std::fs::read_dir(&exports).map(|r|r.count()).unwrap_or(0);
    let source_hash=format!("{:x}", Sha256::digest(original));
    let table=bot_pptx::read_sales(original).unwrap();
    let deck=bot_pptx::build_deck(&table,"Sales forecast",&bot_pptx::Brand::vestra()).unwrap();
    let line=deck.charts.iter().find(|c| c.kind==Some(bot_pptx::ChartKind::Line)).unwrap();
    let mut saved=Vec::new();
    for action in ["cancel", "stale", "accept", "accept"] {
        app.chat.docs=vec![assistant_attach::read(&source).unwrap()];
        submit(&mut app,"Buatkan laporan DOCX forecast penjualan dan grafik dari Excel ini");
        settle(&mut app,|a|!a.chat.busy());
        nothing(&inbox);
        let turn=app.chat.thread.len()-1;
        let (_, preview)=&app.chat.thread[turn];
        assert!(preview.contains("30 complete monthly records") && preview.contains("2.374.665.855") && preview.contains(".docx") && preview.contains("only after approval"), "{preview}");
        assert!(bot_do::proposal_waits(&app,turn),"{:?}",app.chat.error);
        assert_eq!(count(),saved.len());
        // Generic Word conversion must not sneak around a chart review.
        assert!(!super::super::bot_documents::deliver(&mut app,turn));
        assert_eq!(count(),saved.len());
        let expected=app.chat.deeds.iter().find(|d|d.turn==turn).unwrap().kind.clone();
        let bot_do::Kind::Proposed(order, ..)=&expected else {panic!("not reviewed");};
        let Order::ExportDocxChart {source_sha256,chart_sha256,chart_preview,review_sha256,..}=order.as_ref() else {panic!("not a chart review");};
        assert_eq!(source_sha256,&source_hash);
        assert_eq!(chart_sha256,&format!("{:x}",Sha256::digest(&line.png)));
        assert_eq!(bot_pptx::verified_preview(chart_preview,chart_sha256).unwrap(),line.png);
        if action=="stale" {std::fs::write(&source,b"changed after preview").unwrap();}
        let chat=app.chat.current;let bot=app.bot_ui.active;
        bot_do::proposal_decision(&mut app,turn,0,chat,bot,&expected,action!="cancel");
        if action=="stale" {
            assert!(app.chat.deeds.iter().any(|d|d.turn==turn&&matches!(d.state,bot_do::State::Failed(_))));
            std::fs::write(&source,original).unwrap();
        } else if action=="accept" {
            let (path,digest)=app.chat.deeds.iter().find_map(|d|match &d.kind {
                bot_do::Kind::ChartDocumentCopy{path,source_sha256:held,chart_sha256:chart,review_sha256:review,output_sha256,..} if d.turn==turn=>{
                    assert_eq!(held,source_sha256);assert_eq!(chart,chart_sha256);assert_eq!(review,review_sha256);
                    Some((std::path::PathBuf::from(path),output_sha256.clone()))
                },_=>None,
            }).unwrap();
            let bytes=std::fs::read(&path).unwrap();
            assert_eq!(digest,format!("{:x}",Sha256::digest(&bytes)));
            let mut zip=zip::ZipArchive::new(std::io::Cursor::new(&bytes)).unwrap();
            let mut png=Vec::new();zip.by_name("word/media/chart1.png").unwrap().read_to_end(&mut png).unwrap();
            assert_eq!(png,line.png);
            let mut xml=String::new();zip.by_name("word/document.xml").unwrap().read_to_string(&mut xml).unwrap();
            assert!(xml.contains("2.374.665.855")&&xml.contains("<wp:extent"));
            drop(zip);
            saved.push((path,bytes));
            // A second click and restart never create another file.
            bot_do::proposal_decision(&mut app,turn,0,chat,bot,&expected,true);
            assistant::load_chats(&mut app);
            assert!(app.chat.deeds.iter().any(|d|d.turn==turn&&matches!(&d.kind,bot_do::Kind::ChartDocumentCopy{output_sha256,..} if output_sha256==&digest)));
        }
        assert_eq!(count(),saved.len());
        assert_eq!(std::fs::read(&source).unwrap(),original);
        for (path,bytes) in &saved {assert_eq!(&std::fs::read(path).unwrap(),bytes);}
    }
    assert_eq!(saved.len(),2);assert_ne!(saved[0].0,saved[1].0);
}

#[test]
fn chart_word_request_without_current_source_or_mixed_format_fails_closed() {
    let _env=ENV.lock().unwrap_or_else(|e|e.into_inner());
    let dir=fixture_workspace();let work=tempfile::tempdir().unwrap();
    let (base,inbox)=receiver();let mut app=open_with(&dir,&base,"one");
    let source=work.path().join("sales.xlsx");
    std::fs::write(&source,include_bytes!("fixtures/company_sales_30m_forecast.xlsx")).unwrap();
    submit(&mut app,"Buatkan Word forecast penjualan dari Excel ini");
    assert!(app.chat.error.is_some());nothing(&inbox);
    for prompt in ["Buatkan Word dan PPTX forecast penjualan","Buatkan Word forecast penjualan jangan ubah sumber"] {
        app.chat.docs=vec![super::super::assistant_attach::read(&source).unwrap()];
        submit(&mut app,prompt);
        assert!(app.chat.error.is_some());nothing(&inbox);
        assert!(app.chat.deeds.is_empty());
    }
    assert!(std::fs::read_dir(dir.path().join("Exports")).map(|r|r.count()).unwrap_or(0)==0);
}

// Append to pages/bot_model_tests.rs on the final M1 combined tree.
// Actual native request path; no deterministic planner or workbook mutation.
fn attached_finance_advice_requires_unverified_legacy_context_warning(shaped:bool){
    let _env=ENV.lock().unwrap_or_else(|e|e.into_inner());
    let root=fixture_workspace();
    let work=tempfile::tempdir().unwrap();
    let(base,inbox)=receiver();
    let mut app=open_with(&root,&base,"one");
    let prior=talk(&mut app,&inbox,"What was the fictional old estimate in this example?","LEGACY_QA_ESTIMATE_999 is an earlier unverified assistant estimate.");
    assert_eq!(prior.model(),"one");
    let target=workbook(work.path());
    let raw=std::fs::read(&target.path).unwrap();
    app.chat.docs=vec![super::super::assistant_attach::read(&target.path).unwrap()];
    let prompt=if shaped{"Create a plain editable Word document describing the attached workbook column headings and data limitations."}else{"Describe the attached workbook column headings and data limitations. Read only."};
    submit(&mut app,prompt);
    let call=next(&inbox);
    let system=call.system().to_owned();
    let sent=call.prompt().to_owned();
    // Capture the actual model request and stop before an artifact can be saved.
    assistant::stop(&mut app);
    let _=call.reply.send("Synthetic stopped advice.".into());
    std::thread::sleep(Duration::from_millis(150));
    assistant::poll_chat(&mut app,&mut rune::Tx::default());
    assert!(!sent.contains("LEGACY_QA_ESTIMATE_999"),"prior unverified excerpt must stay local when sharing the current workbook");
    assert!(app.chat.thread.iter().any(|(_,w)|w.contains("LEGACY_QA_ESTIMATE_999")),"local prior answer must not disappear");
    assert!(sent.contains("Item"),"actual workbook extract must be in the test request");
    if shaped{assert!(system.contains("You write documents for Vestra"),"test must exercise actual non-planner document shape");}else{assert!(!system.contains("You write documents for Vestra"));}
    assert!(system.contains("Financial integrity: earlier chat excerpts, legacy workbook extracts, and prior assistant answers are unverified"),"actual {} model request lacks financial source caution",if shaped{"shaped"}else{"ordinary"});
    assert_eq!(std::fs::read(&target.path).unwrap(),raw);
    assert_eq!(std::fs::read_dir(work.path()).unwrap().count(),1);
    assert_eq!(std::fs::read_dir(root.path().join("Exports")).map(|files|files.count()).unwrap_or(0),0);
}
#[test]
fn ordinary_attached_finance_advice_marks_legacy_context_as_unverified(){
    attached_finance_advice_requires_unverified_legacy_context_warning(false);
}
#[test]
fn shaped_word_finance_advice_marks_legacy_context_as_unverified(){
    attached_finance_advice_requires_unverified_legacy_context_warning(true);
}


#[test]
fn history_route_fingerprint_changes_on_credential_rotation_without_exposing_keys() {
    use super::{Line,Way};
    let make=|key:Option<&str>|Line{
        to:crate::bots::ModelRef{provider:"custom".into(),via:"custom".into(),model:"synthetic".into(),base:Some("http://127.0.0.1:1234".into())},
        way:Way::Route(super::Route{name:"Synthetic only".into(),kind:"ollama".into(),base:"http://127.0.0.1:1234".into(),model:"synthetic".into(),key:key.map(str::to_owned),context_size:None})
    };
    let before=make(Some("SYNTHETIC_KEY_A")).history_route_digest().unwrap();
    assert_eq!(before,make(Some("SYNTHETIC_KEY_A")).history_route_digest().unwrap());
    assert_ne!(before,make(Some("SYNTHETIC_KEY_B")).history_route_digest().unwrap());
    assert_ne!(before,make(None).history_route_digest().unwrap());
    assert_eq!(before.len(),64);
    assert!(!before.contains("SYNTHETIC_KEY"));
    let old=make(Some("SYNTHETIC_KEY_A"));
    let rotated=make(Some("SYNTHETIC_KEY_B"));
    let dir=tempfile::tempdir().unwrap();let mut app=crate::test_app(dir.path());
    super::super::bot_fold::bind_model(&mut app,&old);
    assert_eq!(app.chat.fold_route.as_deref(),Some(before.as_str()));
    super::super::bot_fold::bind_model(&mut app,&rotated);
    assert!(super::super::bot_fold::private_history(&app),"new credential must not inherit old history permission");
    // The helper temporary chat has no turns; its remembered facts need durable provenance.
    app.chat=Default::default();
    super::super::assistant_side::keep(&mut app,"SYNTHETIC_HELPER_BOUND_FACT").unwrap();
    let raw=serde_json::json!({"chats":[{"id":1,"turns":[[true,"SYNTHETIC_HELPER_BOUND_FACT"],[false,"Okay"]],"summary":"","folded":0,"fold_private":false,"fold_route":before}],"archived":[]}).to_string();
    write(&mut app,assistant::CHATS,&raw);
    super::super::bot_fold::bind_helper(&mut app,&old,false);
    assert!(!super::super::bot_fold::memory_private(&app),"same credential with known clean durable helper history can retain memory");
    app.chat.fold_route=None;app.chat.fold_private=false;
    super::super::bot_fold::bind_helper(&mut app,&rotated,false);
    assert!(super::super::bot_fold::memory_private(&app),"rotated credential does not inherit helper memory");
}
