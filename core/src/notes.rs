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
}
