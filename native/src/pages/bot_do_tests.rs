//! Carries out orders on a real workspace and looks at what is stored afterwards.

use super::*;
use crate::bots::orders::split;
use crate::bots::Bot;
use crate::pages::bot_view::change as fleet;
use crate::pages::migration_gate_tests::{ENV, fixture_workspace, start, switch};
use chrono::{Duration, NaiveDate};

/// A turn of the chat with this message, and the orders of its answer carried out.
fn done(app: &mut App, words: &str, orders: &str) -> usize {
    app.chat.thread.push((true, words.to_owned()));
    app.chat.thread.push((false, "Siap.".to_owned()));
    let turn = app.chat.thread.len() - 1;
    let (text, orders) = split(&format!("```vestra\n{orders}\n```"));
    assert!(text.is_empty() && !orders.is_empty());
    run(app, turn, orders);
    turn
}

fn of(app: &App, turn: usize) -> Vec<&Deed> {
    app.chat.deeds.iter().filter(|deed| deed.turn == turn).collect()
}

fn all_done(app: &App, turn: usize) {
    for deed in of(app, turn) {
        assert_eq!(deed.state, State::Done, "{}", deed.title);
    }
}

fn failed(app: &App, turn: usize) -> String {
    match &of(app, turn)[..] {
        [Deed { state: State::Failed(why), .. }] => why.clone(),
        deeds => panic!("{deeds:?}"),
    }
}

/// The task as it is stored now, also when it is in the trash.
fn stored(app: &App, id: i64) -> vestra_core::Task {
    vestra_core::get_task(app.store.reader().unwrap(), id).unwrap()
}

fn titled(app: &App, title: &str) -> vestra_core::Task {
    app.store.tasks.iter().find(|task| task.title == title).unwrap_or_else(|| panic!("no task {title}")).clone()
}

fn noon(year: i32, month: u32, day: u32) -> i64 {
    let at = NaiveDate::from_ymd_opt(year, month, day).unwrap().and_hms_opt(12, 0, 0).unwrap();
    Local.from_local_datetime(&at).earliest().unwrap().timestamp()
}

fn job(app: &App, id: i64) -> Job {
    app.bot_ui.fleet.jobs.iter().find(|job| job.id == id).unwrap().clone()
}

/// A bot that may only work in the project "Launch".
fn limited(app: &mut App) -> i64 {
    let project = app.store.projects.iter().find(|project| project.name == "Launch").unwrap().id;
    let id = fleet(app, |fleet, db| fleet.add_scoped(db, "Peluncuran".into(), String::new(), Some(project))).unwrap();
    switch(app, id);
    project
}

#[test]
fn a_whole_board_is_filled_from_one_message_and_taken_back() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let _dir = fixture_workspace();
    let mut app = start();
    let before = app.store.tasks.len();
    // The project stands last, and one card spells its name in another way.
    let turn = done(
        &mut app,
        "bikin project renovasi dapur terus isi boardnya",
        r#"{"do":"task","title":"Ukur ruangan","project":"Renovasi Dapur","status":"done"}
{"do":"task","title":"Pilih keramik","project":"Renovasi Dapur","status":"in_progress","priority":"high","due":"2030-01-07","about":"Warna terang","parts":["Cari contoh","Bandingkan harga"]}
{"do":"task","title":"Pesan kompor","project":"renovasi dapur"}
{"do":"note","title":"Ukuran","body":"3 x 4 meter","project":"Renovasi Dapur"}
{"do":"project","title":"Renovasi Dapur","about":"Selesai sebelum Lebaran"}"#,
    );
    all_done(&app, turn);
    let titles: Vec<_> = of(&app, turn).iter().map(|deed| deed.title.clone()).collect();
    assert_eq!(titles, ["Renovasi Dapur", "Ukur ruangan", "Pilih keramik", "Pesan kompor", "Ukuran"]);
    let made = app.store.projects.iter().find(|project| project.name == "Renovasi Dapur").unwrap();
    assert_eq!(made.description, "Selesai sebelum Lebaran");
    let project = made.id;
    // Later messages can name each of them by its number.
    let tiles = titled(&app, "Pilih keramik").id;
    let said = told(&app, turn).unwrap();
    assert!(said.contains(&format!("task #{tiles} “Pilih keramik”: done")), "{said}");
    check_board(&app, project);

    undo(&mut app, turn);
    assert!(of(&app, turn).iter().all(|deed| deed.state == State::Undone));
    assert_eq!(app.store.tasks.len(), before);
    assert!(!app.store.notes.iter().any(|note| note.title == "Ukuran"));
    assert!(!app.store.projects.iter().any(|held| held.id == project && held.status != "archived"));
}

/// Every field of the cards and the note that were ordered above.
fn check_board(app: &App, project: i64) {
    let tiles = titled(app, "Pilih keramik");
    assert_eq!(
        (tiles.project_id, tiles.status.as_str(), tiles.priority.as_str(), tiles.due_date, tiles.description.as_str()),
        (Some(project), "in_progress", "high", Some(noon(2030, 1, 7)), "Warna terang")
    );
    let parts: Vec<_> = app.store.tasks.iter().filter(|task| task.parent_id == Some(tiles.id)).map(|task| task.title.as_str()).collect();
    assert_eq!(parts.len(), 2, "{parts:?}");
    let room = titled(app, "Ukur ruangan");
    assert!(room.status == "done" && room.completed_at.is_some());
    let stove = titled(app, "Pesan kompor");
    assert_eq!((stove.project_id, stove.status.as_str(), stove.due_date), (Some(project), "todo", None));
    let note = app.store.notes.iter().find(|note| note.title == "Ukuran").unwrap();
    assert_eq!((note.body.as_str(), note.project_id), ("3 x 4 meter", Some(project)));
}

#[test]
fn what_could_not_be_used_is_said_and_the_rest_is_still_made() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let _dir = fixture_workspace();
    let mut app = start();
    let turn = done(
        &mut app,
        "tambahin 2 task",
        r#"{"do":"task","title":"Cat pagar","project":"Rumah Kedua","due":"2030-02-30"}
{"do":"task","title":"Cek pompa","sprint":"Sprint 99"}
{"do":"task","title":
"#,
    );
    let deeds = of(&app, turn);
    let note = deeds[0].note.clone().unwrap();
    assert!(deeds[0].state == State::Done && note.contains("Rumah Kedua") && note.contains("2030-02-30"), "{note}");
    assert!(deeds[1].state == State::Done && deeds[1].note.as_ref().unwrap().contains("Sprint 99"));
    assert!(matches!(deeds[2].state, State::Failed(_)), "a part that cannot be read is named");
    let fence = titled(&app, "Cat pagar");
    assert_eq!((fence.project_id, fence.due_date), (None, None));

    let turn = done(&mut app, "bikin project Launch", r#"{"do":"project","title":"launch"}"#);
    assert_eq!(failed(&app, turn), t("A project with this name already exists."));
}

#[test]
fn a_change_touches_only_what_was_said_and_undo_keeps_later_edits() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let _dir = fixture_workspace();
    let mut app = start();
    let old = stored(&app, 1);
    let turn = done(
        &mut app,
        "ganti task #1: judul, selesai, tanggalnya hapus",
        r#"{"do":"change","task":1,"title":"Kirim brief","status":"done","due":null}"#,
    );
    all_done(&app, turn);
    let now = stored(&app, 1);
    assert_eq!((now.title.as_str(), now.status.as_str(), now.due_date), ("Kirim brief", "done", None));
    assert!(now.completed_at.is_some());
    assert_eq!((&now.priority, now.project_id, &now.description), (&old.priority, old.project_id, &old.description));

    // The user sets a priority afterwards. Taking the change back leaves that alone.
    app.store.write(|db| db.execute("UPDATE tasks SET priority='urgent' WHERE id=1", []).map_err(|e| e.to_string())).unwrap();
    undo(&mut app, turn);
    let back = stored(&app, 1);
    assert_eq!((&back.title, &back.status, back.due_date, back.completed_at), (&old.title, &old.status, old.due_date, old.completed_at));
    assert_eq!(back.priority, "urgent");

    // By its name, without the exact capitals, and to a day without a time.
    let turn = done(&mut app, "draft brief pindah ke 7 januari", r#"{"do":"change","task":"draft brief","due":"2030-01-07"}"#);
    all_done(&app, turn);
    assert_eq!(stored(&app, 1).due_date, Some(noon(2030, 1, 7)));
    let turn = done(&mut app, "ganti lagi", r#"{"do":"change","task":"draft brief","due":"2030-01-07"}"#);
    all_done(&app, turn);

    let turn = done(&mut app, "selesaiin sewa tenda", r#"{"do":"change","task":"Sewa tenda","status":"done"}"#);
    assert_eq!(failed(&app, turn), t("No task matches “{0}”.").replace("{0}", "Sewa tenda"));
    let turn = done(&mut app, "statusnya backlog", r#"{"do":"change","task":1,"status":"backlog"}"#);
    assert_eq!(failed(&app, turn), t("Nothing had to change."));
    done(&mut app, "tambah 2 task", "{\"do\":\"task\",\"title\":\"Rapat tim A\"}\n{\"do\":\"task\",\"title\":\"Rapat tim B\"}");
    let turn = done(&mut app, "rapat tim selesai", r#"{"do":"change","task":"rapat tim","status":"done"}"#);
    assert_eq!(failed(&app, turn), t("{0} tasks match “{1}”. Say which one.").replace("{0}", "2").replace("{1}", "rapat tim"));
}

#[test]
fn deleting_waits_for_a_press_and_can_be_taken_back() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let _dir = fixture_workspace();
    let mut app = start();
    let note = app.store.notes.iter().find(|note| note.title == "Ideas").unwrap().id;
    let orders = "{\"do\":\"delete\",\"task\":1}\n{\"do\":\"delete\",\"note\":\"ideas\"}\n{\"do\":\"delete\",\"project\":\"Launch\"}";
    let here = |app: &App| {
        (
            app.store.tasks.iter().any(|task| task.id == 1),
            app.store.notes.iter().any(|held| held.id == note),
            app.store.projects.iter().any(|project| project.name == "Launch" && project.status != "archived"),
        )
    };
    let turn = done(&mut app, "hapus semuanya", orders);
    assert!(of(&app, turn).iter().all(|deed| deed.state == State::Waiting));
    assert_eq!(here(&app), (true, true, true));
    assert!(told(&app, turn).unwrap().contains("waits for the user to confirm"));
    decide(&mut app, turn, false);
    assert!(of(&app, turn).iter().all(|deed| deed.state == State::Kept));
    assert_eq!(here(&app), (true, true, true));

    let turn = done(&mut app, "hapus semuanya, yakin", orders);
    decide(&mut app, turn, true);
    all_done(&app, turn);
    assert_eq!(here(&app), (false, false, false));
    undo(&mut app, turn);
    assert_eq!(here(&app), (true, true, true));

    let turn = done(&mut app, "hapus catatan resep", r#"{"do":"delete","note":"Resep"}"#);
    assert!(failed(&app, turn).contains("Resep"));
}

#[test]
fn a_reminder_needs_a_moment_that_is_still_to_come() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let _dir = fixture_workspace();
    let mut app = start();
    let at = |ahead: Duration| (Local::now() + ahead).format("%Y-%m-%d %H:%M").to_string();
    let order = |when: &str| format!(r#"{{"do":"remind","title":"Ambil paket","at":"{when}"}}"#);
    let turn = done(&mut app, "ingetin besok ambil paket", &order(&at(Duration::days(1))));
    all_done(&app, turn);
    let Kind::Reminder(id) = of(&app, turn)[0].kind else { panic!() };
    let held = crate::pages::notch::reminders(&app);
    assert!(held.iter().any(|(held, words, at)| *held == id && words == "Ambil paket" && at.is_some()));
    undo(&mut app, turn);
    assert!(!crate::pages::notch::reminders(&app).iter().any(|(held, ..)| *held == id));

    let turn = done(&mut app, "ingetin tadi pagi", &order(&at(-Duration::hours(3))));
    assert_eq!(failed(&app, turn), t("That time has already passed."));
    let turn = done(&mut app, "ingetin ambil paket", r#"{"do":"remind","title":"Ambil paket"}"#);
    assert_eq!(failed(&app, turn), t("This reminder needs a day and a time."));
}

#[test]
fn a_routine_is_made_changed_paused_and_put_back() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let _dir = fixture_workspace();
    let mut app = start();
    app.store.write(|db| vestra_core::create_project(db, "Gunung Merbabu Raya".into(), String::new(), None)).unwrap();
    app.store.reload();
    let words = "tiap senin jam 9: kurs, sewa tenda";
    let order = r#"{"do":"routine","title":"Senin pagi","topics":["Kurs dolar","Sewa tenda"],"days":["mon"],"time":"09:00","search":["kurs dolar rupiah hari ini","sewa tenda gunung merbabu raya"]}"#;
    let turn = done(&mut app, words, order);
    // It waits on a card, and pressing the button twice makes it once.
    assert!(of(&app, turn).is_empty() && app.bot_ui.fleet.jobs.is_empty());
    let note = app.chat.outcomes.last().unwrap().preview.clone().unwrap();
    asks::confirm(&mut app, turn);
    asks::confirm(&mut app, turn);
    assert_eq!(app.bot_ui.fleet.jobs.len(), 1);
    let id = app.bot_ui.fleet.jobs[0].id;
    let first = job(&app, id);
    assert_eq!((first.request.as_str(), first.enabled, first.when()), (words, true, Some(When::Days(1, 540))));
    // A search that names the workspace never leaves, and the user reads which one that was.
    assert_eq!(first.ask().unwrap().web.as_deref(), Some("kurs dolar rupiah hari ini"));
    assert!(note.contains("sewa tenda gunung merbabu raya"), "{note}");

    // The same request again points at the one that is there.
    let twin = done(&mut app, words, order);
    assert_eq!(of(&app, twin)[0].kind, Kind::Held(id));
    assert_eq!(app.bot_ui.fleet.jobs.len(), 1);

    let turn = done(&mut app, "geser ke jam 7", &format!(r#"{{"do":"routine","id":{id},"days":["mon","thu"],"time":"07:00"}}"#));
    all_done(&app, turn);
    let moved = job(&app, id);
    assert_eq!(moved.when(), Some(When::Days(0b1001, 420)));
    assert_eq!(moved.ask(), first.ask(), "its topics and searches stay");
    let paused = done(&mut app, "jeda dulu", &format!(r#"{{"do":"routine","id":{id},"on":false}}"#));
    assert!(!job(&app, id).enabled);
    undo(&mut app, paused);
    assert!(job(&app, id).enabled);
    undo(&mut app, turn);
    assert_eq!(job(&app, id).when(), Some(When::Days(1, 540)));

    // A search it did not have before is new sharing, so it waits for a yes of its own.
    let wider = format!(r#"{{"do":"routine","id":{id},"search":["kurs dolar rupiah hari ini","kurs yen hari ini"]}}"#);
    let turn = done(&mut app, "tambah kurs yen", &wider);
    assert_eq!(job(&app, id).ask(), first.ask());
    asks::confirm(&mut app, turn);
    assert_eq!(job(&app, id).ask().unwrap().web.as_deref(), Some("kurs dolar rupiah hari ini\nkurs yen hari ini"));

    // Two new ones in one answer are both made, and both can be taken back.
    let two = r#"{"do":"routine","title":"Cuaca","days":["daily"],"time":"06:00"}
{"do":"routine","title":"Berita kopi","days":["fri"],"time":"10:00"}"#;
    let turn = done(&mut app, "tiap hari jam 6 cuaca, jumat jam 10 berita kopi", two);
    all_done(&app, turn);
    assert_eq!((of(&app, turn).len(), app.bot_ui.fleet.jobs.len()), (2, 3));
    undo(&mut app, turn);
    assert_eq!(app.bot_ui.fleet.jobs.len(), 1);

    let turn = done(&mut app, "hapus rutinitas senin", &format!(r#"{{"do":"delete","routine":{id}}}"#));
    assert_eq!(app.bot_ui.fleet.jobs.len(), 1);
    decide(&mut app, turn, true);
    assert!(app.bot_ui.fleet.jobs.is_empty());

    let turn = done(&mut app, "ubah rutinitas 999", r#"{"do":"routine","id":999,"on":false}"#);
    assert_eq!(failed(&app, turn), t("No routine matches this. Open My work to see them all."));
}

#[test]
fn a_limited_bot_works_only_in_its_own_project() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let _dir = fixture_workspace();
    let mut app = start();
    app.store
        .write(|db| vestra_core::create_task(db, "Gaji karyawan".into(), String::new(), "medium".into(), None, None))
        .unwrap();
    app.store.reload();
    let other = titled(&app, "Gaji karyawan").id;
    let project = limited(&mut app);
    let turn = done(&mut app, "tambah task undangan", r#"{"do":"task","title":"Kirim undangan","project":"Rahasia"}"#);
    all_done(&app, turn);
    assert_eq!(titled(&app, "Kirim undangan").project_id, Some(project));
    for (words, order) in [
        ("selesaiin gaji", format!(r#"{{"do":"change","task":{other},"status":"done"}}"#)),
        ("selesaiin gaji", r#"{"do":"change","task":"Gaji karyawan","status":"done"}"#.to_owned()),
        ("hapus gaji", format!(r#"{{"do":"delete","task":{other}}}"#)),
        ("hapus project", r#"{"do":"delete","project":"Launch"}"#.to_owned()),
        ("bikin project", r#"{"do":"project","title":"Rumah"}"#.to_owned()),
    ] {
        let turn = done(&mut app, words, &order);
        failed(&app, turn);
    }
    assert_eq!(stored(&app, other).status, "backlog");
    assert!(!app.store.projects.iter().any(|project| project.name == "Rumah"));
}

#[test]
fn an_ability_that_is_off_changes_nothing() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let _dir = fixture_workspace();
    let mut app = start();
    fleet(&mut app, |fleet, db| fleet.set_builtins(db, 0, &[Builtin::Workspace, Builtin::Schedules])).unwrap();
    let before = app.store.tasks.len();
    let turn = done(&mut app, "bikin task", r#"{"do":"task","title":"Beli kabel"}"#);
    assert_eq!(failed(&app, turn), asks::off_words(Builtin::Workspace));
    let turn = done(&mut app, "tiap hari jam 8 cek kurs", r#"{"do":"routine","title":"Kurs","days":["daily"],"time":"8"}"#);
    assert_eq!(failed(&app, turn), asks::off_words(Builtin::Schedules));
    assert_eq!((app.store.tasks.len(), app.bot_ui.fleet.jobs.len()), (before, 0));
}

#[test]
fn facts_are_kept_dropped_and_put_back() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let _dir = fixture_workspace();
    let mut app = start();
    let words = |app: &App| -> Vec<String> { app.chat.memory.facts.iter().map(|fact| fact.words.clone()).collect() };
    let turn = done(&mut app, "ingat ini", r#"{"do":"remember","fact":"Gajian tanggal 25"}"#);
    all_done(&app, turn);
    assert_eq!(words(&app), ["Gajian tanggal 25"]);
    let again = done(&mut app, "ingat lagi", r#"{"do":"remember","fact":"gajian tanggal 25."}"#);
    assert!(of(&app, again).is_empty(), "what is known already is not said twice");
    undo(&mut app, turn);
    assert!(words(&app).is_empty());

    done(&mut app, "ingat ini", r#"{"do":"remember","fact":"Gajian tanggal 25"}"#);
    let turn = done(
        &mut app,
        "gajian pindah ke tanggal 28",
        "{\"do\":\"remember\",\"fact\":\"Gajian tanggal 28\"}\n{\"do\":\"forget\",\"fact\":\"Gajian tanggal 25\"}",
    );
    all_done(&app, turn);
    assert_eq!(words(&app), ["Gajian tanggal 28"]);
    undo(&mut app, turn);
    assert_eq!(words(&app), ["Gajian tanggal 25"]);
    let turn = done(&mut app, "lupakan alamat kantor", r#"{"do":"forget","fact":"Alamat kantor lama"}"#);
    assert_eq!(failed(&app, turn), t("Nothing like this is remembered."));
}

#[test]
fn another_bot_is_made_from_the_chat() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let _dir = fixture_workspace();
    let mut app = start();
    let turn = done(&mut app, "bikinin bot buat riset", r#"{"do":"bot","title":"Riset","job":"Cari bahan bacaan"}"#);
    all_done(&app, turn);
    let made = |app: &App| -> Option<Bot> { app.bot_ui.fleet.bots.iter().find(|bot| bot.name == "Riset").cloned() };
    assert_eq!(made(&app).unwrap().instructions, "Cari bahan bacaan");
    undo(&mut app, turn);
    assert!(made(&app).is_none());
}

#[test]
fn what_was_done_is_still_there_after_a_restart() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let _dir = fixture_workspace();
    let mut app = start();
    let turn = done(&mut app, "bikin task beli cat", r#"{"do":"task","title":"Beli cat"}"#);
    crate::pages::assistant::save_chats(&mut app);
    let chat = app.chat.current.unwrap();
    let id = titled(&app, "Beli cat").id;
    let mut app = start();
    assert_eq!(app.chat.current, Some(chat));
    assert_eq!(of(&app, turn)[0].kind, Kind::Task(vec![id]));
    undo(&mut app, turn);
    assert!(!app.store.tasks.iter().any(|task| task.id == id));
}

/// The user asked for a project with tasks, took it back and asked again. The project was only
/// archived, its name was still taken, and the new tasks went to the archived project, which no
/// page shows.
#[test]
fn asking_again_after_undo_makes_a_project_that_can_be_seen() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let _dir = fixture_workspace();
    let mut app = start();
    let orders = r#"{"do":"project","title":"Buka Toko Bangunan"}
{"do":"task","title":"Tentukan lokasi","project":"Buka Toko Bangunan"}"#;
    let turn = done(&mut app, "buatkan project buka toko", orders);
    all_done(&app, turn);
    undo(&mut app, turn);
    let turn = done(&mut app, "buatkan project buka toko", orders);
    all_done(&app, turn);
    let shown: Vec<_> = app.store.projects.iter().filter(|p| p.status != "archived" && p.name == "Buka Toko Bangunan").collect();
    assert_eq!(shown.len(), 1);
    assert_eq!(titled(&app, "Tentukan lokasi").project_id, Some(shown[0].id));
}

/// Vestra 0.9.2 left tasks in archived projects. The Projects page names them, and one press
/// brings the project back with its tasks.
#[test]
fn tasks_in_an_archived_project_can_be_found_and_brought_back() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let _dir = fixture_workspace();
    let mut app = start();
    let make = |app: &mut App, name: &str| app.store.write(|db| vestra_core::create_project(db, name.into(), String::new(), None)).unwrap().id;
    let task = |app: &mut App, title: &str, project: i64| {
        app.store.write(|db| vestra_core::create_task(db, title.into(), String::new(), "medium".into(), Some(project), None)).unwrap().id
    };
    // Archived on purpose with an old task in it: nothing to say about that one.
    let old = make(&mut app, "Lama");
    let kept = task(&mut app, "Tugas lama", old);
    app.store.write(|db| db.execute("UPDATE tasks SET created_at=created_at-100 WHERE id=?1", [kept]).map_err(|e| e.to_string())).unwrap();
    app.store.write(|db| vestra_core::archive_project(db, old)).unwrap();
    let hidden = make(&mut app, "Buka Toko Bangunan");
    app.store.write(|db| vestra_core::archive_project(db, hidden)).unwrap();
    for title in ["Tentukan lokasi", "Urus izin"] {
        task(&mut app, title, hidden);
    }
    assert_eq!(app.store.stranded, [(hidden, 2)]);
    app.store.write(|db| vestra_core::restore_project(db, hidden)).unwrap();
    assert!(app.store.stranded.is_empty());
    let project = app.store.projects.iter().find(|p| p.id == hidden).unwrap();
    assert_eq!(project.status, "active");
    assert_eq!(app.store.tasks.iter().filter(|t| t.project_id == Some(hidden)).count(), 2);
}

/// Work the user put into the project afterwards never goes out of sight with an Undo, and a
/// project that is archived is not one a task can be put into.
#[test]
fn undo_keeps_a_project_with_other_work_and_archived_ones_take_nothing() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let _dir = fixture_workspace();
    let mut app = start();
    let turn = done(&mut app, "bikin project", r#"{"do":"project","title":"Gudang"}"#);
    let Kind::Project(id) = of(&app, turn)[0].kind else { panic!() };
    app.store.write(|db| vestra_core::create_task(db, "Punyaku".into(), String::new(), "medium".into(), Some(id), None)).unwrap();
    undo(&mut app, turn);
    assert!(of(&app, turn)[0].state == State::Done && of(&app, turn)[0].note.is_some());
    assert_eq!(app.store.projects.iter().find(|p| p.id == id).unwrap().status, "active");
    app.store.write(|db| vestra_core::archive_project(db, id)).unwrap();
    let turn = done(&mut app, "tambah task ke gudang", r#"{"do":"task","title":"Cat rak","project":"Gudang"}"#);
    assert_eq!(titled(&app, "Cat rak").project_id, None);
    assert!(of(&app, turn)[0].note.as_ref().unwrap().contains("Gudang"));
}

#[test]
fn a_bot_note_order_keeps_the_mermaid_that_notes_draws() {
    let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let _dir = fixture_workspace();
    let mut app = start();
    let body = "## Main flow\n```mermaid\nflowchart TD\n A[User] --> B[Workspace]\n B --> C{Ready?}\n C -->|Yes| A\n```\nFinish.";
    let order = serde_json::json!({"do":"note","title":"Flow report","body":body}).to_string();
    let turn = done(&mut app, "Simpan flow ke Notes", &order);
    all_done(&app, turn);
    let note = app.store.notes.iter().find(|note| note.title == "Flow report").unwrap();
    assert_eq!(note.body, body);
    let id = note.id;
    app.page = crate::Page::Notes;
    crate::pages::open_note(&mut app, id);
    let mut rt = rune::Runtime::new(app, crate::view, (1280.0, 1800.0), rune::Env::new(true, 1.0));
    for _ in 0..4 {
        rt.frame(1.0 / 60.0);
    }
    assert!(rt.find("note-flow-1").is_some(), "saved note must draw the flow");
    assert_eq!(rt.state.note_body.text, body);
    assert!(rt.state.note_dirty.is_none());
}


#[test]
fn one_off_routine_proposal_roundtrips_the_date_without_chrono_serde() {
    let when = When::Once(NaiveDate::from_ymd_opt(2030, 1, 7).unwrap(), 540);
    let order = Order::Routine(Routine { title:"One-off proposal".to_owned(), when:Some(when), ..Routine::default() });
    let kind = Kind::Proposed(Box::new(order), None, None, None);
    let saved = serde_json::to_string(&kind).unwrap();
    assert_eq!(serde_json::from_str::<Kind>(&saved).unwrap(), kind);
}

#[test]
fn document_review_missing_destination_and_missing_body_cannot_create_or_export() {
    let dir=tempfile::tempdir().unwrap();
    let mut app=crate::test_app(dir.path());
    app.chat.thread=vec![(true,"Buat BRD project X".into()),(false,"Sudah disimpan.".into())];
    run(&mut app,1,vec![Order::ReviewNote {title:"Synthetic missing".into(),body:"# Draft\n\nR-01".into(),project:Some("Missing exact project".into()),requires_project:true}]);
    assert!(app.store.notes.is_empty());
    assert!(!document_waits(&app,1));
    assert!(reviewed_document(&app,1).unwrap().is_err());
    assert!(!super::super::bot_documents::deliver(&mut app,1));
    app.chat.thread.extend([(true,"Buat BRD project X".into()),(false,"Sudah disimpan.".into())]);
    run(&mut app,3,vec![Order::ReviewNote {title:"Empty draft".into(),body:String::new(),project:None,requires_project:true}]);
    assert!(app.store.notes.is_empty() && reviewed_document(&app,3).unwrap().is_err());
    assert!(!app.chat.thread[3].1.contains("Sudah disimpan"));
}

#[test]
fn approved_chat_bot_creation_reserves_orphan_local_owner_directory() {
    let _env=ENV.lock().unwrap_or_else(|e|e.into_inner());
    let dir=fixture_workspace();
    let orphan=dir.path().join("bots/1/skills/former/SKILL.md");
    std::fs::create_dir_all(orphan.parent().unwrap()).unwrap();
    let words=b"---\nname: Former\n---\nSYNTHETIC OLD OWNER\n";
    std::fs::write(&orphan,words).unwrap();
    let mut app=start();
    let turn=done(&mut app,"bikinin bot buat riset",r#"{"do":"bot","title":"Riset","job":"Cari bahan bacaan"}"#);
    all_done(&app,turn);
    let bot=app.bot_ui.fleet.bots.iter().find(|b|b.name=="Riset").unwrap();
    assert!(bot.id>1,"chat-driven creation must reserve the stale directory too");
    assert_eq!(std::fs::read(orphan).unwrap().as_slice(),words.as_slice());
}
