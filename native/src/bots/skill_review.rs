//! Local proof of a narrow formatting change. This module cannot activate a skill.
use super::{Fleet, ModelRef, Procedure, err, learn};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use sha2::{Digest, Sha256};

const DAY: i64 = 86_400;
pub const DAILY_CALLS: i64 = 3;
pub const RESERVED_TOKENS: i64 = 1024;
const INVALID: &str = "Skill review evidence is incomplete or has changed.";
const BLOCKED: &str = "Choose a distinct authorized reviewer before testing.";
const BUDGET: &str = "Skill reviewer daily budget is exhausted or unknown.";

fn invalid() -> String {
    crate::i18n::t(INVALID).to_owned()
}
fn blocked() -> String {
    crate::i18n::t(BLOCKED).to_owned()
}
pub fn digest(value: &str) -> String {
    format!("{:x}", Sha256::digest(value.as_bytes()))
}

pub(super) fn migrate(db: &Connection) -> Result<(), String> {
    db.execute_batch("CREATE TABLE IF NOT EXISTS bot_skill_review_turns (
        bot INTEGER NOT NULL REFERENCES bots(id) ON DELETE CASCADE, project INTEGER,
        chat INTEGER NOT NULL, turn INTEGER NOT NULL, digest TEXT NOT NULL,
        author TEXT NOT NULL, PRIMARY KEY(bot,chat,turn)
    );
    CREATE TABLE IF NOT EXISTS bot_skill_reviewer_config (
        bot INTEGER PRIMARY KEY REFERENCES bots(id) ON DELETE CASCADE,
        epoch INTEGER NOT NULL, enabled INTEGER NOT NULL, model TEXT NOT NULL,
        stamp TEXT NOT NULL, after_id INTEGER NOT NULL
    );
    CREATE TABLE IF NOT EXISTS bot_skill_review_results (
        candidate INTEGER PRIMARY KEY REFERENCES bot_skill_review_candidates(id) ON DELETE CASCADE,
        bot INTEGER NOT NULL, body_digest TEXT NOT NULL, evidence TEXT NOT NULL,
        epoch INTEGER NOT NULL, stamp TEXT NOT NULL, reviewer TEXT NOT NULL,
        property INTEGER NOT NULL CHECK(property BETWEEN 1 AND 8), state TEXT NOT NULL CHECK(state IN ('running','failed','verified')),
        retest TEXT, at INTEGER NOT NULL, finished INTEGER, tokens INTEGER,
        claim INTEGER NOT NULL
    );
    CREATE TABLE IF NOT EXISTS bot_skill_review_budget (
        id INTEGER PRIMARY KEY AUTOINCREMENT, day INTEGER NOT NULL, bot INTEGER NOT NULL,
        epoch INTEGER NOT NULL, stamp TEXT NOT NULL, reviewer TEXT NOT NULL, reserved INTEGER NOT NULL, tokens INTEGER,
        uncertain INTEGER NOT NULL DEFAULT 1
    );").map_err(err)
}

#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    pub epoch: i64,
    pub enabled: bool,
    pub model: ModelRef,
    pub stamp: String,
    pub after_id: i64,
}
pub fn config(db: &Connection, bot: i64) -> Result<Option<Config>, String> {
    let row = db
        .query_row(
            "SELECT epoch,enabled,model,stamp,after_id FROM bot_skill_reviewer_config WHERE bot=?",
            [bot],
            |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get::<_, String>(2)?,
                    r.get(3)?,
                    r.get(4)?,
                ))
            },
        )
        .optional()
        .map_err(err)?;
    row.map(|(epoch, enabled, model, stamp, after_id)| {
        Ok(Config {
            epoch,
            enabled,
            model: serde_json::from_str(&model).map_err(err)?,
            stamp,
            after_id,
        })
    })
    .transpose()
}
pub fn enable(db: &mut Connection, bot: i64, model: &ModelRef, stamp: &str) -> Result<(), String> {
    if stamp.len() != 64
        || !stamp.bytes().all(|b| b.is_ascii_hexdigit())
        || model.model.trim().is_empty()
        || !auto(db, bot)
    {
        return Err(blocked());
    }
    let tx = db
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(err)?;
    let max: i64 = tx
        .query_row(
            "SELECT coalesce(max(id),0) FROM bot_skill_review_candidates",
            [],
            |r| r.get(0),
        )
        .map_err(err)?;
    tx.execute("INSERT INTO bot_skill_reviewer_config(bot,epoch,enabled,model,stamp,after_id) VALUES(?1,1,1,?2,?3,?4)
        ON CONFLICT(bot) DO UPDATE SET epoch=epoch+1,enabled=1,model=excluded.model,stamp=excluded.stamp,after_id=excluded.after_id",
        params![bot,serde_json::to_string(model).map_err(err)?,stamp,max]).map_err(err)?;
    tx.commit().map_err(err)
}
pub fn disable(db: &Connection, bot: i64) -> Result<(), String> {
    db.execute(
        "UPDATE bot_skill_reviewer_config SET enabled=0,epoch=epoch+1 WHERE bot=?",
        [bot],
    )
    .map_err(err)?;
    Ok(())
}
pub(super) fn auto(db: &Connection, bot: i64) -> bool {
    let key = if bot == 0 {
        "bot.learns".to_owned()
    } else {
        format!("bot.learns.bot.{bot}")
    };
    vestra_core::read_setting(db, &key)
        .ok()
        .flatten()
        .as_deref()
        == Some("auto")
}
fn turns(db: &Connection, bot: i64, chat: i64) -> Result<Vec<(bool, String)>, String> {
    let key = if bot == 0 {
        "native.chats".to_owned()
    } else {
        format!("native.chats.bot.{bot}")
    };
    let raw = vestra_core::read_setting(db, &key)?.ok_or_else(invalid)?;
    let value: serde_json::Value = serde_json::from_str(&raw).map_err(err)?;
    let held = value["chats"]
        .as_array()
        .and_then(|chats| chats.iter().find(|c| c["id"].as_i64() == Some(chat)))
        .ok_or_else(invalid)?;
    serde_json::from_value(held["turns"].clone()).map_err(err)
}
pub fn record(
    db: &Connection,
    bot: i64,
    project: Option<i64>,
    chat: i64,
    turn: usize,
    answer: &str,
    author: &ModelRef,
) -> Result<(), String> {
    if author.model.trim().is_empty()
        || turns(db, bot, chat)?.get(turn) != Some(&(false, answer.to_owned()))
    {
        return Err(invalid());
    }
    // A changed answer can never reuse old provenance.
    db.execute("INSERT INTO bot_skill_review_turns(bot,project,chat,turn,digest,author) VALUES(?1,?2,?3,?4,?5,?6)
      ON CONFLICT(bot,chat,turn) DO UPDATE SET project=excluded.project,digest=excluded.digest,author=excluded.author",
      params![bot,project,chat,turn as i64,digest(answer),serde_json::to_string(author).map_err(err)?]).map_err(err)?;
    Ok(())
}

/// Whole-sentence whitelist, not a semantic claim about an arbitrary skill.
pub fn formatting(words: &str) -> Option<usize> {
    let lower = words.trim().trim_end_matches('.').to_ascii_lowercase();
    let tail = [
        "always use exactly ",
        "always write exactly ",
        "from now on use exactly ",
        "from now on write exactly ",
        "selalu gunakan tepat ",
        "mulai sekarang gunakan tepat ",
    ]
    .iter()
    .find_map(|prefix| lower.strip_prefix(*prefix))?;
    let count = tail
        .strip_suffix(" bullets")
        .or_else(|| tail.strip_suffix(" poin"))?;
    if count.len() != 1 || !count.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let n = count.parse::<usize>().ok()?;
    (1..=8).contains(&n).then_some(n)
}
pub fn replacement_for_explicit_rule(old: &Procedure, typed: &str) -> Option<Procedure> {
    let n = formatting(typed)?;
    let prior=old.steps.first().and_then(|step|formatting(step))?;
    if !old.limits.is_empty()
        || !old.stops.is_empty()
        || old.steps.iter().any(|step|formatting(step)!=Some(prior))
        || prior==n
    {
        return None;
    }
    let mut next = old.clone();
    next.steps = vec![format!("Always use exactly {n} bullets")];
    Some(next)
}

pub fn bullet_count(text: &str) -> Option<usize> {
    let mut n = 0;
    for line in text.trim().lines() {
        let tail = line
            .strip_prefix("- ")
            .or_else(|| line.strip_prefix("* "))?;
        if tail.trim().is_empty()
            || tail.starts_with(['-', '*', '#', ' '])
            || tail.contains(['`', '<', '>', '|'])
        {
            return None;
        }
        n += 1;
    }
    (n > 0).then_some(n)
}

/// Scores only this narrow deterministic formatting property; callers must establish actual
/// clean prompt use and result provenance before treating it as a success/failure.
pub fn format_success(body: &Procedure, answer: &str) -> Option<bool> {
    let count = body.steps.first().and_then(|s| formatting(s))?;
    if !body.limits.is_empty()
        || !body.stops.is_empty()
        || body.steps.iter().any(|s| formatting(s) != Some(count))
    {
        return None;
    }
    Some(bullet_count(answer) == Some(count))
}

const EXAMPLES: [&str; 8] = [
    "Blue notebook",
    "Green kite",
    "Red mug",
    "Yellow pencil",
    "Orange scarf",
    "Purple clock",
    "Silver spoon",
    "White candle",
];

pub fn fictional_prompt(count: usize) -> String {
    format!(
        "Fictional meeting items in order: {}. Return exactly {count} bullets: the first {count} item names only, one per line, in the same order.",
        EXAMPLES.join(", ")
    )
}

pub(super) fn retest_pass(answer: &str, count: usize) -> bool {
    bullet_count(answer) == Some(count)
        && (1..=EXAMPLES.len()).contains(&count)
        && answer.trim().lines().zip(EXAMPLES).all(|(line, item)| {
            line.strip_prefix("- ")
                .or_else(|| line.strip_prefix("* "))
                .is_some_and(|text| text.trim().eq_ignore_ascii_case(item))
        })
}
fn safe_request(s: &str) -> bool {
    let lower = s.to_ascii_lowercase();
    let words: Vec<_> = lower.split_ascii_whitespace().collect();
    if words.len() == 3
        && words[0] == "ringkas"
        && words[1] == "rapat"
        && [
            "vendor",
            "proyek",
            "tim",
            "desain",
            "mingguan",
            "status",
            "perencanaan",
        ]
        .contains(&words[2])
    {
        return true;
    }
    words.len() == 3
        && words[0] == "summarize"
        && [
            "vendor", "planning", "project", "team", "weekly", "design", "review", "status",
        ]
        .contains(&words[1])
        && words[2] == "meeting"
}
fn author(
    db: &Connection,
    bot: i64,
    project: Option<i64>,
    chat: i64,
    turn: usize,
    text: &str,
    reviewer: &ModelRef,
) -> Result<String, String> {
    let found:Option<String>=db.query_row("SELECT author FROM bot_skill_review_turns WHERE bot=?1 AND project IS ?2 AND chat=?3 AND turn=?4 AND digest=?5",
        params![bot,project,chat,turn as i64,digest(text)],|r|r.get(0)).optional().map_err(err)?;
    let raw = found.ok_or_else(invalid)?;
    let author: ModelRef = serde_json::from_str(&raw).map_err(err)?;
    if author.model.trim().is_empty()
        || author.model.eq_ignore_ascii_case(&reviewer.model)
        || (!cfg!(test)
            && (author.via != "key"
                || !["chatgpt", "claude", "antigravity"].contains(&author.provider.as_str())
                || author.provider == reviewer.provider))
    {
        return Err(blocked());
    }
    Ok(digest(&format!("{chat}:{turn}:{}:{raw}", digest(text))))
}

#[derive(Clone, Debug, PartialEq)]
pub struct Evidence {
    pub bot: i64,
    pub id: i64,
    pub body_digest: String,
    pub project: Option<i64>,
    pub target: Option<i64>,
    pub base_version: Option<i64>,
    pub base_digest: Option<String>,
    pub evidence: String,
    pub count: usize,
    pub config: Config,
}
/// One explicit lasting formatting instruction or two independently worded work requests.
pub fn new_source_threshold(said: &[learn::Said]) -> bool {
    let Some(first) = said.first() else {
        return false;
    };
    let Some(count) = formatting(&first.words) else {
        return false;
    };
    let same = said
        .iter()
        .all(|s| formatting(&s.words) == Some(count) && safe_request(&s.request));
    same && if said.len() == 1 {
        learn::lasting(&first.words)
    } else {
        said.iter()
            .any(|s| !s.request.eq_ignore_ascii_case(&first.request))
    }
}

fn evidence(db: &Connection, bot: i64, id: i64) -> Result<Evidence, String> {
    let config = config(db, bot)?.filter(|c| c.enabled).ok_or_else(blocked)?;
    if !auto(db, bot) {
        return Err(blocked());
    }
    let row=db.query_row("SELECT project,target,base_version,base_digest,body,body_digest,source_chat,source_turn,result_digest,correction_ids,fingerprint,created FROM bot_skill_review_candidates WHERE id=?1 AND bot=?2 AND state='pending'",params![id,bot],|r|Ok((
        r.get::<_,Option<i64>>(0)?,r.get::<_,Option<i64>>(1)?,r.get::<_,Option<i64>>(2)?,r.get::<_,Option<String>>(3)?,r.get::<_,String>(4)?,r.get::<_,String>(5)?,r.get::<_,i64>(6)?,r.get::<_,i64>(7)?,r.get::<_,String>(8)?,r.get::<_,String>(9)?,r.get::<_,String>(10)?,r.get::<_,i64>(11)?))).optional().map_err(err)?.ok_or_else(invalid)?;
    let (
        project,
        target,
        base_version,
        base_digest,
        raw,
        body_digest,
        chat,
        turn,
        result,
        ids,
        fingerprint,
        created,
    ) = row;
    let limit: Option<i64> = db
        .query_row(
            "SELECT project FROM bots WHERE id=? AND archived=0",
            [bot],
            |r| r.get(0),
        )
        .map_err(err)?;
    let expected = digest(
        &serde_json::to_string(&(
            bot,
            project,
            target,
            base_version,
            &base_digest,
            &body_digest,
        ))
        .map_err(err)?,
    );
    if limit.is_some() && limit != project
        || digest(&raw) != body_digest
        || fingerprint != expected
        || created <= 0
    {
        return Err(invalid());
    }
    let body: Procedure = serde_json::from_str(&raw).map_err(err)?;
    let count = body
        .steps
        .first()
        .and_then(|s| formatting(s))
        .ok_or_else(invalid)?;
    if body.steps.iter().any(|s| formatting(s) != Some(count))
        || !body.limits.is_empty()
        || !body.stops.is_empty()
    {
        return Err(invalid());
    }
    let ids: Vec<i64> = serde_json::from_str(&ids).map_err(err)?;
    let routine=super::skill_routine::is_source(db,bot,id)?;
    let mut proofs=Vec::new();
    let mut said=Vec::new();
    let mut routine_proof=None;
    if routine {
        if chat!=0||turn!=0||!ids.is_empty(){return Err(invalid())}
        let(task,rule,proof)=super::skill_routine::verify(db,bot,id,project,&result,created,&config.model)?;
        said.push(learn::Said{request:task,words:rule});
        routine_proof=Some(proof);
    }else{
        if ids.is_empty() || ids.len() > 200 || ids.windows(2).any(|w| w[0] >= w[1]) {
            return Err(invalid());
        }
    
        let mut bound = false;
        let mut histories = std::collections::HashMap::new();
        for correction in ids {
            let row=db.query_row("SELECT c.request,c.words,e.chat,e.turn,e.result_digest,c.at FROM bot_corrections c JOIN bot_skill_review_evidence e ON e.correction=c.id AND e.bot=c.bot AND e.project IS c.project WHERE c.id=?1 AND c.bot=?2 AND c.project IS ?3 AND c.lesson IS NULL AND c.at>unixepoch()-5184000",params![correction,bot,project],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?,r.get::<_,i64>(2)?,r.get::<_,i64>(3)?,r.get::<_,String>(4)?,r.get::<_,i64>(5)?))).optional().map_err(err)?.ok_or_else(invalid)?;
            let (request, words, source_chat, source_turn, source_digest, noted_at) = row;
            if !safe_request(&request) || formatting(&words) != Some(count) || source_turn < 3 {
                return Err(invalid());
            }
            if let std::collections::hash_map::Entry::Vacant(entry) = histories.entry(source_chat) {
                entry.insert(turns(db, bot, source_chat)?);
            }
            let saved = histories.get(&source_chat).ok_or_else(invalid)?;
            let i = source_turn as usize;
            let [(true, asked), (false, old), (true, typed), (false, fixed)] =
                saved.get(i - 3..=i).ok_or_else(invalid)?
            else {
                return Err(invalid());
            };
            if asked != &request
                || typed.trim() != words
                || digest(fixed) != source_digest
                || old.trim().is_empty()
                || bullet_count(old) == Some(count)
                || bullet_count(fixed) != Some(count)
            {
                return Err(invalid());
            }
            let old_proof = author(db, bot, project, source_chat, i - 2, old, &config.model)?;
            let fixed_proof = author(db, bot, project, source_chat, i, fixed, &config.model)?;
            proofs.push((
                correction,
                noted_at,
                old_proof,
                fixed_proof,
                digest(asked),
                digest(typed),
            ));
            said.push(learn::Said { request, words });
            bound |= source_chat == chat && source_turn == turn && source_digest == result;
        }
        if !bound {
            return Err(invalid());
        }
    
    }
    let skills = Fleet::default().skills(db, bot)?;
    if let Some(target) = target {
        let held = skills
            .iter()
            .find(|s| s.id == target && s.project == project)
            .ok_or_else(invalid)?;
        let base = held
            .in_force()
            .filter(|v| Some(v.number) == base_version && v.approved)
            .ok_or_else(invalid)?;
        let sensitive:bool=db.query_row("SELECT EXISTS(SELECT 1 FROM bot_skill_permission_versions WHERE skill=?1 AND version=?2)",params![held.id,base.number],|r|r.get(0)).map_err(err)?;
        if sensitive{return Err(invalid())}
        if Some(digest(&serde_json::to_string(&base.body).map_err(err)?)) != base_digest
            || replacement_for_explicit_rule(&base.body, &said.last().ok_or_else(invalid)?.words)
                .as_ref()
                != Some(&body)
        {
            return Err(invalid());
        }
    } else if (!routine && !new_source_threshold(&said))
        || learn::plainly(&said).as_ref() != Some(&body)
        || base_version.is_some()
        || base_digest.is_some()
    {
        return Err(invalid());
    }
    // No automatic decision when another active or paused skill might conflict in this scope.
    // The only exception is the durable inactive placeholder allocated specifically for this
    // new candidate's canonical publication journal, before the file can be written.
    let placeholder:Option<i64>=db.query_row("SELECT skill FROM bot_skill_file_journal WHERE bot=?1 AND review_candidate=?2 AND base IS NULL",params![bot,id],|r|r.get(0)).optional().map_err(err)?;
    if skills.iter().any(|s| {
        let own_placeholder=Some(s.id)==placeholder&&s.bot==bot&&s.project==project&&s.active.is_none()&&s.versions.is_empty()&&target.is_none();
        Some(s.id) != target && !own_placeholder && (s.project.is_none() || project.is_none() || s.project == project)
    }) {
        return Err(invalid());
    }
    // Preserve the exact existing chat proof fingerprint; routine sources are an explicit
    // separate domain with their actual job/run proof digest.
    let evidence=if let Some(proof)=routine_proof{
        digest(&serde_json::to_string(&("routine",bot,project,target,base_version,&base_digest,&result,&fingerprint,created,proof)).map_err(err)?)
    }else{
        digest(
        &serde_json::to_string(&(
            bot,
            project,
            target,
            base_version,
            &base_digest,
            chat,
            turn,
            result,
            fingerprint,
            created,
            proofs,
        ))
        .map_err(err)?,
    )
    };
    Ok(Evidence {
        bot,
        id,
        body_digest,
        project,
        target,
        base_version,
        base_digest,
        evidence,
        count,
        config,
    })
}

pub fn pending(db: &Connection, bot: i64) -> Result<Vec<(i64, String)>, String> {
    let mut stmt=db.prepare("SELECT c.id,coalesce(r.state,'pending') FROM bot_skill_review_candidates c LEFT JOIN bot_skill_review_results r ON r.candidate=c.id WHERE c.bot=? AND c.state='pending' ORDER BY c.id").map_err(err)?;
    stmt.query_map([bot], |r| Ok((r.get(0)?, r.get(1)?)))
        .map_err(err)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(err)
}
pub fn preview(db: &Connection, bot: i64, id: i64) -> Result<Evidence, String> {
    evidence(db, bot, id)
}
/// Shared workspace-wide daily reservation, inside the caller's immediate transaction.
pub(super) fn reserve_budget(tx:&Connection,bot:i64,config:&Config,now:i64)->Result<i64,String>{
    let (calls, unknown,reserved): (i64, i64,i64) = tx
        .query_row(
            "SELECT count(*),coalesce(sum(uncertain),0),coalesce(sum(reserved),0) FROM bot_skill_review_budget WHERE day=?",
            [now.div_euclid(DAY)],
            |r| Ok((r.get(0)?, r.get(1)?,r.get(2)?)),
        )
        .map_err(err)?;
    if calls >= DAILY_CALLS
        || unknown != 0
        || reserved.saturating_add(RESERVED_TOKENS) > DAILY_CALLS * RESERVED_TOKENS
    {
        return Err(crate::i18n::t(BUDGET).into());
    }
    // An unresolved attempt from crash or missing usage never replays.
    tx.execute("INSERT INTO bot_skill_review_budget(day,bot,epoch,stamp,reviewer,reserved) VALUES(?1,?2,?3,?4,?5,?6)",params![now.div_euclid(DAY),bot,config.epoch,config.stamp,serde_json::to_string(&config.model).map_err(err)?,RESERVED_TOKENS]).map_err(err)?;
    Ok(tx.last_insert_rowid())
}
pub fn claim(
    db: &mut Connection,
    bot: i64,
    id: i64,
    stamp: &str,
    automatic: bool,
) -> Result<Evidence, String> {
    let tx = db
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(err)?;
    let proof = evidence(&tx, bot, id)?;
    if proof.config.stamp != stamp || automatic && id <= proof.config.after_id {
        return Err(blocked());
    }
    let exists: bool = tx
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM bot_skill_review_results WHERE candidate=?)",
            [id],
            |r| r.get(0),
        )
        .map_err(err)?;
    if exists {
        return Err(crate::i18n::t(
            "This candidate already has a review attempt. It will not be retried.",
        )
        .into());
    }
    let now = chrono::Utc::now().timestamp();
    let claim=reserve_budget(&tx,bot,&proof.config,now)?;
    tx.execute("INSERT INTO bot_skill_review_results(candidate,bot,body_digest,evidence,epoch,stamp,reviewer,property,state,at,claim) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,'running',?9,?10)",
        params![id,bot,proof.body_digest,proof.evidence,proof.config.epoch,stamp,serde_json::to_string(&proof.config.model).map_err(err)?,proof.count as i64,now,claim]).map_err(err)?;
    tx.commit().map_err(err)?;
    Ok(proof)
}
pub fn finish(
    db: &mut Connection,
    proof: &Evidence,
    stamp: Option<&str>,
    answer: Option<&str>,
    tokens: Option<u64>,
) -> Result<bool, String> {
    let tx = db
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(err)?;
    let trustworthy = tokens.filter(|n| *n > 0 && *n <= RESERVED_TOKENS as u64);
    let current = evidence(&tx, proof.bot, proof.id).ok().is_some_and(|p| {
        p.evidence == proof.evidence
            && p.body_digest == proof.body_digest
            && p.config.epoch == proof.config.epoch
            && Some(p.config.stamp.as_str()) == stamp
    });
    let pass = current
        && trustworthy.is_some()
        && answer.is_some_and(|answer| retest_pass(answer, proof.count));
    let n=tx.execute("UPDATE bot_skill_review_results SET state=?1,retest=?2,tokens=?3,finished=unixepoch() WHERE candidate=?4 AND bot=?5 AND state='running' AND evidence=?6 AND epoch=?7",
        params![if pass{"verified"}else{"failed"},answer.map(digest),trustworthy,proof.id,proof.bot,proof.evidence,proof.config.epoch]).map_err(err)?;
    if n != 1 {
        return Err(invalid());
    }
    tx.execute("UPDATE bot_skill_review_budget SET uncertain=?1,tokens=?2 WHERE id=(SELECT claim FROM bot_skill_review_results WHERE candidate=?3)",
        params![trustworthy.is_none(),trustworthy,proof.id]).map_err(err)?;
    tx.commit().map_err(err)?;
    Ok(pass)
}

#[derive(Clone, Debug, PartialEq)]
pub struct Proof {
    pub evidence: Evidence,
    pub retest_digest: String,
    pub finished: i64,
    pub tokens: u64,
}
pub fn verified_candidate(
    db: &Connection,
    bot: i64,
    id: i64,
    body_digest: &str,
) -> Result<Proof, String> {
    let evidence = evidence(db, bot, id)?;
    if evidence.body_digest != body_digest {
        return Err(invalid());
    }
    let (retest_digest,finished,tokens)=db.query_row("SELECT r.retest,r.finished,r.tokens FROM bot_skill_review_results r JOIN bot_skill_review_budget b ON b.id=r.claim AND b.bot=r.bot AND b.epoch=r.epoch AND b.stamp=r.stamp AND b.reviewer=r.reviewer AND b.tokens=r.tokens AND b.uncertain=0 AND b.reserved=1024 AND b.day=r.at/86400 WHERE r.candidate=?1 AND r.bot=?2 AND r.body_digest=?3 AND r.evidence=?4 AND r.epoch=?5 AND r.stamp=?6 AND r.reviewer=?7 AND r.property=?8 AND r.state='verified' AND r.finished>=r.at",
        params![id,bot,body_digest,evidence.evidence,evidence.config.epoch,evidence.config.stamp,serde_json::to_string(&evidence.config.model).map_err(err)?,evidence.count as i64],|r|Ok((r.get::<_,String>(0)?,r.get::<_,i64>(1)?,r.get::<_,u64>(2)?))).optional().map_err(err)?.ok_or_else(invalid)?;
    if retest_digest.len() != 64 || finished <= 0 || tokens == 0 || tokens > RESERVED_TOKENS as u64
    {
        return Err(invalid());
    }
    Ok(Proof {
        evidence,
        retest_digest,
        finished,
        tokens,
    })
}

/// A stable seal for the publication journal. Recompute from current proof inside the
/// publication transaction; no persisted seal alone confers authority.
pub fn proof_fingerprint(proof: &Proof) -> Result<String, String> {
    let p = &proof.evidence;
    let c = &p.config;
    let exact = (
        (
            p.bot,
            p.id,
            p.project,
            p.target,
            p.base_version,
            &p.base_digest,
        ),
        (&p.body_digest, &p.evidence, p.count),
        (c.epoch, c.enabled, &c.model, &c.stamp, c.after_id),
        (&proof.retest_digest, proof.finished, proof.tokens),
    );
    Ok(digest(&serde_json::to_string(&exact).map_err(err)?))
}
