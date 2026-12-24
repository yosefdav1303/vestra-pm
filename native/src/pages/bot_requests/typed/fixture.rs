//! The workspace the typed requests are asked about.

use super::at;
use rusqlite::params;
use std::path::Path;

type Row = (i64, &'static str, Option<i64>, &'static str, &'static str, Option<(i64, u32)>);

const NOON: u32 = 720;
const ALPHA: Option<i64> = Some(1);
const SHOP: Option<i64> = Some(2);
const HOUSE: Option<i64> = Some(3);
/// A project named after a status.
const REVIEW: Option<i64> = Some(4);

const TASKS: &[Row] = &[
    (1, "Laporan pajak", SHOP, "todo", "high", Some((3, NOON))),
    (2, "Laporan pajak tahunan", SHOP, "backlog", "medium", Some((30, NOON))),
    (3, "Siapkan presentasi besok", ALPHA, "todo", "high", Some((5, NOON))),
    (4, "Tugas akhir selesai revisi", None, "in_progress", "medium", Some((1, NOON))),
    (5, "Bayar listrik", HOUSE, "todo", "urgent", Some((0, 1020))),
    (6, "Bayar internet", HOUSE, "todo", "medium", Some((8, NOON))),
    (7, "Rapat vendor", SHOP, "todo", "medium", Some((1, 840))),
    (8, "Rapat tim desain", ALPHA, "todo", "low", Some((4, NOON))),
    (9, "Perbaiki login", ALPHA, "in_progress", "urgent", Some((-2, NOON))),
    (10, "Uji pembayaran", ALPHA, "review", "high", Some((-1, NOON))),
    (11, "Desain landing page", ALPHA, "in_progress", "medium", Some((2, NOON))),
    (12, "Migrasi server", ALPHA, "backlog", "urgent", Some((-10, NOON))),
    (13, "Riset kompetitor", ALPHA, "backlog", "low", None),
    (14, "Update katalog produk", SHOP, "in_progress", "high", Some((-3, NOON))),
    (15, "Foto produk baru", SHOP, "todo", "medium", Some((0, NOON))),
    (16, "Cek stok gudang", SHOP, "todo", "high", Some((1, NOON))),
    (17, "Balas ulasan pelanggan", SHOP, "review", "low", Some((7, NOON))),
    (18, "Kirim invoice Acme", SHOP, "todo", "urgent", Some((-5, NOON))),
    (19, "Kirim invoice Beta", SHOP, "done", "high", Some((-4, NOON))),
    (20, "Servis AC", HOUSE, "backlog", "low", Some((14, NOON))),
    (21, "Beli kado ulang tahun", HOUSE, "todo", "medium", Some((2, NOON))),
    (22, "Perpanjang STNK", HOUSE, "todo", "high", Some((-7, NOON))),
    (23, "Kunci rilis v2", REVIEW, "review", "urgent", Some((1, NOON))),
    (24, "Audit keamanan", REVIEW, "todo", "high", Some((12, NOON))),
    (25, "Dokumentasi API", REVIEW, "in_progress", "medium", Some((7, NOON))),
    (26, "Perbaiki login", REVIEW, "todo", "medium", Some((6, NOON))),
    (27, "Rencana kuartal", None, "backlog", "medium", None),
    (28, "Telepon bank", None, "todo", "high", Some((0, NOON))),
    (29, "Baca buku desain", None, "backlog", "low", None),
    (30, "Desain logo", SHOP, "done", "medium", Some((-1, NOON))),
    (31, "Setup repo", ALPHA, "done", "high", None),
    (32, "Riset harga", SHOP, "done", "low", None),
    (33, "Bersihkan gudang", HOUSE, "done", "medium", Some((0, NOON))),
    (34, "Tulis brief", ALPHA, "done", "medium", None),
    (35, "Vendor lama", SHOP, "cancelled", "low", Some((-20, NOON))),
    (36, "Ide kampanye", None, "cancelled", "medium", None),
    (37, "Buat wireframe", ALPHA, "todo", "medium", Some((1, NOON))),
    (38, "Pilih warna", ALPHA, "done", "medium", None),
    (39, "Cek bahasa", ALPHA, "todo", "low", None),
    (40, "Kirim proposal Review", ALPHA, "todo", "medium", Some((20, NOON))),
    (41, "Rahasia dihapus", ALPHA, "todo", "urgent", Some((-1, NOON))),
    (42, "Daftar BPJS", None, "todo", "medium", Some((15, NOON))),
];

/// Task, and when it was finished.
const DONE: &[(i64, i64)] = &[(19, -1), (30, -1), (31, -3), (32, -9), (33, 0), (34, -8), (38, -1)];

const NOTES: &[(&str, &str, Option<i64>, &str)] = &[
    ("Rapat vendor", "Vendor minta uang muka 30 persen", SHOP, "Inbox"),
    ("Rapat tim", "Bahas jadwal rilis dan anggaran iklan", ALPHA, "Inbox"),
    ("Resep rendang", "Santan, cabai, daging dua kilo", None, "Inbox"),
    ("Anggaran 2027", "Sewa naik sepuluh persen", SHOP, "Inbox"),
    ("Strategi toko", "Pricing model for the new catalog", SHOP, "Inbox"),
    ("Keputusan desain", "Warna logo pakai hijau tua", SHOP, "Inbox"),
    ("Daftar belanja", "Beras, telur, sabun", HOUSE, "Inbox"),
    ("Kontak penting", "Vendor listrik Pak Joko", HOUSE, "Inbox"),
    ("Ide konten", "Video proses produksi", None, "Inbox"),
    ("Retro sprint 11", "Terlalu banyak tugas mendadak", ALPHA, "Inbox"),
    ("Checklist rilis", "Uji, cadangkan, umumkan", REVIEW, "Inbox"),
    ("Buku yang dibaca", "Atomic Habits", None, "Inbox"),
    ("Latihan lari", "Lima kilometer tiap Selasa", None, "Inbox"),
    ("Vendor arsip", "Kontrak vendor lama", SHOP, "Archive"),
    ("Vendor dihapus", "Jangan tampil", SHOP, "Inbox"),
];

const FILES: &[(&str, Option<i64>)] = &[
    ("kontrak vendor.pdf", SHOP),
    ("proposal-acme.pdf", SHOP),
    ("logo-toko.png", SHOP),
    ("jadwal rilis.txt", ALPHA),
];

/// Many finished and open tasks, for measuring time.
pub(super) fn fill(root: &Path, tasks: i64) {
    let mut db = vestra_core::open_database(&vestra_core::database_path(root)).unwrap();
    let all = db.transaction().unwrap();
    for n in 0..tasks {
        let status = ["todo", "done", "backlog", "in_progress"][n as usize % 4];
        let due = at(n % 200 - 100, NOON);
        all.execute(
            "INSERT INTO tasks(title,project_id,status,priority,due_date,completed_at,created_at,updated_at)
             VALUES(?1,?2,?3,'medium',?4,?5,0,0)",
            params![format!("Pekerjaan lapangan {n} blok {}", n % 37), n % 4 + 1, status, due, (status == "done").then_some(due)],
        )
        .unwrap();
    }
    all.commit().unwrap();
}

pub(super) fn build(root: &Path) {
    vestra_core::ensure_layout(root).unwrap();
    let db = vestra_core::open_database(&vestra_core::database_path(root)).unwrap();
    for name in ["Alpha", "Toko Online", "Rumah", "Review"] {
        vestra_core::create_project(&db, name.into(), String::new(), None).unwrap();
    }
    for (name, status, from, to) in [("Sprint 12", "active", -3, 10), ("Sprint 13", "planned", 11, 24)] {
        db.execute(
            "INSERT INTO sprints(project_id,name,status,starts_at,ends_at,created_at,updated_at)
             VALUES(1,?1,?2,?3,?4,0,0)",
            params![name, status, at(from, NOON), at(to, NOON)],
        )
        .unwrap();
    }
    for (id, title, project, status, priority, due) in TASKS {
        let done = DONE.iter().find(|(task, _)| task == id).map(|(_, day)| at(*day, 500));
        let parent = matches!(id, 37..=39).then_some(11);
        let sprint = matches!(id, 9..=11 | 31).then_some(1);
        db.execute(
            "INSERT INTO tasks(id,title,project_id,status,priority,due_date,completed_at,parent_id,
             sprint_id,deleted_at,created_at,updated_at) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?1)",
            params![
                id, title, project, status, priority, due.map(|(day, minute)| at(day, minute)),
                done, parent, sprint, (*id == 41).then_some(1), at(-40, 0)
            ],
        )
        .unwrap();
    }
    for (index, (title, body, project, folder)) in NOTES.iter().enumerate() {
        db.execute(
            "INSERT INTO notes(title,body,project_id,folder,updated_at,deleted_at) VALUES(?1,?2,?3,?4,?5,?6)",
            params![title, body, project, folder, index as i64, (*title == "Vendor dihapus").then_some(1)],
        )
        .unwrap();
    }
    for (name, project) in FILES {
        std::fs::write(root.join("Files").join(name), "isi berkas").unwrap();
        db.execute(
            "INSERT INTO file_assets(name,relative_path,size_bytes,project_id,created_at,updated_at)
             VALUES(?1,?2,10,?3,0,0)",
            params![name, format!("Files/{name}"), project],
        )
        .unwrap();
    }
    for (task, day, start, end) in [(16, 1, 540, 600), (7, 1, 780, 870), (5, 0, 900, 960), (8, 4, 600, 660)] {
        db.execute(
            "INSERT INTO work_blocks(task_id,starts_at,ends_at) VALUES(?1,?2,?3)",
            params![task, at(day, start), at(day, end)],
        )
        .unwrap();
    }
    for (task, day, start, minutes) in [(9, 0, 480, 25), (14, 0, 540, 50), (9, -1, 600, 40), (11, -3, 600, 60), (32, -9, 600, 90)] {
        vestra_core::add_focus_session(&db, Some(task), at(day, start), minutes * 60).unwrap();
    }
    let reminders = serde_json::json!([
        {"id": 1, "text": "Telepon dokter", "at": at(1, 480)},
        {"id": 2, "text": "Minum obat", "at": at(0, 1200)},
    ]);
    vestra_core::write_setting(&db, "notch.reminders", &reminders.to_string()).unwrap();
    vestra_core::write_setting(&db, "native.language", "id").unwrap();
}
