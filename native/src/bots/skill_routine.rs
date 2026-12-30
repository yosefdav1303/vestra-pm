//! A routine can teach only an explicit, locally verifiable formatting property.
//! A successful provider transport or arbitrary report text is never proof of task success.
//! References and hashes stay local; the independent reviewer receives a synthetic example.
use super::{err,Job,ModelRef,Procedure,Fleet,Extra,learn,skill_files};
use rusqlite::{Connection,OptionalExtension,params};

#[derive(Clone,Debug)]
pub struct Source {
    task:String,
    rule:String,
    job_digest:String,
    author:ModelRef,
    route_digest:String,
}

impl Source {
    /// The response must be from the exact dispatch-pinned author, not a later fallback.
    pub fn matches_author(&self,author:&ModelRef)->bool{&self.author==author}
}

fn valid_text(job:&Job)->Option<(String,String)>{
    let ask=job.ask()?;
    // The UI sets `all` even for non-reading routines; it is inert when reads=false.
    // Actual dispatch also requires empty material/searches/tasks before a receipt is pinned.
    if job.draft||!job.enabled||job.task.is_some()||ask.reads||ask.hunt.is_some()||ask.terms().next().is_some(){return None}
    if job.request.trim()!=ask.what.trim(){return None}
    let parts:Vec<_>=ask.what.lines().map(str::trim).filter(|s|!s.is_empty()).collect();
    let [task,rule]=parts.as_slice() else{return None};
    if !["Summarize a fictional meeting","Ringkas rapat fiktif"].iter().any(|t|task.trim_end_matches('.').eq_ignore_ascii_case(t)){return None}
    if super::skill_review::formatting(rule).is_none()||!learn::lasting(rule){return None}
    Some((task.trim_end_matches('.').to_owned(),(*rule).to_owned()))
}

pub fn dispatch(job:&Job,author:&ModelRef,route_digest:Result<String,String>)->Option<Source>{
    let(task,rule)=valid_text(job)?;
    let route_digest=route_digest.ok()?;
    if route_digest.len()!=64||!route_digest.bytes().all(|b|b.is_ascii_hexdigit()){return None}
    Some(Source{task,rule,job_digest:skill_files::digest(&job.identity().ok()?),author:author.clone(),route_digest})
}

pub(super) fn migrate(db:&Connection)->Result<(),String>{
    db.execute_batch("CREATE TABLE IF NOT EXISTS bot_skill_routine_sources (
        candidate INTEGER PRIMARY KEY REFERENCES bot_skill_review_candidates(id) ON DELETE CASCADE,
        bot INTEGER NOT NULL REFERENCES bots(id) ON DELETE CASCADE,
        project INTEGER, job INTEGER NOT NULL, run INTEGER NOT NULL UNIQUE,
        task TEXT NOT NULL, rule TEXT NOT NULL, job_digest TEXT NOT NULL,
        result_digest TEXT NOT NULL, author TEXT NOT NULL, route_digest TEXT NOT NULL,
        at INTEGER NOT NULL, notice INTEGER NOT NULL DEFAULT 1 CHECK(notice IN(0,1))
    ); CREATE INDEX IF NOT EXISTS bot_skill_routine_notice ON bot_skill_routine_sources(bot,notice);").map_err(err)
}

fn on(db:&Connection,bot:i64)->Result<bool,String>{
    let key=if bot==0{"bot.learns".to_owned()}else{format!("bot.learns.bot.{bot}")};
    Ok(vestra_core::read_setting(db,&key)?.as_deref()!=Some("off"))
}

fn report(db:&Connection,bot:i64,job:i64,run:i64)->Result<Option<String>,String>{
    let row:Option<(String,String)>=db.query_row("SELECT body,extra FROM bot_runs WHERE id=?1 AND bot=?2 AND job=?3",params![run,bot,job],|r|Ok((r.get(0)?,r.get(1)?))).optional().map_err(err)?;
    Ok(row.and_then(|(body,extra)| (serde_json::from_str::<Extra>(&extra).ok()==Some(Extra::Answer)).then_some(body)))
}

fn body_for(task:&str,rule:&str)->Option<Procedure>{
    learn::plainly(&[learn::Said{request:task.to_owned(),words:rule.to_owned()}])
}

fn digest(body:&Procedure)->Result<String,String>{Ok(skill_files::digest(&serde_json::to_string(body).map_err(err)?))}

/// Called inside the exact completed routine's database transaction. Failure to offer a skill
/// never changes the report or invents a success; the caller uses a local savepoint.
pub(super) fn stage(db:&Connection,job:&Job,run:i64,result:&str,source:&Source,now:i64)->Result<Option<i64>,String>{
    if !on(db,job.bot)?||now<=0{return Ok(None)}
    let limit=super::skills::live(db,job.bot)?;
    if limit.is_some()&&limit!=job.project{return Ok(None)}
    let Some((task,rule))=valid_text(job) else{return Ok(None)};
    if task!=source.task||rule!=source.rule||skill_files::digest(&job.identity()?)!=source.job_digest{return Ok(None)}
    let Some(persisted)=report(db,job.bot,job.id,run)? else{return Ok(None)};
    if persisted!=result||super::skill_review::bullet_count(&persisted)!=super::skill_review::formatting(&rule){return Ok(None)}
    let Some(mut body)=body_for(&task,&rule) else{return Ok(None)};
    let mut target=None;
    let mut base_version=None;
    let mut base_digest=None;
    let matching:Vec<_>=Fleet::default().skills(db,job.bot)?.into_iter().filter(|s|s.project==job.project&&s.in_force().is_some_and(|v|v.body.name==body.name&&v.body.purpose==body.purpose&&v.body.triggers==body.triggers)).collect();
    if matching.len()>1{return Ok(None)}
    if let Some(skill)=matching.first(){
        let Some(base)=skill.in_force().filter(|v|v.approved) else{return Ok(None)};
        let Some(next)=super::skill_review::replacement_for_explicit_rule(&base.body,&rule) else{return Ok(None)};
        target=Some(skill.id);base_version=Some(base.number);base_digest=Some(digest(&base.body)?);body=next;
    }
    let raw=serde_json::to_string(&body).map_err(err)?;
    let body_digest=skill_files::digest(&raw);
    let fingerprint=skill_files::digest(&serde_json::to_string(&(job.bot,job.project,target,base_version,&base_digest,&body_digest)).map_err(err)?);
    let existing:bool=db.query_row("SELECT EXISTS(SELECT 1 FROM bot_skill_review_candidates WHERE bot=?1 AND fingerprint=?2)",params![job.bot,fingerprint],|r|r.get(0)).map_err(err)?;
    if existing{return Ok(None)}
    let count:i64=db.query_row("SELECT count(*) FROM bot_skill_review_candidates WHERE bot=?",[job.bot],|r|r.get(0)).map_err(err)?;
    if count>=200{return Ok(None)}
    // The exact new routine rule supersedes only earlier routine sources of the same topic.
    db.execute("UPDATE bot_skill_review_candidates SET state='stale' WHERE bot=?1 AND project IS ?2 AND state='pending' AND target IS ?3 AND id IN (SELECT candidate FROM bot_skill_routine_sources WHERE bot=?1 AND project IS ?2 AND task=?4)",params![job.bot,job.project,target,task]).map_err(err)?;
    let result_digest=skill_files::digest(&persisted);
    // These zero values are NOT a conversation reference: the separate source row explicitly
    // binds the real job/run. Chat evidence with these sentinels is never accepted.
    db.execute("INSERT INTO bot_skill_review_candidates(bot,project,target,base_version,base_digest,body,body_digest,fingerprint,source_chat,source_turn,result_digest,correction_ids,state,created)
        VALUES(?1,?2,?3,?4,?5,?6,?7,?8,0,0,?9,'[]','pending',?10)",
        params![job.bot,job.project,target,base_version,base_digest,raw,body_digest,fingerprint,result_digest,now]).map_err(err)?;
    let id=db.last_insert_rowid();
    db.execute("INSERT INTO bot_skill_routine_sources(candidate,bot,project,job,run,task,rule,job_digest,result_digest,author,route_digest,at)
        VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)",
        params![id,job.bot,job.project,job.id,run,task,rule,source.job_digest,result_digest,serde_json::to_string(&source.author).map_err(err)?,source.route_digest,now]).map_err(err)?;
    Ok(Some(id))
}

pub fn candidate_for_run(db:&Connection,bot:i64,run:i64)->Result<Option<i64>,String>{
    db.query_row("SELECT candidate FROM bot_skill_routine_sources WHERE bot=?1 AND run=?2",params![bot,run],|r|r.get(0)).optional().map_err(err)
}

pub fn is_source(db:&Connection,bot:i64,candidate:i64)->Result<bool,String>{
    db.query_row("SELECT EXISTS(SELECT 1 FROM bot_skill_routine_sources WHERE bot=?1 AND candidate=?2)",params![bot,candidate],|r|r.get(0)).map_err(err)
}

/// Recheck the actual saved job, real report/result property, exact local creator identity and
/// candidate's approved scope. Returns only a proof digest and whitelisted rule.
pub(super) fn verify(db:&Connection,bot:i64,id:i64,project:Option<i64>,result:&str,created:i64,reviewer:&ModelRef)->Result<(String,String,String),String>{
    let invalid=||"The routine source is no longer independently verifiable.".to_owned();
    let row=db.query_row("SELECT job,run,task,rule,job_digest,result_digest,author,route_digest,at FROM bot_skill_routine_sources WHERE candidate=?1 AND bot=?2 AND project IS ?3",
        params![id,bot,project],|r|Ok((r.get::<_,i64>(0)?,r.get::<_,i64>(1)?,r.get::<_,String>(2)?,r.get::<_,String>(3)?,r.get::<_,String>(4)?,r.get::<_,String>(5)?,r.get::<_,String>(6)?,r.get::<_,String>(7)?,r.get::<_,i64>(8)?))).optional().map_err(err)?.ok_or_else(invalid)?;
    let(job,run,task,rule,job_digest,result_digest,author_raw,route_digest,at)=row;
    let now:i64=db.query_row("SELECT unixepoch()",[],|r|r.get(0)).map_err(err)?;
    if at!=created||at<now-5_184_000||result_digest!=result||route_digest.len()!=64||!route_digest.bytes().all(|b|b.is_ascii_hexdigit()){return Err(invalid())}
    let current=Job::read(db)?.into_iter().find(|j|j.id==job&&j.bot==bot&&j.project==project).ok_or_else(invalid)?;
    if valid_text(&current)!=Some((task.clone(),rule.clone()))||skill_files::digest(&current.identity()?)!=job_digest{return Err(invalid())}
    let body=report(db,bot,job,run)?.ok_or_else(invalid)?;
    if skill_files::digest(&body)!=result_digest||super::skill_review::bullet_count(&body)!=super::skill_review::formatting(&rule){return Err(invalid())}
    let author:ModelRef=serde_json::from_str(&author_raw).map_err(err)?;
    if author.model.trim().is_empty()||author.model.eq_ignore_ascii_case(&reviewer.model)
        ||(!cfg!(test)&&(author.via!="key"||!["chatgpt","claude","antigravity"].contains(&author.provider.as_str())||author.provider==reviewer.provider)){return Err(invalid())}
    let proof=skill_files::digest(&serde_json::to_string(&(bot,project,job,run,&task,&rule,&job_digest,&result_digest,&author_raw,&route_digest,at)).map_err(err)?);
    Ok((task,rule,proof))
}

pub struct Notice {pub candidate:i64,pub bot:i64,pub name:String,pub at:i64,pub activated:Option<(i64,i64)>,pub active:bool}
pub fn waiting(db:&Connection)->Result<Vec<Notice>,String>{
    let mut stmt=db.prepare("SELECT s.candidate,s.bot,b.name,s.at,a.skill,a.version,CASE WHEN sk.active=a.version AND sk.paused=0 THEN 1 ELSE 0 END FROM bot_skill_routine_sources s JOIN bot_skill_review_candidates c ON c.id=s.candidate AND c.bot=s.bot JOIN bots b ON b.id=s.bot LEFT JOIN bot_skill_review_activations a ON a.candidate=c.id AND a.bot=c.bot LEFT JOIN bot_skills sk ON sk.id=a.skill AND sk.bot=a.bot LEFT JOIN bot_skill_versions av ON av.skill=a.skill AND av.version=a.version WHERE s.notice=1 AND (c.state='pending' OR (a.candidate IS NOT NULL AND av.approved=1)) AND b.archived=0 ORDER BY s.at DESC,s.candidate DESC").map_err(err)?;
    let rows=stmt.query_map([],|r|{
        let skill:Option<i64>=r.get(4)?;let version:Option<i64>=r.get(5)?;
        Ok(Notice{candidate:r.get(0)?,bot:r.get(1)?,name:r.get(2)?,at:r.get(3)?,activated:skill.zip(version),active:r.get(6)?})
    }).map_err(err)?.collect::<rusqlite::Result<Vec<_>>>().map_err(err)?;
    let mut out=Vec::new();
    for n in rows{if on(db,n.bot)?{out.push(n)}}
    Ok(out)
}
pub fn close_notice(db:&Connection,bot:i64,id:i64)->Result<(),String>{
    db.execute("UPDATE bot_skill_routine_sources SET notice=0 WHERE bot=?1 AND candidate=?2",params![bot,id]).map_err(err)?;
    Ok(())
}
