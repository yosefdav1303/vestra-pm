//! AI routines: an instruction in the user's own words, asked of the bot's model on a
//! schedule. This file decides when a run may start and what becomes of it; the page asks.

use super::history::{self, Begin, Came, Cost, End};
use super::jobs::{Output, Trigger, clock_text, day_names};
use super::hunt::{self, Find, Hunt, Source};
use super::news::{Extra, Fix};
use super::{Builtin, Fleet, Job, err, scheduled};
use crate::i18n::t;
use chrono::{DateTime, Datelike, Duration, Local, NaiveDate, NaiveDateTime};
use rusqlite::{Connection, OptionalExtension, Transaction, TransactionBehavior, params};
use serde::{Deserialize, Serialize};

/// Minutes between two runs of one routine.
pub const GAP: u32 = 30;
/// Runs a day for the whole workspace.
pub const MOST: i64 = 24;
const MINUTE: i64 = 60_000;
const RETRY: i64 = 15 * MINUTE;
/// A run renews its lease while it works, so a lapsed one means the app stopped.
const LEASE: i64 = 5 * MINUTE;
/// The first try and the one after a lost connection or a closed app.
const TRIES: i64 = 2;
/// A job research asks sites that were silent twice more, each time after a longer wait.
const HUNT_WAITS: [i64; 2] = [RETRY, 60 * MINUTE];
/// Planned looks in a row that could not reach everything, before the user hears of it.
const HUNT_PATIENCE: i64 = 3;

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Ask {
    pub what: String,
    /// Public words for the web, one search on each line. Nothing else ever leaves for it.
    #[serde(default)]
    pub web: Option<String>,
    #[serde(default)]
    pub reads: bool,
    /// Reads every project too. A routine of an earlier version was approved without them.
    #[serde(default)]
    pub all: bool,
    /// A research for jobs, which keeps a list and speaks only when it differs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hunt: Option<Hunt>,
}

impl Ask {
    pub fn terms(&self) -> impl Iterator<Item = &str> {
        let lines = self.web.as_deref().unwrap_or_default().lines();
        lines.map(str::trim).filter(|line| !line.is_empty())
    }
}

/// When a routine runs, as the form shows it.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum When {
    Days(u8, u32),
    Every(u32),
    Once(#[serde(with = "proposal_date")] NaiveDate, u32),
}

// The desktop chrono dependency intentionally omits serde. Persist only the date's ISO form.
mod proposal_date {
    use chrono::NaiveDate;
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(date: &NaiveDate, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&date.format("%Y-%m-%d").to_string())
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<NaiveDate, D::Error> {
        let text = String::deserialize(deserializer)?;
        NaiveDate::parse_from_str(&text, "%Y-%m-%d").map_err(serde::de::Error::custom)
    }
}

/// One run that may start now. Only the window that holds it may finish it.
pub struct Claim {
    pub job: Job,
    /// `None` when the user pressed Run now.
    period: Option<String>,
    lease: i64,
    tries: i64,
    /// Its row in the history.
    log: i64,
    /// What it took from the user's AI, set by the page before the run is settled.
    pub cost: Cost,
    /// Whether today's limit still has room for the user's AI. A research works without it.
    pub spare: bool,
    pub event: bool,
    pub event_text: Option<String>,
    /// Basenames that the local filter actually matched; never note events or file contents.
    pub event_files: Vec<String>,
    event_watch: Option<super::events::Watch>,
    event_note: Option<String>,
    seen: Option<super::events::Seen>,
    pub changes: Option<String>,
    pub attempts: Vec<super::routine_models::Attempt>,
}

impl Claim {
    /// Whether this is another try of a run that could not reach everything.
    pub fn execution_id(&self)->i64{self.log}
    pub fn has_task_snapshot(&self)->bool{self.seen.is_some()}
    pub fn is_file_event(&self)->bool{!self.event_files.is_empty()}
    pub fn again(&self) -> bool {
        self.tries > 1
    }
}

/// What a job research brought, ready to be written down.
#[derive(Debug, Default)]
pub struct Hunted {
    pub finds: Vec<Find>,
    /// The message, when something is worth one.
    pub body: Option<String>,
    /// The jobs in it, for its buttons.
    pub picks: Vec<super::news::Pick>,
    /// A few words for the history.
    pub words: String,
    pub left: Vec<String>,
    pub sources: Vec<Source>,
    /// Something did not answer and is worth another try soon.
    pub missing: bool,
    /// Nothing could be read at all.
    pub nothing: bool,
    /// What the user reads once when sites stay out of reach.
    pub trouble: String,
}

pub enum Ended {
    Answer { body: String, tasks: Vec<i64> },
    /// The configured cloud connection cannot answer; no unapproved model takes over.
    Deferred { words: String },
    /// A local baseline or an explicitly configured relevance check had nothing to report.
    CheckedQuiet { words: String },
    /// The model was never asked, so the run does not count.
    Shut { words: String, fix: Fix },
    Failed { words: String, connection: bool },
    Hunted(Box<Hunted>),
}

#[derive(Debug, PartialEq)]
pub enum Settled {
    /// The routine was stopped or deleted while it ran.
    Dropped,
    /// The connection failed and the run is tried once more.
    Later,
    Told(i64),
    /// Everything was looked at and there was nothing to say.
    Quiet,
}

/// What My work says about a routine between its reports.
#[derive(Clone)]
pub struct State {
    pub job: i64,
    lease: i64,
    next: i64,
    trouble: Option<String>,
}

pub(super) fn migrate(db: &Connection) -> Result<(), String> {
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS bot_asks (
            job INTEGER PRIMARY KEY REFERENCES bot_jobs(id) ON DELETE CASCADE,
            period TEXT, tries INTEGER NOT NULL DEFAULT 0, lease INTEGER NOT NULL DEFAULT 0,
            started INTEGER NOT NULL DEFAULT 0, next INTEGER NOT NULL DEFAULT 0, trouble TEXT
         );
         CREATE TABLE IF NOT EXISTS bot_ask_days (
            day TEXT PRIMARY KEY, runs INTEGER NOT NULL, told INTEGER NOT NULL DEFAULT 0
         );",
    )
    .map_err(err)
}

pub(super) fn read(db: &Connection) -> Result<Vec<State>, String> {
    db.prepare("SELECT job,lease,next,trouble FROM bot_asks")
        .map_err(err)?
        .query_map([], |r| {
            Ok(State {
                job: r.get(0)?,
                lease: r.get(1)?,
                next: r.get(2)?,
                trouble: r.get(3)?,
            })
        })
        .map_err(err)?
        .collect::<rusqlite::Result<_>>()
        .map_err(err)
}

/// A changed or resumed routine starts over. What it missed meanwhile stays missed.
pub(super) fn restart(db: &Connection, job: &Job, id: i64) -> Result<(), String> {
    if job.ask().is_none() {
        return Ok(());
    }
    super::events::clear_seen(db, id)?;
    super::events::clear_pending(db, id)?;
    super::events::clear_note_pending(db, id)?;
    db.execute(
        "UPDATE bot_asks SET period=NULL,tries=0,lease=0,next=0,trouble=NULL WHERE job=?",
        [id],
    )
    .map_err(err)?;
    if matches!(job.trigger, Trigger::Interval(_) | Trigger::Once(..)) {
        db.execute("UPDATE bot_jobs SET period=NULL WHERE id=?", [id])
            .map_err(err)?;
    }
    Ok(())
}

impl Job {
    pub fn ask(&self) -> Option<&Ask> {
        match &self.output {
            Output::Ask(ask) => Some(ask),
            _ => None,
        }
    }

    pub fn hunt(&self) -> Option<&Hunt> {
        self.ask()?.hunt.as_ref()
    }

    fn hunt_mut(&mut self) -> Option<&mut Hunt> {
        match &mut self.output {
            Output::Ask(ask) => ask.hunt.as_mut(),
            _ => None,
        }
    }

    /// Whether a job research sums up its first list too.
    pub fn greet(&mut self, greet: bool) {
        if let Some(hunt) = self.hunt_mut() {
            hunt.greet = greet;
        }
    }

    /// Remembers the conversation a job research was made in. Later changes elsewhere keep it.
    pub fn answers_in(&mut self, chat: Option<i64>) {
        if let Some(hunt) = self.hunt_mut() {
            hunt.chat = hunt.chat.or(chat);
        }
    }

    pub fn searches(&self) -> bool {
        self.ask().is_some_and(|ask| ask.web.is_some() || ask.hunt.is_some())
    }

    /// Builds a routine that waits for approval.
    pub fn asking(bot: i64, ask: Ask, when: When, now: DateTime<Local>) -> Result<Self, String> {
        let what = ask.what.trim();
        if what.is_empty() {
            return Err(t("Write what this routine should do.").into());
        }
        if what.chars().count() > 1000 {
            return Err(t("Use up to 1,000 characters for the instruction.").into());
        }
        let mut job = Self::new(bot, what);
        job.output = Output::Ask(Ask {
            what: what.to_owned(),
            ..ask
        });
        job.retime(when, now)?;
        Ok(job)
    }

    /// Gives an AI routine other work, words to search for or things to read.
    pub fn rewrite(&mut self, ask: Ask) {
        self.original.clone_from(&ask.what);
        self.output = Output::Ask(ask);
    }

    pub fn retime(&mut self, when: When, now: DateTime<Local>) -> Result<(), String> {
        self.trigger = match when {
            When::Days(0, _) => return Err(t("Choose at least one day.").into()),
            When::Days(days, minute) => Trigger::Regular(days, Some(minute)),
            When::Every(minutes) if minutes < GAP => {
                return Err(t("An AI routine needs at least 30 minutes between runs.").into());
            }
            When::Every(minutes) => Trigger::Interval(minutes),
            When::Once(day, minute) => {
                let at = day.and_hms_opt(minute / 60, minute % 60, 0);
                if at.is_none_or(|at| at <= self.local(now)) {
                    return Err(t("That time has already passed.").into());
                }
                Trigger::Once(day.to_string(), minute)
            }
        };
        self.plan_start(now, false);
        Ok(())
    }

    /// Takes over the time zone the user named. Without one the device's own zone counts, also
    /// when the user travels.
    pub fn keep_zone(&mut self, words: &str, when: When, now: DateTime<Local>) -> Result<(), String> {
        let zone = super::language::zone_named(words);
        if zone.is_some() {
            self.zone = zone;
            self.retime(when, now)?;
        }
        Ok(())
    }

    pub fn when(&self) -> Option<When> {
        match self.trigger {
            Trigger::Regular(days, minute) => Some(When::Days(days, minute.unwrap_or(9 * 60))),
            Trigger::Interval(minutes) => Some(When::Every(minutes)),
            Trigger::Once(ref day, minute) => Some(When::Once(day.parse().ok()?, minute)),
            _ => None,
        }
    }

    pub fn timing(&self) -> String {
        match self.when() {
            Some(When::Days(days, minute)) => {
                format!("{} · {}", day_names(days), clock_text(minute))
            }
            Some(When::Every(minutes)) => {
                t("Every {0} minutes").replace("{0}", &minutes.to_string())
            }
            Some(When::Once(day, minute)) => {
                let today = self.local(Local::now()).date();
                format!("{} · {}", super::day_words(day, today), clock_text(minute))
            }
            None => String::new(),
        }
    }

    /// The next planned start in the routine's own time.
    pub fn next_run(&self, now: DateTime<Local>) -> Option<NaiveDateTime> {
        let local = self.local(now);
        match self.trigger {
            Trigger::Regular(days, minute) => {
                let first = self.start.parse::<NaiveDate>().ok()?;
                let minute = minute.unwrap_or(0);
                (0..8)
                    .map(|n| first.max(local.date()) + Duration::days(n))
                    .filter(|day| days & (1 << day.weekday().num_days_from_monday()) != 0)
                    .filter_map(|day| day.and_hms_opt(minute / 60, minute % 60, 0))
                    .find(|at| *at > local)
            }
            Trigger::Interval(minutes) => {
                let step = i64::from(minutes) * MINUTE;
                let start = self.start.parse::<i64>().ok()?;
                let passed = (now.timestamp_millis() - start).max(0) / step;
                let wait = start + (passed + 1) * step - now.timestamp_millis();
                Some(local + Duration::milliseconds(wait))
            }
            Trigger::Once(ref day, minute) => {
                let day: NaiveDate = day.parse().ok()?;
                day.and_hms_opt(minute / 60, minute % 60, 0).filter(|at| *at > local)
            }
            _ => None,
        }
    }

    pub fn runs_a_week(&self) -> u32 {
        match self.trigger {
            Trigger::Regular(days, _) => days.count_ones(),
            // More than the daily limit never runs.
            Trigger::Interval(minutes) => (7 * 24 * 60 / minutes.max(1)).min(7 * MOST as u32),
            _ => 0,
        }
    }

    pub fn project_named(&self) -> &str {
        &self.project_name
    }

    /// A short name for lists and notifications.
    pub fn short(&self) -> String {
        let what = self.ask().map_or(self.request.as_str(), |ask| &ask.what);
        let what = self.name.as_deref().unwrap_or(what);
        let line = what.lines().next().unwrap_or_default();
        if line.chars().count() <= 60 {
            return line.to_owned();
        }
        format!("{}…", line.chars().take(59).collect::<String>().trim_end())
    }

    fn tell(
        &self,
        db: &Connection,
        now: DateTime<Local>,
        body: &str,
        tasks: &[i64],
        extra: &Extra,
    ) -> Result<i64, String> {
        let title = format!("{} · {}", self.short(), super::jobs::moment(now));
        super::news::add(
            db,
            self.bot,
            Some(self.id),
            self.project,
            now,
            &title,
            body,
            tasks,
            extra,
        )
    }
}

struct Held {
    period: Option<String>,
    tries: i64,
    lease: i64,
    started: i64,
    next: i64,
}

fn held(db: &Connection, job: i64) -> Result<Held, String> {
    let row = db
        .query_row(
            "SELECT period,tries,lease,started,next FROM bot_asks WHERE job=?",
            [job],
            |r| {
                Ok(Held {
                    period: r.get(0)?,
                    tries: r.get(1)?,
                    lease: r.get(2)?,
                    started: r.get(3)?,
                    next: r.get(4)?,
                })
            },
        )
        .optional()
        .map_err(err)?;
    Ok(row.unwrap_or(Held {
        period: None,
        tries: 0,
        lease: 0,
        started: 0,
        next: 0,
    }))
}

/// Closes a period, so it never runs again. A routine for one moment is finished with it.
fn close(db: &Connection, job: &Job, period: Option<&str>, now: i64) -> Result<(), String> {
    db.execute(
        "UPDATE bot_asks SET period=NULL,tries=0,lease=0,next=0,trouble=NULL WHERE job=?",
        [job.id],
    )
    .map_err(err)?;
    let finished = period.is_some() && matches!(job.trigger, Trigger::Once(..));
    db.execute(
        "UPDATE bot_jobs SET period=coalesce(?1,period),last=?2,enabled=enabled AND NOT ?3 WHERE id=?4",
        params![period, now, finished, job.id],
    )
    .map_err(err)?;
    Ok(())
}

fn full(db: &Connection, day: &str) -> Result<bool, String> {
    let runs: Option<i64> = db
        .query_row("SELECT runs FROM bot_ask_days WHERE day=?", [day], |r| r.get(0))
        .optional()
        .map_err(err)?;
    Ok(runs.unwrap_or(0) >= MOST)
}

fn start(
    db: &Connection,
    job: Job,
    period: Option<String>,
    tries: i64,
    now: DateTime<Local>,
) -> Result<Claim, String> {
    let at = now.timestamp_millis();
    let lease = at + LEASE;
    db.execute(
        "INSERT INTO bot_asks(job,period,tries,lease,started) VALUES(?1,?2,?3,?4,?5)
         ON CONFLICT(job) DO UPDATE SET period=coalesce(?2,period),
           tries=CASE WHEN ?2 IS NULL THEN tries ELSE ?3 END,lease=?4,started=?5,
           next=CASE WHEN ?2 IS NULL THEN next ELSE 0 END",
        params![job.id, period, tries, lease, at],
    )
    .map_err(err)?;
    let today = now.date_naive().to_string();
    let spare = !full(db, &today)?;
    // A research counts once it really asks the user's AI.
    if job.hunt().is_none() {
        count(db, &today)?;
    }
    let log = history::begin(db, &Begin { job: &job, period: period.as_deref(), hand: period.is_none(), tries, now })?;
    // A crash during an attempted call leaves its cost unknown rather than resetting the cap.
    super::events::record_cost(db, job.id, log, Cost::call(None))?;
    let seen = super::events::snapshot(db, &job).ok().flatten();
    let changes = seen.as_ref().and_then(|rows| match super::events::compare(db, &job, rows) {
        super::events::Look::Changed(words) => Some(words),
        _ => None,
    });
    if seen.is_none() && matches!(super::events::look(db, &job), super::events::Look::Plain) {
        super::events::clear_seen(db, job.id)?;
    }
    Ok(Claim {
        job,
        period,
        lease,
        tries,
        log,
        cost: Cost::NONE,
        spare,
        event: false,
        event_text: None,
        event_files: Vec::new(),
        event_watch: None,
        event_note: None,
        seen,
        changes,
        attempts: Vec::new(),
    })
}

fn count(db: &Connection, day: &str) -> Result<(), String> {
    db.execute(
        "INSERT INTO bot_ask_days(day,runs) VALUES(?,1) ON CONFLICT(day) DO UPDATE SET runs=runs+1",
        [day],
    )
    .map(|_| ())
    .map_err(err)
}

fn tries(job: &Job) -> i64 {
    if job.hunt().is_some() { HUNT_WAITS.len() as i64 + 1 } else { TRIES }
}

fn write(db: &mut Connection) -> Result<Transaction<'_>, String> {
    db.transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(err)
}

/// Whether a stored moment still lies ahead. A clock that ran ahead must not block forever.
fn ahead(moment: i64, now: i64, most: i64) -> bool {
    moment > now && moment <= now + most
}

impl Fleet {
    /// Whether any routine could start by itself, without asking the database.
    pub fn asks(&self) -> bool {
        self.jobs
            .iter()
            .any(|job| job.enabled && job.ask().is_some() && scheduled(&self.bots, job))
    }

    pub fn has_scheduled(&self, db: &Connection) -> bool {
        self.jobs.iter().any(|job| job.enabled && job.ask().is_some() && scheduled(&self.bots, job) && !super::events::has_trigger(db, job.id))
    }

    /// Takes the next routine whose time has come, so no other window runs it too.
    /// The flag says that a report was written instead.
    pub fn claim_at(
        &mut self,
        db: &mut Connection,
        now: DateTime<Local>,
    ) -> Result<(Option<Claim>, bool), String> {
        let opened = self.opened;
        // Read-only look first, so an idle routine never takes the write lock.
        let due = |job: &Job| {
            job.enabled
                && job.ask().is_some()
                && job.period_due(now, opened).is_some_and(|period| !job.settled(&period, now))
        };
        if !self.asks() || !self.jobs.iter().any(due) {
            return Ok((None, false));
        }
        let at = now.timestamp_millis();
        let today = now.date_naive().to_string();
        let tx = write(db)?;
        let bots = Self::bots(&tx)?;
        let mut told = false;
        let mut claim = None;
        fn begin_at<'a>(job: &'a Job, period: &'a str, now: DateTime<Local>) -> Begin<'a> {
            Begin { job, period: Some(period), hand: false, tries: 1, now }
        }
        for job in Job::read(&tx)? {
            if !job.enabled || job.ask().is_none() || !scheduled(&bots, &job) {
                continue;
            }
            if super::events::has_trigger(&tx, job.id) {
                continue;
            }
            let Some(period) = job.period_due(now, opened) else {
                continue;
            };
            if job.settled(&period, now) {
                continue;
            }
            let state = held(&tx, job.id)?;
            if ahead(state.lease, at, LEASE) || ahead(state.next, at, HUNT_WAITS[1]) {
                continue;
            }
            let again = state.period.as_ref() == Some(&period);
            if !again && ahead(state.started + i64::from(GAP) * MINUTE, at, i64::from(GAP) * MINUTE)
            {
                continue;
            }
            if !again {
                history::missed(&tx, &job, &period)?;
            }
            if job.validate(&tx).is_err() {
                let words = t("The project of this routine is gone, so it was paused. Edit it to choose another one.");
                let run = job.tell(&tx, now, words, &[], &Extra::Failed(Fix::Wait))?;
                history::note(&tx, &begin_at(&job, &period, now), Came::Failed, words, Some(run))?;
                close(&tx, &job, Some(&period), at)?;
                tx.execute("UPDATE bot_jobs SET enabled=0 WHERE id=?", [job.id])
                    .map_err(err)?;
                told = true;
                continue;
            }
            if again && state.tries >= tries(&job) {
                let words = t("Vestra closed before this routine finished. Try again when you are ready.");
                // A research looks again at its next time anyway.
                let run = match job.hunt() {
                    Some(_) => None,
                    None => Some(job.tell(&tx, now, words, &[], &Extra::Failed(Fix::Again))?),
                };
                history::note(&tx, &begin_at(&job, &period, now), Came::Failed, words, run)?;
                close(&tx, &job, Some(&period), at)?;
                told = true;
                continue;
            }
            // A routine that asks to hear about changes looks locally first, without the model.
            let look = super::events::look(&tx, &job);
            if matches!(look, super::events::Look::Same | super::events::Look::Unreadable(_)) {
                super::events::note_quiet(&tx, &job, &period, now, &look)?;
                continue;
            }
            if job.hunt().is_none() && full(&tx, &today)? {
                close(&tx, &job, Some(&period), at)?;
                // Said once a day, not once per skipped run.
                let first = tx
                    .execute("UPDATE bot_ask_days SET told=1 WHERE day=? AND told=0", [&today])
                    .map_err(err)?;
                let run = (first > 0)
                    .then(|| job.tell(&tx, now, &limit(), &[], &Extra::Failed(Fix::Wait)))
                    .transpose()?;
                history::note(&tx, &begin_at(&job, &period, now), Came::Failed, &limit(), run)?;
                told = true;
                continue;
            }
            let tries = if again { state.tries + 1 } else { 1 };
            claim = Some(start(&tx, job, Some(period), tries, now)?);
            break;
        }
        tx.commit().map_err(err)?;
        if told || claim.is_some() {
            self.refresh(db)?;
        }
        Ok((claim, told))
    }

    /// Starts one routine because the user asked for it, also while it is paused.
    pub fn claim_now(
        &mut self,
        db: &mut Connection,
        id: i64,
        now: DateTime<Local>,
    ) -> Result<Claim, String> {
        let at = now.timestamp_millis();
        let tx = write(db)?;
        let bots = Self::bots(&tx)?;
        let job = Job::read(&tx)?
            .into_iter()
            .find(|job| job.id == id && job.ask().is_some())
            .ok_or_else(|| t("Job not found").to_owned())?;
        job.validate(&tx)?;
        if !scheduled(&bots, &job) {
            return Err(t("Schedules or web search are turned off in this bot’s profile.").into());
        }
        let state = held(&tx, id)?;
        if ahead(state.lease, at, LEASE) {
            return Err(t("This routine is already running.").into());
        }
        let gap = i64::from(GAP) * MINUTE;
        if ahead(state.started + gap, at, gap) {
            let wait = (state.started + gap - at + MINUTE - 1) / MINUTE;
            return Err(
                t("This routine ran a moment ago. Run it again in {0} minutes.")
                    .replace("{0}", &wait.to_string()),
            );
        }
        if job.hunt().is_none() && full(&tx, &now.date_naive().to_string())? {
            return Err(limit());
        }
        if super::events::over_budget(&tx, job.id) {
            return Err(t("The routine token budget is reached or its cost is unknown.").into());
        }
        let claim = start(&tx, job, None, 1, now)?;
        tx.commit().map_err(err)?;
        self.refresh(db)?;
        Ok(claim)
    }

    /// Keeps a running claim. False when the routine was stopped, deleted or taken over.
    pub fn renew(
        &mut self,
        db: &mut Connection,
        claim: &mut Claim,
        now: DateTime<Local>,
    ) -> Result<bool, String> {
        let tx = write(db)?;
        let lease = now.timestamp_millis() + LEASE;
        let kept = wanted(&tx, claim)?
            && tx
                .execute(
                    "UPDATE bot_asks SET lease=? WHERE job=? AND lease=?",
                    [lease, claim.job.id, claim.lease],
                )
                .map_err(err)?
                > 0;
        tx.commit().map_err(err)?;
        if kept {
            claim.lease = lease;
        }
        Ok(kept)
    }

    pub fn settle(
        &mut self,
        db: &mut Connection,
        claim: Claim,
        ended: Ended,
        now: DateTime<Local>,
    ) -> Result<Settled, String> {
        self.settle_with_skill_source(db,claim,ended,now,None)
    }

    pub fn settle_with_skill_source(
        &mut self,
        db:&mut Connection,
        claim:Claim,
        ended:Ended,
        now:DateTime<Local>,
        source:Option<&super::skill_routine::Source>,
    )->Result<Settled,String>{
        let at=now.timestamp_millis();
        let mut tx=write(db)?;
        let (id, period) = (claim.job.id, claim.period.as_deref());
        // An explicitly deleted routine must not be recreated by a worker that completed late.
        // The write transaction serializes deletion and settlement; aggregate provider usage is separate.
        let exists:bool=tx.query_row("SELECT EXISTS(SELECT 1 FROM bot_jobs WHERE id=?)",[id],|row|row.get(0)).map_err(err)?;
        if !exists{
            tx.commit().map_err(err)?;
            self.refresh(db)?;
            return Ok(Settled::Dropped);
        }
        let over = |came, words, run, next| {
            history::end(&tx, claim.log, &End { came, words, run, cost: claim.cost, next, now })
        };
        super::events::record_cost(&tx, id, claim.log, claim.cost)?;
        super::routine_models::record(&tx, claim.log, id, &claim.attempts)?;
        let own = held(&tx, id)?.lease == claim.lease;
        if !own || !wanted(&tx, &claim)? {
            if own {
                tx.execute("UPDATE bot_asks SET lease=0,tries=0,period=NULL WHERE job=?", [id])
                    .map_err(err)?;
                over(Came::Stopped, "", None, None)?;
            }
            tx.commit().map_err(err)?;
            self.refresh(db)?;
            return Ok(Settled::Dropped);
        }
        let ended = match ended {
            Ended::CheckedQuiet { words } => {
                if let Some(seen)=claim.seen.as_ref(){super::events::remember_snapshot(&tx,&claim.job,seen)?;}
                over(Came::Quiet,&words,None,None)?;
                close(&tx,&claim.job,period,at)?;
                if claim.cost.calls==0{tx.execute("UPDATE bot_ask_days SET runs=max(0,runs-1) WHERE day=?",[now.date_naive().to_string()]).map_err(err)?;}
                tx.commit().map_err(err)?;
                self.refresh(db)?;
                return Ok(Settled::Quiet);
            }
            Ended::Hunted(hunted) => {
                let settled = hunted.settle(&tx, &claim, now)?;
                tx.commit().map_err(err)?;
                self.refresh(db)?;
                return Ok(settled);
            }
            ended => ended,
        };
        if let Ended::Failed {
            words,
            connection: true,
        } = &ended
            && period.is_some()
            && claim.tries < TRIES
        {
            tx.execute(
                "UPDATE bot_asks SET lease=0,next=?,trouble=? WHERE job=?",
                params![at + RETRY, words, id],
            )
            .map_err(err)?;
            over(Came::Failed, words, None, Some(at + RETRY))?;
            tx.commit().map_err(err)?;
            self.refresh(db)?;
            return Ok(Settled::Later);
        }
        let run = match &ended {
            Ended::Hunted(_) | Ended::CheckedQuiet { .. } => unreachable!(),
            Ended::Answer { body, tasks } => {
                claim.job.tell(&tx, now, body, tasks, &Extra::Answer)?
            }
            Ended::Deferred { words } => claim.job.tell(&tx, now, words, &[], &Extra::Failed(Fix::Deferred))?,
            Ended::Shut { words, fix } => {
                claim.job.tell(&tx, now, words, &[], &Extra::Failed(*fix))?
            }
            Ended::Failed { words, .. } => {
                claim.job.tell(&tx, now, words, &[], &Extra::Failed(Fix::Again))?
            }
        };
        if period.is_none() && !claim.event {
            super::news::by_hand(&tx, run)?;
        }
        // Commit the snapshot that was actually sent, never tasks created while the model ran.
        if matches!(ended, Ended::Answer { .. }) && let Some(seen) = claim.seen.as_ref() {
            super::events::remember_snapshot(&tx, &claim.job, seen)?;
        }
        match &ended {
            Ended::Answer { .. } => over(Came::Sent, "", Some(run), None)?,
            Ended::Hunted(_) | Ended::CheckedQuiet { .. } => {}
            Ended::Deferred { words } => over(Came::Deferred, words, Some(run), None)?,
            Ended::Shut { words, .. } | Ended::Failed { words, .. } => over(Came::Failed, words, Some(run), None)?,
        }
        if matches!(ended, Ended::Deferred { .. }) && matches!(claim.job.trigger, Trigger::Once(..)) && !claim.event {
            close(&tx, &claim.job, None, at)?;
            tx.execute("UPDATE bot_jobs SET enabled=0 WHERE id=?", [id]).map_err(err)?;
        } else {
            close(&tx, &claim.job, period, at)?;
        }
        if !matches!(ended, Ended::Answer { .. }) {
            // Nothing came of it, so Try again must not wait for the gap.
            tx.execute("UPDATE bot_asks SET started=0 WHERE job=?", [id])
                .map_err(err)?;
        }
        if matches!(ended, Ended::Shut { .. } | Ended::Deferred { .. }) && claim.cost.calls == 0 {
            tx.execute(
                "UPDATE bot_ask_days SET runs=max(0,runs-1) WHERE day=?",
                [now.date_naive().to_string()],
            )
            .map_err(err)?;
        }
        // A source receipt is born only after the same lease-checked real report is stored.
        // Its optional local offer must never break the completed routine itself.
        if let (Ended::Answer{body,..},Some(source))=(&ended,source){
            if let Ok(save)=tx.savepoint(){
                if super::skill_routine::stage(&save,&claim.job,run,body,source,now.timestamp()).is_ok(){
                    let _=save.commit();
                }
            }
        }
        tx.commit().map_err(err)?;
        self.refresh(db)?;
        Ok(Settled::Told(run))
    }

    pub fn running(&self, job: i64, now: DateTime<Local>) -> bool {
        self.states
            .iter()
            .any(|held| held.job == job && ahead(held.lease, now.timestamp_millis(), LEASE))
    }

    /// Why a routine waits for its second try, and when that is.
    pub fn trouble(&self, job: i64) -> Option<(&str, DateTime<Local>)> {
        let held = self.states.iter().find(|held| held.job == job)?;
        let at = DateTime::from_timestamp_millis(held.next)?.with_timezone(&Local);
        held.trouble.as_deref().map(|words| (words, at))
    }
}

impl Hunted {
    /// Writes the list, the memory and at most one message in one go, so a crash in between
    /// neither loses a change nor tells it twice.
    fn settle(self: Box<Self>, tx: &Connection, claim: &Claim, now: DateTime<Local>) -> Result<Settled, String> {
        let at = now.timestamp_millis();
        let (job, id, period) = (&claim.job, claim.job.id, claim.period.as_deref());
        let mut memory = hunt::memory(tx, id)?;
        let wait = HUNT_WAITS.get(claim.tries.max(1) as usize - 1);
        let next = wait.filter(|_| self.missing && period.is_some()).map(|wait| at + wait);
        let first = memory.listed.is_none();
        hunt::keep(tx, id, &self.finds, at)?;
        memory.left = self.left;
        memory.sources = self.sources;
        if next.is_none() {
            if self.missing {
                // Pressing Run now again and again is no row of bad days.
                memory.streak += i64::from(period.is_some());
            } else {
                (memory.streak, memory.told, memory.looked) = (0, false, Some(at));
            }
            if first && !self.nothing {
                memory.listed = Some(at);
            }
        }
        let mut body = self.body;
        if next.is_none() && memory.streak >= HUNT_PATIENCE && !memory.told {
            memory.told = true;
            body = Some(match body {
                Some(body) => format!("{body}\n\n{}", self.trouble),
                None => self.trouble,
            });
        }
        hunt::remember(tx, id, &memory)?;
        if claim.cost.calls > 0 {
            count(tx, &now.date_naive().to_string())?;
        }
        let run = match &body {
            Some(body) => Some(job.tell(tx, now, body, &[], &Extra::Jobs(self.picks))?),
            None => None,
        };
        if let Some(run) = run
            && period.is_none()
        {
            super::news::by_hand(tx, run)?;
        }
        let came = match (run, self.nothing, self.missing) {
            (Some(_), false, _) => Came::Sent,
            (_, true, _) => Came::Failed,
            (_, _, true) => Came::Partly,
            _ if first => Came::First,
            _ => Came::Quiet,
        };
        history::end(tx, claim.log, &End { came, words: &self.words, run, cost: claim.cost, next, now })?;
        if let Some(next) = next {
            tx.execute("UPDATE bot_asks SET lease=0,next=?,trouble=? WHERE job=?", params![next, self.words, id])
                .map_err(err)?;
        } else {
            close(tx, job, period, at)?;
            if self.nothing {
                // Nothing came of it, so Run again must not wait for the gap.
                tx.execute("UPDATE bot_asks SET started=0 WHERE job=?", [id]).map_err(err)?;
            }
        }
        Ok(match (run, next) {
            (Some(run), _) => Settled::Told(run),
            (None, Some(_)) => Settled::Later,
            _ => Settled::Quiet,
        })
    }
}

fn limit() -> String {
    t("Today’s limit of {0} AI runs is reached. Routines continue tomorrow.")
        .replace("{0}", &MOST.to_string())
}

/// The routine still exists, is not paused, and its bot may still do this.
fn wanted(db: &Connection, claim: &Claim) -> Result<bool, String> {
    let bots = Fleet::bots(db)?;
    let on = |job: &Job| {
        job.id == claim.job.id
            && job.output == claim.job.output
            && ((!claim.event && claim.period.is_none()) || job.enabled)
            && (!claim.event || (super::events::trigger_of(db, job.id) == claim.event_watch && super::events::note_tag(db, job.id) == claim.event_note))
            && bots.iter().any(|bot| bot.id == job.bot)
            && scheduled(&bots, job)
    };
    Ok(Job::read(db)?.iter().any(on))
}

/// Everything a run may use from the workspace, as plain data for the model.
pub fn material(
    db: &Connection,
    job: &Job,
    off: &[Builtin],
    now: DateTime<Local>,
) -> Result<(String, Vec<i64>), String> {
    let Some(ask) = job.ask().filter(|ask| ask.reads && !off.contains(&Builtin::Workspace)) else {
        return Ok((String::new(), Vec::new()));
    };
    super::gather::read(db, ask, job.bot, job.project, now)
}

#[cfg(test)]
#[path = "routine_tests.rs"]
mod tests;

impl Fleet {
    /// Starts one run because a watched event happened. Not a run by hand.
    pub fn claim_event(
        &mut self,
        db: &mut Connection,
        id: i64,
        files: &[String],
        note_event: Option<i64>,
        now: DateTime<Local>,
    ) -> Result<Option<Claim>, String> {
        let tx = write(db)?;
        let bots = Self::bots(&tx)?;
        let Some(job) = Job::read(&tx)?.into_iter().find(|job| job.id == id && job.ask().is_some() && job.enabled && scheduled(&bots, job)) else {
            return Ok(None);
        };
        let watch = super::events::watch_of(&tx, id);
        let note = super::events::note_tag(&tx, id);
        if (note_event.is_some() && (note.is_none() || !super::events::may_read(&tx, &job))) || (note_event.is_none() && watch.is_none()) { return Ok(None); }
        if note_event.is_none() && !super::events::pending_matches(&tx, id, files)? { return Ok(None); }
        job.validate(&tx)?;
        let state = held(&tx, id)?;
        let millis = now.timestamp_millis();
        if ahead(state.lease, millis, LEASE)
            || (job.hunt().is_none() && full(&tx, &now.date_naive().to_string())?)
            || super::events::hourly_full(&tx, id, millis.max(0) as u64)
            || super::events::over_budget(&tx, id)
        {
            return Ok(None);
        }
        let mut claim = start(&tx, job, None, 1, now)?;
        tx.execute("UPDATE bot_executions SET hand=0 WHERE id=?", [claim.log]).map_err(err)?;
        claim.event = true;
        claim.event_watch = super::events::trigger_of(&tx, id);
        claim.event_note = note;
        let list: Vec<String> = files.iter().map(|f| format!("- {f}")).collect();
        if note_event.is_none(){claim.event_files=files.to_vec();}
        claim.event_text = Some(super::events::untrusted(&format!("{}\n{}", t("Files that changed:"), list.join("\n"))));
        super::events::log_claim(&tx, id, millis.max(0) as u64, files)?;
        if let Some(note) = note_event { super::events::discard_note(&tx, id, note)?; } else { super::events::clear_pending(&tx, id)?; }
        tx.commit().map_err(err)?;
        self.refresh(db)?;
        Ok(Some(claim))
    }
}

