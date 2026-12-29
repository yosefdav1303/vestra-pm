use std::io::Write;
use std::path::PathBuf;

use chrono::{Local, NaiveDate, TimeZone};
use vestra_core::{Task, TaskRow};

use super::cells::{self, Cell};
use super::plan::{self, Item, Kind, Plan};
use super::{Field, book, dates, view, with_world};
use crate::App;
use crate::i18n::speaking;

fn app() -> (tempfile::TempDir, App) {
    let root = tempfile::tempdir().unwrap();
    let app = crate::test_app(root.path());
    (root, app)
}

fn at(y: i32, m: u32, d: u32, hour: u32, minute: u32) -> i64 {
    let day = NaiveDate::from_ymd_opt(y, m, d).unwrap().and_hms_opt(hour, minute, 0).unwrap();
    Local.from_local_datetime(&day).earliest().unwrap().timestamp()
}

fn add(app: &mut App, row: TaskRow) -> Task {
    let row = TaskRow {
        status: if row.status.is_empty() { "todo".into() } else { row.status },
        priority: if row.priority.is_empty() { "medium".into() } else { row.priority },
        ..row
    };
    app.store
        .write(|db| {
            let tx = db.transaction().map_err(|e| e.to_string())?;
            let task = vestra_core::insert_task_row(&tx, &row)?;
            tx.commit().map_err(|e| e.to_string())?;
            Ok(task)
        })
        .unwrap()
}

fn project(app: &mut App, name: &str) -> i64 {
    app.store.write(|db| vestra_core::create_project(db, name.into(), String::new(), None)).unwrap().id
}

fn exported(app: &App) -> Vec<u8> {
    let tasks: Vec<&Task> = app.store.tasks.iter().collect();
    with_world(app, |world| book::write(&tasks, world, false)).unwrap()
}

fn planned(app: &App, bytes: Vec<u8>, make: bool) -> Plan {
    let file = plan::open(cells::read(bytes).unwrap()).unwrap();
    with_world(app, |world| plan::plan(&file, world, make))
}

/// Excel offers to repair a workbook whose rules have a type it does not know.
#[test]
fn every_rule_of_a_workbook_is_one_excel_knows() {
    let (_root, mut app) = app();
    project(&mut app, "Website");
    for template in [true, false] {
        let bytes = with_world(&app, |world| book::write(&[], world, template)).unwrap();
        let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
        let sheet = std::io::read_to_string(zip.by_name("xl/worksheets/sheet1.xml").unwrap()).unwrap();
        let rules: Vec<&str> = sheet.split("<dataValidation ").skip(1).map(|rule| rule.split('>').next().unwrap()).collect();
        assert_eq!(rules.len(), if template { 14 } else { 4 }, "{sheet}");
        for rule in rules {
            assert!(!rule.contains("type=") || rule.contains("type=\"list\""), "{rule}");
        }
    }
}

/// A workbook with these rows on its first sheet. A number stays a number.
fn sheet(rows: &[&[&str]]) -> Vec<u8> {
    let mut book = umya_spreadsheet::new_file();
    let sheet = book.sheet_mut(0).unwrap();
    for (y, row) in rows.iter().enumerate() {
        for (x, words) in row.iter().enumerate().filter(|(_, words)| !words.is_empty()) {
            let cell = sheet.cell_mut((x as u32 + 1, y as u32 + 1));
            match words.strip_prefix('#').and_then(|number| number.parse::<f64>().ok()) {
                Some(number) => cell.set_value_number(number),
                None => cell.set_value_string(*words),
            };
        }
    }
    let mut bytes = Vec::new();
    umya_spreadsheet::writer::xlsx::write_writer(&book, &mut bytes).unwrap();
    bytes
}

/// Changes cells of an exported workbook as a person would in Excel.
fn edited(bytes: &[u8], cells: &[(&str, &str)]) -> Vec<u8> {
    let mut book = umya_spreadsheet::reader::xlsx::read_reader(std::io::Cursor::new(bytes), true).unwrap();
    let sheet = book.sheet_by_name_mut("Tasks").unwrap();
    for (at, words) in cells {
        if words.is_empty() {
            sheet.remove_cell(*at);
        } else {
            sheet.cell_mut(*at).set_value_string(*words);
        }
    }
    let mut out = Vec::new();
    umya_spreadsheet::writer::xlsx::write_writer(&book, &mut out).unwrap();
    out
}

fn only(plan: &Plan) -> &Item {
    assert_eq!(plan.items.len(), 1, "{:?}", plan.items);
    &plan.items[0]
}

fn zipped(parts: &[(&str, &str)]) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, body) in parts {
        zip.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
        zip.write_all(body.as_bytes()).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

/// Tasks with everything that could be lost on the way to Excel and back.
fn hard_tasks(app: &mut App) {
    let shop = project(app, "Toko & <Gudang>");
    let old = project(app, "Arsip 2025");
    let sprint = app.store.write(|db| vestra_core::create_sprint(db, "Sprint 1".into(), String::new(), Some(shop))).unwrap().id;
    add(app, TaskRow {
        title: "=SUM(A1:A3)".into(),
        description: "+62 812\r\nbaris dua\n\n  menjorok \u{1F600} _x0041_".into(),
        priority: "urgent".into(),
        owner: "@rina".into(),
        estimate: "2.5".into(),
        duration_minutes: Some(90),
        requirement: "-REQ 1".into(),
        project_id: Some(shop),
        sprint_id: Some(sprint),
        start_date: Some(at(2026, 12, 20, 12, 0)),
        due_date: Some(at(2026, 12, 28, 17, 30) + 42),
        recurrence: "monthly".into(),
        ..TaskRow::default()
    });
    add(app, TaskRow { title: "1/2".into(), status: "done".into(), project_id: Some(old), ..TaskRow::default() });
    add(app, TaskRow { title: "007".into(), status: "cancelled".into(), estimate: "XL".into(), ..TaskRow::default() });
    add(app, TaskRow { title: "Rapat".into(), estimate: "5 hours".into(), description: "a\u{b}b\u{7}".into(), ..TaskRow::default() });
    add(app, TaskRow { title: "Panjang".into(), description: "kata ".repeat(9_000), ..TaskRow::default() });
    app.store.write(|db| vestra_core::archive_project(db, old)).unwrap();
}

#[test]
fn an_export_comes_back_without_a_single_change() {
    let (_root, mut app) = app();
    hard_tasks(&mut app);
    for indonesian in [false, true] {
        let plan = speaking(Some(indonesian), || planned(&app, exported(&app), false));
        assert_eq!(plan.items.len(), 5);
        for item in &plan.items {
            assert_eq!((item.kind, item.facts.len()), (Kind::Same, 0), "{item:?}");
        }
        // A file written in one language is read in the other as well.
        let bytes = speaking(Some(indonesian), || exported(&app));
        let plan = speaking(Some(!indonesian), || planned(&app, bytes, false));
        assert_eq!(plan.count(Kind::Same), 5);
    }
}

#[test]
fn an_export_fills_an_empty_workspace_with_the_same_tasks() {
    let (_a, mut from) = app();
    hard_tasks(&mut from);
    from.store.write(|db| vestra_core::write_setting(db, super::WORKSPACE, "one")).unwrap();
    let bytes = exported(&from);
    let (_b, mut to) = app();
    let blocked = planned(&to, bytes.clone(), false);
    assert!(blocked.foreign);
    let mut missing = blocked.missing.clone();
    missing.sort();
    assert_eq!(missing, ["Arsip 2025", "Sprint 1", "Toko & <Gudang>"]);
    assert!(blocked.count(Kind::Error) >= 2);
    let plan = planned(&to, bytes, true);
    assert_eq!(plan.count(Kind::New), 5, "{:?}", plan.items);
    let done = to.store.write(|db| plan::apply(db, &plan.items)).unwrap();
    assert_eq!((done.made.len(), done.projects.len(), done.sprints.len()), (5, 2, 1));
    let first = to.store.tasks.iter().find(|task| task.title == "=SUM(A1:A3)").unwrap();
    assert_eq!(first.owner, "@rina");
    assert_eq!(first.description, "+62 812\nbaris dua\n\n  menjorok \u{1F600} _x0041_");
    assert_eq!(first.due_date, Some(at(2026, 12, 28, 17, 30)));
    assert_eq!((first.recurrence.as_str(), first.duration_minutes, first.estimate.as_str()), ("monthly", Some(90), "2.5"));
    assert_eq!(to.store.project_name(first.project_id), Some("Toko & <Gudang>"));
}

#[test]
fn edits_in_excel_show_first_then_save_and_come_back() {
    let (_root, mut app) = app();
    let shop = project(&mut app, "Toko");
    let task = add(&mut app, TaskRow {
        title: "Kirim barang".into(),
        project_id: Some(shop),
        owner: "Rina".into(),
        due_date: Some(at(2026, 12, 28, 17, 0)),
        recurrence: "weekly".into(),
        ..TaskRow::default()
    });
    let other = add(&mut app, TaskRow { title: "Tetap".into(), ..TaskRow::default() });
    let row = app.store.tasks.iter().position(|entry| entry.id == task.id).unwrap() + 2;
    let before: Vec<Task> = app.store.tasks.clone();
    let cell = |column: char| format!("{column}{row}");
    let bytes = edited(&exported(&app), &[
        (&cell('C'), "selesai"),
        (&cell('D'), "Mendesak"),
        (&cell('G'), ""),
        (&cell('I'), "30 Des 2026"),
        ("B9", "Baris baru"),
    ]);
    let plan = planned(&app, bytes, false);
    assert_eq!((plan.count(Kind::Change), plan.count(Kind::New), plan.count(Kind::Same)), (1, 1, 1));
    let change = plan.items.iter().find(|item| item.kind == Kind::Change).unwrap();
    let fields: Vec<Field> = change.facts.iter().map(|fact| fact.0).collect();
    assert_eq!(fields, [Field::Status, Field::Priority, Field::Owner, Field::Due]);
    // Looking saves nothing.
    app.store.reload();
    assert_eq!(app.store.tasks, before);

    let items: Vec<Item> = plan.items.iter().filter(|item| item.on).cloned().collect();
    let done = app.store.write(|db| plan::apply(db, &items)).unwrap();
    let now = app.store.task(task.id).unwrap();
    assert_eq!((now.status.as_str(), now.priority.as_str(), now.owner.as_str()), ("done", "urgent", ""));
    // Another day keeps the time the task had.
    assert_eq!(now.due_date, Some(at(2026, 12, 30, 17, 0)));
    assert_eq!(now.project_id, Some(shop));
    assert_eq!(*app.store.task(other.id).unwrap(), other);
    // Finishing the weekly task made the next one, as it does on the board.
    assert_eq!(app.store.tasks.len(), 4);

    let back = app.store.write(|db| vestra_core::undo_task_import(db, &done)).unwrap();
    assert_eq!(back, (2, 0));
    assert_eq!(*app.store.task(task.id).unwrap(), task);
    assert!(app.store.tasks.iter().all(|task| task.title != "Baris baru"));
    assert!(app.store.trash.iter().any(|item| item.title == "Baris baru"));
    assert_eq!(app.store.tasks.iter().filter(|task| crate::ui::is_open(task)).count(), 2);
}

#[test]
fn undo_leaves_a_task_that_changed_again() {
    let (_root, mut app) = app();
    let plan = planned(&app, sheet(&[&["Task", "Project"], &["Satu", "Baru"], &["Dua", "Baru"]]), true);
    let done = app.store.write(|db| plan::apply(db, &plan.items)).unwrap();
    let one = done.made[0].id;
    app.store.write(|db| vestra_core::set_task_status(db, one, "todo".into())).unwrap();
    assert_eq!(app.store.write(|db| vestra_core::undo_task_import(db, &done)).unwrap(), (1, 1));
    assert_eq!(app.store.tasks.len(), 1);
    // Its project still holds it, so the project stays too.
    assert_eq!(app.store.project_name(app.store.tasks[0].project_id), Some("Baru"));

    let (_root, mut app) = self::app();
    let done = app.store.write(|db| plan::apply(db, &plan.items)).unwrap();
    app.store.write(|db| vestra_core::undo_task_import(db, &done)).unwrap();
    assert!(app.store.projects.is_empty() && app.store.tasks.is_empty());
}

#[test]
fn every_status_can_be_reached_from_every_other() {
    let (_root, mut app) = app();
    let keys = ["backlog", "todo", "in_progress", "review", "done", "cancelled"];
    for from in keys {
        for to in keys {
            let task = add(&mut app, TaskRow { title: format!("{from} {to}"), status: from.into(), ..TaskRow::default() });
            let row = TaskRow { status: to.into(), ..TaskRow::from(&task) };
            let after = app
                .store
                .write(|db| {
                    let tx = db.transaction().map_err(|e| e.to_string())?;
                    let after = vestra_core::change_task_row(&tx, &task, &row)?;
                    tx.commit().map_err(|e| e.to_string())?;
                    Ok(after)
                })
                .unwrap_or_else(|| panic!("{from} to {to}: {:?}", app.store.error));
            assert_eq!(after.status, to);
            assert_eq!(after.completed_at.is_some(), to == "done", "{from} to {to}");
        }
    }
}

#[test]
fn a_bad_row_says_what_is_wrong_and_the_good_ones_still_go() {
    let (_root, mut app) = app();
    project(&mut app, "Kembar");
    project(&mut app, "kembar ");
    let gone = add(&mut app, TaskRow { title: "Dibuang".into(), ..TaskRow::default() });
    app.store.write(|db| vestra_core::delete_task(db, gone.id)).unwrap();
    let here = add(&mut app, TaskRow { title: "Ada".into(), ..TaskRow::default() });
    let code = super::code(here.id);
    let trashed = super::code(gone.id);
    let plan = speaking(Some(false), || {
        planned(&app, sheet(&[
            &["ID", "Task", "Status", "Priority", "Project", "Start date", "Due date", "Points", "Duration (minutes)", "Repeat"],
            &["", "Baik", "To do", "High", "", "", "2026-12-28", "#3", "#90", "Weekly"],
            &["", "", "To do"],
            &["", "Status aneh", "Besok"],
            &["", "Prioritas aneh", "", "Penting banget"],
            &["", "Project belum ada", "", "", "Entah"],
            &["", "Nama kembar", "", "", "Kembar"],
            &["", "Tanggal aneh", "", "", "", "", "besok"],
            &["", "Terbalik", "", "", "", "2026-12-30", "2026-12-28"],
            &["", "Poin aneh", "", "", "", "", "", "banyak"],
            &["", "Durasi aneh", "", "", "", "", "", "", "#0.0625"],
            &["", "Ulang aneh", "", "", "", "", "", "", "", "Tiap purnama"],
            &["TSK-999", "Tidak ada"],
            &[&trashed, "Dari sampah"],
            &["abc", "Bukan ID"],
            &[&code, "Ada", "To do"],
            &[&code, "Ada lagi"],
        ]), false)
    });
    let good = &plan.items[0];
    assert_eq!((good.kind, good.on), (Kind::New, true), "{good:?}");
    assert_eq!((good.row.status.as_str(), good.row.priority.as_str(), good.row.recurrence.as_str()), ("todo", "high", "weekly"));
    assert_eq!((good.row.estimate.as_str(), good.row.duration_minutes), ("3", Some(90)));
    assert_eq!(good.row.due_date, Some(at(2026, 12, 28, 12, 0)));
    let why = |line: u32| {
        let item = plan.items.iter().find(|item| item.line == line).unwrap();
        assert_eq!((item.kind, item.on), (Kind::Error, false), "{item:?}");
        item.why.join(" ")
    };
    for (line, words) in [
        (3, "no name"),
        (4, "“Besok” is not a choice. Use Backlog, To do"),
        (5, "“Penting banget” is not a choice"),
        (6, "no project “Entah”"),
        (7, "Several projects are named “Kembar”"),
        (8, "“besok” is not a date"),
        (9, "start date is after"),
        (10, "“banyak” is not a number"),
        (11, "“0.0625” is not a number of minutes"),
        (12, "“Tiap purnama” is not a choice"),
        (13, "TSK-999 is not in this workspace"),
        (14, "is in Trash"),
        (15, "“abc” is not a Vestra ID"),
        (17, "is on row 16 as well"),
    ] {
        assert!(why(line).contains(words), "row {line}: {}", why(line));
    }
    assert_eq!(plan.items[14].kind, Kind::Same);
}

#[test]
fn a_task_that_is_already_there_waits_for_a_tick() {
    let (_root, mut app) = app();
    let shop = project(&mut app, "Toko");
    let rent = TaskRow { title: "Bayar sewa".into(), project_id: Some(shop), due_date: Some(at(2026, 12, 1, 12, 0)), ..TaskRow::default() };
    add(&mut app, rent);
    let rows: &[&[&str]] = &[
        &["Task", "Project", "Due"],
        &["bayar  SEWA", "toko", "2026-12-01"],
        &["Bayar sewa", "Toko", "2027-01-01"],
        &["Bayar sewa", "Toko", "2027-01-01"],
        &["Bayar sewa", "", "2026-12-01"],
    ];
    let plan = planned(&app, sheet(rows), false);
    assert!(plan.items.iter().all(|item| item.kind == Kind::New));
    assert_eq!(plan.items.iter().map(|item| item.on).collect::<Vec<_>>(), [false, true, false, true]);
    // The same file again adds nothing by itself.
    let items: Vec<Item> = plan.items.iter().filter(|item| item.on).cloned().collect();
    app.store.write(|db| plan::apply(db, &items)).unwrap();
    assert!(planned(&app, sheet(rows), false).items.iter().all(|item| !item.on));
}

#[test]
fn an_old_export_never_overwrites_newer_work_by_itself() {
    let (_root, mut app) = app();
    let task = add(&mut app, TaskRow { title: "Desain".into(), ..TaskRow::default() });
    let bytes = exported(&app);
    app.store
        .write(|db| {
            db.execute("UPDATE tasks SET owner = 'Budi', updated_at = updated_at + 60 WHERE id = ?1", [task.id])
                .map_err(|e| e.to_string())
        })
        .unwrap();
    let plan = planned(&app, bytes, false);
    let item = only(&plan);
    assert_eq!((item.kind, item.on, item.why.len()), (Kind::Change, false, 1));
}

#[test]
fn a_file_of_another_workspace_never_touches_tasks_by_number() {
    let (_a, mut from) = app();
    from.store.write(|db| vestra_core::write_setting(db, super::WORKSPACE, "one")).unwrap();
    add(&mut from, TaskRow { title: "Dari sana".into(), ..TaskRow::default() });
    let (_b, mut to) = app();
    to.store.write(|db| vestra_core::write_setting(db, super::WORKSPACE, "two")).unwrap();
    add(&mut to, TaskRow { title: "Punya sini".into(), ..TaskRow::default() });
    let plan = planned(&to, exported(&from), false);
    assert!(plan.foreign);
    assert_eq!(only(&plan).kind, Kind::New);
}

#[test]
fn a_column_that_is_missing_changes_nothing() {
    let (_root, mut app) = app();
    let task = add(&mut app, TaskRow { title: "Lama".into(), owner: "Rina".into(), description: "Isi".into(), ..TaskRow::default() });
    let plan = planned(&app, sheet(&[&["Catatan pribadi", "Judul", "ID"], &["x", "Baru", &task.id.to_string()]]), false);
    let item = only(&plan);
    assert_eq!(item.kind, Kind::Change);
    assert_eq!(item.row, TaskRow { title: "Baru".into(), ..TaskRow::from(&task) });
}

#[test]
fn files_that_are_not_a_task_workbook_are_refused_in_words() {
    let refusal = |bytes: Vec<u8>| speaking(Some(false), || cells::read(bytes).and_then(plan::open).err().unwrap());
    assert!(refusal(b"title,priority\nA,high".to_vec()).contains("not an Excel workbook"));
    assert!(refusal(Vec::new()).contains("not an Excel workbook"));
    assert!(refusal(vec![0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1]).contains("password"));
    assert!(refusal(zipped(&[("word/document.xml", "<a/>")])).contains("not an Excel workbook"));
    let rels = r#"<Relationships><Relationship Id="r1" Target="worksheets/sheet1.xml"/></Relationships>"#;
    let one = r#"<workbook xmlns:r="x"><sheets><sheet name="A" r:id="r1"/></sheets></workbook>"#;
    let with = |sheet: &str| zipped(&[("xl/workbook.xml", one), ("xl/_rels/workbook.xml.rels", rels), ("xl/worksheets/sheet1.xml", sheet)]);
    assert!(refusal(with("<worksheet><sheetData>")).contains("not an Excel workbook"));
    assert!(refusal(with(r#"<!DOCTYPE a [<!ENTITY b "c">]><worksheet>&b;</worksheet>"#)).contains("not an Excel workbook"));
    assert!(refusal(zipped(&[("xl/workbook.xml", one), ("xl/_rels/workbook.xml.rels", rels)])).contains("no readable sheets"));
    // Broken places, numbers and string numbers are only empty cells.
    let odd = r#"<worksheet><sheetData><row r="x"><c r="??" t="s"><v>99</v></c><c><v>1e999</v></c><c r="ZZZZZZZ1"><v>1</v></c></row></sheetData></worksheet>"#;
    assert!(refusal(with(odd)).contains("no “Task” column"));
    assert!(refusal(sheet(&[&["Nama barang", "Harga"], &["Paku", "#2000"]])).contains("no “Task” column"));
    assert!(refusal(sheet(&[&["Task", "Status"], &["  ", ""]])).contains("no tasks yet"));
    let (_root, app) = app();
    for indonesian in [false, true] {
        let template = speaking(Some(indonesian), || with_world(&app, |world| book::write(&[], world, true)).unwrap());
        assert!(refusal(template).contains("no tasks yet"));
    }
}

#[test]
fn a_file_with_too_many_rows_is_refused_and_a_full_one_is_read() {
    let many = |count: usize| {
        let mut rows: Vec<Vec<String>> = vec![vec!["Task".into(), "Due".into()]];
        rows.extend((0..count).map(|at| vec![format!("Tugas {at}"), "2026-12-28".into()]));
        let rows: Vec<Vec<&str>> = rows.iter().map(|row| row.iter().map(String::as_str).collect()).collect();
        sheet(&rows.iter().map(Vec::as_slice).collect::<Vec<_>>())
    };
    let refused = speaking(Some(false), || cells::read(many(5_001)).and_then(plan::open).err().unwrap());
    assert!(refused.contains("5001"), "{refused}");
    let (_root, mut app) = app();
    let plan = planned(&app, many(5_000), false);
    assert_eq!(plan.count(Kind::New), 5_000);
    app.store.write(|db| plan::apply(db, &plan.items)).unwrap();
    assert_eq!(app.store.tasks.len(), 5_000);
    assert_eq!(planned(&app, exported(&app), false).count(Kind::Same), 5_000);
}

#[test]
fn dates_are_read_as_excel_keeps_them_and_as_people_type_them() {
    let text = |words: &str| {
        dates::read(&Cell::Text(words.into()), false)
            .map(|(day, time)| format!("{day}{}", time.map(|time| time.format(" %H:%M").to_string()).unwrap_or_default()))
    };
    for (words, want) in [
        ("2026-12-28", "2026-12-28"),
        ("2026-12-28 17:05", "2026-12-28 17:05"),
        ("2026-12-28T17:05:59", "2026-12-28 17:05"),
        ("28/12/2026", "2026-12-28"),
        ("3-4-2026", "2026-04-03"),
        ("28.12.26 08.30", "2026-12-28 08:30"),
        ("28 Desember 2026", "2026-12-28"),
        ("Senin, 28 Des 2026 jam 14.00", "2026-12-28 14:00"),
        ("7 Agt 2026", "2026-08-07"),
        ("28-Okt-2026", "2026-10-28"),
        ("Dec 28, 2026 5:30 pm", "2026-12-28 17:30"),
        ("28 May 2026 12:00 am", "2026-05-28 00:00"),
    ] {
        assert_eq!(text(words).as_deref(), Some(want), "{words}");
    }
    for words in ["besok", "28 Des", "12/28/2026", "31/02/2026", "2026", "28 Des 2026 sore", "28 Des 2026 25:00", "1/1/1900", "é2026-12-28"] {
        assert_eq!(text(words), None, "{words}");
    }
    let number = |number: f64, old: bool| dates::read(&Cell::Number(number), old).map(|(day, time)| (day.to_string(), time.map(|time| time.to_string())));
    assert_eq!(number(46384.0, false), Some(("2026-12-28".into(), None)));
    assert_eq!(number(46384.0 + 0.729_166_666_7, false), Some(("2026-12-28".into(), Some("17:30:00".into()))));
    assert_eq!(number(46384.0 - 1462.0, true), Some(("2026-12-28".into(), None)));
    assert_eq!(number(2026.0, false), None);
    assert_eq!(number(20_261_228.0, false), None);
    let moment = Local.timestamp_opt(at(2026, 12, 28, 17, 30), 0).unwrap();
    assert!((dates::serial(moment, true) - 46384.729_166_67).abs() < 1e-6);
}

#[test]
fn a_formula_counts_as_what_it_shows() {
    let xml = |cells: &str| {
        zipped(&[
            ("xl/workbook.xml", r#"<workbook xmlns:r="x"><sheets><sheet name="A" r:id="r1"/></sheets></workbook>"#),
            ("xl/_rels/workbook.xml.rels", r#"<Relationships><Relationship Id="r1" Target="/xl/worksheets/sheet1.xml"/></Relationships>"#),
            ("xl/worksheets/sheet1.xml", &format!(r#"<worksheet><sheetData><row><c t="inlineStr"><is><t>Task</t></is></c><c t="inlineStr"><is><r><t>Due </t></r><r><t>date</t></r><rPh><t>x</t></rPh></is></c></row><row>{cells}</row></sheetData></worksheet>"#)),
        ])
    };
    let (_root, app) = app();
    let plan = planned(&app, xml(r#"<c t="str"><f>"A"&amp;"B"</f><v>AB</v></c><c><f>TODAY()</f><v>46384</v></c>"#), false);
    assert_eq!(only(&plan).row.title, "AB");
    assert_eq!(only(&plan).row.due_date, Some(at(2026, 12, 28, 12, 0)));
    let plan = planned(&app, xml(r#"<c t="e"><f>A9</f><v>#REF!</v></c>"#), false);
    assert_eq!(only(&plan).kind, Kind::Error);
    assert!(only(&plan).why.iter().any(|why| why.contains("#REF!")));
}

#[test]
fn saving_adds_the_ending_and_replaces_the_file_the_user_chose() {
    let root = tempfile::tempdir().unwrap();
    let path = view::save(&root.path().join("laporan.v2"), b"one").unwrap();
    assert_eq!(path, root.path().join("laporan.v2.xlsx"));
    assert_eq!(view::save(&path, b"two").unwrap(), path);
    assert_eq!(std::fs::read(path).unwrap(), b"two");
    assert!(view::save(&root.path().join("tidak/ada.xlsx"), b"x").is_err());
}

struct Screen {
    rt: rune::Runtime<App>,
}

impl Screen {
    fn new(app: App, size: (f32, f32)) -> Screen {
        let mut screen = Screen { rt: rune::Runtime::new(app, crate::view, size, rune::Env::new(true, 1.0)) };
        screen.settle();
        screen
    }

    fn settle(&mut self) {
        // Long enough for a menu or a dialog to finish leaving.
        for _ in 0..45 {
            self.rt.frame(1.0 / 60.0);
        }
    }

    fn click(&mut self, key: &str) {
        assert!(self.has(key), "{key} is not on screen");
        self.rt.click(key);
        self.settle();
    }

    fn has(&self, key: &str) -> bool {
        self.rt.elements().iter().any(|el| el.key.as_deref() == Some(key))
    }

    fn rect(&self, key: &str) -> [f32; 4] {
        self.rt.elements().iter().find(|el| el.key.as_deref() == Some(key)).unwrap_or_else(|| panic!("{key}")).rect
    }

    fn press(&mut self, key: rune::Key) {
        self.rt.key(rune::KeyEvent { key, mods: rune::Mods::default() });
        self.settle();
    }

    fn app(&self) -> &App {
        &self.rt.state
    }
}

/// Exports from the menu, edits the file, and imports it again: the whole way a person goes.
#[test]
fn the_menu_exports_and_the_preview_imports_and_undoes() {
    for size in [(1180.0, 760.0), (640.0, 560.0)] {
        for page in [crate::Page::Tasks, crate::Page::Scrum] {
            let (root, mut app) = app();
            add(&mut app, TaskRow { title: "Belum".into(), ..TaskRow::default() });
            add(&mut app, TaskRow { title: "Sudah".into(), status: "done".into(), ..TaskRow::default() });
            app.page = page;
            let mut screen = Screen::new(app, size);
            let out: PathBuf = root.path().join("tugas.xlsx");

            screen.click("excel");
            screen.click("excel-here");
            assert_eq!(screen.rt.file_dialog().unwrap().0, rune::FileDialogKind::Save);
            screen.rt.resolve_file_dialog(Some(out.clone())).unwrap();
            screen.settle();
            assert!(screen.has("excel-said") && screen.has("excel-open"));
            // The list leaves done tasks out until its filter shows them; the board has both.
            let rows = plan::open(cells::read(std::fs::read(&out).unwrap()).unwrap()).unwrap().lines.len();
            assert_eq!(rows, if page == crate::Page::Tasks { 1 } else { 2 });

            std::fs::write(&out, edited(&std::fs::read(&out).unwrap(), &[("G2", "Rina"), ("B9", "Dari Excel"), ("C10", "Backlog")])).unwrap();
            let before = screen.app().store.tasks.clone();
            screen.click("excel");
            screen.click("excel-import");
            screen.rt.resolve_file_dialog_files(Some(vec![out.clone()])).unwrap();
            screen.settle();
            assert!(screen.has("excel-item-9"), "{size:?}");
            assert!(screen.has("excel-tab-error"));
            let go = screen.rect("excel-go");
            assert!(go[0] >= 0.0 && go[0] + go[2] <= size.0 && go[1] + go[3] <= size.1, "{go:?}");
            assert_eq!(screen.app().store.tasks, before, "the preview saved something");

            screen.click("excel-tick-9");
            screen.click("excel-tick-9");
            screen.click("excel-go");
            assert_eq!(screen.app().store.tasks.len(), 3);
            assert!(!screen.has("excel-go"));
            assert!(screen.app().store.tasks.iter().any(|task| task.owner == "Rina"));

            screen.click("excel-undo");
            assert_eq!(screen.app().store.tasks.len(), 2);
            assert!(screen.app().store.tasks.iter().all(|task| task.owner.is_empty()));
            assert!(!screen.has("excel-undo"));
        }
    }
}

#[test]
fn the_keyboard_opens_the_menu_and_leaves_the_preview() {
    let (root, mut app) = app();
    // An empty workspace shows the welcome card instead of the pages.
    add(&mut app, TaskRow { title: "Satu".into(), ..TaskRow::default() });
    app.page = crate::Page::Tasks;
    let file = root.path().join("salah.xlsx");
    std::fs::write(&file, b"bukan excel").unwrap();
    let mut screen = Screen::new(app, (1000.0, 700.0));
    screen.click("excel");
    // The first line has the keyboard, and the arrows walk to the last one.
    for _ in 0..3 {
        screen.press(rune::Key::Down);
    }
    screen.press(rune::Key::Enter);
    let (kind, options) = screen.rt.file_dialog().unwrap();
    assert_eq!(kind, rune::FileDialogKind::Save);
    assert!(options.file_name.as_deref().is_some_and(|name| name.contains("template")));
    screen.rt.resolve_file_dialog(None).unwrap();
    screen.settle();

    screen.rt.update(|s, _| view::read(s, &file));
    screen.settle();
    assert!(screen.has("excel-again") && !screen.has("excel-go"));
    screen.press(rune::Key::Escape);
    assert!(!screen.has("excel-again"));
}

#[test]
fn a_change_behind_the_open_preview_is_shown_before_it_is_saved() {
    let (root, mut app) = app();
    let task = add(&mut app, TaskRow { title: "Desain".into(), ..TaskRow::default() });
    let file = root.path().join("tugas.xlsx");
    std::fs::write(&file, edited(&exported(&app), &[("G2", "Rina")])).unwrap();
    view::read(&mut app, &file);
    app.page = crate::Page::Tasks;
    let mut screen = Screen::new(app, (1000.0, 700.0));
    // Someone else moves the task on, later than the second the file was written in.
    screen.rt.update(|s, _| {
        s.store.write(|db| {
            vestra_core::set_task_status(db, task.id, "in_progress".into())?;
            db.execute("UPDATE tasks SET updated_at = updated_at + 5", []).map_err(|e| e.to_string())
        });
    });
    screen.settle();
    let now = |screen: &Screen| {
        let task = screen.app().store.task(task.id).unwrap();
        (task.owner.clone(), task.status.clone())
    };
    screen.click("excel-go");
    // The rows were read again, and the row that changed waits for its own tick.
    assert_eq!(now(&screen), (String::new(), "in_progress".into()));
    screen.click("excel-go");
    assert_eq!(now(&screen), (String::new(), "in_progress".into()));
    screen.click("excel-tick-2");
    screen.click("excel-go");
    // The file still says To do, and the second look showed that.
    assert_eq!(now(&screen), ("Rina".into(), "todo".into()));
    screen.click("excel-undo");
    assert_eq!(now(&screen), (String::new(), "in_progress".into()));
}
