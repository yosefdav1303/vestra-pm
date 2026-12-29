//! Local imports made by Tray or a drop onto a task.
use super::*;
use rusqlite::{OptionalExtension, TransactionBehavior};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::io;

#[derive(Clone, Debug)]
pub enum Destination {
    Files(Option<i64>),
    Task {
        id: i64,
        project: Option<i64>,
        title: String,
    },
}

impl Destination {
    pub fn task(task: &crate::Task) -> Self {
        Self::Task {
            id: task.id,
            project: task.project_id,
            title: task.title.clone(),
        }
    }

    fn validate(&self, db: &Connection) -> Result<Option<i64>, String> {
        let project = match self {
            Self::Files(id) => *id,
            Self::Task { id, project, title } => {
                let valid: bool = db.query_row(
                    "SELECT EXISTS(SELECT 1 FROM tasks WHERE id=?1 AND deleted_at IS NULL AND project_id IS ?2 AND title=?3)",
                    params![id,project,title], |row| row.get(0)
                ).map_err(|e| e.to_string())?;
                if !valid {
                    return Err("The task changed. Choose it again.".into());
                }
                *project
            }
        };
        if let Some(id) = project {
            let active: bool = db
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM projects WHERE id=?1 AND status != 'archived')",
                    [id],
                    |row| row.get(0),
                )
                .map_err(|e| e.to_string())?;
            if !active {
                return Err("Project not found".into());
            }
        }
        Ok(project)
    }
}

/// Whether the path leads to another computer. Windows takes either slash in either place, and
/// only checking such a path already makes it try to sign in there.
pub fn on_network(path: &Path) -> bool {
    let text = path.to_string_lossy();
    let mut start = text.chars().map(|c| c == '/' || c == '\\');
    start.next() == Some(true) && start.next() == Some(true)
}

pub fn local_file(path: &Path) -> bool {
    path.is_absolute() && !on_network(path) && path.is_file()
}

pub fn task_file_links(db: &Connection) -> Result<Vec<(i64, i64)>, String> {
    db.prepare("SELECT task_id,file_id FROM task_files")
        .and_then(|mut stmt| {
            stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
                .collect()
        })
        .map_err(|e| e.to_string())
}

pub fn detach_file(db: &Connection, task: i64, file: i64) -> Result<(), String> {
    db.execute(
        "DELETE FROM task_files WHERE task_id=?1 AND file_id=?2",
        [task, file],
    )
    .map(|_| ())
    .map_err(|e| e.to_string())
}

// A retry must also detect edits to the managed copy. Keep paths out of the database.
fn fingerprint(source: &Path, data: &Path) -> Result<Vec<u8>, String> {
    let mut hash = Sha256::new();
    hash.update(source.as_os_str().as_encoded_bytes());
    hash.update([0]);
    let mut input = fs::File::open(data).map_err(|e| e.to_string())?;
    io::copy(&mut input, &mut hash).map_err(|e| e.to_string())?;
    Ok(hash.finalize().to_vec())
}

fn existing(db: &Connection, relative: &str) -> Result<Option<(i64, Option<i64>)>, String> {
    db.query_row(
        "SELECT id,project_id FROM file_assets WHERE relative_path=?1",
        [relative],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )
    .optional()
    .map_err(|e| e.to_string())
}

fn reserved_paths(db: &Connection) -> Result<HashSet<String>, String> {
    // A missing file still owns its name on a case-insensitive volume.
    db.prepare("SELECT relative_path FROM file_assets WHERE folder='Files' COLLATE NOCASE")
        .and_then(|mut stmt| {
            stmt.query_map([], |row| Ok(row.get::<_, String>(0)?.to_uppercase()))?
                .collect()
        })
        .map_err(|e| e.to_string())
}

struct Copies(Vec<PathBuf>);
impl Drop for Copies {
    fn drop(&mut self) {
        for target in &self.0 {
            let _ = fs::remove_file(target);
        }
    }
}

enum Prepared {
    Existing {
        id: i64,
        relative: String,
    },
    New {
        staged: tempfile::TempPath,
        name: String,
        key: Vec<u8>,
        previous: Option<i64>,
    },
}

fn prior_import(
    db: &Connection,
    key: &[u8],
    project: Option<i64>,
) -> Result<Option<(i64, String)>, String> {
    db.query_row(
        "SELECT a.id,a.relative_path FROM file_imports i JOIN file_assets a ON a.id=i.file_id
         WHERE i.source_hash=?1 AND i.project_key=?2 AND a.project_id IS ?3",
        params![key, project.unwrap_or(0), project],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )
    .optional()
    .map_err(|e| e.to_string())
}

fn prepare_file(
    root: &Path,
    db: &Connection,
    path: &Path,
    project: Option<i64>,
) -> Result<Prepared, String> {
    if let Ok(relative) = path.strip_prefix(root) {
        let relative = relative.to_string_lossy().replace('\\', "/");
        if let Some((id, owner)) = existing(db, &relative)? {
            if owner == project {
                return Ok(Prepared::Existing { id, relative });
            }
        }
    }
    let key = fingerprint(path, path)?;
    let previous = prior_import(db, &key, project)?;
    if let Some((id, relative)) = &previous {
        if let Ok(target) = file_asset_path(root, relative) {
            if target.is_file() && fingerprint(path, &target)? == key {
                return Ok(Prepared::Existing {
                    id: *id,
                    relative: relative.clone(),
                });
            }
        }
    }
    let name = safe_segment(
        path.file_name()
            .and_then(|n| n.to_str())
            .ok_or("Invalid file name")?,
        "file",
    );
    // A file in Files can be picked by Add files while this batch is still running.
    let mut output = tempfile::NamedTempFile::new_in(file_asset_path(root, ".vestra")?)
        .map_err(|e| e.to_string())?;
    let mut input = fs::File::open(path).map_err(|e| e.to_string())?;
    io::copy(&mut input, &mut output).map_err(|e| e.to_string())?;
    output.as_file().sync_all().map_err(|e| e.to_string())?;
    let staged = output.into_temp_path();
    if fingerprint(path, &staged)? != key {
        return Err("The file changed during import.".into());
    }
    Ok(Prepared::New {
        staged,
        name,
        key,
        previous: previous.map(|(id, _)| id),
    })
}

fn publish_copy(
    root: &Path,
    mut staged: tempfile::TempPath,
    name: String,
    reserved: &mut HashSet<String>,
) -> Result<PathBuf, String> {
    let dir = file_asset_path(root, "Files")?;
    let name_path = Path::new(&name);
    let stem = name_path
        .file_stem()
        .and_then(|n| n.to_str())
        .unwrap_or(&name);
    let extension = name_path
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();
    let mut index = 0;
    loop {
        index += 1;
        let candidate = if index == 1 {
            name.clone()
        } else {
            format!("{stem} ({index}){extension}")
        };
        if !reserved.insert(format!("Files/{candidate}").to_uppercase()) {
            continue;
        }
        let target = dir.join(candidate);
        match staged.persist_noclobber(&target) {
            Ok(()) => return Ok(target),
            Err(e) if e.error.kind() == io::ErrorKind::AlreadyExists => staged = e.path,
            Err(e) => return Err(e.to_string()),
        }
    }
}

fn register_file(
    root: &Path,
    db: &Connection,
    project: Option<i64>,
    file: Prepared,
    reserved: &mut HashSet<String>,
    copies: &mut Copies,
) -> Result<i64, String> {
    let (staged, name, key, previous) = match file {
        Prepared::Existing { id, relative } => {
            if existing(db, &relative)? != Some((id, project))
                || !file_asset_path(root, &relative)?.is_file()
            {
                return Err("The file changed during import.".into());
            }
            return Ok(id);
        }
        Prepared::New {
            staged,
            name,
            key,
            previous,
        } => (staged, name, key, previous),
    };
    if prior_import(db, &key, project)?.map(|(id, _)| id) != previous {
        return Err("The file changed during import.".into());
    }
    let target = publish_copy(root, staged, name, reserved)?;
    copies.0.push(target.clone());
    let asset = record_file(root, db, &target, project)?;
    db.execute(
        "INSERT OR REPLACE INTO file_imports(source_hash,project_key,file_id) VALUES (?1,?2,?3)",
        params![key, project.unwrap_or(0), asset.id],
    )
    .map_err(|e| e.to_string())?;
    Ok(asset.id)
}

/// Publish clipboard images alongside the pending task edit or comment. If the
/// write or commit fails, Copies removes only the files created by this attempt.
pub fn commit_task_images(
    tx: rusqlite::Transaction<'_>,
    root: Option<&Path>,
    task: i64,
    images: &[&[u8]],
    finish: impl FnOnce(&Connection, &[FileAsset]) -> Result<(), String>,
) -> Result<(), String> {
    use std::io::Write;
    let mut copies = Copies(Vec::new());
    let mut assets = Vec::new();
    if !images.is_empty() {
        let root = root
            .ok_or("Workspace not found")?
            .canonicalize()
            .map_err(|e| e.to_string())?;
        let project = crate::get_task(&tx, task)?.project_id;
        let mut reserved = reserved_paths(&tx)?;
        let staging = file_asset_path(&root, ".vestra")?;
        for bytes in images {
            let mut file = tempfile::NamedTempFile::new_in(&staging).map_err(|e| e.to_string())?;
            file.write_all(bytes).map_err(|e| e.to_string())?;
            file.as_file().sync_all().map_err(|e| e.to_string())?;
            let name = format!("Task-{task}-{}.png", crate::now_unix());
            let path = publish_copy(&root, file.into_temp_path(), name, &mut reserved)?;
            copies.0.push(path.clone());
            let image = record_file(&root, &tx, &path, project)?;
            tx.execute(
                "INSERT INTO task_files(task_id,file_id) VALUES (?1,?2)",
                [task, image.id],
            )
            .map_err(|e| e.to_string())?;
            assets.push(image);
        }
    }
    finish(&tx, &assets)?;
    tx.commit().map_err(|e| e.to_string())?;
    copies.0.clear();
    Ok(())
}

pub fn import_files(
    root: &Path,
    db: &mut Connection,
    sources: &[PathBuf],
    destination: &Destination,
) -> Result<usize, String> {
    if sources.is_empty() {
        return Err("Choose an available local file.".into());
    }
    let root = root.canonicalize().map_err(|e| e.to_string())?;
    let project = destination.validate(db)?;
    let mut seen = HashSet::new();
    let mut prepared = Vec::new();
    for source in sources {
        if !local_file(source) {
            return Err("Choose an available local file.".into());
        }
        let path = source.canonicalize().map_err(|e| e.to_string())?;
        if seen.insert(path.clone()) {
            prepared.push(prepare_file(&root, db, &path, project)?);
        }
    }
    // Only metadata registration needs the write lock. Tasks may change while files copy.
    let tx = db
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|e| e.to_string())?;
    let project = destination.validate(&tx)?;
    let mut ids = HashSet::new();
    let mut reserved = reserved_paths(&tx)?;
    let mut copies = Copies(Vec::new());
    for file in prepared {
        let id = register_file(&root, &tx, project, file, &mut reserved, &mut copies)?;
        if ids.insert(id) {
            if let Destination::Task { id: task, .. } = destination {
                tx.execute(
                    "INSERT OR IGNORE INTO task_files(task_id,file_id) VALUES (?1,?2)",
                    [task, &id],
                )
                .map_err(|e| e.to_string())?;
            }
        }
    }
    tx.commit().map_err(|e| e.to_string())?;
    copies.0.clear();
    Ok(ids.len())
}
