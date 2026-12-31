//! The workspace as the native frontend holds it: one connection opened through
//! `vestra-core`, the same storage code the Tauri app runs.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use rusqlite::Connection;
use vestra_core::{Canvas, CanvasItem, FileAsset, FocusSession, Note, Project, Sprint, Task};

const APP_ID: &str = if cfg!(feature = "dev-install") {
    "com.vestra.productivity.dev"
} else {
    "com.vestra.productivity"
};
static WORKSPACE_GEN: AtomicU64 = AtomicU64::new(0);

pub(crate) fn location_generation()->u64{WORKSPACE_GEN.load(Ordering::Relaxed)}/// Counts saves by any window, so the other window knows to read again.
static WRITES: AtomicU64 = AtomicU64::new(0);

pub struct WorkBlock {
    pub id: i64,
    pub task: i64,
    pub title: String,
    pub start: i64,
    pub end: i64,
    pub remind: bool,
}

pub struct TrashItem {
    pub note: bool,
    pub id: i64,
    pub title: String,
    pub project_id: Option<i64>,
    pub deleted_at: i64,
}

fn trash_items(db: &Connection) -> rusqlite::Result<Vec<TrashItem>> {
    db.prepare(
        "SELECT 1 AS note, id, title, NULL, deleted_at, updated_at
         FROM notes WHERE deleted_at IS NOT NULL
         UNION ALL
         SELECT 0, id, title, project_id, deleted_at, NULL
         FROM tasks WHERE deleted_at IS NOT NULL
         ORDER BY deleted_at DESC, note DESC, updated_at DESC, id DESC",
    )?
    .query_map([], |row| {
        Ok(TrashItem {
            note: row.get(0)?,
            id: row.get(1)?,
            title: row.get(2)?,
            project_id: row.get(3)?,
            deleted_at: row.get(4)?,
        })
    })?
    .collect()
}

// The Notch opens details in the main window. Keep large task fields there.
fn notch_tasks(db: &Connection) -> rusqlite::Result<Vec<Task>> {
    db.prepare(
        "SELECT id, title, status, project_id, due_date, completed_at, sprint_id
         FROM tasks WHERE deleted_at IS NULL ORDER BY updated_at DESC, id DESC",
    )?
    .query_map([], |row| {
        Ok(Task {
            id: row.get(0)?,
            title: row.get(1)?,
            status: row.get(2)?,
            project_id: row.get(3)?,
            due_date: row.get(4)?,
            completed_at: row.get(5)?,
            sprint_id: row.get(6)?,
            ..Task::default()
        })
    })?
    .collect()
}

fn work_blocks(db: &Connection) -> rusqlite::Result<Vec<WorkBlock>> {
    db.prepare(
        "SELECT b.id,b.task_id,t.title,b.starts_at,b.ends_at,b.remind
        FROM work_blocks b JOIN tasks t ON t.id=b.task_id
        WHERE t.deleted_at IS NULL AND t.status NOT IN ('done','cancelled')
        ORDER BY b.starts_at",
    )?
    .query_map([], |row| {
        Ok(WorkBlock {
            id: row.get(0)?,
            task: row.get(1)?,
            title: row.get(2)?,
            start: row.get(3)?,
            end: row.get(4)?,
            remind: row.get(5)?,
        })
    })?
    .collect()
}

// Keep only the visible results in a Notch window, even for large note bodies.
#[derive(Default)]
pub struct NotchHits {
    pub notes: Vec<(i64, String, String)>,
    pub files: Vec<(i64, String)>,
}

fn matching_items(db: &Connection, needle: &str) -> rusqlite::Result<NotchHits> {
    let mut hits = NotchHits::default();
    if needle.is_empty() {
        return Ok(hits);
    }
    let mut statement = db.prepare(
        "SELECT id, title, folder, body FROM notes WHERE deleted_at IS NULL ORDER BY updated_at DESC, id DESC",
    )?;
    let mut rows = statement.query([])?;
    while let Some(row) = rows.next()? {
        let title: String = row.get(1)?;
        if title.to_lowercase().contains(needle)
            || row.get::<_, String>(3)?.to_lowercase().contains(needle)
        {
            hits.notes.push((row.get(0)?, title, row.get(2)?));
            if hits.notes.len() == 50 {
                break;
            }
        }
    }
    let mut files =
        db.prepare("SELECT id, name FROM file_assets ORDER BY updated_at DESC, id DESC")?;
    let mut rows = files.query([])?;
    while let Some(row) = rows.next()? {
        let name: String = row.get(1)?;
        if name.to_lowercase().contains(needle) {
            hits.files.push((row.get(0)?, name));
            if hits.files.len() == 50 {
                break;
            }
        }
    }
    Ok(hits)
}

#[derive(Default)]
pub struct Store {
    connection: Option<Connection>,
    notch: bool,
    data_version: Option<i64>,
    notch_query: String,
    pub hits: NotchHits,
    location_gen: u64,
    read_at: u64,
    pub root: Option<PathBuf>,
    pub tasks: Vec<Task>,
    pub projects: Vec<Project>,
    /// Archived projects that new tasks went into, and how many.
    pub stranded: Vec<(i64, i64)>,
    pub sprints: Vec<Sprint>,
    pub planned: Vec<WorkBlock>,
    pub focus: Vec<FocusSession>,
    pub notes: Vec<Note>,
    pub trash: Vec<TrashItem>,
    pub files: Vec<FileAsset>,
    pub attachments: Vec<(i64, i64)>,
    /// Workspace folders on disk, for the Files page.
    pub folders: Vec<String>,
    pub canvases: Vec<Canvas>,
    /// The canvas being shown, and its items.
    pub canvas: i64,
    pub canvas_items: Vec<CanvasItem>,
    pub error: Option<String>,
}

pub fn imported_files() {
    WRITES.fetch_add(1, Ordering::Relaxed);
    crate::pages::wake_windows();
}

pub fn app_data_dir() -> Option<PathBuf> {
    let var = |name: &str| {
        std::env::var_os(name)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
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
    if let Some(custom) = std::env::var("VESTRA_WORKSPACE_ROOT")
        .ok()
        .filter(|value| !value.trim().is_empty())
    {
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
    /// The workspace is in a folder picked in Settings, not the default one.
    pub fn custom_root(&self) -> bool {
        if std::env::var_os("VESTRA_WORKSPACE_ROOT").is_some() {
            return false;
        }
        match (&self.root, app_data_dir()) {
            (Some(root), Some(data)) => *root != data.join("workspace"),
            _ => false,
        }
    }

    /// Copies the workspace to `target` (the default folder for `None`), points the app at
    /// the copy and opens it. The old folder is left as it is. Says whether a workspace
    /// already in `target` was taken instead of copying.
    pub fn move_to(&mut self, target: Option<&std::path::Path>) -> Result<bool, String> {
        if std::env::var("VESTRA_WORKSPACE_ROOT").is_ok_and(|value| !value.trim().is_empty()) {
            return Err("The workspace location is fixed by VESTRA_WORKSPACE_ROOT".to_owned());
        }
        if crate::pages::notch_tray::importing() {
            return Err(crate::i18n::t("Wait for the file import to finish.").into());
        }
        let current = self.root.clone().ok_or("No workspace folder found")?;
        let data = app_data_dir().ok_or("No workspace folder found")?;
        let default = data.join("workspace");
        if crate::control_fixture::has_worker(&current) || crate::control_browser_lab::has_worker(&current) || crate::bots::control::next_check(&current).is_some(){crate::bots::control::stop_now();}
        let (root, adopted) = match target {
            Some(target) => vestra_core::relocate_workspace(&current, target)?,
            None if current == default => {
                return Err("The workspace is already in the default folder".to_owned());
            }
            None => vestra_core::relocate_workspace(&current, &default)?,
        };
        let pointer = data.join("workspace-location.txt");
        if root == default {
            if pointer.exists() {
                std::fs::remove_file(&pointer).map_err(|error| error.to_string())?;
            }
        } else {
            std::fs::create_dir_all(&data).map_err(|error| error.to_string())?;
            std::fs::write(&pointer, root.display().to_string())
                .map_err(|error| error.to_string())?;
        }
        crate::pages::notch_tray::reset();
        WORKSPACE_GEN.fetch_add(1, Ordering::Relaxed);
        let canvas = self.canvas;
        *self = Store::at(Some(root), self.notch);
        self.canvas = canvas;
        Ok(adopted)
    }

    /// True when another window moved the workspace since this store opened.
    pub fn location_changed(&self) -> bool {
        self.location_gen != WORKSPACE_GEN.load(Ordering::Relaxed)
    }

    /// Opens the workspace, creating it only at the default location.
    pub fn open(notch: bool) -> Store {
        Store::at(workspace_root(), notch)
    }

    pub(crate) fn at(root: Option<PathBuf>, notch: bool) -> Store {
        let mut store = Store {
            root,
            notch,
            location_gen: WORKSPACE_GEN.load(Ordering::Relaxed),
            ..Store::default()
        };
        let Some(root) = store.root.clone() else {
            store.error = Some("No workspace folder found".into());
            return store;
        };
        match std::fs::symlink_metadata(root.join(".vestra").join("skill-fork.pending")){
            Err(e) if e.kind()==std::io::ErrorKind::NotFound=>{},
            _=>{
                store.root=None; // direct-root Notch import must also stay blocked
                store.error=Some(format!("{} {}",crate::i18n::t("Workspace copy or restore is incomplete. Bot actions stay paused until recovery finishes."),root.display()));
                return store
            }
        }
        let path = vestra_core::database_path(&root);
        if !path.is_file() {
            // A first run makes the default workspace. A folder named by hand that
            // holds none is reported instead, so a typo never leaves an empty database.
            let fresh = app_data_dir().is_some_and(|data| data.join("workspace") == root);
            if !fresh || vestra_core::ensure_layout(&root).is_err() {
                store.error = Some(format!("No workspace at {}", path.display()));
                return store;
            }
        }
        match vestra_core::open_database(&path) {
            Ok(connection) => store.connection = Some(connection),
            Err(error) => store.error = Some(error),
        }
        store.reload();
        store
    }

    /// True when another window saved something since this store last read.
    pub fn stale(&self) -> bool {
        self.read_at != WRITES.load(Ordering::Relaxed)
    }

    fn version(&self) -> Option<i64> {
        self.reader()?
            .query_row("PRAGMA data_version", [], |r| r.get(0))
            .ok()
    }

    pub fn external_changes(&self) -> bool {
        self.data_version.is_none() || self.data_version != self.version()
    }

    pub fn revision(&self) -> (u64, u64, Option<i64>) {
        (self.location_gen, self.read_at, self.data_version)
    }

    pub fn search_notch(&mut self, query: &str) {
        self.notch_query = query.trim().to_lowercase();
        self.hits = NotchHits::default();
        if let Some(db) = self.reader() {
            match matching_items(db, &self.notch_query) {
                Ok(hits) => self.hits = hits,
                Err(e) => self.error = Some(e.to_string()),
            }
        }
    }

    pub fn refresh_on_focus(&mut self) {
        if self.location_changed()
            || self.stale()
            || self.error.is_some()
            || self.external_changes()
        {
            self.reload();
            return;
        }
        let (Some(connection), Some(root)) = (&self.connection, &self.root) else {
            return;
        };
        self.folders = vestra_core::list_file_folders(root);
        if !self.files.is_empty() {
            match vestra_core::list_file_assets(root, connection) {
                Ok(files) => self.files = files,
                Err(error) => self.error = Some(error),
            }
        }
    }

    pub fn reload(&mut self) {
        self.read_at = WRITES.load(Ordering::Relaxed);
        if self.location_changed() {
            let canvas = self.canvas;
            *self = Store::open(self.notch);
            self.canvas = canvas;
            return;
        }
        let version = self.version();
        let (Some(connection), Some(root)) = (&self.connection, &self.root) else {
            return;
        };
        let loaded = (|| -> Result<(), String> {
            self.planned = work_blocks(connection).map_err(|e| e.to_string())?;
            let focus = vestra_core::list_focus_sessions(connection)?;
            self.projects = vestra_core::list_projects(connection)?;
            if self.notch {
                let tasks = notch_tasks(connection).map_err(|e| e.to_string())?;
                self.hits =
                    matching_items(connection, &self.notch_query).map_err(|e| e.to_string())?;
                self.sprints = vestra_core::list_sprints(connection)?;
                (self.tasks, self.focus) = (tasks, focus);
                return Ok(());
            }
            let tasks = vestra_core::list_tasks(connection)?;
            let files = vestra_core::list_file_assets(root, connection)?;
            self.attachments = vestra_core::task_file_links(connection)?;
            self.stranded = vestra_core::stranded_projects(connection)?;
            let sprints = vestra_core::list_sprints(connection)?;
            let notes = vestra_core::list_notes(connection, false)?;
            let trash = trash_items(connection).map_err(|e| e.to_string())?;
            self.folders = vestra_core::list_file_folders(root);
            let canvases = vestra_core::list_canvases(connection)?;
            let canvas = if canvases.iter().any(|canvas| canvas.id == self.canvas) {
                self.canvas
            } else {
                1
            };
            let canvas_items = vestra_core::list_canvas_items(connection, canvas)?;
            (self.canvases, self.canvas, self.canvas_items) = (canvases, canvas, canvas_items);
            (self.tasks, self.sprints, self.focus) = (tasks, sprints, focus);
            (self.notes, self.trash, self.files) = (notes, trash, files);
            Ok(())
        })();
        self.data_version = if loaded.is_ok() { version } else { None };
        self.error = loaded.err();
    }

    /// Runs one write, then reloads so every page shows what the database holds.
    pub fn write<T>(
        &mut self,
        action: impl FnOnce(&mut Connection) -> Result<T, String>,
    ) -> Option<T> {
        let connection = self.connection.as_mut()?;
        match action(connection) {
            Ok(value) => {
                WRITES.fetch_add(1, Ordering::Relaxed);
                self.reload();
                crate::pages::wake_windows();
                Some(value)
            }
            Err(error) => {
                self.error = Some(error);
                None
            }
        }
    }

    /// Runs one read on the workspace connection.
    pub fn read<T>(
        &self,
        action: impl FnOnce(&Connection) -> Result<T, String>,
    ) -> Result<T, String> {
        action(self.connection.as_ref().ok_or("No workspace is open")?)
    }

    pub fn setting(&self, key: &str) -> Option<String> {
        vestra_core::read_setting(self.connection.as_ref()?, key)
            .ok()
            .flatten()
    }

    pub fn project_name(&self, id: Option<i64>) -> Option<&str> {
        let id = id?;
        self.projects
            .iter()
            .find(|project| project.id == id)
            .map(|project| project.name.as_str())
    }

    pub fn note(&self, id: i64) -> Option<&Note> {
        self.notes.iter().find(|note| note.id == id)
    }

    pub fn tick_bots(&mut self, fleet: &mut crate::bots::Fleet) -> Result<bool, String> {
        let Some(db) = self.connection.as_mut() else {
            return Ok(false);
        };
        fleet.tick(db)
    }

    /// Background work of the bots, which never becomes the store's own error.
    pub fn with_bots<T>(&mut self, work: impl FnOnce(&mut Connection) -> T) -> Option<T> {
        self.connection.as_mut().map(work)
    }

    pub fn reader(&self) -> Option<&Connection> {
        self.connection.as_ref()
    }

    pub fn comments(&self, task: i64) -> Vec<vestra_core::TaskComment> {
        self.connection
            .as_ref()
            .and_then(|connection| vestra_core::list_task_comments(connection, task).ok())
            .unwrap_or_default()
    }

    pub fn task(&self, id: i64) -> Option<&Task> {
        self.tasks.iter().find(|task| task.id == id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let root =
            std::env::temp_dir().join(format!("vestra-native-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        root
    }

    #[test]
    fn missing_workspace_is_not_created() {
        let root = scratch("missing");
        let store = Store::at(Some(root.clone()), false);
        assert!(store.error.is_some());
        assert!(!root.exists());
    }

    #[test]
    fn writes_go_through_core_and_reload() {
        let root = scratch("writes");
        let path = vestra_core::database_path(&root);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        drop(vestra_core::open_database(&path).unwrap());

        let mut store = Store::at(Some(root.clone()), false);
        assert!(store.error.is_none(), "{:?}", store.error);
        let project = store
            .write(|connection| {
                vestra_core::create_project(connection, "Launch".into(), String::new(), None)
            })
            .unwrap();
        let task = store
            .write(|connection| {
                vestra_core::create_task(
                    connection,
                    "Write copy".into(),
                    "Full draft".into(),
                    "high".into(),
                    Some(project.id),
                    None,
                )
            })
            .unwrap();
        assert_eq!(store.project_name(task.project_id), Some("Launch"));
        store
            .write(|connection| vestra_core::set_task_status(connection, task.id, "done".into()))
            .unwrap();
        assert_eq!(store.task(task.id).unwrap().status, "done");
        store
            .write(|connection| {
                vestra_core::add_focus_session(connection, Some(task.id), 1_700_000_000, 1500)
            })
            .unwrap();
        assert_eq!(store.focus.len(), 1);

        assert!(
            store
                .write(|connection| vestra_core::create_task(
                    connection,
                    " ".into(),
                    String::new(),
                    "low".into(),
                    None,
                    None
                ))
                .is_none()
        );
        assert!(store.error.is_some());

        let note = store
            .write(|connection| {
                vestra_core::create_note(
                    connection,
                    "Plan".into(),
                    String::new(),
                    String::new(),
                    "- [ ] one".into(),
                    None,
                    None,
                )
            })
            .unwrap();
        store
            .write(|connection| vestra_core::delete_note(connection, note.id))
            .unwrap();
        assert!(store.notes.is_empty());
        assert_eq!(store.trash.len(), 1);
        assert!(store.trash[0].note);
        assert_eq!(store.trash[0].id, note.id);
        assert_eq!(store.trash[0].title, note.title);
        store
            .write(|connection| vestra_core::delete_task(connection, task.id))
            .unwrap();
        assert_eq!(store.trash.len(), 2);
        assert!(store.trash[0].deleted_at >= store.trash[1].deleted_at);
        if store.trash[0].deleted_at == store.trash[1].deleted_at {
            assert!(store.trash[0].note);
        }
        let deleted = store.trash.iter().find(|item| !item.note).unwrap();
        assert_eq!(deleted.id, task.id);
        assert_eq!(deleted.title, task.title);
        assert_eq!(store.project_name(deleted.project_id), Some("Launch"));
        store
            .write(|connection| vestra_core::restore_task(connection, task.id))
            .unwrap();
        store
            .write(|connection| vestra_core::restore_note(connection, note.id))
            .unwrap();
        assert!(store.trash.is_empty());
        assert_eq!(store.note(note.id).unwrap().body, "- [ ] one");

        let file = store
            .write(|db| {
                vestra_core::import_file_bytes(
                    &root,
                    db,
                    "One.txt",
                    "text/plain",
                    b"content",
                    "Files",
                )
            })
            .unwrap();
        let disk_path = file.disk_path(&root).unwrap();
        // Tests share the count of saves, and a save anywhere makes this store read all of it
        // again. Such a round proves nothing about a focus without news, so it is repeated.
        loop {
            store.reload();
            let read_at = store.read_at;
            let body = store.note(note.id).unwrap().body.as_ptr();
            std::fs::remove_file(&disk_path).unwrap();
            std::fs::create_dir_all(root.join("Files/New")).unwrap();
            store.refresh_on_focus();
            if store.read_at == read_at {
                assert_eq!(store.note(note.id).unwrap().body.as_ptr(), body);
                break;
            }
            std::fs::write(&disk_path, b"content").unwrap();
            std::fs::remove_dir(root.join("Files/New")).unwrap();
        }
        assert_eq!(store.files[0].availability, "missing");
        assert!(store.folders.iter().any(|folder| folder == "Files/New"));
        std::fs::write(disk_path, b"content").unwrap();
        store.refresh_on_focus();
        assert_eq!(store.files[0].availability, "available");

        let mut notch = Store::at(Some(root.clone()), true);
        let db = notch.reader().unwrap();
        db.execute(
            "UPDATE notes SET body = 'changed one' WHERE id = ?1",
            [note.id],
        )
        .unwrap();
        assert!(store.external_changes());
        store.refresh_on_focus();
        assert_eq!(store.note(note.id).unwrap().body, "changed one");
        assert!(!store.external_changes());
        let summary = notch.task(task.id).unwrap();
        assert!(summary.description.is_empty());
        assert_eq!(summary.status, "done");
        assert_eq!(summary.project_id, Some(project.id));
        assert_eq!(store.task(task.id).unwrap().description, "Full draft");
        assert!(notch.notes.is_empty() && notch.canvas_items.is_empty() && notch.trash.is_empty());
        assert!(notch.files.is_empty() && notch.hits.files.is_empty());
        assert!(!notch.external_changes());
        notch.search_notch("ONE");
        assert_eq!(notch.hits.notes[0].0, note.id);
        assert_eq!(notch.hits.files[0].0, file.id);
        store
            .write(|db| vestra_core::delete_note(db, note.id))
            .unwrap();
        assert!(notch.external_changes());
        notch.reload();
        assert!(notch.hits.notes.is_empty());
        notch.search_notch("");
        assert!(notch.hits.files.is_empty());
        let reopened = Store::at(Some(root.clone()), false);
        assert_eq!(reopened.tasks.len(), 1);
        let _ = std::fs::remove_dir_all(&root);
    }
}
