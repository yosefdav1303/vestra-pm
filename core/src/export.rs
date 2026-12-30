//! Portable exports of the workspace, and restoring a backup file into a safe folder.

use std::fs;
use std::io::Write;
use std::path::{Component, Path};

use rusqlite::backup::Backup;
use rusqlite::Connection;

use crate::backup::*;
use crate::*;

pub fn export_workspace_json(root: &Path) -> Result<String, String> {
    let (_, connection) = open_workspace_database(root)?;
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

pub fn export_notes_markdown_zip(root: &Path) -> Result<String, String> {
    let (_, connection) = open_workspace_database(root)?;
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
    let archive: String = connection
        .query_row("SELECT hex(randomblob(16))", [], |row| row.get(0))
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
            "# {}\n<!-- vestra-note {archive}:{} -->\n\n{}\n\n{}\n",
            note.title,
            note.id,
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

pub fn export_workspace_backup(root: &Path) -> Result<String, String> {
    let (_, source) = open_workspace_database(root)?;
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

pub fn export_workspace_copy(root: &Path) -> Result<String, String> {
    let (_, source) = open_workspace_database(root)?;
    let export_dir = crate::backup::restore_files::export_parent(root)?;
    let base_name = format!("Workspace-{}", now_unix());
    let copy_root = crate::backup::restore_files::new_workspace_dir(&export_dir, &base_name)?;
    ensure_layout(&copy_root)?;
    crate::backup::restore_files::mark_skill_fork_pending(&copy_root)?;
    let (target_db, reserved) = crate::backup::restore_files::reserve_database(&copy_root)?;
    drop(reserved);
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
        assistant_history_path(root),
        assistant_history_temp_path(&assistant_history_path(root)),
        assistant_history_backup_path(&assistant_history_path(root)),
    ] {
        if !history.is_file() {
            continue;
        }
        let target_history = copy_root.join(".vestra").join(
            history
                .file_name()
                .ok_or("Invalid assistant history name")?,
        );
        if let Some(parent) = target_history.parent() {
            fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
        if let Err(error) = fs::copy(&history, &target_history) {
            let _ = fs::remove_dir_all(&copy_root);
            return Err(error.to_string());
        }
    }
    let files_sql = format!(
        "SELECT relative_path FROM file_assets{}",
        managed_file_assets_where(&source, true)
    );
    let files = source
        .prepare(&files_sql)
        .map_err(|error| error.to_string())?
        .query_map([], |row| row.get::<_, String>(0))
        .map_err(|error| error.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())?;
    let mut entries: Vec<String> = Vec::new();
    let mut missing: Vec<String> = Vec::new();
    for relative_path in &files {
        let relative = Path::new(&relative_path);
        if relative.is_absolute()
            || relative
                .components()
                .any(|component| matches!(component, Component::ParentDir))
        {
            let _ = fs::remove_dir_all(&copy_root);
            return Err("Workspace file path is outside the export root".to_string());
        }
        // A file the database lists is not always on the disk anymore — it was
        // deleted or the drive is gone. One missing file must not kill the copy
        // of everything else, so it lands in the manifest's missing list instead.
        let escaped = relative_path.replace('\\', "/").replace('"', "\\\"");
        let copied = (|| -> Result<Option<String>, String> {
            let source_file = file_asset_path(root, relative_path)?;
            if !source_file.is_file() {
                return Ok(None);
            }
            let target_file = copy_root.join(relative);
            if let Some(parent) = target_file.parent() {
                fs::create_dir_all(parent).map_err(|error| error.to_string())?;
            }
            let size = fs::metadata(&source_file)
                .map_err(|error| error.to_string())?
                .len();
            fs::copy(&source_file, &target_file).map_err(|error| error.to_string())?;
            let copied_size = fs::metadata(&target_file)
                .map_err(|error| error.to_string())?
                .len();
            if copied_size != size {
                return Err("Managed file changed while exporting workspace copy".to_string());
            }
            let checksum = sha256_file(&target_file)?;
            if checksum != sha256_file(&source_file)? {
                return Err(
                    "Managed file checksum changed while exporting workspace copy".to_string(),
                );
            }
            Ok(Some(format!(
                "    {{\"path\": \"{escaped}\", \"size\": {size}, \"sha256\": \"{checksum}\"}}"
            )))
        })();
        match copied {
            Ok(Some(entry)) => entries.push(entry),
            Ok(None) => missing.push(format!(
                "    {{\"path\": \"{escaped}\", \"error\": \"file is missing\"}}"
            )),
            Err(error) => missing.push(format!(
                "    {{\"path\": \"{escaped}\", \"error\": \"{}\"}}",
                error.replace('"', "'")
            )),
        }
    }
    let manifest = format!(
        "{{\n  \"format\": \"vestra-workspace-copy-v1\",\n  \"database\": \".vestra/workspace.db\",\n  \"files\": [\n{}\n  ],\n  \"missing\": [\n{}\n  ]\n}}\n",
        entries.join(",\n"),
        missing.join(",\n"),
    );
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

/// Restore backup yang dipilih lewat dialog OS. Berbeda dengan input file web,
/// path aslinya terlihat di sini sehingga workspace copy portable juga membawa
/// lampiran dan riwayat Assistant. Workspace aktif tidak pernah ditimpa.
pub fn restore_workspace_backup_file(root: &Path, source: &Path) -> Result<String, String> {
    if source.extension().and_then(|value| value.to_str()) != Some("db") {
        return Err("Choose a Vestra workspace database (.db)".to_string());
    }
    let attachments = crate::backup::restore_files::verify_selected(source)?;
    let restored = restore_workspace_database(root, source)?;
    if let Some(attachments) = attachments {
        if let Err(error) =
            crate::backup::restore_files::copy_verified(attachments, Path::new(&restored))
        {
            return Err(format!("Restore incomplete in {restored}: {error}"));
        }
    }
    Ok(restored)
}

pub fn check_workspace_integrity(root: &Path) -> Result<String, String> {
    let (_, connection) = open_workspace_database(root)?;
    let result: String = connection
        .query_row("PRAGMA integrity_check", [], |row| row.get(0))
        .map_err(|error| error.to_string())?;
    if result == "ok" {
        Ok(result)
    } else {
        Err(format!("Workspace integrity check failed: {result}"))
    }
}
