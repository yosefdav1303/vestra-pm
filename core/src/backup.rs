//! Restore points, portable exports and restoring a backup into a safe folder.

use std::fs;
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::sync::Mutex;

use rusqlite::backup::Backup;
use rusqlite::{Connection, OpenFlags};
use serde::Serialize;
use sha2::{Digest, Sha256};

use crate::*;

static BACKUP_LOCK: Mutex<()> = Mutex::new(());

pub(crate) fn open_workspace_database(root: &Path) -> Result<(PathBuf, Connection), String> {
    ensure_layout(root)?;
    Ok((root.to_path_buf(), open_database(&database_path(root))?))
}

#[derive(Clone, Debug, Serialize)]
pub struct BackupSafetyStatus {
    pub enabled: bool,
    pub last_backup_at: Option<i64>,
    pub retention_days: i64,
    pub snapshot_count: i64,
    pub total_bytes: i64,
    pub integrity: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct WorkspaceSnapshot {
    pub path: String,
    pub name: String,
    pub source: String,
    pub created_at: i64,
    pub size_bytes: i64,
    pub note_count: i64,
    pub task_count: i64,
    pub copied_attachments: i64,
    pub missing_attachments: i64,
    pub error_attachments: i64,
    pub integrity: String,
}

pub(crate) fn safe_segment(value: &str, fallback: &str) -> String {
    let segment: String = value
        .trim()
        .chars()
        .filter(|character| {
            // Semua huruf dan tanda diterima kecuali yang dilarang nama file
            // Windows.
            !character.is_control()
                && !matches!(
                    character,
                    '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|'
                )
        })
        .collect();
    let segment = segment.trim().trim_matches('.');
    if segment.is_empty() {
        fallback.to_string()
    } else {
        segment.to_string()
    }
}

/// Folder di dalam workspace, mis. `Files/Invoices` atau `Projects/Website`.
/// Bagian pertama harus salah satu folder akar; selain itu jatuh ke `Files`.

pub(crate) fn assistant_history_path(root: &Path) -> PathBuf {
    root.join(".vestra").join("assistant-history.json")
}

pub(crate) fn assistant_history_temp_path(path: &Path) -> PathBuf {
    path.with_extension("json.tmp")
}

pub(crate) fn assistant_history_backup_path(path: &Path) -> PathBuf {
    path.with_extension("json.bak")
}

pub(crate) fn sha256_file(path: &Path) -> Result<String, String> {
    let mut file = fs::File::open(path).map_err(|error| error.to_string())?;
    let mut hasher = Sha256::new();
    let mut buffer = [0_u8; 64 * 1024];
    loop {
        let count = file.read(&mut buffer).map_err(|error| error.to_string())?;
        if count == 0 {
            break;
        }
        hasher.update(&buffer[..count]);
    }
    Ok(format!("{:x}", hasher.finalize()))
}

pub(crate) fn write_database_backup(source: &Connection, target_path: &Path) -> Result<(), String> {
    let result = (|| -> Result<(), String> {
        let mut target = Connection::open(target_path).map_err(|error| error.to_string())?;
        {
            let backup = Backup::new(source, &mut target).map_err(|error| error.to_string())?;
            backup
                .run_to_completion(100, std::time::Duration::from_millis(10), None)
                .map_err(|error| error.to_string())?;
        }
        let integrity: String = target
            .query_row("PRAGMA integrity_check", [], |row| row.get(0))
            .map_err(|error| error.to_string())?;
        if integrity != "ok" {
            return Err(format!("Backup integrity check failed: {integrity}"));
        }
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(target_path);
    }
    result
}

pub(crate) fn backup_directory(root: &Path) -> PathBuf {
    root.join(".vestra").join("backups")
}

pub(crate) fn snapshot_created_at(path: &Path) -> i64 {
    if let Some(stem) = path.file_stem().and_then(|value| value.to_str()) {
        if let Some(stamp) = stem
            .strip_prefix("snapshot-")
            .or_else(|| stem.strip_prefix("workspace-"))
            .and_then(|value| value.parse::<i64>().ok())
        {
            return stamp;
        }
    }
    fs::metadata(path)
        .and_then(|metadata| metadata.modified())
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map(|duration| duration.as_secs() as i64)
        .unwrap_or_default()
}

pub(crate) fn snapshot_companion_path(path: &Path) -> PathBuf {
    path.with_file_name(format!(
        "{}-files",
        path.file_stem()
            .and_then(|value| value.to_str())
            .unwrap_or("snapshot")
    ))
}

pub(crate) fn snapshot_manifest_path(path: &Path) -> PathBuf {
    path.with_file_name(format!(
        "{}-files.json",
        path.file_stem()
            .and_then(|value| value.to_str())
            .unwrap_or("snapshot")
    ))
}

pub(crate) fn count_files(path: &Path) -> i64 {
    if path.is_file() {
        return 1;
    }
    let Ok(entries) = fs::read_dir(path) else {
        return 0;
    };
    entries
        .filter_map(|entry| entry.ok())
        .map(|entry| count_files(&entry.path()))
        .sum()
}

pub(crate) fn attachment_counts(path: &Path, file_asset_count: i64) -> (i64, i64, i64) {
    if let Ok(raw) = fs::read_to_string(snapshot_manifest_path(path)) {
        if let Ok(value) = serde_json::from_str::<serde_json::Value>(&raw) {
            let copied = value
                .get("copied")
                .and_then(|items| items.as_array())
                .map(|items| items.len() as i64)
                .unwrap_or(0);
            let missing = value
                .get("missing")
                .and_then(|items| items.as_array())
                .map(|items| items.len() as i64)
                .unwrap_or(0);
            let errors = value
                .get("errors")
                .and_then(|items| items.as_array())
                .map(|items| items.len() as i64)
                .unwrap_or(0);
            return (copied, missing, errors);
        }
    }
    let copied = count_files(&snapshot_companion_path(path));
    let missing = if copied >= file_asset_count {
        0
    } else {
        file_asset_count - copied
    };
    (copied, missing, 0)
}

pub(crate) fn snapshot_copied_attachment_keys(path: &Path) -> Vec<(String, String)> {
    let Ok(raw) = fs::read_to_string(snapshot_manifest_path(path)) else {
        return Vec::new();
    };
    let Ok(value) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return Vec::new();
    };
    value
        .get("copied")
        .and_then(|items| items.as_array())
        .map(|items| {
            items
                .iter()
                .filter_map(|item| {
                    let relative_path = item.get("path").and_then(|path| path.as_str())?;
                    let checksum = item
                        .get("sha256")
                        .and_then(|checksum| checksum.as_str())
                        .map(|checksum| checksum.to_string())
                        // Manifest lama belum menyimpan checksum. Hitung dari
                        // file companion supaya path yang dipakai ulang oleh
                        // attachment berbeda tidak dianggap salinan yang sama.
                        .or_else(|| {
                            let relative = checked_relative_path(relative_path).ok()?;
                            sha256_file(&snapshot_companion_path(path).join(relative)).ok()
                        })?;
                    Some((relative_path.to_string(), checksum))
                })
                .collect()
        })
        .unwrap_or_default()
}

pub(crate) fn inspect_snapshot(path: &Path, source: &str) -> Option<WorkspaceSnapshot> {
    if path.extension().and_then(|value| value.to_str()) != Some("db") {
        return None;
    }
    let connection = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY).ok()?;
    let is_workspace: i64 = connection
        .query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'schema_migrations'",
            [],
            |row| row.get(0),
        )
        .ok()?;
    if is_workspace == 0 {
        return None;
    }
    let integrity: String = connection
        .query_row("PRAGMA integrity_check", [], |row| row.get(0))
        .unwrap_or_else(|_| "unreadable".to_string());
    let note_count: i64 = connection
        .query_row("SELECT COUNT(*) FROM notes", [], |row| row.get(0))
        .unwrap_or(0);
    let task_count: i64 = connection
        .query_row("SELECT COUNT(*) FROM tasks", [], |row| row.get(0))
        .unwrap_or(0);
    let file_asset_count: i64 = connection
        .query_row(
            "SELECT COUNT(*) FROM file_assets WHERE external_path = ''",
            [],
            |row| row.get(0),
        )
        .or_else(|_| connection.query_row("SELECT COUNT(*) FROM file_assets", [], |row| row.get(0)))
        .unwrap_or(0);
    let (copied_attachments, missing_attachments, error_attachments) =
        attachment_counts(path, file_asset_count);
    let size_bytes = fs::metadata(path)
        .map(|metadata| metadata.len() as i64)
        .unwrap_or(0);
    Some(WorkspaceSnapshot {
        path: path.display().to_string(),
        name: path
            .file_name()
            .and_then(|value| value.to_str())
            .unwrap_or("snapshot.db")
            .to_string(),
        source: source.to_string(),
        created_at: snapshot_created_at(path),
        size_bytes,
        note_count,
        task_count,
        copied_attachments,
        missing_attachments,
        error_attachments,
        integrity,
    })
}

pub(crate) fn collect_snapshots(root: &Path) -> Result<Vec<WorkspaceSnapshot>, String> {
    let mut snapshots = Vec::new();
    for (directory, source) in [
        (backup_directory(root), "automatic"),
        (root.join("Exports"), "manual"),
    ] {
        if !directory.exists() {
            continue;
        }
        for entry in fs::read_dir(&directory).map_err(|error| error.to_string())? {
            let path = entry.map_err(|error| error.to_string())?.path();
            if path.is_file() {
                if let Some(snapshot) = inspect_snapshot(&path, source) {
                    snapshots.push(snapshot);
                }
            }
        }
    }
    snapshots.sort_by(|a, b| b.created_at.cmp(&a.created_at));
    Ok(snapshots)
}

pub(crate) fn checked_relative_path(relative_path: &str) -> Result<PathBuf, String> {
    let relative = Path::new(relative_path);
    if relative.is_absolute()
        || relative
            .components()
            .any(|component| matches!(component, Component::ParentDir))
    {
        return Err("File path is outside the workspace".to_string());
    }
    Ok(relative.to_path_buf())
}

pub(crate) fn workspace_fingerprint(
    root: &Path,
    connection: &Connection,
) -> Result<String, String> {
    let database = database_path(root);
    let wal = database.with_extension("db-wal");
    let mut combined = String::new();
    for path in [database, wal] {
        if path.is_file() {
            combined.push_str(&sha256_file(&path)?);
            combined.push(':');
        }
    }
    // Attachment ikut menentukan apakah workspace berubah. Metadata dipakai
    // supaya tick berkala tidak membaca ulang semua file besar; mtime+size
    // berubah pada edit file normal.
    let mut statement = connection
        .prepare("SELECT relative_path, external_path FROM file_assets ORDER BY relative_path")
        .map_err(|error| error.to_string())?;
    let rows = statement
        .query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)))
        .map_err(|error| error.to_string())?;
    for row in rows {
        let (relative_path, external_path) = row.map_err(|error| error.to_string())?;
        combined.push_str(&relative_path);
        combined.push('=');
        let file_path = if external_path.is_empty() {
            checked_relative_path(&relative_path)
                .ok()
                .map(|relative| root.join(relative))
        } else {
            Some(PathBuf::from(external_path))
        };
        let metadata = file_path.as_ref().and_then(|path| fs::metadata(path).ok());
        if let (Some(path), Some(metadata)) = (file_path, metadata) {
            let modified = metadata
                .modified()
                .ok()
                .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
                .map(|duration| duration.as_nanos())
                .unwrap_or(0);
            let readable = fs::File::open(&path)
                .and_then(|mut file| {
                    let mut byte = [0_u8; 1];
                    file.read(&mut byte).map(|_| ())
                })
                .is_ok();
            combined.push_str(&format!(
                "{}:{}:{};",
                metadata.len(),
                modified,
                if readable { 1 } else { 0 }
            ));
        } else {
            combined.push_str("missing;");
        }
    }
    let mut hasher = Sha256::new();
    hasher.update(combined.as_bytes());
    Ok(format!("{:x}", hasher.finalize()))
}

pub(crate) fn backup_state_path(root: &Path) -> PathBuf {
    backup_directory(root).join("content.sha256")
}

pub(crate) fn copy_directory_contents(source: &Path, target: &Path) -> Result<(), String> {
    if !source.exists() {
        return Ok(());
    }
    fs::create_dir_all(target).map_err(|error| error.to_string())?;
    for entry in fs::read_dir(source).map_err(|error| error.to_string())? {
        let path = entry.map_err(|error| error.to_string())?.path();
        let destination = target.join(path.file_name().ok_or("Invalid backup file name")?);
        if path.is_dir() {
            copy_directory_contents(&path, &destination)?;
        } else if path.is_file() {
            if let Some(parent) = destination.parent() {
                fs::create_dir_all(parent).map_err(|error| error.to_string())?;
            }
            fs::copy(&path, &destination).map_err(|error| error.to_string())?;
        }
    }
    Ok(())
}

pub(crate) fn file_assets_have_external_path(connection: &Connection) -> bool {
    connection
        .prepare("PRAGMA table_info(file_assets)")
        .and_then(|mut columns| {
            columns
                .query_map([], |row| row.get::<_, String>(1))?
                .collect::<Result<Vec<_>, _>>()
        })
        .is_ok_and(|names| names.iter().any(|name| name == "external_path"))
}

/// Where clause for files Vestra manages inside the workspace. Portable backups
/// from older versions do not have `external_path` yet, so the column is checked first.
pub(crate) fn managed_file_assets_where(connection: &Connection, only_available: bool) -> String {
    let mut clauses = Vec::new();
    if only_available {
        clauses.push("availability = 'available'");
    }
    if file_assets_have_external_path(connection) {
        clauses.push("external_path = ''");
    }
    if clauses.is_empty() {
        String::new()
    } else {
        format!(" WHERE {}", clauses.join(" AND "))
    }
}

pub(crate) fn copy_snapshot_attachments(
    connection: &Connection,
    root: &Path,
    companion: &Path,
    manifest: &Path,
) -> Result<(), String> {
    fs::create_dir_all(companion).map_err(|error| error.to_string())?;
    let mut statement = connection
        .prepare("SELECT relative_path FROM file_assets WHERE external_path = '' ORDER BY relative_path")
        .map_err(|error| error.to_string())?;
    let rows = statement
        .query_map([], |row| row.get::<_, String>(0))
        .map_err(|error| error.to_string())?;
    let mut copied = Vec::new();
    let mut missing = Vec::new();
    let mut errors = Vec::new();
    for row in rows {
        let relative_path = row.map_err(|error| error.to_string())?;
        let result = (|| -> Result<Option<(u64, String)>, String> {
            let relative = checked_relative_path(&relative_path)?;
            if !root.join(&relative).is_file() {
                return Ok(None);
            }
            let source = file_asset_path(root, &relative_path)?;
            let target = companion.join(&relative);
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent).map_err(|error| error.to_string())?;
            }
            fs::copy(&source, &target).map_err(|error| error.to_string())?;
            let size = fs::metadata(&target)
                .map(|metadata| metadata.len())
                .unwrap_or(0);
            let checksum = sha256_file(&target)?;
            Ok(Some((size, checksum)))
        })();
        match result {
            Ok(Some((size, checksum))) => copied.push(serde_json::json!({
                "path": relative_path,
                "size": size,
                "sha256": checksum,
            })),
            Ok(None) => missing.push(serde_json::json!({
                "path": relative_path,
                "error": "file is missing",
            })),
            Err(error) => errors.push(serde_json::json!({
                "path": relative_path,
                "error": error,
            })),
        }
    }
    let payload = serde_json::json!({
        "format": "vestra-snapshot-files-v1",
        "copied": copied,
        "missing": missing,
        "errors": errors,
    });
    fs::write(
        manifest,
        serde_json::to_string_pretty(&payload).map_err(|error| error.to_string())?,
    )
    .map_err(|error| error.to_string())?;
    Ok(())
}

pub(crate) fn create_workspace_snapshot_impl(root: &Path) -> Result<String, String> {
    let (_, source) = open_workspace_database(root)?;
    let fingerprint = workspace_fingerprint(root, &source)?;
    let directory = backup_directory(root);
    fs::create_dir_all(&directory).map_err(|error| error.to_string())?;
    let base_name = format!("snapshot-{}", now_unix());
    let mut suffix = 0;
    let (target_path, temp_path, companion, staging_companion, manifest, staging_manifest) = loop {
        let stem = if suffix == 0 {
            base_name.clone()
        } else {
            format!("{base_name}-{suffix}")
        };
        let target = directory.join(format!("{stem}.db"));
        let temp = directory.join(format!("{stem}.tmp"));
        let companion = directory.join(format!("{stem}-files"));
        let staging_companion = directory.join(format!("{stem}-files-incomplete"));
        let manifest = directory.join(format!("{stem}-files.json"));
        let staging_manifest = directory.join(format!("{stem}-files-incomplete.json"));
        if !target.exists()
            && !temp.exists()
            && !companion.exists()
            && !staging_companion.exists()
            && !manifest.exists()
            && !staging_manifest.exists()
        {
            break (
                target,
                temp,
                companion,
                staging_companion,
                manifest,
                staging_manifest,
            );
        }
        suffix += 1;
    };
    let cleanup_incomplete = |include_final: bool| {
        let _ = fs::remove_file(&temp_path);
        let _ = fs::remove_file(&staging_manifest);
        let _ = fs::remove_dir_all(&staging_companion);
        if include_final {
            let _ = fs::remove_file(&target_path);
            let _ = fs::remove_file(&manifest);
            let _ = fs::remove_dir_all(&companion);
        }
    };
    if let Err(error) = write_database_backup(&source, &temp_path)
        .and_then(|_| {
            copy_snapshot_attachments(&source, root, &staging_companion, &staging_manifest)
        })
        .and_then(|_| fs::rename(&staging_companion, &companion).map_err(|error| error.to_string()))
        .and_then(|_| fs::rename(&staging_manifest, &manifest).map_err(|error| error.to_string()))
        .and_then(|_| fs::rename(&temp_path, &target_path).map_err(|error| error.to_string()))
    {
        cleanup_incomplete(true);
        return Err(error);
    }
    // Fingerprint juga memuat bit readability tiap attachment. Karena itu
    // snapshot dengan copy error tetap boleh menyimpan fingerprint: selama
    // file tetap unreadable tidak ada retry duplikat, sedangkan saat file
    // kembali readable fingerprint berubah dan backup retry otomatis dibuat.
    fs::write(backup_state_path(root), fingerprint).map_err(|error| error.to_string())?;

    // Retention hanya menghitung snapshot otomatis. Export manual di folder
    // Exports tidak boleh menggusur restore point otomatis.
    let cutoff = now_unix() - 30 * 24 * 60 * 60;
    let automatic = collect_snapshots(root)?
        .into_iter()
        .filter(|snapshot| snapshot.source == "automatic")
        .collect::<Vec<_>>();
    let mut complete_index = 0;
    let mut incomplete_index = 0;
    let mut preserved_attachment_keys = std::collections::HashSet::new();
    for snapshot in automatic {
        let incomplete = snapshot.error_attachments > 0;
        let remove = if incomplete {
            incomplete_index += 1;
            // Retry error tidak boleh menumpuk tanpa batas, tetapi snapshot
            // incomplete terbaru tetap disimpan karena memuat data terbaru.
            incomplete_index > 5
        } else {
            complete_index += 1;
            // Kuota utama menghitung snapshot tanpa copy error. Snapshot yang
            // berisi attachment unik tetap dipertahankan di luar kuota supaya
            // penghapusan file di workspace tidak ikut menghapus satu-satunya
            // salinan recovery.
            complete_index > 42 || (complete_index > 5 && snapshot.created_at < cutoff)
        };
        let snapshot_path = Path::new(&snapshot.path);
        let copied_paths = snapshot_copied_attachment_keys(snapshot_path);
        let has_unique_attachment = copied_paths
            .iter()
            .any(|path| !preserved_attachment_keys.contains(path));
        if remove && !has_unique_attachment {
            let _ = fs::remove_file(snapshot_path);
            let _ = fs::remove_file(snapshot_manifest_path(snapshot_path));
            let _ = fs::remove_dir_all(snapshot_companion_path(snapshot_path));
        } else {
            preserved_attachment_keys.extend(copied_paths);
        }
    }
    Ok(target_path.display().to_string())
}

pub(crate) fn backup_destination_writable(root: &Path) -> bool {
    let directory = backup_directory(root);
    if fs::create_dir_all(&directory).is_err() {
        return false;
    }
    let probe = directory.join(format!(".write-probe-{}", now_unix()));
    let writable = fs::write(&probe, b"probe").is_ok();
    let _ = fs::remove_file(probe);
    writable
}

pub(crate) fn create_workspace_snapshot(root: &Path) -> Result<String, String> {
    let _guard = BACKUP_LOCK.lock().map_err(|error| error.to_string())?;
    create_workspace_snapshot_impl(root)
}

pub fn auto_backup_tick_impl(root: &Path) -> Result<bool, String> {
    let _guard = BACKUP_LOCK.lock().map_err(|error| error.to_string())?;
    let (_, connection) = open_workspace_database(root)?;
    let enabled = read_setting(&connection, "backup.auto_enabled")?
        .unwrap_or_else(|| "true".to_string())
        != "false";
    if !enabled {
        return Ok(false);
    }
    let latest_snapshot = collect_snapshots(root)?
        .into_iter()
        .filter(|snapshot| snapshot.source == "automatic")
        .max_by_key(|snapshot| snapshot.created_at);
    let latest = latest_snapshot
        .as_ref()
        .map(|snapshot| snapshot.created_at)
        .unwrap_or(0);
    if now_unix() - latest < 15 * 60 {
        return Ok(false);
    }
    let fingerprint = workspace_fingerprint(root, &connection)?;
    if latest > 0
        && fs::read_to_string(backup_state_path(root))
            .map(|saved| saved == fingerprint)
            .unwrap_or(false)
    {
        let retry_copy_errors = latest_snapshot
            .as_ref()
            .map(|snapshot| {
                snapshot.error_attachments > 0
                    && now_unix() - snapshot.created_at >= 60 * 60
                    && backup_destination_writable(root)
            })
            .unwrap_or(false);
        if !retry_copy_errors {
            return Ok(false);
        }
    }
    create_workspace_snapshot_impl(root)?;
    Ok(true)
}

pub fn backup_workspace_now(root: &Path) -> Result<String, String> {
    create_workspace_snapshot(root)
}

pub fn backup_safety_status(root: &Path) -> Result<BackupSafetyStatus, String> {
    ensure_layout(root)?;
    let snapshots = collect_snapshots(root)?;
    let automatic: Vec<_> = snapshots
        .iter()
        .filter(|snapshot| snapshot.source == "automatic")
        .collect();
    let mut enabled = true;
    let mut integrity = "error".to_string();
    if let Ok((_, connection)) = open_workspace_database(root) {
        enabled = read_setting(&connection, "backup.auto_enabled")?
            .unwrap_or_else(|| "true".to_string())
            != "false";
        integrity = connection
            .query_row("PRAGMA integrity_check", [], |row| row.get(0))
            .unwrap_or_else(|_| "error".to_string());
    }
    Ok(BackupSafetyStatus {
        enabled,
        last_backup_at: automatic.iter().map(|snapshot| snapshot.created_at).max(),
        retention_days: 30,
        snapshot_count: automatic.len() as i64,
        total_bytes: automatic.iter().map(|snapshot| snapshot.size_bytes).sum(),
        integrity,
    })
}

pub fn set_auto_backup_enabled(root: &Path, enabled: bool) -> Result<BackupSafetyStatus, String> {
    let (_, connection) = open_workspace_database(root)?;
    write_setting(
        &connection,
        "backup.auto_enabled",
        if enabled { "true" } else { "false" },
    )?;
    backup_safety_status(root)
}

pub fn list_workspace_snapshots(root: &Path) -> Result<Vec<WorkspaceSnapshot>, String> {
    ensure_layout(root)?;
    collect_snapshots(root)
}

pub(crate) fn validate_workspace_db_path(root: &Path, path: &str) -> Result<PathBuf, String> {
    let canonical_root = fs::canonicalize(root).map_err(|error| error.to_string())?;
    let target = fs::canonicalize(path).map_err(|error| error.to_string())?;
    if !target.starts_with(&canonical_root) {
        return Err("Snapshot path is outside the workspace".to_string());
    }
    if target.extension().and_then(|value| value.to_str()) != Some("db") {
        return Err("Choose a workspace database snapshot".to_string());
    }
    Ok(target)
}

pub(crate) fn restore_workspace_backup_bytes(
    root: &Path,
    bytes: Vec<u8>,
) -> Result<String, String> {
    const MAX_BACKUP_BYTES: usize = 100 * 1024 * 1024;
    if bytes.len() > MAX_BACKUP_BYTES {
        return Err("Backup files larger than 100 MB are not supported".to_string());
    }
    ensure_layout(root)?;
    let stamp = now_unix();
    let base_name = format!("Restored-{stamp}");
    let mut restore_root = root.join(&base_name);
    let mut suffix = 1;
    while restore_root.exists() {
        restore_root = root.join(format!("{base_name}-{suffix}"));
        suffix += 1;
    }
    ensure_layout(&restore_root)?;
    let database = database_path(&restore_root);
    fs::write(&database, bytes).map_err(|error| error.to_string())?;
    let connection = match Connection::open(&database) {
        Ok(connection) => connection,
        Err(error) => {
            let _ = fs::remove_dir_all(&restore_root);
            return Err(error.to_string());
        }
    };
    let is_database: i64 = connection
        .query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'schema_migrations'",
            [],
            |row| row.get(0),
        )
        .map_err(|error| error.to_string())?;
    if is_database == 0 {
        drop(connection);
        let _ = fs::remove_dir_all(&restore_root);
        return Err("The selected file is not a Vestra workspace database".to_string());
    }
    let integrity: String = connection
        .query_row("PRAGMA integrity_check", [], |row| row.get(0))
        .map_err(|error| error.to_string())?;
    if integrity != "ok" {
        drop(connection);
        let _ = fs::remove_dir_all(&restore_root);
        return Err(format!("Restore integrity check failed: {integrity}"));
    }
    drop(connection);
    Ok(restore_root.display().to_string())
}

pub fn restore_workspace_snapshot(root: &Path, path: String) -> Result<String, String> {
    let target = validate_workspace_db_path(root, &path)?;
    let bytes = fs::read(&target).map_err(|error| error.to_string())?;
    let restored = restore_workspace_backup_bytes(root, bytes)?;
    let companion = snapshot_companion_path(&target);
    if companion.is_dir() {
        copy_directory_contents(&companion, Path::new(&restored))?;
    }
    Ok(restored)
}
