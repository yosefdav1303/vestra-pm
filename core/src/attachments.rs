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

pub fn local_file(path: &Path) -> bool {
    let text = path.to_string_lossy();
    path.is_absolute() && !text.starts_with("//") && !text.starts_with(r"\\") && path.is_file()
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

fn import_one(
    root: &Path,
    db: &Connection,
    source: &Path,
    project: Option<i64>,
    copies: &mut Copies,
    reserved: &mut HashSet<String>,
) -> Result<i64, String> {
    if !local_file(source) {
        return Err("Choose an available local file.".into());
    }
    let path = source.canonicalize().map_err(|e| e.to_string())?;
    if let Ok(relative) = path.strip_prefix(root) {
        let relative = relative.to_string_lossy().replace('\\', "/");
        if let Some((id, owner)) = existing(db, &relative)? {
            if owner == project {
                return Ok(id);
            }
        }
    }
    let key = fingerprint(&path, &path)?;
    let previous: Option<(i64, String)> = db
        .query_row(
            "SELECT a.id,a.relative_path FROM file_imports i JOIN file_assets a ON a.id=i.file_id
         WHERE i.source_hash=?1 AND i.project_key=?2 AND a.project_id IS ?3",
            params![key, project.unwrap_or(0), project],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(|e| e.to_string())?;
    if let Some((id, relative)) = previous {
        if let Ok(target) = file_asset_path(root, &relative) {
            if target.is_file() && fingerprint(&path, &target)? == key {
                return Ok(id);
            }
        }
    }
    let dir = file_asset_path(root, "Files")?;
    let name = safe_segment(
        source
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or("Invalid file name")?,
        "file",
    );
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
    let (target, mut output) = loop {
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
        match fs::File::create_new(&target) {
            Ok(file) => break (target, file),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.to_string()),
        }
    };
    copies.0.push(target.clone());
    let mut input = fs::File::open(&path).map_err(|e| e.to_string())?;
    io::copy(&mut input, &mut output).map_err(|e| e.to_string())?;
    output.sync_all().map_err(|e| e.to_string())?;
    drop(output);
    if fingerprint(&path, &target)? != key {
        return Err("The file changed during import.".into());
    }
    let asset = record_file(root, db, &target, project)?;
    db.execute(
        "INSERT OR REPLACE INTO file_imports(source_hash,project_key,file_id) VALUES (?1,?2,?3)",
        params![key, project.unwrap_or(0), asset.id],
    )
    .map_err(|e| e.to_string())?;
    Ok(asset.id)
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
    let mut copies = Copies(Vec::new());
    let tx = db
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|e| e.to_string())?;
    let project = destination.validate(&tx)?;
    let mut ids = HashSet::new();
    let mut reserved = reserved_paths(&tx)?;
    for source in sources {
        let id = import_one(&root, &tx, source, project, &mut copies, &mut reserved)?;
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
