use chrono::{DateTime, Datelike, Duration, Local, LocalResult, NaiveDate, TimeZone, Weekday};
use rusqlite::backup::Backup;
use rusqlite::{params, Connection, OpenFlags, OptionalExtension};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::fs;
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, TrayIconBuilder, TrayIconEvent};
use tauri::PhysicalPosition;
use tauri::{AppHandle, Emitter, Manager, Runtime};

mod ai;
mod ai_acp;
mod ai_usage;
mod autostart;
mod docx;
mod github_skills;
mod integrations;
mod system;
mod updater;

#[cfg(test)]
mod backend_tests;

pub const SCHEMA_VERSION: i64 = 17;

#[derive(Debug, Serialize)]
pub struct WorkspaceStatus {
    pub root: String,
    pub custom_root: bool,
    pub database: String,
    pub folders: Vec<String>,
    pub schema_version: i64,
    pub has_provider: bool,
}

#[derive(Debug, Serialize)]
pub struct Note {
    pub id: i64,
    pub title: String,
    pub folder: String,
    pub tags: String,
    pub body: String,
    pub updated_at: i64,
    pub parent_id: Option<i64>,
    pub favorite: bool,
    pub deleted_at: Option<i64>,
    pub project_id: Option<i64>,
}

#[derive(Debug, Serialize)]
pub struct NoteVersion {
    pub id: i64,
    pub note_id: i64,
    pub title: String,
    pub created_at: i64,
    pub size_bytes: i64,
    pub preview: String,
}

pub const NOTE_COLS: &str =
    "id, title, folder, tags, body, updated_at, parent_id, favorite, deleted_at, project_id";

fn map_note_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Note> {
    Ok(Note {
        id: row.get(0)?,
        title: row.get(1)?,
        folder: row.get(2)?,
        tags: row.get(3)?,
        body: row.get(4)?,
        updated_at: row.get(5)?,
        parent_id: row.get(6)?,
        favorite: row.get::<_, i64>(7)? != 0,
        deleted_at: row.get(8)?,
        project_id: row.get(9)?,
    })
}

fn get_note(connection: &rusqlite::Connection, note_id: i64) -> Result<Note, String> {
    connection
        .query_row(
            &format!("SELECT {NOTE_COLS} FROM notes WHERE id = ?1"),
            params![note_id],
            map_note_row,
        )
        .map_err(|error| error.to_string())
}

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

#[derive(Debug, Serialize)]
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

pub const TASK_COLS: &str = "id, title, description, status, priority, project_id, sprint_id, needs_triage, updated_at, due_date, owner, estimate, requirement, completed_at, start_date, parent_id, recurrence, depends_on, custom_fields, recurring_parent_id, recurrence_anchor, deleted_at";

fn map_task_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Task> {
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
    })
}

fn task_select(where_clause: &str) -> String {
    if where_clause.is_empty() {
        format!("SELECT {TASK_COLS} FROM tasks")
    } else {
        format!("SELECT {TASK_COLS} FROM tasks WHERE {where_clause}")
    }
}

fn get_task(connection: &rusqlite::Connection, task_id: i64) -> Result<Task, String> {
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

fn map_task_comment_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<TaskComment> {
    Ok(TaskComment {
        id: row.get(0)?,
        task_id: row.get(1)?,
        body: row.get(2)?,
        kind: row.get(3)?,
        created_at: row.get(4)?,
    })
}

fn add_task_activity(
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
pub struct CanvasItem {
    pub id: i64,
    pub kind: String,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub text: String,
    pub color: String,
    pub from_id: Option<i64>,
    pub to_id: Option<i64>,
    pub updated_at: i64,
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

#[derive(Debug, Serialize)]
pub struct FileAsset {
    pub id: i64,
    pub name: String,
    pub relative_path: String,
    pub mime_type: String,
    pub size_bytes: i64,
    pub folder: String,
    pub preview_status: String,
    pub index_status: String,
    pub availability: String,
    pub updated_at: i64,
    /// Path lengkap di disk, untuk ditampilkan ke pengguna.
    pub location: String,
    pub project_id: Option<i64>,
    pub sprint_id: Option<i64>,
}

#[derive(Debug, Serialize)]
pub struct FilePreview {
    pub id: i64,
    pub name: String,
    pub relative_path: String,
    pub mime_type: String,
    pub text: Option<String>,
    pub truncated: bool,
    pub message: String,
    /// Gambar kecil dikirim sebagai data URL supaya bisa dipratinjau.
    pub data_url: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct ProviderSettings {
    pub kind: String,
    pub name: String,
    pub model: String,
    pub url: String,
}

#[derive(Debug, Serialize)]
pub struct BackupSafetyStatus {
    pub enabled: bool,
    pub last_backup_at: Option<i64>,
    pub retention_days: i64,
    pub snapshot_count: i64,
    pub total_bytes: i64,
    pub integrity: String,
}

#[derive(Debug, Serialize)]
pub struct WorkspaceSnapshot {
    pub path: String,
    pub name: String,
    pub source: String,
    pub created_at: i64,
    pub size_bytes: i64,
    pub note_count: i64,
    pub task_count: i64,
    pub copied_attachments: i64,
    pub missing_attachments: i64,
    pub error_attachments: i64,
    pub integrity: String,
}

#[derive(Debug, Serialize)]
pub struct SearchHit {
    pub entity_type: String,
    pub id: i64,
    pub title: String,
    pub snippet: String,
}

fn workspace_root<R: Runtime>(app: &AppHandle<R>) -> Result<PathBuf, String> {
    // `VESTRA_WORKSPACE_ROOT` memindahkan workspace ke folder pilihan sendiri.
    // Dipakai juga oleh integration test supaya tiap test punya workspace sendiri.
    if let Ok(custom) = std::env::var("VESTRA_WORKSPACE_ROOT") {
        if !custom.trim().is_empty() {
            return Ok(PathBuf::from(custom));
        }
    }

    // Lokasi pilihan pengguna (Settings → Workspace). Kalau foldernya tidak
    // terjangkau, mis. drive dicabut, pakai lokasi bawaan dan biarkan
    // penunjuknya, supaya workspace itu terpakai lagi saat drive kembali.
    if let Some(custom) = read_workspace_pointer(app) {
        if database_path(&custom).is_file() {
            return Ok(custom);
        }
    }
    default_workspace_root(app)
}

fn default_workspace_root<R: Runtime>(app: &AppHandle<R>) -> Result<PathBuf, String> {
    let app_data = app
        .path()
        .app_data_dir()
        .map_err(|error| error.to_string())?;
    Ok(app_data.join("workspace"))
}

fn workspace_pointer_path<R: Runtime>(app: &AppHandle<R>) -> Result<PathBuf, String> {
    let app_data = app
        .path()
        .app_data_dir()
        .map_err(|error| error.to_string())?;
    Ok(app_data.join("workspace-location.txt"))
}

fn read_workspace_pointer<R: Runtime>(app: &AppHandle<R>) -> Option<PathBuf> {
    let text = fs::read_to_string(workspace_pointer_path(app).ok()?).ok()?;
    let text = text.trim();
    (!text.is_empty()).then(|| PathBuf::from(text))
}

fn copy_dir_missing(source: &Path, target: &Path) -> Result<(), String> {
    if !source.is_dir() {
        return Ok(());
    }
    fs::create_dir_all(target).map_err(|error| error.to_string())?;
    for entry in fs::read_dir(source).map_err(|error| error.to_string())? {
        let entry = entry.map_err(|error| error.to_string())?;
        let destination = target.join(entry.file_name());
        let kind = entry.file_type().map_err(|error| error.to_string())?;
        if kind.is_dir() {
            copy_dir_missing(&entry.path(), &destination)?;
        } else if kind.is_file() && !destination.exists() {
            fs::copy(entry.path(), &destination).map_err(|error| error.to_string())?;
        }
    }
    Ok(())
}

fn count_notes(connection: &Connection) -> Result<i64, String> {
    connection
        .query_row("SELECT COUNT(*) FROM notes", [], |row| row.get(0))
        .map_err(|error| error.to_string())
}

/// Menyalin workspace ke folder tujuan tanpa menyentuh folder asal.
/// Folder tujuan yang sudah berisi workspace dipakai apa adanya (`adopted`).
/// Mengembalikan root baru; folder asal tetap utuh sebagai cadangan.
pub(crate) fn relocate_workspace(
    source_root: &Path,
    target: &Path,
) -> Result<(PathBuf, bool), String> {
    if !target.is_absolute() {
        return Err("Choose a full folder path".to_string());
    }
    let is_empty = |path: &Path| {
        !path.exists()
            || fs::read_dir(path)
                .map(|mut entries| entries.next().is_none())
                .unwrap_or(false)
    };
    let has_workspace = |path: &Path| database_path(path).is_file();
    // Folder berisi file lain: workspace masuk ke subfolder "Vestra".
    let destination = if has_workspace(target) || is_empty(target) {
        target.to_path_buf()
    } else {
        target.join("Vestra")
    };
    let source_real = fs::canonicalize(source_root).map_err(|error| error.to_string())?;
    // Diperiksa sebelum membuat folder, supaya penolakan tidak meninggalkan
    // folder kosong di dalam workspace.
    let mut existing = destination.as_path();
    while !existing.exists() {
        existing = existing
            .parent()
            .ok_or_else(|| "Choose a full folder path".to_string())?;
    }
    let existing_real = fs::canonicalize(existing).map_err(|error| error.to_string())?;
    if existing_real == source_real && existing == destination.as_path() {
        return Err("The workspace is already in this folder".to_string());
    }
    if existing_real.starts_with(&source_real) {
        return Err("Choose a folder outside the current workspace".to_string());
    }
    let destination_existed = destination.exists();
    fs::create_dir_all(&destination).map_err(|error| error.to_string())?;
    if has_workspace(&destination) {
        return Ok((destination, true));
    }
    if !is_empty(&destination) {
        return Err("The folder already has files in it. Choose an empty folder".to_string());
    }

    let source = open_database(&database_path(source_root))?;
    ensure_layout(&destination)?;
    let target_db = database_path(&destination);
    let copied = (|| -> Result<(), String> {
        {
            let mut target_connection =
                Connection::open(&target_db).map_err(|error| error.to_string())?;
            let backup =
                Backup::new(&source, &mut target_connection).map_err(|error| error.to_string())?;
            backup
                .run_to_completion(100, std::time::Duration::from_millis(10), None)
                .map_err(|error| error.to_string())?;
        }
        for folder in ["Notes", "Projects", "Files", "Exports"] {
            copy_dir_missing(&source_root.join(folder), &destination.join(folder))?;
        }
        for name in [
            "assistant-history.json",
            "assistant-history.json.bak",
            "assistant-history.json.tmp",
        ] {
            let source_file = source_root.join(".vestra").join(name);
            if source_file.is_file() {
                fs::copy(&source_file, destination.join(".vestra").join(name))
                    .map_err(|error| error.to_string())?;
            }
        }
        // Pindah hanya dianggap berhasil kalau salinannya sehat dan lengkap.
        let check = open_database(&target_db)?;
        let integrity: String = check
            .query_row("PRAGMA integrity_check", [], |row| row.get(0))
            .map_err(|error| error.to_string())?;
        if integrity != "ok" {
            return Err(format!("The copied database failed its check: {integrity}"));
        }
        if count_notes(&check)? != count_notes(&source)? {
            return Err("The copy does not have every note".to_string());
        }
        Ok(())
    })();
    if let Err(error) = copied {
        if destination_existed {
            // Folder target sudah menjadi milik user sebelum operasi dimulai.
            // Bersihkan hanya hasil copy parsial; jangan hapus foldernya.
            if let Ok(entries) = fs::read_dir(&destination) {
                for entry in entries.flatten() {
                    let path = entry.path();
                    if path.is_dir() {
                        let _ = fs::remove_dir_all(path);
                    } else {
                        let _ = fs::remove_file(path);
                    }
                }
            }
        } else {
            let _ = fs::remove_dir_all(&destination);
        }
        return Err(error);
    }
    Ok((destination, false))
}

#[derive(Debug, Serialize)]
pub struct WorkspaceMove {
    pub root: String,
    pub adopted: bool,
    pub previous: String,
}

#[tauri::command]
fn move_workspace<R: Runtime>(app: AppHandle<R>, target: String) -> Result<WorkspaceMove, String> {
    if std::env::var("VESTRA_WORKSPACE_ROOT").is_ok_and(|value| !value.trim().is_empty()) {
        return Err("The workspace location is fixed by VESTRA_WORKSPACE_ROOT".to_string());
    }
    let current = workspace_root(&app)?;
    ensure_layout(&current)?;
    let pointer = workspace_pointer_path(&app)?;
    let default_root = default_workspace_root(&app)?;
    let target = target.trim();
    // Target kosong: kembali ke lokasi bawaan.
    let (root, adopted) = if target.is_empty() {
        if current == default_root {
            return Err("The workspace is already in the default folder".to_string());
        }
        relocate_workspace(&current, &default_root)?
    } else {
        relocate_workspace(&current, Path::new(target))?
    };
    if root == default_root {
        if pointer.exists() {
            fs::remove_file(&pointer).map_err(|error| error.to_string())?;
        }
    } else {
        if let Some(parent) = pointer.parent() {
            fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
        fs::write(&pointer, root.display().to_string()).map_err(|error| error.to_string())?;
    }
    Ok(WorkspaceMove {
        root: root.display().to_string(),
        adopted,
        previous: current.display().to_string(),
    })
}

fn database_path(root: &Path) -> PathBuf {
    root.join(".vestra").join("workspace.db")
}

fn ensure_layout(root: &Path) -> Result<(), String> {
    for folder in ["Notes", "Projects", "Files", "Exports", ".vestra"] {
        fs::create_dir_all(root.join(folder)).map_err(|error| error.to_string())?;
    }
    Ok(())
}

fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs() as i64)
        .unwrap_or_default()
}

fn open_database(path: &Path) -> Result<Connection, String> {
    let mut connection = Connection::open(path).map_err(|error| error.to_string())?;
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
                     status TEXT NOT NULL DEFAULT 'todo',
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

fn open_workspace_database<R: Runtime>(
    app: &AppHandle<R>,
) -> Result<(PathBuf, Connection), String> {
    let root = workspace_root(app)?;
    ensure_layout(&root)?;
    let path = database_path(&root);
    let connection = open_database(&path)?;
    Ok((root, connection))
}

fn has_provider(connection: &Connection) -> Result<bool, String> {
    connection
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM settings WHERE key = 'provider.kind')",
            [],
            |row| row.get(0),
        )
        .map_err(|error| error.to_string())
}

fn read_setting(connection: &Connection, key: &str) -> Result<Option<String>, String> {
    connection
        .query_row(
            "SELECT value FROM settings WHERE key = ?1",
            params![key],
            |row| row.get(0),
        )
        .optional()
        .map_err(|error| error.to_string())
}

fn write_setting(connection: &Connection, key: &str, value: &str) -> Result<(), String> {
    connection
        .execute(
            "INSERT INTO settings(key, value, updated_at) VALUES (?1, ?2, ?3) ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
            params![key, value, now_unix()],
        )
        .map_err(|error| error.to_string())?;
    Ok(())
}

fn safe_segment(value: &str, fallback: &str) -> String {
    let segment: String = value
        .trim()
        .chars()
        .filter(|character| {
            // Semua huruf dan tanda diterima kecuali yang dilarang nama file
            // Windows.
            !character.is_control()
                && !matches!(
                    character,
                    '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|'
                )
        })
        .collect();
    let segment = segment.trim().trim_matches('.');
    if segment.is_empty() {
        fallback.to_string()
    } else {
        segment.to_string()
    }
}

const MAX_FOLDER_DEPTH: usize = 16;

/// Folder di dalam workspace, mis. `Files/Invoices` atau `Projects/Website`.
/// Bagian pertama harus salah satu folder akar; selain itu jatuh ke `Files`.
fn workspace_file_folder(value: &str) -> String {
    let parts: Vec<String> = value
        .split(['/', '\\'])
        .map(|part| safe_segment(part, ""))
        .filter(|part| !part.is_empty())
        .take(MAX_FOLDER_DEPTH)
        .collect();
    match parts.first().map(String::as_str) {
        Some("Notes" | "Projects" | "Files" | "Exports") => parts.join("/"),
        _ => "Files".to_string(),
    }
}

/// Nama file yang belum dipakai di `dir`: `laporan.pdf`, `laporan (2).pdf`, ...
fn unique_target(dir: &Path, name: &str) -> PathBuf {
    let first = dir.join(name);
    if !first.exists() {
        return first;
    }
    let path = Path::new(name);
    let stem = path
        .file_stem()
        .and_then(|value| value.to_str())
        .unwrap_or(name);
    let extension = path
        .extension()
        .and_then(|value| value.to_str())
        .map(|value| format!(".{value}"))
        .unwrap_or_default();
    (2..)
        .map(|index| dir.join(format!("{stem} ({index}){extension}")))
        .find(|candidate| !candidate.exists())
        .unwrap_or(first)
}

fn mime_for(name: &str) -> String {
    let extension = Path::new(name)
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    match extension.as_str() {
        "png" => "image/png".to_string(),
        "jpg" | "jpeg" => "image/jpeg".to_string(),
        "gif" => "image/gif".to_string(),
        "webp" => "image/webp".to_string(),
        "bmp" => "image/bmp".to_string(),
        "svg" => "image/svg+xml".to_string(),
        "pdf" => "application/pdf".to_string(),
        "txt" | "log" => "text/plain".to_string(),
        "md" | "markdown" => "text/markdown".to_string(),
        "csv" => "text/csv".to_string(),
        "json" => "application/json".to_string(),
        "" => String::new(),
        other => format!("application/x-{other}"),
    }
}

fn base64(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = (u32::from(chunk[0]) << 16)
            | (u32::from(*chunk.get(1).unwrap_or(&0)) << 8)
            | u32::from(*chunk.get(2).unwrap_or(&0));
        out.push(TABLE[(n >> 18) as usize & 63] as char);
        out.push(TABLE[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 {
            TABLE[(n >> 6) as usize & 63] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[n as usize & 63] as char
        } else {
            '='
        });
    }
    out
}

const FILE_COLS: &str = "id, name, relative_path, mime_type, size_bytes, folder, preview_status, index_status, availability, updated_at, project_id, sprint_id";

fn map_file_row(root: &Path, row: &rusqlite::Row<'_>) -> rusqlite::Result<FileAsset> {
    let relative_path: String = row.get(2)?;
    let absolute_path = root.join(&relative_path);
    let availability: String = if absolute_path.exists() {
        row.get(8)?
    } else {
        "missing".to_string()
    };
    Ok(FileAsset {
        id: row.get(0)?,
        name: row.get(1)?,
        relative_path,
        mime_type: row.get(3)?,
        size_bytes: row.get(4)?,
        folder: row.get(5)?,
        preview_status: row.get(6)?,
        index_status: row.get(7)?,
        availability,
        updated_at: row.get(9)?,
        location: display_path(&absolute_path),
        project_id: row.get(10)?,
        sprint_id: row.get(11)?,
    })
}

fn file_asset_by_id(root: &Path, connection: &Connection, id: i64) -> Result<FileAsset, String> {
    connection
        .query_row(
            &format!("SELECT {FILE_COLS} FROM file_assets WHERE id = ?1"),
            params![id],
            |row| map_file_row(root, row),
        )
        .map_err(|error| error.to_string())
}

/// Tautan file: ke project, sprint, atau tidak keduanya.
#[derive(Clone, Copy, Default)]
struct FileOwner {
    project_id: Option<i64>,
    sprint_id: Option<i64>,
}

/// Mencatat file yang sudah ada di dalam workspace.
fn record_file(
    root: &Path,
    connection: &Connection,
    target: &Path,
    mime_type: &str,
    owner: FileOwner,
) -> Result<FileAsset, String> {
    let relative = target
        .strip_prefix(root)
        .map_err(|error| error.to_string())?;
    let relative_path = relative.to_string_lossy().replace('\\', "/");
    let folder = relative
        .parent()
        .map(|parent| parent.to_string_lossy().replace('\\', "/"))
        .unwrap_or_default();
    let name = target
        .file_name()
        .and_then(|value| value.to_str())
        .unwrap_or("file")
        .to_string();
    let size = fs::metadata(target)
        .map_err(|error| error.to_string())?
        .len() as i64;
    connection
        .execute(
            "INSERT INTO file_assets(name, relative_path, mime_type, size_bytes, folder, preview_status, index_status, availability, created_at, updated_at, project_id, sprint_id) VALUES (?1, ?2, ?3, ?4, ?5, 'unsupported', 'queued', 'available', ?6, ?6, ?7, ?8) ON CONFLICT(relative_path) DO UPDATE SET size_bytes = excluded.size_bytes, mime_type = excluded.mime_type, updated_at = excluded.updated_at, availability = 'available', project_id = CASE WHEN excluded.sprint_id IS NOT NULL THEN excluded.project_id ELSE COALESCE(excluded.project_id, project_id) END, sprint_id = COALESCE(excluded.sprint_id, sprint_id)",
            params![name, relative_path, mime_type, size, folder, now_unix(), owner.project_id, owner.sprint_id],
        )
        .map_err(|error| error.to_string())?;
    let id: i64 = connection
        .query_row(
            "SELECT id FROM file_assets WHERE relative_path = ?1",
            params![relative_path],
            |row| row.get(0),
        )
        .map_err(|error| error.to_string())?;
    file_asset_by_id(root, connection, id)
}

/// Menyalin satu file dari disk ke folder workspace lalu mencatatnya.
fn copy_into_workspace(
    root: &Path,
    connection: &Connection,
    source: &Path,
    folder: &str,
    owner: FileOwner,
) -> Result<FileAsset, String> {
    let name = source
        .file_name()
        .and_then(|value| value.to_str())
        .map(|value| safe_segment(value, "file"))
        .ok_or_else(|| "The selected file has no usable name".to_string())?;
    let target_folder = root.join(folder);
    fs::create_dir_all(&target_folder).map_err(|error| error.to_string())?;
    let already_inside = source.parent() == Some(target_folder.as_path());
    let target = if already_inside {
        source.to_path_buf()
    } else {
        let target = unique_target(&target_folder, &name);
        fs::copy(source, &target).map_err(|error| error.to_string())?;
        target
    };
    record_file(root, connection, &target, &mime_for(&name), owner)
}

/// Dialog pilih file/folder. `VESTRA_PICK_PATHS` (dipisah `|`) menggantikan
/// dialog saat pengujian otomatis.
fn pick_paths<R: Runtime>(app: &AppHandle<R>, folder: bool) -> Vec<PathBuf> {
    use tauri_plugin_dialog::DialogExt;

    if let Ok(preset) = std::env::var("VESTRA_PICK_PATHS") {
        return preset
            .split('|')
            .map(|item| PathBuf::from(item.trim()))
            .filter(|path| path.is_dir() == folder && path.exists())
            .collect();
    }
    let dialog = app.dialog().file();
    if folder {
        dialog
            .blocking_pick_folder()
            .and_then(|path| path.into_path().ok())
            .into_iter()
            .collect()
    } else {
        dialog
            .blocking_pick_files()
            .unwrap_or_default()
            .into_iter()
            .filter_map(|path| path.into_path().ok())
            .collect()
    }
}

const MAX_FOLDER_FILES: usize = 2000;

/// Semua file di dalam `dir` (rekursif), tanpa mengikuti symlink.
fn walk_files(dir: &Path, found: &mut Vec<PathBuf>, dirs: &mut Vec<PathBuf>) -> Result<(), String> {
    for entry in fs::read_dir(dir).map_err(|error| error.to_string())? {
        let entry = entry.map_err(|error| error.to_string())?;
        let kind = entry.file_type().map_err(|error| error.to_string())?;
        if kind.is_dir() {
            if dirs.len() < MAX_FOLDER_FILES {
                dirs.push(entry.path());
            }
            walk_files(&entry.path(), found, dirs)?;
        } else if kind.is_file() {
            found.push(entry.path());
            if found.len() > MAX_FOLDER_FILES {
                return Err(format!(
                    "This folder has more than {MAX_FOLDER_FILES} files. Add a smaller folder."
                ));
            }
        }
    }
    Ok(())
}

/// Pilih file lewat dialog OS dan salin ke workspace. Disalin langsung di
/// disk, jadi tidak ada batas ukuran.
#[tauri::command]
async fn add_files<R: Runtime>(
    app: AppHandle<R>,
    folder: String,
    project_id: Option<i64>,
    sprint_id: Option<i64>,
) -> Result<Vec<FileAsset>, String> {
    let sources = pick_paths(&app, false);
    if sources.is_empty() {
        return Ok(Vec::new());
    }
    let (root, connection) = open_workspace_database(&app)?;
    let folder = workspace_file_folder(&folder);
    let owner = FileOwner {
        project_id,
        sprint_id,
    };
    sources
        .iter()
        .map(|source| copy_into_workspace(&root, &connection, source, &folder, owner))
        .collect()
}

/// Salin file yang dijatuhkan dari file manager. Sebagian file manager hanya
/// memberi path (bukan isi file) ke WebView, jadi penyalinan dilakukan di sini.
#[tauri::command]
async fn add_paths<R: Runtime>(
    app: AppHandle<R>,
    paths: Vec<String>,
    folder: String,
    project_id: Option<i64>,
    sprint_id: Option<i64>,
) -> Result<Vec<FileAsset>, String> {
    let sources: Vec<PathBuf> = paths
        .iter()
        // Path jaringan ditolak sebelum disentuh: memeriksanya saja sudah
        // membuat Windows mencoba login ke server itu.
        .filter(|path| !path.starts_with("//") && !path.starts_with(r"\\"))
        .map(PathBuf::from)
        .filter(|path| path.is_absolute() && path.is_file())
        .collect();
    if sources.is_empty() {
        return Err("Only files can be dropped here. Use Add folder for a folder.".to_string());
    }
    let (root, connection) = open_workspace_database(&app)?;
    let folder = workspace_file_folder(&folder);
    let owner = FileOwner {
        project_id,
        sprint_id,
    };
    sources
        .iter()
        .map(|source| copy_into_workspace(&root, &connection, source, &folder, owner))
        .collect()
}

/// Pilih satu folder dan salin seluruh isinya, susunan subfolder dipertahankan.
#[tauri::command]
async fn add_folder<R: Runtime>(
    app: AppHandle<R>,
    folder: String,
    project_id: Option<i64>,
    sprint_id: Option<i64>,
) -> Result<Vec<FileAsset>, String> {
    let Some(source) = pick_paths(&app, true).into_iter().next() else {
        return Ok(Vec::new());
    };
    let (root, connection) = open_workspace_database(&app)?;
    if fs::canonicalize(&source)
        .map(|path| path.starts_with(fs::canonicalize(&root).unwrap_or_else(|_| root.clone())))
        .unwrap_or(false)
    {
        return Err("This folder is already inside the Vestra workspace".to_string());
    }
    let mut sources = Vec::new();
    let mut dirs = Vec::new();
    walk_files(&source, &mut sources, &mut dirs)?;
    let base = workspace_file_folder(&folder);
    let name = source
        .file_name()
        .and_then(|value| value.to_str())
        .map(|value| safe_segment(value, "Folder"))
        .unwrap_or_else(|| "Folder".to_string());
    let top = unique_target(&root.join(&base), &name);
    fs::create_dir_all(&top).map_err(|error| error.to_string())?;
    let top_relative = top
        .strip_prefix(&root)
        .map_err(|error| error.to_string())?
        .to_string_lossy()
        .replace('\\', "/");
    let owner = FileOwner {
        project_id,
        sprint_id,
    };
    // Subfolder kosong ikut dibuat supaya susunan foldernya utuh.
    for dir in &dirs {
        if let Ok(inner) = dir.strip_prefix(&source) {
            let inner = inner.to_string_lossy().replace('\\', "/");
            let target = workspace_file_folder(&format!("{top_relative}/{inner}"));
            fs::create_dir_all(root.join(target)).map_err(|error| error.to_string())?;
        }
    }
    let mut added = Vec::new();
    for file in &sources {
        let inner = file
            .parent()
            .and_then(|parent| parent.strip_prefix(&source).ok())
            .map(|path| path.to_string_lossy().replace('\\', "/"))
            .unwrap_or_default();
        let target_folder = if inner.is_empty() {
            top_relative.clone()
        } else {
            format!("{top_relative}/{inner}")
        };
        // Nama subfolder disaring dengan aturan yang sama dengan folder lain.
        let target_folder = workspace_file_folder(&target_folder);
        added.push(copy_into_workspace(
            &root,
            &connection,
            file,
            &target_folder,
            owner,
        )?);
    }
    Ok(added)
}

/// Folder yang ada di disk di bawah folder akar workspace.
#[tauri::command]
fn list_file_folders<R: Runtime>(app: AppHandle<R>) -> Result<Vec<String>, String> {
    fn visit(root: &Path, dir: &Path, depth: usize, found: &mut Vec<String>) {
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            if !entry.file_type().map(|kind| kind.is_dir()).unwrap_or(false) {
                continue;
            }
            let path = entry.path();
            if let Ok(relative) = path.strip_prefix(root) {
                found.push(relative.to_string_lossy().replace('\\', "/"));
            }
            if depth < MAX_FOLDER_DEPTH && found.len() < 500 {
                visit(root, &path, depth + 1, found);
            }
        }
    }
    let root = workspace_root(&app)?;
    ensure_layout(&root)?;
    let mut found = Vec::new();
    for top in ["Files", "Projects", "Notes", "Exports"] {
        found.push(top.to_string());
        visit(&root, &root.join(top), 1, &mut found);
    }
    found.sort();
    Ok(found)
}

#[tauri::command]
fn create_file_folder<R: Runtime>(app: AppHandle<R>, folder: String) -> Result<String, String> {
    let root = workspace_root(&app)?;
    ensure_layout(&root)?;
    let folder = workspace_file_folder(&folder);
    fs::create_dir_all(root.join(&folder)).map_err(|error| error.to_string())?;
    Ok(folder)
}

/// Menghapus file dari disk dan dari daftar.
#[tauri::command]
fn delete_file_asset<R: Runtime>(app: AppHandle<R>, file_id: i64) -> Result<(), String> {
    let (root, connection) = open_workspace_database(&app)?;
    let relative_path: String = connection
        .query_row(
            "SELECT relative_path FROM file_assets WHERE id = ?1",
            params![file_id],
            |row| row.get(0),
        )
        .map_err(|error| error.to_string())?;
    // File yang sudah hilang di disk tetap bisa dibuang dari daftar.
    if let Ok(target) = file_asset_path(&root, &relative_path) {
        fs::remove_file(&target).map_err(|error| error.to_string())?;
    }
    connection
        .execute("DELETE FROM file_assets WHERE id = ?1", params![file_id])
        .map_err(|error| error.to_string())?;
    Ok(())
}

/// Mengganti nama file dan/atau memindahkannya ke folder lain di workspace.
#[tauri::command]
fn move_file_asset<R: Runtime>(
    app: AppHandle<R>,
    file_id: i64,
    name: String,
    folder: String,
) -> Result<FileAsset, String> {
    let (root, connection) = open_workspace_database(&app)?;
    let relative_path: String = connection
        .query_row(
            "SELECT relative_path FROM file_assets WHERE id = ?1",
            params![file_id],
            |row| row.get(0),
        )
        .map_err(|error| error.to_string())?;
    let source = file_asset_path(&root, &relative_path)?;
    let name = safe_segment(&name, "");
    if name.is_empty() {
        return Err("A file needs a name".to_string());
    }
    let folder = workspace_file_folder(&folder);
    let target_folder = root.join(&folder);
    fs::create_dir_all(&target_folder).map_err(|error| error.to_string())?;
    let target = target_folder.join(&name);
    let next_relative = format!("{folder}/{name}");
    if next_relative == relative_path {
        return file_asset_by_id(&root, &connection, file_id);
    }
    // Nama yang hanya berbeda besar/kecil belum tentu file yang sama. Di
    // filesystem case-sensitive `a.txt` dan `A.txt` bisa dua file berbeda;
    // hanya lanjutkan rename case-only bila target benar-benar resolve ke
    // file sumber (kasus NTFS/Windows).
    let target_is_symlink = fs::symlink_metadata(&target)
        .map(|metadata| metadata.file_type().is_symlink())
        .unwrap_or(false);
    let same_file_case_variant = target.exists()
        && !target_is_symlink
        && fs::canonicalize(&source).ok().is_some_and(|source_file| {
            fs::canonicalize(&target).ok() == Some(source_file)
        });
    let taken: bool = connection
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM file_assets WHERE relative_path = ?1 AND id != ?2)",
            params![next_relative, file_id],
            |row| row.get(0),
        )
        .map_err(|error| error.to_string())?;
    // Nama yang masih tercatat (walau filenya hilang) tidak boleh dipakai.
    // Di Windows target.exists() juga true untuk rename yang hanya mengubah
    // besar/kecil huruf; kasus itu justru harus tetap dilanjutkan.
    if taken || (target.exists() && !same_file_case_variant) {
        return Err(format!("{name} already exists in {folder}"));
    }
    if same_file_case_variant && target.exists() {
        // NTFS tidak bisa rename case-only secara langsung. Lewatkan lewat nama
        // sementara di folder yang sama.
        let temporary =
            target_folder.join(format!(".vestra-rename-{}-{}", file_id, std::process::id()));
        fs::rename(&source, &temporary).map_err(|error| error.to_string())?;
        if let Err(error) = fs::rename(&temporary, &target) {
            let _ = fs::rename(&temporary, &source);
            return Err(error.to_string());
        }
    } else {
        fs::rename(&source, &target).map_err(|error| error.to_string())?;
    }
    if let Err(error) = connection.execute(
        "UPDATE file_assets SET name = ?1, relative_path = ?2, folder = ?3, updated_at = ?4 WHERE id = ?5",
        params![name, next_relative, folder, now_unix(), file_id],
    ) {
        let _ = fs::rename(&target, &source);
        return Err(error.to_string());
    }
    file_asset_by_id(&root, &connection, file_id)
}

fn sha256_file(path: &Path) -> Result<String, String> {
    let mut file = fs::File::open(path).map_err(|error| error.to_string())?;
    let mut hasher = Sha256::new();
    let mut buffer = [0_u8; 64 * 1024];
    loop {
        let count = file.read(&mut buffer).map_err(|error| error.to_string())?;
        if count == 0 {
            break;
        }
        hasher.update(&buffer[..count]);
    }
    Ok(format!("{:x}", hasher.finalize()))
}

#[tauri::command]
fn open_workspace_folder<R: Runtime>(app: AppHandle<R>, folder: String) -> Result<String, String> {
    let root = workspace_root(&app)?;
    ensure_layout(&root)?;
    let folder = workspace_file_folder(&folder);
    let target = root.join(folder);
    fs::create_dir_all(&target).map_err(|error| error.to_string())?;
    open_in_os(&target)?;
    Ok(target.display().to_string())
}

fn assistant_history_path(root: &Path) -> PathBuf {
    root.join(".vestra").join("assistant-history.json")
}

fn assistant_history_temp_path(path: &Path) -> PathBuf {
    path.with_extension("json.tmp")
}

fn assistant_history_backup_path(path: &Path) -> PathBuf {
    path.with_extension("json.bak")
}

fn assistant_history_write_path(path: &Path) -> PathBuf {
    path.with_extension("json.write")
}

fn valid_assistant_history(text: &str) -> bool {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(text) else {
        return false;
    };
    value["chats"].is_array() && value["archived"].is_array()
}

fn read_assistant_history_candidate(path: &Path) -> Result<Option<(PathBuf, String)>, String> {
    let mut saw_invalid = false;
    for candidate in [
        path.to_path_buf(),
        assistant_history_temp_path(path),
        assistant_history_backup_path(path),
    ] {
        match fs::read_to_string(&candidate) {
            Ok(text) if valid_assistant_history(&text) => {
                return Ok(Some((candidate, text)));
            }
            Ok(_) => saw_invalid = true,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) if error.kind() == std::io::ErrorKind::InvalidData => {
                saw_invalid = true;
            }
            Err(error) => return Err(error.to_string()),
        }
    }
    if saw_invalid {
        return Err("Saved assistant history is corrupted".to_string());
    }
    Ok(None)
}

fn read_assistant_history_file(path: &Path) -> Result<Option<String>, String> {
    Ok(read_assistant_history_candidate(path)?.map(|(_, text)| text))
}

#[derive(Debug, Serialize)]
struct AssistantHistoryFile {
    root: String,
    text: Option<String>,
}

/// Riwayat chat Assistant disimpan di workspace, bukan localStorage webview
/// yang kuotanya kecil. Formatnya JSON agar migrasi dari versi lama mudah.
#[tauri::command]
async fn read_assistant_history<R: Runtime>(
    app: AppHandle<R>,
) -> Result<AssistantHistoryFile, String> {
    let root = workspace_root(&app)?;
    let text = read_assistant_history_file(&assistant_history_path(&root))?;
    Ok(AssistantHistoryFile {
        root: root.display().to_string(),
        text,
    })
}

#[tauri::command]
async fn write_assistant_history<R: Runtime>(
    app: AppHandle<R>,
    root: String,
    text: String,
) -> Result<(), String> {
    let current = workspace_root(&app)?;
    if current != Path::new(&root) {
        return Err("The workspace changed before this chat history could be saved".to_string());
    }
    let path = assistant_history_path(&current);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    // Pertahankan snapshot valid terakhir. File sumber tidak pernah diubah
    // in-place setelah ini: data baru ditulis lewat file `.write` terpisah.
    let backup = assistant_history_backup_path(&path);
    if let Some((source, _)) = read_assistant_history_candidate(&path)? {
        if source != backup {
            if backup.exists() {
                fs::remove_file(&backup).map_err(|error| error.to_string())?;
            }
            if fs::hard_link(&source, &backup).is_err() {
                fs::copy(&source, &backup).map_err(|error| error.to_string())?;
            }
        }
    }
    // Tulis file lengkap ke `.write`, lalu rename bertahap. File staging lama
    // tidak pernah dipotong in-place, jadi hard link backup tetap menunjuk ke
    // snapshot lama yang valid sampai primary baru selesai.
    let writing = assistant_history_write_path(&path);
    {
        let mut file = fs::File::create(&writing).map_err(|error| error.to_string())?;
        file.write_all(text.as_bytes())
            .and_then(|()| file.sync_all())
            .map_err(|error| error.to_string())?;
    }
    let temp = assistant_history_temp_path(&path);
    let replace = |source: &Path, target: &Path| -> Result<(), String> {
        if fs::rename(source, target).is_ok() {
            return Ok(());
        }
        if target.exists() {
            fs::remove_file(target).map_err(|error| error.to_string())?;
        }
        fs::rename(source, target).map_err(|error| error.to_string())
    };
    replace(&writing, &temp)?;
    replace(&temp, &path)?;
    // Setelah primary aman, perbarui backup. Hard link dipakai bila tersedia;
    // filesystem seperti exFAT jatuh ke salinan biasa.
    if backup.exists() {
        let _ = fs::remove_file(&backup);
    }
    if fs::hard_link(&path, &backup).is_err() {
        let _ = fs::copy(&path, &backup);
    }
    Ok(())
}

fn write_database_backup(source: &Connection, target_path: &Path) -> Result<(), String> {
    let result = (|| -> Result<(), String> {
        let mut target = Connection::open(target_path).map_err(|error| error.to_string())?;
        {
            let backup = Backup::new(source, &mut target).map_err(|error| error.to_string())?;
            backup
                .run_to_completion(100, std::time::Duration::from_millis(10), None)
                .map_err(|error| error.to_string())?;
        }
        let integrity: String = target
            .query_row("PRAGMA integrity_check", [], |row| row.get(0))
            .map_err(|error| error.to_string())?;
        if integrity != "ok" {
            return Err(format!("Backup integrity check failed: {integrity}"));
        }
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(target_path);
    }
    result
}

fn backup_directory(root: &Path) -> PathBuf {
    root.join(".vestra").join("backups")
}

fn snapshot_created_at(path: &Path) -> i64 {
    if let Some(stem) = path.file_stem().and_then(|value| value.to_str()) {
        if let Some(stamp) = stem
            .strip_prefix("snapshot-")
            .or_else(|| stem.strip_prefix("workspace-"))
            .and_then(|value| value.parse::<i64>().ok())
        {
            return stamp;
        }
    }
    fs::metadata(path)
        .and_then(|metadata| metadata.modified())
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map(|duration| duration.as_secs() as i64)
        .unwrap_or_default()
}

fn snapshot_companion_path(path: &Path) -> PathBuf {
    path.with_file_name(format!(
        "{}-files",
        path.file_stem()
            .and_then(|value| value.to_str())
            .unwrap_or("snapshot")
    ))
}

fn snapshot_manifest_path(path: &Path) -> PathBuf {
    path.with_file_name(format!(
        "{}-files.json",
        path.file_stem()
            .and_then(|value| value.to_str())
            .unwrap_or("snapshot")
    ))
}

fn count_files(path: &Path) -> i64 {
    if path.is_file() {
        return 1;
    }
    let Ok(entries) = fs::read_dir(path) else {
        return 0;
    };
    entries
        .filter_map(|entry| entry.ok())
        .map(|entry| count_files(&entry.path()))
        .sum()
}

fn attachment_counts(path: &Path, file_asset_count: i64) -> (i64, i64, i64) {
    if let Ok(raw) = fs::read_to_string(snapshot_manifest_path(path)) {
        if let Ok(value) = serde_json::from_str::<serde_json::Value>(&raw) {
            let copied = value
                .get("copied")
                .and_then(|items| items.as_array())
                .map(|items| items.len() as i64)
                .unwrap_or(0);
            let missing = value
                .get("missing")
                .and_then(|items| items.as_array())
                .map(|items| items.len() as i64)
                .unwrap_or(0);
            let errors = value
                .get("errors")
                .and_then(|items| items.as_array())
                .map(|items| items.len() as i64)
                .unwrap_or(0);
            return (copied, missing, errors);
        }
    }
    let copied = count_files(&snapshot_companion_path(path));
    let missing = if copied >= file_asset_count {
        0
    } else {
        file_asset_count - copied
    };
    (copied, missing, 0)
}

fn snapshot_copied_attachment_keys(path: &Path) -> Vec<(String, String)> {
    let Ok(raw) = fs::read_to_string(snapshot_manifest_path(path)) else {
        return Vec::new();
    };
    let Ok(value) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return Vec::new();
    };
    value
        .get("copied")
        .and_then(|items| items.as_array())
        .map(|items| {
            items
                .iter()
                .filter_map(|item| {
                    let relative_path = item.get("path").and_then(|path| path.as_str())?;
                    let checksum = item
                        .get("sha256")
                        .and_then(|checksum| checksum.as_str())
                        .map(|checksum| checksum.to_string())
                        // Manifest lama belum menyimpan checksum. Hitung dari
                        // file companion supaya path yang dipakai ulang oleh
                        // attachment berbeda tidak dianggap salinan yang sama.
                        .or_else(|| {
                            let relative = checked_relative_path(relative_path).ok()?;
                            sha256_file(&snapshot_companion_path(path).join(relative)).ok()
                        })?;
                    Some((relative_path.to_string(), checksum))
                })
                .collect()
        })
        .unwrap_or_default()
}

fn inspect_snapshot(path: &Path, source: &str) -> Option<WorkspaceSnapshot> {
    if path.extension().and_then(|value| value.to_str()) != Some("db") {
        return None;
    }
    let connection = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY).ok()?;
    let is_workspace: i64 = connection
        .query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'schema_migrations'",
            [],
            |row| row.get(0),
        )
        .ok()?;
    if is_workspace == 0 {
        return None;
    }
    let integrity: String = connection
        .query_row("PRAGMA integrity_check", [], |row| row.get(0))
        .unwrap_or_else(|_| "unreadable".to_string());
    let note_count: i64 = connection
        .query_row("SELECT COUNT(*) FROM notes", [], |row| row.get(0))
        .unwrap_or(0);
    let task_count: i64 = connection
        .query_row("SELECT COUNT(*) FROM tasks", [], |row| row.get(0))
        .unwrap_or(0);
    let file_asset_count: i64 = connection
        .query_row("SELECT COUNT(*) FROM file_assets", [], |row| row.get(0))
        .unwrap_or(0);
    let (copied_attachments, missing_attachments, error_attachments) =
        attachment_counts(path, file_asset_count);
    let size_bytes = fs::metadata(path)
        .map(|metadata| metadata.len() as i64)
        .unwrap_or(0);
    Some(WorkspaceSnapshot {
        path: path.display().to_string(),
        name: path
            .file_name()
            .and_then(|value| value.to_str())
            .unwrap_or("snapshot.db")
            .to_string(),
        source: source.to_string(),
        created_at: snapshot_created_at(path),
        size_bytes,
        note_count,
        task_count,
        copied_attachments,
        missing_attachments,
        error_attachments,
        integrity,
    })
}

fn collect_snapshots(root: &Path) -> Result<Vec<WorkspaceSnapshot>, String> {
    let mut snapshots = Vec::new();
    for (directory, source) in [
        (backup_directory(root), "automatic"),
        (root.join("Exports"), "manual"),
    ] {
        if !directory.exists() {
            continue;
        }
        for entry in fs::read_dir(&directory).map_err(|error| error.to_string())? {
            let path = entry.map_err(|error| error.to_string())?.path();
            if path.is_file() {
                if let Some(snapshot) = inspect_snapshot(&path, source) {
                    snapshots.push(snapshot);
                }
            }
        }
    }
    snapshots.sort_by(|a, b| b.created_at.cmp(&a.created_at));
    Ok(snapshots)
}

fn checked_relative_path(relative_path: &str) -> Result<PathBuf, String> {
    let relative = Path::new(relative_path);
    if relative.is_absolute()
        || relative
            .components()
            .any(|component| matches!(component, Component::ParentDir))
    {
        return Err("File path is outside the workspace".to_string());
    }
    Ok(relative.to_path_buf())
}

fn workspace_fingerprint(root: &Path, connection: &Connection) -> Result<String, String> {
    let database = database_path(root);
    let wal = database.with_extension("db-wal");
    let mut combined = String::new();
    for path in [database, wal] {
        if path.is_file() {
            combined.push_str(&sha256_file(&path)?);
            combined.push(':');
        }
    }
    // Attachment ikut menentukan apakah workspace berubah. Metadata dipakai
    // supaya tick berkala tidak membaca ulang semua file besar; mtime+size
    // berubah pada edit file normal.
    let mut statement = connection
        .prepare("SELECT relative_path FROM file_assets ORDER BY relative_path")
        .map_err(|error| error.to_string())?;
    let rows = statement
        .query_map([], |row| row.get::<_, String>(0))
        .map_err(|error| error.to_string())?;
    for row in rows {
        let relative_path = row.map_err(|error| error.to_string())?;
        combined.push_str(&relative_path);
        combined.push('=');
        let file_path = checked_relative_path(&relative_path)
            .ok()
            .map(|relative| root.join(relative));
        let metadata = file_path.as_ref().and_then(|path| fs::metadata(path).ok());
        if let (Some(path), Some(metadata)) = (file_path, metadata) {
            let modified = metadata
                .modified()
                .ok()
                .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
                .map(|duration| duration.as_nanos())
                .unwrap_or(0);
            let readable = fs::File::open(&path)
                .and_then(|mut file| {
                    let mut byte = [0_u8; 1];
                    file.read(&mut byte).map(|_| ())
                })
                .is_ok();
            combined.push_str(&format!(
                "{}:{}:{};",
                metadata.len(),
                modified,
                if readable { 1 } else { 0 }
            ));
        } else {
            combined.push_str("missing;");
        }
    }
    let mut hasher = Sha256::new();
    hasher.update(combined.as_bytes());
    Ok(format!("{:x}", hasher.finalize()))
}

fn backup_state_path(root: &Path) -> PathBuf {
    backup_directory(root).join("content.sha256")
}

fn copy_directory_contents(source: &Path, target: &Path) -> Result<(), String> {
    if !source.exists() {
        return Ok(());
    }
    fs::create_dir_all(target).map_err(|error| error.to_string())?;
    for entry in fs::read_dir(source).map_err(|error| error.to_string())? {
        let path = entry.map_err(|error| error.to_string())?.path();
        let destination = target.join(path.file_name().ok_or("Invalid backup file name")?);
        if path.is_dir() {
            copy_directory_contents(&path, &destination)?;
        } else if path.is_file() {
            if let Some(parent) = destination.parent() {
                fs::create_dir_all(parent).map_err(|error| error.to_string())?;
            }
            fs::copy(&path, &destination).map_err(|error| error.to_string())?;
        }
    }
    Ok(())
}

fn copy_snapshot_attachments(
    connection: &Connection,
    root: &Path,
    companion: &Path,
    manifest: &Path,
) -> Result<(), String> {
    fs::create_dir_all(companion).map_err(|error| error.to_string())?;
    let mut statement = connection
        .prepare("SELECT relative_path FROM file_assets ORDER BY relative_path")
        .map_err(|error| error.to_string())?;
    let rows = statement
        .query_map([], |row| row.get::<_, String>(0))
        .map_err(|error| error.to_string())?;
    let mut copied = Vec::new();
    let mut missing = Vec::new();
    let mut errors = Vec::new();
    for row in rows {
        let relative_path = row.map_err(|error| error.to_string())?;
        let result = (|| -> Result<Option<(u64, String)>, String> {
            let relative = checked_relative_path(&relative_path)?;
            if !root.join(&relative).is_file() {
                return Ok(None);
            }
            let source = file_asset_path(root, &relative_path)?;
            let target = companion.join(&relative);
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent).map_err(|error| error.to_string())?;
            }
            fs::copy(&source, &target).map_err(|error| error.to_string())?;
            let size = fs::metadata(&target)
                .map(|metadata| metadata.len())
                .unwrap_or(0);
            let checksum = sha256_file(&target)?;
            Ok(Some((size, checksum)))
        })();
        match result {
            Ok(Some((size, checksum))) => copied.push(serde_json::json!({
                "path": relative_path,
                "size": size,
                "sha256": checksum,
            })),
            Ok(None) => missing.push(serde_json::json!({
                "path": relative_path,
                "error": "file is missing",
            })),
            Err(error) => errors.push(serde_json::json!({
                "path": relative_path,
                "error": error,
            })),
        }
    }
    let payload = serde_json::json!({
        "format": "vestra-snapshot-files-v1",
        "copied": copied,
        "missing": missing,
        "errors": errors,
    });
    fs::write(
        manifest,
        serde_json::to_string_pretty(&payload).map_err(|error| error.to_string())?,
    )
    .map_err(|error| error.to_string())?;
    Ok(())
}

static BACKUP_LOCK: Mutex<()> = Mutex::new(());

fn create_workspace_snapshot_impl<R: Runtime>(app: &AppHandle<R>) -> Result<String, String> {
    let (root, source) = open_workspace_database(app)?;
    let fingerprint = workspace_fingerprint(&root, &source)?;
    let directory = backup_directory(&root);
    fs::create_dir_all(&directory).map_err(|error| error.to_string())?;
    let base_name = format!("snapshot-{}", now_unix());
    let mut suffix = 0;
    let (target_path, temp_path, companion, staging_companion, manifest, staging_manifest) = loop {
        let stem = if suffix == 0 {
            base_name.clone()
        } else {
            format!("{base_name}-{suffix}")
        };
        let target = directory.join(format!("{stem}.db"));
        let temp = directory.join(format!("{stem}.tmp"));
        let companion = directory.join(format!("{stem}-files"));
        let staging_companion = directory.join(format!("{stem}-files-incomplete"));
        let manifest = directory.join(format!("{stem}-files.json"));
        let staging_manifest = directory.join(format!("{stem}-files-incomplete.json"));
        if !target.exists()
            && !temp.exists()
            && !companion.exists()
            && !staging_companion.exists()
            && !manifest.exists()
            && !staging_manifest.exists()
        {
            break (
                target,
                temp,
                companion,
                staging_companion,
                manifest,
                staging_manifest,
            );
        }
        suffix += 1;
    };
    let cleanup_incomplete = |include_final: bool| {
        let _ = fs::remove_file(&temp_path);
        let _ = fs::remove_file(&staging_manifest);
        let _ = fs::remove_dir_all(&staging_companion);
        if include_final {
            let _ = fs::remove_file(&target_path);
            let _ = fs::remove_file(&manifest);
            let _ = fs::remove_dir_all(&companion);
        }
    };
    if let Err(error) = write_database_backup(&source, &temp_path)
        .and_then(|_| {
            copy_snapshot_attachments(&source, &root, &staging_companion, &staging_manifest)
        })
        .and_then(|_| fs::rename(&staging_companion, &companion).map_err(|error| error.to_string()))
        .and_then(|_| fs::rename(&staging_manifest, &manifest).map_err(|error| error.to_string()))
        .and_then(|_| fs::rename(&temp_path, &target_path).map_err(|error| error.to_string()))
    {
        cleanup_incomplete(true);
        return Err(error);
    }
    // Fingerprint juga memuat bit readability tiap attachment. Karena itu
    // snapshot dengan copy error tetap boleh menyimpan fingerprint: selama
    // file tetap unreadable tidak ada retry duplikat, sedangkan saat file
    // kembali readable fingerprint berubah dan backup retry otomatis dibuat.
    fs::write(backup_state_path(&root), fingerprint).map_err(|error| error.to_string())?;

    // Retention hanya menghitung snapshot otomatis. Export manual di folder
    // Exports tidak boleh menggusur restore point otomatis.
    let cutoff = now_unix() - 30 * 24 * 60 * 60;
    let automatic = collect_snapshots(&root)?
        .into_iter()
        .filter(|snapshot| snapshot.source == "automatic")
        .collect::<Vec<_>>();
    let mut complete_index = 0;
    let mut incomplete_index = 0;
    let mut preserved_attachment_keys = std::collections::HashSet::new();
    for snapshot in automatic {
        let incomplete = snapshot.error_attachments > 0;
        let remove = if incomplete {
            incomplete_index += 1;
            // Retry error tidak boleh menumpuk tanpa batas, tetapi snapshot
            // incomplete terbaru tetap disimpan karena memuat data terbaru.
            incomplete_index > 5
        } else {
            complete_index += 1;
            // Kuota utama menghitung snapshot tanpa copy error. Snapshot yang
            // berisi attachment unik tetap dipertahankan di luar kuota supaya
            // penghapusan file di workspace tidak ikut menghapus satu-satunya
            // salinan recovery.
            complete_index > 42 || (complete_index > 5 && snapshot.created_at < cutoff)
        };
        let snapshot_path = Path::new(&snapshot.path);
        let copied_paths = snapshot_copied_attachment_keys(snapshot_path);
        let has_unique_attachment = copied_paths
            .iter()
            .any(|path| !preserved_attachment_keys.contains(path));
        if remove && !has_unique_attachment {
            let _ = fs::remove_file(snapshot_path);
            let _ = fs::remove_file(snapshot_manifest_path(snapshot_path));
            let _ = fs::remove_dir_all(snapshot_companion_path(snapshot_path));
        } else {
            preserved_attachment_keys.extend(copied_paths);
        }
    }
    Ok(target_path.display().to_string())
}

fn backup_destination_writable(root: &Path) -> bool {
    let directory = backup_directory(root);
    if fs::create_dir_all(&directory).is_err() {
        return false;
    }
    let probe = directory.join(format!(".write-probe-{}", now_unix()));
    let writable = fs::write(&probe, b"probe").is_ok();
    let _ = fs::remove_file(probe);
    writable
}

fn create_workspace_snapshot<R: Runtime>(app: &AppHandle<R>) -> Result<String, String> {
    let _guard = BACKUP_LOCK.lock().map_err(|error| error.to_string())?;
    create_workspace_snapshot_impl(app)
}

fn auto_backup_tick_impl<R: Runtime>(app: &AppHandle<R>) -> Result<bool, String> {
    let _guard = BACKUP_LOCK.lock().map_err(|error| error.to_string())?;
    let (root, connection) = open_workspace_database(app)?;
    let enabled = read_setting(&connection, "backup.auto_enabled")?
        .unwrap_or_else(|| "true".to_string())
        != "false";
    if !enabled {
        return Ok(false);
    }
    let latest_snapshot = collect_snapshots(&root)?
        .into_iter()
        .filter(|snapshot| snapshot.source == "automatic")
        .max_by_key(|snapshot| snapshot.created_at);
    let latest = latest_snapshot
        .as_ref()
        .map(|snapshot| snapshot.created_at)
        .unwrap_or(0);
    if now_unix() - latest < 15 * 60 {
        return Ok(false);
    }
    let fingerprint = workspace_fingerprint(&root, &connection)?;
    if latest > 0
        && fs::read_to_string(backup_state_path(&root))
            .map(|saved| saved == fingerprint)
            .unwrap_or(false)
    {
        let retry_copy_errors = latest_snapshot
            .as_ref()
            .map(|snapshot| {
                snapshot.error_attachments > 0
                    && now_unix() - snapshot.created_at >= 60 * 60
                    && backup_destination_writable(&root)
            })
            .unwrap_or(false);
        if !retry_copy_errors {
            return Ok(false);
        }
    }
    create_workspace_snapshot_impl(app)?;
    Ok(true)
}

#[tauri::command]
fn tick_workspace_auto_backup<R: Runtime>(app: AppHandle<R>) -> Result<bool, String> {
    auto_backup_tick_impl(&app)
}

#[tauri::command]
fn backup_workspace_now<R: Runtime>(app: AppHandle<R>) -> Result<String, String> {
    create_workspace_snapshot(&app)
}

#[tauri::command]
fn backup_safety_status<R: Runtime>(app: AppHandle<R>) -> Result<BackupSafetyStatus, String> {
    let root = workspace_root(&app)?;
    ensure_layout(&root)?;
    let snapshots = collect_snapshots(&root)?;
    let automatic: Vec<_> = snapshots
        .iter()
        .filter(|snapshot| snapshot.source == "automatic")
        .collect();
    let mut enabled = true;
    let mut integrity = "error".to_string();
    if let Ok((_, connection)) = open_workspace_database(&app) {
        enabled = read_setting(&connection, "backup.auto_enabled")?
            .unwrap_or_else(|| "true".to_string())
            != "false";
        integrity = connection
            .query_row("PRAGMA integrity_check", [], |row| row.get(0))
            .unwrap_or_else(|_| "error".to_string());
    }
    Ok(BackupSafetyStatus {
        enabled,
        last_backup_at: automatic.iter().map(|snapshot| snapshot.created_at).max(),
        retention_days: 30,
        snapshot_count: automatic.len() as i64,
        total_bytes: automatic.iter().map(|snapshot| snapshot.size_bytes).sum(),
        integrity,
    })
}

#[tauri::command]
fn set_auto_backup_enabled<R: Runtime>(
    app: AppHandle<R>,
    enabled: bool,
) -> Result<BackupSafetyStatus, String> {
    let (_, connection) = open_workspace_database(&app)?;
    write_setting(
        &connection,
        "backup.auto_enabled",
        if enabled { "true" } else { "false" },
    )?;
    backup_safety_status(app)
}

#[tauri::command]
fn list_workspace_snapshots<R: Runtime>(
    app: AppHandle<R>,
) -> Result<Vec<WorkspaceSnapshot>, String> {
    let root = workspace_root(&app)?;
    ensure_layout(&root)?;
    collect_snapshots(&root)
}

fn validate_workspace_db_path(root: &Path, path: &str) -> Result<PathBuf, String> {
    let canonical_root = fs::canonicalize(root).map_err(|error| error.to_string())?;
    let target = fs::canonicalize(path).map_err(|error| error.to_string())?;
    if !target.starts_with(&canonical_root) {
        return Err("Snapshot path is outside the workspace".to_string());
    }
    if target.extension().and_then(|value| value.to_str()) != Some("db") {
        return Err("Choose a workspace database snapshot".to_string());
    }
    Ok(target)
}

fn restore_workspace_backup_bytes(root: &Path, bytes: Vec<u8>) -> Result<String, String> {
    const MAX_BACKUP_BYTES: usize = 100 * 1024 * 1024;
    if bytes.len() > MAX_BACKUP_BYTES {
        return Err("Backup files larger than 100 MB are not supported".to_string());
    }
    ensure_layout(root)?;
    let stamp = now_unix();
    let base_name = format!("Restored-{stamp}");
    let mut restore_root = root.join(&base_name);
    let mut suffix = 1;
    while restore_root.exists() {
        restore_root = root.join(format!("{base_name}-{suffix}"));
        suffix += 1;
    }
    ensure_layout(&restore_root)?;
    let database = database_path(&restore_root);
    fs::write(&database, bytes).map_err(|error| error.to_string())?;
    let connection = match Connection::open(&database) {
        Ok(connection) => connection,
        Err(error) => {
            let _ = fs::remove_dir_all(&restore_root);
            return Err(error.to_string());
        }
    };
    let is_database: i64 = connection
        .query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'schema_migrations'",
            [],
            |row| row.get(0),
        )
        .map_err(|error| error.to_string())?;
    if is_database == 0 {
        drop(connection);
        let _ = fs::remove_dir_all(&restore_root);
        return Err("The selected file is not a Vestra workspace database".to_string());
    }
    let integrity: String = connection
        .query_row("PRAGMA integrity_check", [], |row| row.get(0))
        .map_err(|error| error.to_string())?;
    if integrity != "ok" {
        drop(connection);
        let _ = fs::remove_dir_all(&restore_root);
        return Err(format!("Restore integrity check failed: {integrity}"));
    }
    drop(connection);
    Ok(restore_root.display().to_string())
}

#[tauri::command]
fn restore_workspace_snapshot<R: Runtime>(
    app: AppHandle<R>,
    path: String,
) -> Result<String, String> {
    let root = workspace_root(&app)?;
    let target = validate_workspace_db_path(&root, &path)?;
    let bytes = fs::read(&target).map_err(|error| error.to_string())?;
    let restored = restore_workspace_backup_bytes(&root, bytes)?;
    let companion = snapshot_companion_path(&target);
    if companion.is_dir() {
        copy_directory_contents(&companion, Path::new(&restored))?;
    }
    Ok(restored)
}

#[tauri::command]
fn export_workspace_json<R: Runtime>(app: AppHandle<R>) -> Result<String, String> {
    let (root, connection) = open_workspace_database(&app)?;
    let mut note_stmt = connection
        .prepare(&format!(
            "SELECT {NOTE_COLS} FROM notes ORDER BY updated_at DESC"
        ))
        .map_err(|error| error.to_string())?;
    let notes = note_stmt
        .query_map([], map_note_row)
        .map_err(|error| error.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())?;
    let mut task_stmt = connection
        .prepare(&task_select(""))
        .map_err(|error| error.to_string())?;
    let tasks = task_stmt
        .query_map([], map_task_row)
        .map_err(|error| error.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())?;
    let projects = connection
        .prepare("SELECT id, name, description, status, color, updated_at FROM projects")
        .map_err(|error| error.to_string())?
        .query_map([], |row| {
            Ok(serde_json::json!({
                "id": row.get::<_, i64>(0)?,
                "name": row.get::<_, String>(1)?,
                "description": row.get::<_, String>(2)?,
                "status": row.get::<_, String>(3)?,
                "color": row.get::<_, String>(4)?,
                "updated_at": row.get::<_, i64>(5)?,
            }))
        })
        .map_err(|error| error.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())?;
    let payload = serde_json::json!({
        "format": "vestra-workspace-json-v1",
        "exported_at": now_unix(),
        "schema_version": SCHEMA_VERSION,
        "notes": notes,
        "tasks": tasks,
        "projects": projects,
    });
    let export_dir = root.join("Exports");
    fs::create_dir_all(&export_dir).map_err(|error| error.to_string())?;
    let target = export_dir.join(format!("workspace-{}.json", now_unix()));
    fs::write(
        &target,
        serde_json::to_string_pretty(&payload).map_err(|error| error.to_string())?,
    )
    .map_err(|error| error.to_string())?;
    Ok(target.display().to_string())
}

#[tauri::command]
fn export_notes_markdown_zip<R: Runtime>(app: AppHandle<R>) -> Result<String, String> {
    let (root, connection) = open_workspace_database(&app)?;
    let export_dir = root.join("Exports");
    fs::create_dir_all(&export_dir).map_err(|error| error.to_string())?;
    let target = export_dir.join(format!("notes-markdown-{}.zip", now_unix()));
    let file = fs::File::create(&target).map_err(|error| error.to_string())?;
    let mut zip = zip::ZipWriter::new(file);
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    let mut statement = connection
        .prepare(&format!(
            "SELECT {NOTE_COLS} FROM notes WHERE deleted_at IS NULL ORDER BY folder, title"
        ))
        .map_err(|error| error.to_string())?;
    let notes = statement
        .query_map([], map_note_row)
        .map_err(|error| error.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())?;
    for note in notes {
        let folder = safe_segment(&note.folder, "Notes");
        let title = safe_segment(&note.title, "Untitled");
        let path = format!("{folder}/{title}-{}.md", note.id);
        zip.start_file(path, options)
            .map_err(|error| error.to_string())?;
        let tags = if note.tags.trim().is_empty() {
            ""
        } else {
            note.tags.trim()
        };
        let content = format!(
            "# {}\n\n{}\n\n{}\n",
            note.title,
            if tags.is_empty() {
                String::new()
            } else {
                format!("Tags: {tags}\n")
            },
            note.body
        );
        zip.write_all(content.as_bytes())
            .map_err(|error| error.to_string())?;
    }
    zip.finish().map_err(|error| error.to_string())?;
    Ok(target.display().to_string())
}

#[tauri::command]
fn export_workspace_backup<R: Runtime>(app: AppHandle<R>) -> Result<String, String> {
    let (root, source) = open_workspace_database(&app)?;
    let export_dir = root.join("Exports");
    fs::create_dir_all(&export_dir).map_err(|error| error.to_string())?;
    let base_name = format!("workspace-{}", now_unix());
    let mut target_path = export_dir.join(format!("{base_name}.db"));
    let mut suffix = 1;
    while target_path.exists() {
        target_path = export_dir.join(format!("{base_name}-{suffix}.db"));
        suffix += 1;
    }
    write_database_backup(&source, &target_path)?;
    Ok(target_path.display().to_string())
}

#[tauri::command]
fn export_workspace_copy<R: Runtime>(app: AppHandle<R>) -> Result<String, String> {
    let (root, source) = open_workspace_database(&app)?;
    let export_dir = root.join("Exports");
    fs::create_dir_all(&export_dir).map_err(|error| error.to_string())?;
    let base_name = format!("Workspace-{}", now_unix());
    let mut copy_root = export_dir.join(&base_name);
    let mut suffix = 1;
    while copy_root.exists() {
        copy_root = export_dir.join(format!("{base_name}-{suffix}"));
        suffix += 1;
    }
    ensure_layout(&copy_root)?;
    let target_db = database_path(&copy_root);
    let mut target = match Connection::open(&target_db) {
        Ok(connection) => connection,
        Err(error) => {
            let _ = fs::remove_dir_all(&copy_root);
            return Err(error.to_string());
        }
    };
    {
        let backup = Backup::new(&source, &mut target).map_err(|error| error.to_string())?;
        backup
            .run_to_completion(100, std::time::Duration::from_millis(10), None)
            .map_err(|error| error.to_string())?;
    }
    for history in [
        assistant_history_path(&root),
        assistant_history_temp_path(&assistant_history_path(&root)),
        assistant_history_backup_path(&assistant_history_path(&root)),
    ] {
        if !history.is_file() {
            continue;
        }
        let target_history = copy_root.join(".vestra").join(history.file_name().ok_or("Invalid assistant history name")?);
        if let Some(parent) = target_history.parent() {
            fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
        if let Err(error) = fs::copy(&history, &target_history) {
            let _ = fs::remove_dir_all(&copy_root);
            return Err(error.to_string());
        }
    }
    let files = source
        .prepare("SELECT relative_path FROM file_assets WHERE availability = 'available'")
        .map_err(|error| error.to_string())?
        .query_map([], |row| row.get::<_, String>(0))
        .map_err(|error| error.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())?;
    let mut manifest = String::from("{\n  \"format\": \"vestra-workspace-copy-v1\",\n  \"database\": \".vestra/workspace.db\",\n  \"files\": [\n");
    for (index, relative_path) in files.iter().enumerate() {
        let relative = Path::new(&relative_path);
        if relative.is_absolute()
            || relative
                .components()
                .any(|component| matches!(component, Component::ParentDir))
        {
            let _ = fs::remove_dir_all(&copy_root);
            return Err("Workspace file path is outside the export root".to_string());
        }
        let source_file = match file_asset_path(&root, relative_path) {
            Ok(path) => path,
            Err(error) => {
                let _ = fs::remove_dir_all(&copy_root);
                return Err(error);
            }
        };
        let target_file = copy_root.join(relative);
        if let Some(parent) = target_file.parent() {
            fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
        let size = match fs::metadata(&source_file) {
            Ok(metadata) => metadata.len(),
            Err(error) => {
                let _ = fs::remove_dir_all(&copy_root);
                return Err(error.to_string());
            }
        };
        if let Err(error) = fs::copy(&source_file, &target_file) {
            let _ = fs::remove_dir_all(&copy_root);
            return Err(error.to_string());
        }
        let copied_size = match fs::metadata(&target_file) {
            Ok(metadata) => metadata.len(),
            Err(error) => {
                let _ = fs::remove_dir_all(&copy_root);
                return Err(error.to_string());
            }
        };
        if copied_size != size {
            let _ = fs::remove_dir_all(&copy_root);
            return Err("Managed file changed while exporting workspace copy".to_string());
        }
        let checksum = match sha256_file(&target_file) {
            Ok(checksum) => checksum,
            Err(error) => {
                let _ = fs::remove_dir_all(&copy_root);
                return Err(error);
            }
        };
        let source_checksum = match sha256_file(&source_file) {
            Ok(checksum) => checksum,
            Err(error) => {
                let _ = fs::remove_dir_all(&copy_root);
                return Err(error);
            }
        };
        if checksum != source_checksum {
            let _ = fs::remove_dir_all(&copy_root);
            return Err("Managed file checksum changed while exporting workspace copy".to_string());
        }
        let escaped = relative_path.replace('\\', "/").replace('"', "\\\"");
        manifest.push_str(&format!(
            "    {{\"path\": \"{escaped}\", \"size\": {size}, \"sha256\": \"{checksum}\"}}{}\n",
            if index + 1 == files.len() { "" } else { "," }
        ));
    }
    manifest.push_str("  ]\n}\n");
    if let Err(error) = fs::write(copy_root.join("manifest.json"), manifest) {
        let _ = fs::remove_dir_all(&copy_root);
        return Err(error.to_string());
    }
    let integrity: String = target
        .query_row("PRAGMA integrity_check", [], |row| row.get(0))
        .map_err(|error| error.to_string())?;
    if integrity != "ok" {
        drop(target);
        let _ = fs::remove_dir_all(&copy_root);
        return Err(format!(
            "Workspace copy integrity check failed: {integrity}"
        ));
    }
    Ok(copy_root.display().to_string())
}

fn copy_portable_workspace_contents(source_database: &Path, restored_root: &Path) -> Result<(), String> {
    let Some(vestra_dir) = source_database.parent() else {
        return Ok(());
    };
    if vestra_dir.file_name().and_then(|name| name.to_str()) != Some(".vestra") {
        return Ok(());
    }
    let Some(source_root) = vestra_dir.parent() else {
        return Ok(());
    };

    // Hanya file yang memang tercatat sebagai managed asset yang disalin. Ini
    // menghindari recursive self-copy, backup nested yang membengkak, dan file
    // arbitrer di luar daftar workspace. Symlink tidak pernah diikuti.
    let connection = Connection::open(source_database).map_err(|error| error.to_string())?;
    let files = connection
        .prepare("SELECT relative_path FROM file_assets WHERE availability = 'available'")
        .map_err(|error| error.to_string())?
        .query_map([], |row| row.get::<_, String>(0))
        .map_err(|error| error.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())?;
    for relative_path in files {
        let relative = Path::new(&relative_path);
        let mut parts = relative.components();
        let valid_root = matches!(
            parts.next().and_then(|part| part.as_os_str().to_str()),
            Some("Notes" | "Projects" | "Files" | "Exports")
        );
        if !valid_root
            || relative.is_absolute()
            || relative
                .components()
                .any(|component| matches!(component, Component::ParentDir))
        {
            return Err("Workspace file path is outside the restore root".to_string());
        }
        let source_file = source_root.join(relative);
        let metadata = match fs::symlink_metadata(&source_file) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => return Err(error.to_string()),
        };
        if metadata.file_type().is_symlink() || !metadata.is_file() {
            continue;
        }
        // Parent directories can themselves be symlinks in a shared backup.
        // Canonicalize both sides and refuse anything that resolves outside
        // the selected workspace copy.
        let canonical_root = fs::canonicalize(source_root).map_err(|error| error.to_string())?;
        let canonical_file = match fs::canonicalize(&source_file) {
            Ok(path) => path,
            Err(error) => return Err(error.to_string()),
        };
        if !canonical_file.starts_with(&canonical_root) {
            continue;
        }
        let target_file = restored_root.join(relative);
        if let Some(parent) = target_file.parent() {
            fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
        fs::copy(&source_file, &target_file).map_err(|error| error.to_string())?;
    }

    for history in [
        assistant_history_path(source_root),
        assistant_history_temp_path(&assistant_history_path(source_root)),
        assistant_history_backup_path(&assistant_history_path(source_root)),
    ] {
        if !history.is_file() {
            continue;
        }
        let target_history = restored_root.join(".vestra").join(history.file_name().ok_or("Invalid assistant history name")?);
        if let Some(parent) = target_history.parent() {
            fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
        fs::copy(&history, &target_history).map_err(|error| error.to_string())?;
    }
    Ok(())
}

/// Restore backup yang dipilih lewat dialog OS. Berbeda dengan input file web,
/// path aslinya terlihat di sini sehingga workspace copy portable juga membawa
/// lampiran dan riwayat Assistant. Workspace aktif tidak pernah ditimpa.
#[tauri::command]
async fn restore_workspace_backup_file<R: Runtime>(app: AppHandle<R>) -> Result<String, String> {
    let Some(source) = pick_paths(&app, false).into_iter().next() else {
        return Ok(String::new());
    };
    if source.extension().and_then(|value| value.to_str()) != Some("db") {
        return Err("Choose a Vestra workspace database (.db)".to_string());
    }
    let root = workspace_root(&app)?;
    let bytes = fs::read(&source).map_err(|error| error.to_string())?;
    let restored = restore_workspace_backup_bytes(&root, bytes)?;
    copy_portable_workspace_contents(&source, Path::new(&restored))?;
    Ok(restored)
}

#[tauri::command]
fn check_workspace_integrity<R: Runtime>(app: AppHandle<R>) -> Result<String, String> {
    let (_, connection) = open_workspace_database(&app)?;
    let result: String = connection
        .query_row("PRAGMA integrity_check", [], |row| row.get(0))
        .map_err(|error| error.to_string())?;
    if result == "ok" {
        Ok(result)
    } else {
        Err(format!("Workspace integrity check failed: {result}"))
    }
}

#[tauri::command]
fn restore_workspace_backup<R: Runtime>(
    app: AppHandle<R>,
    bytes: Vec<u8>,
) -> Result<String, String> {
    let root = workspace_root(&app)?;
    restore_workspace_backup_bytes(&root, bytes)
}

/// `canonicalize` di Windows menghasilkan awalan `\\?\` yang ditolak Explorer
/// dan membingungkan saat ditampilkan.
fn display_path(path: &Path) -> String {
    let text = path.display().to_string();
    match text.strip_prefix(r"\\?\UNC\") {
        Some(rest) => format!(r"\\{rest}"),
        None => text.strip_prefix(r"\\?\").unwrap_or(&text).to_string(),
    }
}

/// Membuka file atau folder dengan aplikasi bawaan sistem operasi.
fn open_in_os(target: &Path) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        // Selalu dikutip: Explorer memecah path tanpa kutip pada koma.
        Command::new("explorer.exe")
            .raw_arg(format!("\"{}\"", display_path(target)))
            .spawn()
            .map_err(|error| error.to_string())?;
    }
    #[cfg(target_os = "macos")]
    Command::new("open")
        .arg(target)
        .spawn()
        .map_err(|error| error.to_string())?;
    #[cfg(all(unix, not(target_os = "macos")))]
    Command::new("xdg-open")
        .arg(target)
        .spawn()
        .map_err(|error| error.to_string())?;
    Ok(())
}

fn file_asset_path(root: &Path, relative_path: &str) -> Result<PathBuf, String> {
    let relative = Path::new(relative_path);
    if relative.is_absolute()
        || relative
            .components()
            .any(|component| matches!(component, Component::ParentDir))
    {
        return Err("File path is outside the workspace".to_string());
    }
    let canonical_root = fs::canonicalize(root).map_err(|error| error.to_string())?;
    let target =
        fs::canonicalize(canonical_root.join(relative)).map_err(|error| error.to_string())?;
    if !target.starts_with(&canonical_root) {
        return Err("File path is outside the workspace".to_string());
    }
    Ok(target)
}

#[tauri::command]
fn bootstrap_workspace<R: Runtime>(app: AppHandle<R>) -> Result<WorkspaceStatus, String> {
    let (root, connection) = open_workspace_database(&app)?;
    let database = database_path(&root);
    Ok(WorkspaceStatus {
        custom_root: default_workspace_root(&app)
            .map(|default| default != root)
            .unwrap_or(false),
        root: root.display().to_string(),
        database: database.display().to_string(),
        folders: ["Notes", "Projects", "Files", "Exports"]
            .into_iter()
            .map(String::from)
            .collect(),
        schema_version: SCHEMA_VERSION,
        has_provider: has_provider(&connection)?,
    })
}

const CANVAS_COLS: &str = "id, kind, x, y, w, h, text, color, from_id, to_id, updated_at";

fn map_canvas_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<CanvasItem> {
    Ok(CanvasItem {
        id: row.get(0)?,
        kind: row.get(1)?,
        x: row.get(2)?,
        y: row.get(3)?,
        w: row.get(4)?,
        h: row.get(5)?,
        text: row.get(6)?,
        color: row.get(7)?,
        from_id: row.get(8)?,
        to_id: row.get(9)?,
        updated_at: row.get(10)?,
    })
}

fn valid_canvas_kind(kind: &str) -> bool {
    matches!(
        kind,
        "sticky" | "frame" | "task" | "connector" | "stroke" | "shape" | "text" | "component"
    )
}

#[tauri::command]
fn list_canvas_items<R: Runtime>(
    app: AppHandle<R>,
    canvas_id: Option<i64>,
) -> Result<Vec<CanvasItem>, String> {
    let (_, connection) = open_workspace_database(&app)?;
    let mut statement = connection
        .prepare(&format!(
            "SELECT {CANVAS_COLS} FROM canvas_items WHERE canvas_id = ?1 ORDER BY id ASC"
        ))
        .map_err(|error| error.to_string())?;
    let rows = statement
        .query_map(params![canvas_id.unwrap_or(1)], map_canvas_row)
        .map_err(|error| error.to_string())?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())
}

#[tauri::command]
fn create_canvas_item<R: Runtime>(
    app: AppHandle<R>,
    kind: String,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    text: String,
    color: String,
    from_id: Option<i64>,
    to_id: Option<i64>,
    canvas_id: Option<i64>,
) -> Result<CanvasItem, String> {
    if !valid_canvas_kind(&kind) {
        return Err("Unknown canvas item kind".to_string());
    }
    if kind == "connector" && (from_id.is_none() || to_id.is_none() || from_id == to_id) {
        return Err("A connector needs two different endpoints".to_string());
    }
    let (_, connection) = open_workspace_database(&app)?;
    let updated_at = now_unix();
    connection
        .execute(
            "INSERT INTO canvas_items(kind, x, y, w, h, text, color, from_id, to_id, updated_at, canvas_id) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            params![kind, x, y, w, h, text, color, from_id, to_id, updated_at, canvas_id.unwrap_or(1)],
        )
        .map_err(|error| error.to_string())?;
    let id = connection.last_insert_rowid();
    connection
        .query_row(
            &format!("SELECT {CANVAS_COLS} FROM canvas_items WHERE id = ?1"),
            params![id],
            map_canvas_row,
        )
        .map_err(|error| error.to_string())
}

#[tauri::command]
fn update_canvas_item<R: Runtime>(
    app: AppHandle<R>,
    item_id: i64,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    text: String,
    color: String,
) -> Result<CanvasItem, String> {
    let (_, connection) = open_workspace_database(&app)?;
    let changed = connection
        .execute(
            "UPDATE canvas_items SET x = ?1, y = ?2, w = ?3, h = ?4, text = ?5, color = ?6, updated_at = ?7 WHERE id = ?8",
            params![x, y, w, h, text, color, now_unix(), item_id],
        )
        .map_err(|error| error.to_string())?;
    if changed == 0 {
        return Err("Canvas item not found".to_string());
    }
    connection
        .query_row(
            &format!("SELECT {CANVAS_COLS} FROM canvas_items WHERE id = ?1"),
            params![item_id],
            map_canvas_row,
        )
        .map_err(|error| error.to_string())
}

#[derive(Debug, Serialize)]
pub struct Canvas {
    pub id: i64,
    pub name: String,
    pub items: i64,
}

fn clean_canvas_name(name: &str) -> Result<String, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Canvas name cannot be empty".to_string());
    }
    Ok(name.chars().take(80).collect())
}

#[tauri::command]
fn list_canvases<R: Runtime>(app: AppHandle<R>) -> Result<Vec<Canvas>, String> {
    let (_, connection) = open_workspace_database(&app)?;
    let mut statement = connection
        .prepare(
            "SELECT c.id, c.name, (SELECT COUNT(*) FROM canvas_items i WHERE i.canvas_id = c.id AND i.kind != 'connector')
             FROM canvases c ORDER BY c.id ASC",
        )
        .map_err(|error| error.to_string())?;
    let rows = statement
        .query_map([], |row| {
            Ok(Canvas {
                id: row.get(0)?,
                name: row.get(1)?,
                items: row.get(2)?,
            })
        })
        .map_err(|error| error.to_string())?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())
}

#[tauri::command]
fn create_canvas<R: Runtime>(app: AppHandle<R>, name: String) -> Result<Canvas, String> {
    let name = clean_canvas_name(&name)?;
    let (_, connection) = open_workspace_database(&app)?;
    connection
        .execute(
            "INSERT INTO canvases(name, created_at) VALUES (?1, ?2)",
            params![name, now_unix()],
        )
        .map_err(|error| error.to_string())?;
    Ok(Canvas {
        id: connection.last_insert_rowid(),
        name,
        items: 0,
    })
}

#[tauri::command]
fn rename_canvas<R: Runtime>(
    app: AppHandle<R>,
    canvas_id: i64,
    name: String,
) -> Result<(), String> {
    let name = clean_canvas_name(&name)?;
    let (_, connection) = open_workspace_database(&app)?;
    let changed = connection
        .execute(
            "UPDATE canvases SET name = ?1 WHERE id = ?2",
            params![name, canvas_id],
        )
        .map_err(|error| error.to_string())?;
    if changed == 0 {
        return Err("Canvas not found".to_string());
    }
    Ok(())
}

/// Menghapus canvas beserta isinya. Canvas pertama tidak bisa dihapus supaya
/// selalu ada satu canvas.
#[tauri::command]
fn delete_canvas<R: Runtime>(app: AppHandle<R>, canvas_id: i64) -> Result<(), String> {
    if canvas_id == 1 {
        return Err("The main canvas cannot be deleted".to_string());
    }
    let (_, mut connection) = open_workspace_database(&app)?;
    let transaction = connection
        .transaction()
        .map_err(|error| error.to_string())?;
    transaction
        .execute(
            "DELETE FROM canvas_items WHERE canvas_id = ?1",
            params![canvas_id],
        )
        .map_err(|error| error.to_string())?;
    let changed = transaction
        .execute("DELETE FROM canvases WHERE id = ?1", params![canvas_id])
        .map_err(|error| error.to_string())?;
    if changed == 0 {
        return Err("Canvas not found".to_string());
    }
    transaction.commit().map_err(|error| error.to_string())
}

#[tauri::command]
fn delete_canvas_item<R: Runtime>(app: AppHandle<R>, item_id: i64) -> Result<(), String> {
    let (_, connection) = open_workspace_database(&app)?;
    let changed = connection
        .execute("DELETE FROM canvas_items WHERE id = ?1", params![item_id])
        .map_err(|error| error.to_string())?;
    if changed == 0 {
        return Err("Canvas item not found".to_string());
    }
    Ok(())
}

#[tauri::command]
fn list_notes<R: Runtime>(app: AppHandle<R>) -> Result<Vec<Note>, String> {
    list_notes_where(&app, "deleted_at IS NULL")
}

/// Note di Sampah. Tetap tersimpan sampai user menghapus permanen secara eksplisit.
#[tauri::command]
fn list_trashed_notes<R: Runtime>(app: AppHandle<R>) -> Result<Vec<Note>, String> {
    list_notes_where(&app, "deleted_at IS NOT NULL")
}

fn list_notes_where<R: Runtime>(app: &AppHandle<R>, filter: &str) -> Result<Vec<Note>, String> {
    let (_, connection) = open_workspace_database(app)?;
    let mut statement = connection
        .prepare(&format!(
            "SELECT {NOTE_COLS} FROM notes WHERE {filter} ORDER BY updated_at DESC, id DESC"
        ))
        .map_err(|error| error.to_string())?;
    let rows = statement
        .query_map([], map_note_row)
        .map_err(|error| error.to_string())?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())
}

#[tauri::command]
fn create_note<R: Runtime>(
    app: AppHandle<R>,
    title: String,
    folder: String,
    tags: String,
    body: String,
    parent_id: Option<i64>,
    project_id: Option<i64>,
) -> Result<Note, String> {
    let title = title.trim().to_string();
    if title.is_empty() {
        return Err("A note needs a title".to_string());
    }

    let (_, connection) = open_workspace_database(&app)?;
    let folder = if folder.trim().is_empty() {
        "Inbox"
    } else {
        folder.trim()
    };
    let tags = tags.trim();
    connection
        .execute(
            "INSERT INTO notes(title, folder, tags, body, updated_at, parent_id, project_id) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![title, folder, tags, body, now_unix(), parent_id, project_id],
        )
        .map_err(|error| error.to_string())?;
    get_note(&connection, connection.last_insert_rowid())
}

fn record_note_version(connection: &Connection, note_id: i64, force: bool) -> Result<(), String> {
    let note = get_note(connection, note_id)?;
    let latest = connection
        .query_row(
            "SELECT title, body, created_at FROM note_versions WHERE note_id = ?1 ORDER BY created_at DESC, id DESC LIMIT 1",
            params![note_id],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, i64>(2)?,
                ))
            },
        )
        .optional()
        .map_err(|error| error.to_string())?;
    if !force {
        if let Some((title, body, created_at)) = latest {
            let unchanged = title == note.title && body == note.body;
            // Autosave berjalan sangat sering; satu snapshot per menit cukup
            // untuk undo historis tanpa membuat database membengkak.
            if unchanged || now_unix() - created_at < 60 {
                return Ok(());
            }
        }
    }
    connection
        .execute(
            "INSERT INTO note_versions(note_id, title, folder, tags, body, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![note_id, note.title, note.folder, note.tags, note.body, now_unix()],
        )
        .map_err(|error| error.to_string())?;
    connection
        .execute(
            "DELETE FROM note_versions WHERE note_id = ?1 AND id NOT IN (SELECT id FROM note_versions WHERE note_id = ?1 ORDER BY created_at DESC, id DESC LIMIT 30)",
            params![note_id],
        )
        .map_err(|error| error.to_string())?;
    Ok(())
}

#[tauri::command]
fn update_note<R: Runtime>(
    app: AppHandle<R>,
    note_id: i64,
    title: String,
    folder: String,
    tags: String,
    body: String,
) -> Result<Note, String> {
    let title = title.trim().to_string();
    if title.is_empty() {
        return Err("A note needs a title".to_string());
    }
    let folder = if folder.trim().is_empty() {
        "Inbox".to_string()
    } else {
        folder.trim().to_string()
    };
    let tags = tags.trim().to_string();
    let (_, mut connection) = open_workspace_database(&app)?;
    {
        let transaction = connection
            .transaction()
            .map_err(|error| error.to_string())?;
        if let Ok(existing) = get_note(&transaction, note_id) {
            if existing.title != title || existing.body != body {
                record_note_version(&transaction, note_id, false)?;
            }
        }
        let changed = transaction
            .execute(
                "UPDATE notes SET title = ?1, folder = ?2, tags = ?3, body = ?4, updated_at = ?5 WHERE id = ?6",
                params![title, folder, tags, body, now_unix(), note_id],
            )
            .map_err(|error| error.to_string())?;
        if changed == 0 {
            return Err("Note not found".to_string());
        }
        transaction.commit().map_err(|error| error.to_string())?;
    }
    get_note(&connection, note_id)
}

#[tauri::command]
fn list_note_versions<R: Runtime>(
    app: AppHandle<R>,
    note_id: i64,
) -> Result<Vec<NoteVersion>, String> {
    let (_, connection) = open_workspace_database(&app)?;
    let mut statement = connection
        .prepare(
            "SELECT id, note_id, title, created_at, length(body), substr(replace(body, char(10), ' '), 1, 160) FROM note_versions WHERE note_id = ?1 ORDER BY created_at DESC, id DESC LIMIT 30",
        )
        .map_err(|error| error.to_string())?;
    let rows = statement
        .query_map(params![note_id], |row| {
            Ok(NoteVersion {
                id: row.get(0)?,
                note_id: row.get(1)?,
                title: row.get(2)?,
                created_at: row.get(3)?,
                size_bytes: row.get(4)?,
                preview: row.get(5)?,
            })
        })
        .map_err(|error| error.to_string())?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())
}

#[tauri::command]
fn restore_note_version<R: Runtime>(
    app: AppHandle<R>,
    note_id: i64,
    version_id: i64,
) -> Result<Note, String> {
    let (_, connection) = open_workspace_database(&app)?;
    let (title, folder, tags, body) = connection
        .query_row(
            "SELECT title, folder, tags, body FROM note_versions WHERE id = ?1 AND note_id = ?2",
            params![version_id, note_id],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                ))
            },
        )
        .map_err(|_| "Note version not found".to_string())?;
    // Snapshot kondisi saat ini dulu supaya restore sendiri bisa di-undo.
    record_note_version(&connection, note_id, true)?;
    connection
        .execute(
            "UPDATE notes SET title = ?1, folder = ?2, tags = ?3, body = ?4, updated_at = ?5 WHERE id = ?6",
            params![title, folder, tags, body, now_unix(), note_id],
        )
        .map_err(|error| error.to_string())?;
    get_note(&connection, note_id)
}

#[tauri::command]
fn set_note_project<R: Runtime>(
    app: AppHandle<R>,
    note_id: i64,
    project_id: Option<i64>,
) -> Result<Note, String> {
    let (_, connection) = open_workspace_database(&app)?;
    if let Some(project_id) = project_id {
        let exists: bool = connection
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM projects WHERE id = ?1)",
                params![project_id],
                |row| row.get(0),
            )
            .map_err(|error| error.to_string())?;
        if !exists {
            return Err("Project not found".to_string());
        }
    }
    let changed = connection
        .execute(
            "UPDATE notes SET project_id = ?1, updated_at = ?2 WHERE id = ?3",
            params![project_id, now_unix(), note_id],
        )
        .map_err(|error| error.to_string())?;
    if changed == 0 {
        return Err("Note not found".to_string());
    }
    get_note(&connection, note_id)
}

/// Ubah induk dan/atau status favorit tanpa menyentuh isi note.
#[tauri::command]
fn set_note_meta<R: Runtime>(
    app: AppHandle<R>,
    note_id: i64,
    parent_id: Option<i64>,
    favorite: bool,
) -> Result<Note, String> {
    let (_, connection) = open_workspace_database(&app)?;
    // Cegah siklus: induk baru tidak boleh note itu sendiri atau turunannya.
    let mut cursor = parent_id;
    let mut depth = 0;
    while let Some(current) = cursor {
        if current == note_id {
            return Err("A note cannot be nested inside itself".to_string());
        }
        depth += 1;
        if depth > 64 {
            return Err("Note nesting is too deep".to_string());
        }
        cursor = connection
            .query_row(
                "SELECT parent_id FROM notes WHERE id = ?1",
                params![current],
                |row| row.get::<_, Option<i64>>(0),
            )
            .optional()
            .map_err(|error| error.to_string())?
            .ok_or_else(|| "Parent note not found".to_string())?;
    }
    let changed = connection
        .execute(
            "UPDATE notes SET parent_id = ?1, favorite = ?2 WHERE id = ?3",
            params![parent_id, favorite as i64, note_id],
        )
        .map_err(|error| error.to_string())?;
    if changed == 0 {
        return Err("Note not found".to_string());
    }
    get_note(&connection, note_id)
}

#[tauri::command]
fn archive_note<R: Runtime>(app: AppHandle<R>, note_id: i64) -> Result<Note, String> {
    let (_, connection) = open_workspace_database(&app)?;
    connection
        .execute(
            "UPDATE notes SET folder = 'Archive', updated_at = ?1 WHERE id = ?2",
            params![now_unix(), note_id],
        )
        .map_err(|error| error.to_string())?;
    get_note(&connection, note_id)
}

#[tauri::command]
fn convert_note_to_task<R: Runtime>(app: AppHandle<R>, note_id: i64) -> Result<Task, String> {
    let (_, connection) = open_workspace_database(&app)?;
    if let Some(existing) = connection
        .query_row(
            "SELECT id FROM tasks WHERE source_note_id = ?1 ORDER BY id LIMIT 1",
            params![note_id],
            |row| row.get::<_, i64>(0),
        )
        .optional()
        .map_err(|error| error.to_string())?
    {
        return connection
            .query_row(&task_select("id = ?1"), params![existing], map_task_row)
            .map_err(|error| error.to_string());
    }
    let (title, body): (String, String) = connection
        .query_row(
            "SELECT title, body FROM notes WHERE id = ?1",
            params![note_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .map_err(|error| error.to_string())?;
    let now = now_unix();
    connection
        .execute("INSERT INTO tasks(title, description, status, priority, needs_triage, source_note_id, created_at, updated_at) VALUES (?1, ?2, 'todo', 'medium', 1, ?3, ?4, ?4)", params![title, body, note_id, now])
        .map_err(|error| error.to_string())?;
    let task_id = connection.last_insert_rowid();
    connection
        .query_row(&task_select("id = ?1"), params![task_id], map_task_row)
        .map_err(|error| error.to_string())
}

/// Memindahkan note ke Sampah. Isi note tidak dihapus; lihat `purge_note`.
#[tauri::command]
fn delete_note<R: Runtime>(app: AppHandle<R>, note_id: i64) -> Result<(), String> {
    let (_, connection) = open_workspace_database(&app)?;
    let changed = connection
        .execute(
            "UPDATE notes SET deleted_at = ?1 WHERE id = ?2 AND deleted_at IS NULL",
            params![now_unix(), note_id],
        )
        .map_err(|error| error.to_string())?;
    if changed == 0 {
        return Err("Note not found".to_string());
    }
    Ok(())
}

#[tauri::command]
fn restore_note<R: Runtime>(app: AppHandle<R>, note_id: i64) -> Result<Note, String> {
    let (_, connection) = open_workspace_database(&app)?;
    let changed = connection
        .execute(
            "UPDATE notes SET deleted_at = NULL, updated_at = ?1 WHERE id = ?2",
            params![now_unix(), note_id],
        )
        .map_err(|error| error.to_string())?;
    if changed == 0 {
        return Err("Note not found".to_string());
    }
    get_note(&connection, note_id)
}

fn immediate_write<T>(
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

fn purge_note_row(connection: &Connection, note_id: i64) -> Result<(), String> {
    let trashed: bool = connection
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM notes WHERE id = ?1 AND deleted_at IS NOT NULL)",
            params![note_id],
            |row| row.get(0),
        )
        .map_err(|error| error.to_string())?;
    if !trashed {
        return Err("Only notes in the trash can be deleted permanently".to_string());
    }
    connection
        .execute(
            "UPDATE notes SET parent_id = NULL WHERE parent_id = ?1",
            params![note_id],
        )
        .map_err(|error| error.to_string())?;
    connection
        .execute(
            "DELETE FROM notes WHERE id = ?1 AND deleted_at IS NOT NULL",
            params![note_id],
        )
        .map_err(|error| error.to_string())?;
    Ok(())
}

/// Hapus permanen. Hanya berlaku untuk note yang sudah ada di Sampah.
#[tauri::command]
fn purge_note<R: Runtime>(app: AppHandle<R>, note_id: i64) -> Result<(), String> {
    let (_, connection) = open_workspace_database(&app)?;
    immediate_write(&connection, |connection| purge_note_row(connection, note_id))
}

#[tauri::command]
fn list_projects<R: Runtime>(app: AppHandle<R>) -> Result<Vec<Project>, String> {
    let (_, connection) = open_workspace_database(&app)?;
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

#[tauri::command]
fn create_project<R: Runtime>(
    app: AppHandle<R>,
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
    let (_, connection) = open_workspace_database(&app)?;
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

#[tauri::command]
fn update_project<R: Runtime>(
    app: AppHandle<R>,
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
    let (_, connection) = open_workspace_database(&app)?;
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

#[tauri::command]
fn set_project_status<R: Runtime>(
    app: AppHandle<R>,
    project_id: i64,
    status: String,
) -> Result<(), String> {
    if !matches!(status.as_str(), "planned" | "active" | "paused" | "done") {
        return Err("Unknown project status".to_string());
    }
    let (_, connection) = open_workspace_database(&app)?;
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

#[tauri::command]
fn archive_project<R: Runtime>(app: AppHandle<R>, project_id: i64) -> Result<Project, String> {
    let (_, connection) = open_workspace_database(&app)?;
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

#[tauri::command]
fn list_tasks<R: Runtime>(app: AppHandle<R>) -> Result<Vec<Task>, String> {
    let (_, connection) = open_workspace_database(&app)?;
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

#[tauri::command]
fn list_trashed_tasks<R: Runtime>(app: AppHandle<R>) -> Result<Vec<Task>, String> {
    let (_, connection) = open_workspace_database(&app)?;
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

#[tauri::command]
fn create_task<R: Runtime>(
    app: AppHandle<R>,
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
    let (_, mut connection) = open_workspace_database(&app)?;
    let id = {
        let transaction = connection
            .transaction()
            .map_err(|error| error.to_string())?;
        transaction
            .execute(
                "INSERT INTO tasks(title, description, status, priority, project_id, sprint_id, needs_triage, created_at, updated_at) VALUES (?1, ?2, 'todo', ?3, ?4, ?5, 1, ?6, ?6)",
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

#[tauri::command]
fn create_capture_task<R: Runtime>(
    app: AppHandle<R>,
    title: String,
    priority: String,
    due_date: Option<i64>,
    recurrence: String,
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
    let (_, mut connection) = open_workspace_database(&app)?;
    let id = {
        let transaction = connection
            .transaction()
            .map_err(|error| error.to_string())?;
        transaction
            .execute(
                "INSERT INTO tasks(title, description, status, priority, recurrence, recurrence_anchor, needs_triage, created_at, updated_at, due_date) VALUES (?1, '', 'todo', ?2, ?3, CASE WHEN ?3 = '' THEN NULL ELSE COALESCE(?4, ?5) END, 1, ?5, ?5, ?4)",
                params![title, priority, recurrence, due_date, updated_at],
            )
            .map_err(|error| error.to_string())?;
        let id = transaction.last_insert_rowid();
        add_task_activity(&transaction, id, "Task created")?;
        transaction.commit().map_err(|error| error.to_string())?;
        id
    };
    get_task(&connection, id)
}

#[tauri::command]
fn update_task<R: Runtime>(
    app: AppHandle<R>,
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
    let (_, connection) = open_workspace_database(&app)?;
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

fn transition_allowed(current: &str, next: &str) -> bool {
    match current {
        "todo" => matches!(next, "in_progress" | "done" | "cancelled"),
        "in_progress" => matches!(next, "blocked" | "done" | "cancelled"),
        "blocked" => matches!(next, "in_progress" | "todo" | "done" | "cancelled"),
        "done" => next == "todo",
        "cancelled" => next == "todo",
        _ => false,
    }
}

fn normalized_recurrence(value: &str) -> Result<String, String> {
    let recurrence = value.trim().to_lowercase();
    match recurrence.as_str() {
        "" | "daily" | "weekdays" | "weekly" | "monthly" => Ok(recurrence),
        _ => Err("Unsupported recurrence".to_string()),
    }
}

fn parse_dependencies(value: &str) -> Vec<i64> {
    value
        .split(',')
        .filter_map(|part| part.trim().parse::<i64>().ok())
        .collect()
}

fn dependency_chain_reaches(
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

fn normalize_dependency_ids(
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

fn local_datetime(timestamp: i64) -> Option<DateTime<Local>> {
    DateTime::from_timestamp(timestamp, 0).map(|value| value.with_timezone(&Local))
}

fn local_from_naive(naive: chrono::NaiveDateTime) -> Option<DateTime<Local>> {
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

fn add_days_local(timestamp: i64, days: u64) -> Option<i64> {
    let local = local_datetime(timestamp)?;
    let date = local
        .date_naive()
        .checked_add_days(chrono::Days::new(days))?;
    let naive = date.and_time(local.time());
    Some(local_from_naive(naive)?.timestamp())
}

fn last_day_of_month(year: i32, month: u32) -> Option<u32> {
    let (next_year, next_month) = if month == 12 {
        (year + 1, 1)
    } else {
        (year, month + 1)
    };
    NaiveDate::from_ymd_opt(next_year, next_month, 1)?
        .pred_opt()
        .map(|date| date.day())
}

fn add_months_local(timestamp: i64, months: i64) -> Option<i64> {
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

fn add_recurrence(timestamp: i64, recurrence: &str) -> Option<i64> {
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

fn next_monthly_occurrence(anchor: i64, current_due: i64) -> Option<i64> {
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

fn spawn_recurring_task(connection: &Connection, task_id: i64) -> Result<(), String> {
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
            "INSERT INTO tasks(title, description, status, priority, project_id, sprint_id, parent_id, recurrence, depends_on, custom_fields, recurring_parent_id, recurrence_anchor, needs_triage, created_at, updated_at, due_date, start_date) VALUES (?1, ?2, 'todo', ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, 0, ?12, ?12, ?13, ?14)",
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
                next_start
            ],
        )
        .map_err(|error| error.to_string())?;
    Ok(())
}

#[tauri::command]
fn create_subtask<R: Runtime>(
    app: AppHandle<R>,
    parent_id: i64,
    title: String,
) -> Result<Task, String> {
    let title = title.trim().to_string();
    if title.is_empty() {
        return Err("A subtask needs a title".to_string());
    }
    let (_, connection) = open_workspace_database(&app)?;
    let parent = get_task(&connection, parent_id)?;
    if parent.parent_id.is_some() {
        return Err("Subtasks can only be one level deep".to_string());
    }
    let timestamp = now_unix();
    connection
        .execute(
            "INSERT INTO tasks(title, description, status, priority, project_id, sprint_id, parent_id, needs_triage, created_at, updated_at) VALUES (?1, '', 'todo', ?2, ?3, ?4, ?5, 0, ?6, ?6)",
            params![title, parent.priority, parent.project_id, parent.sprint_id, parent_id, timestamp],
        )
        .map_err(|error| error.to_string())?;
    let id = connection.last_insert_rowid();
    add_task_activity(&connection, parent_id, format!("Subtask added: {title}"))?;
    get_task(&connection, id)
}

#[tauri::command]
fn list_task_comments<R: Runtime>(
    app: AppHandle<R>,
    task_id: i64,
) -> Result<Vec<TaskComment>, String> {
    let (_, connection) = open_workspace_database(&app)?;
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

#[tauri::command]
fn add_task_comment<R: Runtime>(
    app: AppHandle<R>,
    task_id: i64,
    body: String,
) -> Result<TaskComment, String> {
    let body = body.trim().to_string();
    if body.is_empty() {
        return Err("A comment needs text".to_string());
    }
    if body.chars().count() > 4000 {
        return Err("A comment is limited to 4000 characters".to_string());
    }
    let (_, connection) = open_workspace_database(&app)?;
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

#[tauri::command]
fn set_task_recurrence<R: Runtime>(
    app: AppHandle<R>,
    task_id: i64,
    recurrence: String,
) -> Result<Task, String> {
    let recurrence = normalized_recurrence(&recurrence)?;
    let (_, connection) = open_workspace_database(&app)?;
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

#[tauri::command]
fn set_task_dependencies<R: Runtime>(
    app: AppHandle<R>,
    task_id: i64,
    depends_on: Vec<i64>,
) -> Result<Task, String> {
    let (_, connection) = open_workspace_database(&app)?;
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

#[tauri::command]
fn set_task_custom_fields<R: Runtime>(
    app: AppHandle<R>,
    task_id: i64,
    custom_fields: String,
) -> Result<Task, String> {
    let value: serde_json::Value = serde_json::from_str(&custom_fields)
        .map_err(|_| "Custom fields must be valid JSON".to_string())?;
    if !value.is_object() {
        return Err("Custom fields must be a JSON object".to_string());
    }
    let (_, connection) = open_workspace_database(&app)?;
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

#[tauri::command]
fn restore_task_state<R: Runtime>(
    app: AppHandle<R>,
    task_id: i64,
    status: String,
    completed_at: Option<i64>,
) -> Result<Task, String> {
    if !matches!(
        status.as_str(),
        "todo" | "in_progress" | "blocked" | "done" | "cancelled"
    ) {
        return Err("Unsupported task status".to_string());
    }
    let (_, mut connection) = open_workspace_database(&app)?;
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
                        "UPDATE tasks SET status = 'cancelled', updated_at = ?1 WHERE recurring_parent_id = ?2 AND status = 'todo' AND created_at >= ?3 AND updated_at = created_at",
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

#[tauri::command]
fn set_task_status<R: Runtime>(
    app: AppHandle<R>,
    task_id: i64,
    next_status: String,
) -> Result<Task, String> {
    let next_status = next_status.trim().to_string();
    let (_, mut connection) = open_workspace_database(&app)?;
    {
        let transaction = connection
            .transaction()
            .map_err(|error| error.to_string())?;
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
            "todo" | "in_progress" | "blocked" | "done" | "cancelled"
        ) {
            return Err("Unsupported task status".to_string());
        }
        // Status yang sama bukan transisi: tanpa penjaga ini completed_at
        // task yang sudah done tertimpa seolah-olah selesai hari ini.
        if current_status == next_status {
            let task = transaction
                .query_row(&task_select("id = ?1"), params![task_id], map_task_row)
                .map_err(|error| error.to_string())?;
            transaction.commit().map_err(|error| error.to_string())?;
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
            &transaction,
            task_id,
            format!("Status changed from {current_status} to {next_status}"),
        )?;
        if next_status == "done" {
            spawn_recurring_task(&transaction, task_id)?;
        }
        transaction.commit().map_err(|error| error.to_string())?;
    }
    connection
        .query_row(&task_select("id = ?1"), params![task_id], map_task_row)
        .map_err(|error| error.to_string())
}

#[tauri::command]
fn set_task_sprint<R: Runtime>(
    app: AppHandle<R>,
    task_id: i64,
    sprint_id: Option<i64>,
) -> Result<Task, String> {
    let (_, connection) = open_workspace_database(&app)?;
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

#[tauri::command]
fn triage_task<R: Runtime>(
    app: AppHandle<R>,
    task_id: i64,
    project_id: Option<i64>,
    sprint_id: Option<i64>,
    owner: Option<String>,
    due_date: Option<i64>,
) -> Result<Task, String> {
    let (_, connection) = open_workspace_database(&app)?;
    connection
        .execute(
            "UPDATE tasks SET project_id = ?1, sprint_id = ?2, needs_triage = 0, owner = COALESCE(?3, owner), due_date = COALESCE(?4, due_date), updated_at = ?5 WHERE id = ?6",
            params![project_id, sprint_id, owner, due_date, now_unix(), task_id],
        )
        .map_err(|error| error.to_string())?;
    get_task(&connection, task_id)
}

#[tauri::command]
fn archive_task<R: Runtime>(app: AppHandle<R>, task_id: i64) -> Result<Task, String> {
    let (_, connection) = open_workspace_database(&app)?;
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

#[tauri::command]
fn dismiss_task<R: Runtime>(app: AppHandle<R>, task_id: i64) -> Result<Task, String> {
    let (_, connection) = open_workspace_database(&app)?;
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

#[tauri::command]
fn restore_task<R: Runtime>(app: AppHandle<R>, task_id: i64) -> Result<Task, String> {
    let (_, connection) = open_workspace_database(&app)?;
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

#[tauri::command]
fn delete_task<R: Runtime>(app: AppHandle<R>, task_id: i64) -> Result<(), String> {
    let (_, connection) = open_workspace_database(&app)?;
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

fn purge_task_row(connection: &Connection, task_id: i64) -> Result<(), String> {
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

#[tauri::command]
fn purge_task<R: Runtime>(app: AppHandle<R>, task_id: i64) -> Result<(), String> {
    let (_, connection) = open_workspace_database(&app)?;
    immediate_write(&connection, |connection| purge_task_row(connection, task_id))
}

fn purge_expired_trash(connection: &Connection) -> Result<(), String> {
    let cutoff = now_unix() - 3 * 24 * 60 * 60;
    let note_ids = connection
        .prepare("SELECT id FROM notes WHERE deleted_at IS NOT NULL AND deleted_at <= ?1")
        .map_err(|error| error.to_string())?
        .query_map(params![cutoff], |row| row.get::<_, i64>(0))
        .map_err(|error| error.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())?;
    let task_ids = connection
        .prepare("SELECT id FROM tasks WHERE deleted_at IS NOT NULL AND deleted_at <= ?1")
        .map_err(|error| error.to_string())?
        .query_map(params![cutoff], |row| row.get::<_, i64>(0))
        .map_err(|error| error.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())?;
    if note_ids.is_empty() && task_ids.is_empty() {
        return Ok(());
    }
    immediate_write(connection, |connection| {
        for note_id in note_ids {
            let still_expired: bool = connection
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM notes WHERE id = ?1 AND deleted_at IS NOT NULL AND deleted_at <= ?2)",
                    params![note_id, cutoff],
                    |row| row.get(0),
                )
                .map_err(|error| error.to_string())?;
            if still_expired {
                purge_note_row(connection, note_id)?;
            }
        }
        for task_id in task_ids {
            let still_expired: bool = connection
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM tasks WHERE id = ?1 AND deleted_at IS NOT NULL AND deleted_at <= ?2)",
                    params![task_id, cutoff],
                    |row| row.get(0),
                )
                .map_err(|error| error.to_string())?;
            if still_expired {
                purge_task_row(connection, task_id)?;
            }
        }
        Ok(())
    })
}

#[tauri::command]
fn list_sprints<R: Runtime>(app: AppHandle<R>) -> Result<Vec<Sprint>, String> {
    let (_, connection) = open_workspace_database(&app)?;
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

#[tauri::command]
fn set_sprint_dates<R: Runtime>(
    app: AppHandle<R>,
    sprint_id: i64,
    starts_at: Option<i64>,
    ends_at: Option<i64>,
) -> Result<Sprint, String> {
    if let (Some(start), Some(end)) = (starts_at, ends_at) {
        if end < start {
            return Err("Sprint end must not be before its start".to_string());
        }
    }
    let (_, connection) = open_workspace_database(&app)?;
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

#[tauri::command]
fn list_focus_sessions<R: Runtime>(app: AppHandle<R>) -> Result<Vec<FocusSession>, String> {
    let (_, connection) = open_workspace_database(&app)?;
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

#[tauri::command]
fn add_focus_session<R: Runtime>(
    app: AppHandle<R>,
    task_id: Option<i64>,
    started_at: i64,
    seconds: i64,
) -> Result<FocusSession, String> {
    if seconds <= 0 || seconds > 24 * 3600 {
        return Err("Focus session length is out of range".to_string());
    }
    let (_, connection) = open_workspace_database(&app)?;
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

#[tauri::command]
fn create_sprint<R: Runtime>(
    app: AppHandle<R>,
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
    let (_, connection) = open_workspace_database(&app)?;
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

#[tauri::command]
fn list_file_assets<R: Runtime>(app: AppHandle<R>) -> Result<Vec<FileAsset>, String> {
    let (root, connection) = open_workspace_database(&app)?;
    let mut statement = connection
        .prepare(&format!(
            "SELECT {FILE_COLS} FROM file_assets ORDER BY updated_at DESC, id DESC"
        ))
        .map_err(|error| error.to_string())?;
    let rows = statement
        .query_map([], |row| map_file_row(&root, row))
        .map_err(|error| error.to_string())?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())
}

#[tauri::command]
fn preview_file_asset<R: Runtime>(app: AppHandle<R>, file_id: i64) -> Result<FilePreview, String> {
    const MAX_PREVIEW_BYTES: usize = 256 * 1024;
    let (root, connection) = open_workspace_database(&app)?;
    let (name, relative_path, mime_type): (String, String, String) = connection
        .query_row(
            "SELECT name, relative_path, mime_type FROM file_assets WHERE id = ?1",
            params![file_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .map_err(|error| error.to_string())?;
    let target = file_asset_path(&root, &relative_path)?;
    const MAX_IMAGE_BYTES: u64 = 8 * 1024 * 1024;
    let image_mime = mime_for(&name);
    if image_mime.starts_with("image/") {
        let size = fs::metadata(&target)
            .map_err(|error| error.to_string())?
            .len();
        let data_url = (size <= MAX_IMAGE_BYTES)
            .then(|| fs::read(&target).ok())
            .flatten()
            .map(|bytes| format!("data:{image_mime};base64,{}", base64(&bytes)));
        return Ok(FilePreview {
            id: file_id,
            name,
            relative_path,
            mime_type,
            text: None,
            truncated: false,
            message: if data_url.is_some() {
                String::new()
            } else {
                "This image is too large to preview. Use Open file.".to_string()
            },
            data_url,
        });
    }
    let extension = target
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let is_text = mime_type.starts_with("text/")
        || matches!(
            extension.as_str(),
            "csv" | "json" | "log" | "md" | "markdown" | "txt"
        );
    if !is_text {
        return Ok(FilePreview {
            id: file_id,
            name,
            relative_path,
            mime_type,
            text: None,
            truncated: false,
            message: "No preview for this format. Use Open file.".to_string(),
            data_url: None,
        });
    }
    // Hanya bagian awal yang dibaca; file besar tidak dimuat seluruhnya.
    let size = fs::metadata(&target)
        .map_err(|error| error.to_string())?
        .len();
    let mut bytes = Vec::new();
    fs::File::open(&target)
        .map_err(|error| error.to_string())?
        .take(MAX_PREVIEW_BYTES as u64)
        .read_to_end(&mut bytes)
        .map_err(|error| error.to_string())?;
    let truncated = size > MAX_PREVIEW_BYTES as u64;
    let text = String::from_utf8_lossy(&bytes).to_string();
    Ok(FilePreview {
        id: file_id,
        name,
        relative_path,
        mime_type,
        text: Some(text),
        truncated,
        message: if truncated {
            "Text preview truncated to 256 KB.".to_string()
        } else {
            "Text preview loaded from the local workspace.".to_string()
        },
        data_url: None,
    })
}

#[tauri::command]
fn open_file_asset<R: Runtime>(app: AppHandle<R>, file_id: i64) -> Result<String, String> {
    let (root, connection) = open_workspace_database(&app)?;
    let relative_path: String = connection
        .query_row(
            "SELECT relative_path FROM file_assets WHERE id = ?1",
            params![file_id],
            |row| row.get(0),
        )
        .map_err(|error| error.to_string())?;
    let target = file_asset_path(&root, &relative_path)?;
    open_in_os(&target)?;
    Ok(display_path(&target))
}

/// Membuka folder tempat file berada dan menyorot file itu.
#[tauri::command]
fn reveal_file_asset<R: Runtime>(app: AppHandle<R>, file_id: i64) -> Result<String, String> {
    let (root, connection) = open_workspace_database(&app)?;
    let relative_path: String = connection
        .query_row(
            "SELECT relative_path FROM file_assets WHERE id = ?1",
            params![file_id],
            |row| row.get(0),
        )
        .map_err(|error| error.to_string())?;
    let target = file_asset_path(&root, &relative_path)?;
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        // Explorer membaca "/select," dan path sebagai satu argumen mentah.
        Command::new("explorer.exe")
            .raw_arg(format!("/select,\"{}\"", display_path(&target)))
            .spawn()
            .map_err(|error| error.to_string())?;
    }
    #[cfg(target_os = "macos")]
    Command::new("open")
        .arg("-R")
        .arg(&target)
        .spawn()
        .map_err(|error| error.to_string())?;
    #[cfg(all(unix, not(target_os = "macos")))]
    open_in_os(target.parent().unwrap_or(&root))?;
    Ok(display_path(&target))
}

#[tauri::command]
fn register_file_asset<R: Runtime>(
    app: AppHandle<R>,
    source_path: String,
    folder: String,
) -> Result<FileAsset, String> {
    let trimmed = source_path.trim();
    if trimmed.starts_with("//") || trimmed.starts_with(r"\\") {
        return Err(
            "Network paths are not supported. Copy the file to this device first.".to_string(),
        );
    }
    let source = PathBuf::from(trimmed);
    let metadata = fs::metadata(&source).map_err(|error| error.to_string())?;
    if !metadata.is_file() {
        return Err("The selected path is not a file".to_string());
    }
    let (root, connection) = open_workspace_database(&app)?;
    let folder = workspace_file_folder(&folder);
    copy_into_workspace(&root, &connection, &source, &folder, FileOwner::default())
}

#[tauri::command]
fn import_file_bytes<R: Runtime>(
    app: AppHandle<R>,
    name: String,
    mime_type: String,
    bytes: Vec<u8>,
    folder: String,
    project_id: Option<i64>,
    sprint_id: Option<i64>,
) -> Result<FileAsset, String> {
    const MAX_FILE_BYTES: usize = 50 * 1024 * 1024;
    if bytes.len() > MAX_FILE_BYTES {
        return Err("Dropped files are limited to 50 MB. Use Add files instead.".to_string());
    }
    let (root, connection) = open_workspace_database(&app)?;
    let folder = workspace_file_folder(&folder);
    let name = safe_segment(&name, "file");
    let target_folder = root.join(&folder);
    fs::create_dir_all(&target_folder).map_err(|error| error.to_string())?;
    let target = unique_target(&target_folder, &name);
    fs::write(&target, &bytes).map_err(|error| error.to_string())?;
    let mime_type = match mime_type.trim() {
        "" => mime_for(&name),
        value => value.to_string(),
    };
    record_file(
        &root,
        &connection,
        &target,
        &mime_type,
        FileOwner {
            project_id,
            sprint_id,
        },
    )
}

/// Menulis teks ke clipboard OS. WebView2/Windows kadang menolak
/// `navigator.clipboard` untuk window desktop, jadi copy-note memakai backend.
#[tauri::command]
fn copy_text(text: String) -> Result<(), String> {
    // X11/Wayland mengosongkan clipboard saat ownership dilepas. Proses Vestra
    // memang tetap hidup, tetapi object Clipboard yang drop tetap melepas
    // ownership; thread ini menunggu sampai user menyalin hal lain.
    #[cfg(target_os = "linux")]
    {
        std::thread::spawn(move || {
            use arboard::SetExtLinux;
            if let Ok(mut clipboard) = arboard::Clipboard::new() {
                let _ = clipboard.set().wait().text(text);
            }
        });
        return Ok(());
    }
    #[cfg(not(target_os = "linux"))]
    {
        let mut clipboard = arboard::Clipboard::new().map_err(|error| error.to_string())?;
        clipboard.set_text(text).map_err(|error| error.to_string())
    }
}

/// Gambar di clipboard sistem sebagai PNG. WebView tidak selalu menyerahkan
/// gambar lewat event paste (WebKitGTK tidak), jadi ini jalur cadangannya.
fn clipboard_png() -> Result<Option<Vec<u8>>, String> {
    let mut clipboard = arboard::Clipboard::new().map_err(|error| error.to_string())?;
    // Clipboard kosong atau berisi jenis lain bukan galat bagi pengguna:
    // artinya memang tidak ada gambar untuk ditempel.
    let Ok(image) = clipboard.get_image() else {
        return Ok(None);
    };
    let mut bytes = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut bytes, image.width as u32, image.height as u32);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().map_err(|error| error.to_string())?;
        writer
            .write_image_data(&image.bytes)
            .map_err(|error| error.to_string())?;
    }
    Ok(Some(bytes))
}

/// Membaca gambar clipboard sebagai PNG untuk lampiran Assistant tanpa menyimpannya dulu.
#[tauri::command]
fn read_clipboard_image() -> Result<Option<Vec<u8>>, String> {
    clipboard_png()
}

/// Menyimpan gambar clipboard ke Files; `None` bila clipboard tidak berisi gambar.
#[tauri::command]
async fn import_clipboard_image<R: Runtime>(
    app: AppHandle<R>,
    name: String,
    folder: String,
) -> Result<Option<FileAsset>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let Some(bytes) = clipboard_png()? else {
            return Ok(None);
        };
        import_file_bytes(
            app,
            name,
            "image/png".to_string(),
            bytes,
            folder,
            None,
            None,
        )
        .map(Some)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
fn get_provider_settings<R: Runtime>(
    app: AppHandle<R>,
) -> Result<Option<ProviderSettings>, String> {
    let (_, connection) = open_workspace_database(&app)?;
    let Some(kind) = read_setting(&connection, "provider.kind")? else {
        return Ok(None);
    };
    Ok(Some(ProviderSettings {
        kind,
        name: read_setting(&connection, "provider.name")?.unwrap_or_default(),
        model: read_setting(&connection, "provider.model")?.unwrap_or_default(),
        url: read_setting(&connection, "provider.url")?.unwrap_or_default(),
    }))
}

#[tauri::command]
fn save_provider_settings<R: Runtime>(
    app: AppHandle<R>,
    kind: String,
    name: String,
    model: String,
    url: String,
) -> Result<ProviderSettings, String> {
    if !matches!(kind.trim(), "openai" | "anthropic" | "google" | "ollama") {
        return Err("Unsupported provider type".to_string());
    }
    let settings = ProviderSettings {
        kind: kind.trim().to_string(),
        name: name.trim().to_string(),
        model: model.trim().to_string(),
        url: url.trim().to_string(),
    };
    let (_, connection) = open_workspace_database(&app)?;
    let updated_at = now_unix();
    for (key, value) in [
        ("provider.kind", settings.kind.as_str()),
        ("provider.name", settings.name.as_str()),
        ("provider.model", settings.model.as_str()),
        ("provider.url", settings.url.as_str()),
    ] {
        connection
            .execute(
                "INSERT INTO settings(key, value, updated_at) VALUES (?1, ?2, ?3) ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
                params![key, value, updated_at],
            )
            .map_err(|error| error.to_string())?;
    }
    Ok(settings)
}

#[tauri::command]
fn get_assistant_project_memory<R: Runtime>(app: AppHandle<R>) -> Result<String, String> {
    let (_, connection) = open_workspace_database(&app)?;
    Ok(read_setting(&connection, "assistant.project_memory")?.unwrap_or_default())
}

#[tauri::command]
fn save_assistant_project_memory<R: Runtime>(
    app: AppHandle<R>,
    value: String,
) -> Result<(), String> {
    if value.len() > 200_000 {
        return Err("Assistant memory is too large".to_string());
    }
    let (_, connection) = open_workspace_database(&app)?;
    write_setting(&connection, "assistant.project_memory", &value)
}

#[tauri::command]
fn search_workspace<R: Runtime>(
    app: AppHandle<R>,
    query: String,
) -> Result<Vec<SearchHit>, String> {
    let query = query.trim();
    if query.is_empty() {
        return Ok(Vec::new());
    }
    let pattern = format!("%{query}%");
    let (_, connection) = open_workspace_database(&app)?;
    let mut hits = Vec::new();
    let mut notes = connection
        .prepare("SELECT id, title, substr(body, 1, 180) FROM notes WHERE deleted_at IS NULL AND (title LIKE ?1 OR body LIKE ?1 OR tags LIKE ?1) ORDER BY updated_at DESC LIMIT 20")
        .map_err(|error| error.to_string())?;
    let note_rows = notes
        .query_map(params![pattern.as_str()], |row| {
            Ok(SearchHit {
                entity_type: "note".to_string(),
                id: row.get(0)?,
                title: row.get(1)?,
                snippet: row.get(2)?,
            })
        })
        .map_err(|error| error.to_string())?;
    hits.extend(
        note_rows
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| error.to_string())?,
    );
    let mut tasks = connection
        .prepare("SELECT id, title, substr(description, 1, 180) FROM tasks WHERE deleted_at IS NULL AND (title LIKE ?1 OR description LIKE ?1) ORDER BY updated_at DESC LIMIT 20")
        .map_err(|error| error.to_string())?;
    let task_rows = tasks
        .query_map(params![pattern.as_str()], |row| {
            Ok(SearchHit {
                entity_type: "task".to_string(),
                id: row.get(0)?,
                title: row.get(1)?,
                snippet: row.get(2)?,
            })
        })
        .map_err(|error| error.to_string())?;
    hits.extend(
        task_rows
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| error.to_string())?,
    );
    let file_rows: Vec<(i64, String, String)> = {
        let mut files = connection
            .prepare("SELECT id, name, relative_path FROM file_assets ORDER BY updated_at DESC LIMIT 100")
            .map_err(|error| error.to_string())?;
        let rows = files
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
            .map_err(|error| error.to_string())?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|error| error.to_string())?
    };
    let query_lower = query.to_ascii_lowercase();
    for (id, name, relative_path) in file_rows {
        let name_match = name.to_ascii_lowercase().contains(&query_lower)
            || relative_path.to_ascii_lowercase().contains(&query_lower);
        let content_match = if name_match {
            None
        } else {
            let path = file_asset_path(&workspace_root(&app)?, &relative_path).ok();
            path.and_then(|path| fs::read(path).ok())
                .map(|bytes| {
                    String::from_utf8_lossy(&bytes[..bytes.len().min(1024 * 1024)])
                        .to_ascii_lowercase()
                })
                .filter(|content| content.contains(&query_lower))
        };
        if name_match || content_match.is_some() {
            hits.push(SearchHit {
                entity_type: "file".to_string(),
                id,
                title: name,
                snippet: if name_match {
                    relative_path
                } else {
                    "Match found in local file content".to_string()
                },
            });
        }
        if hits.iter().filter(|hit| hit.entity_type == "file").count() >= 20 {
            break;
        }
    }
    let mut projects = connection
        .prepare("SELECT id, name, description FROM projects WHERE name LIKE ?1 OR description LIKE ?1 ORDER BY updated_at DESC LIMIT 20")
        .map_err(|error| error.to_string())?;
    let project_rows = projects
        .query_map(params![pattern.as_str()], |row| {
            Ok(SearchHit {
                entity_type: "project".to_string(),
                id: row.get(0)?,
                title: row.get(1)?,
                snippet: row.get(2)?,
            })
        })
        .map_err(|error| error.to_string())?;
    hits.extend(
        project_rows
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| error.to_string())?,
    );
    Ok(hits)
}

/// Satu sumber daftar perintah IPC. Dipakai aplikasi dan integration test,
/// jadi command yang diuji sama persis dengan yang berjalan di produksi.
fn app_builder<R: Runtime>(builder: tauri::Builder<R>) -> tauri::Builder<R> {
    builder.invoke_handler(tauri::generate_handler![
        bootstrap_workspace,
        list_canvas_items,
        create_canvas_item,
        update_canvas_item,
        delete_canvas_item,
        list_canvases,
        create_canvas,
        rename_canvas,
        delete_canvas,
        list_notes,
        create_note,
        update_note,
        list_note_versions,
        restore_note_version,
        archive_note,
        convert_note_to_task,
        delete_note,
        list_trashed_notes,
        set_note_meta,
        set_note_project,
        restore_note,
        purge_note,
        delete_task,
        purge_task,
        set_sprint_dates,
        list_focus_sessions,
        add_focus_session,
        list_projects,
        create_project,
        update_project,
        archive_project,
        list_tasks,
        list_trashed_tasks,
        create_task,
        create_capture_task,
        create_subtask,
        list_task_comments,
        add_task_comment,
        set_task_recurrence,
        set_task_dependencies,
        set_task_custom_fields,
        restore_task_state,
        set_task_status,
        set_task_sprint,
        triage_task,
        update_task,
        archive_task,
        dismiss_task,
        restore_task,
        list_sprints,
        create_sprint,
        list_file_assets,
        register_file_asset,
        import_file_bytes,
        read_clipboard_image,
        import_clipboard_image,
        copy_text,
        add_files,
        add_paths,
        add_folder,
        list_file_folders,
        create_file_folder,
        delete_file_asset,
        move_file_asset,
        set_project_status,
        preview_file_asset,
        open_file_asset,
        reveal_file_asset,
        open_workspace_folder,
        read_assistant_history,
        write_assistant_history,
        export_workspace_backup,
        export_notes_markdown_zip,
        export_workspace_json,
        restore_workspace_snapshot,
        list_workspace_snapshots,
        set_auto_backup_enabled,
        backup_safety_status,
        backup_workspace_now,
        tick_workspace_auto_backup,
        docx::export_docx,
        docx::export_image,
        docx::extract_docx_text,
        docx::extract_pdf_text,
        docx::read_local_document,
        export_workspace_copy,
        move_workspace,
        check_workspace_integrity,
        restore_workspace_backup,
        restore_workspace_backup_file,
        ai::ai_connections,
        ai::ai_save_key,
        ai::ai_delete_key,
        ai::ai_custom_save_key,
        ai::ai_custom_key,
        ai::ai_custom_delete_key,
        ai::ai_custom_models,
        ai::ai_ask,
        ai::ai_prewarm,
        ai::ai_install,
        ai::ai_login,
        ai::ai_cancel_login,
        ai::ai_finish_sign_in,
        ai::ai_sign_in_waiting,
        ai::ai_sign_in_prompt,
        ai::ai_deliver_auth_redirect,
        ai::ai_status,
        ai::ai_usage,
        get_provider_settings,
        save_provider_settings,
        get_assistant_project_memory,
        save_assistant_project_memory,
        search_workspace,
        integrations::media_now_playing,
        integrations::media_control,
        integrations::web_search,
        integrations::github_search,
        github_skills::download_github_skill_files,
        integrations::open_external,
        autostart::get_autostart,
        autostart::set_autostart,
        show_main_window,
        ensure_notch_window,
        toggle_notch_window,
        updater::check_update,
        updater::download_update,
        updater::launch_update,
        integrations::fetch_lyrics,
        integrations::fetch_weather,
        integrations::session_locked,
        resize_notch,
        system::system_status,
        quit_app
    ])
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    app_builder(tauri::Builder::default())
        // Vestra yang sudah jalan (mis. hanya Notch setelah login) dipakai
        // lagi; membuka app untuk kedua kalinya hanya memunculkan jendelanya.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            // Membuat webview dari callback sinkron bisa macet di Windows
            // (WebView2), jadi dikerjakan di thread lain.
            let app = app.clone();
            std::thread::spawn(move || {
                let _ = show_main(&app);
            });
        }))
        .plugin(tauri_plugin_dialog::init())
        // Jendela utama yang tidak sedang dipakai melepas memorinya.
        .on_window_event(|window, event| {
            if window.label() == "notch" {
                // X di taskbar/window manager tidak boleh menghancurkan Notch:
                // window ini singleton dan dibuat ulang hanya saat app restart.
                if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                    api.prevent_close();
                    let _ = window.hide();
                    NOTCH_VISIBLE.store(false, Ordering::SeqCst);
                }
                return;
            }
            if window.label() != "main" {
                return;
            }
            if let tauri::WindowEvent::Focused(focused) = event {
                if let Some(main) = window.app_handle().get_webview_window("main") {
                    set_memory_low(&main, !focused);
                }
            }
        })
        .setup(|app| {
            let open_item = MenuItem::with_id(app, "open", "Open Vestra", true, None::<&str>)?;
            let quit_item = MenuItem::with_id(app, "quit", "Quit Vestra", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&open_item, &quit_item])?;
            let mut tray = TrayIconBuilder::new()
                .menu(&menu)
                .show_menu_on_left_click(false)
                .tooltip("Vestra")
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "open" => {
                        let app = app.clone();
                        std::thread::spawn(move || {
                            let _ = show_main(&app);
                        });
                    }
                    "quit" => {
                        let _ = app.emit("vestra:quit-requested", ());
                    }
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if matches!(
                        event,
                        TrayIconEvent::Click {
                            button: MouseButton::Left,
                            ..
                        }
                    ) {
                        let app = tray.app_handle().clone();
                        std::thread::spawn(move || {
                            let _ = show_main(&app);
                        });
                    }
                });
            if let Some(icon) = app.default_window_icon() {
                tray = tray.icon(icon.clone());
            }
            let _tray = tray.build(app)?;

            create_notch_window(app.handle())?;
            autostart::enable_once(app.handle());
            system::watch_levels(app.handle().clone());
            let backup_app = app.handle().clone();
            std::thread::spawn(move || loop {
                if let Ok((_, connection)) = open_workspace_database(&backup_app) {
                    let _ = purge_expired_trash(&connection);
                }
                std::thread::sleep(std::time::Duration::from_secs(5 * 60));
            });
            if let Some(window) = app.get_webview_window("main") {
                let _ = fit_and_center(&window);
                // Saat dijalankan Windows ketika login, hanya Notch yang tampil.
                if !autostart::launched_at_login() {
                    let _ = window.show();
                }
            }
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running Vestra");
}

#[tauri::command]
fn quit_app<R: Runtime>(app: AppHandle<R>) {
    app.exit(0);
}

/// Memunculkan jendela utama; dibuat ulang dari konfigurasi kalau sudah ditutup.
fn show_main<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<()> {
    let window = match app.get_webview_window("main") {
        Some(window) => window,
        None => {
            let Some(config) = app
                .config()
                .app
                .windows
                .iter()
                .find(|window| window.label == "main")
                .cloned()
            else {
                return Ok(());
            };
            let window = tauri::WebviewWindowBuilder::from_config(app, &config)?.build()?;
            let _ = fit_and_center(&window);
            window
        }
    };
    window.show()?;
    window.unminimize()?;
    window.set_focus()
}

// `async` supaya tidak jalan di thread utama: membuat webview dari command
// sinkron macet di Windows (WebView2).
#[tauri::command]
async fn show_main_window<R: Runtime>(app: AppHandle<R>) -> Result<(), String> {
    show_main(&app).map_err(|error| error.to_string())
}

/// Jendela utama dibuka di tengah layar dan diperkecil kalau layarnya lebih
/// kecil dari ukuran bawaan, supaya tidak ada bagian yang keluar layar.
fn fit_and_center<R: Runtime>(window: &tauri::WebviewWindow<R>) -> tauri::Result<()> {
    use tauri::PhysicalSize;

    let Some(monitor) = window.current_monitor()?.or(window.primary_monitor()?) else {
        return window.center();
    };
    let area = monitor.work_area();
    let size = window.outer_size()?;
    let width = size.width.min(area.size.width.saturating_sub(48));
    let height = size.height.min(area.size.height.saturating_sub(48));
    if width != size.width || height != size.height {
        window.set_size(PhysicalSize::new(width, height))?;
    }
    window.center()
}

/// Notch bergaya Dynamic Island: jendela transparan tanpa dekorasi di tengah atas.
/// Dibuat dari Rust supaya posisinya selalu dihitung dari ukuran monitor aktif.
fn resize_notch_window<R: Runtime>(
    window: &tauri::WebviewWindow<R>,
    width: f64,
    height: f64,
) -> Result<(), String> {
    // GTK mengunci ukuran jendela non-resizable lewat min=max dan menerapkan
    // resize secara asinkron, jadi di Linux jendela dibiarkan resizable dan
    // ukurannya dipaku lewat batas min/max.
    #[cfg(target_os = "linux")]
    {
        let size = tauri::LogicalSize::new(width, height);
        window
            .set_resizable(true)
            .map_err(|error| error.to_string())?;
        window
            .set_min_size(Some(tauri::LogicalSize::new(1.0, 1.0)))
            .map_err(|error| error.to_string())?;
        window
            .set_max_size(Some(size))
            .map_err(|error| error.to_string())?;
        window.set_size(size).map_err(|error| error.to_string())?;
        window
            .set_min_size(Some(size))
            .map_err(|error| error.to_string())?;
    }
    #[cfg(not(target_os = "linux"))]
    window
        .set_size(tauri::LogicalSize::new(width, height))
        .map_err(|error| error.to_string())?;
    if let Some(monitor) = window
        .current_monitor()
        .map_err(|error| error.to_string())?
    {
        let scale = monitor.scale_factor();
        let physical_width = (width * scale).round() as i32;
        let monitor_size = monitor.size();
        let monitor_position = monitor.position();
        let x = monitor_position.x + ((monitor_size.width as i32 - physical_width) / 2);
        window
            .set_position(PhysicalPosition::new(x, monitor_position.y))
            .map_err(|error| error.to_string())?;
    }
    Ok(())
}

#[tauri::command]
fn resize_notch<R: Runtime>(app: AppHandle<R>, width: f64, height: f64) -> Result<(), String> {
    let window = app
        .get_webview_window("notch")
        .ok_or_else(|| "Notch window tidak ditemukan".to_string())?;
    resize_notch_window(&window, width, height)
}

/// Status otoritatif toggle user/OS untuk Notch. Jangan memakai isVisible:
/// WebView2 dapat melaporkan status basi setelah hide/show, sedangkan event
/// close window manager diintersep dan ikut memutakhirkan flag ini.
static NOTCH_VISIBLE: AtomicBool = AtomicBool::new(true);

fn show_notch<R: Runtime>(window: &tauri::WebviewWindow<R>) -> Result<(), String> {
    let size = window.inner_size().map_err(|error| error.to_string())?;
    let scale = window.scale_factor().map_err(|error| error.to_string())?;
    let width = size.width as f64 / scale;
    let height = size.height as f64 / scale;
    window.unminimize().map_err(|error| error.to_string())?;
    window
        .set_always_on_top(true)
        .map_err(|error| error.to_string())?;
    window
        .set_skip_taskbar(true)
        .map_err(|error| error.to_string())?;
    resize_notch_window(window, width, height)?;
    window.show().map_err(|error| error.to_string())?;
    // Windows membuat ulang tombol taskbar saat jendela hidden ditampilkan;
    // karena itu skip-taskbar harus dipasang lagi setelah show, bukan hanya
    // sebelumnya.
    window
        .set_skip_taskbar(true)
        .map_err(|error| error.to_string())?;
    // Beberapa window manager menaruh ulang posisi setelah show; paku lagi.
    resize_notch_window(window, width, height)?;
    let _ = window.set_focus();
    Ok(())
}

/// Toggle Notch dari jendela utama. State disimpan di backend supaya restart,
/// close lewat taskbar/window manager, dan show dari toolbar tidak keliru
/// mengulang aksi yang sama.
#[tauri::command]
async fn toggle_notch_window<R: Runtime>(app: AppHandle<R>) -> Result<String, String> {
    if app.get_webview_window("notch").is_none() {
        create_notch_window(&app).map_err(|error| error.to_string())?;
    }
    let window = app
        .get_webview_window("notch")
        .ok_or_else(|| "Notch window tidak ditemukan".to_string())?;
    if NOTCH_VISIBLE.load(Ordering::SeqCst) {
        window.hide().map_err(|error| error.to_string())?;
        NOTCH_VISIBLE.store(false, Ordering::SeqCst);
        Ok("hidden".to_string())
    } else {
        show_notch(&window)?;
        NOTCH_VISIBLE.store(true, Ordering::SeqCst);
        Ok("shown".to_string())
    }
}

/// Memastikan Notch ada lagi walau window manager sempat menghancurkannya.
#[tauri::command]
async fn ensure_notch_window<R: Runtime>(app: AppHandle<R>) -> Result<(), String> {
    create_notch_window(&app).map_err(|error| error.to_string())
}

/// Meminta WebView2 menekan pemakaian memori saat jendelanya sedang tidak
/// dipakai (`low`), dan kembali normal saat dipakai lagi.
#[cfg(windows)]
fn set_memory_low<R: Runtime>(window: &tauri::WebviewWindow<R>, low: bool) {
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        ICoreWebView2_19, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW,
        COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL,
    };
    use windows::core::Interface;

    let _ = window.with_webview(move |webview| unsafe {
        let Ok(core) = webview.controller().CoreWebView2() else {
            return;
        };
        // WebView2 lama tidak punya antarmuka ini; dibiarkan apa adanya.
        if let Ok(core) = core.cast::<ICoreWebView2_19>() {
            let _ = core.SetMemoryUsageTargetLevel(if low {
                COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW
            } else {
                COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL
            });
        }
    });
}

#[cfg(not(windows))]
fn set_memory_low<R: Runtime>(_window: &tauri::WebviewWindow<R>, _low: bool) {}

fn create_notch_window<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<()> {
    use tauri::{PhysicalPosition, WebviewUrl, WebviewWindowBuilder};

    if app.get_webview_window("notch").is_some() {
        return Ok(());
    }

    let window = WebviewWindowBuilder::new(app, "notch", WebviewUrl::App("notch.html".into()))
        .title("Vestra Notch")
        .inner_size(148.0, 36.0)
        .decorations(false)
        .transparent(true)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(false)
        .maximizable(false)
        .minimizable(false)
        .shadow(false)
        .focused(false)
        .visible(true)
        .build()?;
    let _ = window.set_skip_taskbar(true);

    window.center()?;
    if let Some(monitor) = window.current_monitor()? {
        let position = monitor.position();
        let scale = monitor.scale_factor();
        let width = (148.0 * scale) as i32;
        let x = position.x + ((monitor.size().width as i32 - width) / 2).max(0);
        let y = position.y;
        window.set_position(PhysicalPosition::new(x, y))?;
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{
        display_path, now_unix, safe_segment, sha256_file, transition_allowed,
        workspace_file_folder,
    };
    use std::fs;
    use std::path::Path;

    #[test]
    fn safe_segment_rejects_path_traversal_characters() {
        assert_eq!(safe_segment("../Files/secret", "fallback"), "Filessecret");
        assert_eq!(safe_segment("...", "fallback"), "fallback");
    }

    #[test]
    fn task_transitions_keep_done_reopen_explicit() {
        assert!(transition_allowed("todo", "in_progress"));
        assert!(transition_allowed("done", "todo"));
        assert!(!transition_allowed("todo", "blocked"));
    }

    #[test]
    fn display_path_drops_windows_verbatim_prefix() {
        assert_eq!(
            display_path(Path::new(r"\\?\C:\Users\a b\Files\x.pdf")),
            r"C:\Users\a b\Files\x.pdf"
        );
        assert_eq!(
            display_path(Path::new(r"\\?\UNC\server\share\x.pdf")),
            r"\\server\share\x.pdf"
        );
        assert_eq!(display_path(Path::new("/home/a/x.pdf")), "/home/a/x.pdf");
    }

    #[test]
    fn file_folder_is_limited_to_workspace_roots() {
        assert_eq!(workspace_file_folder("Projects"), "Projects");
        assert_eq!(workspace_file_folder("../Secrets"), "Files");
        assert_eq!(
            workspace_file_folder("Projects/Web site/../x"),
            "Projects/Web site/x"
        );
        assert_eq!(workspace_file_folder("Files\\Invoices"), "Files/Invoices");
    }

    #[test]
    fn folder_names_keep_letters_of_any_script() {
        assert_eq!(
            super::workspace_file_folder("Files/資料/../Müller"),
            "Files/資料/Müller"
        );
        assert_eq!(super::workspace_file_folder("../etc"), "Files");
        assert_eq!(super::safe_segment("a:b*c?.txt", "x"), "abc.txt");
        assert_eq!(super::safe_segment("कला", "x"), "कला");
        assert_eq!(super::safe_segment(" .. ", "x"), "x");
    }

    #[test]
    fn base64_pads_short_input() {
        assert_eq!(super::base64(b"Ma"), "TWE=");
        assert_eq!(super::base64(b"Man"), "TWFu");
        assert_eq!(super::base64(b"M"), "TQ==");
    }

    #[test]
    fn unique_target_keeps_existing_files() {
        let dir = std::env::temp_dir().join(format!("vestra-unique-{}", now_unix()));
        fs::create_dir_all(&dir).expect("create fixture dir");
        fs::write(dir.join("report.pdf"), b"a").expect("write fixture");
        let next = super::unique_target(&dir, "report.pdf");
        fs::remove_dir_all(&dir).expect("remove fixture dir");
        assert_eq!(
            next.file_name().and_then(|name| name.to_str()),
            Some("report (2).pdf")
        );
    }

    #[test]
    fn streaming_checksum_matches_known_payload() {
        let path = std::env::temp_dir().join(format!("vestra-checksum-{}", now_unix()));
        fs::write(&path, b"vestra checksum self-check").expect("write checksum fixture");
        let checksum = sha256_file(&path).expect("hash checksum fixture");
        fs::remove_file(&path).expect("remove checksum fixture");
        assert_eq!(
            checksum,
            "72c06298b3fbfce217ac7133dda97aa4fd0bf72258d80ee2d2866ffe4d842149"
        );
    }
}
