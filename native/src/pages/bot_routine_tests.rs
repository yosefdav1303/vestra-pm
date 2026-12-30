//! Runs a routine from its button to its report. The model and the web are served by the test.

use super::*;
use crate::bots::Extra;
use crate::bots::routine::{Ask, When};
use crate::pages::assistant_side::listed;
use crate::pages::migration_gate_tests::{ENV, fixture_workspace, start};
use crate::pages::test_model::{Web, next, nothing, open_with, receiver};

const REQUEST: &str = "ingetin gue tiap kamis jam 8 info kurs dolar, harga cabai, harga beras dll ya";

fn pages() -> Web {
    Web::pages(vec![
        ("kurs", "<title>Kurs dolar</title><p>Kurs dolar hari ini Rp16.250 per USD.</p>"),
        ("cabai", "<title>Harga cabai</title><p>Harga cabai rawit hari ini Rp48.500 per kilo.</p>"),
    ])
}

fn saved(app: &mut App, topics: &[&str], searches: &[&str]) -> i64 {
    let now = chrono::Local::now();
    let ask = Ask {
        what: format!("Belanja Kamis\n- {}", topics.join("\n- ")),
        web: Some(searches.join("\n")),
        ..Ask::default()
    };
    let mut job = Job::asking(0, ask, When::Days(0b1000, 8 * 60), now).unwrap();
    job.request = REQUEST.to_owned();
    job.approve(now);
    change(app, |fleet, db| fleet.save_job(db, &job)).unwrap()
}

fn report(app: &mut App, id: i64) -> Run {
    let until = Instant::now() + Duration::from_secs(20);
    loop {
        if let Some(run) = app.bot_ui.fleet.runs.iter().find(|run| run.job == Some(id)) {
            return run.clone();
        }
        assert!(Instant::now() < until, "no report: {:?}", app.bot_ui.error);
        poll(app, &mut Tx::default());
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn every_topic_is_looked_up_and_one_without_a_result_is_named() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let dir = fixture_workspace();
    let (base, inbox) = receiver();
    let mut app = open_with(&dir, &base, "one");
    let web = pages();
    let searches = ["kurs dolar rupiah", "harga cabai rawit", "harga beras medium"];
    let id = saved(&mut app, &["Kurs dolar", "Harga cabai", "Harga beras"], &searches);
    run_now(&mut app, id);
    let call = next(&inbox);
    for part in ["- Kurs dolar\n- Harga cabai\n- Harga beras", REQUEST, "16.250", "48.500"] {
        assert!(call.prompt().contains(part), "{part}: {}", call.prompt());
    }
    assert!(call.system().contains("one short section for each"));
    let (_, gaps) = call.prompt().split_once("These web searches brought nothing").expect("the missing topic");
    assert!(gaps.contains("harga beras medium") && !gaps.contains("kurs dolar"), "{gaps}");
    for words in searches {
        assert!(web.asked().iter().any(|asked| asked == words), "{words}: {:?}", web.asked());
    }
    let words = "## Kurs dolar\nRp16.250 [1]\n\n## Harga cabai\nRp48.500 [2]\n\n## Harga beras\nTidak ada hasil.";
    call.reply.send(words.into()).unwrap();
    let run = report(&mut app, id);
    assert_eq!(run.extra, Extra::Answer);
    let said = listed(&run.body);
    assert_eq!(said.text, "## Kurs dolar\nRp16.250\n\n## Harga cabai\nRp48.500\n\n## Harga beras\nTidak ada hasil.");
    assert_eq!(said.pages.len(), 2, "{}", run.body);
}

#[test]
fn a_run_that_finds_nothing_says_so_and_asks_no_model() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let dir = fixture_workspace();
    let (base, inbox) = receiver();
    let mut app = open_with(&dir, &base, "one");
    let _web = Web::pages(Vec::new());
    let id = saved(&mut app, &["Kurs dolar"], &["kurs dolar rupiah"]);
    run_now(&mut app, id);
    let run = report(&mut app, id);
    assert!(matches!(run.extra, Extra::Failed(_)), "{}", run.body);
    nothing(&inbox);
}

#[test]
fn a_search_that_names_the_workspace_by_now_stays_here_and_the_rest_goes_on() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let dir = fixture_workspace();
    let (base, inbox) = receiver();
    let mut app = open_with(&dir, &base, "one");
    let web = pages();
    let id = saved(&mut app, &["Kurs dolar", "Sewa tenda"], &["kurs dolar rupiah", "sewa tenda gunung merbabu raya"]);
    let alone = saved(&mut app, &["Tenda"], &["tenda gunung merbabu raya"]);
    app.store
        .write(|db| vestra_core::create_project(db, "Gunung Merbabu Raya".into(), String::new(), None))
        .unwrap();
    app.store.reload();
    run_now(&mut app, id);
    let call = next(&inbox);
    assert!(call.prompt().contains("sewa tenda gunung merbabu raya”: not searched"), "{}", call.prompt());
    assert!(!web.asked().iter().any(|words| words.contains("merbabu")), "{:?}", web.asked());
    call.reply.send("## Kurs dolar\nRp16.250 [1]".into()).unwrap();
    assert_eq!(report(&mut app, id).extra, Extra::Answer);

    // With no other search there is nothing to run for.
    run_now(&mut app, alone);
    assert_eq!(report(&mut app, alone).extra, Extra::Failed(Fix::Wait));
    nothing(&inbox);
}

#[test]
fn a_routine_run_from_the_tray_uses_the_ai_chosen_after_vestra_started() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let dir = fixture_workspace();
    // Vestra starts with Claude chosen but not connected, and the Notch reads that.
    let db = rusqlite::Connection::open(vestra_core::database_path(dir.path())).unwrap();
    vestra_core::write_setting(&db, crate::pages::ai::CHOICE, "claude").unwrap();
    let mut app = start();
    app.notch = true;
    assert_eq!(app.set.ai.choice, "claude");
    let id = saved(&mut app, &["Kurs dolar"], &["kurs dolar rupiah"]);
    // The main window then connects another AI, makes it the default and is closed.
    let (base, inbox) = receiver();
    for (key, value) in [
        ("provider.kind", "ollama"),
        ("provider.name", "QA"),
        ("provider.url", base.as_str()),
        ("provider.model", "one"),
        (crate::pages::ai::CHOICE, ""),
    ] {
        vestra_core::write_setting(&db, key, value).unwrap();
    }
    std::mem::drop(db);
    let _web = pages();
    run_now(&mut app, id);
    let call = next(&inbox);
    assert_eq!(call.model(), "one");
    call.reply.send("## Kurs dolar\nRp16.250 [1]".into()).unwrap();
    assert_eq!(report(&mut app, id).extra, Extra::Answer);
}

#[test]
fn retries_while_a_routine_is_running_are_not_queued_and_the_notice_clears() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let dir = fixture_workspace();
    let (base, inbox) = receiver();
    let mut app = open_with(&dir, &base, "one");
    let _web = pages();
    let first = saved(&mut app, &["Kurs dolar"], &["kurs dolar rupiah"]);
    let second = saved(&mut app, &["Harga cabai"], &["harga cabai rawit"]);
    let history = app.chat.thread.clone();

    run_now(&mut app, first);
    let call = next(&inbox); // Deliberately blocked until we send the reply below.
    assert!(busy());
    assert_eq!(app.bot_ui.routine_notice.as_ref().unwrap().id, first);
    assert!(app.bot_ui.error.is_none());

    run_now(&mut app, first);
    run_now(&mut app, second);
    run_now(&mut app, second);
    assert!(app.bot_ui.error.is_none(), "busy is not a persistent red error");
    assert!(request_now(&mut app, first).is_err());
    assert!(request_now(&mut app, second).is_err());
    assert!(!app.bot_ui.fleet.running(second, Local::now()));
    assert_eq!(app.bot_ui.routine_notice.as_ref().unwrap().id, first);
    nothing(&inbox);

    let stale_notice = app.bot_ui.routine_notice.clone();
    app.bot_ui.error = Some("Unrelated error".into());
    run_now(&mut app, second);
    assert_eq!(app.bot_ui.error.as_deref(), Some("Unrelated error"));
    call.reply.send("## Kurs dolar\nRp16.250 [1]".into()).unwrap();
    assert_eq!(report(&mut app, first).extra, Extra::Answer);
    assert!(!busy());
    assert!(app.bot_ui.routine_notice.is_none());
    assert_eq!(app.bot_ui.error.as_deref(), Some("Unrelated error"));

    // A second window can retain the previous snapshot after another window
    // handles completion. Poll must refresh it even when there is no worker.
    app.bot_ui.routine_notice = stale_notice;
    assert!(poll(&mut app, &mut Tx::default()));
    assert!(app.bot_ui.routine_notice.is_none());
    assert_eq!(app.bot_ui.error.as_deref(), Some("Unrelated error"));
    assert_eq!(app.bot_ui.fleet.runs.iter().filter(|run| run.job == Some(first)).count(), 1);
    assert!(!app.bot_ui.fleet.runs.iter().any(|run| run.job == Some(second)));
    nothing(&inbox);

    // It is safe to retry now. The blocked attempts did not consume a lease.
    run_now(&mut app, second);
    let call = next(&inbox);
    assert!(call.prompt().contains("Harga cabai"));
    call.reply.send("## Harga cabai\nRp48.500 [1]".into()).unwrap();
    assert_eq!(report(&mut app, second).extra, Extra::Answer);
    assert!(app.bot_ui.routine_notice.is_none());
    assert_eq!(app.bot_ui.fleet.runs.iter().filter(|run| run.job == Some(second)).count(), 1);
    assert_eq!(app.chat.thread, history);
    nothing(&inbox);
}

fn formatting_routine(app:&mut App,count:usize,minute:u32,reads:bool)->i64{
    let now=chrono::Local::now();
    let ask=Ask{what:format!("Summarize a fictional meeting\nAlways use exactly {count} bullets"),reads,all:true,..Ask::default()};
    let mut job=Job::asking(0,ask,When::Days(0b1111111,minute),now).unwrap();
    job.approve(now);
    change(app,|fleet,db|fleet.save_job(db,&job)).unwrap()
}

#[test]
fn verified_routine_formatting_result_offers_exact_source_in_notch_and_no_duplicate_or_external_learning(){
    let _env=ENV.lock().unwrap_or_else(|e|e.into_inner());
    let dir=fixture_workspace();
    let(base,inbox)=receiver();
    let mut app=open_with(&dir,&base,"one");
    super::super::bot_learn::set_mode(&mut app,super::super::bot_learn::Mode::Auto);
    let job=formatting_routine(&mut app,3,8*60,false);
    run_now(&mut app,job);
    let call=next(&inbox);
    assert!(call.prompt().contains("Always use exactly 3 bullets"));
    let started=Instant::now();
    call.reply.send("- Synthetic routine item one\n- Synthetic routine item two\n- Synthetic routine item three".into()).unwrap();
    let run=report(&mut app,job);
    assert_eq!(run.extra,Extra::Answer);
    assert_eq!(super::super::bot_learn::pending(&app),Some(1),"verified local formatting routine must offer one durable skill candidate");
    assert!(started.elapsed()<=Duration::from_secs(2),"skill offer must follow the completed reply within two seconds");
    assert!(super::super::bot_learn::kept(&app).is_empty());
    let receipt=app.store.read(|db|db.query_row("SELECT bot,job,run,length(result_digest),length(route_digest) FROM bot_skill_routine_sources",[],|r|Ok((r.get::<_,i64>(0)?,r.get::<_,i64>(1)?,r.get::<_,i64>(2)?,r.get::<_,i64>(3)?,r.get::<_,i64>(4)?))).map_err(|e|e.to_string())).unwrap();
    assert_eq!(receipt,(0,job,run.id,64,64));
    use crate::pages::notch_alert::{current,close,What};
    let now=chrono::Local::now().timestamp();
    if let Some(alert)=current(&app,now) {if let What::Report(id)=alert.what{close(&mut app,What::Report(id));}}
    let alert=current(&app,now).expect("verified routine offer must have a lightweight Notch notice");
    assert!(alert.words.to_ascii_lowercase().contains("skill"),"{}",alert.words);
    nothing(&inbox);
    // A separate scheduled instance of the same explicit rule creates no second candidate.
    let duplicate=formatting_routine(&mut app,3,9*60,false);
    run_now(&mut app,duplicate);
    next(&inbox).reply.send("- One\n- Two\n- Three".into()).unwrap();
    report(&mut app,duplicate);
    assert_eq!(super::super::bot_learn::pending(&app),Some(1));
    // A successful provider transport with the wrong property is not verified success.
    let wrong=formatting_routine(&mut app,4,10*60,false);
    run_now(&mut app,wrong);
    next(&inbox).reply.send("- One\n- Two".into()).unwrap();
    report(&mut app,wrong);
    assert_eq!(super::super::bot_learn::pending(&app),Some(1));
    // A workspace-reading routine is outside the safe source class even if the output format fits.
    let private=formatting_routine(&mut app,5,11*60,true);
    run_now(&mut app,private);
    next(&inbox).reply.send("- One\n- Two\n- Three\n- Four\n- Five".into()).unwrap();
    report(&mut app,private);
    assert_eq!(super::super::bot_learn::pending(&app),Some(1));
    drop(app);
    let app=start();
    assert_eq!(super::super::bot_learn::pending(&app),Some(1),"routine source survives restart without replay");
    nothing(&inbox);
}

#[test]
fn actual_routine_source_independent_reviewer_uses_only_synthetic_example_and_activates_exact_skill(){
    let _env=ENV.lock().unwrap_or_else(|e|e.into_inner());
    let dir=fixture_workspace();
    let(base,inbox)=crate::pages::test_model::receiver_with_usage();
    let mut app=open_with(&dir,&base,"author");
    super::super::bot_learn::set_mode(&mut app,super::super::bot_learn::Mode::Auto);
    let job=formatting_routine(&mut app,3,8*60,false);
    run_now(&mut app,job);
    next(&inbox).reply.send("- PRIVATE_ROUTINE_SOURCE_TEST one\n- PRIVATE_ROUTINE_SOURCE_TEST two\n- PRIVATE_ROUTINE_SOURCE_TEST three".into()).unwrap();
    report(&mut app,job);
    assert_eq!(super::super::bot_learn::pending(&app),Some(1),"independent reviewer needs a durable genuine routine source");
    let id=app.store.read(|db|db.query_row("SELECT id FROM bot_skill_review_candidates WHERE bot=0 AND state='pending'",[],|r|r.get::<_,i64>(0)).map_err(|e|e.to_string())).unwrap();
    let reviewer=crate::bots::ModelRef{provider:"custom".into(),via:"custom".into(),model:"reviewer".into(),base:Some(base.clone())};
    super::super::skill_review::enable(&mut app,reviewer);
    super::super::skill_review::start(&mut app,id);
    let call=next(&inbox);
    assert_eq!(call.model(),"reviewer");
    assert!(!call.all().contains("PRIVATE_ROUTINE_SOURCE_TEST"),"actual routine report must not be transmitted to independent reviewer");
    assert!(call.prompt().contains("exactly 3"));
    call.reply.send("- Blue notebook\n- Green kite\n- Red mug".into()).unwrap();
    let until=Instant::now()+Duration::from_secs(20);
    loop{
        super::super::skill_review::poll(&mut app,&mut Tx::default());
        if !super::super::bot_learn::kept(&app).is_empty(){break}
        assert!(Instant::now()<until,"verified routine source failed to activate");
        std::thread::sleep(Duration::from_millis(10));
    }
    let first=super::super::bot_learn::kept(&app)[0].clone();
    assert_eq!(first.active,Some(1));
    assert_eq!(first.versions[0].origin.chat,None,"routine provenance is not an invented chat");
    let root=app.store.root.clone().unwrap();
    let initial=crate::bots::skill_files::read_managed(&root,0,first.id).unwrap().unwrap();
    assert!(initial.contains("exactly 3 bullets"));
    nothing(&inbox);

    // The exact same safe routine task changes its explicit standing format. The source
    // is a genuine successful run, but version one stays active until retest verifies.
    let revision=formatting_routine(&mut app,4,9*60,false);
    run_now(&mut app,revision);
    next(&inbox).reply.send("- PRIVATE_ROUTINE_V2 one\n- PRIVATE_ROUTINE_V2 two\n- PRIVATE_ROUTINE_V2 three\n- PRIVATE_ROUTINE_V2 four".into()).unwrap();
    let run=report(&mut app,revision);
    let call=next(&inbox);
    assert_eq!(call.model(),"reviewer");
    assert!(!call.all().contains("PRIVATE_ROUTINE_V2"));
    assert!(call.prompt().contains("exactly 4"));
    let (candidate,target,base_version)=app.store.read(|db|db.query_row("SELECT c.id,c.target,c.base_version FROM bot_skill_review_candidates c JOIN bot_skill_routine_sources s ON s.candidate=c.id WHERE s.run=? AND c.state='pending'",[run.id],|r|Ok((r.get::<_,i64>(0)?,r.get::<_,i64>(1)?,r.get::<_,i64>(2)?))).map_err(|e|e.to_string())).unwrap();
    assert_eq!((target,base_version),(first.id,1));
    assert_eq!(super::super::bot_learn::kept(&app)[0].active,Some(1));
    assert_eq!(crate::bots::skill_files::read_managed(&root,0,first.id).unwrap().as_deref(),Some(initial.as_str()));
    let notice=app.store.read(crate::bots::skill_routine::waiting).unwrap();
    assert!(notice.iter().any(|n|n.candidate==candidate&&n.bot==0),"routine revision produces exact owning Notch notice");
    call.reply.send("- Blue notebook\n- Green kite\n- Red mug\n- Yellow pencil".into()).unwrap();
    let until=Instant::now()+Duration::from_secs(20);
    loop{
        super::super::skill_review::poll(&mut app,&mut Tx::default());
        if super::super::bot_learn::kept(&app)[0].active==Some(2){break}
        assert!(Instant::now()<until,"verified routine revision failed to activate");
        std::thread::sleep(Duration::from_millis(10));
    }
    let updated=super::super::bot_learn::kept(&app)[0].clone();
    assert_eq!(updated.id,first.id);
    assert_eq!(updated.versions.len(),2);
    assert!(app.store.read(crate::bots::skill_routine::waiting).unwrap().iter().any(|n|n.candidate==candidate&&n.activated==Some((first.id,2))&&n.active),"fast activation preserves an accurate routine Notch notice until dismissal");
    app.store.write(|db|crate::bots::skill_routine::close_notice(db,0,candidate)).unwrap();
    assert!(!app.store.read(crate::bots::skill_routine::waiting).unwrap().iter().any(|n|n.candidate==candidate),"explicit dismissal never replays the exact version notice");
    assert!(crate::bots::skill_files::read_managed(&root,0,first.id).unwrap().unwrap().contains("exactly 4 bullets"));
    assert_eq!(app.store.read(|db|app.bot_ui.fleet.managed_version_markdown(db,0,first.id,1)).unwrap().as_deref(),Some(initial.as_str()));
    assert!(app.store.read(crate::bots::skill_routine::waiting).unwrap().iter().any(|n|n.activated==Some((first.id,1))&&!n.active),"older undismissed notice is historical, not current activation");
    super::super::bot_learn::set_mode(&mut app,super::super::bot_learn::Mode::Off);
    super::super::bot_learn::set_mode(&mut app,super::super::bot_learn::Mode::Auto);
    assert!(!app.store.read(crate::bots::skill_routine::waiting).unwrap().iter().any(|n|n.bot==0),"turning learning off dismisses old notices without erasing approved history");
    assert_eq!(super::super::bot_learn::kept(&app)[0].active,Some(2));
    nothing(&inbox);
}


fn event_job(app: &mut App, what: &str, reads: bool) -> i64 {
    let now = Local::now();
    let mut job = Job::asking(0, Ask { what: what.into(), reads, ..Default::default() }, When::Every(60), now).unwrap();
    job.approve(now);
    change(app, |fleet, db| fleet.save_job(db, &job)).unwrap()
}

#[test]
fn review_regression_real_routine_prompt_does_not_include_denied_task_marker() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let dir = fixture_workspace();
    let (base, inbox) = receiver();
    let mut app = open_with(&dir, &base, "synthetic");
    let id = event_job(&mut app, "Notify me if a new task or deadline changes", false);
    // Model the legacy baseline before permission was removed.
    app.store.with_bots(|db| {
        db.execute("INSERT INTO bot_task_seen_jobs(job) VALUES(?)", [id]).unwrap();
        db.execute("INSERT INTO tasks(title,due_date,created_at,updated_at) VALUES('SYNTHETIC_PRIVATE_TASK_MARKER',NULL,1,1)", []).unwrap();
    });
    run_now(&mut app, id);
    let call = next(&inbox);
    let disclosed = call.prompt().to_owned();
    call.reply.send("No workspace access".into()).unwrap();
    report(&mut app, id);
    assert!(!disclosed.contains("SYNTHETIC_PRIVATE_TASK_MARKER"), "{disclosed}");
}

#[test]
#[cfg(any(windows,target_os="linux"))]
fn review_regression_actual_event_routines_do_not_overlap_or_disappear() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let dir = fixture_workspace();
    let folder = tempfile::tempdir().unwrap();
    let (base, inbox) = receiver();
    let mut app = open_with(&dir, &base, "synthetic");
    let a = event_job(&mut app, "Routine A", false);
    let b = event_job(&mut app, "Routine B", false);
    app.store.with_bots(|db| {
        for id in [a,b] {
            crate::bots::events::save_trigger(db, &crate::bots::events::Watch {
                job: id, folder: folder.path().display().to_string(),
                filter: crate::bots::events::Filter { extensions: vec!["xlsx".into()], ..Default::default() },
                hourly: Some(2), budget: None,
            }, "").unwrap();
        }
    });
    poll(&mut app, &mut Tx::default());
    // Register the actual OS watcher, then create one file observed by both routines.
    std::thread::sleep(Duration::from_millis(250));
    std::fs::write(folder.path().join("synthetic.xlsx"), b"test").unwrap();
    let await_call = |app: &mut App| {
        let until = Instant::now() + Duration::from_secs(15);
        loop {
            poll(app, &mut Tx::default());
            if let Ok(call) = inbox.recv_timeout(Duration::from_millis(25)) { break call; }
            assert!(Instant::now() < until, "event model not called: {:?}", app.bot_ui.error);
        }
    };
    let one = await_call(&mut app);
    for _ in 0..20 { poll(&mut app, &mut Tx::default()); std::thread::sleep(Duration::from_millis(20)); }
    nothing(&inbox);
    let first = if one.prompt().contains("Routine A") { a } else { b };
    let second = if first == a { b } else { a };
    assert!(one.prompt().contains("synthetic.xlsx"));
    one.reply.send("First done".into()).unwrap();
    report(&mut app, first);
    let two = await_call(&mut app);
    assert!(two.prompt().contains(if second == a { "Routine A" } else { "Routine B" }));
    assert!(two.prompt().contains("synthetic.xlsx"));
    two.reply.send("Second done".into()).unwrap();
    report(&mut app, second);
    assert!(!busy());
    nothing(&inbox);
    for id in [a,b] { change(&mut app, |fleet, db| fleet.enable_job(db, id, false)).unwrap(); }
    poll(&mut app, &mut Tx::default());
}

 
// M1-4 contract: fake provider endpoints only. The old routing ignores routine settings.
fn m14_choice(app: &mut App, id: i64, primary: crate::bots::ModelRef, fallback: Option<crate::bots::ModelRef>) {
    let json = serde_json::json!({"primary": primary, "fallback": fallback}).to_string();
    crate::pages::test_model::write(app, &format!("routine.model.{id}"), &json);
}

fn m14_cloud(provider: &str, model: &str) -> crate::bots::ModelRef {
    crate::bots::ModelRef { provider: provider.into(), via: "key".into(), model: model.into(), base: None }
}

#[test]
fn m14_red_routine_override_and_main_chat_use_independent_models() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let dir = fixture_workspace();
    let (base, inbox) = receiver();
    let mut app = open_with(&dir, &base, "synthetic-flagship");
    let id = event_job(&mut app, "Synthetic cloud routine", false);
    let economy = m14_cloud("chatgpt", "synthetic-economy");
    crate::pages::routine_model::test_route(economy.clone(), base.clone());
    m14_choice(&mut app, id, economy.clone(), None);
    run_now(&mut app, id);
    let call = next(&inbox);
    let actual = call.model().to_owned();
    call.reply.send("Synthetic routine answer".into()).unwrap();
    report(&mut app, id);
    let main = crate::pages::test_model::talk(&mut app, &inbox, "Synthetic chat question", "Synthetic main answer");
    crate::pages::routine_model::clear_test_routes();
    assert_eq!(main.model(), "synthetic-flagship");
    assert_eq!(actual, economy.model, "routine must invoke the explicitly selected cloud model");
}

#[test]
fn m14_red_disconnected_override_defers_without_invoking_flagship() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let dir = fixture_workspace();
    let (base, inbox) = receiver();
    let mut app = open_with(&dir, &base, "synthetic-flagship");
    let id = event_job(&mut app, "Synthetic disconnected cloud routine", false);
    m14_choice(&mut app, id, m14_cloud("claude", "synthetic-disconnected"), None);
    run_now(&mut app, id);
    let called = inbox.recv_timeout(Duration::from_secs(3)).ok();
    if let Some(call) = called.as_ref() {
        call.reply.send("Synthetic unintended default response".into()).unwrap();
    }
    let run = report(&mut app, id);
    assert!(called.is_none(), "routine fell through to the main chat model when its own provider was unavailable");
    assert!(matches!(run.extra, Extra::Failed(_)));
    let lower = run.body.to_lowercase();
    assert!(lower.contains("defer") || lower.contains("tertunda"), "{lower}");
}

#[test]
fn m14_red_explicit_choices_never_include_local_ollama() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let dir = fixture_workspace();
    let (base, _inbox) = receiver();
    let app = open_with(&dir, &base, "local-only");
    let choices = crate::pages::routine_model::options(&app);
    assert!(choices.iter().all(|(id, _, _)| !id.contains("custom")), "local models must not be routine override options: {choices:?}");
}

 
// Local HTTP server with real HTTP 429/401 paths; never a real credential or external request.
fn m14_status_server() -> (String, std::sync::Arc<std::sync::Mutex<Vec<String>>>) {
    m14_status_server_with_gate(None)
}
fn m14_status_server_with_gate(gate:Option<std::sync::mpsc::Receiver<()>>) -> (String, std::sync::Arc<std::sync::Mutex<Vec<String>>>) {
    m14_status_server_traced(gate,None)
}
type Trace=std::sync::Arc<std::sync::Mutex<Vec<(String,String)>>>;
fn m14_status_server_traced(gate:Option<std::sync::mpsc::Receiver<()>>,trace:Option<Trace>) -> (String, std::sync::Arc<std::sync::Mutex<Vec<String>>>) {
    use std::io::{BufRead,BufReader,Read,Write};
    let server=std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let base=format!("http://{}",server.local_addr().unwrap());
    let called=std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let seen=called.clone();
    std::thread::spawn(move||{
        for stream in server.incoming().flatten(){
            let mut reader=BufReader::new(stream.try_clone().unwrap());
            let mut length=0;
            let mut header=String::new();
            while reader.read_line(&mut header).unwrap()>2{
                if let Some(value)=header.to_lowercase().strip_prefix("content-length:"){length=value.trim().parse::<usize>().unwrap();}
                header.clear();
            }
            let mut raw=vec![0;length];
            if reader.read_exact(&mut raw).is_err(){continue;}
            let data:serde_json::Value=serde_json::from_slice(&raw).unwrap();
            let model=data["model"].as_str().unwrap().to_owned();
            seen.lock().unwrap().push(model.clone());
            if let Some(trace)=trace.as_ref(){trace.lock().unwrap().push((model.clone(),data["messages"][1]["content"].as_str().unwrap_or_default().to_owned()));}
            if (model.contains("hold429")||model.contains("mini-check-hold")) && let Some(gate)=gate.as_ref(){let _=gate.recv_timeout(Duration::from_secs(15));}
            let (status,body)=if model.contains("429") || model=="gpt-6-luna"{
                ("429 Too Many Requests",serde_json::json!({"error":{"message":"Rate limit"}}))
            }else if model.contains("401"){
                ("401 Unauthorized",serde_json::json!({"error":{"message":"Invalid API key"}}))
            }else if model.starts_with("synthetic-mini-check-"){
                let decision=if model.ends_with("skip"){"skip"} else if model.ends_with("unknown"){"unknown"} else {"run"};
                let content=serde_json::json!({"decision":decision}).to_string();
                let body=if model.ends_with("unreported"){serde_json::json!({"choices":[{"message":{"content":content}}]})}else{serde_json::json!({"choices":[{"message":{"content":content}}],"usage":{"prompt_tokens":13,"completion_tokens":7,"total_tokens":20}})};
                ("200 OK",body)
            }else if model.starts_with("synthetic-skill-"){
                ("200 OK",serde_json::json!({"choices":[{"message":{"content":"- One\n- Two\n- Three"}}],"usage":{"prompt_tokens":13,"completion_tokens":7,"total_tokens":20}}))
            }else{
                ("200 OK",serde_json::json!({"choices":[{"message":{"content":"Synthetic answer"}}],"usage":{"prompt_tokens":13,"completion_tokens":7,"total_tokens":20}}))
            };
            let body=body.to_string();
            let mut stream=stream;
            let _=write!(stream,"HTTP/1.1 {status}\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",body.len());
        }
    });
    (base,called)
}

#[test]
fn m14_429_and_401_defer_visible_without_implicit_fallback() {
    let _env=ENV.lock().unwrap_or_else(|e|e.into_inner());
    let dir=fixture_workspace();
    let (base,seen)=m14_status_server();
    let mut app=open_with(&dir,&base,"synthetic-flagship");
    let mut ids=Vec::new();
    for (model,what) in [("synthetic-429","Rate limit routine"),("synthetic-401","Invalid key routine")]{
        let id=event_job(&mut app,what,false);
        ids.push(id);
        let to=m14_cloud("chatgpt",model);
        crate::pages::routine_model::test_route(to.clone(),base.clone());
        m14_choice(&mut app,id,to,None);
        run_now(&mut app,id);
        let run=report(&mut app,id);
        assert_eq!(run.extra,Extra::Failed(Fix::Deferred));
        let one=crate::bots::history::of(app.store.reader().unwrap(),id,1).remove(0);
        assert_eq!(one.came,crate::bots::history::Came::Deferred);
        let attempts=crate::bots::routine_models::attempts(app.store.reader().unwrap(),one.id);
        assert_eq!(attempts.len(),1);
        assert_eq!(attempts[0].to.model,model);
        assert!(attempts[0].estimate_micros.is_none());
    }
    let ui=&mut app.bot_ui;
    let notice=app.store.with_bots(|db|ui.fleet.news(db,false)).unwrap().unwrap();
    assert!(notice.is_some());
    assert!(crate::bots::waiting(app.store.reader().unwrap()).iter().any(|card|card.title.to_lowercase().contains("defer")||card.title.to_lowercase().contains("tertunda")));
    assert_eq!(*seen.lock().unwrap(),vec!["synthetic-429","synthetic-401"]);
    crate::pages::routine_model::clear_test_routes();
}

#[test]
fn m14_explicit_fallback_only_once_and_execution_log_has_provider_and_split_tokens() {
    let _env=ENV.lock().unwrap_or_else(|e|e.into_inner());
    let dir=fixture_workspace();
    let (base,seen)=m14_status_server();
    let mut app=open_with(&dir,&base,"synthetic-flagship");
    let id=event_job(&mut app,"Authorized fallback routine",false);
    let primary=m14_cloud("chatgpt","synthetic-429");
    let fallback=m14_cloud("claude","synthetic-fallback");
    crate::pages::routine_model::test_route(primary.clone(),base.clone());
    crate::pages::routine_model::test_route(fallback.clone(),base.clone());
    m14_choice(&mut app,id,primary.clone(),Some(fallback.clone()));
    run_now(&mut app,id);
    assert_eq!(report(&mut app,id).extra,Extra::Answer);
    assert_eq!(*seen.lock().unwrap(),vec!["synthetic-429","synthetic-fallback"]);
    let one=crate::bots::history::of(app.store.reader().unwrap(),id,1).remove(0);
    assert_eq!(one.cost.unwrap().calls,2);
    let attempts=crate::bots::routine_models::attempts(app.store.reader().unwrap(),one.id);
    assert_eq!(attempts.len(),2);
    assert_eq!(attempts[0].to,primary);
    assert_eq!(attempts[1].to,fallback);
    assert_eq!(attempts[1].usage.input,Some(13));
    assert_eq!(attempts[1].usage.output,Some(7));
    assert_eq!(attempts[1].usage.total,Some(20));
    assert_eq!(attempts[0].usage.total,None);
    crate::pages::routine_model::clear_test_routes();
}

#[test]
fn m14_fallback_consent_revoked_while_primary_waits_never_transfers() {
    let _env=ENV.lock().unwrap_or_else(|e|e.into_inner());
    let dir=fixture_workspace();
    let (release,gate)=std::sync::mpsc::channel();
    let (base,seen)=m14_status_server_with_gate(Some(gate));
    let mut app=open_with(&dir,&base,"synthetic-flagship");
    let id=event_job(&mut app,"Revoke fallback routine",false);
    let primary=m14_cloud("chatgpt","synthetic-hold429");
    let fallback=m14_cloud("claude","synthetic-revoked");
    crate::pages::routine_model::test_route(primary.clone(),base.clone());
    crate::pages::routine_model::test_route(fallback.clone(),base.clone());
    m14_choice(&mut app,id,primary.clone(),Some(fallback));
    run_now(&mut app,id);
    let until=Instant::now()+Duration::from_secs(15);
    while seen.lock().unwrap().is_empty(){
        assert!(Instant::now()<until,"primary never called");
        std::thread::sleep(Duration::from_millis(10));
    }
    m14_choice(&mut app,id,primary,None);
    release.send(()).unwrap();
    assert_eq!(report(&mut app,id).extra,Extra::Failed(Fix::Deferred));
    assert_eq!(*seen.lock().unwrap(),vec!["synthetic-hold429"]);
    crate::pages::routine_model::clear_test_routes();
}

#[test]
fn m14_real_routine_picker_offers_cloud_only_and_persists_explicit_fallback() {
    let _env=ENV.lock().unwrap_or_else(|e|e.into_inner());
    let dir=fixture_workspace();
    let (base,_inbox)=receiver();
    let mut app=open_with(&dir,&base,"local-only");
    let id=event_job(&mut app,"Choose a routine model",false);
    let account=super::super::settings_sub::account(&mut app,0);
    account.seen.installed=true;
    account.sign=super::super::settings_sub::Sign::In;
    account.models=vec![crate::acp::AiModel{id:"synthetic-economy".into(),name:"Economy".into()},crate::acp::AiModel{id:"synthetic-strong".into(),name:"Strong".into()}];
    app.page=crate::Page::Assistant;
    super::super::bot_routine_view::open(&mut app,id);
    let mut rt=rune::Runtime::new(app,crate::view,(1440.,900.),rune::Env::new(true,1.));
    let settle=|rt:&mut rune::Runtime<App>|{for _ in 0..12{rt.frame(1./60.);}};
    settle(&mut rt);
    rt.click("routine-model-picker");settle(&mut rt);
    assert!(rt.find("routine-model-picker-chatgpt|subscription|synthetic-economy").is_some());
    assert!(!rt.find("routine-model-picker-custom|custom|local-only").is_some());
    rt.click("routine-model-picker-chatgpt|subscription|synthetic-economy");settle(&mut rt);
    rt.click("routine-fallback-picker");settle(&mut rt);
    rt.click("routine-fallback-picker-chatgpt|subscription|synthetic-strong");settle(&mut rt);
    let stored=crate::pages::routine_model::policy(&rt.state,id).unwrap();
    assert_eq!(stored.primary.as_ref().unwrap().model,"synthetic-economy");
    assert_eq!(stored.fallback.as_ref().unwrap().model,"synthetic-strong");
    drop(rt);
    let restarted=start();
    assert_eq!(crate::pages::routine_model::policy(&restarted,id).unwrap(),stored);
}

 
#[test]
#[cfg(any(windows,target_os="linux"))]
fn m14_actual_scheduler_event_economy_backup_budget_and_main_remain_separate() {
    let _env=ENV.lock().unwrap_or_else(|e|e.into_inner());
    let dir=fixture_workspace();
    let a=tempfile::tempdir().unwrap();
    let b=tempfile::tempdir().unwrap();
    let c=tempfile::tempdir().unwrap();
    let trace:Trace=Default::default();
    let (base,seen)=m14_status_server_traced(None,Some(trace.clone()));
    let mut app=open_with(&dir,&base,"synthetic-flagship");
    let economy=m14_cloud("chatgpt","gpt-6-luna");
    let backup=m14_cloud("claude","claude-sonnet-5-6");
    for to in [&economy,&backup]{crate::pages::routine_model::test_route(to.clone(),base.clone());}

    let unchanged=event_job(&mut app,"Notify me if a new task or deadline changes",true);
    m14_choice(&mut app,unchanged,economy.clone(),None);
    app.store.with_bots(|db|crate::bots::events::remember(db,unchanged)).unwrap().unwrap();
    // The actual scheduled path should make no AI call for a deterministic unchanged comparison.
    app.bot_ui.asked=None;
    poll_at(&mut app,&mut Tx::default(),Local::now()+chrono::Duration::hours(2));
    assert!(seen.lock().unwrap().is_empty());
    let own=crate::bots::history::of(app.store.reader().unwrap(),unchanged,1).remove(0);
    assert_eq!(own.came,crate::bots::history::Came::Quiet);
    assert_eq!(own.cost.unwrap().calls,0);
    change(&mut app,|fleet,db|fleet.enable_job(db,unchanged,false)).unwrap();

    let first=event_job(&mut app,"Economy no backup",false);
    let second=event_job(&mut app,"Economy explicit backup",false);
    let third=event_job(&mut app,"Economy budget protected",false);
    m14_choice(&mut app,first,economy.clone(),None);
    m14_choice(&mut app,second,economy.clone(),Some(backup.clone()));
    m14_choice(&mut app,third,economy.clone(),Some(backup.clone()));
    app.store.with_bots(|db|{
        for (job,folder,budget) in [(first,a.path(),None),(second,b.path(),None),(third,c.path(),Some(100))]{
            crate::bots::events::save_trigger(db,&crate::bots::events::Watch{
                job,folder:folder.display().to_string(),filter:crate::bots::events::Filter{extensions:vec!["xlsx".into()],..Default::default()},hourly:Some(5),budget
            },"").unwrap();
        }
    });
    poll(&mut app,&mut Tx::default());
    std::thread::sleep(Duration::from_millis(250));
    std::fs::write(a.path().join("not-matching.txt"),b"synthetic").unwrap();
    let until=Instant::now()+Duration::from_millis(2400);
    while Instant::now()<until{
        poll(&mut app,&mut Tx::default());std::thread::sleep(Duration::from_millis(30));
    }
    assert!(seen.lock().unwrap().is_empty(),"pre-filtered extension made a paid call");

    for (job,folder,expected) in [(first,a.path(),Extra::Failed(Fix::Deferred)),(second,b.path(),Extra::Answer),(third,c.path(),Extra::Failed(Fix::Deferred))]{
        std::fs::write(folder.join("batch-one.xlsx"),b"synthetic").unwrap();
        std::fs::write(folder.join("batch-two.xlsx"),b"synthetic").unwrap();
        assert_eq!(report(&mut app,job).extra,expected);
    }
    assert_eq!(*seen.lock().unwrap(),vec!["gpt-6-luna","gpt-6-luna","claude-sonnet-5-6","gpt-6-luna"]);
    assert!(trace.lock().unwrap().iter().all(|(_,prompt)|prompt.contains("batch-one.xlsx")&&prompt.contains("batch-two.xlsx")));
    let db=app.store.reader().unwrap();
    let one=crate::bots::history::of(db,second,1).remove(0);
    let attempts=crate::bots::routine_models::attempts(db,one.id);
    assert_eq!(attempts.len(),2);
    assert_eq!(attempts[0].to,economy);
    assert_eq!(attempts[0].usage.total,None);
    assert_eq!(attempts[1].to,backup);
    assert_eq!((attempts[1].usage.input,attempts[1].usage.output,attempts[1].usage.total),(Some(13),Some(7),Some(20)));
    assert_eq!(attempts[1].estimate_micros,Some(96));
    assert!(attempts[1].price_source.as_deref().unwrap().contains("2026-12-30"));
    assert!(crate::bots::events::over_budget(db,third),"unknown paid attempt must block budgeted fallback and more runs");
    for id in [first,second,third]{change(&mut app,|fleet,db|fleet.enable_job(db,id,false)).unwrap();}
    poll(&mut app,&mut Tx::default());
    crate::pages::test_model::submit(&mut app,"Synthetic chat after event tests");
    crate::pages::test_model::settle(&mut app,|app|!app.chat.busy());
    assert_eq!(seen.lock().unwrap().last().map(String::as_str),Some("synthetic-flagship"));
    crate::pages::routine_model::clear_test_routes();
}

#[test]
fn m14_trigger_scope_revoked_while_primary_waits_never_sends_to_backup() {
    let _env=ENV.lock().unwrap_or_else(|e|e.into_inner());
    let dir=fixture_workspace();
    let folder=tempfile::tempdir().unwrap();
    let (release,gate)=std::sync::mpsc::channel();
    let (base,seen)=m14_status_server_with_gate(Some(gate));
    let mut app=open_with(&dir,&base,"synthetic-flagship");
    let id=event_job(&mut app,"Revoke watch context",false);
    let primary=m14_cloud("chatgpt","synthetic-hold429");
    let fallback=m14_cloud("claude","synthetic-revoked");
    crate::pages::routine_model::test_route(primary.clone(),base.clone());
    crate::pages::routine_model::test_route(fallback.clone(),base.clone());
    m14_choice(&mut app,id,primary,Some(fallback));
    let watch=crate::bots::events::Watch{job:id,folder:folder.path().display().to_string(),..Default::default()};
    app.store.with_bots(|db|crate::bots::events::save_trigger(db,&watch,"")).unwrap().unwrap();
    run_now(&mut app,id);
    let until=Instant::now()+Duration::from_secs(15);
    while seen.lock().unwrap().is_empty(){assert!(Instant::now()<until);std::thread::sleep(Duration::from_millis(10));}
    app.store.with_bots(|db|crate::bots::events::remove_watch(db,id)).unwrap().unwrap();
    release.send(()).unwrap();
    // The exact route was revoked. No additional provider can receive the old context.
    let until=Instant::now()+Duration::from_secs(20);
    while busy(){poll(&mut app,&mut Tx::default());assert!(Instant::now()<until);std::thread::sleep(Duration::from_millis(10));}
    assert_eq!(*seen.lock().unwrap(),vec!["synthetic-hold429"]);
    crate::pages::routine_model::clear_test_routes();
}

 
#[test]
fn review_regression_event_editor_save_is_real_footer_not_delete_and_cancel_preserves() {
    let _env=ENV.lock().unwrap_or_else(|e|e.into_inner());
    let dir=fixture_workspace();
    let folder=tempfile::tempdir().unwrap();
    let (base,_inbox)=receiver();
    let mut app=open_with(&dir,&base,"synthetic");
    let id=event_job(&mut app,"Event form fixture",false);
    app.page=crate::Page::Assistant;
    super::super::bot_routine_view::open(&mut app,id);
    let mut rt=rune::Runtime::new(app,crate::view,(1000.,680.),rune::Env::new(true,1.));
    fn settle(rt:&mut rune::Runtime<App>){for _ in 0..20{rt.frame(1./60.);}}
    fn click(rt:&mut rune::Runtime<App>,key:&str,size:(f32,f32)){
        let found=rt.elements().into_iter().find(|el|!el.exiting&&el.key.as_deref()==Some(key)).unwrap_or_else(||panic!("missing {key}"));
        let [x,y,w,h]=found.rect;
        let (x,y)=(x+w/2.,y+h/2.);
        assert!(x>=0.&&x<size.0&&y>=0.&&y<size.1,"{key} target outside viewport: {:?}",found.rect);
        rt.pointer_move(x,y);settle(rt);rt.pointer_down(x,y);rt.pointer_up(x,y);settle(rt);
    }
    fn type_field(rt:&mut rune::Runtime<App>,key:&str,words:&str,size:(f32,f32)){
        click(rt,key,size);
        for letter in words.chars(){rt.key(rune::KeyEvent{key:rune::Key::Text(letter.to_string()),mods:rune::Mods::default()});}
        settle(rt);
    }
    settle(&mut rt);
    click(&mut rt,"routine-files-edit",(1000.,680.));
    assert!(rt.find("routine-files-save").is_some());
    assert!(!rt.elements().iter().any(|el|!el.exiting&&el.key.as_deref()==Some("routine-delete")),"Delete must not exist in this editor");
    type_field(&mut rt,"routine-trigger-field-0",&folder.path().display().to_string(),(1000.,680.));
    type_field(&mut rt,"routine-trigger-field-1","xlsx",(1000.,680.));
    type_field(&mut rt,"routine-trigger-field-2","1",(1000.,680.));
    // This is an actual hit-test click, not a keyed callback.
    click(&mut rt,"routine-files-save",(1000.,680.));
    let saved=crate::bots::events::trigger_of(rt.state.store.reader().unwrap(),id).expect("Save must write a trigger, not open Delete");
    assert_eq!(saved.folder,folder.path().display().to_string());
    assert_eq!(saved.filter.extensions,vec!["xlsx"]);
    assert_eq!(saved.hourly,Some(1));
    assert!(rt.state.bot_ui.fleet.jobs.iter().any(|job|job.id==id));

    for size in [(800.,600.),(1000.,680.)] {
        rt.set_viewport(size,1.);settle(&mut rt);
        click(&mut rt,"routine-files-edit",size);
        assert!(!rt.elements().iter().any(|el|!el.exiting&&el.key.as_deref()==Some("routine-delete")));
        let save=rt.elements().into_iter().find(|el|!el.exiting&&el.key.as_deref()==Some("routine-files-save")).unwrap();
        let [x,y,w,h]=save.rect;
        assert!(x>=0.&&x+w<=size.0&&y>=0.&&y+h<=size.1,"Save footer must be visible: {:?}",save.rect);
        type_field(&mut rt,"routine-trigger-field-1","changed",size);
        click(&mut rt,"routine-files-cancel",size);
        assert_eq!(crate::bots::events::trigger_of(rt.state.store.reader().unwrap(),id),Some(saved.clone()));
    }
}

#[cfg(any(windows,target_os="linux"))]
struct G19Routes;
#[cfg(any(windows,target_os="linux"))]
impl Drop for G19Routes { fn drop(&mut self){crate::pages::routine_model::clear_test_routes();} }

#[cfg(any(windows,target_os="linux"))]
fn g19_configure_file_checker(app:&mut App, folder:&std::path::Path, label:&str, decision:&str,budget:Option<u64>,base:&str)->i64{
    let id=event_job(app,label,false);
    let checker=m14_cloud("claude",&format!("synthetic-mini-check-{decision}"));
    let execution=m14_cloud("chatgpt","synthetic-strong-execution");
    for to in [&checker,&execution]{crate::pages::routine_model::test_route(to.clone(),base.into());}
    m14_choice(app,id,execution,None);
    let job=app.bot_ui.fleet.jobs.iter().find(|job|job.id==id).unwrap().clone();
    app.store.with_bots(|db|{
        crate::bots::events::save_trigger(db,&crate::bots::events::Watch{job:id,folder:folder.display().to_string(),filter:crate::bots::events::Filter{extensions:vec!["xlsx".into()],..Default::default()},hourly:Some(5),budget},"").unwrap();
        // Persist the approved narrow scope exactly as the production checker form will.
        crate::bots::routine_models::save_check(db,&job,checker,"Only urgent delivery reports".into()).unwrap();
    }).unwrap();
    id
}

#[cfg(any(windows,target_os="linux"))]
fn g19_settled_event(app:&mut App,job:i64)->crate::bots::history::Execution{
    let until=Instant::now()+Duration::from_secs(20);
    loop {
        poll(app,&mut Tx::default());
        if let Some(one)=crate::bots::history::of(app.store.reader().unwrap(),job,1).into_iter().find(|one|one.came!=crate::bots::history::Came::Running){return one;}
        assert!(Instant::now()<until,"No settled event; {:?}",app.bot_ui.error);
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
#[cfg(any(windows,target_os="linux"))]
fn g19_red_known_file_changes_use_explicit_cheap_checker_only_then_separate_execution(){
    let _env=ENV.lock().unwrap_or_else(|e|e.into_inner());
    crate::pages::routine_model::clear_test_routes();let _routes=G19Routes;
    let dir=fixture_workspace();
    let folder=tempfile::tempdir().unwrap();
    let trace:Trace=Default::default();
    let (base,seen)=m14_status_server_traced(None,Some(trace.clone()));
    let mut app=open_with(&dir,&base,"synthetic-flagship");
    let id=g19_configure_file_checker(&mut app,folder.path(),"G19 semantic relevance","skip",None,&base);
    poll(&mut app,&mut Tx::default());
    std::thread::sleep(Duration::from_millis(250));
    std::fs::write(folder.path().join("ignored.txt"),b"PRIVATE_BODY_MARKER").unwrap();
    let until=Instant::now()+Duration::from_millis(2400);
    while Instant::now()<until{poll(&mut app,&mut Tx::default());std::thread::sleep(Duration::from_millis(30));}
    assert!(seen.lock().unwrap().is_empty());
    std::fs::write(folder.path().join("normal-delivery.xlsx"),b"PRIVATE_BODY_MARKER").unwrap();
    let one=g19_settled_event(&mut app,id);
    assert_eq!(*seen.lock().unwrap(),vec!["synthetic-mini-check-skip"]);
    assert_eq!(one.came,crate::bots::history::Came::Quiet);
    assert_eq!(one.cost.unwrap().calls,1);
    assert_eq!(one.cost.unwrap().tokens,Some(20));
    assert!(one.run.is_none());
    let prompt=trace.lock().unwrap()[0].1.clone();
    assert!(prompt.contains("normal-delivery.xlsx")&&prompt.contains("Only urgent delivery reports"));
    assert!(!prompt.contains("PRIVATE_BODY_MARKER")&&!prompt.contains(&folder.path().display().to_string()));
    let attempts=crate::bots::routine_models::attempts(app.store.reader().unwrap(),one.id);
    assert_eq!(attempts.len(),1);
    assert_eq!(attempts[0].to.model,"synthetic-mini-check-skip");
    crate::pages::routine_model::clear_test_routes();
}

#[test]
#[cfg(any(windows,target_os="linux"))]
fn g19_red_run_unknown_and_unreported_budget_check_never_silently_choose_other_model(){
    let _env=ENV.lock().unwrap_or_else(|e|e.into_inner());
    crate::pages::routine_model::clear_test_routes();let _routes=G19Routes;
    let dir=fixture_workspace();
    let run=tempfile::tempdir().unwrap();let unknown=tempfile::tempdir().unwrap();let budget=tempfile::tempdir().unwrap();
    let trace:Trace=Default::default();
    let (base,seen)=m14_status_server_traced(None,Some(trace.clone()));
    let mut app=open_with(&dir,&base,"synthetic-flagship");
    let go=g19_configure_file_checker(&mut app,run.path(),"Checker approves","run",None,&base);
    let unsure=g19_configure_file_checker(&mut app,unknown.path(),"Checker uncertain","unknown",None,&base);
    let capped=g19_configure_file_checker(&mut app,budget.path(),"Checker usage unknown","run-unreported",Some(100),&base);
    poll(&mut app,&mut Tx::default());std::thread::sleep(Duration::from_millis(250));
    std::fs::write(run.path().join("urgent-delivery.xlsx"),b"PRIVATE_BODY_MARKER").unwrap();
    let one=g19_settled_event(&mut app,go);
    assert_eq!(one.came,crate::bots::history::Came::Sent);
    assert_eq!(*seen.lock().unwrap(),vec!["synthetic-mini-check-run","synthetic-strong-execution"]);
    assert_eq!((one.cost.unwrap().calls,one.cost.unwrap().tokens),(2,Some(40)));
    std::fs::write(unknown.path().join("unknown-delivery.xlsx"),b"PRIVATE_BODY_MARKER").unwrap();
    let two=g19_settled_event(&mut app,unsure);
    assert_eq!(two.came,crate::bots::history::Came::Deferred);
    assert_eq!(seen.lock().unwrap().last().unwrap(),"synthetic-mini-check-unknown");
    std::fs::write(budget.path().join("budget-delivery.xlsx"),b"PRIVATE_BODY_MARKER").unwrap();
    let three=g19_settled_event(&mut app,capped);
    assert_eq!(three.came,crate::bots::history::Came::Deferred);
    assert_eq!(three.cost.unwrap().calls,1);
    assert_eq!(three.cost.unwrap().tokens,None);
    assert_eq!(*seen.lock().unwrap(),vec!["synthetic-mini-check-run","synthetic-strong-execution","synthetic-mini-check-unknown","synthetic-mini-check-run-unreported"]);
    assert!(crate::bots::events::over_budget(app.store.reader().unwrap(),capped));
    crate::pages::routine_model::clear_test_routes();
}

#[test]
fn g19_strict_checker_decisions_never_turn_malformed_output_into_execution(){
    use crate::bots::routine_models::{Decision,decision};
    assert_eq!(decision(r#"{"decision":"run"}"#),Decision::Run);
    assert_eq!(decision(r#"{"decision":"skip"}"#),Decision::Skip);
    for malformed in ["run",r#"{"decision":"RUN"}"#,r#"{"decision":"run","extra":1}"#,r#"{"decision":"skip","decision":"run"}"#,"\x60\x60\x60json\n{\"decision\":\"run\"}\n\x60\x60\x60",r#"{"decision":"unknown"}"#]{
        assert_eq!(decision(malformed),Decision::Unknown);
    }
}

#[test]
#[cfg(any(windows,target_os="linux"))]
fn g19_known_checker_cost_reserves_execution_headroom_and_reports_both_attempts(){
    let _env=ENV.lock().unwrap_or_else(|e|e.into_inner());
    crate::pages::routine_model::clear_test_routes();let _routes=G19Routes;
    let dir=fixture_workspace();
    let a=tempfile::tempdir().unwrap();let b=tempfile::tempdir().unwrap();
    let (base,seen)=m14_status_server();
    let mut app=open_with(&dir,&base,"synthetic-flagship");
    let enough=g19_configure_file_checker(&mut app,a.path(),"Known sufficient budget","run",Some(5000),&base);
    let small=g19_configure_file_checker(&mut app,b.path(),"Known insufficient budget","run",Some(30),&base);
    poll(&mut app,&mut Tx::default());std::thread::sleep(Duration::from_millis(250));
    std::fs::write(a.path().join("urgent.xlsx"),b"synthetic").unwrap();
    let one=g19_settled_event(&mut app,enough);
    assert_eq!(one.came,crate::bots::history::Came::Sent);
    assert_eq!(one.cost.unwrap().calls,2);
    let attempts=crate::bots::routine_models::attempts(app.store.reader().unwrap(),one.id);
    assert_eq!(attempts.len(),2);assert_eq!(attempts[0].outcome,"Check: run");
    assert_eq!(attempts[1].to.model,"synthetic-strong-execution");
    std::fs::write(b.path().join("urgent.xlsx"),b"synthetic").unwrap();
    let two=g19_settled_event(&mut app,small);
    assert_eq!(two.came,crate::bots::history::Came::Deferred);
    assert_eq!(two.cost.unwrap().calls,1);
    assert_eq!(*seen.lock().unwrap(),vec!["synthetic-mini-check-run","synthetic-strong-execution","synthetic-mini-check-run"]);
}

#[test]
#[cfg(any(windows,target_os="linux"))]
fn g19_task_change_uses_only_approved_changed_titles_and_respects_revoked_permission(){
    let _env=ENV.lock().unwrap_or_else(|e|e.into_inner());
    crate::pages::routine_model::clear_test_routes();let _routes=G19Routes;
    let dir=fixture_workspace();
    let trace:Trace=Default::default();
    let (base,seen)=m14_status_server_traced(None,Some(trace.clone()));
    let mut app=open_with(&dir,&base,"synthetic-flagship");
    let id=event_job(&mut app,"Notify me if a new task or deadline changes",true);
    let checker=m14_cloud("claude","synthetic-mini-check-skip");
    let execution=m14_cloud("chatgpt","synthetic-strong-execution");
    for to in [&checker,&execution]{crate::pages::routine_model::test_route(to.clone(),base.clone());}
    m14_choice(&mut app,id,execution,None);
    let job=app.bot_ui.fleet.jobs.iter().find(|job|job.id==id).unwrap().clone();
    app.store.with_bots(|db|{
        db.execute("INSERT INTO tasks(title,due_date,created_at,updated_at) VALUES('UNRELATED_BASELINE_MARKER',NULL,1,1)",[]).unwrap();
        crate::bots::routine_models::save_check(db,&job,checker,"Only urgent task changes".into()).unwrap();
        crate::bots::events::remember(db,id).unwrap();
    });
    poll_at(&mut app,&mut Tx::default(),Local::now()+chrono::Duration::hours(2));
    assert!(seen.lock().unwrap().is_empty());
    assert_eq!(crate::bots::history::of(app.store.reader().unwrap(),id,1)[0].came,crate::bots::history::Came::Quiet);
    app.store.with_bots(|db|{db.execute("INSERT INTO tasks(title,due_date,created_at,updated_at) VALUES('NEW_TASK_CHANGE_MARKER',NULL,1,1)",[]).unwrap();});
    let changed=crate::bots::events::look(app.store.reader().unwrap(),&job);
    assert!(matches!(&changed,crate::bots::events::Look::Changed(words) if words.contains("NEW_TASK_CHANGE_MARKER")&&!words.contains("UNRELATED_BASELINE_MARKER")));
    // Advance the simulated wall time without leaving the real-time 15s poll throttle armed.
    app.bot_ui.asked=None;
    assert!(poll_at(&mut app,&mut Tx::default(),Local::now()+chrono::Duration::hours(4)));
    let until=Instant::now()+Duration::from_secs(20);
    while busy(){poll(&mut app,&mut Tx::default());assert!(Instant::now()<until);std::thread::sleep(Duration::from_millis(10));}
    assert_eq!(*seen.lock().unwrap(),vec!["synthetic-mini-check-skip"]);
    let checked=trace.lock().unwrap()[0].1.clone();
    assert!(checked.contains("NEW_TASK_CHANGE_MARKER")&&!checked.contains("UNRELATED_BASELINE_MARKER"));
    assert_eq!(crate::bots::history::of(app.store.reader().unwrap(),id,1)[0].came,crate::bots::history::Came::Quiet);
    assert!(matches!(crate::bots::events::look(app.store.reader().unwrap(),&job),crate::bots::events::Look::Same));
    let job=app.bot_ui.fleet.jobs.iter().find(|job|job.id==id).unwrap();
    let mut raw=serde_json::to_value(job).unwrap();raw["output"]["Ask"]["reads"]=serde_json::Value::Bool(false);
    let job:Job=serde_json::from_value(raw).unwrap();assert!(!job.ask().unwrap().reads);
    change(&mut app,|fleet,db|fleet.save_job(db,&job)).unwrap();
    run_now(&mut app,id);
    assert_eq!(report(&mut app,id).extra,Extra::Failed(Fix::Deferred));
    assert_eq!(*seen.lock().unwrap(),vec!["synthetic-mini-check-skip"]);
}

#[test]
#[cfg(any(windows,target_os="linux"))]
fn g19_checker_authorization_form_uses_cloud_economy_and_persists_without_touching_source(){
    let _env=ENV.lock().unwrap_or_else(|e|e.into_inner());
    let dir=fixture_workspace();let folder=tempfile::tempdir().unwrap();
    let (base,_inbox)=receiver();let mut app=open_with(&dir,&base,"local-only");
    let id=event_job(&mut app,"Relevance form fixture",false);
    app.store.with_bots(|db|crate::bots::events::save_trigger(db,&crate::bots::events::Watch{job:id,folder:folder.path().display().to_string(),..Default::default()},"")).unwrap().unwrap();
    let account=super::super::settings_sub::account(&mut app,0);
    account.seen.installed=true;account.sign=super::super::settings_sub::Sign::In;
    account.models=vec![
        crate::acp::AiModel{id:"synthetic-mini-check-ui".into(),name:"Economy".into()},
        crate::acp::AiModel{id:"synthetic-pro-ui".into(),name:"Strong".into()}
    ];
    app.page=crate::Page::Assistant;
    super::super::bot_routine_view::open(&mut app,id);
    let mut rt=rune::Runtime::new(app,crate::view,(1440.,900.),rune::Env::new(true,1.));
    let settle=|rt:&mut rune::Runtime<App>|{for _ in 0..20{rt.frame(1./60.);}};
    settle(&mut rt);rt.click("routine-model-picker");settle(&mut rt);
    rt.click("routine-model-picker-chatgpt|subscription|synthetic-pro-ui");settle(&mut rt);
    rt.click("routine-check-edit");settle(&mut rt);
    rt.set_viewport((800.,600.),1.);settle(&mut rt);
    assert!(rt.find("routine-check-save").is_some());
    assert!(!rt.elements().iter().any(|el|!el.exiting&&el.key.as_deref()==Some("routine-delete")));
    let el=rt.elements().into_iter().find(|el|!el.exiting&&el.key.as_deref()==Some("routine-check-save")).unwrap();
    let [x,y,w,h]=el.rect;assert!(x>=0.&&x+w<=800.&&y>=0.&&y+h<=600.);
    rt.click("routine-check-picker");settle(&mut rt);
    assert!(rt.find("routine-check-choice-chatgpt|subscription|synthetic-mini-check-ui").is_some());
    assert!(rt.find("routine-check-choice-chatgpt|subscription|synthetic-pro-ui").is_none());
    rt.click("routine-check-choice-chatgpt|subscription|synthetic-mini-check-ui");settle(&mut rt);
    let field=rt.elements().into_iter().find(|el|!el.exiting&&el.key.as_deref()==Some("routine-check-criterion")).unwrap();
    let [x,y,w,h]=field.rect;rt.pointer_move(x+w/2.,y+h/2.);settle(&mut rt);rt.pointer_down(x+w/2.,y+h/2.);rt.pointer_up(x+w/2.,y+h/2.);
    for letter in "Only urgent deliveries".chars(){rt.key(rune::KeyEvent{key:rune::Key::Text(letter.to_string()),mods:rune::Mods::default()});}
    settle(&mut rt);rt.click("routine-check-save");settle(&mut rt);
    let cfg=crate::bots::routine_models::check_policy(rt.state.store.reader().unwrap(),id).unwrap().unwrap();
    assert_eq!(cfg.criterion,"Only urgent deliveries");assert_eq!(cfg.scope,"files");
    assert_eq!(cfg.model.model,"synthetic-mini-check-ui");
    assert_eq!(crate::bots::events::watch_of(rt.state.store.reader().unwrap(),id).unwrap().folder,folder.path().display().to_string());
    drop(rt);let reopened=start();
    assert_eq!(crate::bots::routine_models::check_policy(reopened.store.reader().unwrap(),id).unwrap(),Some(cfg));
}

#[test]
#[cfg(any(windows,target_os="linux"))]
fn g19_checker_revoked_during_call_never_reaches_execution(){
    let _env=ENV.lock().unwrap_or_else(|e|e.into_inner());
    crate::pages::routine_model::clear_test_routes();let _routes=G19Routes;
    let dir=fixture_workspace();let folder=tempfile::tempdir().unwrap();
    let (release,gate)=std::sync::mpsc::channel();
    let (base,seen)=m14_status_server_with_gate(Some(gate));
    let mut app=open_with(&dir,&base,"synthetic-flagship");
    let id=g19_configure_file_checker(&mut app,folder.path(),"Revocable check","hold-run",None,&base);
    poll(&mut app,&mut Tx::default());std::thread::sleep(Duration::from_millis(250));
    std::fs::write(folder.path().join("urgent.xlsx"),b"synthetic").unwrap();
    let until=Instant::now()+Duration::from_secs(20);
    while seen.lock().unwrap().is_empty(){poll(&mut app,&mut Tx::default());assert!(Instant::now()<until);std::thread::sleep(Duration::from_millis(20));}
    app.store.with_bots(|db|crate::bots::routine_models::forget_check(db,id)).unwrap().unwrap();
    release.send(()).unwrap();
    let one=g19_settled_event(&mut app,id);
    assert_eq!(one.came,crate::bots::history::Came::Deferred);
    assert_eq!(one.cost.unwrap().calls,1);
    assert_eq!(*seen.lock().unwrap(),vec!["synthetic-mini-check-hold-run"]);
}

#[test]
#[cfg(any(windows,target_os="linux"))]
fn g19_removed_file_is_not_a_readable_relevance_check(){
    let _env=ENV.lock().unwrap_or_else(|e|e.into_inner());
    crate::pages::routine_model::clear_test_routes();let _routes=G19Routes;
    let dir=fixture_workspace();let folder=tempfile::tempdir().unwrap();
    let (base,seen)=m14_status_server();
    let mut app=open_with(&dir,&base,"synthetic-flagship");
    let id=g19_configure_file_checker(&mut app,folder.path(),"File disappears","run",None,&base);
    poll(&mut app,&mut Tx::default());std::thread::sleep(Duration::from_millis(250));
    let path=folder.path().join("removed.xlsx");std::fs::write(&path,b"synthetic").unwrap();
    let until=Instant::now()+Duration::from_secs(10);
    loop{
        poll(&mut app,&mut Tx::default());
        let waiting:bool=app.store.reader().unwrap().query_row("SELECT EXISTS(SELECT 1 FROM bot_event_pending WHERE job=?)",[id],|row|row.get(0)).unwrap();
        if waiting{break;}
        assert!(Instant::now()<until,"File event never entered debounce");
        std::thread::sleep(Duration::from_millis(20));
    }
    std::fs::remove_file(path).unwrap();
    let one=g19_settled_event(&mut app,id);
    assert_eq!(one.came,crate::bots::history::Came::Deferred);
    assert_eq!(one.cost.unwrap().calls,0);
    assert!(seen.lock().unwrap().is_empty());
}


#[test]
fn completed_fallback_routine_cannot_become_a_skill_attributed_to_failed_primary(){
    struct Routes;
    impl Drop for Routes{fn drop(&mut self){crate::pages::routine_model::clear_test_routes();}}
    let _routes=Routes;
    let _env=ENV.lock().unwrap_or_else(|e|e.into_inner());
    let dir=fixture_workspace();
    let(base,seen)=m14_status_server();
    let mut app=open_with(&dir,&base,"synthetic-flagship");
    super::super::bot_learn::set_mode(&mut app,super::super::bot_learn::Mode::Auto);
    let primary=m14_cloud("chatgpt","synthetic-429");
    let fallback=m14_cloud("claude","synthetic-skill-fallback");
    for model in [&primary,&fallback]{crate::pages::routine_model::test_route(model.clone(),base.clone());}
    let job=formatting_routine(&mut app,3,8*60,false);
    m14_choice(&mut app,job,primary.clone(),Some(fallback.clone()));
    run_now(&mut app,job);
    let run=report(&mut app,job);
    assert_eq!(run.extra,Extra::Answer);
    assert_eq!(run.body,"- One\n- Two\n- Three");
    assert_eq!(*seen.lock().unwrap(),vec!["synthetic-429","synthetic-skill-fallback"]);
    let attempt=crate::bots::history::of(app.store.reader().unwrap(),job,1).remove(0);
    assert_eq!(attempt.cost.unwrap().calls,2);
    assert_eq!(super::super::bot_learn::pending(&app),Some(0),"a successful fallback is not evidence of the failed primary model's formatting rule");
    assert_eq!(app.store.read(|db|db.query_row("SELECT COUNT(*) FROM bot_skill_routine_sources",[],|r|r.get::<_,i64>(0)).map_err(|e|e.to_string())).unwrap(),0);

    // A configured fallback that was not called does not disqualify the actual
    // single successful plain primary model. Pin that real author's identity.
    let actual=m14_cloud("chatgpt","synthetic-skill-primary");
    crate::pages::routine_model::test_route(actual.clone(),base);
    let next_job=formatting_routine(&mut app,3,9*60,false);
    m14_choice(&mut app,next_job,actual.clone(),Some(fallback));
    run_now(&mut app,next_job);
    let run=report(&mut app,next_job);
    assert_eq!(run.extra,Extra::Answer);
    assert_eq!(super::super::bot_learn::pending(&app),Some(1));
    assert_eq!(*seen.lock().unwrap(),vec!["synthetic-429","synthetic-skill-fallback","synthetic-skill-primary"]);
    let raw:String=app.store.read(|db|db.query_row("SELECT author FROM bot_skill_routine_sources WHERE job=? AND run=?",rusqlite::params![next_job,run.id],|r|r.get(0)).map_err(|e|e.to_string())).unwrap();
    let author:crate::bots::ModelRef=serde_json::from_str(&raw).unwrap();
    assert_eq!(author,actual);
}
