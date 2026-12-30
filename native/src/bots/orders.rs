//! What the bot's model asks Vestra to do. The model ends its reply with a ```vestra block that
//! holds one JSON object per line; the rest of the reply is for the user to read. Models bend
//! this format in many ways, so reading is lenient and whatever stays unread is reported.

use super::routine::When;
use crate::i18n::t;
use chrono::{DateTime, Local, NaiveDate, NaiveDateTime, TimeZone};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Order {
    Bot { name: String, job: String },
    Project { name: String, about: String },
    Task(Task),
    Note { title: String, body: String, project: Option<String> },
    /// Internal coordinator document draft. Never parsed as a model command; only an explicit card can save it.
    ReviewNote { title: String, body: String, project: Option<String>, requires_project: bool },
    Change { task: Pick, to: Change },
    Delete { what: Item, pick: Pick },
    Remind { title: String, at: Option<i64>, project: Option<String> },
    Routine(Routine),
    Remember(String),
    Forget(String),
    /// One part of the request for another bot of the user, which answers it for Vestra.
    Hand { bot: String, task: String },
    Search(Vec<String>),
    /// Something outside Vestra that the answer needs.
    Look(Look),
    /// Something that could not be read, so the user learns that a part is missing.
    Unread(String),
    /// An order a page or a file asked for and the user did not. It is named, never done.
    Barred(String),
    /// Write an edited Excel copy to the workspace only after explicit user approval.
    Calculated { title: String, details: String },
    ExportPptx { title: String, source: Option<String>, source_sha256: String, draft: String, review_sha256: String, chart_required: bool },
    /// Host-only, current workbook chart review; not a model-parsed order.
    ExportDocxChart { title: String, source: String, source_sha256: String, draft: String, chart_sha256: String, chart_preview: String, review_sha256: String },
    EditExcel { source: String, plan_json: String, summary: String, #[serde(default)] source_sha256: String, #[serde(default)] review_sha256: String },
}

impl Order {
    /// The name of the thing it is about.
    pub fn title(&self) -> String {
        match self {
            Order::Bot { name, .. } | Order::Project { name, .. } | Order::Hand { bot: name, .. } => name.clone(),
            Order::Task(task) => task.title.clone(),
            Order::Note { title, .. } | Order::ReviewNote { title, .. } | Order::Remind { title, .. } => title.clone(),
            Order::Change { task, to } => match task {
                Pick::Named(name) => name.clone(),
                Pick::Id(id) => to.title.clone().unwrap_or_else(|| format!("#{id}")),
            },
            Order::Delete { pick, .. } => match pick {
                Pick::Named(name) => name.clone(),
                Pick::Id(id) => format!("#{id}"),
            },
            Order::Routine(ask) => ask.title.clone(),
            Order::Remember(words) | Order::Forget(words) | Order::Barred(words) => words.clone(),
            Order::Search(words) => words.join(", "),
            Order::Look(look) => format!("{look:?}"),
            Order::Unread(_) => t("Not done").to_owned(),
            Order::ExportPptx { title, .. } | Order::ExportDocxChart { title, .. } | Order::Calculated { title, .. } => title.clone(),
            Order::EditExcel { source, .. } => std::path::Path::new(source)
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or(source)
                .to_owned(),
        }
    }
}

/// What the bot may look at on this computer and its network. Nothing here changes anything.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Look {
    Folder(String),
    /// Files whose name or text holds these words, in one folder or in every allowed one.
    Find { words: String, folder: Option<String> },
    File(String),
    /// Disks, memory, network and programs of this computer.
    Computer,
    /// A page on the user's own network, by its address or as "router".
    Page(String),
}

/// An item named by its number in the workspace list, or by its title.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Pick {
    Id(i64),
    Named(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Item {
    Task,
    Note,
    Project,
    Routine,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Task {
    pub title: String,
    pub project: Option<String>,
    pub sprint: Option<String>,
    pub status: Option<String>,
    pub priority: Option<String>,
    pub due: Option<i64>,
    pub repeat: Option<String>,
    pub about: String,
    pub parts: Vec<String>,
    /// A value that is no real date, kept to say that no date was set.
    pub odd: Option<String>,
}

/// Only what changes. `due` holds `Some(None)` when the date is taken away.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Change {
    pub title: Option<String>,
    pub about: Option<String>,
    pub status: Option<String>,
    pub priority: Option<String>,
    pub due: Option<Option<i64>>,
    pub project: Option<String>,
    pub odd: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Routine {
    /// A routine that already exists.
    pub id: Option<i64>,
    pub title: String,
    pub topics: Vec<String>,
    pub when: Option<When>,
    pub search: Vec<String>,
    pub reads: Option<bool>,
    pub project: Option<String>,
    pub on: Option<bool>,
    /// Run it once right away.
    pub run: bool,
}

/// The reply without its orders, and the orders.
pub fn split(reply: &str) -> (String, Vec<Order>) {
    let mut said: Vec<&str> = Vec::new();
    let mut orders = Vec::new();
    let mut lines = reply.lines();
    while let Some(line) = lines.next() {
        let start = line.trim_start();
        let fence = ["```", "~~~"].into_iter().find(|mark| start.starts_with(mark));
        let Some(mark) = fence else {
            // Some models forget the block and write the object on a line of its own.
            match read(start) {
                Some(found) if start.starts_with('{') => orders.extend(found),
                _ => said.push(line),
            }
            continue;
        };
        let info = start.trim_start_matches(['`', '~']).trim();
        let ours = info.get(..6).is_some_and(|name| name.eq_ignore_ascii_case("vestra"));
        let mut inside = vec![if ours { info[6..].trim() } else { "" }];
        let mut whole = vec![line];
        for line in lines.by_ref() {
            whole.push(line);
            if line.trim_start().starts_with(mark) {
                break;
            }
            inside.push(line);
        }
        let inside = inside.join("\n");
        if ours {
            orders.extend(objects(&inside));
        } else {
            match read(&inside) {
                Some(found) => orders.extend(found),
                None => said.extend(whole),
            }
        }
    }
    (said.join("\n").trim().to_owned(), orders)
}

/// The orders of a text that holds nothing else. `None` when it is something of the user's.
fn read(text: &str) -> Option<Vec<Order>> {
    let known = |value: &Value| value["do"].is_string();
    let found = values(text);
    let all = !found.is_empty() && found.iter().all(|v| v.as_ref().is_ok_and(known));
    all.then(|| found.into_iter().flatten().map(|value| order(&value)).collect())
}

fn objects(text: &str) -> Vec<Order> {
    let told = |found| match found {
        Ok(value) => order(&value),
        Err(line) => Order::Unread(line),
    };
    values(text).into_iter().map(told).collect()
}

/// Every JSON object in the text, also those inside a list. A broken one is given back as text.
fn values(text: &str) -> Vec<Result<Value, String>> {
    let mut found = Vec::new();
    let mut rest = text;
    while let Some(at) = rest.find(['{', '[']) {
        let tail = &rest[at..];
        let (value, used) = one(tail);
        match value {
            Some(Value::Array(list)) => found.extend(list.into_iter().filter(Value::is_object).map(Ok)),
            Some(value) => found.push(Ok(value)),
            None => found.push(Err(tail[..used].chars().take(160).collect())),
        }
        rest = &tail[used..];
    }
    found
}

/// The first value of a text, and how many bytes it takes. Line breaks inside a string and
/// commas before a closing bracket are common slips, so they are put right first.
fn one(text: &str) -> (Option<Value>, usize) {
    let mut stream = serde_json::Deserializer::from_str(text).into_iter::<Value>();
    if let Some(Ok(value)) = stream.next() {
        return (Some(value), stream.byte_offset());
    }
    let mut clean = String::with_capacity(text.len());
    let (mut depth, mut quoted, mut escaped) = (0_i32, false, false);
    for (at, c) in text.char_indices() {
        if quoted {
            match c {
                '\n' => clean.push_str("\\n"),
                '\t' => clean.push_str("\\t"),
                '\r' => {}
                _ => clean.push(c),
            }
            quoted = escaped || c != '"';
            escaped = c == '\\' && !escaped;
            continue;
        }
        match c {
            '"' => quoted = true,
            '{' | '[' => depth += 1,
            '}' | ']' => {
                depth -= 1;
                let kept = clean.trim_end().trim_end_matches(',').len();
                clean.truncate(kept);
            }
            _ => {}
        }
        clean.push(c);
        if depth == 0 {
            let end = at + c.len_utf8();
            return (serde_json::from_str(&clean).ok(), end);
        }
    }
    // Never closed: the reply was cut off, or a quote is missing. Later lines may still be fine.
    (None, text.find('\n').map_or(text.len(), |at| at + 1))
}

fn word(value: &Value, names: &[&str]) -> Option<String> {
    let found = names.iter().map(|name| &value[*name]).find(|found| !found.is_null())?;
    let text = match found {
        Value::String(text) => text.trim().to_owned(),
        Value::Number(number) => number.to_string(),
        _ => return None,
    };
    let empty = text.is_empty() || ["null", "none", "-"].contains(&text.to_lowercase().as_str());
    (!empty).then_some(text)
}

fn list(value: &Value, names: &[&str]) -> Vec<String> {
    let found = names.iter().map(|name| &value[*name]).find(|found| !found.is_null());
    let words: Vec<String> = match found {
        Some(Value::Array(items)) => items
            .iter()
            .filter_map(|item| {
                let text = item.as_str().map(str::to_owned);
                text.or_else(|| word(item, &["title", "words", "query", "name", "what"]))
            })
            .collect(),
        Some(Value::String(text)) => text.split('\n').map(str::to_owned).collect(),
        _ => Vec::new(),
    };
    words.iter().map(|text| text.trim().to_owned()).filter(|text| !text.is_empty()).collect()
}

fn flag(value: &Value, names: &[&str]) -> Option<bool> {
    let found = names.iter().map(|name| &value[*name]).find(|found| !found.is_null())?;
    found.as_bool().or_else(|| match found.as_str()?.to_lowercase().as_str() {
        "true" | "yes" | "on" | "ya" => Some(true),
        "false" | "no" | "off" | "tidak" => Some(false),
        _ => None,
    })
}

const TITLE: &[&str] = &["title", "name", "text"];
const ABOUT: &[&str] = &["about", "note", "description", "details", "body"];
const DUE: &[&str] = &["due", "due_date", "deadline", "date", "at", "when"];

fn order(value: &Value) -> Order {
    let unread = || Order::Unread(value.to_string().chars().take(160).collect());
    let kind = word(value, &["do", "action", "type"]).unwrap_or_default().to_lowercase();
    let kind = kind.replace(['-', ' '], "_");
    let bare = ["create_", "add_", "new_", "make_", "save_"]
        .iter()
        .find_map(|lead| kind.strip_prefix(lead))
        .unwrap_or(&kind);
    let title = word(value, TITLE);
    let project = word(value, &["project", "project_name"]);
    match bare {
        "bot" => match title {
            Some(name) => Order::Bot { name, job: word(value, &["job", "about", "instructions", "what"]).unwrap_or_default() },
            None => unread(),
        },
        "hand" | "hand_over" | "hand_off" | "handoff" | "delegate" | "ask_bot" => {
            let bot = word(value, &["bot", "to", "name", "title"]);
            match bot.zip(word(value, &["task", "what", "words", "job", "question", "about", "text"])) {
                Some((bot, task)) => Order::Hand { bot, task },
                None => unread(),
            }
        }
        "project" => match title {
            Some(name) => Order::Project { name, about: word(value, ABOUT).unwrap_or_default() },
            None => unread(),
        },
        "note" | "page" => {
            let body = word(value, &["body", "content", "text", "markdown"]).unwrap_or_default();
            let first = || body.lines().find(|line| !line.trim().is_empty()).map(|line| line.trim_start_matches('#').trim().chars().take(80).collect());
            match word(value, &["title", "name"]).or_else(first) {
                Some(title) => Order::Note { title, body, project },
                None => unread(),
            }
        }
        "task" | "todo" if value["id"].is_null() && word(value, &["title", "name"]).is_some() => {
            let (due, odd) = moment(value, DUE);
            Order::Task(Task {
                title: title.unwrap_or_default(),
                project,
                sprint: word(value, &["sprint"]),
                status: word(value, &["status", "column"]).and_then(|w| status(&w)),
                priority: word(value, &["priority"]).and_then(|w| priority(&w)),
                due,
                repeat: word(value, &["repeat", "recurrence", "repeats"]).and_then(|w| repeat(&w)),
                about: word(value, ABOUT).unwrap_or_default(),
                parts: list(value, &["parts", "subtasks", "steps", "checklist"]),
                odd,
            })
        }
        "change" | "change_task" | "update" | "update_task" | "edit" | "edit_task" | "move" | "move_task" | "task" => {
            let Some(task) = pick(value, &["task", "id", "task_id"]) else {
                return unread();
            };
            let gone = DUE.iter().any(|name| value.get(name).is_some_and(Value::is_null));
            let (due, odd) = moment(value, DUE);
            let to = Change {
                title: word(value, &["title", "name", "new_title"]),
                about: word(value, ABOUT),
                status: word(value, &["status", "column"]).and_then(|w| status(&w)),
                priority: word(value, &["priority"]).and_then(|w| priority(&w)),
                due: due.map(Some).or_else(|| gone.then_some(None)),
                project,
                odd,
            };
            if to == Change::default() { unread() } else { Order::Change { task, to } }
        }
        "delete" | "remove" | "trash" | "delete_task" | "delete_note" | "delete_project" | "delete_routine" => {
            let items = [("task", Item::Task), ("note", Item::Note), ("project", Item::Project), ("routine", Item::Routine)];
            let named = items.iter().find_map(|(name, item)| Some((*item, pick(value, &[name])?)));
            let typed = items.iter().find_map(|(name, item)| {
                let kind = word(value, &["what", "item", "kind"]).unwrap_or_default().to_lowercase();
                (bare.ends_with(name) || kind == *name).then_some(*item)
            });
            match named.or_else(|| Some((typed?, pick(value, &["id", "title", "name"])?))) {
                Some((what, pick)) => Order::Delete { what, pick },
                None => unread(),
            }
        }
        "remind" | "reminder" => match title.or_else(|| word(value, &["what", "about"])) {
            Some(title) => Order::Remind { title, at: moment(value, DUE).0, project },
            None => unread(),
        },
        "routine" | "schedule" | "automation" | "update_routine" | "change_routine" => routine(value, project).map_or_else(unread, Order::Routine),
        "remember" | "memory" | "fact" => match word(value, &["fact", "text", "words", "about", "what"]) {
            Some(fact) => Order::Remember(fact),
            None => unread(),
        },
        "forget" => match word(value, &["fact", "text", "words", "about", "what"]) {
            Some(fact) => Order::Forget(fact),
            None => unread(),
        },
        "search" | "web_search" => {
            let mut words = list(value, &["words", "query", "queries", "search", "terms"]);
            words.truncate(MOST);
            if words.is_empty() { unread() } else { Order::Search(words) }
        }
        "read" | "look" | "open" | "find" | "read_file" | "read_folder" | "list_folder" | "list_files" | "find_file" | "find_files"
        | "search_files" | "computer" | "system" | "read_page" | "open_page" | "website" => {
            look(value, bare).map_or_else(unread, Order::Look)
        }
        _ => unread(),
    }
}

fn look(value: &Value, kind: &str) -> Option<Look> {
    let folder = word(value, &["folder", "directory", "dir", "in"]);
    let words = word(value, &["find", "words", "query", "search"]);
    if let Some(page) = word(value, &["page", "url", "address", "site", "website"]) {
        return Some(Look::Page(page));
    }
    if flag(value, &["computer", "system"]) == Some(true) || matches!(kind, "computer" | "system") {
        return Some(Look::Computer);
    }
    if let Some(words) = words {
        return Some(Look::Find { words, folder });
    }
    let path = word(value, &["path", "file", "name"]);
    match (path, folder) {
        (Some(path), _) if kind.contains("folder") || kind == "list_files" => Some(Look::Folder(path)),
        (Some(path), _) => Some(Look::File(path)),
        (None, Some(folder)) => Some(Look::Folder(folder)),
        (None, None) => None,
    }
}

/// Searches one request may start.
pub const MOST: usize = 5;

fn pick(value: &Value, names: &[&str]) -> Option<Pick> {
    let found = word(value, names)?;
    let number = found.trim_start_matches(['#', 'T', 'S', 'K', '-']);
    Some(match number.parse() {
        Ok(id) => Pick::Id(id),
        Err(_) => Pick::Named(found),
    })
}

fn status(words: &str) -> Option<String> {
    let bare: String = words.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect();
    let known = match bare.as_str() {
        "backlog" | "ide" | "later" | "nanti" => "backlog",
        "todo" | "open" | "new" | "planned" | "belummulai" | "akandikerjakan" => "todo",
        "inprogress" | "doing" | "progress" | "started" | "sedangdikerjakan" | "dikerjakan" | "berjalan" => "in_progress",
        "review" | "inreview" | "ditinjau" | "tinjau" | "testing" => "review",
        "done" | "finished" | "complete" | "completed" | "selesai" => "done",
        "cancelled" | "canceled" | "dibatalkan" | "batal" => "cancelled",
        _ => return None,
    };
    Some(known.to_owned())
}

fn priority(words: &str) -> Option<String> {
    let known = match words.to_lowercase().trim() {
        "low" | "rendah" => "low",
        "medium" | "normal" | "med" | "sedang" => "medium",
        "high" | "tinggi" | "penting" | "important" => "high",
        "urgent" | "mendesak" | "critical" | "highest" => "urgent",
        _ => return None,
    };
    Some(known.to_owned())
}

fn repeat(words: &str) -> Option<String> {
    let known = match words.to_lowercase().trim() {
        "daily" | "every day" | "harian" | "setiap hari" => "daily",
        "weekdays" | "every weekday" | "hari kerja" => "weekdays",
        "weekly" | "every week" | "mingguan" => "weekly",
        "monthly" | "every month" | "bulanan" => "monthly",
        _ => return None,
    };
    Some(known.to_owned())
}

/// A moment in local time. A day without a time is noon, which Vestra shows as the whole day.
/// The second part holds what was written when it is no real date.
fn moment(value: &Value, names: &[&str]) -> (Option<i64>, Option<String>) {
    let Some(text) = word(value, names) else {
        return (None, None);
    };
    match stamp(&text) {
        Some(at) => (Some(at), None),
        None => (None, Some(text)),
    }
}

fn stamp(text: &str) -> Option<i64> {
    if let Ok(at) = DateTime::parse_from_rfc3339(text) {
        return Some(at.timestamp());
    }
    let text = text.trim().replace('T', " ");
    let (day, time) = text.split_once(' ').unwrap_or((&text, ""));
    let day: NaiveDate = day.parse().ok()?;
    let minute = if time.trim().is_empty() { 12 * 60 } else { clock(time)? };
    local(day.and_hms_opt(minute / 60, minute % 60, 0)?)
}

/// The moment a wall clock shows this time. An hour skipped by a clock change moves ahead.
fn local(at: NaiveDateTime) -> Option<i64> {
    let found = Local.from_local_datetime(&at).earliest();
    let later = || Local.from_local_datetime(&(at + chrono::Duration::hours(1))).earliest();
    found.or_else(later).map(|at| at.timestamp())
}

/// "09:00", "9.30", "9", "9 am" and "21:00:00" as minutes of the day.
fn clock(text: &str) -> Option<u32> {
    let lower = text.trim().to_lowercase();
    let late = lower.ends_with("pm");
    let early = lower.ends_with("am");
    let digits = lower.trim_end_matches(|c: char| !c.is_ascii_digit()).trim();
    let mut parts = digits.split([':', '.']);
    let hour: u32 = parts.next()?.trim().parse().ok()?;
    let minute: u32 = parts.next().map_or(Some(0), |part| part.parse().ok())?;
    let hour = match hour {
        12 if early => 0,
        1..=11 if late => hour + 12,
        24 if minute == 0 => 0,
        hour => hour,
    };
    (hour < 24 && minute < 60).then_some(hour * 60 + minute)
}

fn days(words: &[String]) -> u8 {
    const NAMES: [[&str; 3]; 7] = [
        ["mon", "sen", "1"],
        ["tue", "sel", "2"],
        ["wed", "rab", "3"],
        ["thu", "kam", "4"],
        ["fri", "jum", "5"],
        ["sat", "sab", "6"],
        ["sun", "min", "7"],
    ];
    let mut mask = 0;
    for word in words.iter().flat_map(|w| w.split([',', ' ', '/'])).map(str::to_lowercase) {
        mask |= match word.as_str() {
            "daily" | "everyday" | "all" | "harian" => 0b111_1111,
            "weekday" | "weekdays" | "workdays" => 0b001_1111,
            "weekend" | "weekends" => 0b110_0000,
            "weekly" | "monthly" | "mingguan" | "bulanan" => 0,
            word => NAMES
                .iter()
                .position(|names| names.iter().any(|name| word.starts_with(name)))
                .map_or(0, |day| 1 << day),
        };
    }
    mask
}

fn routine(value: &Value, project: Option<String>) -> Option<Routine> {
    let id = value["id"].as_i64().or_else(|| value["routine"].as_i64());
    let topics = list(value, &["topics", "parts", "what", "items", "tasks"]);
    let title = word(value, &["title", "name"]).or_else(|| topics.first().cloned());
    let time = word(value, &["time", "at", "hour"]);
    let minute = time.as_deref().and_then(clock);
    let every = value["every"].as_u64().or_else(|| word(value, &["every", "every_minutes"])?.parse().ok());
    let once = word(value, &["date", "once"]).and_then(|day| day.get(..10)?.parse::<NaiveDate>().ok());
    let mask = days(&list(value, &["days", "day", "weekday", "repeat"]));
    let when = match (every, once) {
        (Some(minutes), _) if minutes > 0 => Some(When::Every(minutes as u32)),
        (_, Some(day)) => Some(When::Once(day, minute.unwrap_or(9 * 60))),
        _ if mask != 0 => Some(When::Days(mask, minute.unwrap_or(9 * 60))),
        _ if minute.is_some() => Some(When::Days(0b111_1111, minute.unwrap_or_default())),
        _ => None,
    };
    let mut search = list(value, &["search", "web", "searches", "queries"]);
    search.truncate(MOST);
    let routine = Routine {
        id,
        title: title.unwrap_or_default(),
        topics,
        when,
        search,
        reads: flag(value, &["workspace", "reads", "tasks_and_notes"]),
        project,
        on: flag(value, &["on", "enabled", "active"]),
        run: flag(value, &["run", "run_now", "now"]) == Some(true),
    };
    let known = routine.id.is_some() || !routine.title.is_empty() && routine.when.is_some();
    known.then_some(routine)
}

#[cfg(test)]
#[path = "orders_tests.rs"]
mod tests;
