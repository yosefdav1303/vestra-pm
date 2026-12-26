use super::{
    Job, err,
    jobs::{Output, Trigger},
};
use chrono::{DateTime, Local, TimeZone, Timelike};
use rusqlite::{Connection, params};

#[derive(Clone, Debug)]
pub struct Report {
    pub body: String,
    pub tasks: Vec<i64>,
}

/// Most tasks a report lists under one heading.
const SECTION: usize = 30;

const OPEN: &str = "SELECT id,substr(title,1,160) title,due_date,priority FROM tasks
      WHERE deleted_at IS NULL AND status NOT IN ('done','cancelled')
      AND (?1 IS NULL OR project_id=?1) AND (?2 IS NULL OR id=?2)
      AND (?3 IS NULL OR priority=?3)";

impl Job {
    fn time(&self, stamp: Option<i64>) -> String {
        stamp
            .and_then(|v| Local.timestamp_opt(v, 0).single())
            .map(|d| self.local(d).format("%Y-%m-%d %H:%M").to_string())
            .unwrap_or_else(|| self.label("No due date").to_owned())
    }

    pub fn preview(&self, db: &Connection) -> Result<Report, String> {
        self.preview_at(db, Local::now())
    }

    pub fn preview_at(&self, db: &Connection, now: DateTime<Local>) -> Result<Report, String> {
        self.validate(db)?;
        self.report(db, now)
    }

    pub(super) fn report(&self, db: &Connection, now: DateTime<Local>) -> Result<Report, String> {
        if self.web_url().is_some() {
            return Err(self.label("Start monitoring").into());
        }
        if self.ask().is_some() {
            return Err(self.label("Only the bot’s model can answer this routine.").into());
        }
        let day = self.local(now).date();
        if self.output == Output::Weekly && !self.monitoring() {
            let project = self
                .project
                .ok_or_else(|| self.label("This source is no longer available.").to_owned())?;
            let say = |source: &'static str| self.label(source);
            let (body, tasks) =
                crate::pages::bot_actions::scheduled_digest(db, project, day, &say)?;
            return Ok(Report { body, tasks });
        }
        let mut q=db.prepare(&format!("{OPEN} ORDER BY due_date IS NULL, due_date,
             CASE priority WHEN 'urgent' THEN 0 WHEN 'high' THEN 1 WHEN 'medium' THEN 2 ELSE 3 END,id")).map_err(err)?;
        let mut rows = q
            .query(params![self.project, self.task, self.priority])
            .map_err(err)?;
        let mut tasks = Vec::new();
        let mut lines = Vec::new();
        let mut total = 0;
        let mut sections = [0; 3];
        let top = self.output == Output::Priorities && !self.monitoring();
        while let Some(r) = rows.next().map_err(err)? {
            let stamp: Option<i64> = r.get(2).map_err(err)?;
            let due = stamp
                .and_then(|v| Local.timestamp_opt(v, 0).single())
                .map(|d| self.local(d));
            let title: String = r.get(1).map_err(err)?;
            if !self.filter.is_empty() && !title.to_lowercase().contains(&self.filter) {
                continue;
            }
            let include = if self.monitoring() {
                due.is_some()
            } else {
                match &self.output {
                    Output::Priorities | Output::Weekly | Output::Ask(_) => true,
                    Output::Brief => due.is_some_and(|d| d.date() <= day),
                    Output::Overdue => due.is_some_and(|d| d.date() < day),
                    Output::Due(date, minute) => due.is_some_and(|d| {
                        d.date().to_string() == *date
                            && minute.is_none_or(|m| m == d.hour() * 60 + d.minute())
                    }),
                }
            };
            if !include {
                continue;
            }
            total += 1;
            let section = match due {
                Some(d) if d.date() < day => 0,
                Some(d) if d.date() == day => 1,
                _ => 2,
            };
            sections[section] += 1;
            if (top && total > 3) || (!top && sections[section] > SECTION) {
                continue;
            }
            let id: i64 = r.get(0).map_err(err)?;
            let priority: String = r.get(3).map_err(err)?;
            tasks.push(id);
            let label = match section {
                0 => self.label("Overdue"),
                1 => self.label("Due today"),
                _ => self.label(&priority),
            };
            lines.push(format!(
                "TSK-{id:03} · {} · {label} · {}",
                title.replace(['\n', '\r'], " "),
                self.time(stamp)
            ));
        }
        let body = if total == 0 {
            self.label("No matching tasks.").to_owned()
        } else {
            let label = if self.monitoring() {
                self.label("Current due dates")
            } else {
                self.label("Tasks")
            };
            let cut = |shown: usize, all: usize| {
                self.label("Showing {0} of {1} tasks. See the rest in Tasks.")
                    .replace("{0}", &shown.to_string())
                    .replace("{1}", &all.to_string())
            };
            let mut head = vec![format!("{label} · {total}")];
            if top && total > tasks.len() {
                head.push(cut(tasks.len(), total));
            } else if !top {
                for (name, all) in ["Overdue", "Due today", "Upcoming"].iter().zip(sections) {
                    if all > SECTION {
                        head.push(format!("{} · {}", self.label(name), cut(SECTION, all)));
                    }
                }
            }
            format!("{}\n{}", head.join("\n"), lines.join("\n"))
        };
        Ok(Report { body, tasks })
    }

    pub(super) fn queue(
        &self,
        db: &Connection,
        now: DateTime<Local>,
        report: Report,
    ) -> Result<i64, String> {
        let label = if self.web_url().is_some() {
            self.label("Deadline changed").to_owned()
        } else if self.monitoring() {
            self.label("Due date changes").to_owned()
        } else if self.legacy {
            self.label("Daily review").to_owned()
        } else {
            match self.output {
                Output::Priorities => self.label("Top three tasks"),
                Output::Overdue => self.label("Overdue"),
                Output::Weekly => self.label("Weekly digest"),
                _ => self.label("Tasks"),
            }
            .to_owned()
        };
        let scope = if self.project_name.is_empty() {
            String::new()
        } else {
            format!(" · {}", self.project_name)
        };
        let title = format!("{label}{scope} · {}", super::jobs::moment(now));
        db.execute(
            "INSERT INTO bot_runs(bot,title,body,at,job,sources,project,status)
            VALUES(?1,?2,?3,?4,?5,?6,?7,?8)",
            params![
                self.bot,
                title,
                report.body,
                now.timestamp_millis(),
                (self.id > 0).then_some(self.id),
                serde_json::to_string(&report.tasks).map_err(err)?,
                self.project,
                if report.tasks.is_empty()
                    && report.body == self.label("No matching tasks.")
                    && !self.legacy
                {
                    "read"
                } else {
                    "pending"
                }
            ],
        )
        .map_err(err)?;
        let id = db.last_insert_rowid();
        db.execute(
            "DELETE FROM bot_runs WHERE id IN (
             SELECT id FROM bot_runs WHERE bot=?1 AND status IN ('dismissed','read')
             AND follow_up IS NULL AND note IS NULL ORDER BY id DESC LIMIT -1 OFFSET 50
         )",
            [self.bot],
        )
        .map_err(err)?;
        Ok(id)
    }

    pub(super) fn baseline(&self, db: &Connection) -> Result<usize, String> {
        db.execute("DELETE FROM bot_job_deadlines WHERE job=?", [self.id])
            .map_err(err)?;
        if !self.enabled {
            return Ok(0);
        }
        db.execute(
            &format!(
                "INSERT INTO bot_job_deadlines(job,task,due,title)
            SELECT ?4,id,due_date,title FROM ({OPEN}) WHERE due_date IS NOT NULL"
            ),
            params![self.project, self.task, self.priority, self.id],
        )
        .map_err(err)
    }

    // A suppressed change still advances the baseline for the next comparison.
    // A cut change could never be reported again, so this list has no limit.
    pub(super) fn changes(&self, db: &Connection) -> Result<Option<Option<Report>>, String> {
        let mut stmt=db.prepare(&format!(
            "WITH active AS ({OPEN} AND due_date IS NOT NULL)
             SELECT d.id,d.title,b.due,d.due_date,'' FROM active d
               LEFT JOIN bot_job_deadlines b ON b.job=?4 AND b.task=d.id
               WHERE d.due_date IS NOT b.due
             UNION ALL
             SELECT b.task,b.title,b.due,NULL,
               CASE WHEN t.id IS NULL OR t.deleted_at IS NOT NULL OR (?1 IS NOT NULL AND t.project_id IS NOT ?1) THEN 'unavailable'
               WHEN t.status NOT IN ('done','cancelled') AND ?3 IS NOT NULL AND t.priority IS NOT ?3 THEN 'filtered'
               ELSE t.status END
             FROM bot_job_deadlines b
               LEFT JOIN active a ON a.id=b.task
               LEFT JOIN tasks t ON t.id=b.task
               WHERE b.job=?4 AND a.id IS NULL ORDER BY 1"
        )).map_err(err)?;
        let mut rows = stmt
            .query(params![self.project, self.task, self.priority, self.id])
            .map_err(err)?;
        let mut changed = false;
        let mut tasks = Vec::new();
        let mut lines = Vec::new();
        while let Some(row) = rows.next().map_err(err)? {
            changed = true;
            let old: Option<i64> = row.get(2).map_err(err)?;
            let new: Option<i64> = row.get(3).map_err(err)?;
            let later = matches!((old,new),(Some(a),Some(b)) if b>a);
            if self.trigger == Trigger::Watch(true) && !later {
                continue;
            }
            let id: i64 = row.get(0).map_err(err)?;
            let title = row
                .get::<_, String>(1)
                .map_err(err)?
                .replace(['\n', '\r'], " ");
            let status: String = row.get(4).map_err(err)?;
            if status == "filtered" { continue; }
            let kind = match status.as_str() {
                "done" => self.label("Completed"),
                "cancelled" => self.label("Cancelled"),
                "unavailable" => self.label("This source is no longer available."),
                _ if old.is_none() => self.label("Due date added"),
                _ if new.is_none() => self.label("Due date removed"),
                _ if later => self.label("Due date moved later"),
                _ => self.label("Due date moved earlier"),
            };
            if status != "unavailable" {
                tasks.push(id);
            }
            let from = self.time(old);
            let to = self.time(new);
            lines.push(format!("TSK-{id:03} · {title} · {kind} · {from} → {to}"));
            if self.draft && new.is_some() {
                lines.push(
                    self.label("Draft only · The new deadline for {0} is {1}.")
                        .replace("{0}", &title)
                        .replace("{1}", &to),
                );
            }
        }
        drop(rows);
        if !changed {
            return Ok(None);
        }
        self.baseline(db)?;
        Ok(Some((!lines.is_empty()).then(|| Report {
            body: format!(
                "{}\n{}",
                self.label("Changed since the last check"),
                lines.join("\n")
            ),
            tasks,
        })))
    }
}
