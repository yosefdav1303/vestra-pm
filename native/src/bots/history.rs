//! What every scheduled job did and when: also the runs that found nothing to say, the ones
//! that failed and the ones Vestra was not open for. Reports are what the user reads; this is
//! the record behind them.

use super::news::Extra;
use super::{Job, err};
use chrono::{DateTime, Local, TimeZone};
use rusqlite::{Connection, OptionalExtension, params};

/// Rows kept for one job.
const KEPT: i64 = 200;
/// Newest rows of each bot that are always at hand.
const RECENT: i64 = 6;

/// How a run ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Came {
    Running,
    /// A report was written.
    Sent,
    /// Everything was checked and there was nothing to tell.
    Quiet,
    /// The first look, kept to compare the next ones with.
    First,
    /// Some of it could not be checked.
    Partly,
    Failed,
    Deferred,
    /// Vestra was not running at that time.
    Missed,
    /// The user paused or changed the job meanwhile.
    Stopped,
}

const NAMES: [(Came, &str); 9] = [
    (Came::Running, "running"),
    (Came::Sent, "sent"),
    (Came::Quiet, "quiet"),
    (Came::First, "first"),
    (Came::Partly, "partly"),
    (Came::Failed, "failed"),
    (Came::Deferred, "deferred"),
    (Came::Missed, "missed"),
    (Came::Stopped, "stopped"),
];

impl Came {
    fn name(self) -> &'static str {
        NAMES.iter().find(|(came, _)| *came == self).map_or("failed", |(_, name)| name)
    }
    fn of(name: &str) -> Self {
        NAMES.iter().find(|(_, held)| *held == name).map_or(Came::Failed, |(came, _)| *came)
    }
}

/// What a run took from the user's AI.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Cost {
    pub calls: u32,
    /// `None` when a call did not say how many tokens it took.
    pub tokens: Option<u64>,
}

impl Cost {
    pub const NONE: Self = Self { calls: 0, tokens: Some(0) };

    pub fn call(tokens: Option<u64>) -> Self {
        Self { calls: 1, tokens }
    }

    pub fn plus(self, other: Self) -> Self {
        Self {
            calls: self.calls.saturating_add(other.calls),
            tokens: self.tokens.zip(other.tokens).and_then(|(one, two)| one.checked_add(two)),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Execution {
    pub id: i64,
    pub job: i64,
    pub bot: i64,
    /// Milliseconds since 1970, as all times here.
    pub at: i64,
    pub ended: Option<i64>,
    /// When the schedule wanted it. `None` for a run started by hand.
    pub planned: Option<i64>,
    pub hand: bool,
    pub came: Came,
    /// Why it failed, or what was found.
    pub words: String,
    pub run: Option<i64>,
    /// How often it was tried, or how often a page that is watched was looked at that day.
    pub tries: i64,
    pub cost: Option<Cost>,
    /// When it is tried again.
    pub next: Option<i64>,
}

impl Execution {
    /// Later than planned by more than a tick or two, because Vestra was closed or asleep.
    pub fn late(&self) -> bool {
        self.came != Came::Missed && self.planned.is_some_and(|planned| self.at - planned > 10 * 60_000)
    }
}

pub(super) fn migrate(db: &Connection) -> Result<(), String> {
    let held: bool = db
        .query_row(
            "SELECT EXISTS (SELECT 1 FROM sqlite_master WHERE type='table' AND name='bot_executions')",
            [],
            |r| r.get(0),
        )
        .map_err(err)?;
    if held {
        return Ok(());
    }
    // Reports from before this version are the only trace of earlier runs. What they cost is unknown.
    db.execute_batch(
        "CREATE TABLE bot_executions (
            id INTEGER PRIMARY KEY AUTOINCREMENT, job INTEGER NOT NULL, bot INTEGER NOT NULL,
            period TEXT, planned INTEGER, at INTEGER NOT NULL, ended INTEGER,
            hand INTEGER NOT NULL DEFAULT 0, came TEXT NOT NULL, words TEXT NOT NULL DEFAULT '',
            run INTEGER, tries INTEGER NOT NULL DEFAULT 1, calls INTEGER, tokens INTEGER, next INTEGER
         );
         CREATE INDEX bot_execution_jobs ON bot_executions(job,id);
         CREATE INDEX bot_execution_bots ON bot_executions(bot,id);",
    )
    .map_err(err)?;
    let mut old = db
        .prepare(
            "SELECT id,bot,job,at,extra FROM bot_runs
             WHERE job IN (SELECT id FROM bot_jobs) ORDER BY id",
        )
        .map_err(err)?;
    let mut rows = old.query([]).map_err(err)?;
    while let Some(r) = rows.next().map_err(err)? {
        let failed = matches!(super::news::extra(r.get(4).map_err(err)?), Extra::Failed(_));
        let came = if failed { Came::Failed } else { Came::Sent };
        db.execute(
            "INSERT INTO bot_executions(run,bot,job,at,ended,came) VALUES(?1,?2,?3,?4,?4,?5)",
            params![
                r.get::<_, i64>(0).map_err(err)?,
                r.get::<_, i64>(1).map_err(err)?,
                r.get::<_, i64>(2).map_err(err)?,
                r.get::<_, i64>(3).map_err(err)?,
                came.name()
            ],
        )
        .map_err(err)?;
    }
    Ok(())
}

const COLUMNS: &str = "id,job,bot,at,ended,planned,hand,came,words,run,tries,calls,tokens,next";

fn row(r: &rusqlite::Row) -> rusqlite::Result<Execution> {
    let calls: Option<u32> = r.get(11)?;
    let tokens: Option<i64> = r.get(12)?;
    Ok(Execution {
        id: r.get(0)?,
        job: r.get(1)?,
        bot: r.get(2)?,
        at: r.get(3)?,
        ended: r.get(4)?,
        planned: r.get(5)?,
        hand: r.get(6)?,
        came: Came::of(&r.get::<_, String>(7)?),
        words: r.get(8)?,
        run: r.get(9)?,
        tries: r.get(10)?,
        cost: calls.map(|calls| Cost { calls, tokens: tokens.map(|n| n.max(0) as u64) }),
        next: r.get(13)?,
    })
}

/// The newest runs of every bot, newest first.
pub(super) fn recent(db: &Connection) -> Result<Vec<Execution>, String> {
    db.prepare(&format!(
        "SELECT {COLUMNS} FROM (
            SELECT *,ROW_NUMBER() OVER (PARTITION BY bot ORDER BY at DESC,id DESC) place FROM bot_executions
         ) WHERE place<=?1 ORDER BY at DESC,id DESC"
    ))
    .map_err(err)?
    .query_map([RECENT], row)
    .map_err(err)?
    .collect::<rusqlite::Result<_>>()
    .map_err(err)
}

/// The runs of one job, newest first.
pub fn of(db: &Connection, job: i64, most: usize) -> Vec<Execution> {
    let read = || -> rusqlite::Result<Vec<Execution>> {
        db.prepare(&format!(
            "SELECT {COLUMNS} FROM bot_executions WHERE job=?1 ORDER BY at DESC,id DESC LIMIT ?2"
        ))?
        .query_map(params![job, most as i64], row)?
        .collect()
    };
    read().unwrap_or_default()
}

/// A run that is about to start.
pub(super) struct Begin<'a> {
    pub job: &'a Job,
    /// `None` for a run that no plan asked for.
    pub period: Option<&'a str>,
    /// The user pressed Run now.
    pub hand: bool,
    pub tries: i64,
    pub now: DateTime<Local>,
}

/// Opens the row of a run. Another try of the same period goes on in the same row.
pub(super) fn begin(db: &Connection, start: &Begin) -> Result<i64, String> {
    let Begin { job, period, hand, tries, now } = *start;
    let key = period.map(|period| job.period_key(period));
    if let Some(key) = &key {
        let held: Option<i64> = db
            .query_row(
                "SELECT id FROM bot_executions WHERE job=?1 AND period=?2 AND (came='running' OR next IS NOT NULL)
                 ORDER BY id DESC LIMIT 1",
                params![job.id, key],
                |r| r.get(0),
            )
            .optional()
            .map_err(err)?;
        if let Some(id) = held {
            db.execute(
                "UPDATE bot_executions SET came='running',next=NULL,tries=?1 WHERE id=?2",
                params![tries, id],
            )
            .map_err(err)?;
            return Ok(id);
        }
    }
    let planned = period.and_then(|period| job.planned(period));
    db.execute(
        "INSERT INTO bot_executions(job,bot,period,planned,at,hand,came,tries,calls,tokens)
         VALUES(?1,?2,?3,?4,?5,?6,'running',?7,0,0)",
        params![job.id, job.bot, key, planned, now.timestamp_millis(), hand, tries],
    )
    .map_err(err)?;
    let id = db.last_insert_rowid();
    db.execute(
        "DELETE FROM bot_executions WHERE job=?1 AND id NOT IN
            (SELECT id FROM bot_executions WHERE job=?1 ORDER BY id DESC LIMIT ?2)",
        params![job.id, KEPT],
    )
    .map_err(err)?;
    Ok(id)
}

/// How a run ended. `next` says that it is tried again.
pub(super) struct End<'a> {
    pub came: Came,
    pub words: &'a str,
    pub run: Option<i64>,
    pub cost: Cost,
    pub next: Option<i64>,
    pub now: DateTime<Local>,
}

pub(super) fn end(db: &Connection, id: i64, end: &End) -> Result<(), String> {
    db.execute(
        "UPDATE bot_executions SET came=?1,words=?2,run=coalesce(?3,run),calls=coalesce(calls,0)+?4,
           tokens=tokens+?5,next=?6,ended=?7 WHERE id=?8",
        params![
            end.came.name(),
            end.words,
            end.run,
            end.cost.calls,
            end.cost.tokens.map(|tokens| tokens as i64),
            end.next,
            end.now.timestamp_millis(),
            id
        ],
    )
    .map(|_| ())
    .map_err(err)
}

/// A run that is over as soon as it is written down.
pub(super) fn note(db: &Connection, start: &Begin, came: Came, words: &str, run: Option<i64>) -> Result<(), String> {
    let id = begin(db, start)?;
    end(db, id, &End { came, words, run, cost: Cost::NONE, next: None, now: start.now })
}

/// A check that repeats every hour fills the history with the same line, so an equal one on
/// the same day only moves the time.
pub(super) fn repeat(db: &Connection, start: &Begin, came: Came, words: &str) -> Result<(), String> {
    let last = of(db, start.job.id, 1).pop();
    let day = |at: i64| Local.timestamp_millis_opt(at).single().map(|at| at.date_naive());
    let now = start.now.timestamp_millis();
    match last {
        Some(last) if last.came == came && last.words == words && last.run.is_none() && day(last.at) == day(now) => db
            .execute(
                "UPDATE bot_executions SET at=?1,ended=?1,tries=tries+1 WHERE id=?2",
                params![now, last.id],
            )
            .map(|_| ())
            .map_err(err),
        _ => note(db, start, came, words, None),
    }
}

/// Writes down the times that passed while Vestra was closed. `until` is the period that runs
/// now and is not one of them.
pub(super) fn missed(db: &Connection, job: &Job, until: &str) -> Result<(), String> {
    for period in job.skipped(until) {
        let known: bool = db
            .query_row(
                "SELECT EXISTS (SELECT 1 FROM bot_executions WHERE job=?1 AND period=?2)",
                params![job.id, job.period_key(&period)],
                |r| r.get(0),
            )
            .map_err(err)?;
        let Some(planned) = job.planned(&period).filter(|_| !known) else {
            continue;
        };
        db.execute(
            "INSERT INTO bot_executions(job,bot,period,planned,at,ended,came,tries,calls,tokens)
             VALUES(?1,?2,?3,?4,?4,?4,'missed',0,0,0)",
            params![job.id, job.bot, job.period_key(&period), planned],
        )
        .map_err(err)?;
    }
    Ok(())
}

pub(super) fn forget(db: &Connection, job: i64) -> Result<(), String> {
    db.execute("DELETE FROM bot_executions WHERE job=?", [job])
        .map(|_| ())
        .map_err(err)
}

#[cfg(test)]
#[path = "history_tests.rs"]
mod tests;

#[cfg(test)]
#[test]
fn combined_reported_usage_overflow_stays_unknown_instead_of_wrapping(){
    assert_eq!(Cost::call(Some(u64::MAX)).plus(Cost::call(Some(1))).tokens,None);
    assert_eq!(Cost::call(Some(20)).plus(Cost::call(Some(19))).tokens,Some(39));
}
