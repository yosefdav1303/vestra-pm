use super::*;
use chrono::Duration;

fn db() -> Connection {
    vestra_core::open_database(":memory:".as_ref()).unwrap()
}

fn at(day: u32, hour: u32) -> DateTime<Local> {
    Local.with_ymd_and_hms(2026, 6, day, hour, 0, 0).unwrap()
}

fn task(db: &Connection, title: &str, project: Option<i64>, day: u32) -> i64 {
    db.execute(
        "INSERT INTO tasks(title,project_id,due_date,created_at,updated_at) VALUES(?1,?2,?3,0,0)",
        params![title, project, at(day, 9).timestamp()],
    )
    .unwrap();
    db.last_insert_rowid()
}

fn draft(db: &Connection, words: &str, prior: Option<&Job>) -> Job {
    parse_at(
        words,
        0,
        &vestra_core::list_projects(db).unwrap(),
        &vestra_core::list_tasks(db).unwrap(),
        prior,
        at(2, 7),
    )
    .unwrap()
    .unwrap()
}

#[test]
fn distinguishes_time_filters_due_dates_and_delayed_checks() {
    let db = db();
    let id = task(&db, "Invoice", None, 3);
    task(&db, "Later", None, 4);
    for words in [
        "Besok jam 9 ada tugas apa?",
        "What tasks do I have tomorrow at 9?",
    ] {
        let job = draft(&db, words, None);
        assert!(job.immediate());
        assert_eq!(job.report(&db, at(2, 7)).unwrap().tasks, [id]);
    }
    for words in [
        "Buat tugas cek invoice buat besok jam 9.",
        "Create a task to check invoices tomorrow at 9.",
        "Cari keputusan terakhir soal desain di proyek Toko",
        "Jangan kirim dulu, bikinin draf aja.",
        "Tolong urus proyek ini.",
    ] {
        assert!(parse(words, 0, &[], &[], None).is_none(), "{words}");
    }
    for words in [
        "Besok jam 09.00 tolong cek invoice mana yang telat.",
        "Tomorrow at 9 am please check which invoices are overdue.",
    ] {
        let j = draft(&db, words, None);
        assert!(!j.immediate() && !j.monitoring());
        assert!(j.summary().contains("09:00"));
    }
    for words in [
        "Setiap hari jam 8 cek tugas",
        "Review my tasks every day at 8",
    ] {
        assert!(parse(words, 0, &[], &[], None).unwrap().is_err());
    }
}

#[test]
fn clarification_and_context_keep_independent_jobs() {
    let mut db = db();
    let project = vestra_core::create_project(&mut db, "Toko".into(), String::new(), None).unwrap();
    let task = task(&db, "Kirim revisi desain", Some(project.id), 3);
    let mut fleet = Fleet::load(&db).unwrap();
    let mut query = draft(&db, "Pilih tugas terpenting hari ini", None);
    query.remember(&[task]);
    let watch = draft(&db, "Kalau tanggal berubah, kabarin.", Some(&query));
    assert_eq!(watch.task, Some(task));
    assert!(watch.monitoring());
    let restricted = draft(&db, "Yang proyek Toko saja.", Some(&query));
    assert!(restricted.immediate());
    assert_eq!(restricted.project, Some(project.id));
    let corrected = draft(
        &db,
        "Every Monday at 8 prepare my priorities 20:00",
        Some(&restricted),
    );
    assert!(corrected.summary().contains("20:00"));
    fleet.save_job(&mut db, &corrected).unwrap();
    let another = draft(
        &db,
        "Kalau tenggat desain mundur, kabarin.",
        Some(&fleet.jobs[0]),
    );
    fleet.save_job(&mut db, &another).unwrap();
    assert_eq!(fleet.jobs.len(), 2);
}

#[test]
fn scope_prevents_unfiltered_runs_and_deleting_the_bot_stops_work() {
    let mut db = db();
    let mut fleet = Fleet::load(&db).unwrap();
    let p = vestra_core::create_project(&mut db, "Toko".into(), String::new(), None).unwrap();
    let a = task(&db, "Project", Some(p.id), 3);
    task(&db, "Private", None, 2);
    let bot = fleet
        .add_scoped(&mut db, "Rani".into(), "Review".into(), Some(p.id))
        .unwrap();
    let mut job = draft(&db, "Priorities every day at 08:00", None);
    job.bot = bot;
    assert!(job.preview(&db).is_err());
    assert!(fleet.save_job(&mut db, &job).is_err());
    job.restrict(&p);
    assert_eq!(job.preview(&db).unwrap().tasks, [a]);
    fleet.save_job(&mut db, &job).unwrap();
    fleet
        .edit_bot(&mut db, bot, "Rani 2".into(), "New".into())
        .unwrap();
    fleet.delete_bot(&mut db, bot).unwrap();
    assert!(fleet.jobs.is_empty() && fleet.bots.len() == 1);
    assert!(!fleet.tick_at(&mut db, at(3, 8)).unwrap());
    assert!(job.preview(&db).is_err());
}

#[test]
fn deleting_a_bot_takes_only_what_is_its_own() {
    let mut db = db();
    let mut fleet = Fleet::load(&db).unwrap();
    let kept = task(&db, "Made by the bot", None, 3);
    let bots: Vec<i64> = ["Rani", "Budi"]
        .iter()
        .map(|name| fleet.add(&mut db, (*name).into(), "Review".into()).unwrap())
        .collect();
    let [gone, stays] = bots[..] else { panic!() };
    for bot in [0, gone, stays] {
        let mut job = draft(&db, "Review tasks every 2 hours", None);
        job.bot = bot;
        fleet.save_job(&mut db, &job).unwrap();
        for key in ["assistant.chats", "bot.reach", "memory"] {
            let key = if bot == 0 { key.to_owned() } else { format!("{key}.bot.{bot}") };
            vestra_core::write_setting(&db, &key, "words").unwrap();
        }
    }
    vestra_core::write_setting(&db, &format!("assistant.chats.bot.{gone}1"), "words").unwrap();
    fleet.tick_at(&mut db, at(3, 9)).unwrap();
    assert!(fleet.runs.iter().any(|run| run.bot == gone));

    assert!(fleet.delete_bot(&mut db, 0).is_err(), "Vestra itself stays");
    fleet.delete_bot(&mut db, gone).unwrap();
    let owners = |rows: Vec<i64>| rows.into_iter().collect::<std::collections::BTreeSet<_>>();
    let left = std::collections::BTreeSet::from([0, stays]);
    assert_eq!(owners(fleet.bots.iter().map(|bot| bot.id).collect()), left);
    assert_eq!(owners(fleet.jobs.iter().map(|job| job.bot).collect()), left);
    assert_eq!(owners(fleet.runs.iter().map(|run| run.bot).collect()), left);
    let keys: Vec<String> = db
        .prepare("SELECT key FROM settings WHERE value='words' ORDER BY key")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert_eq!(keys.len(), 7, "{keys:?}");
    assert!(!keys.iter().any(|key| key.ends_with(&format!(".bot.{gone}"))));
    let title: String = db.query_row("SELECT title FROM tasks WHERE id=?", [kept], |r| r.get(0)).unwrap();
    assert_eq!(title, "Made by the bot");
    // A new bot starts empty with a new durable identity.
    let next = fleet.add(&mut db, "Rani".into(), "Review".into()).unwrap();
    assert!(!fleet.jobs.iter().any(|job| job.bot == next) && !fleet.runs.iter().any(|run| run.bot == next));
}

#[test]
fn interval_fires_once_and_once_only_expires() {
    let mut db = db();
    let mut f = Fleet::load(&db).unwrap();
    let interval = draft(&db, "Review tasks every 2 hours", None);
    let id = f.save_job(&mut db, &interval).unwrap();
    assert!(!f.tick_at(&mut db, at(2, 8)).unwrap());
    assert!(f.tick_at(&mut db, at(2, 9)).unwrap());
    assert!(!f.tick_at(&mut db, at(2, 10)).unwrap());
    f.enable_job(&mut db, id, false).unwrap();
    let once = draft(&db, "Tomorrow at 09:00 please check overdue tasks", None);
    f.save_job(&mut db, &once).unwrap();
    assert!(!f.tick_at(&mut db, at(3, 8)).unwrap());
    assert!(f.tick_at(&mut db, at(4, 8)).unwrap());
    assert!(f.jobs.iter().all(|j| !j.enabled));
    assert!(f.runs[0].tasks.is_empty());
    assert!(!f.tick_at(&mut db, at(5, 8)).unwrap());
}

#[test]
fn english_follow_up_does_not_replace_the_saved_schedule() {
    let mut db = db();
    let p = vestra_core::create_project(&mut db, "Toko".into(), String::new(), None).unwrap();
    let first = task(&db, "Deliver", Some(p.id), 1);
    task(&db, "Private", None, 1);
    let mut f = Fleet::load(&db).unwrap();
    let old = draft(&db, "Every Monday at 08:45 show my priorities", None);
    f.save_job(&mut db, &old).unwrap();
    let edited = draft(
        &db,
        "Kayak tadi, tapi buat proyek Toko dan dalam bahasa Inggris.",
        Some(&f.jobs[0]),
    );
    assert!(edited.immediate());
    assert_eq!(edited.id, 0);
    let report = edited.report(&db, at(2, 7)).unwrap();
    assert_eq!(report.tasks, [first]);
    assert!(report.body.contains("Overdue"));
}

#[test]
fn role_filters_and_repeated_approval_use_the_confirmed_settings() {
    let mut db = db();
    let mut f = Fleet::load(&db).unwrap();
    let id = task(&db, "Urgent review", None, 1);
    db.execute("UPDATE tasks SET priority='urgent' WHERE id=?", [id])
        .unwrap();
    task(&db, "Medium review", None, 1);
    let mut job = draft(&db, "Setiap Senin 08:45 ringkas tugas", None);
    let base = job.clone();
    job.apply_instructions("Show only urgent tasks. Reply in English.");
    assert!(job.summary().contains("08:45"));
    assert!(job.english);
    assert_eq!(job.report(&db, at(2, 7)).unwrap().tasks, [id]);
    let key = f.save_job(&mut db, &job).unwrap();
    f = Fleet::load(&db).unwrap();
    assert_eq!(f.identical_job(&job).unwrap().id, key);
    assert!(f.identical_job(&base).is_none());
    assert_eq!(f.jobs[0].report(&db, at(2, 7)).unwrap().tasks, [id]);
}

#[test]
fn explicit_zone_filters_and_displays_the_same_time() {
    let db = db();
    let now = chrono::Utc
        .with_ymd_and_hms(2026, 6, 2, 1, 0, 0)
        .unwrap()
        .with_timezone(&Local);
    let when = now + Duration::hours(25);
    let id = task(&db, "Invoice", None, 2);
    db.execute("UPDATE tasks SET due_date=?", [when.timestamp()])
        .unwrap();
    let job = parse_at("Besok jam 09:00 WIB ada tugas apa?", 0, &[], &[], None, now)
        .unwrap()
        .unwrap();
    let report = job.report(&db, now).unwrap();
    assert_eq!(report.tasks, [id]);
    assert!(report.body.contains("2026-06-03 09:00"));
}

#[test]
fn monday_edit_keeps_project_and_schedule_after_restart() {
    let mut db = db();
    let p = vestra_core::create_project(&mut db, "Toko".into(), String::new(), None).unwrap();
    let id = task(&db, "Review invoice", Some(p.id), 2);
    task(&db, "Private", None, 3);
    let mut fleet = Fleet::load(&db).unwrap();
    let first = draft(
        &db,
        "Setiap Senin 08.30, tiga poin aja, khusus proyek Toko",
        None,
    );
    let edit = draft(&db, "Geser ke 08.45", Some(&first));
    assert_eq!(edit.project, Some(p.id));
    assert!(edit.summary().contains("08:45") && first.summary().contains("08:30"));
    assert_eq!(edit.report(&db, at(2, 7)).unwrap().tasks, [id]);
    assert!(fleet.jobs.is_empty() && fleet.runs.is_empty());
    let key = fleet.save_job(&mut db, &edit).unwrap();
    assert_eq!(fleet.save_job(&mut db, &edit).unwrap(), key);
    let mut fleet = Fleet::load(&db).unwrap();
    assert_eq!(fleet.jobs.len(), 1);
    assert_eq!(fleet.jobs[0].project, Some(p.id));
    assert!(
        !fleet
            .tick_at(&mut db, at(8, 8) + Duration::minutes(44))
            .unwrap()
    );
    assert!(fleet.tick_at(&mut db, at(9, 11)).unwrap());
    assert!(
        !Fleet::load(&db)
            .unwrap()
            .tick_at(&mut db, at(10, 11))
            .unwrap()
    );
    assert_eq!(fleet.runs[0].tasks, [id]);
    assert_eq!(fleet.runs[0].at, at(9, 11).timestamp_millis());
    let edit = draft(&db, "Move to 09:15", Some(&fleet.jobs[0]));
    assert_eq!(fleet.save_job(&mut db, &edit).unwrap(), key);
    assert!(!fleet.tick_at(&mut db, at(9, 12)).unwrap());
    assert!(fleet.tick_at(&mut db, at(15, 10)).unwrap());
}

#[test]
fn only_requested_postponement_notifies_and_pause_is_independent() {
    let mut db = db();
    let id = task(&db, "Kirim revisi desain", None, 6);
    let mut f = Fleet::load(&db).unwrap();
    let watch = draft(
        &db,
        "Kalau tenggat desain mundur, siapkan pesan buat klien.",
        None,
    );
    assert_eq!(watch.task, Some(id));
    let watch_id = f.save_job(&mut db, &watch).unwrap();
    let daily = draft(&db, "Show priorities every Friday at 08:45", None);
    let daily_id = f.save_job(&mut db, &daily).unwrap();
    assert_eq!(
        f.pause_match("Udah, stop yang laporan Jumat.", 0)
            .unwrap()
            .unwrap(),
        daily_id
    );
    for day in [4, 8] {
        db.execute("UPDATE tasks SET due_date=?", [at(day, 9).timestamp()])
            .unwrap();
        f.tick_at(&mut db, at(2, 7)).unwrap();
    }
    db.execute("UPDATE tasks SET status='done'", []).unwrap();
    f.tick_at(&mut db, at(2, 7)).unwrap();
    assert_eq!(f.runs.len(), 1);
    assert!(
        f.runs[0]
            .body
            .contains("2026-06-04 09:00 → 2026-06-08 09:00")
    );
    f.enable_job(&mut db, watch_id, false).unwrap();
    assert!(f.jobs.iter().any(|j| j.id == daily_id && j.enabled));
    f.delete_job(&mut db, watch_id).unwrap();
    assert_eq!(f.jobs.len(), 1);
    assert_eq!(f.runs.len(), 1);
}

#[test]
fn first_open_waits_for_user_interaction_after_midnight() {
    let mut db = db();
    task(&db, "Invoice", None, 2);
    let mut f = Fleet::load(&db).unwrap();
    let job = draft(&db, "Tiap pagi siapin prioritas gue.", None);
    f.save_job(&mut db, &job).unwrap();
    assert!(!f.tick_at(&mut db, at(3, 0)).unwrap());
    f.opened = at(3, 10).date_naive();
    assert!(f.tick_at(&mut db, at(3, 10)).unwrap());
    assert!(!f.tick_at(&mut db, at(3, 11)).unwrap());
}

#[test]
fn migration_is_idempotent_and_preserves_v1_baselines() {
    let mut db = db();
    db.execute_batch("CREATE TABLE bots (id INTEGER PRIMARY KEY, name TEXT NOT NULL, instructions TEXT NOT NULL, daily INTEGER DEFAULT 0, hour INTEGER DEFAULT 9, watch INTEGER DEFAULT 0, last_day TEXT);
        INSERT INTO bots VALUES(0,'Vestra','',1,7,1,'2026-06-02'),(1,'Rani','',0,8,0,NULL);
        CREATE TABLE bot_deadlines (bot INTEGER,task INTEGER,due INTEGER,title TEXT,PRIMARY KEY(bot,task));
        CREATE TABLE bot_runs (id INTEGER PRIMARY KEY AUTOINCREMENT, bot INTEGER, title TEXT, body TEXT, at INTEGER,status TEXT);
        INSERT INTO bot_runs VALUES(1,0,'Old','Review',0,'pending');").unwrap();
    let task = task(&db, "Invoice", None, 3);
    db.execute(
        "INSERT INTO bot_deadlines VALUES(0,?,?,'Invoice')",
        params![task, at(2, 9).timestamp()],
    )
    .unwrap();
    for _ in 0..2 {
        let f = Fleet::load(&db).unwrap();
        assert_eq!(f.jobs.len(), 2);
        assert!(f.jobs.iter().all(|j| j.bot == 0));
        assert_eq!(f.runs.len(), 1);
    }
    let mut f = Fleet::load(&db).unwrap();
    assert!(f.tick_at(&mut db, at(2, 15)).unwrap());
    assert_eq!(f.runs.len(), 2);
    assert!(f.runs[0].body.contains("2026-06-02"));
    assert!(f.tick_at(&mut db, at(3, 13)).unwrap());
    assert!(
        !Fleet::load(&db)
            .unwrap()
            .tick_at(&mut db, at(3, 15))
            .unwrap()
    );
    f.resolve(&mut db, 1, true).unwrap();
    assert!(f.runs.iter().any(|r| r.id == 1 && r.note.is_some()));
}

const EVERY_DAY: u8 = 0b1111111;

/// Wednesday 23 December 2026 in the computer's local time.
fn december(hour: u32) -> DateTime<Local> {
    Local.with_ymd_and_hms(2026, 12, 23, hour, 0, 0).unwrap()
}

fn ask(words: &str, prior: Option<&Job>) -> Option<Result<Job, String>> {
    parse_at(words, 0, &[], &[], prior, december(10))
}

fn asked(words: &str) -> Job {
    ask(words, None)
        .unwrap_or_else(|| panic!("not understood: {words}"))
        .unwrap_or_else(|e| panic!("{words}: {e}"))
}

/// Saves the job and runs the real scheduler for eight days to see when it reports.
fn times(job: &Job) -> Vec<String> {
    let mut db = db();
    let mut fleet = Fleet::load(&db).unwrap();
    fleet.save_job(&mut db, job).unwrap();
    let mut found = Vec::new();
    for quarter in 0..8 * 96 {
        let now = december(10) + Duration::minutes(quarter * 15);
        if fleet.tick_at(&mut db, now).unwrap() {
            found.push(now.format("%a %d %b %H:%M").to_string());
        }
    }
    found
}

#[test]
fn recurring_days_and_day_parts_run_at_the_requested_local_time() {
    for (words, expected) in [
        (
            "Setiap hari Minggu jam 11 siang ringkas tugas",
            &["Sun 27 Dec 11:00"][..],
        ),
        (
            "Every Sunday at 11 in the morning summary of my tasks",
            &["Sun 27 Dec 11:00"],
        ),
        ("Every Sunday at 11 am show my tasks", &["Sun 27 Dec 11:00"]),
        (
            "Setiap Senin dan Kamis pukul 08.45 ringkas tugas",
            &["Thu 24 Dec 08:45", "Mon 28 Dec 08:45", "Thu 31 Dec 08:45"],
        ),
        (
            "Every Monday and Thursday at 08:45 show my tasks",
            &["Thu 24 Dec 08:45", "Mon 28 Dec 08:45", "Thu 31 Dec 08:45"],
        ),
        (
            "Setiap Jumat jam 12 malam ringkas tugas",
            &["Fri 25 Dec 00:00"],
        ),
        (
            "Every Friday at 12 midnight show my tasks",
            &["Fri 25 Dec 00:00"],
        ),
        (
            "Every Friday at midnight show my tasks",
            &["Fri 25 Dec 00:00"],
        ),
        (
            "Setiap Jumat jam 00.00 malam ringkas tugas",
            &["Fri 25 Dec 00:00"],
        ),
        (
            "Setiap Sabtu jam 1 siang ringkas tugas",
            &["Sat 26 Dec 13:00"],
        ),
        (
            "Setiap Sabtu jam 1 malam ringkas tugas",
            &["Sat 26 Dec 01:00"],
        ),
        (
            "Setiap Sabtu jam 9 malam ringkas tugas",
            &["Sat 26 Dec 21:00"],
        ),
        (
            "Every Saturday at 12 noon show my tasks",
            &["Sat 26 Dec 12:00"],
        ),
        (
            "Setiap Sabtu jam setengah 9 pagi ringkas tugas",
            &["Sat 26 Dec 08:30"],
        ),
    ] {
        assert_eq!(times(&asked(words)), expected, "{words}");
    }
}

#[test]
fn day_lists_ranges_and_hours_keep_every_requested_day() {
    for (words, days, minute) in [
        (
            "Setiap Senin, Rabu, dan Jumat jam 08.00 ringkas tugas",
            0b0010101,
            480,
        ),
        (
            "Every Monday, Wednesday and Friday at 08:00 show my tasks",
            0b0010101,
            480,
        ),
        (
            "Setiap Senin sampai Kamis jam 08.00 ringkas tugas",
            0b0001111,
            480,
        ),
        (
            "Every Monday to Friday at 08:00 show my tasks",
            0b0011111,
            480,
        ),
        ("Setiap Senin-Jumat jam 08.00 ringkas tugas", 0b0011111, 480),
        (
            "Setiap Minggu dan Rabu jam 08.00 ringkas tugas",
            0b1000100,
            480,
        ),
        ("Show my tasks on Mondays at 08:00", 0b0000001, 480),
        (
            "Setiap Minggu, Senin, dan Rabu jam 08.00 ringkas tugas",
            0b1000101,
            480,
        ),
        ("Setiap hari jam 08.45 ringkas tugas malam", EVERY_DAY, 525),
        ("Setiap Senin jam 8 lewat 15 pagi cek tugas", 1, 495),
        ("Every weekday at 8:30 p.m. show my tasks", 0b0011111, 1230),
        ("Setiap akhir pekan jam 08.00 ringkas tugas", 0b1100000, 480),
        ("Setiap jam 8 pagi cek tugas", EVERY_DAY, 480),
        ("Setiap malam jam 9 cek tugas", EVERY_DAY, 1260),
        ("Setiap hari jam delapan malam cek tugas", EVERY_DAY, 1200),
        ("Everyday at 8 pm check my tasks", EVERY_DAY, 1200),
    ] {
        assert_eq!(
            asked(words).trigger,
            jobs::Trigger::Regular(days, Some(minute)),
            "{words}"
        );
    }
    assert_eq!(
        asked("Setiap jam cek tugas").trigger,
        jobs::Trigger::Interval(60)
    );
    assert_eq!(
        asked("Every two hours check my tasks").trigger,
        jobs::Trigger::Interval(120)
    );
    let summary = asked("Every Monday and Thursday at 08:45 show my tasks").summary();
    assert!(
        summary.contains(t("Monday")) && summary.contains(t("Thursday")),
        "{summary}"
    );
}

#[test]
fn unclear_or_unsupported_repeats_ask_instead_of_running_daily() {
    for words in [
        "Setiap minggu jam 08.00 ringkas tugas",
        "Tiap minggu, Senin jam 08.00 ringkas tugas",
        "Every week at 08:00 show my tasks",
        "Setiap bulan jam 08.00 ringkas tugas",
        "Every two weeks at 08:00 show my tasks",
        "Every other Monday at 08:00 show my tasks",
        "Setiap 2 hari jam 08.00 ringkas tugas",
        "Setiap tanggal 1 jam 08.00 ringkas tugas",
        "Setiap Senin jam 8 ringkas tugas",
    ] {
        assert!(ask(words, None).unwrap().is_err(), "{words}");
    }
    assert_eq!(
        asked("Setiap minggu di hari Senin jam 08.00 ringkas tugas").trigger,
        jobs::Trigger::Regular(1, Some(480))
    );
}

#[test]
fn filter_times_and_deadlines_never_become_a_schedule() {
    for words in [
        "Which tasks are due this week?",
        "Tugas apa yang jatuh tempo minggu ini?",
        "Show every overdue task",
        "Tampilkan setiap tugas yang telat",
        "Show overdue tasks for each client",
        "Tugas dengan tenggat hari Jumat apa saja?",
        "Laporan harian tugas",
        "Show my daily review",
    ] {
        // None leaves the question to the assistant, which has no scheduler.
        let job = ask(words, None).transpose().unwrap();
        assert!(job.is_none_or(|j| j.immediate()), "{words}");
    }
    let friday = asked("What tasks are due on Friday?");
    assert_eq!(friday.output, jobs::Output::Due("2026-12-25".into(), None));

    let weekly = asked("Setiap Senin jam 08.00 tampilkan tugas jatuh tempo minggu ini");
    assert_eq!(weekly.trigger, jobs::Trigger::Regular(1, Some(480)));
    let monday = asked("Every Monday at 08:00 show tasks due by Friday at 17:00");
    assert_eq!(monday.trigger, jobs::Trigger::Regular(1, Some(480)));

    let once = asked("Hari Minggu jam 11 siang tolong cek tugas yang telat");
    assert_eq!(once.trigger, jobs::Trigger::Once("2026-12-27".into(), 660));
    assert_eq!(times(&once), ["Sun 27 Dec 11:00"]);
}

#[test]
fn edits_keep_one_time_checks_and_intervals_as_they_are() {
    let once = asked("Tomorrow at 09:00 please check overdue tasks");
    let moved = ask("Move it to 10:30", Some(&once)).unwrap().unwrap();
    assert_eq!(moved.trigger, jobs::Trigger::Once("2026-12-24".into(), 630));
    let now = asked("Show my tasks");
    assert!(
        ask("Yang hari Jumat saja", Some(&now))
            .unwrap()
            .unwrap()
            .immediate()
    );
    let hourly = asked("Every 2 hours check my tasks");
    let limited = ask("Only overdue tasks", Some(&hourly)).unwrap().unwrap();
    assert_eq!(limited.trigger, jobs::Trigger::Interval(120));
    let monday = asked("Setiap Senin jam 08.45 ringkas tugas");
    for words in ["Geser dari Senin ke Selasa", "Move Monday to Tuesday"] {
        let moved = ask(words, Some(&monday)).unwrap().unwrap();
        assert_eq!(
            moved.trigger,
            jobs::Trigger::Regular(2, Some(525)),
            "{words}"
        );
    }
}

#[test]
fn a_late_approval_does_not_report_times_that_already_passed() {
    let mut db = db();
    let mut fleet = Fleet::load(&db).unwrap();
    let mut job = asked("Setiap Senin dan Kamis pukul 08.45 ringkas tugas");
    let friday = december(10) + Duration::days(2);
    job.approve(friday);
    fleet.save_job(&mut db, &job).unwrap();
    assert!(!fleet.tick_at(&mut db, friday).unwrap());
    let monday = december(8) + Duration::days(5);
    assert!(!fleet.tick_at(&mut db, monday).unwrap());
    assert!(fleet.tick_at(&mut db, monday + Duration::hours(1)).unwrap());
    let mut fleet = Fleet::load(&db).unwrap();
    assert!(!fleet.tick_at(&mut db, monday + Duration::hours(2)).unwrap());
}

#[test]
fn a_job_says_which_part_of_the_request_it_does_not_cover() {
    for words in [
        "Tugas apa yang jatuh tempo minggu ini?",
        "Setiap Senin jam 08.00 tampilkan tugas jatuh tempo minggu ini",
        "Every Monday at 08:00 show tasks due by Friday",
        "Every day at 08:00 show tasks due tomorrow",
        "Setiap Senin jam 08.00 pantau semua tenggat",
    ] {
        assert!(asked(words).gap().is_some(), "{words}");
    }
    for words in [
        "Setiap Senin jam 08.00 ringkas tugas",
        "What tasks are due on Friday?",
        "Pantau semua tenggat",
    ] {
        assert!(asked(words).gap().is_none(), "{words}");
    }
}

fn status(db: &Connection, id: i64) -> Option<String> {
    use rusqlite::OptionalExtension;
    db.query_row("SELECT status FROM bot_runs WHERE id=?", [id], |r| r.get(0))
        .optional()
        .unwrap()
}

fn listed(report: &Report) -> usize {
    report
        .body
        .lines()
        .filter(|line| line.starts_with("TSK-"))
        .count()
}

#[test]
fn a_section_shows_thirty_tasks_and_says_when_more_exist() {
    let db = db();
    for n in 1..=30 {
        task(&db, &format!("Late {n}"), None, 1);
    }
    let mut job = draft(&db, "Which tasks are overdue?", None);
    job.english = true;
    let full = job.report(&db, at(2, 7)).unwrap();
    assert_eq!((listed(&full), full.tasks.len()), (30, 30));
    assert!(full.body.starts_with("Tasks · 30\nTSK-"), "{}", full.body);
    assert!(!full.body.contains("Showing"), "{}", full.body);

    let hidden = task(&db, "Late 31", None, 1);
    let cut = job.report(&db, at(2, 7)).unwrap();
    assert_eq!((listed(&cut), cut.tasks.len()), (30, 30));
    assert!(!cut.tasks.contains(&hidden));
    assert!(
        cut.body.starts_with(
            "Tasks · 31\nOverdue · Showing 30 of 31 tasks. See the rest in Tasks.\nTSK-"
        ),
        "{}",
        cut.body
    );
}

#[test]
fn a_long_overdue_section_does_not_hide_tasks_due_today() {
    let db = db();
    for n in 1..=31 {
        task(&db, &format!("Late {n}"), None, 1);
    }
    let today = task(&db, "Today", None, 2);
    let mut job = Job::legacy(0, Some(7)).unwrap();
    job.english = true;
    let report = job.report(&db, at(2, 7)).unwrap();
    assert!(report.tasks.contains(&today));
    assert_eq!(listed(&report), 31);
    assert!(report.body.starts_with("Tasks · 32\n"), "{}", report.body);
    assert_eq!(
        report.body.matches("Showing 30 of 31 tasks.").count(),
        1,
        "{}",
        report.body
    );
}

#[test]
fn top_three_says_how_many_tasks_it_left_out() {
    let db = db();
    for n in 1..=3 {
        task(&db, &format!("Late {n}"), None, 1);
    }
    let mut job = draft(&db, "Pilih tugas terpenting hari ini", None);
    job.english = true;
    let full = job.report(&db, at(2, 7)).unwrap();
    assert!(!full.body.contains("Showing"), "{}", full.body);
    task(&db, "Later", None, 9);
    let cut = job.report(&db, at(2, 7)).unwrap();
    assert_eq!((listed(&cut), cut.tasks.len()), (3, 3));
    assert!(
        cut.body
            .starts_with("Tasks · 4\nShowing 3 of 4 tasks. See the rest in Tasks.\nTSK-"),
        "{}",
        cut.body
    );
}

#[test]
fn empty_and_same_named_projects_count_only_their_own_tasks() {
    let mut db = db();
    let mut project =
        || vestra_core::create_project(&mut db, "Toko".into(), String::new(), None).unwrap();
    let (first, second, empty) = (project(), project(), project());
    for n in 1..=31 {
        task(&db, &format!("First {n}"), Some(first.id), 1);
    }
    let only = task(&db, "Second", Some(second.id), 1);
    let mut job = draft(&db, "Which tasks are overdue?", None);
    job.english = true;

    job.restrict(&first);
    let report = job.report(&db, at(2, 7)).unwrap();
    assert!(report.body.starts_with("Tasks · 31\n"), "{}", report.body);
    assert!(!report.tasks.contains(&only));

    job.restrict(&second);
    let report = job.report(&db, at(2, 7)).unwrap();
    assert_eq!(report.tasks, [only]);
    assert!(!report.body.contains("Showing"), "{}", report.body);

    job.restrict(&empty);
    let report = job.report(&db, at(2, 7)).unwrap();
    assert!(report.tasks.is_empty());
    assert_eq!(report.body, "No matching tasks.");
}

#[test]
fn a_change_report_keeps_every_change_because_the_baseline_moves_on() {
    let mut db = db();
    for n in 1..=31 {
        task(&db, &format!("Moved {n}"), None, 3);
    }
    let mut fleet = Fleet::load(&db).unwrap();
    let watch = draft(&db, "Pantau semua tenggat", None);
    fleet.save_job(&mut db, &watch).unwrap();
    db.execute("UPDATE tasks SET due_date=?", [at(4, 9).timestamp()])
        .unwrap();
    assert!(fleet.tick_at(&mut db, at(2, 8)).unwrap());
    assert_eq!(fleet.runs[0].tasks.len(), 31);
    assert_eq!(fleet.runs[0].body.matches("TSK-").count(), 31);
    assert!(!fleet.tick_at(&mut db, at(2, 9)).unwrap());
}

#[test]
fn fifty_one_unreviewed_reports_are_all_kept() {
    let mut db = db();
    task(&db, "Invoice", None, 1);
    let mut fleet = Fleet::load(&db).unwrap();
    for kept in 1..=51 {
        fleet.run_now(&mut db, 0).unwrap();
        assert_eq!(fleet.runs.len(), kept);
    }
    assert!(fleet.runs.iter().all(|run| run.status == "pending"));
}

#[test]
fn only_reviewed_reports_without_links_leave_after_fifty() {
    let mut db = db();
    task(&db, "Invoice", None, 1);
    let mut fleet = Fleet::load(&db).unwrap();
    let other = fleet
        .add(&mut db, "Rani".into(), String::new())
        .unwrap();
    let report = |fleet: &mut Fleet, db: &mut Connection, bot| {
        fleet.run_now(db, bot).unwrap();
        fleet.runs[0].id
    };
    let pending = report(&mut fleet, &mut db, 0);
    let saved = report(&mut fleet, &mut db, 0);
    fleet.resolve(&mut db, saved, true).unwrap();
    let linked = report(&mut fleet, &mut db, 0);
    // A task made from a report by an older version keeps that report.
    db.execute("UPDATE bot_runs SET follow_up=(SELECT min(id) FROM tasks) WHERE id=?", [linked]).unwrap();
    fleet.resolve(&mut db, linked, false).unwrap();
    let elsewhere = report(&mut fleet, &mut db, other);
    fleet.resolve(&mut db, elsewhere, false).unwrap();
    let mut dismissed = Vec::new();
    for _ in 0..50 {
        let id = report(&mut fleet, &mut db, 0);
        fleet.resolve(&mut db, id, false).unwrap();
        dismissed.push(id);
    }
    report(&mut fleet, &mut db, 0);
    assert_eq!(status(&db, dismissed[0]).as_deref(), Some("dismissed"));

    let last = report(&mut fleet, &mut db, 0);
    fleet.resolve(&mut db, last, false).unwrap();
    report(&mut fleet, &mut db, 0);
    assert_eq!(status(&db, dismissed[0]), None);
    assert_eq!(status(&db, dismissed[1]).as_deref(), Some("dismissed"));
    assert_eq!(status(&db, pending).as_deref(), Some("pending"));
    assert_eq!(status(&db, saved).as_deref(), Some("saved"));
    assert_eq!(status(&db, linked).as_deref(), Some("dismissed"));
    assert_eq!(status(&db, elsewhere).as_deref(), Some("dismissed"));
}

#[test]
fn empty_reports_are_trimmed_on_their_own_and_never_push_out_unreviewed_ones() {
    let mut db = db();
    let late = task(&db, "Invoice", None, 1);
    let mut fleet = Fleet::load(&db).unwrap();
    let job = draft(&db, "Which tasks are overdue?", None);
    let pending = fleet.run_job(&mut db, &job).unwrap();
    db.execute("UPDATE tasks SET status='done' WHERE id=?", [late])
        .unwrap();
    for _ in 0..51 {
        fleet.run_job(&mut db, &job).unwrap();
    }
    let empty = fleet.runs.iter().filter(|run| run.status == "read").count();
    assert_eq!((empty, fleet.runs.len()), (50, 51));
    assert_eq!(status(&db, pending).as_deref(), Some("pending"));
}

#[test]
fn a_weekly_job_reports_the_last_seven_days_of_its_project() {
    let mut db = db();
    let toko = vestra_core::create_project(&mut db, "Toko".into(), String::new(), None).unwrap();
    let other = vestra_core::create_project(&mut db, "Lain".into(), String::new(), None).unwrap();
    let new = |title: &str, project: i64, made: i64| {
        let id = task(&db, title, Some(project), 20);
        db.execute("UPDATE tasks SET created_at=? WHERE id=?", params![made, id])
            .unwrap();
        id
    };
    let sunday = new("Sunday work", toko.id, at(7, 15).timestamp());
    new("Old work", toko.id, at(1, 0).timestamp() - 1);
    new("Other work", other.id, at(7, 15).timestamp());
    let late = task(&db, "Late work", Some(toko.id), 5);

    let words = "Every Monday at 08:45 send a weekly digest for project Toko";
    let mut job = draft(&db, words, None);
    job.priority = Some("urgent".into());
    assert!(job.report_weekly());
    assert!(job.summary().contains("Toko") && job.priority.is_none());
    // Monday morning, when the calendar week has nothing in it yet.
    let mut fleet = Fleet::load(&db).unwrap();
    fleet.save_job(&mut db, &job).unwrap();
    assert!(fleet.tick_at(&mut db, at(8, 9)).unwrap());
    let run = &fleet.runs[0];
    assert!(run.title.contains("Toko"), "{}", run.title);
    assert_eq!(run.tasks, [late, sunday], "{}", run.body);
    assert!(run.body.contains("2026-06-01 / 2026-06-08"), "{}", run.body);
    assert!(!run.body.contains("Old work") && !run.body.contains("Other work"));

    // A later change of time keeps the report.
    let moved = draft(&db, "Move to 09:15", Some(&fleet.jobs[0]));
    assert_eq!(moved.output, jobs::Output::Weekly);
    assert!(!Job::new(0, words).report_weekly());

    // Nothing is left out without a word.
    for n in 0..31 {
        task(&db, &format!("Late {n}"), Some(toko.id), 4);
    }
    let body = moved.report(&db, at(8, 9)).unwrap().body;
    assert!(body.contains(&t("Showing {0} of {1} tasks. See the rest in Tasks.")
        .replace("{0}", "30")
        .replace("{1}", "32")));
}

#[test]
fn a_bot_with_schedules_off_keeps_its_jobs_but_runs_none() {
    let mut db = db();
    task(&db, "Invoice", None, 2);
    let mut f = Fleet::load(&db).unwrap();
    let job = draft(&db, "Tiap pagi siapin prioritas gue.", None);
    f.save_job(&mut db, &job).unwrap();
    f.opened = at(3, 10).date_naive();
    f.set_builtins(&mut db, 0, &[Builtin::Schedules]).unwrap();
    assert!(!f.tick_at(&mut db, at(3, 10)).unwrap());
    assert!(f.jobs.iter().all(|j| j.enabled) && f.jobs.len() == 1);
    f.set_builtins(&mut db, 0, &[]).unwrap();
    assert!(f.tick_at(&mut db, at(3, 11)).unwrap());
}

#[test]
fn ordinary_question_after_routine_does_not_repeat_the_schedule() {
    let monday = asked("Setiap Senin jam 09:00 ringkas tugas");
    for words in [
        "anda tau apa aja tentang trasury system analyst",
        "apa saja yang dikerjakan treasury system analyst?",
        "what is the only thing to watch in bond pricing?",
    ] {
        assert!(
            ask(words, Some(&monday)).is_none(),
            "ordinary question should not repeat schedule: {words}"
        );
    }
    assert!(
        ask(
            "ingetin saya tiap senin jam 9 soal apa aja yang perlu di siapkan di hari itu , informasi kurs, harga bonds, harga mm dll ya",
            None
        )
        .is_none(),
        "non-task reminder prompt should not become a local task report"
    );
}

#[test]
fn additional_schedule_and_retimed_interval_are_independent() {
    let mut db = db();
    let mut fleet = Fleet::load(&db).unwrap();
    let first = draft(&db, "Review tasks every Monday at 08:00", None);
    let id = fleet.save_job(&mut db, &first).unwrap();
    let other = draft(&db, "Also show overdue tasks every Friday at 17:00", Some(&fleet.jobs[0]));
    assert_ne!(fleet.save_job(&mut db, &other).unwrap(), id);
    assert_eq!(fleet.jobs.len(), 2);

    let mut db = super::v2_tests::db();
    let mut fleet = Fleet::load(&db).unwrap();
    let mut job = draft(&db, "Review tasks every 1 hour", None);
    job.id = fleet.save_job(&mut db, &job).unwrap();
    let now = at(2, 7) + Duration::hours(100);
    assert!(fleet.tick_at(&mut db, now).unwrap());
    job.approve(now);
    fleet.save_job(&mut db, &job).unwrap();
    assert!(fleet.tick_at(&mut db, now + Duration::hours(1)).unwrap());
}

#[test]
fn old_reports_load_on_demand_and_completed_checks_cannot_resume() {
    let mut db = db();
    let mut fleet = Fleet::load(&db).unwrap();
    task(&db, "Invoice", None, 1);
    let once = draft(&db, "Tomorrow at 09:00 please check overdue tasks", None);
    let id = fleet.save_job(&mut db, &once).unwrap();
    assert!(fleet.tick_at(&mut db, at(3, 9)).unwrap());
    assert!(fleet.enable_job(&mut db, id, true).is_err());
    let original = fleet.runs[0].clone();
    let interval = draft(&db, "Review tasks every 1 minute", None);
    fleet.save_job(&mut db, &interval).unwrap();
    for minute in 1..=55 {
        fleet.tick_at(&mut db, at(3, 9) + Duration::minutes(minute)).unwrap();
    }
    let fleet = Fleet::load(&db).unwrap();
    assert_eq!(fleet.runs.iter().filter(|run| !run.body.is_empty()).count(), 50);
    let read = fleet.report(&db, original.id).unwrap();
    assert_eq!(read.body, original.body);
    assert_eq!(read.tasks, original.tasks);
}

#[test]
fn leaving_priority_filter_is_not_a_removed_deadline() {
    let mut db = db();
    let mut fleet = Fleet::load(&db).unwrap();
    let id = task(&db, "Invoice", None, 3);
    db.execute("UPDATE tasks SET priority='urgent' WHERE id=?", [id]).unwrap();
    let mut job = draft(&db, "Monitor all due dates", None);
    job.apply_instructions("Only urgent tasks. In English.");
    fleet.save_job(&mut db, &job).unwrap();
    db.execute("UPDATE tasks SET priority='medium' WHERE id=?", [id]).unwrap();
    fleet.tick_at(&mut db, at(2, 9)).unwrap();
    assert!(fleet.runs.is_empty());
}

#[test]
fn bot_identity_watermark_survives_delete_and_database_reload() {
    let mut db = db();
    let mut fleet = Fleet::load(&db).unwrap();
    let old=fleet.add(&mut db,"Former".into(),String::new()).unwrap();
    fleet.delete_bot(&mut db,old).unwrap();
    let mut fleet=Fleet::load(&db).unwrap();
    let fresh=fleet.add(&mut db,"Fresh".into(),String::new()).unwrap();
    assert!(fresh>old);
    let high: i64=db.query_row("SELECT high FROM bot_identity_watermark WHERE singleton=1",[],|r|r.get(0)).unwrap();
    assert_eq!(high,fresh);
}
