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
    pub project_id: Option<i64>,
    pub sprint_id: Option<i64>,
}

pub const FILE_COLS: &str = "id, name, relative_path, mime_type, size_bytes, folder, preview_status, index_status, availability, updated_at, project_id, sprint_id";

pub fn map_file_row(root: &Path, row: &rusqlite::Row<'_>) -> rusqlite::Result<FileAsset> {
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
