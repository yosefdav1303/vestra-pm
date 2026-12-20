//! Adding, moving and deleting workspace files on disk and in `file_assets`.

use crate::backup::safe_segment;
use crate::files::{display_path, file_asset_path, map_file_row, FileAsset, FILE_COLS};
use rusqlite::{params, Connection};
use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Path, PathBuf};

const MAX_FOLDER_DEPTH: usize = 16;
const MAX_FOLDER_FILES: usize = 2000;
const TOP_FOLDERS: [&str; 4] = ["Files", "Projects", "Notes", "Exports"];

/// A folder inside the workspace such as `Files/Invoices`. The first part must be a top
/// folder; anything else falls back to `Files`.
pub fn workspace_file_folder(value: &str) -> String {
    let parts: Vec<String> = value
        .split(['/', '\\'])
        .map(|part| safe_segment(part, ""))
        .filter(|part| !part.is_empty())
        .take(MAX_FOLDER_DEPTH)
        .collect();
    match parts.first().map(String::as_str) {
        Some("Notes" | "Projects" | "Files" | "Exports") => parts.join("/"),
        _ => "Files".to_owned(),
    }
}

/// A free path in `dir` for `name`: `name`, then `stem (2).ext` and so on.
pub(crate) fn unique_target(dir: &Path, name: &str) -> PathBuf {
    let first = dir.join(name);
    if !first.exists() {
        return first;
    }
    let path = Path::new(name);
    let stem = path.file_stem().and_then(|v| v.to_str()).unwrap_or(name);
    let extension = path
        .extension()
        .and_then(|v| v.to_str())
        .map(|v| format!(".{v}"))
        .unwrap_or_default();
    (2..)
        .map(|index| dir.join(format!("{stem} ({index}){extension}")))
        .find(|candidate| !candidate.exists())
        .unwrap_or(first)
}

pub fn mime_for(name: &str) -> String {
    let extension = Path::new(name)
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    match extension.as_str() {
        "png" => "image/png".to_owned(),
        "jpg" | "jpeg" => "image/jpeg".to_owned(),
        "gif" => "image/gif".to_owned(),
        "webp" => "image/webp".to_owned(),
        "bmp" => "image/bmp".to_owned(),
        "svg" => "image/svg+xml".to_owned(),
        "pdf" => "application/pdf".to_owned(),
        "txt" | "log" => "text/plain".to_owned(),
        "md" | "markdown" => "text/markdown".to_owned(),
        "csv" => "text/csv".to_owned(),
        "json" => "application/json".to_owned(),
        "" => String::new(),
        other => format!("application/x-{other}"),
    }
}

fn file_by_id(root: &Path, connection: &Connection, id: i64) -> Result<FileAsset, String> {
    connection
        .query_row(
            &format!("SELECT {FILE_COLS} FROM file_assets WHERE id = ?1"),
            params![id],
            |row| map_file_row(root, row),
        )
        .map_err(|error| error.to_string())
}

/// Records a file that already sits inside the workspace.
fn record_file(
    root: &Path,
    connection: &Connection,
    target: &Path,
    project_id: Option<i64>,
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
        .to_owned();
    let size = fs::metadata(target)
        .map_err(|error| error.to_string())?
        .len() as i64;
    connection
        .execute(
            "INSERT INTO file_assets(name, relative_path, mime_type, size_bytes, folder, preview_status, index_status, availability, created_at, updated_at, project_id) VALUES (?1, ?2, ?3, ?4, ?5, 'unsupported', 'queued', 'available', ?6, ?6, ?7) ON CONFLICT(relative_path) DO UPDATE SET size_bytes = excluded.size_bytes, mime_type = excluded.mime_type, updated_at = excluded.updated_at, availability = 'available', project_id = COALESCE(excluded.project_id, project_id)",
            params![name, relative_path, mime_for(&name), size, folder, crate::now_unix(), project_id],
        )
        .map_err(|error| error.to_string())?;
    let id: i64 = connection
        .query_row(
            "SELECT id FROM file_assets WHERE relative_path = ?1",
            params![relative_path],
            |row| row.get(0),
        )
        .map_err(|error| error.to_string())?;
    file_by_id(root, connection, id)
}

fn copy_into_workspace(
    root: &Path,
    connection: &Connection,
    source: &Path,
    folder: &str,
    project_id: Option<i64>,
) -> Result<FileAsset, String> {
    let name = source
        .file_name()
        .and_then(|value| value.to_str())
        .map(|value| safe_segment(value, "file"))
        .ok_or_else(|| "The selected file has no usable name".to_owned())?;
    let target_folder = root.join(folder);
    fs::create_dir_all(&target_folder).map_err(|error| error.to_string())?;
    let target = if source.parent() == Some(target_folder.as_path()) {
        source.to_path_buf()
    } else {
        let target = unique_target(&target_folder, &name);
        fs::copy(source, &target).map_err(|error| error.to_string())?;
        target
    };
    record_file(root, connection, &target, project_id)
}

/// Records a picked file as a link to its original location. The source bytes stay exactly
/// where they are; Vestra only keeps the absolute path, metadata, and project association.
fn record_linked_file(
    root: &Path,
    connection: &Connection,
    source: &Path,
    folder: &str,
    project_id: Option<i64>,
) -> Result<FileAsset, String> {
    let canonical = fs::canonicalize(source).map_err(|error| error.to_string())?;
    if !canonical.is_file() {
        return Err("Only files can be attached as links".to_owned());
    }
    let external = display_path(&canonical);
    let name = canonical
        .file_name()
        .and_then(|value| value.to_str())
        .map(|value| safe_segment(value, "file"))
        .ok_or_else(|| "The selected file has no usable name".to_owned())?;
    let key = format!("{}|{}", project_id.unwrap_or(0), external);
    let digest = format!("{:x}", Sha256::digest(key.as_bytes()));
    let relative_path = format!("External/{}/{name}", &digest[..16]);
    let size = fs::metadata(&canonical)
        .map_err(|error| error.to_string())?
        .len() as i64;
    connection
        .execute(
            "INSERT INTO file_assets(name, relative_path, mime_type, size_bytes, folder, preview_status, index_status, availability, created_at, updated_at, project_id, external_path) VALUES (?1, ?2, ?3, ?4, ?5, 'unsupported', 'queued', 'available', ?6, ?6, ?7, ?8) ON CONFLICT(relative_path) DO UPDATE SET name = excluded.name, size_bytes = excluded.size_bytes, mime_type = excluded.mime_type, updated_at = excluded.updated_at, availability = 'available', project_id = COALESCE(excluded.project_id, project_id), external_path = excluded.external_path",
            params![name, relative_path, mime_for(&name), size, folder, crate::now_unix(), project_id, external],
        )
        .map_err(|error| error.to_string())?;
    let id: i64 = connection
        .query_row(
            "SELECT id FROM file_assets WHERE relative_path = ?1",
            params![relative_path],
            |row| row.get(0),
        )
        .map_err(|error| error.to_string())?;
    file_by_id(root, connection, id)
}

/// Links files picked from disk without copying or moving them into the workspace.
pub fn link_file_paths(
    root: &Path,
    connection: &Connection,
    paths: &[PathBuf],
    folder: &str,
    project_id: Option<i64>,
) -> Result<Vec<FileAsset>, String> {
    let sources: Vec<&PathBuf> = paths
        .iter()
        .filter(|path| path.is_absolute() && path.is_file())
        .collect();
    if sources.is_empty() {
        return Err("Only files can be attached here.".to_owned());
    }
    let folder = workspace_file_folder(folder);
    sources
        .into_iter()
        .map(|source| record_linked_file(root, connection, source, &folder, project_id))
        .collect()
}

/// Copies files picked or dropped from disk into the workspace folder `folder`.
pub fn add_file_paths(
    root: &Path,
    connection: &Connection,
    paths: &[PathBuf],
    folder: &str,
    project_id: Option<i64>,
) -> Result<Vec<FileAsset>, String> {
    let sources: Vec<&PathBuf> = paths
        .iter()
        // Network paths are refused before they are touched: checking one makes Windows
        // try to sign in to that server.
        .filter(|path| {
            let text = path.to_string_lossy();
            !text.starts_with("//") && !text.starts_with(r"\\")
        })
        .filter(|path| path.is_absolute() && path.is_file())
        .collect();
    if sources.is_empty() {
        return Err("Only files can be dropped here. Use Add folder for a folder.".to_owned());
    }
    let folder = workspace_file_folder(folder);
    sources
        .into_iter()
        .map(|source| copy_into_workspace(root, connection, source, &folder, project_id))
        .collect()
}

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

/// Copies a whole folder from disk into `folder`, keeping its subfolders.
pub fn add_file_folder(
    root: &Path,
    connection: &Connection,
    source: &Path,
    folder: &str,
    project_id: Option<i64>,
) -> Result<Vec<FileAsset>, String> {
    let inside = fs::canonicalize(source)
        .map(|path| path.starts_with(fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf())))
        .unwrap_or(false);
    if inside {
        return Err("This folder is already inside the Vestra workspace".to_owned());
    }
    let (mut sources, mut dirs) = (Vec::new(), Vec::new());
    walk_files(source, &mut sources, &mut dirs)?;
    let base = workspace_file_folder(folder);
    let name = source
        .file_name()
        .and_then(|value| value.to_str())
        .map_or_else(
            || "Folder".to_owned(),
            |value| safe_segment(value, "Folder"),
        );
    let top = unique_target(&root.join(&base), &name);
    fs::create_dir_all(&top).map_err(|error| error.to_string())?;
    let top_relative = top
        .strip_prefix(root)
        .map_err(|error| error.to_string())?
        .to_string_lossy()
        .replace('\\', "/");
    let under = |path: &Path| {
        let inner = path
            .strip_prefix(source)
            .map(|path| path.to_string_lossy().replace('\\', "/"))
            .unwrap_or_default();
        if inner.is_empty() {
            top_relative.clone()
        } else {
            workspace_file_folder(&format!("{top_relative}/{inner}"))
        }
    };
    // Empty subfolders are made too, so the folder keeps its shape.
    for dir in &dirs {
        fs::create_dir_all(root.join(under(dir))).map_err(|error| error.to_string())?;
    }
    sources
        .iter()
        .map(|file| {
            let target = under(file.parent().unwrap_or(source));
            copy_into_workspace(root, connection, file, &target, project_id)
        })
        .collect()
}

/// Folders on disk under the workspace's top folders.
pub fn list_file_folders(root: &Path) -> Vec<String> {
    fn visit(root: &Path, dir: &Path, depth: usize, found: &mut Vec<String>) {
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            if !entry.file_type().is_ok_and(|kind| kind.is_dir()) {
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
    let mut found = Vec::new();
    for top in TOP_FOLDERS {
        found.push(top.to_owned());
        visit(root, &root.join(top), 1, &mut found);
    }
    found.sort();
    found
}

pub fn create_file_folder(root: &Path, folder: &str) -> Result<String, String> {
    let folder = workspace_file_folder(folder);
    fs::create_dir_all(root.join(&folder)).map_err(|error| error.to_string())?;
    Ok(folder)
}

fn relative_path_of(connection: &Connection, file_id: i64) -> Result<(String, String), String> {
    connection
        .query_row(
            "SELECT relative_path, external_path FROM file_assets WHERE id = ?1",
            params![file_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .map_err(|error| error.to_string())
}

/// Deletes a managed file from disk and the list. A linked file is only detached:
/// its original file stays untouched at its external location.
pub fn delete_file_asset(root: &Path, connection: &Connection, file_id: i64) -> Result<(), String> {
    let (relative_path, external_path) = relative_path_of(connection, file_id)?;
    // A file already gone from disk can still leave the list.
    if external_path.is_empty() {
        if let Ok(target) = file_asset_path(root, &relative_path) {
            fs::remove_file(&target).map_err(|error| error.to_string())?;
        }
    }
    connection
        .execute("DELETE FROM file_assets WHERE id = ?1", params![file_id])
        .map_err(|error| error.to_string())?;
    Ok(())
}

/// Renames a folder on disk and every asset path inside it, nesting included.
pub fn rename_file_folder(
    root: &Path,
    connection: &Connection,
    old: &str,
    new: &str,
) -> Result<String, String> {
    let new = workspace_file_folder(new);
    if new.is_empty() {
        return Err("A folder needs a name".to_owned());
    }
    if new == old {
        return Ok(new);
    }
    if new.starts_with(&format!("{old}/")) {
        return Err("A folder cannot move into itself".to_owned());
    }
    if root.join(&new).exists() {
        return Err(format!("{new} already exists"));
    }
    let source_dir = root.join(old);
    let on_disk = source_dir.is_dir();
    if on_disk {
        fs::rename(&source_dir, root.join(&new)).map_err(|error| error.to_string())?;
    }
    let rows: Vec<(i64, String, String)> = {
        let mut statement = connection
            .prepare("SELECT id, relative_path, folder FROM file_assets")
            .map_err(|error| error.to_string())?;
        let mapped = statement
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
            .map_err(|error| error.to_string())?;
        mapped
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| error.to_string())?
    };
    let prefix = format!("{old}/");
    let swap = |value: &str| -> Option<String> {
        if value == old {
            Some(new.clone())
        } else {
            value
                .strip_prefix(&prefix)
                .map(|rest| format!("{new}/{rest}"))
        }
    };
    for (id, relative, folder) in rows {
        let next_relative = swap(&relative);
        let next_folder = swap(&folder);
        if next_relative.is_none() && next_folder.is_none() {
            continue;
        }
        if let Err(error) = connection.execute(
            "UPDATE file_assets SET relative_path = ?1, folder = ?2, updated_at = ?3 WHERE id = ?4",
            params![
                next_relative.unwrap_or(relative),
                next_folder.unwrap_or(folder),
                crate::now_unix(),
                id
            ],
        ) {
            if on_disk {
                let _ = fs::rename(root.join(&new), &source_dir);
            }
            return Err(error.to_string());
        }
    }
    Ok(new)
}

/// Renames a file and/or moves it to another workspace folder.
pub fn move_file_asset(
    root: &Path,
    connection: &Connection,
    file_id: i64,
    name: &str,
    folder: &str,
) -> Result<FileAsset, String> {
    let (relative_path, external_path) = relative_path_of(connection, file_id)?;
    if !external_path.is_empty() {
        return Err("Linked files cannot be moved or renamed from Vestra".to_owned());
    }
    let source = file_asset_path(root, &relative_path)?;
    let name = safe_segment(name, "");
    if name.is_empty() {
        return Err("A file needs a name".to_owned());
    }
    let folder = workspace_file_folder(folder);
    let target_folder = root.join(&folder);
    fs::create_dir_all(&target_folder).map_err(|error| error.to_string())?;
    let target = target_folder.join(&name);
    let next_relative = format!("{folder}/{name}");
    if next_relative == relative_path {
        return file_by_id(root, connection, file_id);
    }
    // A name that differs only in case is the same file on NTFS but can be another file on a
    // case-sensitive disk, so a case-only rename goes on only when the target is the source.
    let target_is_symlink =
        fs::symlink_metadata(&target).is_ok_and(|metadata| metadata.file_type().is_symlink());
    let same_file = target.exists()
        && !target_is_symlink
        && fs::canonicalize(&source)
            .ok()
            .is_some_and(|source_file| fs::canonicalize(&target).ok() == Some(source_file));
    let taken: bool = connection
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM file_assets WHERE relative_path = ?1 AND id != ?2)",
            params![next_relative, file_id],
            |row| row.get(0),
        )
        .map_err(|error| error.to_string())?;
    if taken || (target.exists() && !same_file) {
        return Err(format!("{name} already exists in {folder}"));
    }
    if same_file {
        // NTFS cannot rename case-only in one step, so it goes through a temporary name.
        let temporary =
            target_folder.join(format!(".vestra-rename-{file_id}-{}", std::process::id()));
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
        params![name, next_relative, folder, crate::now_unix(), file_id],
    ) {
        let _ = fs::rename(&target, &source);
        return Err(error.to_string());
    }
    file_by_id(root, connection, file_id)
}

#[path = "attachments.rs"]
mod attachments;
pub use attachments::*;
