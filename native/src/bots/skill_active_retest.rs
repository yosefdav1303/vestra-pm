//! Explicit independent retest of a reviewed managed active version. No active skill writes.
use super::{Fleet, err, skill_review as review};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};

const BLOCKED:&str="Active skill retest evidence or reviewer is unavailable or has changed.";
const IN_FLIGHT:&str="An active skill retest or unresolved failure already exists.";
fn blocked()->String{crate::i18n::t(BLOCKED).into()}
fn hex(s:&str)->bool{s.len()==64&&s.bytes().all(|b|b.is_ascii_hexdigit())}
pub(super) fn migrate(db:&Connection)->Result<(),String>{
    db.execute_batch("CREATE TABLE IF NOT EXISTS bot_skill_active_retests (
        id INTEGER PRIMARY KEY AUTOINCREMENT, bot INTEGER NOT NULL, skill INTEGER NOT NULL,
        version INTEGER NOT NULL, raw_digest TEXT NOT NULL, body_digest TEXT NOT NULL,
        activation_candidate INTEGER NOT NULL, activation_proof TEXT NOT NULL, source_digest TEXT NOT NULL,
        identity TEXT NOT NULL, epoch INTEGER NOT NULL, stamp TEXT NOT NULL, reviewer TEXT NOT NULL,
        property INTEGER NOT NULL CHECK(property BETWEEN 1 AND 8),
        state TEXT NOT NULL CHECK(state IN ('running','passed','failed','unknown')),
        started INTEGER NOT NULL, finished INTEGER, response_digest TEXT, tokens INTEGER,
        budget INTEGER NOT NULL UNIQUE, failure_digest TEXT UNIQUE,
        consumed INTEGER NOT NULL DEFAULT 0 CHECK(consumed IN (0,1)),
        invalidated INTEGER NOT NULL DEFAULT 0 CHECK(invalidated IN (0,1))
    );
    CREATE INDEX IF NOT EXISTS bot_skill_active_retest_owner ON bot_skill_active_retests(bot,skill,version,id);
    CREATE TRIGGER IF NOT EXISTS bot_skill_active_retest_switch AFTER UPDATE OF active,paused,project ON bot_skills
      WHEN OLD.active IS NOT NEW.active OR OLD.paused IS NOT NEW.paused OR OLD.project IS NOT NEW.project
      BEGIN UPDATE bot_skill_active_retests SET invalidated=1 WHERE bot=OLD.bot AND skill=OLD.id AND consumed=0; END;
    CREATE TRIGGER IF NOT EXISTS bot_skill_active_retest_body AFTER UPDATE OF body ON bot_skill_versions
      WHEN OLD.body IS NOT NEW.body
      BEGIN UPDATE bot_skill_active_retests SET invalidated=1 WHERE skill=OLD.skill AND version=OLD.version AND consumed=0; END;
    CREATE TRIGGER IF NOT EXISTS bot_skill_active_retest_raw AFTER UPDATE OF raw,digest ON bot_skill_file_versions
      WHEN OLD.raw IS NOT NEW.raw OR OLD.digest IS NOT NEW.digest
      BEGIN UPDATE bot_skill_active_retests SET invalidated=1 WHERE skill=OLD.skill AND version=OLD.version AND consumed=0; END;
    CREATE TRIGGER IF NOT EXISTS bot_skill_active_retest_config AFTER UPDATE OF epoch,enabled,model,stamp ON bot_skill_reviewer_config
      WHEN OLD.epoch IS NOT NEW.epoch OR OLD.enabled IS NOT NEW.enabled OR OLD.model IS NOT NEW.model OR OLD.stamp IS NOT NEW.stamp
      BEGIN UPDATE bot_skill_active_retests SET invalidated=1 WHERE bot=OLD.bot AND consumed=0; END;
    CREATE TRIGGER IF NOT EXISTS bot_skill_active_retest_config_deleted AFTER DELETE ON bot_skill_reviewer_config
      BEGIN UPDATE bot_skill_active_retests SET invalidated=1 WHERE bot=OLD.bot AND consumed=0; END;
    CREATE TRIGGER IF NOT EXISTS bot_skill_active_retest_head AFTER UPDATE OF current_digest ON bot_skill_file_heads
      WHEN OLD.current_digest IS NOT NEW.current_digest
      BEGIN UPDATE bot_skill_active_retests SET invalidated=1 WHERE bot=OLD.bot AND skill=OLD.skill AND consumed=0; END;
    CREATE TRIGGER IF NOT EXISTS bot_skill_active_retest_receipt_deleted AFTER DELETE ON bot_skill_review_activations
      BEGIN UPDATE bot_skill_active_retests SET invalidated=1 WHERE bot=OLD.bot AND skill=OLD.skill AND version=OLD.version AND consumed=0; END;
    CREATE TRIGGER IF NOT EXISTS bot_skill_active_retest_scope AFTER UPDATE OF project,archived ON bots
      WHEN OLD.project IS NOT NEW.project OR OLD.archived IS NOT NEW.archived
      BEGIN UPDATE bot_skill_active_retests SET invalidated=1 WHERE bot=OLD.id AND consumed=0; END;
    CREATE TRIGGER IF NOT EXISTS bot_skill_active_retest_changelog AFTER INSERT ON bot_skill_changelog
      BEGIN UPDATE bot_skill_active_retests SET invalidated=1 WHERE skill=NEW.skill AND consumed=0; END;
    CREATE TRIGGER IF NOT EXISTS bot_skill_active_retest_deleted AFTER DELETE ON bot_skills
      BEGIN UPDATE bot_skill_active_retests SET invalidated=1 WHERE bot=OLD.bot AND skill=OLD.id AND consumed=0; END;").map_err(err)
}
#[derive(Clone, Debug, PartialEq)]
pub struct ActiveEvidence{
    pub bot:i64, pub skill:i64, pub version:i64, pub raw_digest:String, pub body_digest:String,
    pub activation_candidate:i64, pub activation_proof:String, pub source_digest:String,
    pub identity:String, pub config:review::Config, pub count:usize,
}
/// An original reviewed activation receipt is necessary; it is not itself a new approval.
pub fn active_evidence(db:&Connection,bot:i64,skill:i64)->Result<ActiveEvidence,String>{
    let config=review::config(db,bot)?.filter(|c|c.enabled).ok_or_else(blocked)?;
    if !review::auto(db,bot){return Err(blocked())}
    let held=super::skills::owned(db,bot,skill)?;
    let scope=super::skills::live(db,bot)?;
    if scope.is_some() && scope!=held.project{return Err(blocked())}
    let version=held.in_force().filter(|v|v.approved).ok_or_else(blocked)?;
    let count=version.body.steps.first().and_then(|s|review::formatting(s)).ok_or_else(blocked)?;
    if !version.body.limits.is_empty()||!version.body.stops.is_empty()||version.body.steps.iter().any(|s|review::formatting(s)!=Some(count)){return Err(blocked())}
    let body_digest=review::digest(&serde_json::to_string(&version.body).map_err(err)?);
    let (raw,raw_digest)=Fleet::default().approved_skill_markdown(db,bot,skill)?.ok_or_else(blocked)?;
    let head:Option<String>=db.query_row("SELECT current_digest FROM bot_skill_file_heads WHERE bot=?1 AND skill=?2",params![bot,skill],|r|r.get(0)).optional().map_err(err)?;
    if review::digest(&raw)!=raw_digest||head.as_deref()!=Some(raw_digest.as_str())||super::skill_files::render_managed(&version.body,version.number)?!=raw{return Err(blocked())}
    let reviewer=serde_json::to_string(&config.model).map_err(err)?;
    let (activation_candidate,activation_proof,activated_at,source_digest,source_result,old_retest,old_finished)=db.query_row(
        "SELECT a.candidate,a.proof_digest,a.at,r.evidence,c.result_digest,r.retest,r.finished
         FROM bot_skill_review_activations a
         JOIN bot_skill_review_candidates c ON c.id=a.candidate AND c.bot=a.bot AND c.body_digest=a.body_digest AND c.state='stale'
         JOIN bot_skill_review_results r ON r.candidate=a.candidate AND r.bot=a.bot AND r.body_digest=a.body_digest AND r.state='verified'
         JOIN bot_skill_review_budget b ON b.id=r.claim AND b.bot=r.bot AND b.epoch=r.epoch AND b.stamp=r.stamp AND b.reviewer=r.reviewer AND b.tokens=r.tokens AND b.uncertain=0 AND b.reserved=1024
         WHERE a.bot=?1 AND a.skill=?2 AND a.version=?3 AND a.body_digest=?4 AND r.stamp=?5 AND r.reviewer=?6 AND r.property=?7 AND r.finished>=r.at AND a.at>=r.finished AND r.tokens BETWEEN 1 AND 1024",
        params![bot,skill,version.number,body_digest,config.stamp,reviewer,count as i64],
        |r|Ok((r.get::<_,i64>(0)?,r.get::<_,String>(1)?,r.get::<_,i64>(2)?,r.get::<_,String>(3)?,r.get::<_,String>(4)?,r.get::<_,String>(5)?,r.get::<_,i64>(6)?))
    ).optional().map_err(err)?.ok_or_else(blocked)?;
    if ![&activation_proof,&source_digest,&source_result,&old_retest,&raw_digest,&body_digest].iter().all(|s|hex(s))||old_finished<=0||activated_at<old_finished{return Err(blocked())}
    let head_event:i64=db.query_row("SELECT coalesce(max(id),0) FROM bot_skill_changelog WHERE skill=?",[skill],|r|r.get(0)).map_err(err)?;
    if head_event<=0{return Err(blocked())}
    let identity=review::digest(&serde_json::to_string(&(
        (bot,skill,held.project,scope,version.number,&raw_digest,&body_digest,head_event),
        (activation_candidate,&activation_proof,activated_at,&source_digest,&source_result,&old_retest,old_finished),
        (config.epoch,&config.stamp,&config.model,config.after_id,count)
    )).map_err(err)?);
    Ok(ActiveEvidence{bot,skill,version:version.number,raw_digest,body_digest,activation_candidate,activation_proof,source_digest,identity,config,count})
}
#[derive(Clone,Debug)]
pub struct Claim{pub id:i64,pub budget:i64,pub started:i64,pub evidence:ActiveEvidence}
pub fn can_attempt(db:&Connection,e:&ActiveEvidence)->Result<bool,String>{
    db.query_row("SELECT NOT EXISTS(SELECT 1 FROM bot_skill_active_retests WHERE bot=?1 AND skill=?2 AND version=?3 AND identity=?4 AND invalidated=0 AND consumed=0 AND state IN ('running','failed'))",params![e.bot,e.skill,e.version,e.identity],|r|r.get(0)).map_err(err)
}
pub fn claim(db:&mut Connection,expected:&ActiveEvidence,stamp:&str)->Result<Claim,String>{
    let tx=db.transaction_with_behavior(TransactionBehavior::Immediate).map_err(err)?;
    let e=active_evidence(&tx,expected.bot,expected.skill)?;
    if &e!=expected||e.config.stamp!=stamp{return Err(blocked())}
    if !can_attempt(&tx,&e)?{return Err(crate::i18n::t(IN_FLIGHT).into())}
    let started=chrono::Utc::now().timestamp();
    let budget=review::reserve_budget(&tx,e.bot,&e.config,started)?;
    tx.execute("INSERT INTO bot_skill_active_retests(bot,skill,version,raw_digest,body_digest,activation_candidate,activation_proof,source_digest,identity,epoch,stamp,reviewer,property,state,started,budget)
      VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,'running',?14,?15)",
      params![e.bot,e.skill,e.version,e.raw_digest,e.body_digest,e.activation_candidate,e.activation_proof,e.source_digest,e.identity,e.config.epoch,e.config.stamp,serde_json::to_string(&e.config.model).map_err(err)?,e.count as i64,started,budget]).map_err(err)?;
    let id=tx.last_insert_rowid();tx.commit().map_err(err)?;
    Ok(Claim{id,budget,started,evidence:e})
}
#[derive(Clone,Debug,PartialEq)]
pub enum ResultState{Passed,Failed(String),Unknown}
fn failure_digest(id:i64,e:&ActiveEvidence,started:i64,finished:i64,tokens:u64,response:&str)->Result<String,String>{
    Ok(review::digest(&serde_json::to_string(&(id,&e.identity,started,finished,tokens,response,"failed")).map_err(err)?))
}
/// Empty, malformed transport, unknown usage or changed file/authorization are not failures.
pub fn finish(db:&mut Connection,claim:&Claim,current_stamp:Option<&str>,answer:Option<&str>,tokens:Option<u64>)->Result<ResultState,String>{
    let tx=db.transaction_with_behavior(TransactionBehavior::Immediate).map_err(err)?;
    let e=&claim.evidence;
    let valid:Option<bool>=tx.query_row("SELECT invalidated=0 AND consumed=0 FROM bot_skill_active_retests WHERE id=?1 AND bot=?2 AND skill=?3 AND version=?4 AND identity=?5 AND budget=?6 AND started=?7 AND state='running'",
        params![claim.id,e.bot,e.skill,e.version,e.identity,claim.budget,claim.started],|r|r.get(0)).optional().map_err(err)?;
    let Some(valid)=valid else{return Err(blocked())};
    let known=tokens.filter(|n|*n>0&&*n<=review::RESERVED_TOKENS as u64);
    let current=valid&&current_stamp==Some(e.config.stamp.as_str())&&active_evidence(&tx,e.bot,e.skill).ok().as_ref()==Some(e);
    let finished=chrono::Utc::now().timestamp().max(claim.started);
    let response=answer.filter(|s|!s.trim().is_empty()&&s.len()<=1024).map(review::digest);
    let out=match (current,known,answer.filter(|s|!s.trim().is_empty()&&s.len()<=1024),response.as_deref()){
        (true,Some(n),Some(text),Some(hash))=>if review::retest_pass(text,e.count){ResultState::Passed}else{ResultState::Failed(failure_digest(claim.id,e,claim.started,finished,n,hash)?)},
        _=>ResultState::Unknown,
    };
    let (state,failure)=match &out{ResultState::Passed=>("passed",None),ResultState::Failed(d)=>("failed",Some(d)),ResultState::Unknown=>("unknown",None)};
    let changed=tx.execute("UPDATE bot_skill_active_retests SET state=?1,finished=?2,response_digest=?3,tokens=?4,failure_digest=?5 WHERE id=?6 AND state='running'",
        params![state,finished,response,known,failure,claim.id]).map_err(err)?;
    if changed!=1{return Err(blocked())}
    let budget=tx.execute("UPDATE bot_skill_review_budget SET uncertain=?1,tokens=?2 WHERE id=?3 AND bot=?4 AND epoch=?5 AND stamp=?6 AND reviewer=?7 AND uncertain=1",
        params![known.is_none(),known,claim.budget,e.bot,e.config.epoch,e.config.stamp,serde_json::to_string(&e.config.model).map_err(err)?]).map_err(err)?;
    if budget!=1{return Err(blocked())}
    tx.commit().map_err(err)?;Ok(out)
}
#[derive(Clone,Debug,PartialEq)]
pub struct ActiveFailureProof{pub id:i64,pub evidence:ActiveEvidence,pub digest:String,pub response_digest:String,pub started:i64,pub finished:i64,pub tokens:u64}
/// The journal must also independently check actual canonical file and route before rollback.
pub fn verified_active_failure(db:&Connection,bot:i64,skill:i64,version:i64,digest:&str)->Result<ActiveFailureProof,String>{
    let e=active_evidence(db,bot,skill)?;
    if e.version!=version||!hex(digest){return Err(blocked())}
    let (id,started,finished,tokens,response)=db.query_row(
        "SELECT r.id,r.started,r.finished,r.tokens,r.response_digest FROM bot_skill_active_retests r
         JOIN bot_skill_review_budget b ON b.id=r.budget AND b.bot=r.bot AND b.epoch=r.epoch AND b.stamp=r.stamp AND b.reviewer=r.reviewer AND b.tokens=r.tokens AND b.uncertain=0 AND b.reserved=1024 AND b.day=r.started/86400
         WHERE r.bot=?1 AND r.skill=?2 AND r.version=?3 AND r.failure_digest=?4 AND r.identity=?5 AND r.raw_digest=?6 AND r.body_digest=?7 AND r.activation_candidate=?8 AND r.activation_proof=?9
         AND r.source_digest=?10 AND r.epoch=?11 AND r.stamp=?12 AND r.reviewer=?13 AND r.property=?14 AND r.state='failed' AND r.consumed=0 AND r.invalidated=0 AND r.finished>=r.started AND r.tokens BETWEEN 1 AND 1024",
        params![bot,skill,version,digest,e.identity,e.raw_digest,e.body_digest,e.activation_candidate,e.activation_proof,e.source_digest,e.config.epoch,e.config.stamp,serde_json::to_string(&e.config.model).map_err(err)?,e.count as i64],
        |r|Ok((r.get::<_,i64>(0)?,r.get::<_,i64>(1)?,r.get::<_,i64>(2)?,r.get::<_,u64>(3)?,r.get::<_,String>(4)?))
    ).optional().map_err(err)?.ok_or_else(blocked)?;
    if !hex(&response)||failure_digest(id,&e,started,finished,tokens,&response)?!=digest{return Err(blocked())}
    Ok(ActiveFailureProof{id,evidence:e,digest:digest.into(),response_digest:response,started,finished,tokens})
}
/// Only inside the rollback transaction, after verification and BEFORE changing active.
pub fn consume_active_failure(db:&rusqlite::Transaction<'_>,bot:i64,skill:i64,version:i64,digest:&str)->Result<(),String>{
    let proof=verified_active_failure(db,bot,skill,version,digest)?;
    let changed=db.execute("UPDATE bot_skill_active_retests SET consumed=1 WHERE id=? AND consumed=0 AND invalidated=0",[proof.id]).map_err(err)?;
    if changed!=1{return Err(blocked())}Ok(())
}
pub fn pending_active_failures(db:&Connection)->Result<Vec<(i64,i64,i64,String)>,String>{
    let mut stmt=db.prepare("SELECT bot,skill,version,failure_digest FROM bot_skill_active_retests WHERE state='failed' AND consumed=0 AND invalidated=0 AND failure_digest IS NOT NULL ORDER BY id LIMIT 200").map_err(err)?;
    stmt.query_map([],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?))).map_err(err)?.collect::<Result<Vec<_>,_>>().map_err(err)
}
pub fn latest(db:&Connection,bot:i64,skill:i64,version:i64)->Result<Option<(i64,String,bool,bool)>,String>{
    db.query_row("SELECT id,state,consumed,invalidated FROM bot_skill_active_retests WHERE bot=?1 AND skill=?2 AND version=?3 ORDER BY id DESC LIMIT 1",params![bot,skill,version],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?))).optional().map_err(err)
}
pub fn has_receipt(db:&Connection,bot:i64,skill:i64)->Result<bool,String>{
    db.query_row("SELECT EXISTS(SELECT 1 FROM bot_skill_review_activations WHERE bot=?1 AND skill=?2)",params![bot,skill],|r|r.get(0)).map_err(err)
}
