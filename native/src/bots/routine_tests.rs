use super::super::routine_words::{retimed, terms, wanted, without_schedule};
use super::*;
use chrono::TimeZone;

fn db() -> Connection {
    vestra_core::open_database(":memory:".as_ref()).unwrap()
}

/// June 2026 starts on a Monday.
fn at(day: u32, hour: u32, minute: u32) -> DateTime<Local> {
    Local
        .with_ymd_and_hms(2026, 6, day, hour, minute, 0)
        .unwrap()
}

fn ask(what: &str) -> Ask {
    Ask {
        what: what.into(),
        ..Default::default()
    }
}

/// A routine approved on the evening of 31 May.
fn saved(fleet: &mut Fleet, db: &mut Connection, what: &str, when: When) -> i64 {
    let eve = at(1, 0, 0) - Duration::hours(4);
    let mut job = Job::asking(0, ask(what), when, eve).unwrap();
    job.approve(eve);
    fleet.save_job(db, &job).unwrap()
}

fn answer(body: &str) -> Ended {
    Ended::Answer {
        body: body.into(),
        tasks: Vec::new(),
    }
}

fn failed(connection: bool) -> Ended {
    Ended::Failed {
        words: "No connection".into(),
        connection,
    }
}

const DAILY_NINE: When = When::Days(0b1111111, 9 * 60);

#[test]
fn runs_once_per_period_with_two_windows_and_after_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.db");
    let mut one = vestra_core::open_database(&path).unwrap();
    let mut two = vestra_core::open_database(&path).unwrap();
    let mut first = Fleet::load(&one).unwrap();
    let id = saved(&mut first, &mut one, "Tell a story", DAILY_NINE);
    let mut second = Fleet::load(&two).unwrap();
    assert!(first.claim_at(&mut one, at(1, 8, 59)).unwrap().0.is_none());
    let claim = first.claim_at(&mut one, at(1, 9, 0)).unwrap().0.unwrap();
    assert!(second.claim_at(&mut two, at(1, 9, 0)).unwrap().0.is_none());
    assert!(second.claim_now(&mut two, id, at(1, 9, 0)).is_err());
    assert!(first.running(id, at(1, 9, 0)));
    let told = first.settle(&mut one, claim, answer("Once"), at(1, 9, 1)).unwrap();
    assert!(matches!(told, Settled::Told(_)));
    assert_eq!(first.runs[0].extra, Extra::Answer);
    assert!(first.runs[0].unread() && first.runs[0].title.starts_with("Tell a story"));
    let mut again = Fleet::load(&one).unwrap();
    assert!(again.claim_at(&mut one, at(1, 23, 0)).unwrap().0.is_none());
    assert!(again.claim_at(&mut one, at(2, 9, 0)).unwrap().0.is_some());
}

#[test]
fn a_missed_run_happens_once_and_not_once_per_day() {
    let mut db = db();
    let mut fleet = Fleet::load(&db).unwrap();
    saved(&mut fleet, &mut db, "News", DAILY_NINE);
    let claim = fleet.claim_at(&mut db, at(5, 7, 0)).unwrap().0.unwrap();
    assert_eq!(claim.period.as_deref(), Some("2026-06-04"));
    fleet.settle(&mut db, claim, answer("Late"), at(5, 7, 1)).unwrap();
    assert!(fleet.claim_at(&mut db, at(5, 7, 2)).unwrap().0.is_none());
    let claim = fleet.claim_at(&mut db, at(5, 9, 0)).unwrap().0.unwrap();
    fleet.settle(&mut db, claim, answer("On time"), at(5, 9, 1)).unwrap();
    assert!(fleet.claim_at(&mut db, at(5, 23, 0)).unwrap().0.is_none());
    assert_eq!(fleet.runs.len(), 2);
}

#[test]
fn a_catch_up_just_before_the_next_time_keeps_the_gap() {
    let mut db = db();
    let mut fleet = Fleet::load(&db).unwrap();
    saved(&mut fleet, &mut db, "News", DAILY_NINE);
    let claim = fleet.claim_at(&mut db, at(5, 8, 50)).unwrap().0.unwrap();
    fleet.settle(&mut db, claim, answer("Late"), at(5, 8, 51)).unwrap();
    assert!(fleet.claim_at(&mut db, at(5, 9, 10)).unwrap().0.is_none());
    assert!(fleet.claim_at(&mut db, at(5, 9, 20)).unwrap().0.is_some());
}

#[test]
fn a_lost_connection_is_tried_once_more_after_fifteen_minutes() {
    let mut db = db();
    let mut fleet = Fleet::load(&db).unwrap();
    let id = saved(&mut fleet, &mut db, "News", DAILY_NINE);
    let claim = fleet.claim_at(&mut db, at(1, 9, 0)).unwrap().0.unwrap();
    let settled = fleet.settle(&mut db, claim, failed(true), at(1, 9, 0)).unwrap();
    assert_eq!(settled, Settled::Later);
    assert!(fleet.runs.is_empty());
    let (words, next) = fleet.trouble(id).unwrap();
    assert_eq!((words, next), ("No connection", at(1, 9, 15)));
    let mut fleet = Fleet::load(&db).unwrap();
    assert!(fleet.claim_at(&mut db, at(1, 9, 14)).unwrap().0.is_none());
    let claim = fleet.claim_at(&mut db, at(1, 9, 15)).unwrap().0.unwrap();
    let settled = fleet.settle(&mut db, claim, failed(true), at(1, 9, 16)).unwrap();
    assert!(matches!(settled, Settled::Told(_)));
    assert_eq!(fleet.runs[0].extra, Extra::Failed(Fix::Again));
    assert!(fleet.trouble(id).is_none());
    assert!(fleet.claim_at(&mut db, at(1, 20, 0)).unwrap().0.is_none());
    // Try again starts at once, and its failure is reported at once.
    let claim = fleet.claim_now(&mut db, id, at(1, 9, 17)).unwrap();
    let settled = fleet.settle(&mut db, claim, failed(true), at(1, 9, 18)).unwrap();
    assert!(matches!(settled, Settled::Told(_)));
    let claim = fleet.claim_now(&mut db, id, at(1, 9, 19)).unwrap();
    fleet.settle(&mut db, claim, answer("Back"), at(1, 9, 20)).unwrap();
    assert_eq!(fleet.runs[0].body, "Back");
    assert!(fleet.claim_now(&mut db, id, at(1, 9, 30)).is_err());
    assert!(fleet.claim_now(&mut db, id, at(1, 9, 50)).is_ok());
}

#[test]
fn a_refused_answer_is_reported_without_a_second_try() {
    let mut db = db();
    let mut fleet = Fleet::load(&db).unwrap();
    saved(&mut fleet, &mut db, "News", DAILY_NINE);
    let claim = fleet.claim_at(&mut db, at(1, 9, 0)).unwrap().0.unwrap();
    fleet.settle(&mut db, claim, failed(false), at(1, 9, 1)).unwrap();
    assert_eq!(fleet.runs.len(), 1);
    assert!(fleet.claim_at(&mut db, at(1, 9, 30)).unwrap().0.is_none());
}

#[test]
fn no_model_says_so_and_costs_no_run() {
    let mut db = db();
    let mut fleet = Fleet::load(&db).unwrap();
    let id = saved(&mut fleet, &mut db, "News", DAILY_NINE);
    let claim = fleet.claim_at(&mut db, at(1, 9, 0)).unwrap().0.unwrap();
    let ended = Ended::Shut {
        words: "No model".into(),
        fix: Fix::Model,
    };
    fleet.settle(&mut db, claim, ended, at(1, 9, 0)).unwrap();
    assert_eq!(fleet.runs[0].extra, Extra::Failed(Fix::Model));
    assert!(fleet.jobs[0].enabled);
    let runs: i64 = db
        .query_row("SELECT runs FROM bot_ask_days", [], |r| r.get(0))
        .unwrap();
    assert_eq!(runs, 0);
    assert!(fleet.claim_now(&mut db, id, at(1, 9, 1)).is_ok());
}

#[test]
fn an_app_that_closes_twice_during_a_run_stops_trying() {
    let mut db = db();
    let mut fleet = Fleet::load(&db).unwrap();
    saved(&mut fleet, &mut db, "News", DAILY_NINE);
    assert!(fleet.claim_at(&mut db, at(1, 9, 0)).unwrap().0.is_some());
    let mut fleet = Fleet::load(&db).unwrap();
    assert!(fleet.claim_at(&mut db, at(1, 9, 4)).unwrap().0.is_none());
    assert!(fleet.claim_at(&mut db, at(1, 9, 6)).unwrap().0.is_some());
    let (claim, told) = fleet.claim_at(&mut db, at(1, 9, 12)).unwrap();
    assert!(claim.is_none() && told);
    assert_eq!(fleet.runs[0].extra, Extra::Failed(Fix::Again));
    assert!(fleet.claim_at(&mut db, at(1, 9, 30)).unwrap().0.is_none());
}

#[test]
fn a_workspace_runs_at_most_24_times_a_day() {
    let mut db = db();
    let mut fleet = Fleet::load(&db).unwrap();
    let ids: Vec<_> = (0..2)
        .map(|n| saved(&mut fleet, &mut db, &format!("News {n}"), When::Every(30)))
        .collect();
    let mut runs = 0;
    for half in 0..48 {
        let now = at(2, half / 2, half % 2 * 30) + Duration::minutes(1);
        while let Some(claim) = fleet.claim_at(&mut db, now).unwrap().0 {
            fleet.settle(&mut db, claim, answer("Ok"), now).unwrap();
            runs += 1;
        }
    }
    assert_eq!(runs, MOST);
    let limits = |fleet: &Fleet| {
        let told = |run: &&crate::bots::Run| run.extra == Extra::Failed(Fix::Wait);
        fleet.runs.iter().filter(told).count()
    };
    assert_eq!(limits(&fleet), 1);
    assert!(fleet.claim_now(&mut db, ids[0], at(2, 23, 59)).is_err());
    assert!(fleet.claim_at(&mut db, at(3, 0, 31)).unwrap().0.is_some());
}

#[test]
fn an_interval_runs_once_after_a_long_break() {
    let mut db = db();
    let mut fleet = Fleet::load(&db).unwrap();
    saved(&mut fleet, &mut db, "News", When::Every(60));
    let claim = fleet.claim_at(&mut db, at(3, 12, 10)).unwrap().0.unwrap();
    fleet.settle(&mut db, claim, answer("Ok"), at(3, 12, 11)).unwrap();
    assert!(fleet.claim_at(&mut db, at(3, 12, 30)).unwrap().0.is_none());
    assert!(fleet.claim_at(&mut db, at(3, 13, 0)).unwrap().0.is_some());
}

#[test]
fn pausing_deleting_and_the_profile_stop_a_run_on_its_way() {
    for stop in 0..4 {
        let mut db = db();
        let mut fleet = Fleet::load(&db).unwrap();
        let mut job = Job::asking(0, ask("News"), DAILY_NINE, at(1, 7, 0)).unwrap();
        if let Output::Ask(ask) = &mut job.output {
            ask.web = Some("ai news".into());
        }
        let id = fleet.save_job(&mut db, &job).unwrap();
        let mut claim = fleet.claim_at(&mut db, at(1, 9, 0)).unwrap().0.unwrap();
        assert!(fleet.renew(&mut db, &mut claim, at(1, 9, 1)).unwrap());
        match stop {
            0 => fleet.enable_job(&mut db, id, false).unwrap(),
            1 => fleet.delete_job(&mut db, id).unwrap(),
            2 => fleet.set_builtins(&mut db, 0, &[Builtin::Schedules]).unwrap(),
            _ => fleet.set_builtins(&mut db, 0, &[Builtin::Web]).unwrap(),
        }
        assert!(!fleet.renew(&mut db, &mut claim, at(1, 9, 2)).unwrap(), "{stop}");
        let settled = fleet.settle(&mut db, claim, answer("No"), at(1, 9, 3)).unwrap();
        assert_eq!(settled, Settled::Dropped, "{stop}");
        assert!(fleet.runs.is_empty());
        assert!(fleet.claim_at(&mut db, at(1, 9, 40)).unwrap().0.is_none());
        assert!(stop == 0 || fleet.claim_now(&mut db, id, at(1, 9, 41)).is_err());
    }
}

#[test]
fn a_paused_time_is_not_a_missed_one() {
    let mut db = db();
    let mut fleet = Fleet::load(&db).unwrap();
    let now = Local::now();
    let job = Job::asking(0, ask("News"), DAILY_NINE, now - Duration::days(9)).unwrap();
    let id = fleet.save_job(&mut db, &job).unwrap();
    fleet.enable_job(&mut db, id, false).unwrap();
    fleet.enable_job(&mut db, id, true).unwrap();
    let start: NaiveDate = fleet.jobs[0].start.parse().unwrap();
    assert!(start >= now.date_naive());
    assert!(fleet.jobs[0].period_due(now, now.date_naive()).is_none());
}

#[test]
fn a_clock_that_ran_ahead_does_not_stop_a_routine() {
    let mut db = db();
    let mut fleet = Fleet::load(&db).unwrap();
    let id = saved(&mut fleet, &mut db, "News", DAILY_NINE);
    db.execute("UPDATE bot_jobs SET period='2031-01-01'", []).unwrap();
    db.execute(
        "INSERT INTO bot_asks(job,lease,started,next) VALUES(?1,?2,?2,?2)",
        [id, at(30, 9, 0).timestamp_millis()],
    )
    .unwrap();
    assert!(fleet.claim_at(&mut db, at(1, 9, 0)).unwrap().0.is_some());
}

#[test]
fn a_routine_keeps_its_time_zone() {
    let mut db = db();
    let mut fleet = Fleet::load(&db).unwrap();
    let mut job = Job::asking(0, ask("News"), DAILY_NINE, at(1, 0, 0)).unwrap();
    let here = at(2, 12, 0).offset().local_minus_utc() / 60;
    // One hour east of this device, so nine o'clock there comes an hour earlier here.
    job.zone = Some(here + 60);
    job.start = "2026-06-02".into();
    fleet.save_job(&mut db, &job).unwrap();
    assert!(fleet.claim_at(&mut db, at(2, 7, 59)).unwrap().0.is_none());
    assert!(fleet.claim_at(&mut db, at(2, 8, 0)).unwrap().0.is_some());
}

#[test]
fn a_deleted_project_pauses_the_routine_and_says_so() {
    let mut db = db();
    let project = vestra_core::create_project(&db, "Toko".into(), String::new(), None).unwrap();
    let mut fleet = Fleet::load(&db).unwrap();
    let mut job = Job::asking(0, ask("Progress"), DAILY_NINE, at(1, 7, 0)).unwrap();
    job.restrict(&project);
    fleet.save_job(&mut db, &job).unwrap();
    db.execute("DELETE FROM projects WHERE id=?", [project.id]).unwrap();
    let (claim, told) = fleet.claim_at(&mut db, at(1, 9, 0)).unwrap();
    assert!(claim.is_none() && told && !fleet.jobs[0].enabled);
    assert_eq!(fleet.runs.len(), 1);
}

#[test]
fn a_run_reads_general_items_and_its_own_project_only() {
    let mut db = db();
    let own = vestra_core::create_project(&db, "Alpha".into(), String::new(), None).unwrap();
    let other = vestra_core::create_project(&db, "Beta".into(), String::new(), None).unwrap();
    for (title, project) in [("General", None), ("Mine", Some(own.id)), ("Secret", Some(other.id))] {
        db.execute(
            "INSERT INTO tasks(title,project_id,created_at,updated_at) VALUES(?,?,0,0)",
            params![title, project],
        )
        .unwrap();
        vestra_core::create_note(
            &db,
            format!("{title} meeting"),
            "Inbox".into(),
            String::new(),
            format!("Body {title}"),
            None,
            project,
        )
        .unwrap();
    }
    let mut fleet = Fleet::load(&db).unwrap();
    let bot = fleet
        .add_scoped(&mut db, "Rani".into(), String::new(), Some(own.id))
        .unwrap();
    let mut wants = ask("Summarize my tasks and the meeting");
    wants.reads = true;
    let mut job = Job::asking(0, wants, DAILY_NINE, at(1, 7, 0)).unwrap();
    let text = |job: &Job, off: &[Builtin]| material(&db, job, off, at(1, 9, 0)).unwrap();
    let (general, ids) = text(&job, &[]);
    assert!(general.contains("General") && !general.contains("Mine") && !general.contains("Secret"));
    assert_eq!(ids.len(), 1);
    assert_eq!(text(&job, &[Builtin::Workspace]).0, "");
    job.restrict(&own);
    job.bot = bot;
    let (limited, _) = text(&job, &[]);
    assert!(limited.contains("Mine") && !limited.contains("Secret") && !limited.contains("General"));
    job.bot = 0;
    let (both, _) = text(&job, &[]);
    assert!(both.contains("Mine") && both.contains("General") && !both.contains("Secret"));

    // One the user approved with every project reads them all and names them, but a limited bot
    // and one project stay what they are.
    let wide = |job: &mut Job| {
        let mut wants = job.ask().unwrap().clone();
        wants.all = true;
        job.rewrite(wants);
    };
    wide(&mut job);
    assert!(!text(&job, &[]).0.contains("Secret"));
    job.bot = bot;
    assert!(!text(&job, &[]).0.contains("Secret"));
    let mut wants = ask("Summarize my tasks and the meeting");
    (wants.reads, wants.all) = (true, true);
    let job = Job::asking(0, wants, DAILY_NINE, at(1, 7, 0)).unwrap();
    let (every, ids) = text(&job, &[]);
    assert!(every.contains("- Secret (backlog, medium, project Beta)") && every.contains("- Mine (") && every.contains("Body Secret"), "{every}");
    assert_eq!(ids.len(), 3);
    assert!(!every.contains("[not included]"), "{every}");
    db.execute("UPDATE projects SET status='archived' WHERE id=?", [other.id]).unwrap();
    assert!(!text(&job, &[]).0.contains("Secret"));
}

#[test]
fn a_report_says_how_many_tasks_it_did_not_read() {
    let db = db();
    Fleet::load(&db).unwrap();
    for n in 0..45 {
        db.execute("INSERT INTO tasks(title,created_at,updated_at) VALUES(?,0,0)", [format!("Task {n}")]).unwrap();
    }
    let mut wants = ask("Summarize my tasks");
    (wants.reads, wants.all) = (true, true);
    let job = Job::asking(0, wants, DAILY_NINE, at(1, 7, 0)).unwrap();
    let (text, ids) = material(&db, &job, &[], at(1, 9, 0)).unwrap();
    assert_eq!(ids.len(), 40);
    assert!(text.contains("45 open tasks in all"), "{text}");
}

#[test]
fn tells_ai_work_from_the_reports_on_this_device() {
    for (words, days, minute, what, web, reads) in [
        (
            "Setiap Senin jam 8 cari berita AI terbaru dan ringkas",
            1,
            480,
            "Cari berita AI terbaru dan ringkas",
            Some("berita AI terbaru"),
            false,
        ),
        (
            "tiap Jumat jam 4 sore buat ringkasan progres proyek Alpha",
            1 << 4,
            960,
            "Buat ringkasan progres proyek Alpha",
            None,
            true,
        ),
        (
            "every weekday at 9 draft a standup from my tasks",
            0b0011111,
            540,
            "Draft a standup from my tasks",
            None,
            true,
        ),
        (
            "Every morning search the latest rust news and summarize it",
            0b1111111,
            480,
            "Search the latest rust news and summarize it",
            Some("latest rust news"),
            false,
        ),
        (
            "Tulis ide konten Instagram setiap Senin dan Kamis pukul 10.30",
            0b0001001,
            630,
            "Tulis ide konten Instagram",
            None,
            false,
        ),
    ] {
        let found = wanted(words, &["Alpha"]).unwrap().unwrap();
        assert!(found.sure, "{words}");
        assert_eq!(found.when, When::Days(days, minute), "{words}");
        assert_eq!(found.ask.what, what);
        assert_eq!(found.ask.web.as_deref(), web, "{words}");
        assert_eq!(found.ask.reads, reads, "{words}");
    }
    for words in [
        "Setiap Senin 08:45 ringkas tugas",
        "Setiap Senin 08.30, tiga poin aja, khusus proyek Toko",
        "Tiap pagi siapin prioritas gue.",
        "Every Monday at 08:00 show tasks due by Friday at 17:00",
        "Setiap Senin jam 08.45 ringkas tugas, jangan yang selesai, hanya yang telat",
        "Setiap Senin jam 08.00 pantau semua tenggat",
        "Setiap kali rekonsiliasi, pakai nomor referensi dulu",
        "Every Monday at 9 remind me to call Budi",
        "Cari berita AI terbaru",
        "Every 2 hours check my tasks",
        "Setiap Senin jam 8 lewat 15 pagi cek tugas",
    ] {
        assert_eq!(wanted(words, &["Toko"]), None, "{words}");
    }
    let hourly = wanted("Every 2 hours find bitcoin news", &[]).unwrap().unwrap();
    assert_eq!(hourly.when, When::Every(120));
    assert!(wanted("Every 10 minutes write a poem", &[]).unwrap().is_ok_and(|w| {
        Job::asking(0, w.ask, w.when, at(1, 9, 0)).is_err()
    }));
    assert!(wanted("Setiap bulan tulis laporan keuangan", &[]).unwrap().is_err());
}

#[test]
fn finished_work_is_not_answered_with_open_tasks() {
    for words in [
        "Setiap Jumat jam 4 sore buat ringkasan tugas yang selesai minggu ini",
        "Every Friday at 4pm summarize the tasks done this week",
    ] {
        let found = wanted(words, &[]).unwrap().unwrap();
        assert!(found.sure && found.ask.reads, "{words}");
    }
    for words in [
        "Setiap Senin jam 8 tampilkan tugas, jangan yang selesai",
        "Every Monday at 8 show tasks that are not done",
    ] {
        assert_eq!(wanted(words, &[]), None, "{words}");
    }
}

#[test]
fn words_that_point_back_are_no_instruction() {
    for words in [
        "Lakukan setiap Senin jam 08.45",
        "Lakukan itu setiap hari jam 9 ya",
        "Do it every Monday at 8",
        "Do the same every weekday at 9",
        "Setiap Senin jam 8 aja",
    ] {
        assert!(matches!(wanted(words, &[]), Some(Err(_))), "{words}");
    }
    for words in ["Lakukan riset kompetitor setiap Senin jam 8", "Every Monday at 8 write a poem"] {
        assert!(matches!(wanted(words, &[]), Some(Ok(_))), "{words}");
    }
}

#[test]
fn a_short_reply_moves_only_the_time() {
    let held = When::Days(1, 480);
    for (words, next) in [
        ("geser ke jam 9", When::Days(1, 540)),
        ("jam 4 sore aja", When::Days(1, 960)),
        ("ganti hari Selasa", When::Days(2, 480)),
        ("every weekday at 7:30", When::Days(0b0011111, 450)),
        ("every 2 hours", When::Every(120)),
    ] {
        assert_eq!(retimed(words, held), Some(Ok(next)), "{words}");
    }
    for words in ["ringkas jadi tiga poin", "what is on Monday's list?", "cancel it"] {
        assert_eq!(retimed(words, held), None, "{words}");
    }
    assert_eq!(terms("Cari harga emas di internet"), "harga emas");
    assert_eq!(without_schedule("Setiap hari jam 7 pagi, 3 fakta sejarah"), "3 fakta sejarah");
}

#[test]
fn old_jobs_still_load_and_ai_routines_leave_local_ones_alone() {
    let mut db = db();
    let mut fleet = Fleet::load(&db).unwrap();
    let old = r#"{"id":0,"bot":0,"enabled":true,"request":"Tasks","project":null,"task":null,"last":null,"original":"Tasks","project_name":"","task_name":"","trigger":{"Regular":[127,540]},"output":"Brief","filter":"","draft":false,"start":"2026-06-01","zone":null,"legacy":false,"period":null}"#;
    db.execute(
        "INSERT INTO bot_jobs(bot,config,identity,enabled) VALUES(0,?,'old',1)",
        [old],
    )
    .unwrap();
    saved(&mut fleet, &mut db, "News", DAILY_NINE);
    assert_eq!(fleet.jobs.len(), 2);
    assert!(fleet.tick_at(&mut db, at(1, 9, 0)).unwrap());
    assert_eq!(fleet.runs.len(), 1);
    assert!(fleet.claim_at(&mut db, at(1, 9, 0)).unwrap().0.is_some());
}

#[test]
fn the_card_knows_the_next_run_and_how_many_a_week() {
    let job = Job::asking(0, ask("News"), When::Days(0b0001001, 480), at(3, 10, 0)).unwrap();
    let next = job.next_run(at(3, 10, 0)).unwrap();
    assert_eq!(next.to_string(), "2026-06-04 08:00:00");
    assert_eq!(job.runs_a_week(), 2);
    let often = Job::asking(0, ask("News"), When::Every(30), at(3, 10, 0)).unwrap();
    assert_eq!(often.next_run(at(3, 10, 45)).unwrap().to_string(), "2026-06-03 11:00:00");
    assert_eq!(often.runs_a_week(), 168);
}

#[test]
fn reminder_phrased_ai_routine_keeps_user_instruction() {
    let prompt = "ingetin saya tiap senin jam 9 soal apa aja yang perlu di siapkan di hari itu , informasi kurs, harga bonds, harga mm dll ya";
    let found = wanted(prompt, &[]).unwrap().unwrap();
    assert!(found.sure);
    assert_eq!(found.when, When::Days(0b0000001, 9 * 60));
    let what = found.ask.what.to_lowercase();
    assert!(
        what.contains("kurs") && what.contains("bonds") && what.contains("mm"),
        "expected user instruction preserved, got: {}",
        found.ask.what
    );
    assert!(found.ask.web.is_some());

    let morning = "ingetin saya tiap senin jam 9 pagi soal informasi kurs, harga bonds, harga mm";
    let found_morning = wanted(morning, &[]).unwrap().unwrap();
    assert_eq!(found_morning.when, When::Days(0b0000001, 9 * 60));
}

/// A schedule of 0.9.2 as it stands in a workspace, and what an older Vestra finds after an update.
#[test]
fn schedules_of_an_earlier_version_stay_the_same_schedules() {
    let ask = Ask { what: "Ringkas berita".into(), web: Some("berita".into()), all: true, ..Ask::default() };
    let raw = serde_json::to_string(&ask).unwrap();
    assert_eq!(raw, r#"{"what":"Ringkas berita","web":"berita","reads":false,"all":true}"#, "as 0.9.2 wrote it");
    #[derive(serde::Deserialize)]
    struct Before {
        what: String,
        web: Option<String>,
        #[allow(dead_code)]
        reads: bool,
    }
    let hunt = Hunt { about: vec!["Treasury".into()], chat: Some(3), ..Hunt::default() };
    let new = Ask { hunt: Some(hunt), ..ask };
    let before: Before = serde_json::from_str(&serde_json::to_string(&new).unwrap()).unwrap();
    assert_eq!((before.what, before.web), (new.what.clone(), new.web.clone()));
    let one = Job::asking(0, new.clone(), When::Days(1, 480), Local::now()).unwrap();
    let mut two = one.clone();
    two.greet(true);
    assert_eq!(one.identity().unwrap(), two.identity().unwrap());
}

fn deletion_fixture(fleet:&mut Fleet,db:&mut Connection,bot:i64,label:&str,folder:&std::path::Path)->i64{
    use super::super::{events,routine_models as models,ModelRef};
    let mut job=Job::asking(bot,Ask{what:format!("Notify me if a new task or deadline changes: {label}"),reads:true,..Default::default()},When::Every(60),at(1,8,0)).unwrap();
    job.approve(at(1,8,0));
    let id=fleet.save_job(db,&job).unwrap();
    let job=fleet.jobs.iter().find(|job|job.id==id).unwrap().clone();
    let primary=ModelRef{provider:"chatgpt".into(),via:"key".into(),model:"gpt-6.2-sol".into(),base:None};
    let checker=ModelRef{provider:"claude".into(),via:"key".into(),model:"claude-haiku-5-5".into(),base:None};
    models::save(db,id,&models::Policy{primary:Some(primary.clone()),fallback:None}).unwrap();
    events::save_trigger(db,&events::Watch{job:id,folder:folder.display().to_string(),filter:events::Filter{extensions:vec!["xlsx".into()],..Default::default()},hourly:Some(5),budget:None},"").unwrap();
    models::save_check(db,&job,checker,"Only urgent delivery reports".into()).unwrap();
    let filename=format!("synthetic-private-{label}.xlsx");
    std::fs::write(folder.join(&filename),b"synthetic").unwrap();
    let mut engine=events::Engine::default();
    engine.file(db,&events::FileEvent{job:id,name:filename,change:events::Change::Created},1).unwrap();
    events::queue_note(db,id,9999).unwrap();
    events::remember(db,id).unwrap();
    let mut claim=fleet.claim_now(db,id,at(1,10,0)).unwrap();
    claim.cost=Cost::call(Some(20));
    claim.attempts=vec![models::Attempt::new(primary,models::TokenUsage{input:Some(13),output:Some(7),total:Some(20)},"Answered",true)];
    fleet.settle(db,claim,answer(&format!("Retained report {label}")),at(1,10,1)).unwrap();
    id
}

fn routine_private_counts(db:&Connection,id:i64)->Vec<(&'static str,u64)>{
    let mut rows=Vec::new();
    for table in ["bot_event_watches","bot_event_log","bot_event_pending","bot_event_note_pending","bot_event_costs","bot_task_seen","bot_task_seen_jobs","bot_routine_attempts"]{
        let count=db.query_row(&format!("SELECT count(*) FROM {table} WHERE job=?"),[id],|row|row.get::<_,u64>(0)).unwrap();
        rows.push((table,count));
    }
    rows.push(("model setting",db.query_row("SELECT count(*) FROM settings WHERE key=?",[format!("routine.model.{id}")],|r|r.get(0)).unwrap()));
    rows.push(("checker setting",db.query_row("SELECT count(*) FROM settings WHERE key=?",[format!("routine.check.{id}")],|r|r.get(0)).unwrap()));
    rows
}

#[test]
fn deletion_red_explicit_job_removes_private_metadata_preserves_reports_and_late_completion(){
    use super::super::{events,routine_models as models,ModelRef};
    let dir=tempfile::tempdir().unwrap();
    let path=dir.path().join("deletion.db");
    let mut db=vestra_core::open_database(&path).unwrap();
    let mut fleet=Fleet::load(&db).unwrap();
    db.execute("INSERT INTO tasks(title,created_at,updated_at) VALUES('SYNTHETIC_PRIVATE_BASELINE',0,0)",[]).unwrap();
    // Verify actual existing schema: foreign-keyed source/pending/task rows cascade;
    // event audit/cost and route settings/attempts are not covered by those foreign keys.
    assert_eq!(db.query_row("PRAGMA foreign_keys",[],|r|r.get::<_,i64>(0)).unwrap(),1);
    for table in ["bot_event_watches","bot_event_pending","bot_event_note_pending","bot_task_seen","bot_task_seen_jobs"]{
        assert_eq!(db.query_row(&format!("SELECT count(*) FROM pragma_foreign_key_list('{table}') WHERE \"table\"='bot_jobs' AND on_delete='CASCADE'"),[],|r|r.get::<_,i64>(0)).unwrap(),1);
    }
    for table in ["bot_event_log","bot_event_costs","bot_routine_attempts"]{
        assert_eq!(db.query_row(&format!("SELECT count(*) FROM pragma_foreign_key_list('{table}')"),[],|r|r.get::<_,i64>(0)).unwrap(),0);
    }
    let target=deletion_fixture(&mut fleet,&mut db,0,"target-job",dir.path());
    let other=deletion_fixture(&mut fleet,&mut db,0,"other-job",dir.path());
    let kept=routine_private_counts(&db,other);
    assert!(routine_private_counts(&db,target).iter().all(|(_,count)|*count>0));
    let mut late=fleet.claim_now(&mut db,target,at(1,11,0)).unwrap();
    late.cost=Cost::call(Some(20));
    late.attempts=vec![models::Attempt::new(ModelRef{provider:"chatgpt".into(),via:"key".into(),model:"gpt-6.2-sol".into(),base:None},models::TokenUsage{input:Some(13),output:Some(7),total:Some(20)},"Answered",true)];
    fleet.delete_job(&mut db,target).unwrap();
    // Explicit routine deletion does not erase its already delivered bot report.
    assert_eq!(db.query_row("SELECT count(*) FROM bot_runs WHERE body='Retained report target-job'",[],|r|r.get::<_,u64>(0)).unwrap(),1);
    let dropped=fleet.settle(&mut db,late,answer("Must never resurrect"),at(1,11,1)).unwrap();
    assert_eq!(dropped,Settled::Dropped);
    events::record_rejected(&db,target,2,&["late-private-filename.xlsx".into()]).unwrap();
    assert_eq!(db.query_row("SELECT count(*) FROM bot_runs WHERE body='Must never resurrect'",[],|r|r.get::<_,u64>(0)).unwrap(),0);
    let deleted=routine_private_counts(&db,target);
    assert!(deleted.iter().all(|(_,count)|*count==0),"Orphaned private rows: {deleted:?}");
    assert!(models::save(&db,target,&models::Policy::default()).is_err(),"A stale settings dialog must not recreate deleted metadata");
    assert_eq!(routine_private_counts(&db,other),kept);
    drop(fleet);drop(db);
    let reopened=vestra_core::open_database(&path).unwrap();let _fleet=Fleet::load(&reopened).unwrap();
    assert!(routine_private_counts(&reopened,target).iter().all(|(_,count)|*count==0));
    assert_eq!(routine_private_counts(&reopened,other),kept);
    assert_eq!(reopened.query_row("SELECT count(*) FROM bot_runs WHERE body='Retained report target-job'",[],|r|r.get::<_,u64>(0)).unwrap(),1);
}

#[test]
fn deletion_red_explicit_bot_removes_only_its_routines_private_metadata(){
    let dir=tempfile::tempdir().unwrap();
    let path=dir.path().join("bot-deletion.db");
    let mut db=vestra_core::open_database(&path).unwrap();
    let mut fleet=Fleet::load(&db).unwrap();
    db.execute("INSERT INTO tasks(title,created_at,updated_at) VALUES('SYNTHETIC_PRIVATE_BASELINE',0,0)",[]).unwrap();
    let one=fleet.add(&mut db,"Deleted fixture bot".into(),String::new()).unwrap();
    let two=fleet.add(&mut db,"Retained fixture bot".into(),String::new()).unwrap();
    let target=deletion_fixture(&mut fleet,&mut db,one,"deleted-bot",dir.path());
    let retained=deletion_fixture(&mut fleet,&mut db,two,"retained-bot",dir.path());
    let kept=routine_private_counts(&db,retained);
    fleet.delete_bot(&mut db,one).unwrap();
    assert!(routine_private_counts(&db,target).iter().all(|(_,count)|*count==0),"Orphaned private rows: {:?}",routine_private_counts(&db,target));
    assert_eq!(routine_private_counts(&db,retained),kept);
    assert_eq!(db.query_row("SELECT count(*) FROM bot_runs WHERE body='Retained report retained-bot'",[],|r|r.get::<_,u64>(0)).unwrap(),1);
    drop(fleet);drop(db);
    let reopened=vestra_core::open_database(&path).unwrap();let _fleet=Fleet::load(&reopened).unwrap();
    assert!(routine_private_counts(&reopened,target).iter().all(|(_,count)|*count==0));
    assert_eq!(routine_private_counts(&reopened,retained),kept);
}
