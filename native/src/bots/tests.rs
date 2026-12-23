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
fn scope_prevents_unfiltered_runs_and_archive_stops_work() {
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
    fleet.archive_bot(&mut db, bot).unwrap();
    assert!(fleet.jobs.is_empty() && fleet.bots.len() == 1);
    assert!(!fleet.tick_at(&mut db, at(3, 8)).unwrap());
    assert!(job.preview(&db).is_err());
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
    let task_id = f.follow_up(&mut db, 1, "Check invoice".into()).unwrap();
    assert_eq!(
        f.follow_up(&mut db, 1, "Check invoice".into()).unwrap(),
        task_id
    );
}
