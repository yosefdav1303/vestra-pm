//! Notes: rows, version snapshots, trash.

use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;

use crate::now_unix;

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

pub fn map_note_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Note> {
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

pub fn get_note(connection: &rusqlite::Connection, note_id: i64) -> Result<Note, String> {
    connection
        .query_row(
            &format!("SELECT {NOTE_COLS} FROM notes WHERE id = ?1"),
            params![note_id],
            map_note_row,
        )
        .map_err(|error| error.to_string())
}

pub fn record_note_version(
    connection: &Connection,
    note_id: i64,
    force: bool,
) -> Result<(), String> {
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

pub fn purge_note_row(connection: &Connection, note_id: i64) -> Result<(), String> {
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

pub fn list_notes(connection: &Connection, trashed: bool) -> Result<Vec<Note>, String> {
    let filter = if trashed {
        "deleted_at IS NOT NULL"
    } else {
        "deleted_at IS NULL"
    };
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

pub fn create_note(
    connection: &Connection,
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
    get_note(connection, connection.last_insert_rowid())
}

pub fn update_note(
    connection: &mut Connection,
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
    get_note(connection, note_id)
}

pub fn archive_note(connection: &Connection, note_id: i64) -> Result<Note, String> {
    connection
        .execute(
            "UPDATE notes SET folder = 'Archive', updated_at = ?1 WHERE id = ?2",
            params![now_unix(), note_id],
        )
        .map_err(|error| error.to_string())?;
    get_note(connection, note_id)
}

pub fn delete_note(connection: &Connection, note_id: i64) -> Result<(), String> {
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

pub fn restore_note(connection: &Connection, note_id: i64) -> Result<Note, String> {
    let changed = connection
        .execute(
            "UPDATE notes SET deleted_at = NULL, updated_at = ?1 WHERE id = ?2",
            params![now_unix(), note_id],
        )
        .map_err(|error| error.to_string())?;
    if changed == 0 {
        return Err("Note not found".to_string());
    }
    get_note(connection, note_id)
}

pub fn list_note_versions(
    connection: &Connection,
    note_id: i64,
) -> Result<Vec<NoteVersion>, String> {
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

pub fn restore_note_version(
    connection: &Connection,
    note_id: i64,
    version_id: i64,
) -> Result<Note, String> {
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
    record_note_version(connection, note_id, true)?;
    connection
        .execute(
            "UPDATE notes SET title = ?1, folder = ?2, tags = ?3, body = ?4, updated_at = ?5 WHERE id = ?6",
            params![title, folder, tags, body, now_unix(), note_id],
        )
        .map_err(|error| error.to_string())?;
    get_note(connection, note_id)
}

pub fn set_note_project(
    connection: &Connection,
    note_id: i64,
    project_id: Option<i64>,
) -> Result<Note, String> {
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
    get_note(connection, note_id)
}

/// Changes the parent and the favorite mark without touching the note body.
pub fn set_note_meta(
    connection: &Connection,
    note_id: i64,
    parent_id: Option<i64>,
    favorite: bool,
) -> Result<Note, String> {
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
    get_note(connection, note_id)
}

pub fn convert_note_to_task(connection: &Connection, note_id: i64) -> Result<crate::Task, String> {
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
            .query_row(
                &crate::task_select("id = ?1"),
                params![existing],
                crate::map_task_row,
            )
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
        .execute("INSERT INTO tasks(title, description, status, priority, needs_triage, source_note_id, created_at, updated_at) VALUES (?1, ?2, 'backlog', 'medium', 1, ?3, ?4, ?4)", params![title, body, note_id, now])
        .map_err(|error| error.to_string())?;
    let task_id = connection.last_insert_rowid();
    connection
        .query_row(
            &crate::task_select("id = ?1"),
            params![task_id],
            crate::map_task_row,
        )
        .map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn workspace() -> Connection {
        static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let index = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let path =
            std::env::temp_dir().join(format!("vestra-notes-{}-{index}.db", std::process::id()));
        let _ = std::fs::remove_file(&path);
        crate::open_database(&path).unwrap()
    }

    #[test]
    fn update_keeps_a_version_and_defaults_the_folder() {
        let mut connection = workspace();
        let note = create_note(
            &connection,
            "Plan".into(),
            String::new(),
            String::new(),
            "one".into(),
            None,
            None,
        )
        .unwrap();
        assert_eq!(note.folder, "Inbox");
        let saved = update_note(
            &mut connection,
            note.id,
            "Plan".into(),
            " ".into(),
            String::new(),
            "two".into(),
        )
        .unwrap();
        assert_eq!(
            (saved.folder.as_str(), saved.body.as_str()),
            ("Inbox", "two")
        );
        let versions: i64 = connection
            .query_row(
                "SELECT COUNT(*) FROM note_versions WHERE note_id = ?1",
                [note.id],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(versions, 1);
        assert!(update_note(
            &mut connection,
            note.id,
            " ".into(),
            String::new(),
            String::new(),
            "x".into()
        )
        .is_err());
    }

    #[test]
    fn only_trashed_notes_can_be_purged() {
        let connection = workspace();
        let note = create_note(
            &connection,
            "Plan".into(),
            String::new(),
            String::new(),
            "one".into(),
            None,
            None,
        )
        .unwrap();
        assert!(purge_note_row(&connection, note.id).is_err());
        delete_note(&connection, note.id).unwrap();
        assert!(list_notes(&connection, false).unwrap().is_empty());
        assert_eq!(restore_note(&connection, note.id).unwrap().body, "one");
        delete_note(&connection, note.id).unwrap();
        purge_note_row(&connection, note.id).unwrap();
        assert!(list_notes(&connection, true).unwrap().is_empty());
    }

    /// Two windows write from connections of their own: a transaction that reads first must
    /// already hold its turn, or the other write in between makes it fail.
    #[test]
    fn a_transaction_takes_its_turn_before_it_reads() {
        let dir = std::env::temp_dir().join(format!("vestra-turn-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("workspace.db");
        let mut first = crate::open_database(&path).unwrap();
        let second = crate::open_database(&path).unwrap();
        second.execute_batch("PRAGMA busy_timeout = 0").unwrap();
        let turn = first.transaction().unwrap();
        assert!(second.execute_batch("BEGIN IMMEDIATE").is_err());
        turn.commit().unwrap();
        second.execute_batch("BEGIN IMMEDIATE; COMMIT").unwrap();
        drop((first, second));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
