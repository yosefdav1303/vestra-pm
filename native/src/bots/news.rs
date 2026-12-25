//! Reports the user has not looked at yet, and the one Windows notification each gets.

use super::left_behind::Reason;
use super::{Fleet, err};
use crate::i18n::t;
use chrono::{DateTime, Local};
use rusqlite::{Connection, TransactionBehavior, params};
use serde::{Deserialize, Serialize};

const NEW: i64 = 0;
const TOLD: i64 = 1;
const SEEN: i64 = 2;

/// What the user can press when an AI routine did not finish.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Fix {
    Again,
    Model,
    Account,
    /// Nothing helps before the next planned run.
    Wait,
}

/// What a report is, beyond its text.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Extra {
    #[default]
    Plain,
    /// The reasons stand in the order of the report's tasks.
    Reminder {
        reasons: Vec<Reason>,
        more: usize,
    },
    Answer,
    Failed(Fix),
}

pub(super) fn migrate(db: &Connection) -> Result<(), String> {
    let present: bool = db
        .query_row(
            "SELECT EXISTS (SELECT 1 FROM pragma_table_info('bot_runs') WHERE name='mark')",
            [],
            |r| r.get(0),
        )
        .map_err(err)?;
    if !present {
        // Reports from before this version are not news.
        db.execute_batch(
            "ALTER TABLE bot_runs ADD COLUMN mark INTEGER NOT NULL DEFAULT 0;
             ALTER TABLE bot_runs ADD COLUMN extra TEXT;
             UPDATE bot_runs SET mark=2;",
        )
        .map_err(err)?;
    }
    Ok(())
}

pub(super) fn extra(raw: Option<String>) -> Extra {
    raw.and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

#[allow(clippy::too_many_arguments)]
pub(super) fn add(
    db: &Connection,
    bot: i64,
    job: Option<i64>,
    project: Option<i64>,
    now: DateTime<Local>,
    title: &str,
    body: &str,
    tasks: &[i64],
    extra: &Extra,
) -> Result<i64, String> {
    db.execute(
        "INSERT INTO bot_runs(bot,title,body,at,job,sources,project,status,extra)
         VALUES(?1,?2,?3,?4,?5,?6,?7,'pending',?8)",
        params![
            bot,
            title,
            body,
            now.timestamp_millis(),
            job,
            serde_json::to_string(tasks).map_err(err)?,
            project,
            serde_json::to_string(extra).map_err(err)?
        ],
    )
    .map_err(err)?;
    Ok(db.last_insert_rowid())
}

impl super::Run {
    pub fn unread(&self) -> bool {
        self.mark != SEEN && self.status == "pending"
    }

    /// Whether the user still has something to do with it. A reminder or a failure holds
    /// nothing to keep, so reading it is enough.
    pub fn waits(&self) -> bool {
        let read = matches!(self.extra, Extra::Reminder { .. } | Extra::Failed(_));
        self.status == "pending" && (self.mark != SEEN || !read)
    }
}

/// The first words of a report, without the marks of a list or a heading.
fn opening(body: &str) -> String {
    body.lines()
        .map(|line| line.trim_matches(|c: char| c.is_whitespace() || "#*->|`".contains(c)))
        .filter(|line| !line.is_empty())
        .take(4)
        .collect::<Vec<_>>()
        .join("\n")
        .chars()
        .take(240)
        .collect()
}

impl Fleet {
    /// Takes the reports nobody was told about yet, so only one window announces them.
    /// `quiet` takes them without words, for a user who is looking at the bot page.
    pub fn news(
        &mut self,
        db: &mut Connection,
        quiet: bool,
    ) -> Result<Option<(String, String)>, String> {
        if !self.has_news() {
            return Ok(None);
        }
        let tx = db
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(err)?;
        let fresh: Vec<(String, String, String)> = tx
            .prepare(
                "SELECT bots.name,bot_runs.title,body FROM bot_runs JOIN bots ON bots.id=bot
                 WHERE mark=0 AND status='pending' AND archived=0 ORDER BY bot_runs.id",
            )
            .map_err(err)?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .map_err(err)?
            .collect::<rusqlite::Result<_>>()
            .map_err(err)?;
        tx.execute(
            "UPDATE bot_runs SET mark=? WHERE mark=? AND status='pending'",
            [TOLD, NEW],
        )
        .map_err(err)?;
        tx.commit().map_err(err)?;
        self.refresh(db)?;
        // The time at the end of a title says nothing in a notification.
        let short = |title: &str| {
            title
                .rsplit_once(" · ")
                .map_or(title, |(name, _)| name)
                .to_owned()
        };
        Ok(match fresh.as_slice() {
            _ if quiet => None,
            [] => None,
            [(bot, title, body)] => Some((format!("{bot} · {}", short(title)), opening(body))),
            many => Some((
                t("{0} new reports in Vestra Bot").replace("{0}", &many.len().to_string()),
                many.iter()
                    .map(|(bot, title, _)| format!("{bot} · {}", short(title)))
                    .collect::<Vec<_>>()
                    .join("\n"),
            )),
        })
    }

    /// Whether a report may still need its notification.
    pub fn has_news(&self) -> bool {
        self.runs.iter().any(|run| run.mark == NEW && run.status == "pending")
    }

    pub fn seen(&mut self, db: &mut Connection, run: i64) -> Result<(), String> {
        db.execute("UPDATE bot_runs SET mark=? WHERE id=?", [SEEN, run])
            .map_err(err)?;
        self.refresh(db)
    }
}
