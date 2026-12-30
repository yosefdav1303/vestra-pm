//! Reports the user has not looked at yet, the one Windows notification each gets, and the
//! card in the Notch that stays until the user closes it.

use super::left_behind::Reason;
use super::{Fleet, err};
use crate::i18n::t;
use chrono::{DateTime, Local};
use rusqlite::{Connection, TransactionBehavior, params};
use serde::{Deserialize, Serialize};

const NEW: i64 = 0;
const TOLD: i64 = 1;
const SEEN: i64 = 2;

/// The card of a report in the Notch: none or closed, open, and for a run that was started by
/// hand, open only when the user is not watching.
const CLOSED: i64 = 0;
const OPEN: i64 = 1;
const HAND: i64 = 2;

/// What the user can press when an AI routine did not finish.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Fix {
    Again,
    Model,
    Account,
    /// Nothing helps before the next planned run.
    Wait,
    Deferred,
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
    /// The jobs a research wrote about, the best first.
    Jobs(Vec<Pick>),
}

/// One job in a report, with what a task about it needs.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Pick {
    pub title: String,
    pub org: String,
    pub url: String,
    #[serde(default)]
    pub closes: Option<String>,
}

impl Extra {
    pub fn reminds(&self) -> bool {
        matches!(self, Self::Reminder { .. })
    }
}

pub(super) fn migrate(db: &Connection) -> Result<(), String> {
    let missing = |column: &str| {
        db.query_row(
            "SELECT NOT EXISTS (SELECT 1 FROM pragma_table_info('bot_runs') WHERE name=?)",
            [column],
            |r| r.get::<_, bool>(0),
        )
        .map_err(err)
    };
    if missing("mark")? {
        // Reports from before this version are not news.
        db.execute_batch(
            "ALTER TABLE bot_runs ADD COLUMN mark INTEGER NOT NULL DEFAULT 0;
             ALTER TABLE bot_runs ADD COLUMN extra TEXT;
             UPDATE bot_runs SET mark=2;",
        )
        .map_err(err)?;
    }
    if missing("card")? {
        // Reports from before the Notch showed them do not all come up at once.
        db.execute_batch("ALTER TABLE bot_runs ADD COLUMN card INTEGER NOT NULL DEFAULT 0;")
            .map_err(err)?;
    }
    Ok(())
}

/// Marks a new report as one the user started by hand.
pub(super) fn by_hand(db: &Connection, run: i64) -> Result<(), String> {
    db.execute("UPDATE bot_runs SET card=? WHERE id=? AND mark=?", [HAND, run, NEW])
        .map(|_| ())
        .map_err(err)
}

/// A report that waits in the Notch for the user.
pub struct Waiting {
    pub id: i64,
    pub bot: String,
    pub title: String,
    /// Seconds since 1970.
    pub at: i64,
    /// A task reminder, which is about the user's tasks and not a report of the bot.
    pub reminder: bool,
}

/// The reports whose card is still open, newest first. Without bots there is nothing to read.
pub fn waiting(db: &Connection) -> Vec<Waiting> {
    let read = || -> rusqlite::Result<Vec<Waiting>> {
        db.prepare(
            "SELECT bot_runs.id,bots.name,bot_runs.title,bot_runs.at,body,extra FROM bot_runs
             JOIN bots ON bots.id=bot
             WHERE card=?1 AND mark=?2 AND status='pending' AND archived=0 ORDER BY bot_runs.id DESC",
        )?
        .query_map([OPEN, TOLD], |r| {
            let extra = extra(r.get(5)?);
            let reminder = extra.reminds();
            let title = match r.get::<_, String>(4)?.lines().next() {
                Some(words) if reminder => words.to_owned(),
                _ if matches!(extra, Extra::Failed(Fix::Deferred)) => t("Deferred: {0}").replace("{0}", &short(&r.get::<_, String>(2)?)),
                _ => short(&r.get::<_, String>(2)?),
            };
            Ok(Waiting { id: r.get(0)?, bot: r.get(1)?, title, at: r.get::<_, i64>(3)? / 1000, reminder })
        })?
        .collect()
    };
    read().unwrap_or_default()
}

/// Closes the card of one report. The report stays new in Vestra Bot until it is opened.
pub fn close_waiting(db: &Connection, run: i64) -> Result<(), String> {
    db.execute("UPDATE bot_runs SET card=? WHERE id=?", [CLOSED, run])
        .map(|_| ())
        .map_err(err)
}

/// A title without the time at its end, which says nothing next to the time itself.
fn short(title: &str) -> String {
    title.rsplit_once(" · ").map_or(title, |(name, _)| name).to_owned()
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
    /// Whether the user has not opened it yet. Opening is enough; nothing has to be saved.
    pub fn waits(&self) -> bool {
        self.mark != SEEN && self.status == "pending"
    }

    /// A report the bot shows as new. A task reminder waits in the Notch and Today instead.
    pub fn unread(&self) -> bool {
        self.waits() && !self.extra.reminds()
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
    /// `quiet` takes them without words, for a user who is looking at the bot page. One that
    /// was started there by hand needs no card in the Notch either.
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
        let fresh: Vec<(String, String, bool)> = tx
            .prepare(
                "SELECT bots.name,bot_runs.title,body,extra FROM bot_runs JOIN bots ON bots.id=bot
                 WHERE mark=0 AND status='pending' AND archived=0 ORDER BY bot_runs.id",
            )
            .map_err(err)?
            .query_map([], |r| {
                let (bot, title): (String, String) = (r.get(0)?, r.get(1)?);
                let extra = extra(r.get(3)?);
                let reminder = extra.reminds();
                let title = if matches!(extra, Extra::Failed(Fix::Deferred)) { t("Deferred: {0}").replace("{0}", &short(&title)) } else { short(&title) };
                let name = if reminder { title } else { format!("{bot} · {title}") };
                Ok((name, r.get(2)?, reminder))
            })
            .map_err(err)?
            .collect::<rusqlite::Result<_>>()
            .map_err(err)?;
        tx.execute(
            "UPDATE bot_runs SET mark=?2, card=CASE WHEN card=?3 AND ?6 THEN ?4 ELSE ?5 END
             WHERE mark=?1 AND status='pending'",
            params![NEW, TOLD, HAND, CLOSED, OPEN, quiet],
        )
        .map_err(err)?;
        tx.commit().map_err(err)?;
        self.refresh(db)?;
        Ok(match fresh.as_slice() {
            _ if quiet => None,
            [] => None,
            [(name, body, _)] => Some((name.clone(), opening(body))),
            many => Some((
                match many.iter().filter(|(_, _, reminder)| !reminder).count() {
                    0 => t("Task reminder").to_owned(),
                    1 => t("1 new report in Vestra Bot").to_owned(),
                    n => t("{0} new reports in Vestra Bot").replace("{0}", &n.to_string()),
                },
                many.iter().map(|(name, ..)| name.as_str()).collect::<Vec<_>>().join("\n"),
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

    /// Marks every report of one bot as read. Those of other bots stay new, and so does a task
    /// reminder, which is not in that list.
    pub fn seen_all(&mut self, db: &mut Connection, bot: i64) -> Result<(), String> {
        db.execute("UPDATE bot_runs SET mark=?, card=? WHERE bot=? AND mark<>?
             AND coalesce(extra,'') NOT LIKE '{\"Reminder\"%'", [SEEN, CLOSED, bot, SEEN])
            .map_err(err)?;
        self.refresh(db)
    }

    /// How many reports of this bot the user has not opened.
    pub fn unread(&self, bot: i64) -> usize {
        self.runs.iter().filter(|run| run.bot == bot && run.unread()).count()
    }
}
