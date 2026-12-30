//! Model choices and auditable token usage for one routine. No credentials live here.
use super::{ModelRef, err};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Policy {
    pub primary: Option<ModelRef>,
    pub fallback: Option<ModelRef>,
}

pub fn cloud(to: &ModelRef) -> bool {
    matches!(to.provider.as_str(), "chatgpt" | "claude" | "antigravity")
        && matches!(to.via.as_str(), "key" | "subscription")
        && to.base.is_none() && !to.model.trim().is_empty()
        && !["auto","default","default (recommended)"].contains(&to.model.trim().to_ascii_lowercase().as_str())
}

impl Policy {
    pub fn valid(&self) -> bool {
        self.primary.as_ref().is_none_or(cloud)
            && self.fallback.as_ref().is_none_or(|fallback| cloud(fallback) && self.primary.as_ref().is_some_and(|first| first != fallback))
    }
}

fn key(job: i64) -> String { format!("routine.model.{job}") }

pub fn read(db: &Connection, job: i64) -> Result<Policy, String> {
    let Some(raw) = vestra_core::read_setting(db, &key(job))? else { return Ok(Policy::default()); };
    let policy: Policy = serde_json::from_str(&raw).map_err(err)?;
    if !policy.valid() { return Err(crate::i18n::t("Choose a connected cloud model for this routine.").to_owned()); }
    Ok(policy)
}
pub fn save(db: &Connection, job: i64, policy: &Policy) -> Result<(), String> {
    if !policy.valid() { return Err(crate::i18n::t("Choose a connected cloud model for this routine.").to_owned()); }
    // A stale settings dialog must not recreate a deleted routine's private choice.
    vestra_core::immediate_write(db,|db|{
        if !db.query_row("SELECT EXISTS(SELECT 1 FROM bot_jobs WHERE id=?)",[job],|row|row.get::<_,bool>(0)).map_err(err)?{
            return Err(crate::i18n::t("Job not found").into());
        }
        vestra_core::write_setting(db, &key(job), &serde_json::to_string(policy).map_err(err)?)
    })
}


#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CheckPolicy {
    pub model: ModelRef,
    pub criterion: String,
    pub scope: String,
    /// Binds authorization to the chosen routine and event source; it is local metadata only.
    pub binding: String,
}

fn check_key(job:i64)->String{format!("routine.check.{job}")}
pub fn check_scope(db:&Connection,job:&super::Job)->Option<&'static str>{
    if job.hunt().is_some() || super::events::note_tag(db,job.id).is_some(){return None;}
    if super::events::watch_of(db,job.id).is_some(){return Some("files");}
    super::events::may_compare(db,job).then_some("tasks")
}
pub fn check_binding(db:&Connection,job:&super::Job,scope:&str)->Option<String>{
    if check_scope(db,job)!=Some(scope){return None;}
    // No query output, file contents, credentials or history are in this local binding.
    serde_json::to_string(&(job.bot,job.project,&job.output,super::events::watch_of(db,job.id))).ok()
}
pub fn check_policy(db:&Connection,job:i64)->Result<Option<CheckPolicy>,String>{
    let Some(raw)=vestra_core::read_setting(db,&check_key(job))? else{return Ok(None)};
    let cfg:CheckPolicy=serde_json::from_str(&raw).map_err(err)?;
    if !check_valid(&cfg){return Err(crate::i18n::t("The relevance checker needs review before the routine can run.").into());}
    Ok(Some(cfg))
}
fn check_valid(cfg:&CheckPolicy)->bool{
    cloud(&cfg.model) && tier(&cfg.model)=="Cloud · Economy" && matches!(cfg.scope.as_str(),"files"|"tasks")
        && !cfg.criterion.trim().is_empty() && cfg.criterion.chars().count()<=512 && !cfg.binding.is_empty()
}
pub fn save_check(db:&Connection,job:&super::Job,to:ModelRef,criterion:String)->Result<(),String>{
    vestra_core::immediate_write(db,|db|{
    if !db.query_row("SELECT EXISTS(SELECT 1 FROM bot_jobs WHERE id=?)",[job.id],|row|row.get::<_,bool>(0)).map_err(err)?{return Err(crate::i18n::t("Job not found").into());}
    let invalid=||crate::i18n::t("Choose a connected economy checker, separate execution model and a relevance condition.").to_owned();
    let scope=check_scope(db,job).ok_or_else(invalid)?;
    let execution=read(db,job.id)?;
    let primary=execution.primary.ok_or_else(invalid)?;
    if primary==to || execution.fallback.as_ref()==Some(&to){return Err(invalid());}
    let cfg=CheckPolicy{model:to,criterion:criterion.trim().to_owned(),scope:scope.into(),binding:check_binding(db,job,scope).ok_or_else(invalid)?};
    if !check_valid(&cfg){return Err(invalid());}
    vestra_core::write_setting(db,&check_key(job.id),&serde_json::to_string(&cfg).map_err(err)?)
    })
}
pub fn forget_check(db:&Connection,job:i64)->Result<(),String>{
    db.execute("DELETE FROM settings WHERE key=?",[check_key(job)]).map(|_|()).map_err(err)
}

/// Separate, explicitly selected checker. Revalidate its source and execution authorization
/// before both paid dispatches. An edit/disconnect cannot silently expand recipients or data.
#[derive(Clone)]
pub struct CheckGuard{
    root:std::path::PathBuf,
    generation:u64,
    job:i64,
    config:CheckPolicy,
    execution:Policy,
    log:i64,
    files:Vec<String>,
}
impl CheckGuard{
    pub fn new(root:std::path::PathBuf,generation:u64,job:i64,config:CheckPolicy,execution:Policy,log:i64,files:Vec<String>)->Self{Self{root,generation,job,config,execution,log,files}}
    fn open(&self)->Option<Connection>{
        if crate::store::location_generation()!=self.generation{return None;}
        Connection::open_with_flags(vestra_core::database_path(&self.root),rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).ok()
    }
    pub fn allows(&self)->bool{
        let Some(db)=self.open() else{return false;};
        if check_policy(&db,self.job).ok().flatten().as_ref()!=Some(&self.config) || read(&db,self.job).ok().as_ref()!=Some(&self.execution){return false;}
        let Ok(jobs)=super::Job::read(&db)else{return false;};
        let Some(job)=jobs.into_iter().find(|job|job.id==self.job && job.enabled)else{return false;};
        let Ok(bots)=super::Fleet::bots(&db)else{return false;};
        super::scheduled(&bots,&job) && check_binding(&db,&job,&self.config.scope).as_ref()==Some(&self.config.binding)
            && (self.config.scope!="files" || super::events::watch_of(&db,job.id).is_some_and(|watch|file_evidence_readable(&watch,&self.files)))
    }
    /// Current reservation is excluded only after this checker actually reports its usage.
    /// Unknown previous/checker usage or too little headroom for the execution estimate defers.
    pub fn execution_budget(&self,checker:Option<u64>)->bool{
        let Some(db)=self.open()else{return false;};
        let Some(watch)=super::events::trigger_of(&db,self.job)else{return true;};
        let Some(limit)=watch.budget else{return true;};
        let Some(checker)=checker else{return false;};
        let Ok((used,unknown))=db.query_row("SELECT coalesce(sum(tokens),0),coalesce(sum(tokens IS NULL),0) FROM bot_event_costs WHERE job=? AND execution<>? AND calls>0",[self.job,self.log],|row|Ok((row.get::<_,u64>(0)?,row.get::<_,u64>(1)?)))else{return false;};
        if unknown>0{return false;}
        let estimate=super::Job::read(&db).ok().and_then(|jobs|jobs.into_iter().find(|j|j.id==self.job)).and_then(|job|super::events::estimate_run(&job));
        estimate.is_some_and(|estimate|used.checked_add(checker).and_then(|n|n.checked_add(estimate)).is_some_and(|n|n<=limit))
    }
}

pub fn file_evidence_readable(watch:&super::events::Watch,files:&[String])->bool{
    if files.is_empty()||files.len()>64{return false;}
    let root=std::fs::canonicalize(&watch.folder).ok();
    root.is_some() && files.iter().all(|name|{
        let name=std::path::Path::new(name);
        if name.components().count()!=1||!matches!(name.components().next(),Some(std::path::Component::Normal(_))){return false;}
        let path=std::path::Path::new(&watch.folder).join(name);
        let canonical=std::fs::canonicalize(&path).ok();
        canonical.as_deref().and_then(std::path::Path::parent)==root.as_deref()
            && std::fs::symlink_metadata(&path).ok().is_some_and(|m|m.is_file()&&!m.file_type().is_symlink())
    })
}

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum Decision { Run, Skip, Unknown }
pub fn decision(raw:&str)->Decision{
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Wire { decision:String }
    let Ok(value)=serde_json::from_str::<Wire>(raw.trim())else{return Decision::Unknown;};
    match value.decision.as_str(){
        "run"=>Decision::Run,"skip"=>Decision::Skip,_=>Decision::Unknown,
    }
}
pub(super) fn forget(db: &Connection, job: i64) -> Result<(), String> {
    forget_check(db,job)?;
    db.execute("DELETE FROM settings WHERE key=?", [key(job)]).map_err(err)?;
    db.execute("DELETE FROM bot_routine_attempts WHERE job=?", [job]).map_err(err)?;
    Ok(())
}

/// Re-check explicit fallback consent and data scope before a second provider receives a prompt.
#[derive(Clone)]
pub struct Guard {
    root: std::path::PathBuf,
    job: super::Job,
    policy: Policy,
    off: Vec<super::Builtin>,
    watch: Option<super::events::Watch>,
    tag: Option<String>,
    generation:u64,
}
impl Guard {
    pub fn new(root:std::path::PathBuf,job:super::Job,policy:Policy,off:Vec<super::Builtin>,watch:Option<super::events::Watch>,tag:Option<String>,generation:u64)->Self{
        Self{root,job,policy,off,watch,tag,generation}
    }
    pub fn allows(&self)->bool{
        if crate::store::location_generation()!=self.generation{return false;}
        let Ok(db)=Connection::open_with_flags(vestra_core::database_path(&self.root),rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY) else{return false};
        if read(&db,self.job.id).ok().as_ref()!=Some(&self.policy) || self.policy.fallback.is_none(){return false;}
        let Ok(jobs)=super::Job::read(&db) else{return false};
        let Some(job)=jobs.into_iter().find(|job|job.id==self.job.id) else{return false};
        let Ok(bots)=super::Fleet::bots(&db) else{return false};
        job.output==self.job.output && job.project==self.job.project && job.bot==self.job.bot && job.enabled==self.job.enabled
            && super::scheduled(&bots,&job) && bots.iter().any(|bot|bot.id==job.bot && bot.off==self.off)
            && super::events::trigger_of(&db,job.id)==self.watch && super::events::note_tag(&db,job.id)==self.tag
            && !self.watch.as_ref().is_some_and(|watch|watch.budget.is_some())
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenUsage {
    pub input: Option<u64>,
    pub output: Option<u64>,
    pub total: Option<u64>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Attempt {
    pub to: ModelRef,
    pub usage: TokenUsage,
    /// Estimate in millionths of a US dollar; absent for subscriptions, unknown prices or usage.
    pub estimate_micros: Option<u64>,
    pub price_source: Option<String>,
    /// Machine-readable outcome, never provider credentials or prompt contents.
    pub outcome: String,
    pub called: bool,
}

impl Attempt {
    pub fn new(to: ModelRef, usage: TokenUsage, outcome: &str, called: bool) -> Self {
        let price = price(&to, usage.input);
        let estimate_micros = (|| {
            let (input_rate, output_rate, _) = price?;
            let (input,output)=(usage.input?,usage.output?);
            if usage.total.is_some_and(|total|input.checked_add(output)!=Some(total)){return None;}
            let amount = input as f64 * input_rate + output as f64 * output_rate;
            (amount.is_finite() && amount >= 0. && amount <= u64::MAX as f64).then_some(amount.ceil() as u64)
        })();
        Self { to, usage, estimate_micros, price_source: price.map(|(_,_,source)| format!("2026-12-30 · {source}")), outcome: outcome.to_owned(), called }
    }
}

/// Published standard uncached text rates, checked 2026-12-30. Not a bill or a live quote.
/// Unknown IDs, subscription plans, and any unknown required token quantity stay unknown.
fn price(to: &ModelRef, input: Option<u64>) -> Option<(f64,f64,&'static str)> {
    if to.via != "key" || !cloud(to) { return None; }
    let id = to.model.trim_start_matches("models/");
    let (mut a,mut b,source) = match (to.provider.as_str(), id) {
        ("chatgpt","gpt-6.3-astra") => (8.,40.,"https://developers.openai.com/api/docs/pricing"),
        ("chatgpt","gpt-6.2-sol") => (2.,10.,"https://developers.openai.com/api/docs/pricing"),
        ("chatgpt","gpt-6.1-terra") => (1.,5.,"https://developers.openai.com/api/docs/pricing"),
        ("chatgpt","gpt-6-luna") => (0.1,0.5,"https://developers.openai.com/api/docs/pricing"),
        ("claude","claude-fable-5-2") => (8.,40.,"https://platform.claude.com/docs/en/about-claude/pricing"),
        ("claude","claude-opus-5-6") => (4.,20.,"https://platform.claude.com/docs/en/about-claude/pricing"),
        ("claude","claude-sonnet-5-6") => (2.,10.,"https://platform.claude.com/docs/en/about-claude/pricing"),
        ("claude","claude-haiku-5-5") => (0.10,0.50,"https://platform.claude.com/docs/en/about-claude/pricing"),
        ("antigravity","gemini-4-carbon") => (4.,20.,"https://ai.google.dev/gemini-api/docs/pricing"),
        ("antigravity","gemini-4-neon") => (3.,15.,"https://ai.google.dev/gemini-api/docs/pricing"),
        ("antigravity","gemini-4-hydrogen") => (1.5,7.5,"https://ai.google.dev/gemini-api/docs/pricing"),
        ("antigravity","gemini-3.5-flash-lite") => (0.30,2.50,"https://ai.google.dev/gemini-api/docs/pricing"),
        _ => return None,
    };
    if to.provider == "chatgpt" && input? > 272_000 { a *= 2.; b *= 1.5; }
    if id == "claude-haiku-5-5" && input? > 100_000 { a *= 5.; b *= 5.; }
    Some((a,b,source))
}

pub fn tier(to: &ModelRef) -> &'static str {
    let model = to.model.to_lowercase();
    if ["nano","mini","lite","haiku","luna"].iter().any(|word| model.contains(word)) { "Cloud · Economy" }
    else if ["opus","fable","pro","astra","sol","carbon","neon"].iter().any(|word| model.contains(word)) { "Cloud · Strong" }
    else if ["sonnet","flash","terra","hydrogen"].iter().any(|word| model.contains(word)) { "Cloud · Balanced" }
    else { "Cloud · Class unknown" }
}

pub(super) fn migrate(db: &Connection) -> Result<(), String> {
    db.execute_batch("CREATE TABLE IF NOT EXISTS bot_routine_attempts (
        execution INTEGER PRIMARY KEY, job INTEGER NOT NULL, details TEXT NOT NULL
    )").map_err(err)
}

pub(super) fn record(db: &Connection, execution: i64, job: i64, attempts: &[Attempt]) -> Result<(), String> {
    if attempts.is_empty() { return Ok(()); }
    db.execute("INSERT OR REPLACE INTO bot_routine_attempts(execution,job,details) VALUES(?,?,?)",
        params![execution,job,serde_json::to_string(attempts).map_err(err)?]).map(|_| ()).map_err(err)
}

pub fn attempts(db: &Connection, execution: i64) -> Vec<Attempt> {
    db.query_row("SELECT details FROM bot_routine_attempts WHERE execution=?", [execution], |r| r.get::<_, String>(0))
        .optional().ok().flatten().and_then(|raw| serde_json::from_str(&raw).ok()).unwrap_or_default()
}

pub fn labels(attempt: &Attempt) -> String {
    let t = crate::i18n::t;
    let tokens = |n: Option<u64>| n.map(|n| n.to_string()).unwrap_or_else(|| t("unknown yet").into());
    let cost = attempt.estimate_micros.map(|micros| format!("~USD {:.6} ({}; {})", micros as f64/1_000_000., t("standard uncached list estimate, 2026-12-30"), attempt.price_source.as_deref().unwrap_or_default()))
        .unwrap_or_else(|| t("unknown yet").into());
    format!("{}: {} / {} / {} · {} · {}: {} · {}: {} · {}: {}",
        t("Requested model"),
        attempt.to.provider, attempt.to.via, attempt.to.model, t(&attempt.outcome), t("Input tokens"), tokens(attempt.usage.input),
        t("Output tokens"), tokens(attempt.usage.output), t("Estimated API cost"), cost)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn known_cost_uses_only_reported_tokens_and_estimate_source() {
        let to = ModelRef { provider:"chatgpt".into(), via:"key".into(), model:"gpt-6-luna".into(), base:None };
        let attempt = Attempt::new(to.clone(),TokenUsage{input:Some(1000),output:Some(500),total:Some(1500)},"Answered",true);
        assert_eq!(attempt.estimate_micros,Some(350));
        assert!(attempt.price_source.unwrap().contains("2026-12-30"));
        assert!(Attempt::new(to.clone(),TokenUsage::default(),"Answered",true).estimate_micros.is_none());
        let mut subscription=to; subscription.via="subscription".into();
        assert!(Attempt::new(subscription,TokenUsage{input:Some(1),output:Some(1),total:Some(2)},"Answered",true).estimate_micros.is_none());
    }
}
