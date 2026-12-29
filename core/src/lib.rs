//! Vestra workspace storage shared by the Tauri app and the native frontend.
//! Every function takes an open connection, so neither frontend owns the logic.

mod backup;
mod canvas;
mod design;
mod docx;
mod export;
mod file_ops;
#[cfg(test)]
mod file_ops_tests;
mod files;
mod notes;
mod relocate;
#[cfg(test)]
mod relocate_tests;
mod task_rows;

pub use backup::{
    auto_backup_tick_impl as tick_auto_backup, backup_safety_status, backup_workspace_now,
    list_workspace_snapshots, restore_workspace_snapshot, set_auto_backup_enabled,
    BackupSafetyStatus, WorkspaceSnapshot,
};
pub use canvas::*;
pub use design::*;
pub use docx::{document_xml, docx_bytes, docx_text_pages, file_name};
pub use export::*;
pub use file_ops::*;
pub use files::*;
pub use notes::*;
pub use relocate::*;
pub use task_rows::*;

use chrono::{DateTime, Datelike, Duration, Local, LocalResult, NaiveDate, TimeZone, Weekday};
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub const SCHEMA_VERSION: i64 = 22;

#[derive(Debug, Serialize)]
pub struct FocusSession {
    pub id: i64,
    pub task_id: Option<i64>,
    pub started_at: i64,
    pub seconds: i64,
}

#[derive(Debug, Serialize)]
pub struct Project {
    pub id: i64,
    pub name: String,
    pub description: String,
    pub status: String,
    pub color: String,
    pub updated_at: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Task {
    pub id: i64,
    pub title: String,
    pub description: String,
    pub status: String,
    pub priority: String,
    pub project_id: Option<i64>,
    pub sprint_id: Option<i64>,
    pub needs_triage: bool,
    pub updated_at: i64,
    pub due_date: Option<i64>,
    pub owner: String,
    pub estimate: String,
    pub duration_minutes: Option<i64>,
    pub requirement: String,
    pub completed_at: Option<i64>,
    pub start_date: Option<i64>,
    pub parent_id: Option<i64>,
    pub recurrence: String,
    pub depends_on: String,
    pub custom_fields: String,
    pub recurring_parent_id: Option<i64>,
    pub recurrence_anchor: Option<i64>,
    pub deleted_at: Option<i64>,
}

pub const TASK_COLS: &str = "id, title, description, status, priority, project_id, sprint_id, needs_triage, updated_at, due_date, owner, estimate, requirement, completed_at, start_date, parent_id, recurrence, depends_on, custom_fields, recurring_parent_id, recurrence_anchor, deleted_at, duration_minutes";

pub fn map_task_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Task> {
    Ok(Task {
        id: row.get(0)?,
        title: row.get(1)?,
        description: row.get(2)?,
        status: row.get(3)?,
        priority: row.get(4)?,
        project_id: row.get(5)?,
        sprint_id: row.get(6)?,
        needs_triage: row.get::<_, i64>(7)? != 0,
        updated_at: row.get(8)?,
        due_date: row.get(9)?,
        owner: row.get(10)?,
        estimate: row.get(11)?,
        requirement: row.get(12)?,
        completed_at: row.get(13)?,
        start_date: row.get(14)?,
        parent_id: row.get(15)?,
        recurrence: row.get(16)?,
        depends_on: row.get(17)?,
        custom_fields: row.get(18)?,
        recurring_parent_id: row.get(19)?,
        recurrence_anchor: row.get(20)?,
        deleted_at: row.get(21)?,
        duration_minutes: row.get(22)?,
    })
}

pub fn task_select(where_clause: &str) -> String {
    if where_clause.is_empty() {
        format!("SELECT {TASK_COLS} FROM tasks")
    } else {
        format!("SELECT {TASK_COLS} FROM tasks WHERE {where_clause}")
    }
}

pub fn get_task(connection: &rusqlite::Connection, task_id: i64) -> Result<Task, String> {
    connection
        .query_row(&task_select("id = ?1"), params![task_id], map_task_row)
        .map_err(|error| error.to_string())
}

#[derive(Debug, Serialize)]
pub struct TaskComment {
    pub id: i64,
    pub task_id: i64,
    pub body: String,
    pub kind: String,
    pub created_at: i64,
}

pub fn map_task_comment_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<TaskComment> {
    Ok(TaskComment {
        id: row.get(0)?,
        task_id: row.get(1)?,
        body: row.get(2)?,
        kind: row.get(3)?,
        created_at: row.get(4)?,
    })
}

pub fn add_task_activity(
    connection: &Connection,
    task_id: i64,
    body: impl AsRef<str>,
) -> Result<(), String> {
    connection
        .execute(
            "INSERT INTO task_comments(task_id, body, kind, created_at) VALUES (?1, ?2, 'activity', ?3)",
            params![task_id, body.as_ref(), now_unix()],
        )
        .map_err(|error| error.to_string())?;
    Ok(())
}

#[derive(Debug, Serialize)]
pub struct Sprint {
    pub id: i64,
    pub project_id: Option<i64>,
    pub name: String,
    pub goal: String,
    pub status: String,
    pub updated_at: i64,
    pub starts_at: Option<i64>,
    pub ends_at: Option<i64>,
}

pub fn database_path(root: &Path) -> PathBuf {
    root.join(".vestra").join("workspace.db")
}

pub fn ensure_layout(root: &Path) -> Result<(), String> {
    for folder in ["Notes", "Projects", "Files", "Exports", ".vestra"] {
        fs::create_dir_all(root.join(folder)).map_err(|error| error.to_string())?;
    }
    Ok(())
}

pub fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs() as i64)
        .unwrap_or_default()
}

pub fn open_database(path: &Path) -> Result<Connection, String> {
    let mut connection = Connection::open(path).map_err(|error| error.to_string())?;
    // Two windows and the bots write from connections of their own. A transaction that reads
    // before it writes takes its turn first: started as a reader, it fails at once when another
    // write lands in between, whatever the busy timeout says.
    connection.set_transaction_behavior(rusqlite::TransactionBehavior::Immediate);
    connection
        .execute_batch(
            "PRAGMA foreign_keys = ON;
             PRAGMA busy_timeout = 5000;
             PRAGMA journal_mode = WAL;
             CREATE TABLE IF NOT EXISTS schema_migrations (
                 version INTEGER PRIMARY KEY,
                 applied_at INTEGER NOT NULL
             );",
        )
        .map_err(|error| error.to_string())?;

    let version: i64 = connection
        .query_row(
            "SELECT COALESCE(MAX(version), 0) FROM schema_migrations",
            [],
            |row| row.get(0),
        )
        .map_err(|error| error.to_string())?;

    if version < SCHEMA_VERSION {
        let transaction = connection
            .transaction()
            .map_err(|error| error.to_string())?;
        transaction
            .execute_batch(
                "CREATE TABLE IF NOT EXISTS workspace_meta (
                     key TEXT PRIMARY KEY,
                     value TEXT NOT NULL
                 );
                 CREATE TABLE IF NOT EXISTS notes (
                     id INTEGER PRIMARY KEY AUTOINCREMENT,
                     title TEXT NOT NULL,
                     folder TEXT NOT NULL DEFAULT 'Inbox',
                     tags TEXT NOT NULL DEFAULT '',
                     body TEXT NOT NULL,
                     updated_at INTEGER NOT NULL
                 );
                 CREATE TABLE IF NOT EXISTS projects (
                     id INTEGER PRIMARY KEY AUTOINCREMENT,
                     name TEXT NOT NULL,
                     description TEXT NOT NULL DEFAULT '',
                     status TEXT NOT NULL DEFAULT 'active',
                     created_at INTEGER NOT NULL,
                     updated_at INTEGER NOT NULL
                 );
                 CREATE TABLE IF NOT EXISTS sprints (
                     id INTEGER PRIMARY KEY AUTOINCREMENT,
                     project_id INTEGER REFERENCES projects(id) ON DELETE SET NULL,
                     name TEXT NOT NULL,
                     goal TEXT NOT NULL DEFAULT '',
                     status TEXT NOT NULL DEFAULT 'planned',
                     starts_at INTEGER,
                     ends_at INTEGER,
                     created_at INTEGER NOT NULL,
                     updated_at INTEGER NOT NULL
                 );
                 CREATE TABLE IF NOT EXISTS tasks (
                     id INTEGER PRIMARY KEY AUTOINCREMENT,
                     title TEXT NOT NULL,
                     description TEXT NOT NULL DEFAULT '',
                     status TEXT NOT NULL DEFAULT 'backlog',
                     priority TEXT NOT NULL DEFAULT 'medium',
                     project_id INTEGER REFERENCES projects(id) ON DELETE SET NULL,
                     sprint_id INTEGER REFERENCES sprints(id) ON DELETE SET NULL,
                     source_note_id INTEGER REFERENCES notes(id) ON DELETE SET NULL,
                     needs_triage INTEGER NOT NULL DEFAULT 1,
                     created_at INTEGER NOT NULL,
                     updated_at INTEGER NOT NULL,
                     completed_at INTEGER
                 );
                 CREATE TABLE IF NOT EXISTS file_assets (
                     id INTEGER PRIMARY KEY AUTOINCREMENT,
                     name TEXT NOT NULL,
                     relative_path TEXT NOT NULL UNIQUE,
                     mime_type TEXT NOT NULL DEFAULT '',
                     size_bytes INTEGER NOT NULL DEFAULT 0,
                     folder TEXT NOT NULL DEFAULT 'Files',
                     preview_status TEXT NOT NULL DEFAULT 'unsupported',
                     index_status TEXT NOT NULL DEFAULT 'queued',
                     availability TEXT NOT NULL DEFAULT 'available',
                     created_at INTEGER NOT NULL,
                     updated_at INTEGER NOT NULL
                 );
                 CREATE TABLE IF NOT EXISTS settings (
                     key TEXT PRIMARY KEY,
                     value TEXT NOT NULL,
                     updated_at INTEGER NOT NULL
                 );
                 CREATE INDEX IF NOT EXISTS idx_notes_updated_at ON notes(updated_at DESC);
                 CREATE INDEX IF NOT EXISTS idx_tasks_updated_at ON tasks(updated_at DESC);
                 CREATE UNIQUE INDEX IF NOT EXISTS idx_tasks_source_note_unique ON tasks(source_note_id) WHERE source_note_id IS NOT NULL;
                 CREATE INDEX IF NOT EXISTS idx_files_updated_at ON file_assets(updated_at DESC);
                 INSERT OR IGNORE INTO workspace_meta(key, value) VALUES ('workspace_name', 'Personal workspace');",
            )
            .map_err(|error| error.to_string())?;
        if version < 2 {
            transaction
                .execute_batch("ALTER TABLE tasks ADD COLUMN dismissed_at INTEGER;")
                .map_err(|error| error.to_string())?;
        }
        if version < 3 {
            transaction
                .execute_batch(
                    "DELETE FROM tasks WHERE source_note_id IS NOT NULL AND id NOT IN (SELECT MIN(id) FROM tasks WHERE source_note_id IS NOT NULL GROUP BY source_note_id); CREATE UNIQUE INDEX IF NOT EXISTS idx_tasks_source_note_unique ON tasks(source_note_id) WHERE source_note_id IS NOT NULL;",
                )
                .map_err(|error| error.to_string())?;
        }
        if version < 4 {
            transaction
                .execute_batch(
                    "CREATE TABLE IF NOT EXISTS canvas_items (
                         id INTEGER PRIMARY KEY AUTOINCREMENT,
                         kind TEXT NOT NULL DEFAULT 'sticky',
                         x REAL NOT NULL DEFAULT 0,
                         y REAL NOT NULL DEFAULT 0,
                         w REAL NOT NULL DEFAULT 170,
                         h REAL NOT NULL DEFAULT 0,
                         text TEXT NOT NULL DEFAULT '',
                         color TEXT NOT NULL DEFAULT 'amber',
                         from_id INTEGER REFERENCES canvas_items(id) ON DELETE CASCADE,
                         to_id INTEGER REFERENCES canvas_items(id) ON DELETE CASCADE,
                         updated_at INTEGER NOT NULL
                     );
                     CREATE INDEX IF NOT EXISTS idx_canvas_items_updated_at ON canvas_items(updated_at DESC);",
                )
                .map_err(|error| error.to_string())?;
        }
        if version < 5 {
            transaction
                .execute_batch(
                    "ALTER TABLE tasks ADD COLUMN due_date INTEGER;
                     ALTER TABLE tasks ADD COLUMN owner TEXT NOT NULL DEFAULT '';
                     ALTER TABLE tasks ADD COLUMN estimate TEXT NOT NULL DEFAULT '';
                     ALTER TABLE tasks ADD COLUMN requirement TEXT NOT NULL DEFAULT '';",
                )
                .map_err(|error| error.to_string())?;
        }
        if version < 6 {
            // Hanya menambah kolom/tabel: tidak ada baris notes yang diubah atau dihapus.
            transaction
                .execute_batch(
                    "ALTER TABLE notes ADD COLUMN parent_id INTEGER;
                     ALTER TABLE notes ADD COLUMN favorite INTEGER NOT NULL DEFAULT 0;
                     ALTER TABLE notes ADD COLUMN deleted_at INTEGER;
                     CREATE TABLE IF NOT EXISTS focus_sessions (
                         id INTEGER PRIMARY KEY AUTOINCREMENT,
                         task_id INTEGER REFERENCES tasks(id) ON DELETE SET NULL,
                         started_at INTEGER NOT NULL,
                         seconds INTEGER NOT NULL
                     );
                     CREATE INDEX IF NOT EXISTS idx_focus_sessions_started_at ON focus_sessions(started_at DESC);
                     CREATE INDEX IF NOT EXISTS idx_notes_parent_id ON notes(parent_id);",
                )
                .map_err(|error| error.to_string())?;
        }
        if version < 7 {
            // Beberapa canvas: item lama masuk ke canvas pertama, tidak ada yang dihapus.
            transaction
                .execute_batch(
                    "CREATE TABLE IF NOT EXISTS canvases (
                         id INTEGER PRIMARY KEY AUTOINCREMENT,
                         name TEXT NOT NULL,
                         created_at INTEGER NOT NULL
                     );
                     INSERT OR IGNORE INTO canvases(id, name, created_at) VALUES (1, 'Main canvas', strftime('%s','now'));
                     CREATE TABLE IF NOT EXISTS canvas_items (
                         id INTEGER PRIMARY KEY AUTOINCREMENT,
                         kind TEXT NOT NULL DEFAULT 'sticky',
                         x REAL NOT NULL DEFAULT 0,
                         y REAL NOT NULL DEFAULT 0,
                         w REAL NOT NULL DEFAULT 170,
                         h REAL NOT NULL DEFAULT 0,
                         text TEXT NOT NULL DEFAULT '',
                         color TEXT NOT NULL DEFAULT 'amber',
                         from_id INTEGER REFERENCES canvas_items(id) ON DELETE CASCADE,
                         to_id INTEGER REFERENCES canvas_items(id) ON DELETE CASCADE,
                         updated_at INTEGER NOT NULL
                     );
                     ALTER TABLE canvas_items ADD COLUMN canvas_id INTEGER NOT NULL DEFAULT 1;
                     CREATE INDEX IF NOT EXISTS idx_canvas_items_canvas_id ON canvas_items(canvas_id);",
                )
                .map_err(|error| error.to_string())?;
        }
        if version < 8 {
            // File bisa ditautkan ke project atau sprint.
            transaction
                .execute_batch(
                    "ALTER TABLE file_assets ADD COLUMN project_id INTEGER;
                     ALTER TABLE file_assets ADD COLUMN sprint_id INTEGER;",
                )
                .map_err(|error| error.to_string())?;
        }
        if version < 9 {
            // Task punya tanggal mulai selain tenggat.
            transaction
                .execute_batch("ALTER TABLE tasks ADD COLUMN start_date INTEGER;")
                .map_err(|error| error.to_string())?;
        }
        if version < 11 {
            // Project punya warna sendiri; yang lama diisi dari palet sesuai urutan id.
            transaction
                .execute_batch(
                    "ALTER TABLE projects ADD COLUMN color TEXT NOT NULL DEFAULT '';
                     UPDATE projects SET color = CASE (id % 5)
                         WHEN 0 THEN '#5b9dff'
                         WHEN 1 THEN '#ef6b6b'
                         WHEN 2 THEN '#5fd08f'
                         WHEN 3 THEN '#e5b454'
                         ELSE '#b48cff'
                     END;",
                )
                .map_err(|error| error.to_string())?;
        }
        if version < 10 {
            // Note project dikaitkan lewat id, bukan nama folder yang bisa berubah.
            transaction
                .execute_batch(
                    "ALTER TABLE notes ADD COLUMN project_id INTEGER;
                     UPDATE notes SET project_id = (
                         SELECT MIN(id) FROM projects WHERE projects.name = notes.folder
                     ) WHERE folder <> 'Archive';",
                )
                .map_err(|error| error.to_string())?;
        }
        if version < 12 {
            // Task engine: subtask, recurrence, dependency, dan custom field hanya
            // menambah metadata. Task lama tetap apa adanya.
            transaction
                .execute_batch(
                    "ALTER TABLE tasks ADD COLUMN parent_id INTEGER REFERENCES tasks(id) ON DELETE SET NULL;
                     ALTER TABLE tasks ADD COLUMN recurrence TEXT NOT NULL DEFAULT '';
                     ALTER TABLE tasks ADD COLUMN depends_on TEXT NOT NULL DEFAULT '';
                     ALTER TABLE tasks ADD COLUMN custom_fields TEXT NOT NULL DEFAULT '{}';
                     CREATE INDEX IF NOT EXISTS idx_tasks_parent_id ON tasks(parent_id);",
                )
                .map_err(|error| error.to_string())?;
        }
        if version < 13 {
            // Riwayat versi notes: hanya snapshot tambahan, isi note aktif tidak diubah.
            transaction
                .execute_batch(
                    "CREATE TABLE IF NOT EXISTS note_versions (
                         id INTEGER PRIMARY KEY AUTOINCREMENT,
                         note_id INTEGER NOT NULL REFERENCES notes(id) ON DELETE CASCADE,
                         title TEXT NOT NULL,
                         folder TEXT NOT NULL,
                         tags TEXT NOT NULL,
                         body TEXT NOT NULL,
                         created_at INTEGER NOT NULL
                     );
                     CREATE INDEX IF NOT EXISTS idx_note_versions_note ON note_versions(note_id, created_at DESC);",
                )
                .map_err(|error| error.to_string())?;
        }
        if version < 14 {
            // Lineage occurrence recurring: undo hanya menyentuh clone yang
            // benar-benar dibuat oleh completion task itu.
            transaction
                .execute_batch(
                    "ALTER TABLE tasks ADD COLUMN recurring_parent_id INTEGER REFERENCES tasks(id) ON DELETE SET NULL;
                     CREATE INDEX IF NOT EXISTS idx_tasks_recurring_parent ON tasks(recurring_parent_id);",
                )
                .map_err(|error| error.to_string())?;
        }
        if version < 15 {
            // Anchor seri mempertahankan tanggal asli monthly (mis. 31)
            // meskipun occurrence sebelumnya ter-clamp ke 28/30.
            transaction
                .execute_batch("ALTER TABLE tasks ADD COLUMN recurrence_anchor INTEGER;")
                .map_err(|error| error.to_string())?;
        }
        if version < 16 {
            // Aktivitas task hanya menambah catatan; task existing tidak berubah.
            transaction
                .execute_batch(
                    "CREATE TABLE IF NOT EXISTS task_comments (
                         id INTEGER PRIMARY KEY AUTOINCREMENT,
                         task_id INTEGER NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
                         body TEXT NOT NULL,
                         kind TEXT NOT NULL DEFAULT 'comment',
                         created_at INTEGER NOT NULL
                     );
                     CREATE INDEX IF NOT EXISTS idx_task_comments_task ON task_comments(task_id, created_at);",
                )
                .map_err(|error| error.to_string())?;
        }
        if version < 17 {
            // Trash task bersifat reversible selama retensi; data lama tidak dihapus.
            transaction
                .execute_batch("ALTER TABLE tasks ADD COLUMN deleted_at INTEGER;")
                .map_err(|error| error.to_string())?;
        }
        if version < 18 {
            transaction
                .execute_batch(
                    "ALTER TABLE tasks ADD COLUMN duration_minutes INTEGER;
                 CREATE TABLE work_blocks (
                     id INTEGER PRIMARY KEY AUTOINCREMENT,
                     task_id INTEGER NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
                     starts_at INTEGER NOT NULL,
                     ends_at INTEGER NOT NULL CHECK(ends_at > starts_at),
                     remind INTEGER NOT NULL DEFAULT 0
                 );
                 CREATE INDEX idx_work_blocks_time ON work_blocks(starts_at, ends_at);
                 CREATE TABLE checklist_tasks (
                     note_id INTEGER NOT NULL REFERENCES notes(id) ON DELETE CASCADE,
                     item TEXT NOT NULL,
                     occurrence INTEGER NOT NULL,
                     task_id INTEGER NOT NULL UNIQUE REFERENCES tasks(id) ON DELETE CASCADE,
                     PRIMARY KEY(note_id, item, occurrence)
                 );",
                )
                .map_err(|error| error.to_string())?;
        }
        if version < 19 {
            transaction.execute_batch(
                "CREATE TABLE task_files (
                     task_id INTEGER NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
                     file_id INTEGER NOT NULL REFERENCES file_assets(id) ON DELETE CASCADE,
                     PRIMARY KEY(task_id, file_id)
                 );
                 CREATE INDEX idx_task_files_asset ON task_files(file_id);
                 CREATE TABLE file_imports (
                     source_hash BLOB NOT NULL,
                     project_key INTEGER NOT NULL,
                     file_id INTEGER NOT NULL REFERENCES file_assets(id) ON DELETE CASCADE,
                     PRIMARY KEY(source_hash, project_key)
                 );",
            ).map_err(|error| error.to_string())?;
        }
        if version < 20 {
            transaction.execute_batch(
                "CREATE TABLE IF NOT EXISTS meeting_tasks (
                    note_id INTEGER NOT NULL REFERENCES notes(id) ON DELETE CASCADE,
                    item TEXT NOT NULL,
                    task_id INTEGER NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
                    PRIMARY KEY(note_id, item)
                 );
                 CREATE INDEX IF NOT EXISTS idx_meeting_task ON meeting_tasks(task_id);
                 CREATE TABLE IF NOT EXISTS meeting_outputs (
                    source_id INTEGER NOT NULL REFERENCES notes(id) ON DELETE CASCADE,
                    kind TEXT NOT NULL,
                    digest BLOB NOT NULL,
                    note_id INTEGER NOT NULL UNIQUE REFERENCES notes(id) ON DELETE CASCADE,
                    created_at INTEGER NOT NULL,
                    PRIMARY KEY(source_id, kind, digest)
                 );"
            ).map_err(|error| error.to_string())?;
        }
        if version < 21 {
            // Lampiran linked menyimpan path asli tanpa menyalin atau memindahkan file.
            let has_external_path = {
                let mut columns = transaction
                    .prepare("PRAGMA table_info(file_assets)")
                    .map_err(|error| error.to_string())?;
                let names = columns
                    .query_map([], |row| row.get::<_, String>(1))
                    .map_err(|error| error.to_string())?
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(|error| error.to_string())?;
                names.iter().any(|name| name == "external_path")
            };
            if !has_external_path {
                transaction
                    .execute_batch("ALTER TABLE file_assets ADD COLUMN external_path TEXT NOT NULL DEFAULT '';")
                    .map_err(|error| error.to_string())?;
            }
        }
        if version < 22 {
            // Blocked dihapus dari workflow; pekerjaan lama yang terhenti tetap
            // terlihat sebagai pekerjaan aktif, bukan hilang dari board.
            transaction
                .execute_batch("UPDATE tasks SET status = 'in_progress' WHERE status = 'blocked';")
                .map_err(|error| error.to_string())?;
        }
        transaction
            .execute(
                "INSERT INTO schema_migrations(version, applied_at) VALUES (?1, ?2)",
                params![SCHEMA_VERSION, now_unix()],
            )
            .map_err(|error| error.to_string())?;
        transaction.commit().map_err(|error| error.to_string())?;
    }

    Ok(connection)
}

pub fn read_setting(connection: &Connection, key: &str) -> Result<Option<String>, String> {
    connection
        .query_row(
            "SELECT value FROM settings WHERE key = ?1",
            params![key],
            |row| row.get(0),
        )
        .optional()
        .map_err(|error| error.to_string())
}

pub fn write_setting(connection: &Connection, key: &str, value: &str) -> Result<(), String> {
    connection
        .execute(
            "INSERT INTO settings(key, value, updated_at) VALUES (?1, ?2, ?3) ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
            params![key, value, now_unix()],
        )
        .map_err(|error| error.to_string())?;
    Ok(())
}

pub fn immediate_write<T>(
    connection: &Connection,
    work: impl FnOnce(&Connection) -> Result<T, String>,
) -> Result<T, String> {
    connection
        .execute_batch("BEGIN IMMEDIATE")
        .map_err(|error| error.to_string())?;
    match work(connection) {
        Ok(value) => {
            connection
                .execute_batch("COMMIT")
                .map_err(|error| error.to_string())?;
            Ok(value)
        }
        Err(error) => {
            let _ = connection.execute_batch("ROLLBACK");
            Err(error)
        }
    }
}

pub fn transition_allowed(current: &str, next: &str) -> bool {
    match current {
        "backlog" => matches!(next, "todo" | "in_progress" | "done" | "cancelled"),
        "todo" => matches!(next, "backlog" | "in_progress" | "done" | "cancelled"),
        "in_progress" => matches!(next, "todo" | "review" | "done" | "cancelled"),
        "review" => matches!(next, "in_progress" | "todo" | "done" | "cancelled"),
        "done" => matches!(next, "backlog" | "todo" | "in_progress" | "review"),
        "cancelled" => next == "todo",
        _ => false,
    }
}

pub fn normalized_recurrence(value: &str) -> Result<String, String> {
    let recurrence = value.trim().to_lowercase();
    match recurrence.as_str() {
        "" | "daily" | "weekdays" | "weekly" | "monthly" => Ok(recurrence),
        _ => Err("Unsupported recurrence".to_string()),
    }
}

pub fn parse_dependencies(value: &str) -> Vec<i64> {
    value
        .split(',')
        .filter_map(|part| part.trim().parse::<i64>().ok())
        .collect()
}

pub fn dependency_chain_reaches(
    connection: &Connection,
    from_id: i64,
    target_id: i64,
    visited: &mut std::collections::HashSet<i64>,
) -> Result<bool, String> {
    if from_id == target_id {
        return Ok(true);
    }
    if !visited.insert(from_id) {
        return Ok(false);
    }
    let raw: Option<String> = connection
        .query_row(
            "SELECT depends_on FROM tasks WHERE id = ?1",
            params![from_id],
            |row| row.get(0),
        )
        .optional()
        .map_err(|error| error.to_string())?;
    for dependency in parse_dependencies(&raw.unwrap_or_default()) {
        if dependency_chain_reaches(connection, dependency, target_id, visited)? {
            return Ok(true);
        }
    }
    Ok(false)
}

pub fn normalize_dependency_ids(
    connection: &Connection,
    task_id: i64,
    ids: Vec<i64>,
) -> Result<String, String> {
    let mut unique = Vec::new();
    for id in ids {
        if id == task_id {
            return Err("A task cannot depend on itself".to_string());
        }
        if unique.contains(&id) {
            continue;
        }
        let exists: bool = connection
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM tasks WHERE id = ?1)",
                params![id],
                |row| row.get(0),
            )
            .map_err(|error| error.to_string())?;
        if !exists {
            return Err(format!("Dependency task {id} not found"));
        }
        if dependency_chain_reaches(
            connection,
            id,
            task_id,
            &mut std::collections::HashSet::new(),
        )? {
            return Err("Dependency would create a cycle".to_string());
        }
        unique.push(id);
    }
    Ok(unique
        .iter()
        .map(|id| id.to_string())
        .collect::<Vec<_>>()
        .join(","))
}

pub fn local_datetime(timestamp: i64) -> Option<DateTime<Local>> {
    DateTime::from_timestamp(timestamp, 0).map(|value| value.with_timezone(&Local))
}

pub fn local_from_naive(naive: chrono::NaiveDateTime) -> Option<DateTime<Local>> {
    match Local.from_local_datetime(&naive) {
        LocalResult::Single(value) => Some(value),
        LocalResult::Ambiguous(value, _) => Some(value),
        // Waktu yang tidak ada saat DST maju digeser ke jam valid berikutnya.
        LocalResult::None => match Local.from_local_datetime(&(naive + Duration::hours(1))) {
            LocalResult::Single(value) => Some(value),
            LocalResult::Ambiguous(value, _) => Some(value),
            LocalResult::None => None,
        },
    }
}

pub fn add_days_local(timestamp: i64, days: u64) -> Option<i64> {
    let local = local_datetime(timestamp)?;
    let date = local
        .date_naive()
        .checked_add_days(chrono::Days::new(days))?;
    let naive = date.and_time(local.time());
    Some(local_from_naive(naive)?.timestamp())
}

pub fn last_day_of_month(year: i32, month: u32) -> Option<u32> {
    let (next_year, next_month) = if month == 12 {
        (year + 1, 1)
    } else {
        (year, month + 1)
    };
    NaiveDate::from_ymd_opt(next_year, next_month, 1)?
        .pred_opt()
        .map(|date| date.day())
}

pub fn add_months_local(timestamp: i64, months: i64) -> Option<i64> {
    let local = local_datetime(timestamp)?;
    let date = local.date_naive();
    let month_index = i64::from(date.year()) * 12 + i64::from(date.month()) - 1 + months;
    let year = month_index.div_euclid(12) as i32;
    let month = month_index.rem_euclid(12) as u32 + 1;
    let day = date.day().min(last_day_of_month(year, month)?);
    let next_date = NaiveDate::from_ymd_opt(year, month, day)?;
    let naive = next_date.and_time(local.time());
    Some(local_from_naive(naive)?.timestamp())
}

pub fn add_recurrence(timestamp: i64, recurrence: &str) -> Option<i64> {
    match recurrence {
        "daily" => add_days_local(timestamp, 1),
        "weekly" => add_days_local(timestamp, 7),
        "weekdays" => {
            let mut next = add_days_local(timestamp, 1)?;
            while matches!(local_datetime(next)?.weekday(), Weekday::Sat | Weekday::Sun) {
                next = add_days_local(next, 1)?;
            }
            Some(next)
        }
        "monthly" => add_months_local(timestamp, 1),
        _ => None,
    }
}

pub fn next_monthly_occurrence(anchor: i64, current_due: i64) -> Option<i64> {
    // Hitung dari anchor seri, bukan dari tanggal clamp sebelumnya. Jan 31 →
    // Feb 28/29 → Mar 31, bukan Mar 28/29. Batas 100 tahun cukup sebagai
    // perlindungan loop untuk data timestamp yang tidak masuk akal.
    for months in 1..=1200 {
        let candidate = add_months_local(anchor, months)?;
        if candidate > current_due {
            return Some(candidate);
        }
    }
    None
}

pub fn spawn_recurring_task(connection: &Connection, task_id: i64) -> Result<(), String> {
    let task = get_task(connection, task_id)?;
    let anchor = task.due_date.unwrap_or_else(now_unix);
    let stored_anchor: Option<i64> = connection
        .query_row(
            "SELECT recurrence_anchor FROM tasks WHERE id = ?1",
            params![task_id],
            |row| row.get(0),
        )
        .unwrap_or(None);
    let series_anchor = stored_anchor.unwrap_or(anchor);
    let next_due = if task.recurrence == "monthly" {
        next_monthly_occurrence(series_anchor, anchor)
    } else {
        add_recurrence(anchor, &task.recurrence)
    };
    let Some(next_due) = next_due else {
        return Ok(());
    };
    let delta = next_due - anchor;
    let next_start = match (task.start_date, task.due_date) {
        (Some(start), Some(due)) => Some(start + (next_due - due)),
        (Some(start), None) => Some(start + delta),
        _ => None,
    };
    let active_existing: bool = connection
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM tasks WHERE recurring_parent_id = ?1 AND status NOT IN ('done', 'cancelled'))",
            params![task_id],
            |row| row.get(0),
        )
        .map_err(|error| error.to_string())?;
    if active_existing {
        return Ok(());
    }
    let timestamp = now_unix();
    connection
        .execute(
            "INSERT INTO tasks(title, description, status, priority, project_id, sprint_id, parent_id, recurrence, depends_on, custom_fields, recurring_parent_id, recurrence_anchor, needs_triage, created_at, updated_at, due_date, start_date, estimate, duration_minutes) VALUES (?1, ?2, 'todo', ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, 0, ?12, ?12, ?13, ?14, ?15, ?16)",
            params![
                task.title,
                task.description,
                task.priority,
                task.project_id,
                task.sprint_id,
                task.parent_id,
                task.recurrence,
                task.depends_on,
                task.custom_fields,
                task_id,
                series_anchor,
                timestamp,
                next_due,
                next_start,
                task.estimate,
                task.duration_minutes
            ],
        )
        .map_err(|error| error.to_string())?;
    Ok(())
}

pub fn purge_task_row(connection: &Connection, task_id: i64) -> Result<(), String> {
    let trashed: bool = connection
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM tasks WHERE id = ?1 AND deleted_at IS NOT NULL)",
            params![task_id],
            |row| row.get(0),
        )
        .map_err(|error| error.to_string())?;
    if !trashed {
        return Err("Only tasks in the trash can be deleted permanently".to_string());
    }
    connection
        .execute(
            "UPDATE tasks SET parent_id = NULL WHERE parent_id = ?1",
            params![task_id],
        )
        .map_err(|error| error.to_string())?;
    connection
        .execute(
            "UPDATE tasks SET recurring_parent_id = NULL WHERE recurring_parent_id = ?1",
            params![task_id],
        )
        .map_err(|error| error.to_string())?;
    connection
        .execute(
            "DELETE FROM task_comments WHERE task_id = ?1",
            params![task_id],
        )
        .map_err(|error| error.to_string())?;
    connection
        .execute(
            "DELETE FROM tasks WHERE id = ?1 AND deleted_at IS NOT NULL",
            params![task_id],
        )
        .map_err(|error| error.to_string())?;
    Ok(())
}

pub fn list_projects(connection: &Connection) -> Result<Vec<Project>, String> {
    let mut statement = connection
        .prepare("SELECT id, name, description, status, color, updated_at FROM projects ORDER BY updated_at DESC, id DESC")
        .map_err(|error| error.to_string())?;
    let rows = statement
        .query_map([], |row| {
            Ok(Project {
                id: row.get(0)?,
                name: row.get(1)?,
                description: row.get(2)?,
                status: row.get(3)?,
                color: row.get(4)?,
                updated_at: row.get(5)?,
            })
        })
        .map_err(|error| error.to_string())?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())
}

pub fn create_project(
    connection: &Connection,
    name: String,
    description: String,
    color: Option<String>,
) -> Result<Project, String> {
    let name = name.trim().to_string();
    if name.is_empty() {
        return Err("A project needs a name".to_string());
    }
    let description = description.trim().to_string();
    let updated_at = now_unix();
    // Warna bawaan bergiliran dari palet supaya tiap project beda sejak awal.
    let color = color
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| {
            const PALETTE: [&str; 5] = ["#5b9dff", "#ef6b6b", "#5fd08f", "#e5b454", "#b48cff"];
            let count: i64 = connection
                .query_row("SELECT COUNT(*) FROM projects", [], |row| row.get(0))
                .unwrap_or(0);
            PALETTE[(count as usize) % PALETTE.len()].to_string()
        });
    connection
        .execute(
            "INSERT INTO projects(name, description, status, color, created_at, updated_at) VALUES (?1, ?2, 'active', ?3, ?4, ?4)",
            params![name, description, color, updated_at],
        )
        .map_err(|error| error.to_string())?;
    Ok(Project {
        id: connection.last_insert_rowid(),
        name,
        description,
        status: "active".to_string(),
        color,
        updated_at,
    })
}

pub fn update_project(
    connection: &Connection,
    project_id: i64,
    name: String,
    description: String,
    color: Option<String>,
) -> Result<Project, String> {
    let name = name.trim().to_string();
    if name.is_empty() {
        return Err("A project needs a name".to_string());
    }
    let description = description.trim().to_string();
    let changed = connection
        .execute(
            "UPDATE projects SET name = ?1, description = ?2, color = COALESCE(?3, color), updated_at = ?4 WHERE id = ?5",
            params![name, description, color, now_unix(), project_id],
        )
        .map_err(|error| error.to_string())?;
    if changed == 0 {
        return Err("Project not found".to_string());
    }
    connection
        .query_row(
            "SELECT id, name, description, status, color, updated_at FROM projects WHERE id = ?1",
            params![project_id],
            |row| {
                Ok(Project {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    description: row.get(2)?,
                    status: row.get(3)?,
                    color: row.get(4)?,
                    updated_at: row.get(5)?,
                })
            },
        )
        .map_err(|error| error.to_string())
}

pub fn set_project_status(
    connection: &Connection,
    project_id: i64,
    status: String,
) -> Result<(), String> {
    if !matches!(status.as_str(), "planned" | "active" | "paused" | "done") {
        return Err("Unknown project status".to_string());
    }
    let changed = connection
        .execute(
            "UPDATE projects SET status = ?1, updated_at = ?2 WHERE id = ?3 AND status != 'archived'",
            params![status, now_unix(), project_id],
        )
        .map_err(|error| error.to_string())?;
    if changed == 0 {
        return Err("Project not found".to_string());
    }
    Ok(())
}

pub fn archive_project(connection: &Connection, project_id: i64) -> Result<Project, String> {
    let changed = connection
        .execute(
            "UPDATE projects SET status = 'archived', updated_at = ?1 WHERE id = ?2",
            params![now_unix(), project_id],
        )
        .map_err(|error| error.to_string())?;
    if changed == 0 {
        return Err("Project not found".to_string());
    }
    connection
        .query_row(
            "SELECT id, name, description, status, color, updated_at FROM projects WHERE id = ?1",
            params![project_id],
            |row| {
                Ok(Project {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    description: row.get(2)?,
                    status: row.get(3)?,
                    color: row.get(4)?,
                    updated_at: row.get(5)?,
                })
            },
        )
        .map_err(|error| error.to_string())
}

/// Brings an archived project back to the Projects page with everything in it.
pub fn restore_project(connection: &Connection, project_id: i64) -> Result<(), String> {
    let changed = connection
        .execute(
            "UPDATE projects SET status = 'active', updated_at = ?1 WHERE id = ?2 AND status = 'archived'",
            params![now_unix(), project_id],
        )
        .map_err(|error| error.to_string())?;
    if changed == 0 {
        return Err("Project not found".to_string());
    }
    Ok(())
}

/// Archived projects that still got open tasks after they were archived, with how many. Nobody
/// puts work there on purpose, because no page offers an archived project.
pub fn stranded_projects(connection: &Connection) -> Result<Vec<(i64, i64)>, String> {
    let mut statement = connection
        .prepare(
            "SELECT p.id, COUNT(*) FROM projects p JOIN tasks t ON t.project_id = p.id
             WHERE p.status = 'archived' AND t.deleted_at IS NULL AND t.parent_id IS NULL
               AND t.status NOT IN ('done', 'cancelled') AND t.created_at >= p.updated_at
             GROUP BY p.id ORDER BY p.updated_at DESC",
        )
        .map_err(|error| error.to_string())?;
    let rows = statement
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
        .map_err(|error| error.to_string())?;
    rows.collect::<Result<Vec<_>, _>>().map_err(|error| error.to_string())
}

pub fn list_tasks(connection: &Connection) -> Result<Vec<Task>, String> {
    let mut statement = connection
        .prepare(&format!(
            "{} ORDER BY updated_at DESC, id DESC",
            task_select("deleted_at IS NULL")
        ))
        .map_err(|error| error.to_string())?;
    let rows = statement
        .query_map([], map_task_row)
        .map_err(|error| error.to_string())?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())
}

pub fn list_trashed_tasks(connection: &Connection) -> Result<Vec<Task>, String> {
    let mut statement = connection
        .prepare(&format!(
            "{} ORDER BY deleted_at DESC, id DESC",
            task_select("deleted_at IS NOT NULL")
        ))
        .map_err(|error| error.to_string())?;
    let rows = statement
        .query_map([], map_task_row)
        .map_err(|error| error.to_string())?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())
}

pub fn create_task(
    connection: &mut Connection,
    title: String,
    description: String,
    priority: String,
    project_id: Option<i64>,
    sprint_id: Option<i64>,
) -> Result<Task, String> {
    let title = title.trim().to_string();
    if title.is_empty() {
        return Err("A task needs a title".to_string());
    }
    let priority = match priority.trim() {
        "low" | "medium" | "high" | "urgent" => priority.trim().to_string(),
        _ => "medium".to_string(),
    };
    let description = description.trim().to_string();
    let updated_at = now_unix();
    let id = {
        let transaction = connection
            .transaction()
            .map_err(|error| error.to_string())?;
        transaction
            .execute(
                "INSERT INTO tasks(title, description, status, priority, project_id, sprint_id, needs_triage, created_at, updated_at) VALUES (?1, ?2, 'backlog', ?3, ?4, ?5, 1, ?6, ?6)",
                params![title, description, priority, project_id, sprint_id, updated_at],
            )
            .map_err(|error| error.to_string())?;
        let id = transaction.last_insert_rowid();
        add_task_activity(&transaction, id, "Task created")?;
        transaction.commit().map_err(|error| error.to_string())?;
        id
    };
    get_task(&connection, id)
}

pub fn create_capture_task(
    connection: &mut Connection,
    title: String,
    priority: String,
    due_date: Option<i64>,
    recurrence: String,
) -> Result<Task, String> {
    create_capture_task_in_project(connection, title, priority, due_date, recurrence, None)
}

pub fn create_capture_task_in_project(
    connection: &mut Connection,
    title: String,
    priority: String,
    due_date: Option<i64>,
    recurrence: String,
    project_id: Option<i64>,
) -> Result<Task, String> {
    let title = title.trim().to_string();
    if title.is_empty() {
        return Err("A task needs a title".to_string());
    }
    let priority = match priority.trim() {
        "low" | "medium" | "high" | "urgent" => priority.trim().to_string(),
        _ => "medium".to_string(),
    };
    let recurrence = normalized_recurrence(&recurrence)?;
    let updated_at = now_unix();
    let id = {
        let transaction = connection
            .transaction()
            .map_err(|error| error.to_string())?;
        transaction
            .execute(
                "INSERT INTO tasks(title, description, status, priority, recurrence, recurrence_anchor, needs_triage, created_at, updated_at, due_date, project_id) VALUES (?1, '', 'backlog', ?2, ?3, CASE WHEN ?3 = '' THEN NULL ELSE COALESCE(?4, ?5) END, 1, ?5, ?5, ?4, ?6)",
                params![title, priority, recurrence, due_date, updated_at, project_id],
            )
            .map_err(|error| error.to_string())?;
        let id = transaction.last_insert_rowid();
        add_task_activity(&transaction, id, "Task created")?;
        transaction.commit().map_err(|error| error.to_string())?;
        id
    };
    get_task(&connection, id)
}

pub fn update_task(
    connection: &Connection,
    task_id: i64,
    title: String,
    description: String,
    priority: String,
    owner: String,
    estimate: String,
    requirement: String,
    project_id: Option<i64>,
    sprint_id: Option<i64>,
    due_date: Option<i64>,
    start_date: Option<i64>,
    recurrence_anchor: Option<i64>,
) -> Result<Task, String> {
    let title = title.trim().to_string();
    if title.is_empty() {
        return Err("A task needs a title".to_string());
    }
    let priority = match priority.trim() {
        "low" | "medium" | "high" | "urgent" => priority.trim().to_string(),
        _ => "medium".to_string(),
    };
    // Tenggat digeser ke sebelum tanggal mulai (mis. seret di Calendar):
    // tanggal mulai ikut mundur supaya rentangnya tidak terbalik.
    let start_date = match (start_date, due_date) {
        (Some(start), Some(due)) => Some(start.min(due)),
        _ => start_date,
    };
    let previous = get_task(&connection, task_id)?;
    let due_date_changed = previous.due_date != due_date;
    let changed = connection
        .execute(
            "UPDATE tasks SET title = ?1, description = ?2, priority = ?3, owner = ?4, estimate = ?5, requirement = ?6, project_id = ?7, sprint_id = ?8, due_date = ?9, updated_at = ?10, start_date = ?12, recurrence_anchor = CASE WHEN recurrence != '' THEN COALESCE(?14, CASE WHEN ?13 THEN ?9 ELSE recurrence_anchor END) ELSE recurrence_anchor END WHERE id = ?11",
            params![
                title,
                // Field teks bebas tidak di-trim: autosave menyimpan di tengah
                // komposisi ketikan — trim membuat kata berikutnya menyatu.
                description,
                priority,
                owner,
                estimate,
                requirement,
                project_id,
                sprint_id,
                due_date,
                now_unix(),
                task_id,
                start_date,
                due_date_changed,
                recurrence_anchor
            ],
        )
        .map_err(|error| error.to_string())?;
    if changed == 0 {
        return Err("Task not found".to_string());
    }
    get_task(&connection, task_id)
}

pub fn create_subtask(
    connection: &Connection,
    parent_id: i64,
    title: String,
) -> Result<Task, String> {
    let title = title.trim().to_string();
    if title.is_empty() {
        return Err("A subtask needs a title".to_string());
    }
    let parent = get_task(&connection, parent_id)?;
    if parent.parent_id.is_some() {
        return Err("Subtasks can only be one level deep".to_string());
    }
    let timestamp = now_unix();
    connection
        .execute(
            "INSERT INTO tasks(title, description, status, priority, project_id, sprint_id, parent_id, needs_triage, created_at, updated_at) VALUES (?1, '', 'backlog', ?2, ?3, ?4, ?5, 0, ?6, ?6)",
            params![title, parent.priority, parent.project_id, parent.sprint_id, parent_id, timestamp],
        )
        .map_err(|error| error.to_string())?;
    let id = connection.last_insert_rowid();
    add_task_activity(&connection, parent_id, format!("Subtask added: {title}"))?;
    get_task(&connection, id)
}

pub fn list_task_comments(
    connection: &Connection,
    task_id: i64,
) -> Result<Vec<TaskComment>, String> {
    get_task(&connection, task_id)?;
    let mut statement = connection
        .prepare(
            "SELECT id, task_id, body, kind, created_at FROM task_comments WHERE task_id = ?1 ORDER BY created_at, id",
        )
        .map_err(|error| error.to_string())?;
    let rows = statement
        .query_map(params![task_id], map_task_comment_row)
        .map_err(|error| error.to_string())?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())
}

pub fn add_task_comment(
    connection: &Connection,
    task_id: i64,
    body: String,
) -> Result<TaskComment, String> {
    add_task_comment_with_images(connection, task_id, &body, &[])
}

/// A local image reference shared by task comments and notes.
pub fn image_line(name: &str, id: i64) -> String {
    let name = name.replace(['[', ']', '\n', '\r'], " ");
    format!("![{name}](vestra-file:{id})")
}

pub fn add_task_comment_with_images(
    connection: &Connection,
    task_id: i64,
    text: &str,
    images: &[FileAsset],
) -> Result<TaskComment, String> {
    let mut body = text.trim().to_owned();
    if body.is_empty() && images.is_empty() {
        return Err("A comment needs text".to_string());
    }
    if body.chars().count() > 4000 {
        return Err("A comment is limited to 4000 characters".to_string());
    }
    for file in images {
        if !body.is_empty() {
            body.push('\n');
        }
        body.push_str(&image_line(&file.name, file.id));
    }
    get_task(&connection, task_id)?;
    let timestamp = now_unix();
    connection
        .execute(
            "INSERT INTO task_comments(task_id, body, kind, created_at) VALUES (?1, ?2, 'comment', ?3)",
            params![task_id, body, timestamp],
        )
        .map_err(|error| error.to_string())?;
    let id = connection.last_insert_rowid();
    connection
        .query_row(
            "SELECT id, task_id, body, kind, created_at FROM task_comments WHERE id = ?1",
            params![id],
            map_task_comment_row,
        )
        .map_err(|error| error.to_string())
}

pub fn set_task_recurrence(
    connection: &Connection,
    task_id: i64,
    recurrence: String,
) -> Result<Task, String> {
    let recurrence = normalized_recurrence(&recurrence)?;
    let changed = connection
        .execute(
            "UPDATE tasks SET recurrence = ?1, recurrence_anchor = CASE WHEN ?1 = '' THEN NULL ELSE COALESCE(recurrence_anchor, due_date, ?4) END, updated_at = ?2 WHERE id = ?3",
            params![recurrence, now_unix(), task_id, now_unix()],
        )
        .map_err(|error| error.to_string())?;
    if changed == 0 {
        return Err("Task not found".to_string());
    }
    get_task(&connection, task_id)
}

pub fn set_task_dependencies(
    connection: &Connection,
    task_id: i64,
    depends_on: Vec<i64>,
) -> Result<Task, String> {
    get_task(&connection, task_id)?;
    let depends_on = normalize_dependency_ids(&connection, task_id, depends_on)?;
    connection
        .execute(
            "UPDATE tasks SET depends_on = ?1, updated_at = ?2 WHERE id = ?3",
            params![depends_on, now_unix(), task_id],
        )
        .map_err(|error| error.to_string())?;
    get_task(&connection, task_id)
}

pub fn set_task_custom_fields(
    connection: &Connection,
    task_id: i64,
    custom_fields: String,
) -> Result<Task, String> {
    let value: serde_json::Value = serde_json::from_str(&custom_fields)
        .map_err(|_| "Custom fields must be valid JSON".to_string())?;
    if !value.is_object() {
        return Err("Custom fields must be a JSON object".to_string());
    }
    let changed = connection
        .execute(
            "UPDATE tasks SET custom_fields = ?1, updated_at = ?2 WHERE id = ?3",
            params![custom_fields, now_unix(), task_id],
        )
        .map_err(|error| error.to_string())?;
    if changed == 0 {
        return Err("Task not found".to_string());
    }
    get_task(&connection, task_id)
}

pub fn restore_task_state(
    connection: &mut Connection,
    task_id: i64,
    status: String,
    completed_at: Option<i64>,
) -> Result<Task, String> {
    if !matches!(
        status.as_str(),
        "backlog" | "todo" | "in_progress" | "review" | "done" | "cancelled"
    ) {
        return Err("Unsupported task status".to_string());
    }
    {
        let transaction = connection
            .transaction()
            .map_err(|error| error.to_string())?;
        let previous = get_task(&transaction, task_id)?;
        if previous.status == "done" && status != "done" && !previous.recurrence.is_empty() {
            // Undo atas completion recurring juga menarik occurrence berikutnya yang
            // masih untouched. Clone yang sudah diedit user tidak disentuh.
            if let Some(done_at) = previous.completed_at {
                transaction
                    .execute(
                        "UPDATE tasks SET status = 'cancelled', updated_at = ?1 WHERE recurring_parent_id = ?2 AND status IN ('backlog', 'todo') AND created_at >= ?3 AND updated_at = created_at",
                        params![now_unix(), task_id, done_at.saturating_sub(2)],
                    )
                    .map_err(|error| error.to_string())?;
            }
        }
        let changed = transaction
            .execute(
                "UPDATE tasks SET status = ?1, completed_at = ?2, updated_at = ?3 WHERE id = ?4",
                params![status, completed_at, now_unix(), task_id],
            )
            .map_err(|error| error.to_string())?;
        if changed == 0 {
            return Err("Task not found".to_string());
        }
        transaction.commit().map_err(|error| error.to_string())?;
    }
    get_task(&connection, task_id)
}

pub fn set_task_status(
    connection: &mut Connection,
    task_id: i64,
    next_status: String,
) -> Result<Task, String> {
    let transaction = connection
        .transaction()
        .map_err(|error| error.to_string())?;
    let task = set_status_in(&transaction, task_id, next_status)?;
    transaction.commit().map_err(|error| error.to_string())?;
    Ok(task)
}

pub fn set_status_in(
    transaction: &rusqlite::Transaction<'_>,
    task_id: i64,
    next_status: String,
) -> Result<Task, String> {
    let next_status = next_status.trim().to_string();
    let current_status: String = transaction
        .query_row(
            "SELECT status FROM tasks WHERE id = ?1",
            params![task_id],
            |row| row.get(0),
        )
        .map_err(|error| error.to_string())?;
    if current_status != next_status && !transition_allowed(&current_status, &next_status) {
        return Err(format!(
            "Invalid task transition: {current_status} -> {next_status}"
        ));
    }
    if !matches!(
        next_status.as_str(),
        "backlog" | "todo" | "in_progress" | "review" | "done" | "cancelled"
    ) {
        return Err("Unsupported task status".to_string());
    }
    // Status yang sama bukan transisi: tanpa penjaga ini completed_at
    // task yang sudah done tertimpa seolah-olah selesai hari ini.
    if current_status == next_status {
        let task = transaction
            .query_row(&task_select("id = ?1"), params![task_id], map_task_row)
            .map_err(|error| error.to_string())?;
        return Ok(task);
    }
    let updated_at = now_unix();
    let completed_at = if next_status == "done" {
        Some(updated_at)
    } else {
        None
    };
    transaction
            .execute(
                "UPDATE tasks SET status = ?1, updated_at = ?2, completed_at = ?3, needs_triage = 0 WHERE id = ?4",
                params![next_status, updated_at, completed_at, task_id],
            )
            .map_err(|error| error.to_string())?;
    add_task_activity(
        transaction,
        task_id,
        format!("Status changed from {current_status} to {next_status}"),
    )?;
    if next_status == "done" {
        spawn_recurring_task(transaction, task_id)?;
    }
    get_task(transaction, task_id)
}

pub fn set_task_sprint(
    connection: &Connection,
    task_id: i64,
    sprint_id: Option<i64>,
) -> Result<Task, String> {
    if let Some(sprint_id) = sprint_id {
        let exists: bool = connection
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM sprints WHERE id = ?1)",
                params![sprint_id],
                |row| row.get(0),
            )
            .map_err(|error| error.to_string())?;
        if !exists {
            return Err("Sprint not found".to_string());
        }
    }
    let changed = connection
        .execute(
            "UPDATE tasks SET sprint_id = ?1, needs_triage = 0, updated_at = ?2 WHERE id = ?3",
            params![sprint_id, now_unix(), task_id],
        )
        .map_err(|error| error.to_string())?;
    if changed == 0 {
        return Err("Task not found".to_string());
    }
    connection
        .query_row(&task_select("id = ?1"), params![task_id], map_task_row)
        .map_err(|error| error.to_string())
}

pub fn triage_task(
    connection: &Connection,
    task_id: i64,
    project_id: Option<i64>,
    sprint_id: Option<i64>,
    owner: Option<String>,
    due_date: Option<i64>,
) -> Result<Task, String> {
    connection
        .execute(
            "UPDATE tasks SET project_id = ?1, sprint_id = ?2, needs_triage = 0, owner = COALESCE(?3, owner), due_date = COALESCE(?4, due_date), updated_at = ?5 WHERE id = ?6",
            params![project_id, sprint_id, owner, due_date, now_unix(), task_id],
        )
        .map_err(|error| error.to_string())?;
    get_task(&connection, task_id)
}

pub fn archive_task(connection: &Connection, task_id: i64) -> Result<Task, String> {
    connection
        .execute(
            "UPDATE tasks SET needs_triage = 0, status = 'cancelled', updated_at = ?1 WHERE id = ?2",
            params![now_unix(), task_id],
        )
        .map_err(|error| error.to_string())?;
    connection
        .query_row(&task_select("id = ?1"), params![task_id], map_task_row)
        .map_err(|error| error.to_string())
}

pub fn dismiss_task(connection: &Connection, task_id: i64) -> Result<Task, String> {
    connection
        .execute(
            "UPDATE tasks SET needs_triage = 0, dismissed_at = ?1, updated_at = ?1 WHERE id = ?2",
            params![now_unix(), task_id],
        )
        .map_err(|error| error.to_string())?;
    connection
        .query_row(&task_select("id = ?1"), params![task_id], map_task_row)
        .map_err(|error| error.to_string())
}

pub fn restore_task(connection: &Connection, task_id: i64) -> Result<Task, String> {
    connection
        .execute(
            "UPDATE tasks SET status = CASE WHEN status = 'cancelled' THEN 'todo' ELSE status END, needs_triage = 1, dismissed_at = NULL, deleted_at = NULL, updated_at = ?1 WHERE id = ?2",
            params![now_unix(), task_id],
        )
        .map_err(|error| error.to_string())?;
    connection
        .query_row(&task_select("id = ?1"), params![task_id], map_task_row)
        .map_err(|error| error.to_string())
}

pub fn delete_task(connection: &Connection, task_id: i64) -> Result<(), String> {
    let changed = connection
        .execute(
            "UPDATE tasks SET deleted_at = ?1, updated_at = ?1 WHERE id = ?2 AND deleted_at IS NULL",
            params![now_unix(), task_id],
        )
        .map_err(|error| error.to_string())?;
    if changed == 0 {
        return Err("Task not found".to_string());
    }
    Ok(())
}

pub fn purge_task(connection: &Connection, task_id: i64) -> Result<(), String> {
    immediate_write(&connection, |connection| {
        purge_task_row(connection, task_id)
    })
}

pub fn list_sprints(connection: &Connection) -> Result<Vec<Sprint>, String> {
    let mut statement = connection
        .prepare("SELECT id, project_id, name, goal, status, updated_at, starts_at, ends_at FROM sprints ORDER BY updated_at DESC, id DESC")
        .map_err(|error| error.to_string())?;
    let rows = statement
        .query_map([], |row| {
            Ok(Sprint {
                id: row.get(0)?,
                project_id: row.get(1)?,
                name: row.get(2)?,
                goal: row.get(3)?,
                status: row.get(4)?,
                updated_at: row.get(5)?,
                starts_at: row.get(6)?,
                ends_at: row.get(7)?,
            })
        })
        .map_err(|error| error.to_string())?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())
}

pub fn set_sprint_dates(
    connection: &Connection,
    sprint_id: i64,
    starts_at: Option<i64>,
    ends_at: Option<i64>,
) -> Result<Sprint, String> {
    if let (Some(start), Some(end)) = (starts_at, ends_at) {
        if end < start {
            return Err("Sprint end must not be before its start".to_string());
        }
    }
    let changed = connection
        .execute(
            "UPDATE sprints SET starts_at = ?1, ends_at = ?2, updated_at = ?3 WHERE id = ?4",
            params![starts_at, ends_at, now_unix(), sprint_id],
        )
        .map_err(|error| error.to_string())?;
    if changed == 0 {
        return Err("Sprint not found".to_string());
    }
    connection
        .query_row(
            "SELECT id, project_id, name, goal, status, updated_at, starts_at, ends_at FROM sprints WHERE id = ?1",
            params![sprint_id],
            |row| {
                Ok(Sprint {
                    id: row.get(0)?,
                    project_id: row.get(1)?,
                    name: row.get(2)?,
                    goal: row.get(3)?,
                    status: row.get(4)?,
                    updated_at: row.get(5)?,
                    starts_at: row.get(6)?,
                    ends_at: row.get(7)?,
                })
            },
        )
        .map_err(|error| error.to_string())
}

pub fn list_focus_sessions(connection: &Connection) -> Result<Vec<FocusSession>, String> {
    let mut statement = connection
        .prepare("SELECT id, task_id, started_at, seconds FROM focus_sessions ORDER BY started_at DESC, id DESC LIMIT 2000")
        .map_err(|error| error.to_string())?;
    let rows = statement
        .query_map([], |row| {
            Ok(FocusSession {
                id: row.get(0)?,
                task_id: row.get(1)?,
                started_at: row.get(2)?,
                seconds: row.get(3)?,
            })
        })
        .map_err(|error| error.to_string())?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())
}

pub fn add_focus_session(
    connection: &Connection,
    task_id: Option<i64>,
    started_at: i64,
    seconds: i64,
) -> Result<FocusSession, String> {
    if seconds <= 0 || seconds > 24 * 3600 {
        return Err("Focus session length is out of range".to_string());
    }
    let task_id = match task_id {
        Some(id) => connection
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM tasks WHERE id = ?1)",
                params![id],
                |row| row.get::<_, bool>(0),
            )
            .map_err(|error| error.to_string())?
            .then_some(id),
        None => None,
    };
    // Jendela utama dan notch sama-sama menjalankan timer; sesi yang sama
    // (started_at identik) hanya dicatat sekali.
    let existing = connection
        .query_row(
            "SELECT id, task_id, started_at, seconds FROM focus_sessions WHERE started_at = ?1",
            params![started_at],
            |row| {
                Ok(FocusSession {
                    id: row.get(0)?,
                    task_id: row.get(1)?,
                    started_at: row.get(2)?,
                    seconds: row.get(3)?,
                })
            },
        )
        .optional()
        .map_err(|error| error.to_string())?;
    if let Some(session) = existing {
        return Ok(session);
    }
    connection
        .execute(
            "INSERT INTO focus_sessions(task_id, started_at, seconds) VALUES (?1, ?2, ?3)",
            params![task_id, started_at, seconds],
        )
        .map_err(|error| error.to_string())?;
    Ok(FocusSession {
        id: connection.last_insert_rowid(),
        task_id,
        started_at,
        seconds,
    })
}

pub fn create_sprint(
    connection: &Connection,
    name: String,
    goal: String,
    project_id: Option<i64>,
) -> Result<Sprint, String> {
    let name = name.trim().to_string();
    if name.is_empty() {
        return Err("A sprint needs a name".to_string());
    }
    let goal = goal.trim().to_string();
    let updated_at = now_unix();
    connection
        .execute(
            "INSERT INTO sprints(project_id, name, goal, status, created_at, updated_at) VALUES (?1, ?2, ?3, 'planned', ?4, ?4)",
            params![project_id, name, goal, updated_at],
        )
        .map_err(|error| error.to_string())?;
    Ok(Sprint {
        id: connection.last_insert_rowid(),
        project_id,
        name,
        goal,
        status: "planned".to_string(),
        updated_at,
        starts_at: None,
        ends_at: None,
    })
}
