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

