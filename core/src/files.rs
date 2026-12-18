//! Files kept inside the workspace folder.

use std::fs;
use std::path::{Component, Path, PathBuf};
use std::process::Command;

use rusqlite::Connection;
use serde::Serialize;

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
    /// Lokasi file asli untuk lampiran linked; kosong untuk file yang disalin ke workspace.
    pub external_path: String,
    pub project_id: Option<i64>,
    pub sprint_id: Option<i64>,
}

pub const FILE_COLS: &str = "id, name, relative_path, mime_type, size_bytes, folder, preview_status, index_status, availability, updated_at, project_id, sprint_id, external_path";

pub fn map_file_row(root: &Path, row: &rusqlite::Row<'_>) -> rusqlite::Result<FileAsset> {
    let relative_path: String = row.get(2)?;
    let external_path: String = row.get(12)?;
    let absolute_path = if external_path.is_empty() {
        root.join(&relative_path)
    } else {
        PathBuf::from(&external_path)
    };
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
        external_path,
        project_id: row.get(10)?,
        sprint_id: row.get(11)?,
    })
}

/// `canonicalize` di Windows menghasilkan awalan `\\?\` yang ditolak Explorer
/// dan membingungkan saat ditampilkan.
pub fn display_path(path: &Path) -> String {
    let text = path.display().to_string();
    match text.strip_prefix(r"\\?\UNC\") {
        Some(rest) => format!(r"\\{rest}"),
        None => text.strip_prefix(r"\\?\").unwrap_or(&text).to_string(),
    }
}

/// Membuka file atau folder dengan aplikasi bawaan sistem operasi.
pub fn open_in_os(target: &Path) -> Result<(), String> {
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

/// Opens the containing folder with the file selected where the OS supports it.
pub fn reveal_in_os(target: &Path) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        Command::new("explorer.exe")
            .raw_arg(format!("/select,\"{}\"", display_path(target)))
            .spawn()
            .map_err(|error| error.to_string())?;
        return Ok(());
    }
    #[cfg(target_os = "macos")]
    {
        Command::new("open")
            .arg("-R")
            .arg(target)
            .spawn()
            .map_err(|error| error.to_string())?;
        return Ok(());
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    open_in_os(target.parent().unwrap_or(target))
}

pub fn file_asset_path(root: &Path, relative_path: &str) -> Result<PathBuf, String> {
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

impl FileAsset {
    pub fn is_linked(&self) -> bool {
        !self.external_path.is_empty()
    }

    /// Lokasi nyata asset: di dalam workspace untuk managed file, atau path aslinya
    /// untuk linked file. Linked file tidak pernah dipindah atau disalin oleh fungsi ini.
    pub fn disk_path(&self, root: &Path) -> Result<PathBuf, String> {
        if self.is_linked() {
            let path = PathBuf::from(&self.external_path);
            if path.is_absolute() {
                return Ok(path);
            }
            return Err("Linked file path is not absolute".to_string());
        }
        file_asset_path(root, &self.relative_path)
    }
}

pub fn list_file_assets(root: &Path, connection: &Connection) -> Result<Vec<FileAsset>, String> {
    let mut statement = connection
        .prepare(&format!(
            "SELECT {FILE_COLS} FROM file_assets ORDER BY updated_at DESC, id DESC"
        ))
        .map_err(|error| error.to_string())?;
    let rows = statement
        .query_map([], |row| map_file_row(root, row))
        .map_err(|error| error.to_string())?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())
}

/// A free path in `dir` for `name`: `name`, then `stem (2).ext`, `stem (3).ext` and so on.
fn free_target(dir: &Path, name: &str) -> PathBuf {
    let first = dir.join(name);
    if !first.exists() {
        return first;
    }
    let path = Path::new(name);
    let stem = path.file_stem().and_then(|v| v.to_str()).unwrap_or("file");
    let ext = path.extension().and_then(|v| v.to_str());
    (2..)
        .map(|count| {
            dir.join(match ext {
                Some(ext) => format!("{stem} ({count}).{ext}"),
                None => format!("{stem} ({count})"),
            })
        })
        .find(|target| !target.exists())
        .unwrap_or(first)
}

/// Writes `bytes` into the workspace folder `folder` under a free name and records the file.
pub fn import_file_bytes(
    root: &Path,
    connection: &Connection,
    name: &str,
    mime_type: &str,
    bytes: &[u8],
    folder: &str,
) -> Result<FileAsset, String> {
    let folder = crate::backup::safe_segment(folder, "Files");
    let name = crate::backup::safe_segment(name, "file");
    let dir = root.join(&folder);
    fs::create_dir_all(&dir).map_err(|error| error.to_string())?;
    let target = free_target(&dir, &name);
    fs::write(&target, bytes).map_err(|error| error.to_string())?;
    let stored = target
        .file_name()
        .and_then(|value| value.to_str())
        .unwrap_or("file")
        .to_owned();
    let relative = format!("{folder}/{stored}");
    connection
        .execute(
            "INSERT INTO file_assets(name, relative_path, mime_type, size_bytes, folder, preview_status, index_status, availability, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, 'unsupported', 'queued', 'available', ?6, ?6)",
            rusqlite::params![stored, relative, mime_type, bytes.len() as i64, folder, crate::now_unix()],
        )
        .map_err(|error| error.to_string())?;
    let id = connection.last_insert_rowid();
    list_file_assets(root, connection)?
        .into_iter()
        .find(|file| file.id == id)
        .ok_or_else(|| "The file was not recorded".to_owned())
}

#[cfg(test)]
mod tests {
    use super::file_asset_path;

    #[test]
    fn paths_outside_the_workspace_are_refused() {
        let root = std::env::temp_dir().join(format!("vestra-files-{}", std::process::id()));
        std::fs::create_dir_all(root.join("Files")).unwrap();
        std::fs::write(root.join("Files/a.txt"), "a").unwrap();
        assert!(file_asset_path(&root, "Files/a.txt").is_ok());
        assert!(file_asset_path(&root, "../a.txt").is_err());
        assert!(file_asset_path(&root, "/etc/hostname").is_err());
        std::fs::remove_dir_all(root).unwrap();
    }
}
