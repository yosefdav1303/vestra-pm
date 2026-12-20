//! Reads a task typed as a sentence: its title, due date, priority and repeat.

use chrono::{DateTime, Datelike, Duration, Local, NaiveTime, TimeZone};

#[derive(Debug, PartialEq)]
pub struct Quick {
    pub title: String,
    pub due: Option<i64>,
    pub priority: &'static str,
    pub repeat: &'static str,
}

const REPEATS: [(&[&str], &str); 4] = [
    (
        &["every weekday", "tiap hari kerja", "setiap hari kerja"],
        "weekdays",
    ),
    (
        &[
            "every day",
            "repeat daily",
            "daily",
            "tiap hari",
            "setiap hari",
        ],
        "daily",
    ),
    (
        &[
            "every week",
            "repeat weekly",
            "weekly",
            "tiap minggu",
            "setiap minggu",
            "mingguan",
        ],
        "weekly",
    ),
    (
        &[
            "every month",
            "repeat monthly",
            "monthly",
            "tiap bulan",
            "setiap bulan",
            "bulanan",
        ],
        "monthly",
    ),
];
const PRIORITIES: [(&[&str], &str); 4] = [
    (
        &[
            "priority urgent",
            "prioritas urgent",
            "urgent",
            "mendesak",
            "p0",
        ],
        "urgent",
    ),
    (
        &[
            "priority high",
            "prioritas tinggi",
            "high priority",
            "penting",
            "p1",
        ],
        "high",
    ),
    (
        &["priority low", "prioritas rendah", "low priority", "p3"],
        "low",
    ),
    (
        &[
            "priority medium",
            "prioritas sedang",
            "medium priority",
            "p2",
        ],
        "medium",
    ),
];
const DAYS: [(&[&str], i64); 4] = [
    (&["day after tomorrow", "lusa"], 2),
    (&["today", "hari ini"], 0),
    (&["tomorrow", "besok"], 1),
    (&["next week", "minggu depan"], 7),
];
const WEEKDAYS: [(&str, u32); 14] = [
    ("sunday", 0),
    ("minggu", 0),
    ("monday", 1),
    ("senin", 1),
    ("tuesday", 2),
    ("selasa", 2),
    ("wednesday", 3),
    ("rabu", 3),
    ("thursday", 4),
    ("kamis", 4),
    ("friday", 5),
    ("jumat", 5),
    ("saturday", 6),
    ("sabtu", 6),
];

/// Cuts the first whole-word match of any phrase out of the title.
fn take(title: &mut String, phrases: &[&str]) -> bool {
    let lower = title.to_lowercase();
    if lower.len() != title.len() {
        return false;
    }
    for phrase in phrases {
        let mut from = 0;
        while let Some(found) = lower[from..].find(phrase) {
            let (start, end) = (from + found, from + found + phrase.len());
            let edge = |c: Option<char>| c.is_none_or(|c| !c.is_alphanumeric());
            if edge(lower[..start].chars().next_back()) && edge(lower[end..].chars().next()) {
                title.replace_range(start..end, " ");
                *title = title.split_whitespace().collect::<Vec<_>>().join(" ");
                return true;
            }
            from = end;
        }
    }
    false
}

/// A clock time in the words (`14:30`, `3pm`, `at 9`, `jam 7 malam`), cut out of the title.
fn clock(title: &mut String, allow_short_minutes: bool) -> Option<NaiveTime> {
    let words: Vec<String> = title.split_whitespace().map(str::to_lowercase).collect();
    for (index, word) in words.iter().enumerate() {
        let led = index > 0 && matches!(words[index - 1].as_str(), "at" | "jam");
        let (digits, glued) = match word.strip_suffix("pm").or(word.strip_suffix("am")) {
            Some(digits) => (digits, Some(&word[digits.len()..])),
            None => (word.as_str(), None),
        };
        let (hour, minute) = digits
            .split_once([':', '.'])
            .filter(|(_, minute)| {
                minute.len() == 2
                    || (allow_short_minutes && digits.contains(':') && minute.len() == 1)
            })
            .unwrap_or((digits, ""));
        let (Ok(mut hour), Ok(minute)) = (
            hour.parse::<u32>(),
            if minute.is_empty() {
                Ok(0)
            } else {
                minute.parse::<u32>()
            },
        ) else {
            continue;
        };
        let after = words.get(index + 1).map(String::as_str);
        let marker =
            glued.or(after.filter(|word| matches!(*word, "am" | "pm" | "pagi" | "sore" | "malam")));
        let timed = digits.contains(':');
        if !(led || marker.is_some() || timed) || hour > 23 {
            continue;
        }
        if matches!(marker, Some("pm" | "sore" | "malam")) && hour < 12 {
            hour += 12;
        }
        if matches!(marker, Some("am" | "pagi")) && hour == 12 {
            hour = 0;
        }
        let Some(time) = NaiveTime::from_hms_opt(hour, minute, 0) else {
            continue;
        };
        let first = if led { index - 1 } else { index };
        let last = if glued.is_none() && marker.is_some() {
            index + 1
        } else {
            index
        };
        *title = title
            .split_whitespace()
            .enumerate()
            .filter(|(at, _)| *at < first || *at > last)
            .map(|(_, word)| word)
            .collect::<Vec<_>>()
            .join(" ");
        return Some(time);
    }
    None
}

pub fn parse(input: &str, now: DateTime<Local>) -> Quick {
    parse_with_clock(input, now, None, false)
}

pub(super) fn parse_with_clock(
    input: &str,
    now: DateTime<Local>,
    picked: Option<NaiveTime>,
    reminder: bool,
) -> Quick {
    let mut title = input.trim().to_owned();
    // Strip the typed clock even when the picker overrides it. Infer the day
    // from the time that will actually be saved.
    // A short reminder clock like 9:5 can also be a ratio. Prefer an
    // unambiguous time anywhere in the sentence before trying that form.
    let typed = clock(&mut title, false);
    let time = if reminder && typed.is_none() && picked.is_none() {
        clock(&mut title, true)
    } else {
        picked.or(typed)
    };
    let pick = |title: &mut String, table: &[(&[&str], &'static str)]| {
        table
            .iter()
            .find(|(phrases, _)| take(title, phrases))
            .map(|(_, value)| *value)
    };
    let repeat = pick(&mut title, &REPEATS).unwrap_or("");
    let priority = pick(&mut title, &PRIORITIES).unwrap_or("medium");
    let today = now.date_naive();
    let mut day = DAYS
        .iter()
        .find(|(phrases, _)| take(&mut title, phrases))
        .map(|(_, offset)| today + Duration::days(*offset));
    if day.is_none() {
        day = WEEKDAYS.iter().find_map(|(name, weekday)| {
            if !take(&mut title, &[&format!("on {name}"), name]) {
                return None;
            }
            let ahead = (weekday + 7 - today.weekday().num_days_from_sunday()) % 7;
            Some(today + Duration::days(if ahead == 0 { 7 } else { ahead.into() }))
        });
    }
    let noon = NaiveTime::from_hms_opt(12, 0, 0).unwrap_or_default();
    let moment = match (day, time) {
        (Some(day), time) => Some(day.and_time(time.unwrap_or(noon))),
        (None, Some(time)) if time <= now.time() => {
            Some((today + Duration::days(1)).and_time(time))
        }
        (None, Some(time)) => Some(today.and_time(time)),
        (None, None) => None,
    };
    Quick {
        title: title
            .trim_matches(|c: char| c.is_whitespace() || ":;,-".contains(c))
            .to_owned(),
        due: moment
            .and_then(|moment| Local.from_local_datetime(&moment).earliest())
            .map(|moment| moment.timestamp()),
        priority,
        repeat,
    }
}
