//! Read-only access to the Vestra workspace database. Phase 0 never writes:
//! the Tauri app stays the only writer until the native frontend reaches parity.

use std::path::PathBuf;

use rusqlite::{Connection, OpenFlags};

const APP_ID: &str = "com.vestra.productivity";

#[derive(Clone, Debug)]
pub struct Task {
    pub id: i64,
    pub title: String,
    pub status: String,
    pub priority: String,
    pub project: Option<String>,
    pub due_date: Option<i64>,
}

#[derive(Default)]
pub struct Workspace {
    pub tasks: Vec<Task>,
    pub notes: usize,
    pub projects: usize,
    pub error: Option<String>,
}

fn app_data_dir() -> Option<PathBuf> {
    let var = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from);
    if cfg!(windows) {
        var("APPDATA")
    } else if cfg!(target_os = "macos") {
        var("HOME").map(|home| home.join("Library/Application Support"))
    } else {
        var("XDG_DATA_HOME").or_else(|| var("HOME").map(|home| home.join(".local/share")))
    }
    .map(|dir| dir.join(APP_ID))
}

/// Same resolution order as the Tauri backend, minus the Settings pointer file.
pub fn database_path() -> Option<PathBuf> {
    let root = std::env::var("VESTRA_WORKSPACE_ROOT")
        .ok()
        .filter(|value| !value.trim().is_empty())
        .map(PathBuf::from)
        .or_else(|| app_data_dir().map(|dir| dir.join("workspace")))?;
    Some(root.join(".vestra").join("workspace.db"))
}

fn read(connection: &Connection) -> rusqlite::Result<Workspace> {
    let mut statement = connection.prepare(
        "SELECT t.id, t.title, t.status, t.priority, p.name, t.due_date
         FROM tasks t LEFT JOIN projects p ON p.id = t.project_id
         WHERE t.deleted_at IS NULL AND t.status != 'cancelled'
         ORDER BY t.due_date IS NULL, t.due_date, t.updated_at DESC",
    )?;
    let tasks = statement
        .query_map([], |row| {
            Ok(Task {
                id: row.get(0)?,
                title: row.get(1)?,
                status: row.get(2)?,
                priority: row.get(3)?,
                project: row.get(4)?,
                due_date: row.get(5)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let count = |sql: &str| connection.query_row(sql, [], |row| row.get::<_, i64>(0));
    Ok(Workspace {
        tasks,
        notes: count("SELECT COUNT(*) FROM notes WHERE deleted_at IS NULL")? as usize,
        projects: count("SELECT COUNT(*) FROM projects")? as usize,
        error: None,
    })
}

pub fn load() -> Workspace {
    let failed = |error: String| Workspace { error: Some(error), ..Workspace::default() };
    let Some(path) = database_path() else {
        return failed("Workspace folder not found".into());
    };
    if !path.is_file() {
        return failed(format!("No workspace database at {}", path.display()));
    }
    match Connection::open_with_flags(&path, OpenFlags::SQLITE_OPEN_READ_ONLY) {
        Ok(connection) => read(&connection).unwrap_or_else(|error| failed(error.to_string())),
        Err(error) => failed(error.to_string()),
    }
}
