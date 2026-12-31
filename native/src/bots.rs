use crate::i18n::t;
#[cfg(test)]
use chrono::TimeZone;
use chrono::{DateTime, Local, NaiveDate};
use rusqlite::{Connection, TransactionBehavior, params};

mod edits;
pub mod hunt;
pub mod hunt_words;
mod gather;
pub mod history;
mod jobs;
pub(crate) use jobs::workflow_period;
mod language;
pub mod learn;
pub mod left_behind;
mod lessons;
mod news;
pub mod orders;
pub(crate) mod color;
mod profile;
mod reports;
pub mod events;
pub mod routine;
pub mod routine_models;
mod routine_words;
mod skills;
mod managed_skills;
mod skill_uses;
pub mod skill_files;
pub mod skill_review;
pub mod skill_routine;
pub mod skill_permission;
pub mod skill_active_retest;
pub mod control;
pub mod local_fixture;
mod timing;
mod web;
pub use edits::Impact;
pub use jobs::{Job, day_words};
pub(crate) use jobs::{clock_text, day_names};
pub use language::parse_at;
#[cfg(test)]
pub use language::parse;
#[cfg(test)]
pub use skills::tests::stored as stored_skill;
pub use lessons::Correction;
pub use left_behind::{Reason, Reminder, Wish, wish};
pub use news::{Extra, Fix, Pick, close_waiting, waiting};
pub use profile::{Animal, Builtin, ModelRef, Motion};
pub use reports::Report;
pub use routine_words::{needs, points_back, retimed, terms, wanted};
pub use skills::{Origin, Procedure, Skill};
pub use skill_uses::{UseTicket,Rollback,Performance};
pub use web::web_watch;
#[cfg(test)]
#[path = "bots/tests.rs"]
mod v2_tests;

#[derive(Clone)]
pub struct Bot {
    /// `None` until the user picks one; local work needs no model.
    pub model: Option<ModelRef>,
    pub animal: Animal,
    pub motion: Motion,
    /// Built-in abilities the user turned off.
    pub off: Vec<Builtin>,
    /// The bot's own colour; `None` keeps the animal's colour.
    pub color: Option<[u8; 3]>,
    pub id: i64,
    pub project: Option<i64>,
    pub name: String,
    pub instructions: String,
    pub daily: bool,
    pub hour: u32,
    pub watch: bool,
}

#[derive(Clone)]
pub struct Run {
    pub id: i64,
    pub bot: i64,
    pub title: String,
    pub body: String,
    pub at: i64,
    pub status: String,
    pub job: Option<i64>,
    pub note: Option<i64>,
    pub follow_up: Option<i64>,
    pub tasks: Vec<i64>,
    pub extra: Extra,
    mark: i64,
    pub project: Option<i64>,
}

#[derive(Default)]
pub struct Fleet {
    pub bots: Vec<Bot>,
    pub runs: Vec<Run>,
    pub jobs: Vec<Job>,
    pub reminders: Vec<Reminder>,
    snoozes: Vec<(i64, i64, NaiveDate)>,
    states: Vec<routine::State>,
    /// The latest runs of every bot, newest first, also those without a report.
    pub executions: Vec<history::Execution>,
    opened: NaiveDate,
    web: Option<web::Running>,
}

/// The job's bot still runs schedules, and checks the web if the job needs that.
fn scheduled(bots: &[Bot], job: &Job) -> bool {
    let off = |what| bots.iter().any(|b| b.id == job.bot && b.off.contains(&what));
    let web = job.web_url().is_some() || job.searches();
    !off(Builtin::Schedules) && !(web && off(Builtin::Web))
}

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

impl Fleet {
    pub fn load(db: &Connection) -> Result<Self, String> {
        let tx = db.unchecked_transaction().map_err(err)?;
        let db = &*tx;
        db.execute_batch(
            "CREATE TABLE IF NOT EXISTS bots (
                id INTEGER PRIMARY KEY, name TEXT NOT NULL, instructions TEXT NOT NULL,
                daily INTEGER DEFAULT 0, hour INTEGER DEFAULT 9, watch INTEGER DEFAULT 0, last_day TEXT
             );
             CREATE UNIQUE INDEX IF NOT EXISTS bot_names ON bots(name COLLATE NOCASE);
             INSERT OR IGNORE INTO bots(id,name,instructions) VALUES(0,'Vestra','');
             CREATE TABLE IF NOT EXISTS bot_runs (
                id INTEGER PRIMARY KEY AUTOINCREMENT, bot INTEGER NOT NULL REFERENCES bots(id),
                title TEXT NOT NULL, body TEXT NOT NULL, at INTEGER NOT NULL, status TEXT DEFAULT 'pending'
             );
             CREATE INDEX IF NOT EXISTS bot_history ON bot_runs(bot,id);
             CREATE TABLE IF NOT EXISTS bot_deadlines (
                bot INTEGER NOT NULL REFERENCES bots(id), task INTEGER NOT NULL, due INTEGER NOT NULL,
                title TEXT NOT NULL, PRIMARY KEY(bot,task)
             );
             CREATE TABLE IF NOT EXISTS bot_job_deadlines (
                job INTEGER NOT NULL, task INTEGER NOT NULL, due INTEGER NOT NULL,
                title TEXT NOT NULL, PRIMARY KEY(job,task)
             );
             CREATE TABLE IF NOT EXISTS bot_jobs (
                id INTEGER PRIMARY KEY AUTOINCREMENT, bot INTEGER NOT NULL REFERENCES bots(id),
                config TEXT NOT NULL, identity TEXT NOT NULL, enabled INTEGER NOT NULL,
                last INTEGER, period TEXT, UNIQUE(bot, identity)
             );
             CREATE TABLE IF NOT EXISTS bot_web_checks (
                job INTEGER PRIMARY KEY REFERENCES bot_jobs(id) ON DELETE CASCADE,
                day TEXT, evidence TEXT, next INTEGER NOT NULL DEFAULT 0,
                failed INTEGER NOT NULL DEFAULT 0
             );"
        ).map_err(err)?;
        if !db
            .query_row(
                "SELECT EXISTS (SELECT 1 FROM pragma_table_info('bots') WHERE name='project')",
                [],
                |r| r.get::<_, bool>(0),
            )
            .map_err(err)?
        {
            db.execute_batch("ALTER TABLE bots ADD COLUMN project INTEGER; ALTER TABLE bots ADD COLUMN archived INTEGER NOT NULL DEFAULT 0;").map_err(err)?;
        }
        db.execute_batch("CREATE TABLE IF NOT EXISTS bot_identity_watermark (singleton INTEGER PRIMARY KEY CHECK(singleton=1), high INTEGER NOT NULL CHECK(high>=0));
            INSERT OR IGNORE INTO bot_identity_watermark(singleton,high) SELECT 1,MAX(0,COALESCE(MAX(id),0)) FROM bots;").map_err(err)?;
        profile::migrate(db)?;
        skills::migrate(db)?;
        lessons::migrate(db)?;
        managed_skills::migrate(db)?;
        skill_review::migrate(db)?;
        skill_routine::migrate(db)?;
        skill_permission::migrate(db)?;
        skill_uses::migrate(db)?;
        skill_active_retest::migrate(db)?;
        control::migrate(db)?;
        local_fixture::migrate(db)?;
        let migrated: bool = db
            .query_row(
                "SELECT EXISTS (SELECT 1 FROM pragma_table_info('bot_runs') WHERE name='sources')",
                [],
                |r| r.get(0),
            )
            .map_err(err)?;
        if !migrated {
            db.execute_batch(
                "ALTER TABLE bot_runs ADD COLUMN sources TEXT NOT NULL DEFAULT '[]';
                ALTER TABLE bot_runs ADD COLUMN job INTEGER;
                ALTER TABLE bot_runs ADD COLUMN note INTEGER;
                ALTER TABLE bot_runs ADD COLUMN follow_up INTEGER;
                ALTER TABLE bot_runs ADD COLUMN project INTEGER;",
            )
            .map_err(err)?;
            for bot in Self::bots(db)? {
                if bot.daily {
                    let job = Job::legacy(bot.id, Some(bot.hour))?;
                    let id = job.persist(db)?;
                    db.execute("UPDATE bot_jobs SET period=(SELECT last_day FROM bots WHERE id=?) WHERE id=?",params![bot.id,id]).map_err(err)?;
                }
                if bot.watch {
                    let mut job = Job::legacy(bot.id, None)?;
                    job.id = job.persist(db)?;
                    let copied: i64 = db
                        .query_row(
                            "SELECT COUNT(*) FROM bot_deadlines WHERE bot=?",
                            [bot.id],
                            |r| r.get(0),
                        )
                        .map_err(err)?;
                    if copied > 0 {
                        db.execute("DELETE FROM bot_job_deadlines WHERE job=?", [job.id])
                            .map_err(err)?;
                        db.execute("INSERT INTO bot_job_deadlines(job,task,due,title) SELECT ?,task,due,title FROM bot_deadlines WHERE bot=?",params![job.id,bot.id]).map_err(err)?;
                    } else if job.baseline(db)? > 0 {
                        job.queue(
                            db,
                            Local::now(),
                            Report {
                                body: t("Monitoring restarted with the current due dates.").into(),
                                tasks: Vec::new(),
                            },
                        )?;
                    }
                }
            }
        }
        news::migrate(db)?;
        left_behind::migrate(db)?;
        routine::migrate(db)?;
        history::migrate(db)?;
        hunt::migrate(db)?;
        events::migrate(db)?;
        routine_models::migrate(db)?;
        let mut fleet = Self::default();
        fleet.interacted();
        fleet.refresh(db)?;
        tx.commit().map_err(err)?;
        Ok(fleet)
    }

    pub fn interacted(&mut self) {
        self.opened = Local::now().date_naive();
    }

    /// Jobs set for "when you first open Vestra" wait for the main window, not the tray.
    pub fn in_background(&mut self) {
        self.opened = NaiveDate::default();
    }

    fn bots(db: &Connection) -> Result<Vec<Bot>, String> {
        db.prepare("SELECT id,name,instructions,daily,hour,watch,project,model,animal,motion,builtins_off,color FROM bots WHERE archived=0 ORDER BY id").map_err(err)?
            .query_map([], |r| {
                let id = r.get(0)?;
                let (animal, motion) = profile::look(id, r.get(8)?, r.get(9)?);
                Ok(Bot {
                    id,
                    model: profile::model(r.get(7)?),
                    animal,
                    motion,
                    off: profile::off(r.get(10)?),
                    color: color::stored(r.get(11)?),
                    name: r.get(1)?,
                    instructions: r.get(2)?,
                    daily: r.get(3)?,
                    hour: r.get(4)?,
                    watch: r.get(5)?,
                    project:r.get(6)?,
                })
            }).map_err(err)?
            .collect::<rusqlite::Result<_>>().map_err(err)
    }

    pub fn report(&self, db: &Connection, id: i64) -> Option<Run> {
        let mut run = self.runs.iter().find(|r| r.id == id)?.clone();
        if run.body.is_empty() {
            let (body, sources, extra) = db.query_row(
                "SELECT body,sources,extra FROM bot_runs WHERE id=? AND bot=?",
                params![id, run.bot],
                |row| Ok((row.get(0)?, row.get::<_, String>(1)?, row.get(2)?)),
            ).ok()?;
            run.body = body;
            run.tasks = serde_json::from_str(&sources).unwrap_or_default();
            run.extra = news::extra(extra);
        }
        Some(run)
    }

    fn refresh(&mut self, db: &Connection) -> Result<(), String> {
        let bots = Self::bots(db)?;
        let jobs = Job::read(db)?;
        let runs=db.prepare("WITH recent AS (
            SELECT id FROM bot_runs WHERE bot IN (SELECT id FROM bots WHERE archived=0)
            ORDER BY id DESC LIMIT 50
        )
        SELECT id,bot,title,CASE WHEN id IN recent THEN body ELSE '' END,
               at,status,job,note,follow_up,CASE WHEN id IN recent THEN sources ELSE '[]' END,
               project,mark,extra
        FROM bot_runs WHERE bot IN (SELECT id FROM bots WHERE archived=0) ORDER BY id DESC").map_err(err)?
        .query_map([],|r| {
            let sources:String=r.get(9)?;
            Ok(Run {
                id:r.get(0)?,bot:r.get(1)?,title:r.get(2)?,body:r.get(3)?,at:r.get(4)?,status:r.get(5)?,
                job:r.get(6)?,note:r.get(7)?,follow_up:r.get(8)?,
                tasks:serde_json::from_str(&sources).unwrap_or_default(),project:r.get(10)?,
                mark:r.get(11)?,extra:news::extra(r.get(12)?),
            })
        }).map_err(err)?.collect::<rusqlite::Result<_>>().map_err(err)?;
        self.reminders = left_behind::read(db)?;
        self.snoozes = Self::read_snoozes(db)?;
        self.states = routine::read(db)?;
        self.executions = history::recent(db)?;
        (self.bots, self.jobs, self.runs) = (bots, jobs, runs);
        Ok(())
    }

    #[cfg(test)]
    pub fn add(
        &mut self,
        db: &mut Connection,
        name: String,
        instructions: String,
    ) -> Result<i64, String> {
        self.add_scoped(db, name, instructions, None)
    }

    #[cfg(test)]
    pub fn add_scoped(
        &mut self,
        db: &mut Connection,
        name: String,
        instructions: String,
        project: Option<i64>,
    ) -> Result<i64, String> {
        self.add_scoped_with_floor(db, name, instructions, project, 0)
    }

    /// A bot's ID is also its on-disk ownership boundary; never recycle IDs.
    /// Actual workspace callers reserve all historical numeric directories too.
    pub fn add_scoped_with_floor(
        &mut self,
        db: &mut Connection,
        name: String,
        instructions: String,
        project: Option<i64>,
        disk_floor: i64,
    ) -> Result<i64, String> {
        if let Some(id) = project
            && !db
                .query_row(
                    "SELECT EXISTS (SELECT 1 FROM projects WHERE id=?)",
                    [id],
                    |r| r.get::<_, bool>(0),
                )
                .map_err(err)?
        {
            return Err(t("This source is no longer available.").into());
        }
        if name.trim().is_empty() {
            return Err(t("Enter a bot name.").into());
        }
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate).map_err(err)?;
        let high: i64 = tx.query_row(
            "SELECT MAX(high,COALESCE((SELECT MAX(id) FROM bots),0),?1) FROM bot_identity_watermark WHERE singleton=1",
            [disk_floor.max(0)], |r|r.get(0)
        ).map_err(err)?;
        let id = high.checked_add(1).ok_or_else(|| t("No unused bot identity is available.").to_owned())?;
        let inserted = tx.execute(
            "INSERT INTO bots(id,name,instructions,project) VALUES(?1,?2,?3,?4) ON CONFLICT(name) DO NOTHING",
            params![id,name.trim(),instructions.trim(),project]
        ).map_err(err)?;
        if inserted == 0 {
            return Err(t("Bot name already in use.").into());
        }
        tx.execute("UPDATE bot_identity_watermark SET high=?1 WHERE singleton=1",[id]).map_err(err)?;
        tx.commit().map_err(err)?;
        self.refresh(db)?;
        Ok(id)
    }

    pub fn edit_bot(
        &mut self,
        db: &mut Connection,
        id: i64,
        name: String,
        instructions: String,
    ) -> Result<(), String> {
        if name.trim().is_empty() {
            return Err(t("Enter a bot name.").into());
        }
        if id == 0 && self.bots.iter().any(|b| b.id == 0 && b.name != name.trim()) {
            return Err(t("Vestra keeps its name.").into());
        }
        if db.execute("UPDATE OR IGNORE bots SET name=?,instructions=? WHERE id=? AND archived=0",params![name.trim(),instructions.trim(),id]).map_err(err)?==0 {
            return Err(t("Bot name already in use.").into());
        }
        self.refresh(db)
    }

    pub fn pause_all(&mut self, db: &mut Connection, id: i64) -> Result<(), String> {
        let tx = db.transaction().map_err(err)?;
        tx.execute(
            "UPDATE bot_jobs SET enabled=0 WHERE bot=? AND enabled=1",
            [id],
        )
        .map_err(err)?;
        tx.execute(
            "DELETE FROM bot_web_checks WHERE job IN (SELECT id FROM bot_jobs WHERE bot=?)",
            [id],
        )
        .map_err(err)?;
        tx.commit().map_err(err)?;
        self.refresh(db)
    }

    /// Deletes a bot with everything that is only its own: chats, memory, routines and reports.
    /// Tasks and notes it made belong to the user and stay.
    pub fn delete_bot(&mut self, db: &mut Connection, id: i64) -> Result<(), String> {
        if id == 0 {
            return Err(t("Bot not found").into());
        }
        let tx = db.transaction().map_err(err)?;
        // Keep the ID reserved even after the row is removed.
        tx.execute("UPDATE bot_identity_watermark SET high=MAX(high,COALESCE((SELECT id FROM bots WHERE id=?1),0)) WHERE singleton=1",[id]).map_err(err)?;
        // Do not retain private per-routine settings, event data or attempts after explicit bot deletion.
        let jobs={
            let mut read=tx.prepare("SELECT id FROM bot_jobs WHERE bot=?").map_err(err)?;
            let rows=read.query_map([id],|row|row.get::<_,i64>(0)).map_err(err)?;
            rows.collect::<rusqlite::Result<Vec<_>>>().map_err(err)?
        };
        for job in jobs{
            events::forget(&tx,job)?;
            routine_models::forget(&tx,job)?;
        }
        for sql in [
            "DELETE FROM bot_web_checks WHERE job IN (SELECT id FROM bot_jobs WHERE bot=?1)",
            "DELETE FROM bot_asks WHERE job IN (SELECT id FROM bot_jobs WHERE bot=?1)",
            "DELETE FROM bot_job_deadlines WHERE job IN (SELECT id FROM bot_jobs WHERE bot=?1)",
            "DELETE FROM bot_executions WHERE bot=?1",
            "DELETE FROM bot_runs WHERE bot=?1",
            "DELETE FROM bot_deadlines WHERE bot=?1",
            "DELETE FROM bot_jobs WHERE bot=?1",
            "DELETE FROM bot_reminders WHERE bot=?1",
            "DELETE FROM bot_reminded WHERE bot=?1",
            "DELETE FROM bot_skill_review_candidates WHERE bot=?1",
            "DELETE FROM bot_skill_rollback_pending WHERE bot=?1",
            "DELETE FROM bot_skill_uses WHERE bot=?1",
            "DELETE FROM bot_skill_review_activations WHERE bot=?1",
            "DELETE FROM bot_skill_file_journal WHERE bot=?1",
            "DELETE FROM bot_skill_file_versions WHERE skill IN (SELECT id FROM bot_skills WHERE bot=?1)",
            "DELETE FROM bot_skill_file_heads WHERE bot=?1",
            "DELETE FROM bot_skill_changelog WHERE skill IN (SELECT id FROM bot_skills WHERE bot=?1)",
            "DELETE FROM bot_skill_versions WHERE skill IN (SELECT id FROM bot_skills WHERE bot=?1)",
            "DELETE FROM bot_skill_rejections WHERE bot=?1",
            "DELETE FROM bot_skills WHERE bot=?1",
            "DELETE FROM bot_skill_review_evidence WHERE bot=?1",
            "DELETE FROM bot_corrections WHERE bot=?1",
            "DELETE FROM bot_lessons WHERE bot=?1",
            // Old settings are deleted even though the identity is no longer recycled.
            "DELETE FROM settings WHERE key GLOB '*.bot.' || ?1",
            "DELETE FROM bots WHERE id=?1",
        ] {
            tx.execute(sql, [id]).map_err(err)?;
        }
        tx.commit().map_err(err)?;
        self.refresh(db)
    }

    pub fn configure(
        &mut self,
        db: &mut Connection,
        id: i64,
        daily: bool,
        hour: u32,
        watch: bool,
    ) -> Result<(), String> {
        let tx = db.transaction().map_err(err)?;
        let old = self
            .bots
            .iter()
            .find(|b| b.id == id)
            .ok_or_else(|| t("Bot not found").to_owned())?;
        for (mut legacy, enabled, changed) in [
            (
                Job::legacy(id, Some(hour))?,
                daily,
                old.daily != daily || old.hour != hour,
            ),
            (Job::legacy(id, None)?, watch, old.watch != watch),
        ] {
            if !changed {
                continue;
            }
            if let Some(job) = self
                .jobs
                .iter()
                .find(|j| j.bot == id && j.legacy && j.monitoring() == legacy.monitoring())
            {
                legacy.id = job.id;
            }
            if enabled || legacy.id != 0 {
                legacy.enabled = enabled;
                legacy.id = legacy.persist(&tx)?;
                if legacy.monitoring() {
                    legacy.baseline(&tx)?;
                }
            }
        }
        tx.execute(
            "UPDATE bots SET daily=?2,hour=?3,watch=?4 WHERE id=?1",
            params![id, daily, hour, watch],
        )
        .map_err(err)?;
        tx.commit().map_err(err)?;
        self.refresh(db)
    }

    pub fn identical_job(&self, job: &Job) -> Option<&Job> {
        if job.immediate() {
            return None;
        }
        let key = job.identity().ok()?;
        self.jobs
            .iter()
            .find(|j| j.bot == job.bot && j.id != job.id && j.identity().is_ok_and(|k| k == key))
    }

    pub fn save_job(&mut self, db: &mut Connection, job: &Job) -> Result<i64, String> {
        if job.immediate() {
            return Err(t("Choose when to run this job.").into());
        }
        let tx = db
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(err)?;
        job.validate(&tx)?;
        let id = job.persist(&tx)?;
        routine::restart(&tx, job, id)?;
        tx.commit().map_err(err)?;
        self.refresh(db)?;
        Ok(id)
    }

    pub fn enable_job(
        &mut self,
        db: &mut Connection,
        id: i64,
        enabled: bool,
    ) -> Result<(), String> {
        let tx = db
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(err)?;
        let mut job = Job::read(&tx)?
            .into_iter()
            .find(|j| j.id == id)
            .ok_or_else(|| t("Job not found").to_owned())?;
        if job.enabled != enabled {
            if enabled {
                if job.completed_once() {
                    return Err(t("Completed").to_owned());
                }
                job.validate(&tx)?;
                if job.ask().is_some() {
                    job.approve(Local::now());
                }
                job.resumed = Some(job.local(Local::now()).date().to_string());
                routine::restart(&tx, &job, id)?;
            }
            job.enabled = enabled;
            job.persist(&tx)?;
            if job.web_url().is_some() {
                tx.execute("DELETE FROM bot_web_checks WHERE job=?", [id])
                    .map_err(err)?;
            } else if job.monitoring() {
                job.baseline(&tx)?;
            }
        }
        tx.commit().map_err(err)?;
        self.refresh(db)
    }

    pub fn delete_job(&mut self, db: &mut Connection, id: i64) -> Result<(), String> {
        let tx = db.transaction().map_err(err)?;
        tx.execute("DELETE FROM bot_job_deadlines WHERE job=?", [id])
            .map_err(err)?;
        tx.execute("DELETE FROM bot_asks WHERE job=?", [id])
            .map_err(err)?;
        history::forget(&tx, id)?;
        routine_models::forget(&tx, id)?;
        events::forget(&tx,id)?;
        hunt::forget(&tx, id)?;
        tx.execute("DELETE FROM bot_jobs WHERE id=?", [id])
            .map_err(err)?;
        tx.commit().map_err(err)?;
        self.refresh(db)
    }

    pub fn run_now(&mut self, db: &mut Connection, id: i64) -> Result<(), String> {
        self.run_job(db, &Job::legacy(id, Some(9))?).map(|_| ())
    }

    pub fn run_job(&mut self, db: &mut Connection, job: &Job) -> Result<i64, String> {
        let tx = db.transaction().map_err(err)?;
        let now = Local::now();
        job.validate(&tx)?;
        let id = job.queue(&tx, now, job.report(&tx, now)?)?;
        news::by_hand(&tx, id)?;
        // A daily review asked for on the spot belongs to no saved job.
        if job.id > 0 {
            let start = history::Begin { job, period: None, hand: true, tries: 1, now };
            history::note(&tx, &start, history::Came::Sent, "", Some(id))?;
        }
        tx.commit().map_err(err)?;
        self.refresh(db)?;
        Ok(id)
    }

    pub fn resolve(&mut self, db: &mut Connection, run_id: i64, save: bool) -> Result<(), String> {
        let tx = db.transaction().map_err(err)?;
        let status = if save { "saved" } else { "dismissed" };
        if tx
            .execute(
                "UPDATE bot_runs SET status=?2 WHERE id=?1 AND status='pending'",
                params![run_id, status],
            )
            .map_err(err)?
            == 0
        {
            return Err(t("This report was already reviewed.").into());
        }
        if save {
            let (title,body,project)=tx.query_row("SELECT bots.name || ' · ' || title,body,bot_runs.project FROM bot_runs JOIN bots ON bots.id=bot_runs.bot WHERE bot_runs.id=?",
                [run_id],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?))).map_err(err)?;
            let note = vestra_core::create_note(
                &tx,
                title,
                "Inbox".into(),
                String::new(),
                body,
                None,
                project,
            )?;
            tx.execute(
                "UPDATE bot_runs SET note=? WHERE id=?",
                params![note.id, run_id],
            )
            .map_err(err)?;
        }
        tx.commit().map_err(err)?;
        self.refresh(db)
    }

    /// Whether anything of a bot can still happen by itself.
    pub fn active(&self) -> bool {
        self.jobs.iter().any(|job| job.enabled) || self.reminders.iter().any(|held| held.enabled)
    }

    pub fn tick(&mut self, db: &mut Connection) -> Result<bool, String> {
        let local = self.tick_at(db, Local::now())?;
        Ok(self.poll_web(db)? || local)
    }

    fn tick_at(&mut self, db: &mut Connection, now: DateTime<Local>) -> Result<bool, String> {
        let mut changed = false;
        // The reminder alone must not take the write lock on every check.
        if self.jobs.iter().any(|j| j.enabled) {
            let tx = db
                .transaction_with_behavior(TransactionBehavior::Immediate)
                .map_err(err)?;
            let bots = Self::bots(&tx)?;
            for job in Job::read(&tx)?
                .into_iter()
                .filter(|j| {
                    j.enabled && j.web_url().is_none() && j.ask().is_none() && scheduled(&bots, j)
                })
            {
                changed |= job.check(&tx, now, self.opened)?;
            }
            tx.commit().map_err(err)?;
        }
        if changed {
            self.refresh(db)?;
        }
        Ok(self.remind_at(db, now)? || changed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(day: u32, hour: u32) -> DateTime<Local> {
        Local.with_ymd_and_hms(2026, 6, day, hour, 0, 0).unwrap()
    }

    #[test]
    fn unreviewed_v1_reports_survive_new_reports() {
        let mut db = vestra_core::open_database(":memory:".as_ref()).unwrap();
        let mut fleet = Fleet::load(&db).unwrap();
        fleet.run_now(&mut db, 0).unwrap();
        let first = fleet.runs[0].id;
        for _ in 0..50 {
            fleet.run_now(&mut db, 0).unwrap();
        }
        fleet.resolve(&mut db, first, true).unwrap();
    }

    #[test]
    fn daily_catches_up_once_across_restarts() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.db");
        let mut db = vestra_core::open_database(&path).unwrap();
        let mut fleet = Fleet::load(&db).unwrap();
        assert_eq!(fleet.bots[0].id, 0);
        assert!(
            fleet
                .add(&mut db, " vestra ".into(), String::new())
                .is_err()
        );
        assert!(fleet.runs.is_empty());
        let id = fleet
            .add(&mut db, "Review".into(), "Summarize".into())
            .unwrap();
        fleet.configure(&mut db, id, true, 9, false).unwrap();
        assert!(!fleet.tick_at(&mut db, at(2, 8)).unwrap());
        drop(db);
        let mut db = vestra_core::open_database(&path).unwrap();
        let mut fleet = Fleet::load(&db).unwrap();
        assert_eq!(fleet.bots[1].instructions, "Summarize");
        db.execute(
            "INSERT INTO tasks(title,due_date,created_at,updated_at,status) VALUES
            ('Late',?1,0,0,'backlog'),('Today',?2,0,0,'backlog'),('Future',?3,0,0,'backlog'),
            ('Closed',?1,0,0,'done'),('Cancelled',?1,0,0,'cancelled')",
            params![
                at(1, 12).timestamp(),
                at(2, 12).timestamp(),
                at(3, 12).timestamp()
            ],
        )
        .unwrap();
        assert!(fleet.tick_at(&mut db, at(2, 12)).unwrap());
        let run = &fleet.runs[0];
        assert_eq!(run.bot, id);
        assert!(run.body.contains("Late") && run.body.contains("Today"));
        assert!(
            !run.body.contains("Future")
                && !run.body.contains("Closed")
                && !run.body.contains("Cancelled")
        );
        let mut fleet = Fleet::load(&db).unwrap();
        assert!(!fleet.tick_at(&mut db, at(2, 15)).unwrap());
        assert!(fleet.tick_at(&mut db, at(3, 9)).unwrap());
        fleet.configure(&mut db, id, false, 9, false).unwrap();
        assert!(!fleet.tick_at(&mut db, at(4, 9)).unwrap());
        assert_eq!(fleet.runs.len(), 2);
    }

    #[test]
    fn watch_tracks_open_deadlines_and_skips_paused_changes() {
        let mut db = vestra_core::open_database(":memory:".as_ref()).unwrap();
        let mut fleet = Fleet::load(&db).unwrap();
        fleet.configure(&mut db, 0, false, 9, true).unwrap();
        db.execute(
            "INSERT INTO tasks(title,due_date,created_at,updated_at) VALUES('Ship',?1,0,0)",
            [at(2, 12).timestamp()],
        )
        .unwrap();
        assert!(fleet.tick(&mut db).unwrap());
        let mut fleet = Fleet::load(&db).unwrap();
        assert!(!fleet.tick(&mut db).unwrap());
        db.execute(
            "UPDATE tasks SET due_date=?1 WHERE title='Ship'",
            [at(3, 12).timestamp()],
        )
        .unwrap();
        fleet.configure(&mut db, 0, false, 10, true).unwrap();
        assert!(fleet.tick(&mut db).unwrap());
        assert!(
            fleet.runs[0]
                .body
                .contains("2026-06-02 12:00 → 2026-06-03 12:00")
        );
        fleet.configure(&mut db, 0, false, 9, false).unwrap();
        db.execute(
            "UPDATE tasks SET due_date=?1 WHERE title='Ship'",
            [at(4, 12).timestamp()],
        )
        .unwrap();
        assert!(!fleet.tick(&mut db).unwrap());
        fleet.configure(&mut db, 0, false, 9, true).unwrap();
        assert!(!fleet.tick(&mut db).unwrap());
        db.execute("UPDATE tasks SET due_date=NULL WHERE title='Ship'", [])
            .unwrap();
        assert!(fleet.tick(&mut db).unwrap());
        assert!(!fleet.tick(&mut db).unwrap());
        assert_eq!(fleet.runs.len(), 3);
    }

    #[test]
    fn approval_and_note_commit_together_once() {
        let mut db = vestra_core::open_database(":memory:".as_ref()).unwrap();
        let mut fleet = Fleet::load(&db).unwrap();
        fleet.run_now(&mut db, 0).unwrap();
        let id = fleet.runs[0].id;
        db.execute_batch("CREATE TRIGGER block_save BEFORE INSERT ON notes BEGIN SELECT RAISE(ABORT,'read only'); END;").unwrap();
        assert!(fleet.resolve(&mut db, id, true).is_err());
        db.execute_batch("DROP TRIGGER block_save").unwrap();
        let mut fleet = Fleet::load(&db).unwrap();
        assert_eq!(fleet.runs[0].status, "pending");
        fleet.resolve(&mut db, id, true).unwrap();
        assert_eq!(fleet.runs[0].status, "saved");
        assert!(fleet.resolve(&mut db, id, true).is_err());
        fleet.run_now(&mut db, 0).unwrap();
        let second = fleet.runs[0].id;
        fleet.resolve(&mut db, second, false).unwrap();
        assert_eq!(fleet.runs[0].status, "dismissed");
        assert!(fleet.resolve(&mut db, second, true).is_err());
        let notes: i64 = db
            .query_row(
                "SELECT COUNT(*) FROM notes WHERE title LIKE 'Vestra · %'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(notes, 1);
    }
}

