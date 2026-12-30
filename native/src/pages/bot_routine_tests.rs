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
