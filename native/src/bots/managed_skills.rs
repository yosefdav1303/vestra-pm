//! Managed local SKILL.md publication. A durable SQLite journal is committed before the
//! filesystem can change; the active version only moves after the exact file is verified.

use super::{Fleet, err, skill_files as files};
use super::skills::{Origin, Procedure, owned, live, write_version};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use std::path::Path;

const CHANGED: &str = "The skill file changed before it could be saved.";
const RECOVERY: &str = "A skill file needs review before recovery can continue.";

pub(super) fn migrate(db: &Connection) -> Result<(),String> {
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS bot_skill_file_heads (
            skill INTEGER PRIMARY KEY REFERENCES bot_skills(id) ON DELETE CASCADE,
            bot INTEGER NOT NULL REFERENCES bots(id) ON DELETE CASCADE,
            current_digest TEXT NOT NULL
         );
         CREATE TABLE IF NOT EXISTS bot_skill_file_versions (
            skill INTEGER NOT NULL REFERENCES bot_skills(id) ON DELETE CASCADE,
            version INTEGER NOT NULL, raw TEXT NOT NULL, digest TEXT NOT NULL,
            PRIMARY KEY(skill,version)
         );
         CREATE TABLE IF NOT EXISTS bot_skill_file_journal (
            skill INTEGER PRIMARY KEY REFERENCES bot_skills(id) ON DELETE CASCADE,
            bot INTEGER NOT NULL REFERENCES bots(id) ON DELETE CASCADE,
            base INTEGER, expected_next INTEGER NOT NULL, expected_digest TEXT,
            version INTEGER NOT NULL, raw TEXT NOT NULL, digest TEXT NOT NULL,
            body TEXT, origin TEXT, lesson INTEGER, operation TEXT NOT NULL CHECK(operation IN ('publish','switch','markdown-edit')),
            created INTEGER NOT NULL
         );
         CREATE INDEX IF NOT EXISTS bot_skill_file_journal_owner ON bot_skill_file_journal(bot);
         CREATE TABLE IF NOT EXISTS bot_skill_changelog (
            id INTEGER PRIMARY KEY AUTOINCREMENT, skill INTEGER NOT NULL REFERENCES bot_skills(id) ON DELETE CASCADE,
            version INTEGER NOT NULL, base INTEGER, operation TEXT NOT NULL, at INTEGER NOT NULL
         );"
    ).map_err(err)
}

#[derive(Clone, Debug)]
struct Journal {
    skill: i64, bot: i64, base: Option<i64>, expected_next: i64,
    expected_digest: Option<String>, version: i64, raw: String, digest: String,
    body: Option<String>, origin: Option<String>, lesson: Option<i64>, operation: String,
}

fn journal_rows(db:&Connection,bot:i64)->Result<Vec<Journal>,String> {
    let mut stmt=db.prepare(
        "SELECT skill,bot,base,expected_next,expected_digest,version,raw,digest,body,origin,lesson,operation FROM bot_skill_file_journal WHERE bot=?1 ORDER BY skill"
    ).map_err(err)?;
    let rows=stmt.query_map([bot],|r| Ok(Journal {
        skill:r.get(0)?,bot:r.get(1)?,base:r.get(2)?,expected_next:r.get(3)?,expected_digest:r.get(4)?,
        version:r.get(5)?,raw:r.get(6)?,digest:r.get(7)?,body:r.get(8)?,origin:r.get(9)?,lesson:r.get(10)?,operation:r.get(11)?
    })).map_err(err)?;
    rows.collect::<rusqlite::Result<Vec<_>>>().map_err(err)
}

fn head(db:&Connection,bot:i64,id:i64)->Result<Option<String>,String> {
    db.query_row("SELECT current_digest FROM bot_skill_file_heads WHERE bot=?1 AND skill=?2",params![bot,id],|r|r.get(0))
        .optional().map_err(err)
}

fn file_version(db:&Connection,id:i64,version:i64)->Result<Option<(String,String)>,String> {
    db.query_row("SELECT raw,digest FROM bot_skill_file_versions WHERE skill=?1 AND version=?2",params![id,version],|r|Ok((r.get(0)?,r.get(1)?))).optional().map_err(err)
}

fn insert_journal(db:&Connection,j:&Journal)->Result<(),String> {
    db.execute(
        "INSERT INTO bot_skill_file_journal(skill,bot,base,expected_next,expected_digest,version,raw,digest,body,origin,lesson,operation,created)
            VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,unixepoch())",
        params![j.skill,j.bot,j.base,j.expected_next,j.expected_digest,j.version,j.raw,j.digest,j.body,j.origin,j.lesson,j.operation]
    ).map_err(err)?;
    Ok(())
}

fn prepare(db:&mut Connection,bot:i64,project:Option<i64>,target:Option<i64>,body:&Procedure,origin:&Origin,lesson:Option<i64>)->Result<Journal,String> {
    let tx=db.transaction_with_behavior(TransactionBehavior::Immediate).map_err(err)?;
    let scope=live(&tx,bot)?;
    if let Some(id)=lesson {
        let valid:bool=tx.query_row("SELECT EXISTS(SELECT 1 FROM bot_lessons WHERE id=?1 AND bot=?2 AND state=0)",params![id,bot],|r|r.get(0)).map_err(err)?;
        if !valid { return Err(RECOVERY.into()) }
    }
    if target.is_none() && scope.is_some() && scope!=project { return Err(RECOVERY.into()) }
    let (id,base,next,old)=if let Some(id)=target {
        let held=owned(&tx,bot,id)?;
        if held.project!=project { return Err(RECOVERY.into()) }
        let next:i64=tx.query_row("SELECT next FROM bot_skills WHERE id=?",[id],|r|r.get(0)).map_err(err)?;
        // On first conversion preserve every existing approved version, not just the newest.
        for version in held.versions.iter().filter(|v|v.approved) {
            if file_version(&tx,id,version.number)?.is_none() {
                let raw=files::render_managed(&version.body,version.number)?;
                let digest=files::digest(&raw);
                tx.execute("INSERT INTO bot_skill_file_versions(skill,version,raw,digest) VALUES(?1,?2,?3,?4)",params![id,version.number,raw,digest]).map_err(err)?;
            }
        }
        (id,held.active,next,head(&tx,bot,id)?)
    } else {
        tx.execute("INSERT INTO bot_skills(bot,project,active,next) VALUES(?1,?2,NULL,1)",params![bot,project]).map_err(err)?;
        (tx.last_insert_rowid(),None,1,None)
    };
    if next<=0 || next==i64::MAX { return Err(RECOVERY.into()) }
    let raw=files::render_managed(body,next)?;
    let digest=files::digest(&raw);
    let j=Journal {skill:id,bot,base,expected_next:next,expected_digest:old,version:next,raw,digest,
        body:Some(serde_json::to_string(body).map_err(err)?),
        origin:Some(serde_json::to_string(origin).map_err(err)?),lesson,operation:"publish".into()};
    insert_journal(&tx,&j)?;
    tx.commit().map_err(err)?;
    Ok(j)
}

fn prepare_markdown(db:&mut Connection,bot:i64,id:i64,raw:&str)->Result<Journal,String> {
    let tx=db.transaction_with_behavior(TransactionBehavior::Immediate).map_err(err)?;
    let held=owned(&tx,bot,id)?;
    let base=held.active.and_then(|v|held.version(v)).ok_or(RECOVERY)?;
    let old=head(&tx,bot,id)?.ok_or_else(||RECOVERY.to_owned())?;
    let next:i64=tx.query_row("SELECT next FROM bot_skills WHERE id=?",[id],|r|r.get(0)).map_err(err)?;
    if next<=0 || next==i64::MAX { return Err(RECOVERY.into()) }
    let body=files::edited_procedure(raw,&base.body)?;
    let origin=Origin{manual:true,..Origin::default()};
    let digest=files::digest(raw);
    let j=Journal{skill:id,bot,base:held.active,expected_next:next,expected_digest:Some(old),version:next,
        raw:raw.to_owned(),digest,body:Some(serde_json::to_string(&body).map_err(err)?),
        origin:Some(serde_json::to_string(&origin).map_err(err)?),lesson:None,operation:"markdown-edit".into()};
    insert_journal(&tx,&j)?;
    tx.commit().map_err(err)?;
    Ok(j)
}

fn prepare_switch(db:&mut Connection,bot:i64,id:i64,version:i64)->Result<Journal,String> {
    let tx=db.transaction_with_behavior(TransactionBehavior::Immediate).map_err(err)?;
    let held=owned(&tx,bot,id)?;
    if !held.version(version).is_some_and(|v|v.approved) { return Err(RECOVERY.into()) }
    let next:i64=tx.query_row("SELECT next FROM bot_skills WHERE id=?",[id],|r|r.get(0)).map_err(err)?;
    let old=head(&tx,bot,id)?.ok_or_else(||RECOVERY.to_owned())?;
    let (raw,digest)=file_version(&tx,id,version)?.ok_or_else(||RECOVERY.to_owned())?;
    if files::digest(&raw)!=digest { return Err(RECOVERY.into()) }
    let j=Journal {skill:id,bot,base:held.active,expected_next:next,expected_digest:Some(old),version,raw,digest,body:None,origin:None,lesson:None,operation:"switch".into()};
    insert_journal(&tx,&j)?;
    tx.commit().map_err(err)?;
    Ok(j)
}

fn finish(db:&mut Connection,root:&Path,j:&Journal)->Result<(),String> {
    let tx=db.transaction_with_behavior(TransactionBehavior::Immediate).map_err(err)?;
    let held=owned(&tx,j.bot,j.skill)?;
    let next:i64=tx.query_row("SELECT next FROM bot_skills WHERE id=?",[j.skill],|r|r.get(0)).map_err(err)?;
    let persisted:bool=tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM bot_skill_file_journal WHERE bot=?1 AND skill=?2 AND digest=?3 AND version=?4 AND operation=?5)",
        params![j.bot,j.skill,j.digest,j.version,j.operation],|r|r.get(0)
    ).map_err(err)?;
    if !persisted || held.active!=j.base || next!=j.expected_next || head(&tx,j.bot,j.skill)?!=j.expected_digest
        || files::digest(&j.raw)!=j.digest || files::read_managed(root,j.bot,j.skill)?.as_deref().map(files::digest).as_deref()!=Some(j.digest.as_str()) {
        return Err(RECOVERY.into())
    }
    match j.operation.as_str() {
        "publish" | "markdown-edit" => {
            let body:Procedure=serde_json::from_str(j.body.as_deref().ok_or(RECOVERY)?).map_err(err)?;
            let origin:Origin=serde_json::from_str(j.origin.as_deref().ok_or(RECOVERY)?).map_err(err)?;
            let exact=if j.operation=="publish" {
                files::render_managed(&body,j.version)?==j.raw
            } else {
                let prior=held.active.and_then(|v|held.version(v)).ok_or(RECOVERY)?;
                origin.manual && files::edited_procedure(&j.raw,&prior.body)?==body
            };
            if !exact || j.version!=next { return Err(RECOVERY.into()) }
            write_version(&tx,j.skill,j.version,&body,&origin,j.base)?;
            tx.execute("INSERT INTO bot_skill_file_versions(skill,version,raw,digest) VALUES(?1,?2,?3,?4)",params![j.skill,j.version,j.raw,j.digest]).map_err(err)?;
            tx.execute("UPDATE bot_skills SET active=?1,next=?1+1 WHERE id=?2",params![j.version,j.skill]).map_err(err)?;
        },
        "switch" => {
            if !held.version(j.version).is_some_and(|v|v.approved) || file_version(&tx,j.skill,j.version)?!=Some((j.raw.clone(),j.digest.clone())) { return Err(RECOVERY.into()) }
            tx.execute("UPDATE bot_skills SET active=?1 WHERE id=?2",params![j.version,j.skill]).map_err(err)?;
        },
        _ => return Err(RECOVERY.into())
    }
    if let Some(lesson)=j.lesson {
        let changed=tx.execute("UPDATE bot_lessons SET state=1,skill=?1 WHERE id=?2 AND bot=?3 AND state=0",params![j.skill,lesson,j.bot]).map_err(err)?;
        if changed!=1 { return Err(RECOVERY.into()) }
    }
    tx.execute("INSERT INTO bot_skill_file_heads(skill,bot,current_digest) VALUES(?1,?2,?3)
        ON CONFLICT(skill) DO UPDATE SET current_digest=excluded.current_digest",params![j.skill,j.bot,j.digest]).map_err(err)?;
    tx.execute("INSERT INTO bot_skill_changelog(skill,version,base,operation,at) VALUES(?1,?2,?3,?4,unixepoch())",params![j.skill,j.version,j.base,j.operation]).map_err(err)?;
    tx.execute("DELETE FROM bot_skill_file_journal WHERE skill=?1 AND bot=?2",params![j.skill,j.bot]).map_err(err)?;
    tx.commit().map_err(err)
}

fn cancel_unwritten(db:&mut Connection,j:&Journal)->Result<(),String> {
    let tx=db.transaction_with_behavior(TransactionBehavior::Immediate).map_err(err)?;
    let held=owned(&tx,j.bot,j.skill)?;
    // Only the exact uncommitted journal can disappear; never remove an active old version.
    if held.active!=j.base { return Err(RECOVERY.into()) }
    tx.execute("DELETE FROM bot_skill_file_journal WHERE skill=?1 AND bot=?2 AND digest=?3",params![j.skill,j.bot,j.digest]).map_err(err)?;
    if held.active.is_none() && held.versions.is_empty() && head(&tx,j.bot,j.skill)?.is_none() {
        tx.execute("DELETE FROM bot_skills WHERE id=? AND active IS NULL",[j.skill]).map_err(err)?;
    }
    tx.commit().map_err(err)
}

impl Fleet {
    /// Recover only a persisted, previously authorized publication. Never replace an unknown
    /// manual edit. Either exact new bytes finalize, exact old bytes cancel, or the prior
    /// approved version stays in the ledger and the file is left untouched for review.
    pub fn recover_managed_skills(&self,db:&mut Connection,root:&Path,bot:i64)->Result<(),String> {
        live(db,bot)?;
        for j in journal_rows(db,bot)? {
            let seen=files::read_managed(root,bot,j.skill)?.as_deref().map(files::digest);
            if seen.as_deref()==Some(j.digest.as_str()) { finish(db,root,&j)?; }
            else if seen==j.expected_digest { cancel_unwritten(db,&j)?; }
            else { return Err(RECOVERY.into()) }
        }
        Ok(())
    }

    /// Entry only for an explicit user-approved/manual procedure. The automatic reviewer
    /// requires a separate exact proof gate before using this publication machinery.
    pub fn publish_manual_skill(&self,db:&mut Connection,root:&Path,bot:i64,project:Option<i64>,target:Option<i64>,body:&Procedure,origin:&Origin,lesson:Option<i64>)->Result<(i64,i64),String> {
        self.recover_managed_skills(db,root,bot)?;
        let j=prepare(db,bot,project,target,body,origin,lesson)?;
        files::publish_managed(root,bot,j.skill,j.expected_digest.as_deref(),&j.raw)?;
        finish(db,root,&j)?;
        Ok((j.skill,j.version))
    }

    /// The explicit Markdown editor uses the same journal as ordinary publication. Reject
    /// leaves the exact prior file and active version untouched.
    pub fn edit_managed_markdown(&self,db:&mut Connection,root:&Path,bot:i64,id:i64,raw:&str)->Result<i64,String> {
        self.recover_managed_skills(db,root,bot)?;
        let j=prepare_markdown(db,bot,id,raw)?;
        files::publish_managed(root,bot,id,j.expected_digest.as_deref(),&j.raw)?;
        finish(db,root,&j)?;
        Ok(j.version)
    }

    pub fn managed_needs_sync(&self,db:&Connection,root:&Path,bot:i64)->Result<bool,String> {
        if !journal_rows(db,bot)?.is_empty() { return Ok(true) }
        let mut stmt=db.prepare("SELECT h.skill,h.current_digest FROM bot_skill_file_heads h JOIN bot_skills s ON s.id=h.skill WHERE h.bot=?1 AND s.active IS NOT NULL").map_err(err)?;
        let rows=stmt.query_map([bot],|r|Ok((r.get::<_,i64>(0)?,r.get::<_,String>(1)?))).map_err(err)?;
        for row in rows {
            let (id,digest)=row.map_err(err)?;
            if files::read_managed(root,bot,id)?.as_deref().map(files::digest).as_deref()!=Some(digest.as_str()) { return Ok(true) }
        }
        Ok(false)
    }

    /// A user manually edited the existing local file. The app never overwrites that file;
    /// it records the exact validated bytes as a new version before the actual prompt uses it.
    /// Unknown/permission-changing/secret-like edits never replace the prior approved version.
    pub fn sync_managed_disk_edits(&self,db:&mut Connection,root:&Path,bot:i64)->Result<(),String> {
        self.recover_managed_skills(db,root,bot)?;
        let ids:Vec<i64>={
            let mut stmt=db.prepare("SELECT h.skill FROM bot_skill_file_heads h JOIN bot_skills s ON s.id=h.skill WHERE h.bot=?1 AND s.active IS NOT NULL ORDER BY h.skill").map_err(err)?;
            let rows=stmt.query_map([bot],|r|r.get(0)).map_err(err)?;
            rows.collect::<rusqlite::Result<Vec<_>>>().map_err(err)?
        };
        for id in ids {
            let Some(raw)=files::read_managed(root,bot,id)? else { return Err(RECOVERY.into()) };
            let digest=files::digest(&raw);
            if head(db,bot,id)?.as_deref()==Some(digest.as_str()) { continue }
            let tx=db.transaction_with_behavior(TransactionBehavior::Immediate).map_err(err)?;
            let held=owned(&tx,bot,id)?;
            let prior=held.active.and_then(|v|held.version(v)).ok_or(RECOVERY)?;
            let body=files::edited_procedure(&raw,&prior.body)?;
            let origin=Origin{manual:true,..Origin::default()};
            let next:i64=tx.query_row("SELECT next FROM bot_skills WHERE id=?",[id],|r|r.get(0)).map_err(err)?;
            if next<=0 || next==i64::MAX || files::read_managed(root,bot,id)?.as_deref().map(files::digest).as_deref()!=Some(digest.as_str()) { return Err(CHANGED.into()) }
            write_version(&tx,id,next,&body,&origin,held.active)?;
            tx.execute("INSERT INTO bot_skill_file_versions(skill,version,raw,digest) VALUES(?1,?2,?3,?4)",params![id,next,raw,digest]).map_err(err)?;
            tx.execute("UPDATE bot_skills SET active=?1,next=?1+1 WHERE id=?2",params![next,id]).map_err(err)?;
            tx.execute("UPDATE bot_skill_file_heads SET current_digest=?1 WHERE bot=?2 AND skill=?3",params![digest,bot,id]).map_err(err)?;
            tx.execute("INSERT INTO bot_skill_changelog(skill,version,base,operation,at) VALUES(?1,?2,?3,'disk-edit',unixepoch())",params![id,next,held.active]).map_err(err)?;
            tx.commit().map_err(err)?;
        }
        Ok(())
    }

    pub fn managed_skill(&self,db:&Connection,bot:i64,id:i64)->Result<bool,String> {
        owned(db,bot,id)?;
        Ok(head(db,bot,id)?.is_some())
    }

    /// The last approved Markdown. A caller also verifies the canonical file; unknown local
    /// edits are not automatically treated as new approved permissions.
    pub fn approved_skill_markdown(&self,db:&Connection,bot:i64,id:i64)->Result<Option<(String,String)>,String> {
        let held=owned(db,bot,id)?;
        if head(db,bot,id)?.is_none() { return Ok(None) }
        let Some(version)=held.active else { return Ok(None) };
        let snapshot=file_version(db,id,version)?.ok_or_else(||RECOVERY.to_owned())?;
        if files::digest(&snapshot.0)!=snapshot.1 { return Err(RECOVERY.into()) }
        Ok(Some(snapshot))
    }

    pub fn managed_version_markdown(&self,db:&Connection,bot:i64,id:i64,version:i64)->Result<Option<String>,String> {
        let held=owned(db,bot,id)?;
        if !held.version(version).is_some_and(|v|v.approved) {return Err(RECOVERY.into())}
        let Some((raw,digest))=file_version(db,id,version)? else{return Ok(None)};
        if files::digest(&raw)!=digest{return Err(RECOVERY.into())}
        Ok(Some(raw))
    }

    /// A user-selected older approved version uses the same file journal as a revision.
    pub fn switch_managed_skill(&mut self,db:&mut Connection,root:&Path,bot:i64,id:i64,version:Option<i64>)->Result<(),String> {
        self.recover_managed_skills(db,root,bot)?;
        if head(db,bot,id)?.is_none() || version.is_none() { return self.use_version(db,bot,id,version) }
        let j=prepare_switch(db,bot,id,version.unwrap())?;
        files::publish_managed(root,bot,j.skill,j.expected_digest.as_deref(),&j.raw)?;
        finish(db,root,&j)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn body(step:&str)->Procedure {
        Procedure {name:"Synthetic format".into(),purpose:"Summarize synthetic notes".into(),
            triggers:vec!["synthetic summary".into()],steps:vec![step.into()],..Default::default()}
    }
    fn start()->(tempfile::TempDir,Connection,Fleet) {
        let root=tempfile::tempdir().unwrap();
        let db=vestra_core::open_database(":memory:".as_ref()).unwrap();
        let fleet=Fleet::load(&db).unwrap();
        (root,db,fleet)
    }
    #[test]
    fn prepared_file_journal_recovers_both_crash_boundaries_and_never_overwrites_unknown_edit() {
        let(root,mut db,mut fleet)=start();
        let origin=Origin{manual:true,..Default::default()};
        let(id,v1)=fleet.publish_manual_skill(&mut db,root.path(),0,None,None,&body("First"),&origin,None).unwrap();
        assert_eq!(v1,1);
        let first=files::read_managed(root.path(),0,id).unwrap().unwrap();
        assert!(files::load(root.path(),0).skills.is_empty(),"reserved file cannot bypass the managed gate");
        let first_j=prepare(&mut db,0,None,Some(id),&body("Second"),&origin,None).unwrap();
        // Crash before the file write: durable intent exists, old active version/file unchanged.
        assert_eq!(journal_rows(&db,0).unwrap().len(),1);
        fleet.recover_managed_skills(&mut db,root.path(),0).unwrap();
        assert!(journal_rows(&db,0).unwrap().is_empty());
        assert_eq!(fleet.skills(&db,0).unwrap()[0].active,Some(1));
        assert_eq!(files::read_managed(root.path(),0,id).unwrap().unwrap(),first);
        let j=prepare(&mut db,0,None,Some(id),&body("Second"),&origin,None).unwrap();
        assert_eq!(j.digest,first_j.digest);
        files::publish_managed(root.path(),0,id,j.expected_digest.as_deref(),&j.raw).unwrap();
        // Crash after the atomic file write but before activation.
        assert_eq!(fleet.skills(&db,0).unwrap()[0].active,Some(1));
        fleet.recover_managed_skills(&mut db,root.path(),0).unwrap();
        assert!(journal_rows(&db,0).unwrap().is_empty());
        assert_eq!(fleet.skills(&db,0).unwrap()[0].active,Some(2));
        let second=files::read_managed(root.path(),0,id).unwrap().unwrap();
        let _pending=prepare(&mut db,0,None,Some(id),&body("Third"),&origin,None).unwrap();
        let path=files::managed_folder(root.path(),0,id).unwrap().unwrap().join("SKILL.md");
        let unknown="---\nname: Unknown edit\npermissions: [send]\n---\nDo not overwrite this local edit.\n";
        std::fs::write(&path,unknown).unwrap();
        assert!(fleet.recover_managed_skills(&mut db,root.path(),0).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(),unknown);
        assert_eq!(fleet.skills(&db,0).unwrap()[0].active,Some(2));
        assert_eq!(fleet.approved_skill_markdown(&db,0,id).unwrap().unwrap().0,second);
        // User restores the exact previously approved bytes; unresolved intent cancels.
        std::fs::write(&path,&second).unwrap();
        fleet.recover_managed_skills(&mut db,root.path(),0).unwrap();
        fleet.switch_managed_skill(&mut db,root.path(),0,id,Some(1)).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(),first);
        assert_eq!(fleet.skills(&db,0).unwrap()[0].active,Some(1));
        assert_eq!(fleet.skills(&db,0).unwrap()[0].versions.len(),2);
    }

    #[test]
    fn canonical_journal_keeps_at_least_five_exact_approved_snapshots_and_changelog() {
        let(root,mut db,mut fleet)=start();
        let origin=Origin{manual:true,..Default::default()};
        let(id,_)=fleet.publish_manual_skill(&mut db,root.path(),0,None,None,&body("Step one"),&origin,None).unwrap();
        let mut saved=vec![files::read_managed(root.path(),0,id).unwrap().unwrap()];
        for n in 2..=6 {
            let(_,version)=fleet.publish_manual_skill(&mut db,root.path(),0,None,Some(id),&body(&format!("Step {n}")),&origin,None).unwrap();
            assert_eq!(version,n);
            saved.push(files::read_managed(root.path(),0,id).unwrap().unwrap());
        }
        for (at,raw) in saved.iter().enumerate(){
            assert_eq!(fleet.managed_version_markdown(&db,0,id,(at+1) as i64).unwrap().as_ref(),Some(raw));
        }
        fleet.switch_managed_skill(&mut db,root.path(),0,id,Some(2)).unwrap();
        assert_eq!(files::read_managed(root.path(),0,id).unwrap().as_ref(),Some(&saved[1]));
        let events:i64=db.query_row("SELECT COUNT(*) FROM bot_skill_changelog WHERE skill=?",[id],|r|r.get(0)).unwrap();
        assert_eq!(events,7);
        assert_eq!(fleet.skills(&db,0).unwrap()[0].versions.len(),6);
    }
}
