//! English source strings with Indonesian entries, mirroring `t()` in the React renderer.

use std::sync::OnceLock;

fn indonesian() -> bool {
    static ID: OnceLock<bool> = OnceLock::new();
    *ID.get_or_init(|| {
        ["VESTRA_LANG", "LC_ALL", "LANG"]
            .iter()
            .find_map(|name| std::env::var(name).ok().filter(|value| !value.is_empty()))
            .is_some_and(|value| value.to_ascii_lowercase().starts_with("id"))
    })
}

pub fn t(source: &'static str) -> &'static str {
    if !indonesian() {
        return source;
    }
    match source {
        "Overdue" => "Terlambat",
        "Due today" => "Jatuh tempo hari ini",
        "In progress" => "Sedang dikerjakan",
        "To do" => "Belum dikerjakan",
        "Blocked" => "Terhambat",
        "Done" => "Selesai",
        "Cancelled" => "Dibatalkan",
        "Nothing due today" => "Tidak ada yang jatuh tempo hari ini",
        "No tasks yet" => "Belum ada task",
        "No project" => "Tanpa project",
        "open" => "terbuka",
        "notes" => "catatan",
        "projects" => "project",
        "Read-only preview" => "Pratinjau baca-saja",
        "Reload" => "Muat ulang",
        other => other,
    }
}
