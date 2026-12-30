//! Rehydrate only previously approved canonical managed skills in the new root
//! made by Settings' workspace copy/restore. The SQLite backup already contains
//! exact approved version bytes; never traverse or copy the live bots folder.
use crate::{bots::skill_files, i18n::t};
use rusqlite::{Connection, OpenFlags};
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
};

const UNSAFE: &str =
    "The new workspace path could not be verified. Skill recovery was not performed.";
const INVALID: &str = "Managed skill backup metadata could not be verified.";
const MARKER:&[u8]=b"Managed skill authorization recovery pending\n";

#[derive(Clone, Copy)]
pub(super) enum Kind {
    Copy,
    Restore,
}

pub(super) struct Creation {
    source: PathBuf,
    parent: PathBuf,
    existed: BTreeSet<String>,
    kind: Kind,
}

fn linked(meta: &fs::Metadata) -> bool {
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
fn same(a: &Path, b: &Path) -> bool {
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
fn key(name: &std::ffi::OsStr) -> String {
    let value = name.to_string_lossy().into_owned();
    #[cfg(windows)]
    {
        value.to_lowercase()
    }
    #[cfg(not(windows))]
    {
        value
    }
}
fn child(parent: &Path, name: &std::ffi::OsStr, directory: bool) -> Result<PathBuf, String> {
    let path = parent.join(name);
    let meta = fs::symlink_metadata(&path).map_err(|_| t(UNSAFE).to_owned())?;
    if linked(&meta) || (directory && !meta.is_dir()) || (!directory && !meta.is_file()) {
        return Err(t(UNSAFE).into());
    }
    let canonical = path.canonicalize().map_err(|_| t(UNSAFE).to_owned())?;
    if !same(&canonical, &path) || !canonical.parent().is_some_and(|p| same(p, parent)) {
        return Err(t(UNSAFE).into());
    }
    Ok(canonical)
}

fn verify_marker(path:&Path)->Result<(),String>{
    use std::io::Read;
    let mut options=fs::OpenOptions::new();options.read(true);
    #[cfg(windows)]{use std::os::windows::fs::OpenOptionsExt;options.custom_flags(0x00200000);}
    #[cfg(target_os="linux")]{use std::os::unix::fs::OpenOptionsExt;options.custom_flags(libc::O_NOFOLLOW|libc::O_NONBLOCK);}
    let file=options.open(path).map_err(|_|t(UNSAFE).to_owned())?;
    let meta=file.metadata().map_err(|_|t(UNSAFE).to_owned())?;
    if linked(&meta)||!meta.is_file()||meta.len()!=MARKER.len() as u64{return Err(t(UNSAFE).into())}
    let mut bytes=Vec::with_capacity(MARKER.len());
    file.take(MARKER.len() as u64+1).read_to_end(&mut bytes).map_err(|_|t(UNSAFE).to_owned())?;
    if bytes.as_slice()!=MARKER{return Err(t(UNSAFE).into())}
    Ok(())
}

impl Creation {
    /// Capture preexisting names before the actual core action. Only a new,
    /// immediate, expected child returned by that action may be recovered.
    pub(super) fn before(root: &Path, kind: Kind) -> Result<Self, String> {
        let source = root.canonicalize().map_err(|_| t(UNSAFE).to_owned())?;
        let parent = match kind {
            Kind::Copy => {
                let exports = source.join("Exports");
                match fs::symlink_metadata(&exports) {
                    Ok(_) => child(&source, std::ffi::OsStr::new("Exports"), true)?,
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => exports,
                    Err(_) => return Err(t(UNSAFE).into()),
                }
            }
            Kind::Restore => source.clone(),
        };
        let mut existed = BTreeSet::new();
        match fs::read_dir(&parent) {
            Ok(entries) => {
                for entry in entries {
                    existed.insert(key(&entry.map_err(|_| t(UNSAFE).to_owned())?.file_name()));
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound && matches!(kind, Kind::Copy) => {}
            Err(_) => return Err(t(UNSAFE).into()),
        }
        Ok(Self {
            source,
            parent,
            existed,
            kind,
        })
    }

    fn destination(&self, returned: &Path) -> Result<PathBuf, String> {
        let parent = match self.kind {
            Kind::Copy => child(&self.source, std::ffi::OsStr::new("Exports"), true)?,
            Kind::Restore => self.source.clone(),
        };
        if !same(&parent, &self.parent) {
            return Err(t(UNSAFE).into());
        }
        let name = returned.file_name().ok_or_else(|| t(UNSAFE).to_owned())?;
        let prefix = match self.kind {
            Kind::Copy => "Workspace-",
            Kind::Restore => "Restored-",
        };
        if !name.to_str().is_some_and(|n| n.starts_with(prefix))
            || self.existed.contains(&key(name))
        {
            return Err(t(UNSAFE).into());
        }
        let root = child(&parent, name, true)?;
        let actual = returned.canonicalize().map_err(|_| t(UNSAFE).to_owned())?;
        let meta = fs::symlink_metadata(returned).map_err(|_| t(UNSAFE).to_owned())?;
        if linked(&meta) || !same(&actual, &root) || same(&root, &self.source) {
            return Err(t(UNSAFE).into());
        }
        Ok(root)
    }

    pub(super) fn recover(self, returned: &Path) -> Result<Report, String> {
        let root = self.destination(returned)?;
        let vestra=child(&root,std::ffi::OsStr::new(".vestra"),true)?;
        let marker=child(&vestra,std::ffi::OsStr::new("skill-fork.pending"),false)?;
        let check=||->Result<(),String>{
            if !same(&child(&vestra,std::ffi::OsStr::new("skill-fork.pending"),false)?,&marker){return Err(t(UNSAFE).into())}
            verify_marker(&marker)
        };
        check()?;
        let database=child(&vestra,std::ffi::OsStr::new("workspace.db"),false)?;
        let held=hold_copied_authority(&database)?;
        let mut report=recover(&root)?;
        report.held=held;
        check()?;
        fs::remove_file(marker).map_err(|_|t(UNSAFE).to_owned())?;
        #[cfg(unix)]
        fs::File::open(&vestra).and_then(|f|f.sync_all()).map_err(|_|t(UNSAFE).to_owned())?;
        Ok(report)
    }
}

#[derive(Default, Debug)]
pub(super) struct Report {
    pub recovered: usize,
    pub verified: usize,
    pub held: usize,
    pub unresolved: BTreeSet<(i64, i64)>,
}
impl Report {
    pub(super) fn affected(&self) -> bool {
        self.recovered > 0 || self.verified > 0 || self.held > 0 || !self.unresolved.is_empty()
    }
}

fn table(db: &Connection, name: &str) -> Result<bool, String> {
    db.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name=?1)",
        [name],
        |r| r.get(0),
    )
    .map_err(|_| t(INVALID).to_owned())
}
/// Archive all typed fields of copied live authorization records before clearing
/// their authority. Only static schema names/predicates are used; no raw data leaves
/// this new local root. Unknown field representation fails the whole transaction.
fn archive_rows(db:&Connection,name:&str,predicate:&str)->Result<usize,String>{
    use rusqlite::types::ValueRef;
    use serde_json::{Map,Value,Number};
    let mut stmt=db.prepare(&format!("SELECT * FROM {name} WHERE {predicate}")).map_err(|_|t(INVALID).to_owned())?;
    let names=stmt.column_names().iter().map(|n|(*n).to_owned()).collect::<Vec<_>>();
    let mut rows=stmt.query([]).map_err(|_|t(INVALID).to_owned())?;
    let mut count=0usize;
    while let Some(row)=rows.next().map_err(|_|t(INVALID).to_owned())?{
        let mut payload=Map::new();
        for(i,n)in names.iter().enumerate(){
            let value=match row.get_ref(i).map_err(|_|t(INVALID).to_owned())?{
                ValueRef::Null=>Value::Null,
                ValueRef::Integer(n)=>Value::Number(n.into()),
                ValueRef::Real(x)=>Value::Number(Number::from_f64(x).ok_or_else(||t(INVALID).to_owned())?),
                ValueRef::Text(v)=>Value::String(std::str::from_utf8(v).map_err(|_|t(INVALID).to_owned())?.to_owned()),
                ValueRef::Blob(_)=>return Err(t(INVALID).into()),
            };
            payload.insert(n.clone(),value);
        }
        db.execute("INSERT INTO bot_skill_fork_holds(source_table,payload,reason,at) VALUES(?1,?2,'fresh-root-authority-held',unixepoch())",rusqlite::params![name,Value::Object(payload).to_string()]).map_err(|_|t(INVALID).to_owned())?;
        count+=1;
    }
    Ok(count)
}

/// Only called after Creation has verified the fresh destination and durable marker.
/// Committed approvals, versions, receipts, budget and chat history remain intact.
fn hold_copied_authority(database:&Path)->Result<usize,String>{
    let mut db=Connection::open_with_flags(database,OpenFlags::SQLITE_OPEN_READ_WRITE).map_err(|_|t(INVALID).to_owned())?;
    let tx=db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate).map_err(|_|t(INVALID).to_owned())?;
    let mut held=0usize;
    let tables=[
        ("bot_skill_file_journal","1","DELETE FROM bot_skill_file_journal"),
        ("bot_skill_rollback_pending","1","DELETE FROM bot_skill_rollback_pending"),
        ("bot_skill_permission_claims","1","DELETE FROM bot_skill_permission_claims"),
        ("bot_skill_permission_candidates","state IN('pending','accepted')","UPDATE bot_skill_permission_candidates SET state='stale' WHERE state IN('pending','accepted')"),
        // Archive original unconsumed retest state before changing config (its trigger invalidates).
        ("bot_skill_active_retests","consumed=0 AND invalidated=0","UPDATE bot_skill_active_retests SET invalidated=1 WHERE consumed=0 AND invalidated=0"),
        ("bot_skill_reviewer_config","1","UPDATE bot_skill_reviewer_config SET enabled=0,epoch=epoch+1"),
        ("bot_skill_routine_sources","notice=1","UPDATE bot_skill_routine_sources SET notice=0 WHERE notice=1"),
    ];
    let mut any=false;
    for (name,_,_) in tables{any|=table(&tx,name)?;}
    any|=table(&tx,"bot_skill_review_candidates")?;
    if !any{return Ok(0)}
    tx.execute_batch("CREATE TABLE IF NOT EXISTS bot_skill_fork_holds(id INTEGER PRIMARY KEY AUTOINCREMENT,source_table TEXT NOT NULL,payload TEXT NOT NULL,reason TEXT NOT NULL,at INTEGER NOT NULL)").map_err(|_|t(INVALID).to_owned())?;
    if table(&tx,"bot_skill_reviewer_config")?{
        let bad:bool=tx.query_row("SELECT EXISTS(SELECT 1 FROM bot_skill_reviewer_config WHERE typeof(epoch)<>'integer' OR epoch<0 OR epoch>=9223372036854775807)",[],|r|r.get(0)).map_err(|_|t(INVALID).to_owned())?;
        if bad{return Err(t(INVALID).into())}
    }
    for(name,predicate,action)in tables{
        if table(&tx,name)?{
            held+=archive_rows(&tx,name,predicate)?;
            tx.execute(action,[]).map_err(|_|t(INVALID).to_owned())?;
        }
    }
    // Copied pending review sources cannot be automatically launched/activated; retain
    // candidate, result, source references and consumed activation history locally.
    if table(&tx,"bot_skill_review_candidates")?{
        let predicate=if table(&tx,"bot_skill_review_activations")?{
            "state='pending' AND NOT EXISTS(SELECT 1 FROM bot_skill_review_activations a WHERE a.candidate=bot_skill_review_candidates.id)"
        }else{"state='pending'"};
        held+=archive_rows(&tx,"bot_skill_review_candidates",predicate)?;
        tx.execute(&format!("UPDATE bot_skill_review_candidates SET state='stale' WHERE {predicate}"),[]).map_err(|_|t(INVALID).to_owned())?;
    }
    tx.commit().map_err(|_|t(INVALID).to_owned())?;
    Ok(held)
}

fn generation(db: &Connection) -> Result<i64, String> {
    db.query_row("PRAGMA data_version", [], |r| r.get(0))
        .map_err(|_| t(INVALID).to_owned())
}

struct Approved {
    bot: i64,
    skill: i64,
    version: i64,
    raw: String,
    digest: String,
}

fn recover(root: &Path) -> Result<Report, String> {
    let vestra = child(root, std::ffi::OsStr::new(".vestra"), true)?;
    let database = child(&vestra, std::ffi::OsStr::new("workspace.db"), false)?;
    // No migration and no write transaction. The restored approval records,
    // paused flags, ownership, journals and version history remain byte-exact.
    let db = Connection::open_with_flags(database, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(|_| t(INVALID).to_owned())?;
    let initial = generation(&db)?;
    let mut report = Report::default();
    let managed = [
        "bot_skill_file_heads",
        "bot_skill_file_versions",
        "bot_skill_file_journal",
    ];
    let present = managed
        .iter()
        .map(|n| table(&db, n))
        .collect::<Result<Vec<_>, _>>()?;
    if present.iter().all(|yes| !*yes) {
        return Ok(report);
    } // Old DBs did not have canonical managed skills.
    if present.iter().any(|yes| !*yes)
        || !table(&db, "bot_skills")?
        || !table(&db, "bot_skill_versions")?
        || !table(&db, "bots")?
    {
        return Err(t(INVALID).into());
    }
    // Even a first-publication journal with no current head is unresolved.
    // Never finish/replay a journal during export/restore, even if its raw
    // version happens to be present. Preserve rows for the normal review flow.
    {
        let mut stmt = db
            .prepare("SELECT bot,skill FROM bot_skill_file_journal")
            .map_err(|_| t(INVALID).to_owned())?;
        let rows = stmt
            .query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))
            .map_err(|_| t(INVALID).to_owned())?;
        for row in rows {
            report
                .unresolved
                .insert(row.map_err(|_| t(INVALID).to_owned())?);
        }
    }
    let mut approved = Vec::new();
    {
        let mut stmt = db
            .prepare(
                "SELECT h.bot,h.skill,s.bot,s.active,b.id,v.approved,h.current_digest,
                    f.digest,CASE WHEN length(f.raw)<=1048576 THEN f.raw ELSE NULL END
             FROM bot_skill_file_heads h
             LEFT JOIN bot_skills s ON s.id=h.skill
             LEFT JOIN bots b ON b.id=s.bot
             LEFT JOIN bot_skill_versions v ON v.skill=s.id AND v.version=s.active
             LEFT JOIN bot_skill_file_versions f ON f.skill=s.id AND f.version=s.active
             ORDER BY h.bot,h.skill",
            )
            .map_err(|_| t(INVALID).to_owned())?;
        let rows = stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, i64>(1)?,
                    r.get::<_, Option<i64>>(2)?,
                    r.get::<_, Option<i64>>(3)?,
                    r.get::<_, Option<i64>>(4)?,
                    r.get::<_, Option<i64>>(5)?,
                    r.get::<_, String>(6)?,
                    r.get::<_, Option<String>>(7)?,
                    r.get::<_, Option<String>>(8)?,
                ))
            })
            .map_err(|_| t(INVALID).to_owned())?;
        for row in rows {
            let (bot, skill, owner, version, exists, was_approved, head, file_digest, raw) =
                row.map_err(|_| t(INVALID).to_owned())?;
            if report.unresolved.contains(&(bot, skill)) {
                continue;
            }
            if bot < 0 || skill <= 0 || owner != Some(bot) || exists != Some(bot) {
                report.unresolved.insert((bot, skill));
                continue;
            }
            // Deliberately deactivated skills keep their approved versions in
            // SQLite, but do not get a new active file. Paused skills with an
            // approved active pointer retain their canonical file and pause.
            let Some(version) = version else {
                continue;
            };
            let (Some(raw), Some(digest)) = (raw, file_digest) else {
                report.unresolved.insert((bot, skill));
                continue;
            };
            if version <= 0
                || was_approved != Some(1)
                || digest != head
                || skill_files::digest(&raw) != digest
            {
                report.unresolved.insert((bot, skill));
                continue;
            }
            approved.push(Approved {
                bot,
                skill,
                version,
                raw,
                digest,
            });
        }
    }
    // A managed active version without its exact head cannot be reconstructed
    // from any mirror, older version, arbitrary local file or heuristic.
    {
        let mut stmt=db.prepare("SELECT s.bot,s.id FROM bot_skills s JOIN bot_skill_file_versions f ON f.skill=s.id AND f.version=s.active LEFT JOIN bot_skill_file_heads h ON h.skill=s.id WHERE h.skill IS NULL").map_err(|_|t(INVALID).to_owned())?;
        let rows = stmt
            .query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))
            .map_err(|_| t(INVALID).to_owned())?;
        for row in rows {
            report
                .unresolved
                .insert(row.map_err(|_| t(INVALID).to_owned())?);
        }
    }
    // Newly created root is unopened normally. Reject stale metadata if another
    // process changed the database while we were preparing the recovery.
    if generation(&db)? != initial {
        return Err(t(INVALID).into());
    }
    for file in approved {
        if generation(&db)? != initial {
            return Err(t(INVALID).into());
        }
        let outcome=skill_files::restore_approved_managed_file(&db,root,file.bot,file.skill,file.version,&file.raw,&file.digest);
        match outcome {
            Ok(made) => {
                if generation(&db)? != initial
                    || skill_files::read_managed(root, file.bot, file.skill)
                        .ok()
                        .flatten()
                        .as_deref()
                        != Some(file.raw.as_str())
                {
                    report.unresolved.insert((file.bot, file.skill));
                } else if made {
                    report.recovered += 1;
                } else {
                    report.verified += 1;
                }
            }
            Err(_) => {
                report.unresolved.insert((file.bot, file.skill));
            }
        }
    }
    Ok(report)
}
