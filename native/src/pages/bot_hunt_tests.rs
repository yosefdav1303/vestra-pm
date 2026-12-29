//! Four mornings of a job research in the real app, with sites that tests serve: what is kept,
//! when it speaks, what the message says and what the model gets to see.

use super::*;
use crate::bots::history::{self, Came, Execution};
use crate::pages::assistant_web::{Issue, SERVED};
use crate::pages::bot_routine::{self, busy};
use crate::pages::migration_gate_tests::{ENV, fixture_workspace, start, switch};
use crate::pages::test_model::{Call, nothing, open_with, receiver, submit};
use crate::pages::{bot_hunt_view, bot_requests, bot_view, load_chats};
use chrono::TimeZone;
use std::collections::BTreeMap;
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone)]
enum Page {
    Body(String),
    Down,
    Status(u16),
}

/// The sites of one test. A search finds every address in `found`.
#[derive(Default)]
struct Sites(Arc<Mutex<(BTreeMap<String, Page>, Vec<String>, Vec<String>)>>);

impl Sites {
    fn serve() -> Self {
        let sites = Self::default();
        let held = sites.0.clone();
        *SERVED.lock().unwrap_or_else(|e| e.into_inner()) = Some(Arc::new(move |url: url::Url| {
            let mut held = held.lock().unwrap();
            held.2.push(url.to_string());
            if url.query_pairs().any(|(key, _)| key == "q") {
                let found: Vec<String> = held.1.iter().filter(|_| !matches!(held.0.get("search"), Some(Page::Down))).cloned().collect();
                if found.is_empty() {
                    return Err(Issue::Offline);
                }
                let line = |url: &String| format!(r#"<div class="result"><a class="result__a" href="{url}">Lowongan IT Treasury OPICS Indonesia</a></div>"#);
                return Ok((url, found.iter().map(line).collect()));
            }
            match held.0.get(url.as_str()) {
                Some(Page::Body(body)) => Ok((url, body.clone())),
                Some(Page::Down) => Err(Issue::Offline),
                Some(Page::Status(status)) => Err(Issue::Status(*status)),
                None => Err(Issue::Status(404)),
            }
        }));
        sites
    }

    fn put(&self, url: &str, page: Page) {
        self.0.lock().unwrap().0.insert(url.to_owned(), page);
    }

    fn find(&self, urls: &[&str]) {
        self.0.lock().unwrap().1 = urls.iter().map(|url| (*url).to_owned()).collect();
    }

    fn opened(&self) -> Vec<String> {
        std::mem::take(&mut self.0.lock().unwrap().2)
    }
}

impl Drop for Sites {
    fn drop(&mut self) {
        *SERVED.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
}

fn job(id: &str, title: &str, org: &str, closes: &str, published: &str, foot: &str) -> Page {
    Page::Body(format!(
        r#"<html><head><script type="application/ld+json">{{"@context":"https://schema.org","@type":"JobPosting","title":"{title}","identifier":{{"@type":"PropertyValue","name":"{org}","value":"{id}"}},"datePosted":"{published}","validThrough":"{closes}","employmentType":"FULL_TIME","hiringOrganization":{{"@type":"Organization","name":"{org}"}},"jobLocation":{{"@type":"Place","address":{{"addressLocality":"Jakarta","addressCountry":"ID"}}}},"description":"<h3>Kualifikasi</h3><ul><li>Pengalaman UAT dan settlement FX di OPICS</li><li>Paham treasury system dan SQL</li></ul>"}}</script></head><body><h1>{title}</h1><p>{foot}</p></body></html>"#
    ))
}

/// The model takes the request and hangs up.
const BROKEN: &str = "broken";
const APPLY: &str = "Lamar sekarang";
const ORDER: &str = "Bro, tiap Senin sampai Jumat jam 08.45 WIB, cariin lowongan IT Treasury di Indonesia. Utamakan BA yang pakai OPICS. Bandingkan sama daftar kemarin. Kabarin di chat ini kalau ada yang baru, berubah, atau tutup.";

fn at(day: u32, hour: u32, minute: u32) -> DateTime<Local> {
    chrono::FixedOffset::east_opt(7 * 3600).unwrap().with_ymd_and_hms(2026, 12, day, hour, minute, 0).unwrap().with_timezone(&Local)
}

/// Lets the time of a run come and waits for its end. `reply` answers the model when it is asked.
fn morning(app: &mut App, now: DateTime<Local>, inbox: Option<(&Receiver<Call>, &str)>) -> Option<Call> {
    let ui = &mut app.bot_ui;
    let (claim, _) = app.store.with_bots(|db| ui.fleet.claim_at(db, now)).unwrap().unwrap();
    let claim = claim.expect("the time of the routine has come");
    bot_routine::launch_at(app, claim, now);
    let mut asked = None;
    let until = Instant::now() + Duration::from_secs(20);
    while busy() {
        assert!(Instant::now() < until, "the run never ended");
        if let Some((inbox, reply)) = inbox
            && let Ok(call) = inbox.try_recv()
        {
            if reply != BROKEN {
                call.reply.send(reply.into()).unwrap();
                asked = Some(call);
            }
        }
        bot_routine::poll_at(app, &mut rune::Tx::default(), now);
        std::thread::sleep(Duration::from_millis(5));
    }
    asked
}

fn due(app: &mut App, now: DateTime<Local>) -> bool {
    let ui = &mut app.bot_ui;
    app.store.with_bots(|db| ui.fleet.claim_at(db, now)).unwrap().unwrap().0.is_some()
}

fn runs(app: &App) -> Vec<Execution> {
    let id = app.bot_ui.fleet.jobs[0].id;
    history::of(app.store.reader().unwrap(), id, 20)
}

fn told(app: &App) -> usize {
    app.bot_ui.fleet.runs.len()
}

fn list(app: &App) -> Vec<Find> {
    hunt::list(app.store.reader().unwrap(), app.bot_ui.fleet.jobs[0].id).unwrap()
}

/// Nine advertisements for eight jobs: BA-101 stands on a portal too.
fn monday(sites: &Sites) -> Vec<String> {
    let mut urls = Vec::new();
    for n in 101..=106 {
        let url = format!("https://karier.bankcontoh.example/ba-{n}");
        sites.put(&url, job(&format!("BA-{n}"), &format!("Treasury System Analyst {n}"), "Bank Contoh", "2099-01-31", "2026-12-10", APPLY));
        urls.push(url);
    }
    for n in [218, 219] {
        let url = format!("https://karier.vendorcontoh.example/qa-{n}");
        sites.put(&url, job(&format!("QA-{n}"), &format!("QA Treasury {n}"), "Vendor Contoh", "2099-01-31", "2026-12-12", APPLY));
        urls.push(url);
    }
    let twin = "https://portal.example/lowongan/9".to_owned();
    sites.put(&twin, job("BA-101", "Treasury System Analyst 101", "Bank Contoh", "2099-01-31", "2026-12-10", APPLY));
    urls.push(twin);
    urls
}

fn strs(urls: &[String]) -> Vec<&str> {
    urls.iter().map(String::as_str).collect()
}

/// Types the order from the issue, approves it, and moves its start back to an earlier Monday.
fn order(app: &mut App) -> i64 {
    assert!(bot_requests::handle(app, ORDER));
    let turn = app.chat.thread.len() - 1;
    bot_requests::confirm(app, turn);
    assert_eq!(app.chat.error, None);
    let id = app.bot_ui.fleet.jobs[0].id;
    bot_view::change(app, |fleet, db| {
        db.execute("UPDATE bot_jobs SET config=json_set(config,'$.start','2026-12-21') WHERE id=?", [id]).map_err(|e| e.to_string())?;
        fleet.seen_all(db, 0)
    })
    .unwrap();
    id
}

#[test]
fn four_mornings_bring_one_message_with_what_really_changed() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let dir = fixture_workspace();
    let (base, inbox) = receiver();
    let mut app = open_with(&dir, &base, "one");
    let sites = Sites::serve();
    let mut urls = monday(&sites);
    sites.find(&strs(&urls));
    app.chat.close();
    let id = order(&mut app);
    let home = app.chat.current.unwrap();
    let job_now = app.bot_ui.fleet.jobs[0].clone();
    assert_eq!(job_now.hunt().unwrap().chat, Some(home));
    assert_eq!(job_now.short(), speaking(Some(true), || t("{0} jobs in {1}").replace("{0}", "IT Treasury").replace("{1}", "Indonesia")));

    // Monday: eight jobs are kept, and nobody hears of it.
    morning(&mut app, at(28, 8, 45), None);
    let held = list(&app);
    assert_eq!(held.len(), 8, "{:#?}", held.iter().map(|find| (&find.title, &find.ids, find.link().to_owned())).collect::<Vec<_>>());
    assert_eq!((told(&app), runs(&app)[0].came, runs(&app)[0].cost), (0, Came::First, Some(Cost::NONE)));

    // Tuesday: the same jobs in another order. The model is not asked.
    urls.reverse();
    sites.find(&strs(&urls));
    morning(&mut app, at(29, 8, 45), None);
    assert_eq!((told(&app), runs(&app)[0].came, runs(&app)[0].cost), (0, Came::Quiet, Some(Cost::NONE)));
    assert_eq!(list(&app).len(), 8);
    nothing(&inbox);

    // Wednesday: BA-104 of another bank appears, and the employer says that QA-218 is closed.
    let fresh = "https://karier.bankbaru.example/ba-104";
    sites.put(fresh, job("BA-104", "Treasury Business Analyst", "Bank Baru", "2099-01-05", "2026-12-30", APPLY));
    sites.put(
        "https://karier.vendorcontoh.example/qa-218",
        job("QA-218", "QA Treasury 218", "Vendor Contoh", "2099-01-31", "2026-12-12", "Lowongan ini sudah ditutup."),
    );
    urls.push(fresh.to_owned());
    sites.find(&strs(&urls));
    switch(&mut app, 0);
    app.page = crate::Page::Home;
    let reply = r#"Tentu. {"1":{"fit":"Cocok, karena memakai OPICS seperti yang kamu minta. [klik](https://jahat.example)","next":"Tonjolkan pengalaman UAT di CV."},"9":{"fit":"x"}}"#;
    let call = morning(&mut app, at(30, 8, 45), Some((&inbox, reply))).expect("the model is asked about what is new");
    // It reads about the new job only, never the list.
    assert!(call.prompt().contains("Treasury Business Analyst") && call.prompt().contains("settlement FX"));
    for other in ["System Analyst 101", "QA Treasury", "https://"] {
        assert!(!call.prompt().contains(other), "{other}: {}", call.prompt());
    }
    assert_eq!(told(&app), 1);
    let run = app.bot_ui.fleet.runs[0].clone();
    assert!(run.unread());
    let body = &run.body;
    for part in [
        "1 baru, 1 tutup",
        "**Baru: Treasury Business Analyst · Bank Baru**",
        "[karier.bankbaru.example · BA-104](https://karier.bankbaru.example/ba-104)",
        "**Tutup: QA Treasury 218 · Vendor Contoh**",
        "“Lowongan ini sudah ditutup”",
        "[karier.vendorcontoh.example · QA-218](https://karier.vendorcontoh.example/qa-218)",
        "“Pengalaman UAT dan settlement FX di OPICS”",
        "> Saran bot: Cocok, karena memakai OPICS seperti yang kamu minta.",
        "Tonjolkan pengalaman UAT di CV.",
    ] {
        assert!(body.contains(part), "{part}\n\n{body}");
    }
    assert_eq!(body.matches("](https://").count(), 2, "a link of the model never gets in: {body}");
    let newest = runs(&app)[0].clone();
    assert_eq!((newest.came, newest.words.as_str(), newest.run, newest.cost.unwrap().calls), (Came::Sent, "1 baru, 1 tutup", Some(run.id), 1));

    // It came into the conversation of the order, once, and is read when that is opened.
    let count = |app: &App| {
        let held = app.chat.chats.iter().find(|chat| chat.id == home).unwrap();
        held.outcomes.iter().filter(|out| out.run == Some(run.id)).count()
    };
    bot_hunt_view::deliver(&mut app);
    bot_hunt_view::deliver(&mut app);
    assert_eq!(count(&app), 1);
    assert!(app.bot_ui.fleet.runs[0].unread(), "nobody saw it on the home page");
    let mut app = start();
    load_chats(&mut app);
    assert_eq!(count(&app), 1, "a restart brings no second one");
    crate::pages::bot_remind::open(&mut app, run.id);
    assert_eq!((app.chat.current, app.chat.thread.last().unwrap().1.as_str()), (Some(home), body.as_str()));
    assert!(!app.bot_ui.fleet.runs[0].unread() && app.bot_ui.fleet.unread(0) == 0);

    // Thursday: two pages are silent. They are asked again later and nothing is called closed.
    for n in [105, 106] {
        sites.put(&format!("https://karier.bankcontoh.example/ba-{n}"), Page::Down);
    }
    sites.opened();
    morning(&mut app, at(31, 8, 45), None);
    let newest = runs(&app)[0].clone();
    assert_eq!((newest.came, newest.next), (Came::Partly, Some(at(31, 9, 0).timestamp_millis())));
    let silent = list(&app).into_iter().filter(|find| find.verified < at(31, 0, 0).timestamp_millis()).collect::<Vec<_>>();
    assert!(silent.len() >= 2 && silent.iter().all(|find| find.state == State::Open));
    assert!(!due(&mut app, at(31, 8, 50)));
    sites.opened();
    morning(&mut app, at(31, 9, 1), None);
    let opened = sites.opened();
    assert!(!opened.iter().any(|url| url.contains("qa-219") || url.contains("?q=")), "only what was silent is asked again: {opened:?}");
    morning(&mut app, at(31, 10, 5), None);
    assert!(!due(&mut app, at(31, 12, 0)), "three tries are enough for one day");
    assert_eq!(told(&app), 1, "Wednesday's message is not sent again");
    assert_eq!(list(&app).iter().filter(|find| find.state == State::Closed).count(), 1);
    assert_eq!(app.bot_ui.fleet.jobs[0].id, id);
    nothing(&inbox);
}

#[test]
fn it_works_without_a_model() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let _dir = fixture_workspace();
    let mut app = start();
    app.chat.close();
    let sites = Sites::serve();
    let mut urls = monday(&sites);
    sites.find(&strs(&urls));
    order(&mut app);
    morning(&mut app, at(28, 8, 45), None);
    assert_eq!(list(&app).len(), 8);
    let fresh = "https://karier.bankbaru.example/ba-104";
    sites.put(fresh, job("BA-104", "Treasury Business Analyst", "Bank Baru", "2099-01-05", "2026-12-29", APPLY));
    sites.put(&urls[0], job("BA-101", "Treasury System Analyst 101", "Bank Contoh", "2099-02-15", "2026-12-10", APPLY));
    urls.push(fresh.to_owned());
    sites.find(&strs(&urls));
    morning(&mut app, at(29, 8, 45), None);
    let body = app.bot_ui.fleet.runs[0].body.clone();
    assert!(body.contains("**Baru: Treasury Business Analyst") && !body.contains("Saran bot"), "{body}");
    assert!(body.contains("Batas lamaran: ") && body.contains(" → "), "{body}");
    assert_eq!(runs(&app)[0].cost, Some(Cost::NONE));

    // A task is only made when the user presses for it, and once.
    let Extra::Jobs(picks) = app.bot_ui.fleet.runs[0].extra.clone() else { panic!() };
    assert_eq!((picks.len(), picks[0].url.as_str(), picks[0].closes.as_deref()), (2, fresh, Some("2099-01-05")));
    assert!(app.store.tasks.iter().all(|task| task.description != fresh));
    // The message in the chat has no button for it; the list of the routine has one.
    let run = app.bot_ui.fleet.runs[0].id;
    let find = list(&app).into_iter().find(|find| find.link() == fresh).unwrap().id;
    let research = app.bot_ui.fleet.jobs[0].id;
    crate::pages::bot_remind::open(&mut app, run);
    app.page = crate::Page::Assistant;
    let mut rt = rune::Runtime::new(app, crate::view, (1440.0, 900.0), rune::Env::new(true, 1.0));
    let settle = |rt: &mut rune::Runtime<App>| (0..30).for_each(|_| {
        rt.frame(1.0 / 60.0);
    });
    settle(&mut rt);
    let labels = |rt: &rune::Runtime<App>| rt.elements().iter().filter_map(|el| el.text.clone()).collect::<Vec<_>>();
    assert!(labels(&rt).iter().any(|words| words.contains("Treasury Business Analyst")), "the message is on the page");
    assert!(!labels(&rt).iter().any(|words| words.starts_with("Buat task")), "the message offers no task");
    crate::pages::bot_routine_view::open(&mut rt.state, research);
    settle(&mut rt);
    rt.click("routine-finds");
    settle(&mut rt);
    let button = format!("find-task-{find}");
    assert!(rt.find(&button).is_some(), "the job on the list can become a task");
    rt.click(&button);
    settle(&mut rt);
    let app = &rt.state;
    assert_eq!(app.store.tasks.iter().filter(|task| task.description == fresh).count(), 1);
    let task = app.store.tasks.iter().find(|task| task.description == fresh).unwrap();
    assert!(task.title.contains("Treasury Business Analyst · Bank Baru") && task.due_date.is_some());
}

#[test]
fn days_out_of_reach_are_told_once_and_the_list_stays() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let _dir = fixture_workspace();
    let mut app = start();
    app.chat.close();
    let sites = Sites::serve();
    let urls = monday(&sites);
    sites.find(&strs(&urls));
    order(&mut app);
    morning(&mut app, at(21, 8, 45), None);
    let held = list(&app);
    // The whole connection is gone from the next day on.
    for url in &urls {
        sites.put(url, Page::Down);
    }
    sites.put("search", Page::Down);
    for (day, messages) in [(22, 0), (23, 0), (24, 1), (25, 1), (28, 1)] {
        for (hour, minute) in [(8, 45), (9, 1), (10, 5)] {
            morning(&mut app, at(day, hour, minute), None);
        }
        assert_eq!(told(&app), messages, "{day}");
        assert_eq!(runs(&app)[0].came, Came::Failed);
    }
    let body = &app.bot_ui.fleet.runs[0].body;
    assert!(body.contains("karier.bankcontoh.example") && body.contains("pencarian web"), "{body}");
    let now = list(&app);
    assert!(now.len() == held.len() && now.iter().all(|find| find.state == State::Open));
    // Back again: no news about jobs that never went away, and the count starts over.
    monday(&sites);
    sites.put("search", Page::Status(200));
    morning(&mut app, at(29, 8, 45), None);
    assert_eq!((told(&app), runs(&app)[0].came), (1, Came::Quiet));
}

#[test]
fn a_site_that_forbids_programs_is_skipped_named_and_does_not_hold_up_the_rest() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let _dir = fixture_workspace();
    let mut app = start();
    app.chat.close();
    let sites = Sites::serve();
    let mut urls = monday(&sites);
    urls.push("https://tertutup.example/lowongan/1".into());
    sites.put("https://tertutup.example/robots.txt", Page::Body("User-agent: *\nDisallow: /".into()));
    urls.push("https://login.example/lowongan/1".into());
    sites.put("https://login.example/lowongan/1", Page::Status(403));
    sites.find(&strs(&urls));
    let id = order(&mut app);
    morning(&mut app, at(28, 8, 45), None);
    assert_eq!((list(&app).len(), runs(&app)[0].came), (8, Came::First));
    assert!(!sites.opened().iter().any(|url| url == "https://tertutup.example/lowongan/1"));
    let memory = hunt::memory(app.store.reader().unwrap(), id).unwrap();
    let refused: Vec<_> = memory.sources.iter().filter(|source| source.why.as_deref() == Some("refused")).map(|source| source.host.as_str()).collect();
    assert_eq!(refused, ["login.example", "tertutup.example"]);
    assert_eq!(memory.streak, 0);
}

#[test]
fn the_first_list_is_told_only_when_asked_for() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let _dir = fixture_workspace();
    let mut app = start();
    app.chat.close();
    let sites = Sites::serve();
    sites.find(&strs(&monday(&sites)));
    assert!(bot_requests::handle(&mut app, ORDER));
    bot_requests::greet(&mut app, true);
    let turn = app.chat.thread.len() - 1;
    bot_requests::confirm(&mut app, turn);
    let id = app.bot_ui.fleet.jobs[0].id;
    bot_routine::run_now(&mut app, id);
    let until = Instant::now() + Duration::from_secs(20);
    while busy() {
        assert!(Instant::now() < until);
        bot_routine::poll(&mut app, &mut rune::Tx::default());
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(told(&app), 1);
    let body = &app.bot_ui.fleet.runs[0].body;
    assert!(body.starts_with("**Daftar pertama berisi 8 lowongan.**"), "{body}");
    // The same order again, from another conversation, is no second routine.
    crate::pages::assistant_view::new_chat(&mut app);
    assert!(bot_requests::handle(&mut app, ORDER));
    let turn = app.chat.thread.len() - 1;
    bot_requests::confirm(&mut app, turn);
    assert_eq!(app.bot_ui.fleet.jobs.len(), 1);
}

#[test]
fn what_a_page_or_a_model_says_cannot_change_the_message() {
    let odd = "Analyst](https://jahat.example) **x** <b>";
    assert_eq!(safe(odd), "Analyst (https://jahat.example) x b");
    assert_eq!(source("http://a.example/1", &[]), "");
    assert_eq!(source("https://a.example/1(2)", &["BA-1".into()]), "[a.example · BA-1](https://a.example/1%282%29)");
    assert!(advice("no json").is_empty() && advice("{\"a\":1}").is_empty() && advice("}{").is_empty());
    let read = advice(r#"```json {"1":{"fit":"Ya\n\n# Judul","next":7},"2":"x"} ```"#);
    assert_eq!(read, [(1, "Ya Judul".to_owned(), String::new())]);
}

/// The tray does the research while the main window is closed, and the message waits for it.
#[test]
fn the_tray_looks_and_the_window_brings_the_message_home() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let _dir = fixture_workspace();
    let mut app = start();
    app.chat.close();
    let sites = Sites::serve();
    let mut urls = monday(&sites);
    sites.find(&strs(&urls));
    let id = order(&mut app);
    let home = app.chat.current.unwrap();
    // A legacy second conversation is present before the next installed app opens.
    crate::pages::assistant_view::new_chat(&mut app);
    bot_requests::answer(&mut app, "legacy separate", "legacy answer", bot_requests::Outcome::default());
    assert!(app.chat.chats.len() >= 2);
    morning(&mut app, at(21, 8, 45), None);
    let fresh = "https://karier.bankbaru.example/ba-104";
    sites.put(fresh, job("BA-104", "Treasury Business Analyst", "Bank Baru", "2099-01-05", "2026-12-22", APPLY));
    urls.push(fresh.to_owned());
    sites.find(&strs(&urls));
    // Its next time passes while only the tray is there.
    let begin = (Local::now() - chrono::Duration::minutes(31)).timestamp_millis();
    bot_view::change(&mut app, |fleet, db| {
        db.execute(
            "UPDATE bot_jobs SET period=NULL,config=json_set(config,'$.start',?1,'$.trigger',json('{\"Interval\":30}')) WHERE id=?2",
            rusqlite::params![begin.to_string(), id],
        )
        .map_err(|e| e.to_string())?;
        db.execute("UPDATE bot_asks SET started=0 WHERE job=?", [id]).map_err(|e| e.to_string())?;
        fleet.seen_all(db, 0)
    })
    .unwrap();
    drop(app);
    let mut tray = start();
    tray.notch = true;
    tray.bot_ui = Default::default();
    let until = Instant::now() + Duration::from_secs(20);
    let news = |app: &App| app.bot_ui.fleet.runs.iter().filter(|run| matches!(run.extra, Extra::Jobs(_))).cloned().collect::<Vec<_>>();
    while news(&tray).is_empty() {
        assert!(Instant::now() < until, "{:?}", tray.bot_ui.error);
        tray.bot_ui.asked = None;
        crate::tick_bots_in_tray(&mut tray, &mut rune::Tx::default());
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(!busy() && news(&tray)[0].body.contains("BA-104"));
    // The window opens later on, finds the message in the conversation, and nothing runs twice.
    let mut app = start();
    load_chats(&mut app);
    assert_eq!(app.chat.chats.len(),1);
    assert_ne!(app.chat.current,Some(home));
    assert!(crate::pages::chat_migration::mapped_home(&app,home));
    let held = &app.chat.chats[0];
    assert_eq!(held.outcomes.iter().filter(|out| out.run.is_some()).count(), 1);
    assert!(held.turns.last().unwrap().1.contains("BA-104"));
    bot_routine::poll(&mut app, &mut rune::Tx::default());
    assert!(!busy() && news(&app).len() == 1);
}

#[test]
fn a_model_that_fails_costs_its_view_and_not_the_message() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let dir = fixture_workspace();
    let (base, inbox) = receiver();
    let mut app = open_with(&dir, &base, "one");
    let sites = Sites::serve();
    let mut urls = monday(&sites);
    sites.find(&strs(&urls));
    order(&mut app);
    morning(&mut app, at(28, 8, 45), None);
    for (day, number, reply) in [(29, 104, BROKEN), (30, 107, "Saya tidak bisa menulis JSON.")] {
        let fresh = format!("https://karier.bankbaru.example/ba-{number}");
        sites.put(&fresh, job(&format!("BA-{number}"), "Treasury Business Analyst", "Bank Baru", "2099-01-05", "2026-12-29", APPLY));
        urls.push(fresh);
        sites.find(&strs(&urls));
        morning(&mut app, at(day, 8, 45), Some((&inbox, reply)));
        let run = &app.bot_ui.fleet.runs[0];
        assert!(run.body.contains(&format!("BA-{number}")) && !run.body.contains("Saran bot"), "{}", run.body);
        assert_eq!((runs(&app)[0].came, runs(&app)[0].cost.unwrap().calls), (Came::Sent, 1));
    }
    // The second one has the name of the first and another number, which the message says.
    assert!(app.bot_ui.fleet.runs[0].body.contains("Mungkin sama dengan [karier.bankbaru.example]"));
    assert_eq!(told(&app), 2);
}
