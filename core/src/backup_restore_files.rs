//! Restore only exact, known managed attachments. A snapshot's companion is
//! data, not an independent workspace or arbitrary directory to copy.
use super::*;
use std::collections::{BTreeMap, BTreeSet};
use std::io::{Read, Write};

const BAD: &str = "Backup contains an unverified, linked, or unexpected file path.";
const MISSING: &str = "Backup is missing a recorded attachment; no complete restore was made.";
const CHANGED: &str = "Backup attachment changed or its checksum does not match.";

pub(crate) fn linked(meta: &fs::Metadata) -> bool {
    if meta.file_type().is_symlink() {
        return true;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if meta.file_attributes() & 0x400 != 0 {
            return true;
        }
    }
    false
}
fn same_path(a: &Path, b: &Path) -> bool {
    #[cfg(windows)]
    {
        a.to_string_lossy()
            .eq_ignore_ascii_case(&b.to_string_lossy())
    }
    #[cfg(not(windows))]
    {
        a == b
    }
}

fn normal_key(path: &Path) -> Result<String, String> {
    let mut names = Vec::new();
    for part in path.components() {
        let Component::Normal(name) = part else {
            return Err(BAD.into());
        };
        let name = name.to_str().ok_or(BAD)?;
        #[cfg(windows)]
        if name.contains(':') {
            return Err(BAD.into());
        }
        names.push(name);
    }
    if names.is_empty() {
        return Err(BAD.into());
    }
    let value = names.join("/");
    #[cfg(windows)]
    {
        Ok(value.to_lowercase())
    }
    #[cfg(not(windows))]
    {
        Ok(value)
    }
}

fn asset_path(raw: &str) -> Result<PathBuf, String> {
    let path = Path::new(raw);
    normal_key(path)?;
    let mut parts = path.components();
    if !matches!(
        parts.next().and_then(|part| part.as_os_str().to_str()),
        Some("Notes" | "Projects" | "Files" | "Exports")
    ) || parts.next().is_none()
    {
        return Err(BAD.into());
    }
    Ok(path.to_owned())
}

/// Immediate canonical child, regular directory/file only, no junction/reparse
/// or alias even if the destination happens to remain inside the workspace.
fn child(parent: &Path, name: &std::ffi::OsStr, directory: bool) -> Result<PathBuf, String> {
    let path = parent.join(name);
    let meta = fs::symlink_metadata(&path).map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            MISSING.to_owned()
        } else {
            BAD.to_owned()
        }
    })?;
    if linked(&meta) || (directory && !meta.is_dir()) || (!directory && !meta.is_file()) {
        return Err(BAD.into());
    }
    let resolved = path.canonicalize().map_err(|_| BAD.to_owned())?;
    if !same_path(&resolved, &path)
        || !resolved
            .parent()
            .is_some_and(|actual| same_path(actual, parent))
    {
        return Err(BAD.into());
    }
    Ok(resolved)
}

/// Reserve a genuinely new child, even when a dangling link already uses a
/// candidate name. The app never writes into a preexisting workspace folder.
pub(crate) fn new_workspace_dir(parent: &Path, base_name: &str) -> Result<PathBuf, String> {
    let parent = parent.canonicalize().map_err(|_| BAD.to_owned())?;
    for suffix in 0..10000 {
        let name = if suffix == 0 {
            base_name.to_owned()
        } else {
            format!("{base_name}-{suffix}")
        };
        let path = parent.join(&name);
        match fs::create_dir(&path) {
            Ok(()) => return child(&parent, std::ffi::OsStr::new(&name), true),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.to_string()),
        }
    }
    Err(BAD.into())
}

pub(crate) fn export_parent(root: &Path) -> Result<PathBuf, String> {
    child(
        &root.canonicalize().map_err(|_| BAD.to_owned())?,
        std::ffi::OsStr::new("Exports"),
        true,
    )
}
fn fresh_root(root: &Path) -> Result<PathBuf, String> {
    let meta = fs::symlink_metadata(root).map_err(|_| BAD.to_owned())?;
    let canonical = root.canonicalize().map_err(|_| BAD.to_owned())?;
    if linked(&meta) || !meta.is_dir() || !same_path(&canonical, root) {
        return Err(BAD.into());
    }
    Ok(canonical)
}

pub(crate) fn reserve_database(root: &Path) -> Result<(PathBuf, fs::File), String> {
    let root = fresh_root(root)?;
    let vestra = child(&root, std::ffi::OsStr::new(".vestra"), true)?;
    let target = vestra.join("workspace.db");
    let file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&target)
        .map_err(|_| BAD.to_owned())?;
    child(&vestra, std::ffi::OsStr::new("workspace.db"), false)?;
    Ok((target, file))
}

pub(super) fn copy_database(source: &Path, root: &Path) -> Result<(), String> {
    let parent = source
        .parent()
        .ok_or(BAD)?
        .canonicalize()
        .map_err(|_| BAD.to_owned())?;
    let relative = PathBuf::from(source.file_name().ok_or(BAD)?);
    let mut input = open_regular(&parent, &relative)?;
    let (_, mut output) = reserve_database(root)?;
    std::io::copy(&mut input, &mut output).map_err(|e| e.to_string())?;
    output.sync_all().map_err(|e| e.to_string())?;
    Ok(())
}

fn checked_file(base: &Path, relative: &Path) -> Result<PathBuf, String> {
    normal_key(relative)?;
    let mut parent = base.to_owned();
    let mut parts = relative.components().peekable();
    while let Some(Component::Normal(name)) = parts.next() {
        parent = child(&parent, name, parts.peek().is_some())?;
    }
    Ok(parent)
}

fn open_regular(base: &Path, relative: &Path) -> Result<fs::File, String> {
    let path = checked_file(base, relative)?;
    let mut options = fs::OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.custom_flags(0x00200000);
    }
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    let file = options.open(&path).map_err(|_| BAD.to_owned())?;
    let meta = file.metadata().map_err(|_| BAD.to_owned())?;
    if linked(&meta) || !meta.is_file() || !same_path(&checked_file(base, relative)?, &path) {
        return Err(BAD.into());
    }
    Ok(file)
}

fn hash_reader(mut source: impl Read) -> Result<String, String> {
    let mut hash = Sha256::new();
    let mut buf = [0_u8; 64 * 1024];
    loop {
        let count = source.read(&mut buf).map_err(|e| e.to_string())?;
        if count == 0 {
            break;
        }
        hash.update(&buf[..count]);
    }
    Ok(format!("{:x}", hash.finalize()))
}

pub(super) fn snapshot_path(root: &Path, path: &Path) -> Result<PathBuf, String> {
    let canonical = root.canonicalize().map_err(|e| e.to_string())?;
    let relative = path
        .strip_prefix(root)
        .or_else(|_| path.strip_prefix(&canonical))
        .map_err(|_| "Snapshot path is outside the workspace".to_owned())?;
    let file = checked_file(&canonical, relative)?;
    if file.extension().and_then(|value| value.to_str()) != Some("db") {
        return Err("Choose a workspace database snapshot".into());
    }
    Ok(file)
}

fn known_assets(
    db: &Connection,
    only_available: bool,
) -> Result<BTreeMap<String, PathBuf>, String> {
    let sql = format!(
        "SELECT relative_path FROM file_assets{} ORDER BY relative_path",
        managed_file_assets_where(db, only_available)
    );
    let mut stmt = db.prepare(&sql).map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |row| row.get::<_, String>(0))
        .map_err(|e| e.to_string())?;
    let mut result = BTreeMap::new();
    for raw in rows {
        let relative = asset_path(&raw.map_err(|e| e.to_string())?)?;
        if result.insert(normal_key(&relative)?, relative).is_some() {
            return Err(BAD.into());
        }
    }
    Ok(result)
}

fn visit(
    base: &Path,
    dir: &Path,
    prefix: &Path,
    expected: &BTreeMap<String, PathBuf>,
    dirs: &BTreeSet<String>,
    seen: &mut BTreeSet<String>,
) -> Result<(), String> {
    for entry in fs::read_dir(dir).map_err(|_| BAD.to_owned())? {
        let entry = entry.map_err(|_| BAD.to_owned())?;
        let relative = prefix.join(entry.file_name());
        let key = normal_key(&relative)?;
        let meta = fs::symlink_metadata(entry.path()).map_err(|_| BAD.to_owned())?;
        if linked(&meta) {
            return Err(BAD.into());
        }
        if meta.is_dir() {
            if !dirs.contains(&key) {
                return Err(BAD.into());
            }
            let verified = child(dir, &entry.file_name(), true)?;
            visit(base, &verified, &relative, expected, dirs, seen)?;
        } else if meta.is_file() {
            checked_file(base, expected.get(&key).ok_or(BAD)?)?;
            if !seen.insert(key) {
                return Err(BAD.into());
            }
        } else {
            return Err(BAD.into());
        }
    }
    Ok(())
}

#[derive(Debug)]
struct Attachment {
    relative: PathBuf,
    digest: String,
}
#[derive(Debug)]
pub(crate) struct Verified {
    base: Option<PathBuf>,
    files: Vec<Attachment>,
    history: Vec<Attachment>,
    db_digest: String,
    only_available: bool,
}

pub(super) fn verify_snapshot(snapshot: &Path) -> Result<Verified, String> {
    let parent = snapshot.parent().ok_or(BAD)?;
    let filename = PathBuf::from(snapshot.file_name().ok_or(BAD)?);
    let db_digest = hash_reader(open_regular(parent, &filename)?)?;
    let db = Connection::open_with_flags(snapshot, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(|e| e.to_string())?;
    let expected = known_assets(&db, false)?;
    let mut dirs = BTreeSet::new();
    for relative in expected.values() {
        for dir in relative
            .parent()
            .into_iter()
            .flat_map(Path::ancestors)
            .filter(|p| !p.as_os_str().is_empty())
        {
            dirs.insert(normal_key(dir)?);
        }
    }
    let companion = snapshot_companion_path(snapshot);
    let base = match fs::symlink_metadata(&companion) {
        Ok(_) => Some(child(parent, companion.file_name().ok_or(BAD)?, true)?),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound && expected.is_empty() => None,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Err(MISSING.into()),
        Err(_) => return Err(BAD.into()),
    };
    let mut seen = BTreeSet::new();
    if let Some(base) = &base {
        visit(base, base, Path::new(""), &expected, &dirs, &mut seen)?;
    }
    if seen.len() != expected.len() {
        return Err(MISSING.into());
    }

    // Existing v1 manifests include checksum; older companions without a
    // manifest/checksum must still have the entire exact regular path set.
    let manifest_path = snapshot_manifest_path(snapshot);
    let mut checksums = BTreeMap::new();
    match fs::symlink_metadata(&manifest_path) {
        Ok(_) => {
            let relative = PathBuf::from(manifest_path.file_name().ok_or(BAD)?);
            let manifest = open_regular(parent, &relative)?;
            let value: serde_json::Value =
                serde_json::from_reader(manifest).map_err(|_| BAD.to_owned())?;
            if value.get("format").and_then(|v| v.as_str()) != Some("vestra-snapshot-files-v1") {
                return Err(BAD.into());
            }
            for item in value.get("copied").and_then(|v| v.as_array()).ok_or(BAD)? {
                let relative = asset_path(item.get("path").and_then(|v| v.as_str()).ok_or(BAD)?)?;
                let key = normal_key(&relative)?;
                if !expected.contains_key(&key)
                    || checksums
                        .insert(
                            key,
                            item.get("sha256")
                                .and_then(|v| v.as_str())
                                .map(str::to_owned),
                        )
                        .is_some()
                {
                    return Err(BAD.into());
                }
            }
            if checksums.len() != expected.len() {
                return Err(MISSING.into());
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(_) => return Err(BAD.into()),
    }
    let mut files = Vec::new();
    for (key, relative) in expected {
        let digest = hash_reader(open_regular(base.as_deref().ok_or(MISSING)?, &relative)?)?;
        if checksums
            .get(&key)
            .and_then(|sum| sum.as_deref())
            .is_some_and(|sum| sum != digest)
        {
            return Err(CHANGED.into());
        }
        files.push(Attachment { relative, digest });
    }
    if hash_reader(open_regular(parent, &filename)?)? != db_digest {
        return Err(CHANGED.into());
    }
    Ok(Verified {
        base,
        files,
        history: Vec::new(),
        db_digest,
        only_available: false,
    })
}

/// File chooser can select the database of a snapshot directly, rather than
/// its restore-point card. A genuine companion is handled by the same gate;
/// a plain SQLite export with no companion remains database-only.
pub(crate) fn verify_selected(source: &Path) -> Result<Option<Verified>, String> {
    let meta = fs::symlink_metadata(source).map_err(|_| BAD.to_owned())?;
    if linked(&meta) || !meta.is_file() {
        return Err(BAD.into());
    }

    if source
        .parent()
        .and_then(Path::file_name)
        .and_then(|n| n.to_str())
        == Some(".vestra")
    {
        return verify_portable(source);
    }
    let mut found = false;
    for path in [
        snapshot_companion_path(source),
        snapshot_manifest_path(source),
    ] {
        match fs::symlink_metadata(path) {
            Ok(_) => found = true,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => return Err(BAD.into()),
        }
    }
    if !found {
        return Ok(None);
    }
    let parent = source
        .parent()
        .ok_or(BAD)?
        .canonicalize()
        .map_err(|_| BAD.to_owned())?;
    let file = child(&parent, source.file_name().ok_or(BAD)?, false)?;
    if !same_path(&file, &source.canonicalize().map_err(|_| BAD.to_owned())?) {
        return Err(BAD.into());
    }
    verify_snapshot(&file).map(Some)
}

/// A portable workspace copy is selected by its .vestra/workspace.db.
/// Standalone SQLite backups retain their documented DB-only behavior. Never
/// traverse the portable directory: inspect only recorded available assets
/// and the historically supported exact assistant-history filenames.
pub(crate) fn verify_portable(source: &Path) -> Result<Option<Verified>, String> {
    let Some(vestra) = source
        .parent()
        .filter(|p| p.file_name().and_then(|n| n.to_str()) == Some(".vestra"))
    else {
        return Ok(None);
    };
    let source_root = vestra.parent().ok_or(BAD)?;
    let base = source_root.canonicalize().map_err(|_| BAD.to_owned())?;
    let db_relative = Path::new(".vestra").join(source.file_name().ok_or(BAD)?);
    let source_db = checked_file(&base, &db_relative)?;
    if !same_path(
        &source.canonicalize().map_err(|_| BAD.to_owned())?,
        &source_db,
    ) {
        return Err(BAD.into());
    }
    let db_digest = hash_reader(open_regular(&base, &db_relative)?)?;
    let db = Connection::open_with_flags(&source_db, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(|e| e.to_string())?;
    let expected = known_assets(&db, true)?;
    let mut files = Vec::new();
    for (_, relative) in expected {
        let digest = hash_reader(open_regular(&base, &relative)?)?;
        files.push(Attachment { relative, digest });
    }
    let mut history = Vec::new();
    for name in [
        "assistant-history.json",
        "assistant-history.json.tmp",
        "assistant-history.json.bak",
    ] {
        let relative = Path::new(".vestra").join(name);
        match fs::symlink_metadata(base.join(&relative)) {
            Ok(_) => {
                let digest = hash_reader(open_regular(&base, &relative)?)?;
                history.push(Attachment { relative, digest });
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => return Err(BAD.into()),
        }
    }
    if hash_reader(open_regular(&base, &db_relative)?)? != db_digest {
        return Err(CHANGED.into());
    }
    Ok(Some(Verified {
        base: Some(base),
        files,
        history,
        db_digest,
        only_available: true,
    }))
}

/// Copy only the preflight set, using a no-clobber temp in the checked target
/// parent. Recheck the bytes before persistence; a concurrent change is an
/// explicit incomplete restore, not a silently accepted substitute.
pub(crate) fn copy_verified(verified: Verified, target: &Path) -> Result<(), String> {
    let target = fresh_root(target)?;
    // Verify actual restored database, not merely the path list observed
    // at preflight. A source DB swap between validation and copying fails.
    let database = Path::new(".vestra/workspace.db");
    if hash_reader(open_regular(&target, database)?)? != verified.db_digest {
        return Err(CHANGED.into());
    }
    let db_path = checked_file(&target, database)?;
    let db = Connection::open_with_flags(db_path, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(|e| e.to_string())?;
    let actual = known_assets(&db, verified.only_available)?;
    let expected = verified
        .files
        .iter()
        .map(|f| normal_key(&f.relative))
        .collect::<Result<BTreeSet<_>, _>>()?;
    if actual.keys().cloned().collect::<BTreeSet<_>>() != expected {
        return Err(CHANGED.into());
    }
    drop(db);
    for attachment in verified.files.into_iter().chain(verified.history) {
        let mut source = open_regular(
            verified.base.as_deref().ok_or(MISSING)?,
            &attachment.relative,
        )?;
        let mut parent = target.clone();
        let mut parts = attachment.relative.components().peekable();
        while let Some(Component::Normal(name)) = parts.next() {
            let path = parent.join(name);
            if parts.peek().is_some() {
                match fs::create_dir(&path) {
                    Ok(()) => {}
                    Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                    Err(e) => return Err(e.to_string()),
                }
                parent = child(&parent, name, true)?;
            } else {
                let mut temp =
                    tempfile::NamedTempFile::new_in(&parent).map_err(|e| e.to_string())?;
                let mut hash = Sha256::new();
                let mut buf = [0_u8; 64 * 1024];
                loop {
                    let count = source.read(&mut buf).map_err(|e| e.to_string())?;
                    if count == 0 {
                        break;
                    }
                    temp.write_all(&buf[..count]).map_err(|e| e.to_string())?;
                    hash.update(&buf[..count]);
                }
                temp.as_file().sync_all().map_err(|e| e.to_string())?;
                if format!("{:x}", hash.finalize()) != attachment.digest {
                    return Err(CHANGED.into());
                }
                if !same_path(&parent.canonicalize().map_err(|_| BAD.to_owned())?, &parent) {
                    return Err(BAD.into());
                }
                temp.persist_noclobber(&path).map_err(|_| BAD.to_owned())?;
                child(&parent, name, false)?;
            }
        }
    }
    Ok(())
}

/// A fresh core copy is never launchable until the native authorization recovery
/// finalizes it. The marker is durable before the target database can be written.
pub(crate) fn mark_skill_fork_pending(root:&Path)->Result<(),String>{
    let root=fresh_root(root)?;
    let vestra=child(&root,std::ffi::OsStr::new(".vestra"),true)?;
    let marker=vestra.join("skill-fork.pending");
    let mut file=fs::OpenOptions::new().create_new(true).write(true).open(&marker).map_err(|e|e.to_string())?;
    file.write_all(b"Managed skill authorization recovery pending\n").map_err(|e|e.to_string())?;
    file.sync_all().map_err(|e|e.to_string())?;
    #[cfg(unix)]
    fs::File::open(&vestra).and_then(|dir|dir.sync_all()).map_err(|e|e.to_string())?;
    Ok(())
}
