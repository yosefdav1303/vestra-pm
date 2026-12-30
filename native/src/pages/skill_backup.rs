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
        let (held,held_routines,held_workflows)=hold_copied_authority(&database)?;
        let mut report=recover(&root)?;
        report.held=held;
        report.held_routines=held_routines;
        report.held_workflows=held_workflows;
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
    pub held_routines: usize,
    pub held_workflows: usize,
    pub unresolved: BTreeSet<(i64, i64)>,
}
impl Report {
    pub(super) fn affected(&self) -> bool {
        self.recovered > 0 || self.verified > 0 || self.held > 0 || self.held_routines > 0 || self.held_workflows > 0 || !self.unresolved.is_empty()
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
fn hold_copied_authority(database:&Path)->Result<(usize,usize,usize),String>{
    let mut db=Connection::open_with_flags(database,OpenFlags::SQLITE_OPEN_READ_WRITE).map_err(|_|t(INVALID).to_owned())?;
    let tx=db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate).map_err(|_|t(INVALID).to_owned())?;
    let held_routines=hold_copied_routines(&tx)?;
    let held_workflows=crate::pages::canvas_workflow_triggers::hold_copied(&tx,chrono::Local::now().timestamp_millis().max(0) as u64)?;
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
    if !any{
        tx.commit().map_err(|_|t(INVALID).to_owned())?;
        return Ok((0,held_routines,held_workflows));
    }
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
    Ok((held,held_routines,held_workflows))
}

fn hold_copied_routines(db:&rusqlite::Connection)->Result<usize,String>{
    use std::collections::BTreeSet;
    use rusqlite::params;
    if !table(db,"bot_jobs")? {return Ok(0);}
    let fail=|_:rusqlite::Error|t(INVALID).to_owned();
    let mut affected=BTreeSet::<i64>::new();
    // Detect only work that actually carried unfinished authority into this new root.
    // A normal completed bot_asks.started timestamp alone never counts.
    let sources=[
        ("bot_event_pending","1"),
        ("bot_event_note_pending","1"),
        ("bot_asks","a.lease<>0 OR a.next<>0 OR a.period IS NOT NULL OR a.tries<>0"),
        ("bot_executions","a.came='running'"),
    ];
    for (name,predicate) in sources{
        if !table(db,name)?{continue;}
        let sql=format!("SELECT DISTINCT j.id FROM bot_jobs j JOIN {name} a ON a.job=j.id WHERE ({predicate})");
        // names/predicates are static literals; no copied input forms SQL.
        let mut stmt=db.prepare(&sql).map_err(fail)?;
        let ids=stmt.query_map([],|row|row.get::<_,i64>(0)).map_err(fail)?;
        for id in ids{affected.insert(id.map_err(fail)?);}
    }
    if affected.is_empty(){return Ok(0);}
    if !table(db,"bot_executions")?{
        // No safe place for user-visible held history: keep root marker and refuse.
        return Err(t(INVALID).into());
    }
    db.execute_batch("CREATE TABLE IF NOT EXISTS bot_routine_fork_holds (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        job INTEGER NOT NULL REFERENCES bot_jobs(id) ON DELETE CASCADE,
        source_table TEXT NOT NULL,
        payload TEXT NOT NULL,
        reason TEXT NOT NULL,
        at INTEGER NOT NULL
    )").map_err(fail)?;
    // FK means the later explicit user Delete routine/bot operation remains compatible
    // with #417 privacy cleanup; no new orphan private metadata. Normal Store::at has
    // PRAGMA foreign_keys=ON. Do not remove this archive on fresh enable.
    let now=chrono::Local::now().timestamp_millis();
    let reason=t("Copied unfinished routine was held in this new workspace. Review its settings and enable it to run new changes.");
    for &job in &affected{
        // Archive exact source payload BEFORE changing its active authority. JSON text
        // values preserve original serialized watch/files/config text, nulls stay null.
        for (name,archive) in [
            ("bot_event_pending","INSERT INTO bot_routine_fork_holds(job,source_table,payload,reason,at)
                SELECT job,'bot_event_pending',json_object('job',job,'watch',watch,'first',first,'last',last,'files',files),'fresh-root-routine-authority-held',?2
                FROM bot_event_pending WHERE job=?1"),
            ("bot_event_note_pending","INSERT INTO bot_routine_fork_holds(job,source_table,payload,reason,at)
                SELECT job,'bot_event_note_pending',json_object('job',job,'note',note),'fresh-root-routine-authority-held',?2
                FROM bot_event_note_pending WHERE job=?1"),
            ("bot_asks","INSERT INTO bot_routine_fork_holds(job,source_table,payload,reason,at)
                SELECT job,'bot_asks',json_object('job',job,'period',period,'tries',tries,'lease',lease,'started',started,'next',next,'trouble',trouble),'fresh-root-routine-authority-held',?2
                FROM bot_asks WHERE job=?1 AND (lease<>0 OR next<>0 OR period IS NOT NULL OR tries<>0)"),
            ("bot_executions","INSERT INTO bot_routine_fork_holds(job,source_table,payload,reason,at)
                SELECT job,'bot_executions',json_object('id',id,'job',job,'bot',bot,'period',period,'planned',planned,'at',at,'ended',ended,'hand',hand,'came',came,'words',words,'run',run,'tries',tries,'calls',calls,'tokens',tokens,'next',next),'fresh-root-routine-authority-held',?2
                FROM bot_executions WHERE job=?1 AND came='running'"),
        ]{
            if table(db,name)?{db.execute(archive,params![job,now]).map_err(fail)?;}
        }
        // Keep the exact historical execution ID. An in-flight claim already has its
        // unknown paid reservation in bot_event_costs; never reset calls/tokens or
        // its cost row to zero. Old completed/failed/quiet history stays untouched.
        // A running receipt has not settled the in-flight call. The initial 0/0
        // values are placeholders, not known usage. Preserve previously accounted
        // positive calls, archive the exact aggregate above, and mark total unknown.
        let running=db.execute("UPDATE bot_executions SET came='stopped',words=?2,ended=coalesce(ended,?3),next=NULL,
            calls=CASE WHEN calls=0 THEN NULL ELSE calls END,tokens=NULL WHERE job=?1 AND came='running'",params![job,reason,now]).map_err(fail)?;
        if running==0{
            // A held unclaimed pending/retry gets a visible history receipt, separate
            // from any earlier paid execution. Unknown usage stays NULL rather than
            // pretending an old retry was free. Archive above contains exact filenames/
            // note id and the old event_log remains intact.
            db.execute("INSERT INTO bot_executions(job,bot,period,planned,at,ended,hand,came,words,run,tries,calls,tokens,next)
                SELECT id,bot,NULL,NULL,?2,?2,0,'stopped',?3,NULL,1,NULL,NULL,NULL FROM bot_jobs WHERE id=?1",params![job,now,reason]).map_err(fail)?;
        }
        for (name,action) in [
            ("bot_event_pending","DELETE FROM bot_event_pending WHERE job=?"),
            ("bot_event_note_pending","DELETE FROM bot_event_note_pending WHERE job=?"),
            ("bot_asks","UPDATE bot_asks SET period=NULL,tries=0,lease=0,started=0,next=0,trouble=NULL WHERE job=?"),
        ]{
            if table(db,name)?{db.execute(action,[job]).map_err(fail)?;}
        }
        // Job::read derives enabled from this column, not config JSON. Preserve the
        // complete copied config/model/watch; the next intentional Enable uses
        // Fleet::enable_job to approve and restart it against the current workspace.
        if db.execute("UPDATE bot_jobs SET enabled=0 WHERE id=?",[job]).map_err(fail)?!=1{
            return Err(t(INVALID).into());
        }
    }
    Ok(affected.len())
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

#[cfg(test)]
mod fork_usage_tests {
    #[test]
    fn stopped_copied_retry_keeps_previous_calls_and_archived_known_tokens() {
        let mut db=rusqlite::Connection::open_in_memory().unwrap();
        db.execute_batch("CREATE TABLE bot_jobs(id INTEGER PRIMARY KEY,bot INTEGER,enabled INTEGER);
            CREATE TABLE bot_executions(id INTEGER PRIMARY KEY,job INTEGER,bot INTEGER,period TEXT,planned INTEGER,at INTEGER,ended INTEGER,hand INTEGER,came TEXT,words TEXT,run INTEGER,tries INTEGER,calls INTEGER,tokens INTEGER,next INTEGER);
            CREATE TABLE bot_event_costs(execution INTEGER PRIMARY KEY,job INTEGER,calls INTEGER,tokens INTEGER);
            INSERT INTO bot_jobs VALUES(1,0,1);
            INSERT INTO bot_executions VALUES(9,1,0,NULL,NULL,40,NULL,0,'running','',NULL,2,2,20,NULL),(8,1,0,NULL,NULL,30,31,0,'done','prior complete',1,1,1,10,NULL);
            INSERT INTO bot_event_costs VALUES(9,1,1,NULL),(8,1,1,10);").unwrap();
        let tx=db.transaction().unwrap();
        assert_eq!(super::hold_copied_routines(&tx).unwrap(),1);
        tx.commit().unwrap();
        let live=db.query_row("SELECT came,calls,tokens FROM bot_executions WHERE id=9",[],|r|Ok((r.get::<_,String>(0)?,r.get::<_,Option<i64>>(1)?,r.get::<_,Option<i64>>(2)?))).unwrap();
        assert_eq!(live,("stopped".into(),Some(2),None));
        let archived:String=db.query_row("SELECT payload FROM bot_routine_fork_holds WHERE source_table='bot_executions'",[],|r|r.get(0)).unwrap();
        let archived:serde_json::Value=serde_json::from_str(&archived).unwrap();
        assert_eq!(archived["calls"].as_i64(),Some(2));
        assert_eq!(archived["tokens"].as_i64(),Some(20));
        assert_eq!(db.query_row("SELECT tokens FROM bot_executions WHERE id=8",[],|r|r.get::<_,i64>(0)).unwrap(),10);
        assert_eq!(db.query_row("SELECT tokens FROM bot_event_costs WHERE execution=9",[],|r|r.get::<_,Option<i64>>(0)).unwrap(),None);
    }
}
