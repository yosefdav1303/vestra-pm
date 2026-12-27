use super::history::{self, Begin, Came};
use super::{Fleet, Job, Report, err, jobs::Trigger, t};
use crate::pages::assistant_web;
use chrono::{DateTime, Local};
use rusqlite::{Connection, TransactionBehavior, params};
use std::sync::mpsc::{Receiver, TryRecvError, channel};

const HOUR: i64 = 3_600_000;
const LEASE: i64 = 120_000;

type Snapshot = Result<(String, String), String>;

pub(super) struct Running {
    id: i64,
    lease: i64,
    rx: Receiver<Snapshot>,
}

impl Job {
    pub fn web_url(&self) -> Option<&str> {
        if let Trigger::Web(url) = &self.trigger {
            Some(url)
        } else {
            None
        }
    }
}

pub fn web_watch(words: &str, bot: i64) -> Option<Result<Job, String>> {
    let query = words.to_lowercase();
    let has = |phrases: &[&str]| phrases.iter().any(|p| query.contains(p));
    if !has(&[
        "monitor",
        "pantau",
        "watch ",
        "notify me",
        "kabari",
        "beri tahu",
        "beritahu",
    ]) || !has(&[
        "deadline",
        "due date",
        "tenggat",
        "batas waktu",
        "pendaftaran",
        "registrasi",
        "registration",
        "tanggal",
        "jatuh tempo",
    ]) || !has(&["http://", "https://", "website", "situs", "portal", "web "])
    {
        return None;
    }
    Some(
        assistant_web::watch_url(words)
            .map(|url| {
                let mut job = Job::new(bot, &url);
                job.trigger = Trigger::Web(url);
                job.web_postponed = has(&[
                    "diperpanjang",
                    "mundur",
                    "ditunda",
                    "extended",
                    "postponed",
                    "moves later",
                ]);
                job
            })
            .ok_or_else(|| t("Web monitoring needs a single public HTTPS link.").to_owned()),
    )
}

impl Fleet {
    pub fn web_busy(&self) -> bool {
        self.web.is_some()
    }

    pub fn retry_web(&mut self, db: &mut Connection, id: i64) -> Result<(), String> {
        if !self
            .jobs
            .iter()
            .any(|j| j.id == id && j.enabled && j.web_url().is_some())
        {
            return Err(t("Job not found").into());
        }
        if self.web.as_ref().is_none_or(|running| running.id != id) {
            db.execute("UPDATE bot_web_checks SET next=0 WHERE job=?", [id])
                .map_err(err)?;
        }
        Ok(())
    }

    pub(super) fn poll_web(&mut self, db: &mut Connection) -> Result<bool, String> {
        if let Some(running) = self.web.take() {
            let result = match running.rx.try_recv() {
                Ok(result) => result,
                Err(TryRecvError::Empty) => {
                    self.web = Some(running);
                    return Ok(false);
                }
                Err(TryRecvError::Disconnected) => {
                    Err(t("This source could not be checked.").into())
                }
            };
            return self.finish_web(db, running.id, running.lease, Local::now(), result);
        }
        if !self
            .jobs
            .iter()
            .any(|j| j.enabled && j.web_url().is_some() && super::scheduled(&self.bots, j)) {
            return Ok(false);
        }
        let now = Local::now().timestamp_millis();
        let lease = now + LEASE;
        let tx = db
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(err)?;
        let bots = Self::bots(&tx)?;
        for job in Job::read(&tx)?
            .into_iter()
            .filter(|j| j.enabled && super::scheduled(&bots, j))
        {
            let Some(url) = job.web_url() else { continue };
            if job.validate(&tx).is_err() {
                continue;
            }
            // The same workspace may be polled by another window or reopened after a crash.
            if tx
                .execute(
                    "INSERT INTO bot_web_checks(job,next) VALUES(?1,?2)
                ON CONFLICT(job) DO UPDATE SET next=?2 WHERE next<=?3",
                    params![job.id, lease, now],
                )
                .map_err(err)?
                == 0
            {
                continue;
            }
            tx.commit().map_err(err)?;
            let url = url.to_owned();
            let (reply, rx) = channel();
            std::thread::Builder::new()
                .name("deadline-watch".into())
                .spawn(move || {
                    let result = assistant_web::deadline(&url, job.web_date.as_deref())
                        .map(|d| (d.date, d.evidence));
                    let _ = reply.send(result);
                })
                .map_err(err)?;
            self.web = Some(Running {
                id: job.id,
                lease,
                rx,
            });
            return Ok(true);
        }
        Ok(false)
    }

    fn finish_web(
        &mut self,
        db: &mut Connection,
        id: i64,
        lease: i64,
        now: DateTime<Local>,
        result: Snapshot,
    ) -> Result<bool, String> {
        let tx = db
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(err)?;
        let Some(job) = Job::read(&tx)?
            .into_iter()
            .find(|j| j.id == id && j.enabled && j.web_url().is_some())
        else {
            return Ok(false);
        };
        if job.validate(&tx).is_err() {
            return Ok(false);
        }
        let next = now.timestamp_millis() + HOUR;
        if tx
            .execute(
                "UPDATE bot_web_checks SET next=?1,failed=?2 WHERE job=?3 AND next=?4",
                params![next, result.is_err(), id, lease],
            )
            .map_err(err)?
            == 0
        {
            return Ok(false);
        }
        let start = Begin { job: &job, period: None, hand: false, tries: 1, now };
        if let Err(why) = &result {
            history::repeat(&tx, &start, Came::Failed, why)?;
        }
        if let Ok((date, evidence)) = result {
            let mut told = None;
            if let Some(previous) = &job.web_date
                && previous != &date
                && (!job.web_postponed || previous < &date)
            {
                let old: String = tx
                    .query_row(
                        "SELECT evidence FROM bot_web_checks WHERE job=?",
                        [id],
                        |r| r.get(0),
                    )
                    .map_err(err)?;
                let body = format!(
                    "{}\n{previous} → {date}\n\n{old}\n\n{evidence}",
                    t("Changed since the last check")
                );
                told = Some(job.queue(
                    &tx,
                    now,
                    Report {
                        body,
                        tasks: Vec::new(),
                    },
                )?);
            }
            match (told, &job.web_date) {
                (Some(run), _) => history::note(&tx, &start, Came::Sent, "", Some(run))?,
                (None, None) => history::note(&tx, &start, Came::First, "", None)?,
                (None, Some(_)) => history::repeat(&tx, &start, Came::Quiet, "")?,
            }
            tx.execute(
                "UPDATE bot_web_checks SET day=?,evidence=? WHERE job=?",
                params![date, evidence, id],
            )
            .map_err(err)?;
            tx.execute(
                "UPDATE bot_jobs SET last=? WHERE id=?",
                params![now.timestamp_millis(), id],
            )
            .map_err(err)?;
        }
        tx.commit().map_err(err)?;
        self.refresh(db)?;
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failed_checks_keep_the_last_valid_source_and_only_a_change_notifies() {
        let mut db = vestra_core::open_database(":memory:".as_ref()).unwrap();
        let mut f = Fleet::load(&db).unwrap();
        let job = web_watch("Pantau tenggat pendaftaran di https://example.org/dates", 0)
            .unwrap()
            .unwrap();
        assert_eq!(job.web_url(), Some("https://example.org/dates"));
        assert!(
            web_watch(
                "Kabari kalau pendaftarannya diperpanjang lagi. https://example.org/dates",
                0
            )
            .unwrap()
            .unwrap()
            .web_postponed
        );
        assert!(
            web_watch("Monitor the deadline http://example.org/dates", 0)
                .unwrap()
                .is_err()
        );
        assert!(web_watch("When is the deadline for design?", 0).is_none());
        assert!(job.preview(&db).is_err());
        assert!(f.jobs.is_empty());
        let id = f.save_job(&mut db, &job).unwrap();
        for (step, result) in [
            Ok(("2026-05-10".into(), "First notice".into())),
            Err("Offline".into()),
            Ok(("2026-05-10".into(), "Amended notice".into())),
            Ok(("2026-05-15".into(), "New date".into())),
            Ok(("2026-05-15".into(), "Same date".into())),
        ]
        .into_iter()
        .enumerate()
        {
            db.execute(
                "INSERT INTO bot_web_checks(job,next) VALUES(?,10) ON CONFLICT(job) DO UPDATE SET next=10",
                [id],
            )
            .unwrap();
            assert!(f.finish_web(&mut db, id, 10, Local::now(), result).unwrap());
            f = Fleet::load(&db).unwrap();
            assert_eq!(f.jobs[0].web_error, step == 1);
            assert_eq!(f.runs.len(), usize::from(step >= 3));
        }
        let body = &f.runs[0].body;
        assert!(
            body.contains("2026-05-10 → 2026-05-15")
                && body.contains("Amended notice")
                && body.contains("New date")
        );
        f.enable_job(&mut db, id, false).unwrap();
        assert!(
            !f.finish_web(
                &mut db,
                id,
                10,
                Local::now(),
                Ok(("2030-01-01".into(), String::new()))
            )
            .unwrap()
        );
        assert_eq!(f.runs.len(), 1);
    }
}
