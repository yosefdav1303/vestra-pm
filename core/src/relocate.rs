//! Moving the workspace to another folder. The old folder is never touched.

use std::fs;
use std::path::{Path, PathBuf};

use rusqlite::backup::Backup;
use rusqlite::Connection;

use crate::{database_path, ensure_layout, open_database};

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

fn copy_into(source_root: &Path, destination: &Path) -> Result<(), String> {
    let source = open_database(&database_path(source_root))?;
    ensure_layout(destination)?;
    let target_db = database_path(destination);
    {
        let mut target = Connection::open(&target_db).map_err(|error| error.to_string())?;
        Backup::new(&source, &mut target)
            .map_err(|error| error.to_string())?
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
        let file = source_root.join(".vestra").join(name);
        if file.is_file() {
            fs::copy(&file, destination.join(".vestra").join(name))
                .map_err(|error| error.to_string())?;
        }
    }
    // The move counts only when the copy is sound and whole.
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
}

/// Copies the workspace into `target` and returns the new root, and whether a workspace
/// already there was taken as it is. A folder holding other files gets a `Vestra` subfolder.
pub fn relocate_workspace(source_root: &Path, target: &Path) -> Result<(PathBuf, bool), String> {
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
    let destination = if has_workspace(target) || is_empty(target) {
        target.to_path_buf()
    } else {
        target.join("Vestra")
    };
    let source_real = fs::canonicalize(source_root).map_err(|error| error.to_string())?;
    // Checked before any folder is made, so a refusal leaves nothing behind.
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
    let existed = destination.exists();
    fs::create_dir_all(&destination).map_err(|error| error.to_string())?;
    if has_workspace(&destination) {
        return Ok((destination, true));
    }
    if !is_empty(&destination) {
        return Err("The folder already has files in it. Choose an empty folder".to_string());
    }
    if let Err(error) = copy_into(source_root, &destination) {
        if existed {
            // The folder was the user's before this began: clear the partial copy, keep it.
            if let Ok(entries) = fs::read_dir(&destination) {
                for entry in entries.flatten() {
                    let path = entry.path();
                    let _ = if path.is_dir() {
                        fs::remove_dir_all(path)
                    } else {
                        fs::remove_file(path)
                    };
                }
            }
        } else {
            let _ = fs::remove_dir_all(&destination);
        }
        return Err(error);
    }
    Ok((destination, false))
}
