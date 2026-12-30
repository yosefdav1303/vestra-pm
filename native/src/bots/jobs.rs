use super::history::{self, Begin, Came};
use super::{err, t};
use chrono::{DateTime, Datelike, Duration, Local, NaiveDate, NaiveDateTime, Timelike};
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};

pub(super) const DAILY: u8 = 0b1111111;
pub(super) const WEEKDAYS: u8 = 0b0011111;
pub(super) const WEEKEND: u8 = 0b1100000;
pub const DAYS: [&str; 7] = [
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
    "Sunday",
];

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub(super) enum Trigger {
    Now,
    Once(String, u32),
    Regular(u8, Option<u32>),
    Interval(u32),
    Watch(bool),
    Web(String),
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub(super) enum Output {
    Brief,
    Priorities,
    Overdue,
    Due(String, Option<u32>),
    /// What changed in one project during the last seven days.
    Weekly,
    /// Written by the bot's model.
    Ask(super::routine::Ask),
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Job {
    pub id: i64,
    pub bot: i64,
    pub enabled: bool,
    pub request: String,
    pub project: Option<i64>,
    pub task: Option<i64>,
    #[serde(default)]
    pub(super) reference: Option<i64>,
    pub last: Option<i64>,
    #[serde(skip)]
    pub web_error: bool,
    #[serde(skip)]
    pub web_date: Option<String>,
    #[serde(default)]
    pub(super) web_postponed: bool,
    #[serde(default)]
    pub(super) english: bool,
    #[serde(default)]
    pub(super) priority: Option<String>,
    #[serde(default)]
    role: bool,
    pub(super) original: String,
    pub(super) project_name: String,
    pub(super) task_name: String,
    pub(super) trigger: Trigger,
    pub(super) output: Output,
    pub(super) filter: String,
    pub(super) draft: bool,
    pub(super) start: String,
    pub zone: Option<i32>,
    pub(super) legacy: bool,
    pub(super) period: Option<String>,
    /// The day it was last switched on again. What passed before that was not missed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) resumed: Option<String>,
    /// A name of its own, for a routine whose instruction is long.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

/// "Jumat 25 Des", with the year only when it is not near.
fn day_name(day: NaiveDate, today: NaiveDate) -> String {
    let months = if crate::i18n::is_indonesian() {
        ["Jan", "Feb", "Mar", "Apr", "Mei", "Jun", "Jul", "Agu", "Sep", "Okt", "Nov", "Des"]
    } else {
        ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"]
    };
    let mut text = format!(
        "{} {} {}",
        t(DAYS[day.weekday().num_days_from_monday() as usize]),
        day.day(),
        months[day.month0() as usize]
    );
    if (day - today).num_days().abs() > 180 {
        text.push_str(&format!(" {}", day.year()));
    }
    text
}

/// The same with "besok, " and the like in front.
pub fn day_words(day: NaiveDate, today: NaiveDate) -> String {
    let text = day_name(day, today);
    match (day - today).num_days() {
        0 => format!("{}, {text}", t("today")),
        1 => format!("{}, {text}", t("tomorrow")),
        2 if crate::i18n::is_indonesian() => format!("lusa, {text}"),
        -1 => format!("{}, {text}", t("yesterday")),
        _ => text,
    }
}

/// The day and time in the title of a report, which is read later.
pub(super) fn moment(at: DateTime<Local>) -> String {
    let day = at.date_naive();
    format!("{}, {}", day_name(day, day), at.format("%H:%M"))
}

pub(crate) fn clock_text(minute: u32) -> String {
    format!("{:02}:{:02}", minute / 60, minute % 60)
}

pub(crate) fn day_names(days: u8) -> String {
    match days {
        DAILY => t("Every day").to_owned(),
        WEEKDAYS => t("Weekdays").to_owned(),
        _ => {
            let names: Vec<_> = DAYS
                .iter()
                .enumerate()
                .filter(|(i, _)| days & (1 << i) != 0)
                .map(|(_, name)| t(name))
                .collect();
            t("Every {0}").replace("{0}", &names.join(", "))
        }
    }
}

fn period_due_inner(trigger:&Trigger,start:&str,asks:bool,now:DateTime<Local>,opened:NaiveDate,local:NaiveDateTime)->Option<String>{
        let today = local.date();
        let minute = local.hour() * 60 + local.minute();
        match trigger {
            Trigger::Once(day, at) => (today.to_string() > *day
                || (today.to_string() == *day && minute >= *at))
                .then(|| day.clone()),
            Trigger::Regular(days, at) => {
                if at.is_none() && opened != now.date_naive() {
                    return None;
                }
                let far = days.count_ones() < 5 || asks;
                let length = if far { 8 } else { 1 };
                for delta in 0..length {
                    let date = today - Duration::days(delta);
                    if date.to_string().as_str() < start {
                        return None;
                    }
                    if delta == 0 && at.is_some_and(|at| minute < at) {
                        continue;
                    }
                    if days & (1 << date.weekday().num_days_from_monday()) != 0 {
                        return Some(date.to_string());
                    }
                }
                None
            }
            Trigger::Interval(minutes) => {
                if *minutes == 0 {
                    return None;
                }
                let start = start.parse::<i64>().ok()?;
                let slot = (now.timestamp_millis() - start) / (i64::from(*minutes) * 60000);
                (slot > 0).then(|| format!("{slot:016}"))
            }
            _ => None,
        }
}
/// Use the same actual period calculation for a dedicated local workflow launch.
pub(crate) fn workflow_period(every:Option<u32>,daily:Option<u32>,armed:u64,now:DateTime<Local>)->Option<String>{
    let armed_local=chrono::DateTime::from_timestamp_millis(i64::try_from(armed).ok()?)?.with_timezone(&Local);
    if now<armed_local{return None;}
    let (trigger,start)=match(every,daily){
        (Some(minutes),None) if (30..=1440).contains(&minutes)=>(Trigger::Interval(minutes),armed.to_string()),
        (None,Some(minute)) if minute<1440=>(Trigger::Regular(DAILY,Some(minute)),armed_local.date_naive().to_string()),
        _=>return None,
    };
    period_due_inner(&trigger,&start,false,now,now.date_naive(),now.naive_local())
}

impl Job {
    pub(super) fn new(bot: i64, words: &str) -> Self {
        Self {
            id: 0,
            bot,
            enabled: true,
            request: words.to_owned(),
            project: None,
            task: None,
            reference: None,
            last: None,
            web_error: false,
            web_date: None,
            web_postponed: false,
            english: false,
            priority: None,
            role: false,
            original: words.to_owned(),
            project_name: String::new(),
            task_name: String::new(),
            trigger: Trigger::Now,
            output: Output::Priorities,
            filter: String::new(),
            draft: false,
            start: String::new(),
            zone: None,
            legacy: false,
            period: None,
            resumed: None,
            name: None,
        }
    }

    pub(super) fn legacy(bot: i64, hour: Option<u32>) -> Result<Self, String> {
        if hour.is_some_and(|h| h > 23) {
            return Err(t("Invalid local time").into());
        }
        let mut job = Self::new(
            bot,
            if hour.is_some() {
                "Daily review"
            } else {
                "Due date changes"
            },
        );
        job.legacy = true;
        job.output = Output::Brief;
        job.trigger = hour.map_or(Trigger::Watch(false), |h| {
            Trigger::Regular(DAILY, Some(h * 60))
        });
        Ok(job)
    }

    pub fn restrict(&mut self, project: &vestra_core::Project) {
        self.project = Some(project.id);
        self.project_name = project.name.clone();
    }

    pub fn remember(&mut self, tasks: &[i64]) {
        self.reference = if let [id] = tasks { Some(*id) } else { None };
    }

    /// Makes this job report the weekly digest. It covers one project and all of its tasks;
    /// false when the project is not known.
    pub fn report_weekly(&mut self) -> bool {
        if self.project.is_none() {
            return false;
        }
        self.output = Output::Weekly;
        (self.task, self.reference, self.priority) = (None, None, None);
        self.task_name.clear();
        self.filter.clear();
        true
    }

    pub fn completed_once(&self) -> bool {
        matches!(self.trigger, Trigger::Once(..)) && self.period.is_some()
    }

    pub fn immediate(&self) -> bool {
        matches!(self.trigger, Trigger::Now)
    }
    pub fn monitoring(&self) -> bool {
        matches!(self.trigger, Trigger::Watch(_) | Trigger::Web(_))
    }

    pub(super) fn local(&self, now: DateTime<Local>) -> chrono::NaiveDateTime {
        match self.zone {
            Some(minutes) => now.naive_utc() + Duration::minutes(minutes as i64),
            None => now.naive_local(),
        }
    }

    pub(super) fn plan_start(&mut self, now: DateTime<Local>, tomorrow: bool) {
        let local = self.local(now);
        if let Trigger::Regular(_, minute) = self.trigger {
            self.start =
                if tomorrow || minute.is_none_or(|m| local.hour() * 60 + local.minute() >= m) {
                    local.date() + Duration::days(1)
                } else {
                    local.date()
                }
                .to_string();
        }
        if let Trigger::Interval(_) = self.trigger {
            self.start = now.timestamp_millis().to_string();
        }
    }

    /// Counts the first run from the approval, so a card left open never reports a missed time.
    pub fn approve(&mut self, now: DateTime<Local>) {
        let planned = self.start.clone();
        self.plan_start(now, false);
        if matches!(self.trigger, Trigger::Regular(..)) {
            self.start = std::mem::take(&mut self.start).max(planned);
        }
    }

    fn next(&self, days: u8, minute: Option<u32>) -> String {
        let now = self.local(Local::now());
        let first = self
            .start
            .parse::<NaiveDate>()
            .unwrap_or(now.date())
            .max(now.date());
        for delta in 0..=7 {
            let day = first + Duration::days(delta);
            if day == now.date()
                && (self.period.as_deref() == Some(&day.to_string())
                    || minute.is_some_and(|m| m < now.hour() * 60 + now.minute()))
            {
                continue;
            }
            if days & (1 << day.weekday().num_days_from_monday()) != 0 {
                return day.to_string();
            }
        }
        String::new()
    }

    pub fn apply_instructions(&mut self, instructions: &str) {
        if self.id != 0 || instructions.trim().is_empty() || self.ask().is_some() {
            return;
        }
        let role = instructions.to_lowercase();
        let has = |patterns: &[&str]| patterns.iter().any(|phrase| role.contains(phrase));
        self.role = true;
        if self.web_url().is_some() {
            return;
        }
        self.english |= has(&[
            "in english",
            "use english",
            "bahasa inggris",
            "pakai inggris",
        ]);
        if self.output == Output::Weekly {
            return;
        }
        if has(&[
            "only urgent",
            "urgent tasks only",
            "urgent only",
            "hanya tugas mendesak",
            "hanya tugas urgent",
            "mendesak saja",
            "urgent saja",
        ]) {
            self.priority = Some("urgent".into());
        } else if has(&[
            "only high priority",
            "only high-priority",
            "high priority only",
            "high-priority tasks only",
            "hanya prioritas tinggi",
            "prioritas tinggi saja",
        ]) {
            self.priority = Some("high".into());
        }
        if !self.monitoring()
            && !matches!(self.output, Output::Due(..))
            && has(&[
                "only overdue",
                "overdue tasks only",
                "overdue only",
                "hanya tugas terlambat",
                "hanya yang terlambat",
                "terlambat saja",
                "telat saja",
            ])
        {
            self.output = Output::Overdue;
        }
    }

    pub(super) fn label<'a>(&self, source: &'a str) -> &'a str {
        if self.english { source } else { t(source) }
    }

    pub fn summary(&self) -> String {
        if let Some(ask) = self.ask() {
            return format!("{}\n{}", ask.what, self.timing());
        }
        let zone = match self.zone {
            Some(420) => "WIB".to_owned(),
            Some(480) => "WITA".to_owned(),
            Some(540) => "WIT".to_owned(),
            Some(0) => "UTC".to_owned(),
            _ => format!("UTC{}", Local::now().format("%:z")),
        };
        let source = if let Some(id) = self.task {
            format!("{} (TSK-{id:03})", self.task_name)
        } else if let Some(project) = self.project {
            let name = if self.project_name.is_empty() {
                format!("#{project}")
            } else {
                self.project_name.clone()
            };
            t("Tasks in {0}").replace("{0}", &name)
        } else {
            "Tasks".to_owned()
        };
        let mut info = Vec::new();
        let mut timing = Vec::new();
        match &self.trigger {
            Trigger::Web(url) => {
                info.push(
                    t("I’ll check {0} every hour and report deadline changes in Vestra Bot.")
                        .replace("{0}", url),
                );
                if self.web_postponed {
                    info.push(t("Only when a due date moves later").to_owned());
                }
                if let Some(date) = &self.web_date {
                    info.push(date.clone());
                }
                if self.web_error {
                    info.push(t("This source could not be checked.").to_owned());
                }
            }
            Trigger::Watch(later) => {
                let message = if *later {
                    t("I’ll watch {0} and report only later due dates in Vestra Bot.")
                } else {
                    t("I’ll watch {0} and report due date changes in Vestra Bot.")
                };
                info.push(message.replace("{0}", &source));
                if self.draft {
                    info.push(t("I’ll prepare a draft here without sending it.").to_owned());
                }
            }
            Trigger::Once(date, minute) => timing
                .push(t("At {0}").replace("{0}", &format!("{date} {} {zone}", clock_text(*minute)))),
            Trigger::Regular(days, minute) => {
                timing.push(day_names(*days));
                timing.push(minute.map_or_else(
                    || t("When you first open Vestra").to_owned(),
                    |m| format!("{} {zone}", clock_text(m)),
                ));
                if self.enabled {
                    timing.push(t("Next check on {0}.").replace("{0}", &self.next(*days, *minute)));
                }
            }
            Trigger::Interval(n) => {
                timing.push(t("Every {0} minutes").replace("{0}", &n.to_string()))
            }
            Trigger::Now => {}
        }
        if !self.monitoring() {
            let target = if self.output == Output::Weekly {
                self.project_name.clone()
            } else if self.filter.is_empty() {
                source
            } else {
                format!("{source} ({})", self.filter)
            };
            let message = match &self.output {
                Output::Priorities => {
                    t("I’ll check {0} and show up to three priorities in Vestra Bot.").to_owned()
                }
                Output::Brief => {
                    t("I’ll check {0} and show overdue tasks and tasks due today in Vestra Bot.")
                        .to_owned()
                }
                Output::Overdue => {
                    t("I’ll check {0} and show overdue tasks in Vestra Bot.").to_owned()
                }
                Output::Weekly => t(
                    "I’ll prepare a weekly digest of {0} in Vestra Bot: overdue tasks and what changed in the last seven days.",
                )
                .to_owned(),
                Output::Ask(ask) => ask.what.clone(),
                Output::Due(date, time) => {
                    let stamp = time
                        .map_or_else(|| date.clone(), |m| format!("{date} {} {zone}", clock_text(m)));
                    t("I’ll check {0} and show tasks due {1} in Vestra Bot.").replace("{1}", &stamp)
                }
            };
            info.push(message.replace("{0}", &target));
        }
        if let Some(priority) = &self.priority {
            info.push(
                if priority == "urgent" {
                    t("Only urgent tasks.")
                } else {
                    t("Only high priority tasks.")
                }
                .into(),
            );
        }
        if self.english {
            info.push(t("Show results in English.").to_owned());
        }
        if self.role && !self.immediate() {
            info.push(t("Only the settings shown here apply to this routine.").to_owned());
        }
        let mut text = info.join(" ");
        if !timing.is_empty() {
            text.push_str(&format!("\n{}", timing.join(" · ")));
        }
        if !self.immediate() {
            text.push_str(&format!(
                "\n{}",
                t("Vestra must be running on this device.")
            ));
        }
        text
    }

    pub(super) fn validate(&self, db: &Connection) -> Result<(), String> {
        let permitted:bool=db.query_row(
            "SELECT EXISTS (SELECT 1 FROM bots WHERE id=?1 AND archived=0 AND (project IS NULL OR project=?2))
             AND (?2 IS NULL OR EXISTS(SELECT 1 FROM projects WHERE id=?2))
             AND (?3 IS NULL OR EXISTS(SELECT 1 FROM tasks WHERE id=?3 AND deleted_at IS NULL
             AND (?2 IS NULL OR project_id=?2)))",params![self.bot,self.project,self.task],|r|r.get(0)).map_err(err)?;
        if permitted {
            Ok(())
        } else {
            Err(t("This source is no longer available.").into())
        }
    }

    pub(super) fn read(db: &Connection) -> Result<Vec<Self>, String> {
        let mut stmt = db
            .prepare(
                "SELECT id,bot,config,enabled,last,period,coalesce(w.failed,0),w.day
                FROM bot_jobs LEFT JOIN bot_web_checks w ON w.job=bot_jobs.id WHERE bot IN (SELECT id FROM bots WHERE archived=0) ORDER BY id",
            )
            .map_err(err)?;
        let mut rows = stmt.query([]).map_err(err)?;
        let mut jobs = Vec::new();
        while let Some(r) = rows.next().map_err(err)? {
            let mut job: Self =
                serde_json::from_str(&r.get::<_, String>(2).map_err(err)?).map_err(err)?;
            job.id = r.get(0).map_err(err)?;
            job.bot = r.get(1).map_err(err)?;
            job.enabled = r.get(3).map_err(err)?;
            job.last = r.get(4).map_err(err)?;
            job.period = r.get(5).map_err(err)?;
            job.web_error = r.get(6).map_err(err)?;
            job.web_date = r.get(7).map_err(err)?;
            jobs.push(job);
        }
        Ok(jobs)
    }

    pub(super) fn identity(&self) -> Result<String, String> {
        // Where a routine answers and how it begins do not make it another routine.
        let mut output = self.output.clone();
        if let Output::Ask(super::routine::Ask { hunt: Some(hunt), .. }) = &mut output {
            (hunt.chat, hunt.greet) = (None, false);
        }
        serde_json::to_string(&(
            &self.trigger,
            &output,
            self.project,
            self.task,
            &self.filter,
            self.draft,
            self.web_postponed,
            self.zone,
            self.english,
            &self.priority,
        ))
        .map_err(err)
    }

    pub(super) fn persist(&self, db: &Connection) -> Result<i64, String> {
        let identity = self.identity()?;
        let config = serde_json::to_string(self).map_err(err)?;
        let mut saved = self.clone();
        if self.id == 0 {
            let added = db
                .execute(
                    "INSERT INTO bot_jobs(bot,config,identity,enabled) VALUES(?,?,?,?)
              ON CONFLICT(bot,identity) DO NOTHING",
                    params![self.bot, config, identity, self.enabled],
                )
                .map_err(err)?;
            if added == 0 {
                return db
                    .query_row(
                        "SELECT id FROM bot_jobs WHERE bot=? AND identity=?",
                        params![self.bot, identity],
                        |r| r.get(0),
                    )
                    .map_err(err);
            }
            saved.id = db.last_insert_rowid();
        } else {
            let existing = Self::read(db)?;
            let previous = existing
                .iter()
                .find(|j| j.id == self.id && j.bot == self.bot)
                .ok_or_else(|| t("Job not found").to_owned())?;
            db.execute(
                "UPDATE bot_jobs SET config=?,identity=?,enabled=? WHERE id=?",
                params![config, identity, self.enabled, self.id],
            )
            .map_err(err)?;
            if (previous.trigger != self.trigger
                && (matches!(self.trigger, Trigger::Interval(_) | Trigger::Once(..))
                    || matches!(previous.trigger, Trigger::Interval(_) | Trigger::Once(..))))
                || (matches!(self.trigger, Trigger::Interval(_)) && self.start != previous.start)
            {
                db.execute("UPDATE bot_jobs SET period=NULL WHERE id=?", [self.id])
                    .map_err(err)?;
            }
            if previous.web_url() != self.web_url() {
                db.execute("DELETE FROM bot_web_checks WHERE job=?", [self.id])
                    .map_err(err)?;
            } else if previous.monitoring() == self.monitoring()
                && previous.task == self.task
                && previous.project == self.project
            {
                return Ok(self.id);
            }
            db.execute("DELETE FROM bot_job_deadlines WHERE job=?", [self.id])
                .map_err(err)?;
        }
        if saved.monitoring() && saved.web_url().is_none() && saved.enabled {
            saved.baseline(db)?;
        }
        Ok(saved.id)
    }

    /// Whether this period was dealt with. A clock that ran ahead must not silence later days.
    pub(super) fn settled(&self, period: &str, now: DateTime<Local>) -> bool {
        let tomorrow = (self.local(now).date() + Duration::days(1)).to_string();
        self.period.as_deref().is_some_and(|last| {
            last >= period && !(matches!(self.trigger, Trigger::Regular(..)) && last > &*tomorrow)
        })
    }

    pub(super) fn period_due(&self, now: DateTime<Local>, opened: NaiveDate) -> Option<String> {
        period_due_inner(&self.trigger,&self.start,self.ask().is_some(),now,opened,self.local(now))
    }

    /// How the history names a period. The slots of an interval start over when it is changed.
    pub(super) fn period_key(&self, period: &str) -> String {
        match self.trigger {
            Trigger::Interval(_) => format!("{}/{period}", self.start),
            Trigger::Once(_, minute) => format!("{period} {}", clock_text(minute)),
            _ => period.to_owned(),
        }
    }

    /// The moment a period was planned for, in milliseconds since 1970.
    pub(super) fn planned(&self, period: &str) -> Option<i64> {
        let minute = match self.trigger {
            Trigger::Regular(_, minute) => minute?,
            Trigger::Once(_, minute) => minute,
            Trigger::Interval(minutes) => {
                let slot = period.parse::<i64>().ok()?;
                return Some(self.start.parse::<i64>().ok()? + slot * i64::from(minutes) * 60_000);
            }
            _ => return None,
        };
        let at = period.parse::<NaiveDate>().ok()?.and_hms_opt(minute / 60, minute % 60, 0)?;
        self.stamp(at)
    }

    /// A moment in the job's own time, in milliseconds since 1970.
    pub(super) fn stamp(&self, at: chrono::NaiveDateTime) -> Option<i64> {
        match self.zone {
            Some(minutes) => Some((at - Duration::minutes(minutes as i64)).and_utc().timestamp_millis()),
            // An hour that the clock skips in spring counts from the hour before.
            None => at
                .and_local_timezone(Local)
                .earliest()
                .or_else(|| (at - Duration::hours(1)).and_local_timezone(Local).earliest())
                .map(|at| at.timestamp_millis()),
        }
    }

    /// The planned days between the last run and `until`, which Vestra was closed for.
    pub(super) fn skipped(&self, until: &str) -> Vec<String> {
        const MOST: i64 = 31;
        let Trigger::Regular(days, Some(_)) = self.trigger else {
            return Vec::new();
        };
        let Ok(until) = until.parse::<NaiveDate>() else {
            return Vec::new();
        };
        let day = |text: Option<&String>| text.and_then(|text| text.parse::<NaiveDate>().ok());
        let after = day(self.period.as_ref()).map(|last| last + Duration::days(1));
        // Without any of them nobody knows when it was meant to begin.
        let Some(from) = day(Some(&self.start)).into_iter().chain(after).chain(day(self.resumed.as_ref())).max() else {
            return Vec::new();
        };
        let from = from.max(until - Duration::days(MOST));
        (0..(until - from).num_days().max(0))
            .map(|n| from + Duration::days(n))
            .filter(|day| days & (1 << day.weekday().num_days_from_monday()) != 0)
            .map(|day| day.to_string())
            .collect()
    }

    pub(super) fn check(
        &self,
        db: &Connection,
        now: DateTime<Local>,
        opened: NaiveDate,
    ) -> Result<bool, String> {
        let begin = |period| Begin { job: self, period, hand: false, tries: 1, now };
        let (period, report, finish) = if self.monitoring() {
            let Some(change) = self.changes(db)? else {
                return Ok(false);
            };
            (None, change, false)
        } else {
            let Some(period) = self.period_due(now, opened) else {
                return Ok(false);
            };
            if self.period.as_ref().is_some_and(|last| last >= &period) {
                return Ok(false);
            }
            history::missed(db, self, &period)?;
            if self.validate(db).is_err() {
                db.execute("UPDATE bot_jobs SET enabled=0 WHERE id=?", [self.id])
                    .map_err(err)?;
                let words = t("This source is no longer available.");
                let run = self.queue(
                    db,
                    now,
                    super::Report {
                        tasks: Vec::new(),
                        body: words.to_owned(),
                    },
                )?;
                history::note(db, &begin(Some(&period)), Came::Failed, words, Some(run))?;
                return Ok(true);
            }
            let once = matches!(self.trigger, Trigger::Once(..));
            let report = if once && period < self.local(now).date().to_string() {
                super::Report {
                    tasks: Vec::new(),
                    body: t("This check expired. Try now to see current results.").into(),
                }
            } else {
                self.report(db, now)?
            };
            (Some(period), Some(report), once)
        };
        if let Some(report) = report {
            let run = self.queue(db, now, report)?;
            history::note(db, &begin(period.as_deref()), Came::Sent, "", Some(run))?;
        }
        db.execute(
            "UPDATE bot_jobs SET period=?,last=?,enabled=? WHERE id=?",
            params![period, now.timestamp_millis(), !finish, self.id],
        )
        .map_err(err)?;
        Ok(true)
    }
}
