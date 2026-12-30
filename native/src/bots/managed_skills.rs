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
    ).map_err(err)?;
    for (field,kind) in [("review_candidate","INTEGER"),("review_body_digest","TEXT"),("review_seal","TEXT"),("rollback_reason","TEXT"),("rollback_evidence","TEXT")] {
        let exists:bool=db.query_row("SELECT EXISTS(SELECT 1 FROM pragma_table_info('bot_skill_file_journal') WHERE name=?)",[field],|r|r.get(0)).map_err(err)?;
        if !exists {db.execute_batch(&format!("ALTER TABLE bot_skill_file_journal ADD COLUMN {field} {kind}")).map_err(err)?;}
    }
    db.execute_batch("CREATE UNIQUE INDEX IF NOT EXISTS bot_skill_journal_review ON bot_skill_file_journal(review_candidate) WHERE review_candidate IS NOT NULL;").map_err(err)
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Journal {
    skill: i64, bot: i64, base: Option<i64>, expected_next: i64,
    expected_digest: Option<String>, version: i64, raw: String, digest: String,
    body: Option<String>, origin: Option<String>, lesson: Option<i64>, operation: String,
    review_candidate:Option<i64>, review_body_digest:Option<String>, review_seal:Option<String>, rollback_reason:Option<String>, rollback_evidence:Option<String>,
}

fn journal_rows(db:&Connection,bot:i64)->Result<Vec<Journal>,String> {
    let mut stmt=db.prepare(
        "SELECT skill,bot,base,expected_next,expected_digest,version,raw,digest,body,origin,lesson,operation,review_candidate,review_body_digest,review_seal,rollback_reason,rollback_evidence FROM bot_skill_file_journal WHERE bot=?1 ORDER BY skill"
    ).map_err(err)?;
    let rows=stmt.query_map([bot],|r| Ok(Journal {
        skill:r.get(0)?,bot:r.get(1)?,base:r.get(2)?,expected_next:r.get(3)?,expected_digest:r.get(4)?,
        version:r.get(5)?,raw:r.get(6)?,digest:r.get(7)?,body:r.get(8)?,origin:r.get(9)?,lesson:r.get(10)?,operation:r.get(11)?,review_candidate:r.get(12)?,review_body_digest:r.get(13)?,review_seal:r.get(14)?,rollback_reason:r.get(15)?,rollback_evidence:r.get(16)?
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
        "INSERT INTO bot_skill_file_journal(skill,bot,base,expected_next,expected_digest,version,raw,digest,body,origin,lesson,operation,review_candidate,review_body_digest,review_seal,rollback_reason,rollback_evidence,created)
            VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,unixepoch())",
        params![j.skill,j.bot,j.base,j.expected_next,j.expected_digest,j.version,j.raw,j.digest,j.body,j.origin,j.lesson,j.operation,j.review_candidate,j.review_body_digest,j.review_seal,j.rollback_reason,j.rollback_evidence]
    ).map_err(err)?;
    Ok(())
}

fn prepare(db:&mut Connection,bot:i64,project:Option<i64>,target:Option<i64>,body:&Procedure,origin:&Origin,lesson:Option<i64>,review:Option<&super::skill_review::Proof>)->Result<Journal,String> {
    let tx=db.transaction_with_behavior(TransactionBehavior::Immediate).map_err(err)?;
    let scope=live(&tx,bot)?;
    let (review_candidate,review_body_digest,review_seal)=if let Some(proof)=review{
        let e=&proof.evidence;
        if e.bot!=bot || e.project!=project || e.target!=target || lesson.is_some()
            || files::digest(&serde_json::to_string(body).map_err(err)?)!=e.body_digest {return Err(RECOVERY.into())}
        let checked=super::skill_review::verified_candidate(&tx,bot,e.id,&e.body_digest)?;
        let seal=super::skill_review::proof_fingerprint(proof)?;
        if super::skill_review::proof_fingerprint(&checked)?!=seal || already_activated(&tx,e.id)? {return Err(RECOVERY.into())}
        (Some(e.id),Some(e.body_digest.clone()),Some(seal))
    }else{(None,None,None)};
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
        origin:Some(serde_json::to_string(origin).map_err(err)?),lesson,operation:"publish".into(),review_candidate,review_body_digest,review_seal,rollback_reason:None,rollback_evidence:None};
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
        origin:Some(serde_json::to_string(&origin).map_err(err)?),lesson:None,operation:"markdown-edit".into(),review_candidate:None,review_body_digest:None,review_seal:None,rollback_reason:None,rollback_evidence:None};
    insert_journal(&tx,&j)?;
    tx.commit().map_err(err)?;
    Ok(j)
}

fn prepare_switch(db:&mut Connection,bot:i64,id:i64,version:i64,rollback:Option<&super::skill_uses::Rollback>)->Result<Journal,String> {
    let tx=db.transaction_with_behavior(TransactionBehavior::Immediate).map_err(err)?;
    let held=owned(&tx,bot,id)?;
    if let Some(rollback)=rollback {
        if rollback.bot!=bot||rollback.skill!=id||rollback.previous!=Some(version)||held.active!=Some(rollback.current)||held.paused{return Err(RECOVERY.into())}
        let key=if bot==0{"bot.learns".to_owned()}else{format!("bot.learns.bot.{bot}")};
        if vestra_core::read_setting(&tx,&key)?.as_deref()!=Some("auto"){return Err(RECOVERY.into())}
        let valid:bool=tx.query_row("SELECT EXISTS(SELECT 1 FROM bot_skill_rollback_pending WHERE bot=?1 AND skill=?2 AND current=?3 AND previous IS ?4 AND reason=?5 AND evidence_digest=?6)",params![bot,id,rollback.current,rollback.previous,rollback.reason,rollback.evidence_digest],|r|r.get(0)).map_err(err)?;
        if !valid{return Err(RECOVERY.into())}
        if rollback.reason=="retest"{
            super::skill_active_retest::verified_active_failure(&tx,bot,id,rollback.current,&rollback.evidence_digest)?;
            let actual=held.in_force().and_then(|v|v.base).filter(|base|held.version(*base).is_some_and(|v|v.approved));
            if actual!=rollback.previous{return Err(RECOVERY.into())}
        }else if !super::skill_uses::verified_performance(&tx,rollback)?{return Err(RECOVERY.into())}
    }
    if !held.version(version).is_some_and(|v|v.approved) { return Err(RECOVERY.into()) }
    let next:i64=tx.query_row("SELECT next FROM bot_skills WHERE id=?",[id],|r|r.get(0)).map_err(err)?;
    let old=head(&tx,bot,id)?.ok_or_else(||RECOVERY.to_owned())?;
    let (raw,digest)=file_version(&tx,id,version)?.ok_or_else(||RECOVERY.to_owned())?;
    if files::digest(&raw)!=digest { return Err(RECOVERY.into()) }
    let j=Journal {skill:id,bot,base:held.active,expected_next:next,expected_digest:Some(old),version,raw,digest,body:None,origin:None,lesson:None,operation:"switch".into(),review_candidate:None,review_body_digest:None,review_seal:None,rollback_reason:rollback.map(|r|r.reason.clone()),rollback_evidence:rollback.map(|r|r.evidence_digest.clone())};
    insert_journal(&tx,&j)?;
    tx.commit().map_err(err)?;
    Ok(j)
}


fn prepare_legacy_mirror(db:&mut Connection,bot:i64,id:i64)->Result<Journal,String>{
    let tx=db.transaction_with_behavior(TransactionBehavior::Immediate).map_err(err)?;
    let held=owned(&tx,bot,id)?;
    if head(&tx,bot,id)?.is_some(){return Err(RECOVERY.into())}
    let active=held.active.and_then(|v|held.version(v)).filter(|v|v.approved).ok_or(RECOVERY)?;
    let next:i64=tx.query_row("SELECT next FROM bot_skills WHERE id=?",[id],|r|r.get(0)).map_err(err)?;
    for version in held.versions.iter().filter(|v|v.approved){
        let raw=files::render_managed(&version.body,version.number)?;
        // Never publish a textual approximation of an existing approved procedure.
        if files::edited_procedure(&raw,&version.body)?!=version.body{return Err(RECOVERY.into())}
        let digest=files::digest(&raw);
        match file_version(&tx,id,version.number)? {
            Some((old,hash)) if old==raw&&hash==digest=>{},
            Some(_)=>return Err(RECOVERY.into()),
            None=>{tx.execute("INSERT INTO bot_skill_file_versions(skill,version,raw,digest) VALUES(?1,?2,?3,?4)",params![id,version.number,raw,digest]).map_err(err)?;}
        }
    }
    let(raw,digest)=file_version(&tx,id,active.number)?.ok_or(RECOVERY)?;
    let j=Journal{skill:id,bot,base:held.active,expected_next:next,expected_digest:None,version:active.number,raw,digest,body:None,origin:None,lesson:None,operation:"switch".into(),review_candidate:None,review_body_digest:None,review_seal:None,rollback_reason:None,rollback_evidence:None};
    insert_journal(&tx,&j)?;
    tx.commit().map_err(err)?;
    Ok(j)
}


fn prepare_permission(db:&mut Connection,root:&Path,bot:i64,id:i64,digest:&str)->Result<(Journal,super::skill_permission::Permission),String>{
    let tx=db.transaction_with_behavior(TransactionBehavior::Immediate).map_err(err)?;
    let c=super::skill_permission::get(&tx,bot,id)?;
    if c.state!="pending"||c.digest!=digest{return Err(RECOVERY.into())}
    let held=owned(&tx,bot,c.skill)?;
    let prior=held.active.and_then(|v|held.version(v)).filter(|v|v.approved).ok_or(RECOVERY)?;
    let (old,old_digest)=file_version(&tx,c.skill,prior.number)?.ok_or(RECOVERY)?;
    if prior.number!=c.base||old_digest!=c.base_digest||files::digest(&old)!=old_digest
        ||head(&tx,bot,c.skill)?.as_deref()!=Some(old_digest.as_str())
        ||files::read_managed(root,bot,c.skill)?.as_deref().map(files::digest).as_deref()!=Some(old_digest.as_str())
        ||files::permission_change(&old,&c.raw)!=Some(c.permission){return Err(RECOVERY.into())}
    let next:i64=tx.query_row("SELECT next FROM bot_skills WHERE id=?",[c.skill],|r|r.get(0)).map_err(err)?;
    if next<=0||next==i64::MAX{return Err(RECOVERY.into())}
    let origin=Origin{manual:true,..Default::default()};
    let j=Journal{skill:c.skill,bot,base:held.active,expected_next:next,expected_digest:Some(old_digest),version:next,
        raw:c.raw.clone(),digest:c.digest.clone(),body:Some(serde_json::to_string(&prior.body).map_err(err)?),
        origin:Some(serde_json::to_string(&origin).map_err(err)?),lesson:None,operation:"markdown-edit".into(),
        review_candidate:None,review_body_digest:None,review_seal:None,rollback_reason:None,rollback_evidence:None};
    insert_journal(&tx,&j)?;
    super::skill_permission::claim(&tx,&c)?;
    tx.commit().map_err(err)?;
    Ok((j,c.permission))
}

fn publish_switch(db:&Connection,root:&Path,j:&Journal)->Result<(),String>{
    let permission=super::skill_permission::accepted(db,j.bot,j.skill,j.version,&j.digest)?;
    if let Some(p)=permission{ files::publish_sensitive_managed(root,j.bot,j.skill,j.expected_digest.as_deref(),&j.raw,p) }
    else{files::publish_managed(root,j.bot,j.skill,j.expected_digest.as_deref(),&j.raw)}
}

fn already_activated(db:&Connection,candidate:i64)->Result<bool,String>{
    db.query_row("SELECT EXISTS(SELECT 1 FROM bot_skill_review_activations WHERE candidate=?)",[candidate],|r|r.get(0)).map_err(err)
}
fn check_review_seal(db:&Connection,j:&Journal)->Result<(),String> {
    if let Some(candidate)=j.review_candidate {
        let body_digest=j.review_body_digest.as_deref().ok_or(RECOVERY)?;
        let seal=j.review_seal.as_deref().ok_or(RECOVERY)?;
        let proof=super::skill_review::verified_candidate(db,j.bot,candidate,body_digest)?;
        if already_activated(db,candidate)?||super::skill_review::proof_fingerprint(&proof)?!=seal
            || proof.evidence.target.is_some_and(|id|id!=j.skill)||j.operation!="publish" {
            return Err(RECOVERY.into())
        }
    }else if j.review_body_digest.is_some()||j.review_seal.is_some(){return Err(RECOVERY.into())}
    Ok(())
}
fn finish(db:&mut Connection,root:&Path,j:&Journal)->Result<(),String> {
    let tx=db.transaction_with_behavior(TransactionBehavior::Immediate).map_err(err)?;
    let held=owned(&tx,j.bot,j.skill)?;
    let next:i64=tx.query_row("SELECT next FROM bot_skills WHERE id=?",[j.skill],|r|r.get(0)).map_err(err)?;
    let persisted=journal_rows(&tx,j.bot)?.iter().any(|row|row==j);
    if !persisted || held.active!=j.base || next!=j.expected_next || head(&tx,j.bot,j.skill)?!=j.expected_digest
        || files::digest(&j.raw)!=j.digest || files::read_managed(root,j.bot,j.skill)?.as_deref().map(files::digest).as_deref()!=Some(j.digest.as_str()) {
        return Err(RECOVERY.into())
    }
    check_review_seal(&tx,j)?;
    let permission=super::skill_permission::claimed(&tx,j.bot,j.skill,&j.digest)?;
    if let Some(reason)=j.rollback_reason.as_deref(){
        let valid:bool=tx.query_row("SELECT EXISTS(SELECT 1 FROM bot_skill_rollback_pending WHERE bot=?1 AND skill=?2 AND current IS ?3 AND previous=?4 AND reason=?5 AND evidence_digest=?6)",
            params![j.bot,j.skill,j.base,j.version,reason,j.rollback_evidence],|r|r.get(0)).map_err(err)?;
        if !valid||j.operation!="switch"{return Err(RECOVERY.into())}
        if reason=="retest"{
            let current=j.base.ok_or(RECOVERY)?;
            let actual=held.in_force().and_then(|v|v.base).filter(|base|held.version(*base).is_some_and(|v|v.approved));
            if actual!=Some(j.version){return Err(RECOVERY.into())}
            super::skill_active_retest::consume_active_failure(&tx,j.bot,j.skill,current,j.rollback_evidence.as_deref().ok_or(RECOVERY)?)?;
        }else{
            let rollback=super::skill_uses::Rollback{bot:j.bot,skill:j.skill,current:j.base.ok_or(RECOVERY)?,previous:Some(j.version),reason:reason.to_owned(),evidence_digest:j.rollback_evidence.clone().ok_or(RECOVERY)?};
            if !super::skill_uses::verified_performance(&tx,&rollback)?{return Err(RECOVERY.into())}
        }
    }
    match j.operation.as_str() {
        "publish" | "markdown-edit" => {
            let body:Procedure=serde_json::from_str(j.body.as_deref().ok_or(RECOVERY)?).map_err(err)?;
            let origin:Origin=serde_json::from_str(j.origin.as_deref().ok_or(RECOVERY)?).map_err(err)?;
            let exact=if let Some(c)=permission.as_ref(){
                let prior=held.active.and_then(|v|held.version(v)).ok_or(RECOVERY)?;
                let (old,old_digest)=file_version(&tx,j.skill,prior.number)?.ok_or(RECOVERY)?;
                j.operation=="markdown-edit" && origin.manual && j.review_candidate.is_none() && j.rollback_reason.is_none()
                && c.base==prior.number && Some(c.base_digest.as_str())==j.expected_digest.as_deref()
                && old_digest==c.base_digest && files::digest(&old)==old_digest && c.raw==j.raw && c.digest==j.digest
                && body==prior.body && files::permission_change(&old,&j.raw)==Some(c.permission)
            }else if j.operation=="publish" {
                files::render_managed(&body,j.version)?==j.raw
            } else {
                let prior=held.active.and_then(|v|held.version(v)).ok_or(RECOVERY)?;
                origin.manual && files::edited_procedure(&j.raw,&prior.body)?==body
            };
            if !exact || j.version!=next { return Err(RECOVERY.into()) }
            write_version(&tx,j.skill,j.version,&body,&origin,j.base)?;
            tx.execute("INSERT INTO bot_skill_file_versions(skill,version,raw,digest) VALUES(?1,?2,?3,?4)",params![j.skill,j.version,j.raw,j.digest]).map_err(err)?;
            if let Some(c)=permission.as_ref(){super::skill_permission::complete(&tx,c,j.version)?;}
            tx.execute("UPDATE bot_skills SET active=?1,next=?1+1 WHERE id=?2",params![j.version,j.skill]).map_err(err)?;
        },
        "switch" => {
            if !held.version(j.version).is_some_and(|v|v.approved) || file_version(&tx,j.skill,j.version)?!=Some((j.raw.clone(),j.digest.clone())) { return Err(RECOVERY.into()) }
            if j.expected_digest.is_none(){
                if j.base!=Some(j.version) || j.review_candidate.is_some() || j.rollback_reason.is_some(){return Err(RECOVERY.into())}
                for version in held.versions.iter().filter(|v|v.approved){
                    let raw=files::render_managed(&version.body,version.number)?;
                    if files::edited_procedure(&raw,&version.body)?!=version.body || file_version(&tx,j.skill,version.number)?!=Some((raw.clone(),files::digest(&raw))){return Err(RECOVERY.into())}
                }
            }
            if permission.is_some(){return Err(RECOVERY.into())}
            let approved=super::skill_permission::accepted(&tx,j.bot,j.skill,j.version,&j.digest)?;
            files::validate_approved_raw(&j.raw,approved)?;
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
    let operation=if let Some(candidate)=j.review_candidate{
        tx.execute("INSERT INTO bot_skill_review_activations(candidate,bot,skill,version,body_digest,proof_digest,at) VALUES(?1,?2,?3,?4,?5,?6,unixepoch())",
            params![candidate,j.bot,j.skill,j.version,j.review_body_digest,j.review_seal]).map_err(err)?;
        // Those verified source events now belong to this learned version; don't reuse them
        // to activate another candidate. Keep the local evidence rows for provenance.
        let (project,refs):(Option<i64>,String)=tx.query_row("SELECT project,correction_ids FROM bot_skill_review_candidates WHERE id=?1 AND bot=?2",params![candidate,j.bot],|r|Ok((r.get(0)?,r.get(1)?))).map_err(err)?;
        let refs:Vec<i64>=serde_json::from_str(&refs).map_err(err)?;
        let routine=super::skill_routine::is_source(&tx,j.bot,candidate)?;
        if routine {
            if !refs.is_empty(){return Err(RECOVERY.into())}
        }else{
            if refs.is_empty(){return Err(RECOVERY.into())}
            tx.execute("INSERT INTO bot_lessons(bot,question,state,skill,at) VALUES(?1,'',1,?2,unixepoch())",params![j.bot,j.skill]).map_err(err)?;
            let lesson=tx.last_insert_rowid();
            for correction in refs{
                let count=tx.execute("UPDATE bot_corrections SET lesson=?1 WHERE id=?2 AND bot=?3 AND project IS ?4 AND lesson IS NULL",params![lesson,correction,j.bot,project]).map_err(err)?;
                if count!=1{return Err(RECOVERY.into())}
            }
    
        }
        tx.execute("UPDATE bot_skill_review_candidates SET state='stale' WHERE id=?1 AND bot=?2 AND state='pending'",params![candidate,j.bot]).map_err(err)?;

        if routine{"reviewed-publish-routine".to_owned()}else{"reviewed-publish".to_owned()}
    }else if let Some(reason)=j.rollback_reason.as_deref(){
        tx.execute("DELETE FROM bot_skill_rollback_pending WHERE bot=?1 AND skill=?2 AND current IS ?3",params![j.bot,j.skill,j.base]).map_err(err)?;
        format!("rollback-{reason}")
    }else if permission.is_some(){"permission-accepted".to_owned()}else if j.operation=="switch"&&j.expected_digest.is_none(){"legacy-mirror".to_owned()}else{j.operation.clone()};
    tx.execute("INSERT INTO bot_skill_changelog(skill,version,base,operation,at) VALUES(?1,?2,?3,?4,unixepoch())",params![j.skill,j.version,j.base,operation]).map_err(err)?;
    tx.execute("DELETE FROM bot_skill_file_journal WHERE skill=?1 AND bot=?2",params![j.skill,j.bot]).map_err(err)?;
    tx.commit().map_err(err)
}

fn cancel_unwritten(db:&mut Connection,j:&Journal)->Result<(),String> {
    let tx=db.transaction_with_behavior(TransactionBehavior::Immediate).map_err(err)?;
    let held=owned(&tx,j.bot,j.skill)?;
    // Only the exact uncommitted journal can disappear; never remove an active old version.
    if held.active!=j.base || !journal_rows(&tx,j.bot)?.iter().any(|row|row==j) { return Err(RECOVERY.into()) }
    if let Some(c)=super::skill_permission::claimed(&tx,j.bot,j.skill,&j.digest)?{
        super::skill_permission::cancel_claim(&tx,&c)?;
    }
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
            if j.rollback_reason.as_deref()==Some("retest"){return Err(RECOVERY.into())}
            let seen=files::read_managed(root,bot,j.skill)?.as_deref().map(files::digest);
            if seen.as_deref()==Some(j.digest.as_str()) {
                if j.review_candidate.is_some(){return Err(RECOVERY.into())}
                finish(db,root,&j)?;
            }
            else if seen==j.expected_digest { cancel_unwritten(db,&j)?; }
            else { return Err(RECOVERY.into()) }
        }
        Ok(())
    }

    /// Entry only for an explicit user-approved/manual procedure. The automatic reviewer
    /// requires a separate exact proof gate before using this publication machinery.
    pub fn publish_manual_skill(&self,db:&mut Connection,root:&Path,bot:i64,project:Option<i64>,target:Option<i64>,body:&Procedure,origin:&Origin,lesson:Option<i64>)->Result<(i64,i64),String> {
        self.recover_managed_skills(db,root,bot)?;
        let j=prepare(db,bot,project,target,body,origin,lesson,None)?;
        files::publish_managed(root,bot,j.skill,j.expected_digest.as_deref(),&j.raw)?;
        finish(db,root,&j)?;
        Ok((j.skill,j.version))
    }

    /// The caller already rechecked the actual configured reviewer route. The journal and
    /// final transaction independently recheck current source/base/config and the exact seal.
    pub fn publish_reviewed_skill(&self,db:&mut Connection,root:&Path,proof:&super::skill_review::Proof)->Result<(i64,i64),String>{
        let e=&proof.evidence;
        self.recover_managed_skills(db,root,e.bot)?;
        let (body,chat,turn):(String,i64,i64)=db.query_row("SELECT body,source_chat,source_turn FROM bot_skill_review_candidates WHERE bot=?1 AND id=?2 AND state='pending'",params![e.bot,e.id],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?))).map_err(err)?;
        let body:Procedure=serde_json::from_str(&body).map_err(err)?;
        let origin=if super::skill_routine::is_source(db,e.bot,e.id)?{
            Origin{chat:None,turn:None,manual:false}
        }else{
            Origin{chat:Some(chat),turn:Some(usize::try_from(turn).map_err(err)?),manual:false}
        };
        let j=prepare(db,e.bot,e.project,e.target,&body,&origin,None,Some(proof))?;
        files::publish_managed(root,e.bot,j.skill,j.expected_digest.as_deref(),&j.raw)?;
        finish(db,root,&j)?;
        Ok((j.skill,j.version))
    }

    pub fn reviewed_journal_candidates(&self,db:&Connection,bot:i64)->Result<Vec<(i64,String)>,String>{
        Ok(journal_rows(db,bot)?.into_iter().filter_map(|j|Some((j.review_candidate?,j.review_body_digest?))).collect())
    }

    /// Resume a previously prepared reviewed publication only after the App has checked the
    /// currently authorized route. Never spend another provider call or overwrite an unknown edit.
    pub fn resume_reviewed_skill(&self,db:&mut Connection,root:&Path,proof:&super::skill_review::Proof)->Result<(i64,i64),String>{
        let e=&proof.evidence;
        let j=journal_rows(db,e.bot)?.into_iter().find(|j|j.review_candidate==Some(e.id)).ok_or(RECOVERY)?;
        if j.review_seal.as_deref()!=Some(super::skill_review::proof_fingerprint(proof)?.as_str()){return Err(RECOVERY.into())}
        check_review_seal(db,&j)?;
        let seen=files::read_managed(root,e.bot,j.skill)?.as_deref().map(files::digest);
        if seen==j.expected_digest {
            files::publish_managed(root,e.bot,j.skill,j.expected_digest.as_deref(),&j.raw)?;
        }else if seen.as_deref()!=Some(j.digest.as_str()){return Err(RECOVERY.into())}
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

    pub fn legacy_needs_mirror(&self,db:&Connection,bot:i64)->Result<bool,String>{
        live(db,bot)?;
        db.query_row("SELECT EXISTS(SELECT 1 FROM bot_skills s LEFT JOIN bot_skill_file_heads h ON h.skill=s.id WHERE s.bot=?1 AND s.active IS NOT NULL AND h.skill IS NULL)",[bot],|r|r.get(0)).map_err(err)
    }

    /// Mirror existing approved SQLite versions without creating a new version, altering
    /// the active pointer/paused flag or origin, or adopting an unowned reserved file.
    pub fn mirror_legacy_skills(&self,db:&mut Connection,root:&Path,bot:i64)->Result<(),String>{
        self.recover_managed_skills(db,root,bot)?;
        let ids:Vec<i64>={
            let mut stmt=db.prepare("SELECT s.id FROM bot_skills s LEFT JOIN bot_skill_file_heads h ON h.skill=s.id WHERE s.bot=?1 AND s.active IS NOT NULL AND h.skill IS NULL ORDER BY s.id").map_err(err)?;
            let rows=stmt.query_map([bot],|r|r.get(0)).map_err(err)?;
            rows.collect::<rusqlite::Result<Vec<_>>>().map_err(err)?
        };
        let mut blocked=None;
        for id in ids{
            let outcome=(||->Result<(),String>{
                if files::read_managed(root,bot,id)?.is_some(){return Err(CHANGED.into())}
                let j=prepare_legacy_mirror(db,bot,id)?;
                files::publish_managed(root,bot,id,None,&j.raw)?;
                finish(db,root,&j)
            })();
            if let Err(e)=outcome{
                // Preserve this old approved database procedure and any unknown local bytes.
                // Do not proceed through an unresolved prepared journal.
                blocked=Some(e);
                if !journal_rows(db,bot)?.is_empty(){break}
            }
        }
        blocked.map_or(Ok(()),Err)
    }


    /// A user explicitly saved the full Markdown in the editor. Only a single exact
    /// permission declaration on the otherwise identical approved raw is staged here.
    pub fn stage_sensitive_permission(&self,db:&mut Connection,root:&Path,bot:i64,id:i64,raw:&str)->Result<Option<i64>,String>{
        self.recover_managed_skills(db,root,bot)?;
        let held=owned(db,bot,id)?;
        let prior=held.active.and_then(|v|held.version(v)).filter(|v|v.approved).ok_or(RECOVERY)?;
        let Some((old,old_digest))=file_version(db,id,prior.number)? else{return Ok(None)};
        let Some(permission)=files::permission_change(&old,raw) else{return Ok(None)};
        let tx=db.transaction_with_behavior(TransactionBehavior::Immediate).map_err(err)?;
        let fresh=owned(&tx,bot,id)?;
        if fresh.active!=held.active||head(&tx,bot,id)?.as_deref()!=Some(old_digest.as_str())
            ||file_version(&tx,id,prior.number)?!=Some((old.clone(),old_digest.clone()))
            ||files::digest(&old)!=old_digest||files::read_managed(root,bot,id)?.as_deref().map(files::digest).as_deref()!=Some(old_digest.as_str()){
            return Err(RECOVERY.into())
        }
        let candidate=super::skill_permission::stage(&tx,bot,id,prior.number,&old_digest,raw,permission)?;
        tx.commit().map_err(err)?;
        Ok(Some(candidate))
    }

    /// Called exclusively by the exact Notch Accept control; not by a model or chat message.
    pub fn accept_sensitive_permission(&self,db:&mut Connection,root:&Path,bot:i64,id:i64,digest:&str)->Result<(),String>{
        self.recover_managed_skills(db,root,bot)?;
        let(j,permission)=prepare_permission(db,root,bot,id,digest)?;
        files::publish_sensitive_managed(root,bot,j.skill,j.expected_digest.as_deref(),&j.raw,permission)?;
        finish(db,root,&j)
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

    pub fn managed_changelog(&self,db:&Connection,bot:i64,id:i64)->Result<Vec<(i64,Option<i64>,String,i64)>,String>{
        owned(db,bot,id)?;
        let mut stmt=db.prepare("SELECT version,base,operation,at FROM bot_skill_changelog WHERE skill=? ORDER BY id DESC").map_err(err)?;
        let rows=stmt.query_map([id],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?))).map_err(err)?;
        rows.collect::<rusqlite::Result<_>>().map_err(err)
    }

    pub fn managed_version_markdown(&self,db:&Connection,bot:i64,id:i64,version:i64)->Result<Option<String>,String> {
        let held=owned(db,bot,id)?;
        if !held.version(version).is_some_and(|v|v.approved) {return Err(RECOVERY.into())}
        let Some((raw,digest))=file_version(db,id,version)? else{return Ok(None)};
        if files::digest(&raw)!=digest{return Err(RECOVERY.into())}
        Ok(Some(raw))
    }

    pub fn apply_managed_rollback(&mut self,db:&mut Connection,root:&Path,rollback:&super::skill_uses::Rollback)->Result<bool,String>{
        if rollback.reason!="performance"{return Err(RECOVERY.into())}
        if !super::skill_uses::verified_performance(db,rollback)?{
            // Keep actual trial history; the exact stale pending claim is no longer actionable.
            self.cancel_skill_rollback(db,rollback)?;
            return Ok(false)
        }
        self.apply_rollback_inner(db,root,rollback)
    }
    /// The caller has rechecked the actual canonical file and reviewer route; the exact
    /// durable evaluated receipt is independently verified here before the journal.
    pub fn apply_verified_retest_rollback(&mut self,db:&mut Connection,root:&Path,rollback:&super::skill_uses::Rollback,proof:&super::skill_active_retest::ActiveFailureProof)->Result<bool,String>{
        if rollback.reason!="retest"||rollback.bot!=proof.evidence.bot||rollback.skill!=proof.evidence.skill||rollback.current!=proof.evidence.version||rollback.evidence_digest!=proof.digest
            ||super::skill_active_retest::verified_active_failure(db,rollback.bot,rollback.skill,rollback.current,&proof.digest)?!=*proof{return Err(RECOVERY.into())}
        self.apply_rollback_inner(db,root,rollback)
    }
    fn apply_rollback_inner(&mut self,db:&mut Connection,root:&Path,rollback:&super::skill_uses::Rollback)->Result<bool,String>{
        self.recover_managed_skills(db,root,rollback.bot)?;
        let held=owned(db,rollback.bot,rollback.skill)?;
        let key=if rollback.bot==0{"bot.learns".to_owned()}else{format!("bot.learns.bot.{}",rollback.bot)};
        if vestra_core::read_setting(db,&key)?.as_deref()!=Some("auto") || held.active!=Some(rollback.current) || held.paused{
            self.cancel_skill_rollback(db,rollback)?;
            return Ok(false)
        }
        let valid:bool=db.query_row("SELECT EXISTS(SELECT 1 FROM bot_skill_rollback_pending WHERE bot=?1 AND skill=?2 AND current=?3 AND previous IS ?4 AND reason=?5 AND evidence_digest=?6)",
            params![rollback.bot,rollback.skill,rollback.current,rollback.previous,rollback.reason,rollback.evidence_digest],|r|r.get(0)).map_err(err)?;
        if !valid{return Ok(false)}
        if let Some(previous)=rollback.previous {
            let j=prepare_switch(db,rollback.bot,rollback.skill,previous,Some(rollback))?;
            publish_switch(db,root,&j)?;
            finish(db,root,&j)?;
        }else{
            let tx=db.transaction_with_behavior(TransactionBehavior::Immediate).map_err(err)?;
            let held=owned(&tx,rollback.bot,rollback.skill)?;
            if held.active!=Some(rollback.current)||held.paused||rollback.reason!="retest"||held.in_force().and_then(|v|v.base).filter(|base|held.version(*base).is_some_and(|v|v.approved)).is_some(){return Err(RECOVERY.into())}
            super::skill_active_retest::consume_active_failure(&tx,rollback.bot,rollback.skill,rollback.current,&rollback.evidence_digest)?;
            // No prior approved version: pause the exact version, retain its visible
            // history and bytes, and require explicit user resume instead of hiding it.
            tx.execute("UPDATE bot_skills SET paused=1 WHERE id=?",[rollback.skill]).map_err(err)?;
            tx.execute("INSERT INTO bot_skill_changelog(skill,version,base,operation,at) VALUES(?1,?2,NULL,'rollback-inactive',unixepoch())",params![rollback.skill,rollback.current]).map_err(err)?;
            self.cancel_skill_rollback(&tx,rollback)?;
            tx.commit().map_err(err)?;
        }
        Ok(true)
    }


    pub fn prepared_retest_rollbacks(&self,db:&Connection,bot:i64)->Result<Vec<super::skill_uses::Rollback>,String>{
        Ok(journal_rows(db,bot)?.into_iter().filter_map(|j|{
            if j.rollback_reason.as_deref()!=Some("retest"){return None}
            Some(super::skill_uses::Rollback{bot:j.bot,skill:j.skill,current:j.base?,previous:Some(j.version),reason:"retest".into(),evidence_digest:j.rollback_evidence?})
        }).collect())
    }

    /// App separately rechecks the actual reviewer route. The previous approved physical
    /// target may already be on disk after a crash; validate exact journal/DB proof rather
    /// than requiring the old active physical bytes that were legitimately swapped.
    pub fn resume_verified_retest_rollback(&mut self,db:&mut Connection,root:&Path,proof:&super::skill_active_retest::ActiveFailureProof)->Result<(),String>{
        let e=&proof.evidence;
        if super::skill_active_retest::verified_active_failure(db,e.bot,e.skill,e.version,&proof.digest)?!=*proof{return Err(RECOVERY.into())}
        let j=journal_rows(db,e.bot)?.into_iter().find(|j|j.skill==e.skill&&j.base==Some(e.version)&&j.rollback_reason.as_deref()==Some("retest")&&j.rollback_evidence.as_deref()==Some(proof.digest.as_str())).ok_or(RECOVERY)?;
        let seen=files::read_managed(root,e.bot,e.skill)?.as_deref().map(files::digest);
        if seen==j.expected_digest{publish_switch(db,root,&j)?;}
        else if seen.as_deref()!=Some(j.digest.as_str()){return Err(RECOVERY.into())}
        finish(db,root,&j)
    }

    #[cfg(test)]
    pub fn prepare_retest_swap_for_test(&self,db:&mut Connection,root:&Path,rollback:&super::skill_uses::Rollback)->Result<(),String>{
        let j=prepare_switch(db,rollback.bot,rollback.skill,rollback.previous.ok_or(RECOVERY)?,Some(rollback))?;
        publish_switch(db,root,&j)
    }

    /// A user-selected older approved version uses the same file journal as a revision.
    pub fn switch_managed_skill(&mut self,db:&mut Connection,root:&Path,bot:i64,id:i64,version:Option<i64>)->Result<(),String> {
        self.recover_managed_skills(db,root,bot)?;
        if head(db,bot,id)?.is_none() || version.is_none() { return self.use_version(db,bot,id,version) }
        let j=prepare_switch(db,bot,id,version.unwrap(),None)?;
        publish_switch(db,root,&j)?;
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
        let first_j=prepare(&mut db,0,None,Some(id),&body("Second"),&origin,None,None).unwrap();
        // Crash before the file write: durable intent exists, old active version/file unchanged.
        assert_eq!(journal_rows(&db,0).unwrap().len(),1);
        fleet.recover_managed_skills(&mut db,root.path(),0).unwrap();
        assert!(journal_rows(&db,0).unwrap().is_empty());
        assert_eq!(fleet.skills(&db,0).unwrap()[0].active,Some(1));
        assert_eq!(files::read_managed(root.path(),0,id).unwrap().unwrap(),first);
        let j=prepare(&mut db,0,None,Some(id),&body("Second"),&origin,None,None).unwrap();
        assert_eq!(j.digest,first_j.digest);
        files::publish_managed(root.path(),0,id,j.expected_digest.as_deref(),&j.raw).unwrap();
        // Crash after the atomic file write but before activation.
        assert_eq!(fleet.skills(&db,0).unwrap()[0].active,Some(1));
        fleet.recover_managed_skills(&mut db,root.path(),0).unwrap();
        assert!(journal_rows(&db,0).unwrap().is_empty());
        assert_eq!(fleet.skills(&db,0).unwrap()[0].active,Some(2));
        let second=files::read_managed(root.path(),0,id).unwrap().unwrap();
        let _pending=prepare(&mut db,0,None,Some(id),&body("Third"),&origin,None,None).unwrap();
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

    #[test]
    fn legacy_journal_recovery_mirrors_exact_prior_version_without_new_approval_or_state_change(){
        let(root,mut db,mut fleet)=start();
        let origin=Origin{chat:Some(17),turn:Some(3),manual:false};
        let id=fleet.add_skill(&mut db,0,None,&body("First exact step"),&origin).unwrap();
        fleet.revise_skill(&mut db,0,id,&body("Second exact step"),&Origin{manual:true,..Default::default()}).unwrap();
        fleet.pause_skill(&mut db,0,id,true).unwrap();
        let old=owned(&db,0,id).unwrap();
        let j=prepare_legacy_mirror(&mut db,0,id).unwrap();
        assert_eq!(j.base,Some(2));
        assert_eq!(j.version,2);
        assert!(j.expected_digest.is_none());
        fleet.recover_managed_skills(&mut db,root.path(),0).unwrap();
        assert_eq!(owned(&db,0,id).unwrap(),old);
        assert!(files::read_managed(root.path(),0,id).unwrap().is_none());
        let j=prepare_legacy_mirror(&mut db,0,id).unwrap();
        files::publish_managed(root.path(),0,id,None,&j.raw).unwrap();
        assert_eq!(owned(&db,0,id).unwrap(),old);
        fleet.recover_managed_skills(&mut db,root.path(),0).unwrap();
        assert_eq!(owned(&db,0,id).unwrap(),old);
        assert_eq!(files::read_managed(root.path(),0,id).unwrap().as_deref(),Some(j.raw.as_str()));
        assert_eq!(fleet.managed_changelog(&db,0,id).unwrap()[0].2,"legacy-mirror");
        assert_eq!(fleet.managed_version_markdown(&db,0,id,1).unwrap().unwrap(),files::render_managed(&old.versions[0].body,1).unwrap());
        assert!(!fleet.legacy_needs_mirror(&db,0).unwrap());
    }

    #[test]
    fn exact_sensitive_manual_journal_recovers_without_replaying_consent_or_losing_previous_version(){
        let(root,mut db,mut fleet)=start();
        let origin=Origin{manual:true,..Default::default()};
        let(id,_)=fleet.publish_manual_skill(&mut db,root.path(),0,None,None,&body("Existing approved step"),&origin,None).unwrap();
        let old=files::read_managed(root.path(),0,id).unwrap().unwrap();
        let raw=old.replace("permissions: []","permissions: [send]");
        let candidate=fleet.stage_sensitive_permission(&mut db,root.path(),0,id,&raw).unwrap().unwrap();
        let digest=files::digest(&raw);
        let wrong=files::digest("different declaration");
        assert!(fleet.accept_sensitive_permission(&mut db,root.path(),0,candidate,&wrong).is_err());
        assert!(!super::super::skill_permission::reject(&db,0,candidate,&wrong).unwrap());
        assert_eq!(files::read_managed(root.path(),0,id).unwrap().as_deref(),Some(old.as_str()));
        let(j,_)=prepare_permission(&mut db,root.path(),0,candidate,&digest).unwrap();
        assert_eq!(owned(&db,0,id).unwrap().active,Some(1));
        assert_eq!(files::read_managed(root.path(),0,id).unwrap().as_deref(),Some(old.as_str()));
        // Crash before file publication cancels the prepared claim. A fresh explicit Notch
        // decision is required; the old approved file/active version are unchanged.
        fleet.recover_managed_skills(&mut db,root.path(),0).unwrap();
        assert_eq!(super::super::skill_permission::get(&db,0,candidate).unwrap().state,"pending");
        let(next,permission)=prepare_permission(&mut db,root.path(),0,candidate,&digest).unwrap();
        assert_eq!(next.raw,j.raw);
        files::publish_sensitive_managed(root.path(),0,id,next.expected_digest.as_deref(),&next.raw,permission).unwrap();
        assert_eq!(owned(&db,0,id).unwrap().active,Some(1));
        // Crash after exact file persistence finishes the already recorded acceptance once.
        fleet.recover_managed_skills(&mut db,root.path(),0).unwrap();
        assert_eq!(owned(&db,0,id).unwrap().active,Some(2));
        assert_eq!(super::super::skill_permission::get(&db,0,candidate).unwrap().state,"consumed");
        assert_eq!(super::super::skill_permission::accepted(&db,0,id,2,&digest).unwrap(),Some(permission));
        assert!(fleet.accept_sensitive_permission(&mut db,root.path(),0,candidate,&digest).is_err(),"consumed Notch approval cannot replay");
        assert_eq!(fleet.managed_version_markdown(&db,0,id,1).unwrap().as_deref(),Some(old.as_str()));
        fleet.switch_managed_skill(&mut db,root.path(),0,id,Some(1)).unwrap();
        assert_eq!(files::read_managed(root.path(),0,id).unwrap().as_deref(),Some(old.as_str()));
        fleet.switch_managed_skill(&mut db,root.path(),0,id,Some(2)).unwrap();
        assert_eq!(files::read_managed(root.path(),0,id).unwrap().as_deref(),Some(raw.as_str()));
        assert_eq!(owned(&db,0,id).unwrap().versions.len(),2);
    }
    #[test]
    fn genuine_performance_pending_rolls_back_once_after_same_root_file_swap_crash(){
        use super::super::skill_uses::UseTicket;
        let(root,mut db,mut fleet)=start();
        vestra_core::write_setting(&db,"bot.learns","auto").unwrap();
        let origin=Origin{manual:true,..Default::default()};
        let(id,_)=fleet.publish_manual_skill(&mut db,root.path(),0,None,None,&body("Always use exactly 3 bullets"),&origin,None).unwrap();
        let v1=files::read_managed(root.path(),0,id).unwrap().unwrap();
        let route=files::digest("synthetic comparable route");
        let ticket=|version,raw:&str|UseTicket{bot:0,skill:id,version,raw_digest:files::digest(raw),model_digest:route.clone(),name:"Synthetic format".into(),exact_file:true,score_eligible:true,performance_trial:true};
        for turn in 0..10{
            assert!(fleet.record_managed_use(&mut db,&ticket(1,&v1),1,turn,"synthetic summary","- A\n- B\n- C",true,true).unwrap().is_none());
        }
        fleet.publish_manual_skill(&mut db,root.path(),0,None,Some(id),&body("Always use exactly 4 bullets"),&origin,None).unwrap();
        let v2=files::read_managed(root.path(),0,id).unwrap().unwrap();
        // Backend synthetic historical activation fixture; actual reviewed activation and
        // exact model dispatch are independently covered by real App Runtime tests.
        let current_body:String=db.query_row("SELECT body FROM bot_skill_versions WHERE skill=?1 AND version=2",[id],|r|r.get(0)).unwrap();
        db.execute("INSERT INTO bot_skill_review_activations(candidate,bot,skill,version,body_digest,proof_digest,at) VALUES(997,0,?1,2,?2,?3,1)",params![id,files::digest(&current_body),files::digest("synthetic fixture proof")]).unwrap();
        let mut pending=None;
        for turn in 10..20{
            pending=fleet.record_managed_use(&mut db,&ticket(2,&v2),1,turn,"synthetic summary","- A",true,true).unwrap().or(pending);
        }
        let rollback=pending.expect("actual 10 + 10 known comparable trials");
        let j=prepare_switch(&mut db,0,id,1,Some(&rollback)).unwrap();
        publish_switch(&db,root.path(),&j).unwrap();
        assert_eq!(owned(&db,0,id).unwrap().active,Some(2));
        let fleet=Fleet::load(&db).unwrap();
        fleet.recover_managed_skills(&mut db,root.path(),0).unwrap();
        fleet.recover_managed_skills(&mut db,root.path(),0).unwrap();
        assert_eq!(owned(&db,0,id).unwrap().active,Some(1));
        assert_eq!(files::read_managed(root.path(),0,id).unwrap().as_deref(),Some(v1.as_str()));
        assert!(fleet.pending_skill_rollbacks(&db,0).unwrap().is_empty());
    }

}
