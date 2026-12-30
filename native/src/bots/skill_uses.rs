//! Exact managed skill use observations: no raw request/answer content, no generic model
//! success, no guessed usage after a reply. The ticket was issued at actual instruction assembly.

use super::{Fleet,err};
use super::skills::owned;
use rusqlite::{Connection,TransactionBehavior,params};
use crate::bots::skill_files;

#[derive(Clone,Debug)]
pub struct UseTicket {
    pub bot:i64,
    pub skill:i64,
    pub version:i64,
    pub raw_digest:String,
    pub model_digest:String,
    pub name:String,
    /// Unknown/missing canonical file integrity is never a scored success.
    pub exact_file:bool,
    pub score_eligible:bool,
    /// An explicit correction/override is audit evidence, not a performance trial of the old rule.
    pub performance_trial:bool,
}

#[derive(Clone,Debug)]
pub struct Performance {
    pub observations:usize,
    pub verified:usize,
    pub comparable_success:Option<usize>,
    pub route:Option<String>,
}
#[derive(Clone,Debug,PartialEq,Eq)]
pub struct Rollback {
    pub bot:i64,
    pub skill:i64,
    pub current:i64,
    pub previous:Option<i64>,
    pub reason:String,
    pub evidence_digest:String,
}

pub(super) fn migrate(db:&Connection)->Result<(),String> {
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS bot_skill_review_activations (
            candidate INTEGER PRIMARY KEY,
            bot INTEGER NOT NULL REFERENCES bots(id),
            skill INTEGER NOT NULL REFERENCES bot_skills(id), version INTEGER NOT NULL,
            body_digest TEXT NOT NULL, proof_digest TEXT NOT NULL, at INTEGER NOT NULL,
            UNIQUE(skill,version)
         );
         CREATE TABLE IF NOT EXISTS bot_skill_uses (
            id INTEGER PRIMARY KEY AUTOINCREMENT, bot INTEGER NOT NULL REFERENCES bots(id),
            skill INTEGER NOT NULL REFERENCES bot_skills(id), version INTEGER NOT NULL,
            raw_digest TEXT NOT NULL, model_digest TEXT NOT NULL, chat INTEGER NOT NULL, turn INTEGER NOT NULL,
            request_digest TEXT NOT NULL, result_digest TEXT NOT NULL,
            trial INTEGER NOT NULL, verified INTEGER CHECK(verified IS NULL OR verified IN (0,1)), at INTEGER NOT NULL,
            UNIQUE(bot,chat,turn,skill)
         );
         CREATE INDEX IF NOT EXISTS bot_skill_uses_version ON bot_skill_uses(bot,skill,version,id);
         CREATE TABLE IF NOT EXISTS bot_skill_rollback_pending (
            skill INTEGER PRIMARY KEY REFERENCES bot_skills(id), bot INTEGER NOT NULL REFERENCES bots(id),
            current INTEGER NOT NULL, previous INTEGER, reason TEXT NOT NULL, evidence_digest TEXT NOT NULL,
            created INTEGER NOT NULL
         );
         CREATE TRIGGER IF NOT EXISTS bot_skill_rollback_active_changed AFTER UPDATE OF active,paused ON bot_skills
         WHEN OLD.active IS NOT NEW.active OR OLD.paused IS NOT NEW.paused
         BEGIN DELETE FROM bot_skill_rollback_pending WHERE skill=OLD.id AND bot=OLD.bot; END;
         CREATE TRIGGER IF NOT EXISTS bot_skill_rollback_body_changed AFTER UPDATE OF body ON bot_skill_versions
         WHEN OLD.body IS NOT NEW.body
         BEGIN DELETE FROM bot_skill_rollback_pending WHERE skill=OLD.skill AND current=OLD.version; END;"
    ).map_err(err)
}

type Trial=(i64,String,String,String,String,Option<bool>);
fn trial_window(db:&Connection,bot:i64,skill:i64,version:i64)->Result<Vec<Trial>,String>{
    let mut stmt=db.prepare("SELECT id,raw_digest,model_digest,request_digest,result_digest,verified FROM bot_skill_uses WHERE bot=?1 AND skill=?2 AND version=?3 AND trial=1 ORDER BY id DESC LIMIT 10").map_err(err)?;
    let rows=stmt.query_map(params![bot,skill,version],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?,r.get(5)?))).map_err(err)?;
    rows.collect::<rusqlite::Result<Vec<_>>>().map_err(err)
}

/// Bind the exact latest twenty comparable observations, approved version bytes and
/// reviewed activation. A later trial, changed base, mixed model or unknown result
/// makes an old pending safety action stale, including after a crash.
fn performance_seal(db:&Connection,bot:i64,skill:i64,current:i64,base:i64)->Result<Option<String>,String>{
    use rusqlite::OptionalExtension;
    let held=owned(db,bot,skill)?;
    if held.active!=Some(current)||held.paused||!held.version(current).is_some_and(|v|v.approved&&v.base==Some(base))||!held.version(base).is_some_and(|v|v.approved){return Ok(None)}
    let current_file:Option<(String,String,String)>=db.query_row("SELECT f.raw,f.digest,v.body FROM bot_skill_file_versions f JOIN bot_skill_versions v ON v.skill=f.skill AND v.version=f.version AND v.approved=1 JOIN bot_skill_file_heads h ON h.skill=f.skill AND h.bot=?3 AND h.current_digest=f.digest WHERE f.skill=?1 AND f.version=?2",params![skill,current,bot],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?))).optional().map_err(err)?;
    let base_file:Option<(String,String)>=db.query_row("SELECT raw,digest FROM bot_skill_file_versions WHERE skill=?1 AND version=?2",params![skill,base],|r|Ok((r.get(0)?,r.get(1)?))).optional().map_err(err)?;
    let (Some((current_text,current_raw,current_body)),Some((base_text,base_raw)))=(current_file,base_file) else{return Ok(None)};
    if skill_files::digest(&current_text)!=current_raw||skill_files::digest(&base_text)!=base_raw{return Ok(None)}
    let receipt:Option<(i64,String,String)>=db.query_row("SELECT candidate,body_digest,proof_digest FROM bot_skill_review_activations WHERE bot=?1 AND skill=?2 AND version=?3",params![bot,skill,current],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?))).optional().map_err(err)?;
    let Some(receipt)=receipt else{return Ok(None)};
    let hash=|value:&str|value.len()==64&&value.bytes().all(|b|b.is_ascii_hexdigit());
    if !hash(&receipt.1)||!hash(&receipt.2)||!hash(&current_raw)||!hash(&base_raw)||skill_files::digest(&current_body)!=receipt.1{return Ok(None)}
    let now=trial_window(db,bot,skill,current)?;
    let prior=trial_window(db,bot,skill,base)?;
    let Some(model)=now.first().map(|row|&row.2) else{return Ok(None)};
    let exact=|rows:&[Trial],raw:&str|rows.len()==10&&rows.iter().all(|row|row.1==raw&&&row.2==model&&row.5.is_some());
    if model.len()!=64||!model.bytes().all(|b|b.is_ascii_hexdigit())||!exact(&now,&current_raw)||!exact(&prior,&base_raw){return Ok(None)}
    let successes=|rows:&[Trial]|rows.iter().filter(|row|row.5==Some(true)).count();
    if successes(&prior)<successes(&now)+2{return Ok(None)}
    let seal=serde_json::to_string(&("performance-v2",bot,skill,current,base,&current_raw,&base_raw,&receipt,&now,&prior)).map_err(err)?;
    Ok(Some(skill_files::digest(&seal)))
}
pub(super) fn verified_performance(db:&Connection,rollback:&Rollback)->Result<bool,String>{
    let Some(base)=rollback.previous else{return Ok(false)};
    let key=if rollback.bot==0{"bot.learns".to_owned()}else{format!("bot.learns.bot.{}",rollback.bot)};
    if rollback.reason!="performance"||vestra_core::read_setting(db,&key)?.as_deref()!=Some("auto"){return Ok(false)}
    Ok(performance_seal(db,rollback.bot,rollback.skill,rollback.current,base)?.as_deref()==Some(rollback.evidence_digest.as_str()))
}

fn schedule(db:&Connection,rollback:&Rollback)->Result<(),String> {
    db.execute("INSERT INTO bot_skill_rollback_pending(skill,bot,current,previous,reason,evidence_digest,created) VALUES(?1,?2,?3,?4,?5,?6,unixepoch()) 
        ON CONFLICT(skill) DO UPDATE SET current=excluded.current,previous=excluded.previous,reason=excluded.reason,evidence_digest=excluded.evidence_digest,created=excluded.created WHERE bot_skill_rollback_pending.current<>excluded.current OR (bot_skill_rollback_pending.reason='performance' AND excluded.reason='performance')",
        params![rollback.skill,rollback.bot,rollback.current,rollback.previous,rollback.reason,rollback.evidence_digest]).map_err(err)?;
    Ok(())
}

impl Fleet {
    pub fn skill_performance(&self,db:&Connection,bot:i64,skill:i64,version:i64)->Result<Performance,String>{
        let held=owned(db,bot,skill)?;
        if held.version(version).is_none(){return Err("The skill version no longer exists.".into())}
        let mut stmt=db.prepare("SELECT verified,model_digest FROM bot_skill_uses WHERE bot=?1 AND skill=?2 AND version=?3 AND trial=1 ORDER BY id DESC LIMIT 10").map_err(err)?;
        let rows=stmt.query_map(params![bot,skill,version],|r|Ok((r.get::<_,Option<bool>>(0)?,r.get::<_,String>(1)?))).map_err(err)?;
        let rows=rows.collect::<rusqlite::Result<Vec<_>>>().map_err(err)?;
        let observations=rows.len();
        let verified=rows.iter().filter(|(v,_)|v.is_some()).count();
        let route=rows.first().map(|(_,route)|route.clone()).filter(|route|rows.iter().all(|(_,m)|m==route));
        let comparable_success=(observations==10&&verified==10&&route.is_some()).then(||rows.iter().filter(|(v,_)|*v==Some(true)).count());
        Ok(Performance{observations,verified,comparable_success,route})
    }


    /// A genuine independently evaluated active failure is the only non-performance way
    /// to request rollback. It stays exact to the current version and one durable receipt.
    pub fn schedule_verified_retest_rollback(&self,db:&mut Connection,proof:&super::skill_active_retest::ActiveFailureProof)->Result<Option<Rollback>,String>{
        let tx=db.transaction_with_behavior(TransactionBehavior::Immediate).map_err(err)?;
        let e=&proof.evidence;
        if super::skill_active_retest::verified_active_failure(&tx,e.bot,e.skill,e.version,&proof.digest)?!=*proof{return Err("The active skill failure is stale.".into())}
        let held=owned(&tx,e.bot,e.skill)?;
        let previous=held.in_force().filter(|v|v.number==e.version&&v.approved).ok_or("The active skill failure is stale.")?.base.filter(|base|held.version(*base).is_some_and(|v|v.approved));
        let prepared:bool=tx.query_row("SELECT EXISTS(SELECT 1 FROM bot_skill_file_journal WHERE bot=?1 AND skill=?2)",params![e.bot,e.skill],|r|r.get(0)).map_err(err)?;
        if prepared{return Ok(None)}
        let rollback=Rollback{bot:e.bot,skill:e.skill,current:e.version,previous,reason:"retest".into(),evidence_digest:proof.digest.clone()};
        if let Some(old)=self.pending_skill_rollbacks(&tx,e.bot)?.into_iter().find(|item|item.skill==e.skill){
            if old==rollback {tx.commit().map_err(err)?;return Ok(Some(rollback))}
            if old.current!=rollback.current||old.previous!=rollback.previous||old.reason!="performance"{return Ok(None)}
            // The same prior target was already scheduled for genuine performance decline;
            // upgrade that pending record to the independently evaluated failure receipt.
            tx.execute("UPDATE bot_skill_rollback_pending SET reason='retest',evidence_digest=?1 WHERE bot=?2 AND skill=?3 AND current=?4 AND previous IS ?5 AND reason='performance'",
                params![proof.digest,e.bot,e.skill,e.version,previous]).map_err(err)?;
        }else{schedule(&tx,&rollback)?;}
        tx.commit().map_err(err)?;
        Ok(Some(rollback))
    }

    pub fn pending_skill_rollbacks(&self,db:&Connection,bot:i64)->Result<Vec<Rollback>,String> {
        let mut stmt=db.prepare("SELECT bot,skill,current,previous,reason,evidence_digest FROM bot_skill_rollback_pending WHERE bot=?1 ORDER BY skill").map_err(err)?;
        let rows=stmt.query_map([bot],|r|Ok(Rollback{bot:r.get(0)?,skill:r.get(1)?,current:r.get(2)?,previous:r.get(3)?,reason:r.get(4)?,evidence_digest:r.get(5)?})).map_err(err)?;
        rows.collect::<rusqlite::Result<Vec<_>>>().map_err(err)
    }

    pub fn cancel_skill_rollback(&self,db:&Connection,rollback:&Rollback)->Result<(),String> {
        db.execute("DELETE FROM bot_skill_rollback_pending WHERE bot=?1 AND skill=?2 AND current=?3 AND previous IS ?4 AND reason=?5 AND evidence_digest=?6",params![rollback.bot,rollback.skill,rollback.current,rollback.previous,rollback.reason,rollback.evidence_digest]).map_err(err)?;
        Ok(())
    }


    /// Binds a completed actual provider reply to the version selected before dispatch.
    /// Unknown task quality is retained as NULL and must never be counted as success.
    pub fn record_managed_use(&self,db:&mut Connection,ticket:&UseTicket,chat:i64,turn:usize,request:&str,result:&str,plain:bool,allow_auto:bool)->Result<Option<Rollback>,String> {
        let tx=db.transaction_with_behavior(TransactionBehavior::Immediate).map_err(err)?;
        let held=owned(&tx,ticket.bot,ticket.skill)?;
        let version=held.version(ticket.version).filter(|v|v.approved).ok_or("The skill version no longer exists.")?;
        let digest:String=tx.query_row("SELECT digest FROM bot_skill_file_versions WHERE skill=?1 AND version=?2",params![ticket.skill,ticket.version],|r|r.get(0)).map_err(err)?;
        if digest!=ticket.raw_digest || ticket.model_digest.len()!=64 || !ticket.model_digest.bytes().all(|b|b.is_ascii_hexdigit()) {return Err("The skill use could not be verified.".into())}
        let verified=(plain&&ticket.exact_file&&ticket.score_eligible&&ticket.performance_trial).then(||super::skill_review::format_success(&version.body,result)).flatten();
        let inserted=tx.execute(
            "INSERT INTO bot_skill_uses(bot,skill,version,raw_digest,model_digest,chat,turn,request_digest,result_digest,trial,verified,at)
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,unixepoch()) ON CONFLICT(bot,chat,turn,skill) DO NOTHING",
            params![ticket.bot,ticket.skill,ticket.version,ticket.raw_digest,ticket.model_digest,chat,i64::try_from(turn).map_err(err)?,skill_files::digest(request),skill_files::digest(result),ticket.performance_trial,verified]
        ).map_err(err)?;
        if inserted!=1 {tx.commit().map_err(err)?;return Ok(None)}
        let reviewed:bool=tx.query_row("SELECT EXISTS(SELECT 1 FROM bot_skill_review_activations WHERE bot=?1 AND skill=?2 AND version=?3)",params![ticket.bot,ticket.skill,ticket.version],|r|r.get(0)).map_err(err)?;
        let mut decision=None;
        if ticket.performance_trial && allow_auto && reviewed && held.active==Some(ticket.version) && !held.paused {
            if let Some(base)=version.base.filter(|base|held.version(*base).is_some_and(|v|v.approved)) {
                if let Some(evidence_digest)=performance_seal(&tx,ticket.bot,ticket.skill,ticket.version,base)?{
                    decision=Some(Rollback{bot:ticket.bot,skill:ticket.skill,current:ticket.version,previous:Some(base),reason:"performance".into(),evidence_digest});
                }
            }
        }
        if let Some(rollback)=&decision { schedule(&tx,rollback)?; }
        tx.commit().map_err(err)?;
        Ok(decision)
    }

}

#[cfg(test)]
mod tests{
    use super::*;
    use crate::bots::{Origin,Procedure};
    fn body(n:usize)->Procedure{Procedure{name:"Formatting QA".into(),purpose:"Synthetic summary".into(),triggers:vec!["summary".into()],steps:vec![format!("Always use exactly {n} bullets")],..Default::default()}}
    #[test]
    fn unknown_trials_and_duplicate_events_never_become_success_or_disappear_from_window(){
        let root=tempfile::tempdir().unwrap();
        let mut db=vestra_core::open_database(":memory:".as_ref()).unwrap();
        let mut fleet=Fleet::load(&db).unwrap();
        vestra_core::write_setting(&db,"bot.learns","auto").unwrap();
        let origin=Origin{manual:true,..Default::default()};
        let(id,_)=fleet.publish_manual_skill(&mut db,root.path(),0,None,None,&body(3),&origin,None).unwrap();
        let first=fleet.approved_skill_markdown(&db,0,id).unwrap().unwrap();
        let route=skill_files::digest("synthetic route A");
        let old=UseTicket{bot:0,skill:id,version:1,raw_digest:first.1.clone(),model_digest:route.clone(),name:"Formatting QA".into(),exact_file:true,score_eligible:true,performance_trial:true};
        for n in 0..10 {
            let result=if n==9{"- One\n- Two"}else{"- One\n- Two\n- Three"};
            assert!(fleet.record_managed_use(&mut db,&old,1,n,"Synthetic summary",result,true,true).unwrap().is_none());
        }
        let(_,v2)=fleet.publish_manual_skill(&mut db,root.path(),0,None,Some(id),&body(4),&origin,None).unwrap();
        assert_eq!(v2,2);
        // This is a backend-only synthetic receipt fixture. Actual App/provider proof and
        // activation are exercised by the separate model-entry integration regression.
        let current_body:String=db.query_row("SELECT body FROM bot_skill_versions WHERE skill=?1 AND version=2",[id],|r|r.get(0)).unwrap();
        db.execute("INSERT INTO bot_skill_review_activations(candidate,bot,skill,version,body_digest,proof_digest,at) VALUES(777,0,?1,2,?2,?3,0)",params![id,skill_files::digest(&current_body),skill_files::digest("synthetic fixture proof")]).unwrap();
        let second=fleet.approved_skill_markdown(&db,0,id).unwrap().unwrap();
        let current=UseTicket{bot:0,skill:id,version:2,raw_digest:second.1,model_digest:route,name:"Formatting QA".into(),exact_file:true,score_eligible:true,performance_trial:true};
        assert!(fleet.record_managed_use(&mut db,&current,1,10,"Synthetic summary","Unknown result",false,true).unwrap().is_none());
        assert!(fleet.record_managed_use(&mut db,&current,1,10,"Synthetic summary","- One\n- Two\n- Three\n- Four",true,true).unwrap().is_none());
        let stored:(Option<bool>,String)=db.query_row("SELECT verified,result_digest FROM bot_skill_uses WHERE bot=0 AND chat=1 AND turn=10 AND skill=?",[id],|r|Ok((r.get(0)?,r.get(1)?))).unwrap();
        assert_eq!(stored,(None,skill_files::digest("Unknown result")));
        for n in 11..20{
            assert!(fleet.record_managed_use(&mut db,&current,1,n,"Synthetic summary","- Wrong",true,true).unwrap().is_none());
        }
        let mut correction=current.clone();correction.performance_trial=false;
        assert!(fleet.record_managed_use(&mut db,&correction,1,20,"always use exactly 5 bullets","- One",true,true).unwrap().is_none());
        let perf=fleet.skill_performance(&db,0,id,2).unwrap();
        assert_eq!((perf.observations,perf.verified,perf.comparable_success),(10,9,None));
        assert!(fleet.pending_skill_rollbacks(&db,0).unwrap().is_empty());
        let rollback=fleet.record_managed_use(&mut db,&current,1,21,"Synthetic summary","- Wrong",true,true).unwrap().unwrap();
        assert_eq!(rollback.previous,Some(1));
        assert!(fleet.apply_managed_rollback(&mut db,root.path(),&rollback).unwrap());
        assert_eq!(fleet.approved_skill_markdown(&db,0,id).unwrap().unwrap(),first);
        assert!(fleet.pending_skill_rollbacks(&db,0).unwrap().is_empty());
        // Another real comparable failure schedules a new receipt. A manual switch away
        // and back supersedes it; that old receipt may not replay the safety action.
        fleet.switch_managed_skill(&mut db,root.path(),0,id,Some(2)).unwrap();
        let stale=fleet.record_managed_use(&mut db,&current,1,22,"Synthetic summary","- Wrong again",true,true).unwrap().unwrap();
        fleet.switch_managed_skill(&mut db,root.path(),0,id,Some(1)).unwrap();
        fleet.switch_managed_skill(&mut db,root.path(),0,id,Some(2)).unwrap();
        assert!(fleet.pending_skill_rollbacks(&db,0).unwrap().is_empty());
        assert!(!fleet.apply_managed_rollback(&mut db,root.path(),&stale).unwrap());
        assert_eq!(fleet.skills(&db,0).unwrap()[0].active,Some(2));
    }
    #[test]
    fn forged_or_unverified_performance_pending_rows_do_not_switch_an_approved_skill(){
        let root=tempfile::tempdir().unwrap();
        let mut db=vestra_core::open_database(":memory:".as_ref()).unwrap();
        let mut fleet=Fleet::load(&db).unwrap();
        vestra_core::write_setting(&db,"bot.learns","auto").unwrap();
        let origin=Origin{manual:true,..Default::default()};
        let(id,_)=fleet.publish_manual_skill(&mut db,root.path(),0,None,None,&body(3),&origin,None).unwrap();
        fleet.publish_manual_skill(&mut db,root.path(),0,None,Some(id),&body(4),&origin,None).unwrap();
        let approved=fleet.approved_skill_markdown(&db,0,id).unwrap().unwrap();
        for reason in ["unknown","performance"]{
            let pending=Rollback{bot:0,skill:id,current:2,previous:Some(1),reason:reason.into(),evidence_digest:skill_files::digest("unverified synthetic row")};
            schedule(&db,&pending).unwrap();
            assert_ne!(fleet.apply_managed_rollback(&mut db,root.path(),&pending),Ok(true),"a pending SQL row alone cannot authorize rollback: {reason}");
            assert_eq!(fleet.approved_skill_markdown(&db,0,id).unwrap().unwrap(),approved);
            assert_eq!(fleet.skills(&db,0).unwrap()[0].active,Some(2));
            fleet.cancel_skill_rollback(&db,&pending).unwrap();
        }
    }

}
