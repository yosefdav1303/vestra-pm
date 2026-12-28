//! Reminders for tasks that stopped moving. They are worked out on this device and never
//! write to the tasks themselves.

use super::jobs::{DAILY, WEEKDAYS, clock_text, day_names};
use super::language::{assumed_clock, contains, day, day_tokens, days, normalize, number};
use super::news::Extra;
use super::{Builtin, Fleet, err};
use crate::i18n::t;
use chrono::{DateTime, Datelike, Duration, Local, NaiveDate, TimeZone, Timelike};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize};

/// Most tasks one reminder lists.
pub const MOST: usize = 5;
/// Days before the same unchanged task is listed again.
const AGAIN: i64 = 3;
const DAY: i64 = 86_400;

#[derive(Clone, Debug, PartialEq)]
pub struct Reminder {
    pub bot: i64,
    pub enabled: bool,
    /// Monday is the lowest bit.
    pub days: u8,
    pub minute: u32,
    /// Days without a change before a task in progress counts as left behind.
    pub stale: u32,
    /// The last day that was dealt with, also when there was nothing to report.
    last: Option<NaiveDate>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Reason {
    Late(i64),
    Today,
    Untouched(i64),
}

impl Reason {
    pub fn words(self) -> String {
        let count = |n: i64, one: &str, many: &str| match n {
            1 => t(one).to_owned(),
            _ => t(many).replace("{0}", &n.to_string()),
        };
        match self {
            Self::Late(n) => count(n, "1 day overdue", "{0} days overdue"),
            Self::Today => t("Due today").to_owned(),
            Self::Untouched(n) => count(n, "Not touched for 1 day", "Not touched for {0} days"),
        }
    }

    fn rank(self) -> u8 {
        match self {
            Self::Late(_) => 0,
            Self::Today => 1,
            Self::Untouched(_) => 2,
        }
    }

    fn length(self) -> i64 {
        match self {
            Self::Late(n) | Self::Untouched(n) => n,
            Self::Today => 0,
        }
    }
}

pub(super) struct Item {
    pub id: i64,
    pub title: String,
    pub reason: Reason,
    priority: u8,
    changed: i64,
    snoozed: bool,
}

pub(super) fn migrate(db: &Connection) -> Result<(), String> {
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS bot_reminders (
            bot INTEGER PRIMARY KEY REFERENCES bots(id), enabled INTEGER NOT NULL,
            days INTEGER NOT NULL, minute INTEGER NOT NULL, stale INTEGER NOT NULL, last TEXT
         );
         CREATE TABLE IF NOT EXISTS bot_reminded (
            bot INTEGER NOT NULL, task INTEGER NOT NULL, day TEXT NOT NULL,
            changed INTEGER NOT NULL, until TEXT, PRIMARY KEY(bot,task)
         );",
    )
    .map_err(err)
}

pub(super) fn read(db: &Connection) -> Result<Vec<Reminder>, String> {
    db.prepare(
        "SELECT bot,enabled,days,minute,stale,last FROM bot_reminders
         WHERE bot IN (SELECT id FROM bots WHERE archived=0) ORDER BY bot",
    )
    .map_err(err)?
    .query_map([], |r| {
        Ok(Reminder {
            bot: r.get(0)?,
            enabled: r.get(1)?,
            days: r.get(2)?,
            minute: r.get(3)?,
            stale: r.get(4)?,
            last: r.get::<_, Option<String>>(5)?.and_then(|day| day.parse().ok()),
        })
    })
    .map_err(err)?
    .collect::<rusqlite::Result<_>>()
    .map_err(err)
}

#[derive(Clone, Copy, PartialEq)]
enum Due {
    All,
    /// Not one of the chosen days, but the user asked to be reminded today.
    Snoozed,
}

impl Reminder {
    pub fn new(bot: i64) -> Self {
        Self {
            bot,
            enabled: true,
            days: DAILY,
            minute: 9 * 60,
            stale: 3,
            last: None,
        }
    }

    fn on(&self, day: NaiveDate) -> bool {
        self.days & (1 << day.weekday().num_days_from_monday()) != 0
    }

    fn due(&self, now: DateTime<Local>) -> Option<Due> {
        let today = now.date_naive();
        // A clock that ran ahead once must not silence every later day.
        if self
            .last
            .is_some_and(|last| last >= today && last <= today + Duration::days(1))
        {
            return None;
        }
        let passed = now.hour() * 60 + now.minute() >= self.minute;
        if self.on(today) {
            return passed.then_some(Due::All);
        }
        let missed = (1..7)
            .map(|n| today - Duration::days(n))
            .find(|day| self.on(*day))
            .is_some_and(|day| self.last.is_some_and(|last| last < day));
        if missed {
            Some(Due::All)
        } else {
            passed.then_some(Due::Snoozed)
        }
    }

    /// "Every day at 09:00", in words.
    pub fn when(&self) -> String {
        format!("{} · {}", day_names(self.days), clock_text(self.minute))
    }

    pub fn summary(&self) -> String {
        let what = t("Tasks in progress without a change for {0} days, overdue tasks and tasks due today that have not started.")
            .replace("{0}", &self.stale.to_string());
        format!("{what}\n{}", self.when())
    }

    fn check(&self) -> Result<(), String> {
        if self.days & DAILY == 0 {
            return Err(t("Choose at least one day.").into());
        }
        if self.minute >= 24 * 60 {
            return Err(t("Invalid local time").into());
        }
        if !(1..=30).contains(&self.stale) {
            return Err(t("Choose between 1 and 30 days without change.").into());
        }
        Ok(())
    }
}

/// Every task left behind that may be listed now, most urgent first.
fn find(
    db: &Connection,
    reminder: &Reminder,
    project: Option<i64>,
    now: DateTime<Local>,
) -> Result<Vec<Item>, String> {
    let today = now.date_naive();
    let mut query = db
        .prepare(
            "SELECT t.id,substr(t.title,1,160),t.status,t.priority,t.due_date,
               max(t.updated_at,
                 coalesce((SELECT max(created_at) FROM task_comments WHERE task_id=t.id),0),
                 coalesce((SELECT max(max(updated_at,coalesce(deleted_at,0))) FROM tasks c WHERE c.parent_id=t.id),0),
                 coalesce((SELECT max(started_at+seconds) FROM focus_sessions WHERE task_id=t.id),0)),
               r.day,r.changed,r.until
             FROM tasks t LEFT JOIN bot_reminded r ON r.bot=?1 AND r.task=t.id
             WHERE t.deleted_at IS NULL AND t.status NOT IN ('done','cancelled')
               AND (?2 IS NULL OR t.project_id=?2)
               AND (t.project_id IS NULL OR t.project_id NOT IN (SELECT id FROM projects WHERE status='archived'))",
        )
        .map_err(err)?;
    let mut rows = query.query(params![reminder.bot, project]).map_err(err)?;
    let mut items = Vec::new();
    while let Some(row) = rows.next().map_err(err)? {
        let status: String = row.get(2).map_err(err)?;
        let changed: i64 = row.get(5).map_err(err)?;
        let due = row
            .get::<_, Option<i64>>(4)
            .map_err(err)?
            .and_then(|at| Local.timestamp_opt(at, 0).single())
            .map(|at| at.date_naive());
        let still = (now.timestamp() - changed) / DAY;
        let reason = match due {
            Some(day) if day < today => Reason::Late((today - day).num_days()),
            Some(day) if day == today && matches!(status.as_str(), "backlog" | "todo") => {
                Reason::Today
            }
            _ if status == "in_progress" && still >= i64::from(reminder.stale) => {
                Reason::Untouched(still)
            }
            _ => continue,
        };
        let date = |at: usize| -> Result<Option<NaiveDate>, String> {
            let raw: Option<String> = row.get(at).map_err(err)?;
            Ok(raw.and_then(|day| day.parse().ok()))
        };
        let until = date(8)?;
        let allowed = match (until, date(6)?) {
            (Some(until), _) => until <= today,
            (None, Some(told)) => {
                let before: i64 = row.get(7).map_err(err)?;
                changed > before || (today - told).num_days() >= AGAIN
            }
            (None, None) => true,
        };
        if !allowed {
            continue;
        }
        let priority: String = row.get(3).map_err(err)?;
        items.push(Item {
            id: row.get(0).map_err(err)?,
            title: row
                .get::<_, String>(1)
                .map_err(err)?
                .replace(['\n', '\r'], " "),
            reason,
            priority: match priority.as_str() {
                "urgent" => 0,
                "high" => 1,
                "medium" => 2,
                _ => 3,
            },
            changed,
            snoozed: until.is_some(),
        });
    }
    items.sort_by_key(|item| {
        (
            item.reason.rank(),
            item.priority,
            -item.reason.length(),
            item.id,
        )
    });
    Ok(items)
}

/// Saves one reminder as a report and remembers which tasks it named.
fn tell(
    db: &Connection,
    reminder: &Reminder,
    project: Option<i64>,
    now: DateTime<Local>,
    mut items: Vec<Item>,
) -> Result<(), String> {
    let total = items.len();
    items.truncate(MOST);
    let more = total - items.len();
    let mut lines = vec![match total {
        1 => t("1 task needs your attention.").to_owned(),
        _ => t("{0} tasks need your attention.").replace("{0}", &total.to_string()),
    }];
    lines.push(String::new());
    lines.extend(
        items
            .iter()
            .map(|item| format!("- {} · {}", item.title, item.reason.words())),
    );
    if more > 0 {
        lines.push(String::new());
        lines.push(others(more));
    }
    let name: Option<String> = db
        .query_row("SELECT name FROM projects WHERE id=?", [project], |r| r.get(0))
        .optional()
        .map_err(err)?;
    let scope = name.map(|name| format!(" · {name}")).unwrap_or_default();
    let title = format!(
        "{}{scope} · {}",
        t("Task reminder"),
        super::jobs::moment(now)
    );
    let ids: Vec<i64> = items.iter().map(|item| item.id).collect();
    let extra = Extra::Reminder {
        reasons: items.iter().map(|item| item.reason).collect(),
        more,
    };
    super::news::add(
        db,
        reminder.bot,
        None,
        project,
        now,
        &title,
        &lines.join("\n"),
        &ids,
        &extra,
    )?;
    let day = now.date_naive().to_string();
    for item in &items {
        db.execute(
            "INSERT INTO bot_reminded(bot,task,day,changed) VALUES(?1,?2,?3,?4)
             ON CONFLICT(bot,task) DO UPDATE SET day=?3,changed=?4,until=NULL",
            params![reminder.bot, item.id, day, item.changed],
        )
        .map_err(err)?;
        // Another bot that sees the same task must not bring it up again tomorrow.
        db.execute(
            "INSERT INTO bot_reminded(bot,task,day,changed)
             SELECT bot,?2,?3,?4 FROM bot_reminders WHERE bot<>?1
             ON CONFLICT(bot,task) DO UPDATE SET day=?3,changed=?4,
               until=CASE WHEN until>?3 THEN until END",
            params![reminder.bot, item.id, day, item.changed],
        )
        .map_err(err)?;
    }
    Ok(())
}

pub fn others(more: usize) -> String {
    match more {
        1 => t("1 other task is waiting. See the rest in Tasks.").to_owned(),
        _ => t("{0} other tasks are waiting. See the rest in Tasks.").replace("{0}", &more.to_string()),
    }
}

impl Fleet {
    /// Vestra reminds from the start. A choice the user made since then stays.
    pub fn seed_reminder(&mut self, db: &Connection) -> Result<(), String> {
        let first = Reminder::new(0);
        db.execute(
            "INSERT OR IGNORE INTO bot_reminders(bot,enabled,days,minute,stale) VALUES(0,1,?,?,?)",
            params![first.days, first.minute, first.stale],
        )
        .map_err(err)?;
        self.reminders = read(db)?;
        Ok(())
    }

    pub fn reminder(&self, bot: i64) -> Option<&Reminder> {
        self.reminders.iter().find(|held| held.bot == bot)
    }

    pub fn set_reminder(
        &mut self,
        db: &mut Connection,
        wanted: &Reminder,
        now: DateTime<Local>,
    ) -> Result<(), String> {
        wanted.check()?;
        let tx = db
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(err)?;
        let today = now.date_naive();
        let passed = now.hour() * 60 + now.minute() >= wanted.minute;
        // A new time starts at its next turn, never with one that already passed.
        let handled = today - Duration::days(i64::from(!passed));
        let last: Option<NaiveDate> = tx
            .query_row("SELECT last FROM bot_reminders WHERE bot=?", [wanted.bot], |r| {
                r.get::<_, Option<String>>(0)
            })
            .optional()
            .map_err(err)?
            .flatten()
            .and_then(|day| day.parse().ok())
            .filter(|day| *day <= today);
        let last = last.map_or(handled, |last| last.max(handled));
        tx.execute(
            "INSERT INTO bot_reminders(bot,enabled,days,minute,stale,last) VALUES(?1,?2,?3,?4,?5,?6)
             ON CONFLICT(bot) DO UPDATE SET enabled=?2,days=?3,minute=?4,stale=?5,last=?6",
            params![
                wanted.bot,
                wanted.enabled,
                wanted.days & DAILY,
                wanted.minute,
                wanted.stale,
                last.to_string()
            ],
        )
        .map_err(err)?;
        tx.commit().map_err(err)?;
        self.refresh(db)
    }

    /// Leaves one task out until tomorrow's reminder.
    pub fn snooze(
        &mut self,
        db: &mut Connection,
        bot: i64,
        task: i64,
        now: DateTime<Local>,
    ) -> Result<(), String> {
        let today = now.date_naive();
        db.execute(
            "INSERT INTO bot_reminded(bot,task,day,changed,until) VALUES(?1,?2,?3,?4,?5)
             ON CONFLICT(bot,task) DO UPDATE SET until=?5",
            params![
                bot,
                task,
                today.to_string(),
                now.timestamp(),
                (today + Duration::days(1)).to_string()
            ],
        )
        .map_err(err)?;
        self.refresh(db)
    }

    /// Whether the user put this task off to a day that has not come yet.
    pub fn snoozed(&self, bot: i64, task: i64, now: DateTime<Local>) -> bool {
        self.snoozes
            .iter()
            .any(|(b, id, until)| (*b, *id) == (bot, task) && *until > now.date_naive())
    }

    pub(super) fn read_snoozes(db: &Connection) -> Result<Vec<(i64, i64, NaiveDate)>, String> {
        let rows: Vec<(i64, i64, String)> = db
            .prepare("SELECT bot,task,until FROM bot_reminded WHERE until IS NOT NULL")
            .map_err(err)?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .map_err(err)?
            .collect::<rusqlite::Result<_>>()
            .map_err(err)?;
        Ok(rows
            .into_iter()
            .filter_map(|(bot, task, until)| Some((bot, task, until.parse().ok()?)))
            .collect())
    }

    pub(super) fn remind_at(
        &mut self,
        db: &mut Connection,
        now: DateTime<Local>,
    ) -> Result<bool, String> {
        if !self
            .reminders
            .iter()
            .any(|held| {
                let off = self.bots.iter().any(|bot| bot.id == held.bot && bot.off.contains(&Builtin::Schedules));
                held.enabled && !off && held.due(now).is_some()
            })
        {
            return Ok(false);
        }
        let tx = db
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(err)?;
        let bots = Self::bots(&tx)?;
        let mut told = false;
        // Every task is named by one bot only, the first that may see it.
        let mut covered = std::collections::HashSet::new();
        // Read again inside the transaction: another window may have been first.
        for held in read(&tx)?.into_iter().filter(|held| held.enabled) {
            let Some(bot) = bots.iter().find(|bot| bot.id == held.bot) else {
                continue;
            };
            if bot.off.contains(&Builtin::Schedules) {
                continue;
            }
            let Some(due) = held.due(now) else { continue };
            let mut items = find(&tx, &held, bot.project, now)?;
            if due == Due::Snoozed {
                items.retain(|item| item.snoozed);
            }
            items.retain(|item| covered.insert(item.id));
            if !items.is_empty() {
                tell(&tx, &held, bot.project, now, items)?;
                told = true;
            }
            tx.execute(
                "UPDATE bot_reminders SET last=? WHERE bot=?",
                params![now.date_naive().to_string(), held.bot],
            )
            .map_err(err)?;
        }
        tx.commit().map_err(err)?;
        self.refresh(db)?;
        Ok(told)
    }
}

/// What a typed message asks of the reminder. `None` fields keep the current choice.
#[derive(Clone, Debug, PartialEq)]
pub enum Wish {
    On {
        days: Option<u8>,
        minute: Option<u32>,
        stale: Option<u32>,
    },
    Off,
}

const REMIND: &[&str] = &[
    "ingatkan", "ingetin", "ingatin", "ingetkan", "remind", "reminder", "reminders", "pengingat",
];
const STALLED: &[&str] = &[
    "tidak dilanjut", "tidak dilanjutkan", "tidak dilanjutin", "tidak lanjut", "tidak disentuh",
    "tidak kesentuh", "tidak dikerjakan", "tidak dikerjain", "tidak jalan", "tidak bergerak",
    "tidak berubah", "tidak selesai", "tidak diupdate", "terbengkalai", "mandek", "mangkrak",
    "terlantar", "telantar", "tertinggal", "ketinggalan", "terlupakan", "kelupaan", "macet",
    "stalled", "stale", "left behind", "stuck", "untouched", "neglected", "not moving",
    "forgotten", "inactive", "abandoned", "unfinished",
];
const STOP: &[&str] = &[
    "jangan ingatkan", "jangan ingetin", "jangan ingatin", "tidak usah ingatkan",
    "tidak usah ingetin", "tidak perlu ingatkan", "tidak perlu diingatkan",
    "tidak usah diingatkan", "jangan diingatkan", "berhenti ingatkan", "berhenti ingetin",
    "stop ingatkan", "stop ingetin", "stop reminding", "don't remind", "dont remind",
    "do not remind", "no more reminders", "no reminders", "matikan pengingat", "matiin pengingat",
    "hentikan pengingat", "stop pengingat", "turn off reminders", "turn off the reminder",
    "turn off the reminders", "turn off reminder", "stop the reminders", "stop reminders",
    "stop the reminder",
];
const START: &[&str] = &[
    "nyalakan pengingat", "nyalain pengingat", "aktifkan pengingat", "hidupkan pengingat",
    "turn on reminders", "turn on the reminder", "turn on the reminders", "turn on reminder",
];
/// Words that add nothing to a request about the reminder itself.
const FILLER: &[&str] = &[
    "aku", "saya", "gue", "gw", "me", "aja", "saja", "ya", "dong", "tolong", "please", "coba",
    "lagi", "again", "anymore", "to", "ke", "the", "about", "soal", "tentang", "tugas", "tugasnya",
    "task", "tasks", "instead", "sekarang", "now", "of", "my", "kalau", "kalo", "if", "when",
    "ada", "yang", "are", "is", "that", "any", "just", "only", "hanya", "mulai", "ubah", "ganti",
    "jadi", "change", "set", "your", "vestra", "kerjaan", "pekerjaan", "work", "items",
];
const TIMING: &[&str] = &[
    "jam", "pukul", "at", "on", "pada", "hari", "day", "days", "setiap", "tiap", "every", "each",
    "pagi", "siang", "sore", "malam", "am", "pm", "in", "morning", "afternoon", "evening", "night",
    "dan", "and", "sampai", "-", "kerja", "weekday", "weekdays", "setengah", "after", "setelah",
];

/// "3 hari" without "setiap" before it is a length, not a schedule.
fn length(text: &str) -> Option<u32> {
    let words: Vec<_> = text.split_whitespace().collect();
    words.windows(2).enumerate().find_map(|(at, pair)| {
        let every = at > 0 && matches!(words[at - 1], "setiap" | "tiap" | "every" | "each");
        (matches!(pair[1], "hari" | "days" | "day") && !every)
            .then(|| number(pair[0]))
            .flatten()
    })
}

pub fn wish(words: &str) -> Option<Result<Wish, String>> {
    let text = normalize(words)
        .split_whitespace()
        .map(|word| match word {
            "nggak" | "ngga" | "gak" | "ga" | "enggak" | "tak" | "belum" | "engga" | "gk" => "tidak",
            _ => word,
        })
        .collect::<Vec<_>>()
        .join(" ");
    let has = |list: &[&str]| contains(&text, list);
    // Nothing else may be left, so "jangan ingatkan soal invoice" is not read as "off".
    let only = |spare: &[&str]| {
        let mut rest = format!(" {text} ");
        for phrase in STALLED.iter().chain(spare) {
            rest = rest.replace(&format!(" {phrase} "), " ");
        }
        day_tokens(&rest).iter().all(|word| {
            FILLER.contains(word)
                || TIMING.contains(word)
                || number(word).is_some()
                || day(word).is_some()
                || word.starts_with(|c: char| c.is_ascii_digit())
        })
    };
    if has(STOP) {
        return only(STOP).then_some(Ok(Wish::Off));
    }
    // "Ingetin gue besok ambil barang yang ketinggalan" is one errand, not this reminder.
    let named = has(REMIND) && has(STALLED) && only(REMIND);
    if !(named || has(START) && only(START) || has(REMIND) && only(REMIND)) {
        return None;
    }
    let minute = match assumed_clock(&text) {
        Ok(minute) => minute,
        Err(message) => return Some(Err(message)),
    };
    let mask = days(&text).mask;
    let days = if mask != 0 {
        Some(mask)
    } else if has(&["hari kerja", "weekday", "weekdays"]) {
        Some(WEEKDAYS)
    } else if has(&["setiap hari", "tiap hari", "every day", "everyday"]) {
        Some(DAILY)
    } else {
        None
    };
    let stale = length(&text);
    // "Remind me" alone asks for something, but not for this.
    if !named && !has(START) && minute.is_none() && days.is_none() && stale.is_none() {
        return None;
    }
    Some(Ok(Wish::On { days, minute, stale }))
}

impl Wish {
    pub fn apply(&self, held: Option<&Reminder>, bot: i64) -> Reminder {
        let mut next = held.cloned().unwrap_or_else(|| Reminder::new(bot));
        match self {
            Self::Off => next.enabled = false,
            Self::On { days, minute, stale } => {
                next.enabled = true;
                next.days = days.unwrap_or(next.days);
                next.minute = minute.unwrap_or(next.minute);
                next.stale = stale.unwrap_or(next.stale);
            }
        }
        next
    }
}

#[cfg(test)]
#[path = "left_behind_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "left_behind_review.rs"]
mod review;
