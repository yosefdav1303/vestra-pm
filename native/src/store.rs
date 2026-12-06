//! The workspace as the native frontend holds it: one connection opened through
//! `vestra-core`, the same storage code the Tauri app runs.

use std::path::PathBuf;

use rusqlite::Connection;
use vestra_core::{FocusSession, Project, Sprint, Task};

const APP_ID: &str = "com.vestra.productivity";

#[derive(Default)]
pub struct Store {
    connection: Option<Connection>,
    pub root: Option<PathBuf>,
    pub tasks: Vec<Task>,
    pub projects: Vec<Project>,
    pub sprints: Vec<Sprint>,
    pub focus: Vec<FocusSession>,
    pub notes: usize,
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

/// Same order as the Tauri backend: the environment, the folder picked in
/// Settings while it is reachable, then the default.
fn workspace_root() -> Option<PathBuf> {
    if let Some(custom) = std::env::var("VESTRA_WORKSPACE_ROOT").ok().filter(|value| !value.trim().is_empty()) {
        return Some(PathBuf::from(custom));
    }
    let data = app_data_dir()?;
    let picked = std::fs::read_to_string(data.join("workspace-location.txt"))
        .ok()
        .map(|text| PathBuf::from(text.trim()))
        .filter(|root| !root.as_os_str().is_empty() && vestra_core::database_path(root).is_file());
    Some(picked.unwrap_or_else(|| data.join("workspace")))
}

impl Store {
    /// Opens a workspace that already exists. A missing one is left for the Tauri
    /// app to create, so a wrong path never leaves an empty database behind.
    pub fn open() -> Store {
        Store::at(workspace_root())
    }

    fn at(root: Option<PathBuf>) -> Store {
        let mut store = Store { root, ..Store::default() };
        let Some(root) = store.root.clone() else {
            store.error = Some("No workspace folder found".into());
            return store;
        };
        let path = vestra_core::database_path(&root);
        if !path.is_file() {
            store.error = Some(format!("No workspace at {}", path.display()));
            return store;
        }
        match vestra_core::open_database(&path) {
            Ok(connection) => store.connection = Some(connection),
            Err(error) => store.error = Some(error),
        }
        store.reload();
        store
    }

    pub fn reload(&mut self) {
        let Some(connection) = &self.connection else { return };
        let loaded = (|| -> Result<_, String> {
            let notes: i64 = connection
                .query_row("SELECT COUNT(*) FROM notes WHERE deleted_at IS NULL", [], |row| row.get(0))
                .map_err(|error| error.to_string())?;
            Ok((
                vestra_core::list_tasks(connection)?,
                vestra_core::list_projects(connection)?,
                vestra_core::list_sprints(connection)?,
                vestra_core::list_focus_sessions(connection)?,
                notes,
            ))
        })();
        match loaded {
            Ok((tasks, projects, sprints, focus, notes)) => {
                self.tasks = tasks;
                self.projects = projects;
                self.sprints = sprints;
                self.focus = focus;
                self.notes = notes.max(0) as usize;
                self.error = None;
            }
            Err(error) => self.error = Some(error),
        }
    }

    /// Runs one write, then reloads so every page shows what the database holds.
    pub fn write<T>(&mut self, action: impl FnOnce(&mut Connection) -> Result<T, String>) -> Option<T> {
        let connection = self.connection.as_mut()?;
        match action(connection) {
            Ok(value) => {
                self.reload();
                Some(value)
            }
            Err(error) => {
                self.error = Some(error);
                None
            }
        }
    }

    pub fn setting(&self, key: &str) -> Option<String> {
        vestra_core::read_setting(self.connection.as_ref()?, key).ok().flatten()
    }

    pub fn project_name(&self, id: Option<i64>) -> Option<&str> {
        let id = id?;
        self.projects.iter().find(|project| project.id == id).map(|project| project.name.as_str())
    }

    pub fn task(&self, id: i64) -> Option<&Task> {
        self.tasks.iter().find(|task| task.id == id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("vestra-native-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        root
    }

    #[test]
    fn missing_workspace_is_not_created() {
        let root = scratch("missing");
        let store = Store::at(Some(root.clone()));
        assert!(store.error.is_some());
        assert!(!root.exists());
    }

    #[test]
    fn writes_go_through_core_and_reload() {
        let root = scratch("writes");
        let path = vestra_core::database_path(&root);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        drop(vestra_core::open_database(&path).unwrap());

        let mut store = Store::at(Some(root.clone()));
        assert!(store.error.is_none(), "{:?}", store.error);
        let project = store
            .write(|connection| vestra_core::create_project(connection, "Launch".into(), String::new(), None))
            .unwrap();
        let task = store
            .write(|connection| {
                vestra_core::create_task(connection, "Write copy".into(), String::new(), "high".into(), Some(project.id), None)
            })
            .unwrap();
        assert_eq!(store.project_name(task.project_id), Some("Launch"));
        store.write(|connection| vestra_core::set_task_status(connection, task.id, "done".into())).unwrap();
        assert_eq!(store.task(task.id).unwrap().status, "done");
        store.write(|connection| vestra_core::add_focus_session(connection, Some(task.id), 1_700_000_000, 1500)).unwrap();
        assert_eq!(store.focus.len(), 1);

        assert!(store.write(|connection| vestra_core::create_task(connection, " ".into(), String::new(), "low".into(), None, None)).is_none());
        assert!(store.error.is_some());

        let reopened = Store::at(Some(root.clone()));
        assert_eq!(reopened.tasks.len(), 1);
        let _ = std::fs::remove_dir_all(&root);
    }
}
