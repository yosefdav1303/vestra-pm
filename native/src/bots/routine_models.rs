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
    vestra_core::write_setting(db, &key(job), &serde_json::to_string(policy).map_err(err)?)
}

pub(super) fn forget(db: &Connection, job: i64) -> Result<(), String> {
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
