//! English source strings with Indonesian entries, mirroring `t()` in the React renderer.

use std::sync::atomic::{AtomicBool, Ordering};

static INDONESIAN: AtomicBool = AtomicBool::new(false);

/// The language from `VESTRA_LANG` or the system locale, used until Settings says otherwise.
pub fn system_is_indonesian() -> bool {
    ["VESTRA_LANG", "LC_ALL", "LANG"]
        .iter()
        .find_map(|name| std::env::var(name).ok().filter(|value| !value.is_empty()))
        .is_some_and(|value| value.to_ascii_lowercase().starts_with("id"))
}

pub fn set_indonesian(on: bool) {
    INDONESIAN.store(on, Ordering::Relaxed);
}

pub fn is_indonesian() -> bool {
    INDONESIAN.load(Ordering::Relaxed)
}

pub fn t(source: &'static str) -> &'static str {
    if !is_indonesian() {
        return source;
    }
    match source {
        "Overdue" => "Terlambat",
        "New note" => "Note baru",
        "No notes yet" => "Belum ada note",
        "Edit" => "Edit",
        "Read" => "Baca",
        "Mode" => "Mode",
        "Saving…" => "Menyimpan…",
        "Saved" => "Tersimpan",
        "Heading 1" => "Judul 1",
        "Heading 2" => "Judul 2",
        "Heading 3" => "Judul 3",
        "To-do" => "To-do",
        "Bullet" => "Butir",
        "Numbered" => "Bernomor",
        "Quote" => "Kutipan",
        "Code" => "Kode",
        "Divider" => "Pemisah",
        "Table" => "Tabel",
        "Write in Markdown, or add a block above" => "Tulis dalam Markdown, atau tambah blok di atas",
        "Pick a note, or make a new one" => "Pilih note, atau buat yang baru",
        "No files yet" => "Belum ada file",
        "Missing" => "Hilang",
        "Open" => "Buka",
        "Trash" => "Sampah",
        "View" => "Tampilan",
        "Trash is empty" => "Sampah kosong",
        "Nothing archived" => "Belum ada arsip",
        "Confirm delete" => "Konfirmasi hapus",
        "Delete forever" => "Hapus permanen",
        "Note" => "Note",
        "Task" => "Task",
        "Restore" => "Pulihkan",
        "Due today" => "Jatuh tempo hari ini",
        "In progress" => "Sedang dikerjakan",
        "To do" => "Belum dikerjakan",
        "Blocked" => "Terhambat",
        "Done" => "Selesai",
        "Nothing due today" => "Tidak ada yang jatuh tempo hari ini",
        "No tasks yet" => "Belum ada task",
        "No project" => "Tanpa project",
        "No sprint" => "Tanpa sprint",
        "open" => "terbuka",
        "notes" => "catatan",
        "projects" => "project",
        "Reload" => "Muat ulang",
        "Add a task and press Enter" => "Tulis task lalu tekan Enter",
        "All projects" => "Semua project",
        "Title" => "Judul",
        "Description" => "Deskripsi",
        "Priority" => "Prioritas",
        "Status" => "Status",
        "Project" => "Project",
        "Due date" => "Jatuh tempo",
        "No due date" => "Tanpa jatuh tempo",
        "Tomorrow" => "Besok",
        "Next week" => "Minggu depan",
        "Clear" => "Hapus",
        "Save" => "Simpan",
        "Archive" => "Arsipkan",
        "Move to trash" => "Pindahkan ke sampah",
        "Edit task" => "Edit task",
        "Low" => "Rendah",
        "Medium" => "Sedang",
        "High" => "Tinggi",
        "Urgent" => "Mendesak",
        "New sprint name" => "Nama sprint baru",
        "Add sprint" => "Tambah sprint",
        "No sprints yet" => "Belum ada sprint",
        "Backlog" => "Backlog",
        "Nothing here" => "Kosong",
        "New project name" => "Nama project baru",
        "Add project" => "Tambah project",
        "No projects yet" => "Belum ada project",
        "tasks done" => "task selesai",
        "Planned" => "Direncanakan",
        "Active" => "Aktif",
        "Paused" => "Dijeda",
        "Archived" => "Diarsipkan",
        "Previous" => "Sebelumnya",
        "Next" => "Berikutnya",
        "more" => "lagi",
        "Start" => "Mulai",
        "Stop and log" => "Berhenti dan catat",
        "No task" => "Tanpa task",
        "Focused today" => "Fokus hari ini",
        "Recent sessions" => "Sesi terakhir",
        "No sessions yet" => "Belum ada sesi",
        "Length" => "Durasi",
        "Language" => "Bahasa",
        "Workspace" => "Workspace",
        "Workspace folder" => "Folder workspace",
        "Change the folder in the Vestra desktop app. This window follows it." => {
            "Ganti folder lewat aplikasi desktop Vestra. Jendela ini mengikutinya."
        }
        "Automatic backup" => "Backup otomatis",
        "Keeps a daily copy of the workspace database" => "Menyimpan salinan harian database workspace",
        "About" => "Tentang",
        "Native window drawn by Rune, no webview" => "Jendela native digambar Rune, tanpa webview",
        "min" => "mnt",
        other => other,
    }
}
