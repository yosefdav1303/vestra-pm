//! Only on the throwaway check branch: sample tasks, sample files and an open preview.
use std::path::Path;

use vestra_core::{Task, TaskRow};

use super::{book, view, with_world};
use crate::App;

const DAY: i64 = 86_400;

fn midnight(days: i64) -> i64 {
    let day = chrono::Local::now().date_naive() + chrono::Duration::days(days);
    day.and_hms_opt(0, 0, 0).unwrap().and_local_timezone(chrono::Local).earliest().unwrap().timestamp()
}

fn files(s: &App, dir: &Path, tongue: &str) {
    let tasks: Vec<&Task> = s.store.tasks.iter().collect();
    let empty = with_world(s, |world| book::write(&[], world, true)).unwrap();
    let full = with_world(s, |world| book::write(&tasks, world, false)).unwrap();
    std::fs::write(dir.join(format!("template-{tongue}.xlsx")), &empty).unwrap();
    std::fs::write(dir.join(format!("export-{tongue}.xlsx")), &full).unwrap();
    // What a person may send back: changed rows, new rows and rows with mistakes.
    let mut book = umya_spreadsheet::reader::xlsx::read_reader(std::io::Cursor::new(&full), true).unwrap();
    let sheet = book.sheet_by_name_mut("Tasks").unwrap();
    let end = (tasks.len() + 8) as u32;
    let mut put = |cell: String, words: &str| { sheet.cell_mut(cell.as_str()).set_value_string(words); };
    put("G2".into(), "Rina");
    put("C4".into(), if tongue == "id" { "Selesai" } else { "Done" });
    for (n, row) in [
        ["Cetak menu dan daftar harga", "Belum", "Tinggi", "Pembukaan Kafe", "28/01/2027"],
        ["Pesan cangkir dan sedotan", "Belum", "Sedang", "Pembukaan Kafe", "2 Feb 2027"],
        ["Latihan barista", "Belum", "Tinggi", "Pelatihan Tim", "05/02/2027"],
        ["Pasang papan nama", "Nanti saja", "Sedang", "Pembukaan Kafe", ""],
        ["Undang tetangga sekitar", "Belum", "Rendah", "Pembukaan Kafe", "31/02/2027"],
        ["", "Belum", "Rendah", "", ""],
    ].iter().enumerate() {
        for (column, words) in ["B", "C", "D", "E", "I"].iter().zip(row) {
            if !words.is_empty() { put(format!("{column}{}", end + n as u32), words); }
        }
    }
    let mut bytes = Vec::new();
    umya_spreadsheet::writer::xlsx::write_writer(&book, &mut bytes).unwrap();
    std::fs::write(dir.join(format!("import-{tongue}.xlsx")), bytes).unwrap();
}

fn seed(s: &mut App) {
    s.store.write(|db| {
        for key in ["native.onboarded", "native.bot_intro"] { vestra_core::write_setting(db, key, "1")?; }
        vestra_core::write_setting(db, "native.language", "id")?;
        vestra_core::write_setting(db, "excel.workspace", "00c0ffee00c0ffee00c0ffee00c0ffee")
    }).unwrap();
    if !s.store.tasks.is_empty() { return; }
    s.store.write(|db| {
        let cafe = vestra_core::create_project(db, "Pembukaan Kafe".into(), String::new(), None)?.id;
        let web = vestra_core::create_project(db, "Website Toko".into(), String::new(), None)?.id;
        let sprint = vestra_core::create_sprint(db, "Sprint 1".into(), String::new(), Some(cafe))?.id;
        let tx = db.transaction().map_err(|e| e.to_string())?;
        for (title, status, priority, project, sprint, owner, start, due, points, minutes, repeat, about) in [
            ("Survei lokasi", "todo", "high", Some(cafe), Some(sprint), "Sari", Some(0), Some(3), "3", Some(90), "", "Cek parkir, listrik dan izin sewa."),
            ("Urus izin usaha", "in_progress", "high", Some(cafe), Some(sprint), "Budi", Some(-2), Some(7), "5", None, "", ""),
            ("Desain logo dan menu", "review", "medium", Some(cafe), Some(sprint), "Dewi", None, Some(5), "3", Some(240), "", "Tiga pilihan warna."),
            ("Hubungi supplier kopi", "todo", "medium", Some(cafe), Some(sprint), "Andi", None, Some(4), "2", Some(30), "", ""),
            ("Rapat mingguan tim", "todo", "low", Some(cafe), None, "Sari", None, Some(6), "", Some(60), "weekly", ""),
            ("Foto produk", "todo", "medium", Some(web), None, "Dewi", Some(5), Some(9), "", Some(120), "", ""),
            ("Tulis halaman Tentang Kami", "backlog", "low", Some(web), None, "", None, None, "", None, "", ""),
            ("Bayar domain", "done", "high", Some(web), None, "Budi", None, Some(-1), "", None, "", ""),
        ] {
            vestra_core::insert_task_row(&tx, &TaskRow {
                title: title.into(), description: about.into(), status: status.into(), priority: priority.into(),
                owner: owner.into(), estimate: points.into(), duration_minutes: minutes, requirement: String::new(),
                project_id: project, sprint_id: sprint, start_date: start.map(midnight),
                due_date: due.map(|day| midnight(day) + 9 * DAY / 24), recurrence: repeat.into(),
            })?;
        }
        tx.commit().map_err(|e| e.to_string())
    }).unwrap();
}

pub fn prepare(s: &mut App) {
    if let Some(dir) = std::env::var_os("VX_SEED") {
        seed(s);
        for (tongue, name) in [(true, "id"), (false, "en")] {
            crate::i18n::set_indonesian(tongue);
            files(s, Path::new(&dir), name);
        }
        std::process::exit(0);
    }
    if let Some(tongue) = std::env::var_os("VX_LANG") {
        crate::i18n::set_indonesian(tongue == "id");
    }
    if let Some(file) = std::env::var_os("VX_OPEN") {
        view::read(s, Path::new(&file));
    }
}
