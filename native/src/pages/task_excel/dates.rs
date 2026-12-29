//! Dates as Excel counts them and as people type them.

use chrono::{DateTime, Datelike, Duration, Local, NaiveDate, NaiveTime, Timelike};

use super::cells::Cell;
use crate::pages::calendar::MONTHS_ID;

const MONTHS_EN: [&str; 12] = [
    "january", "february", "march", "april", "may", "june", "july", "august", "september", "october",
    "november", "december",
];
/// Words around a date that add nothing to it.
const ASIDE: &str = " senin selasa rabu kamis jumat jum'at sabtu minggu monday tuesday wednesday thursday friday \
    saturday sunday mon tue wed thu fri sat sun jam pukul tanggal tgl at on wib wita wit ";

fn first(since_1904: bool) -> NaiveDate {
    if since_1904 {
        NaiveDate::from_ymd_opt(1904, 1, 1).unwrap_or_default()
    } else {
        NaiveDate::from_ymd_opt(1899, 12, 30).unwrap_or_default()
    }
}

/// The number Excel keeps for a moment: whole days, and the time as part of a day.
pub(super) fn serial(at: DateTime<Local>, with_time: bool) -> f64 {
    let days = (at.date_naive() - first(false)).num_days() as f64;
    let minutes = f64::from(at.hour() * 60 + at.minute());
    if with_time { days + minutes / 1440.0 } else { days }
}

fn sensible(day: NaiveDate) -> Option<NaiveDate> {
    (2000..=2100).contains(&day.year()).then_some(day)
}

/// The day and, when the cell gives one, the time.
pub(super) fn read(cell: &Cell, since_1904: bool) -> Option<(NaiveDate, Option<NaiveTime>)> {
    match cell {
        Cell::Number(number) if (1.0..100_000.0).contains(number) => {
            let minutes = (number * 1440.0).round() as i64;
            let day = sensible(first(since_1904).checked_add_signed(Duration::days(minutes / 1440))?)?;
            let left = (minutes % 1440) as u32;
            Some((day, (left > 0).then(|| NaiveTime::from_hms_opt(left / 60, left % 60, 0)).flatten()))
        }
        Cell::Text(words) => typed(words),
        _ => None,
    }
}

fn month(word: &str) -> Option<u32> {
    let word = word.trim_end_matches('.');
    let short = match word {
        "agt" | "agst" | "ags" => "agu",
        "sept" => "sep",
        "nop" => "nov",
        "pebruari" => "februari",
        other => other,
    };
    let names = |names: &[&str]| {
        names.iter().position(|name| {
            let name = name.to_lowercase();
            name == short || (short.len() == 3 && name.starts_with(short))
        })
    };
    names(&MONTHS_ID).or_else(|| names(&MONTHS_EN)).map(|at| at as u32 + 1)
}

fn year(word: &str) -> Option<i32> {
    let year: i32 = word.parse().ok()?;
    match word.len() {
        4 => Some(year),
        2 => Some(2000 + year),
        _ => None,
    }
}

/// Day first, as Indonesian writes it, unless the year comes first.
fn joined(word: &str) -> Option<NaiveDate> {
    let parts: Vec<&str> = word.split(['-', '/', '.']).collect();
    let [a, b, c] = parts[..] else {
        return None;
    };
    let named = |word: &str| word.parse().ok().or_else(|| month(word));
    let day = if a.len() == 4 {
        NaiveDate::from_ymd_opt(a.parse().ok()?, named(b)?, c.parse().ok()?)
    } else {
        NaiveDate::from_ymd_opt(year(c)?, named(b)?, a.parse().ok()?)
    };
    day.and_then(sensible)
}

fn clock(word: &str) -> Option<NaiveTime> {
    let parts: Vec<u32> = word.split([':', '.']).map(|part| part.parse().ok()).collect::<Option<_>>()?;
    match parts[..] {
        [hour, minute] | [hour, minute, _] => NaiveTime::from_hms_opt(hour, minute, 0),
        _ => None,
    }
}

/// Reads `2026-12-28`, `28/12/2026 14:30`, `28 Des 2026` or `Dec 28, 2026`. A date without its
/// year and words such as "besok" are not read, because the file may be opened on another day.
fn typed(words: &str) -> Option<(NaiveDate, Option<NaiveTime>)> {
    let mut words = words.trim().to_lowercase().replace([',', '\u{a0}'], " ");
    // `2026-12-28T14:30`
    if words.as_bytes().get(10) == Some(&b't') && words.is_char_boundary(10) && words.starts_with(|c: char| c.is_ascii_digit()) {
        words.replace_range(10..11, " ");
    }
    let words: Vec<&str> =
        words.split_whitespace().filter(|word| !ASIDE.contains(&format!(" {word} "))).collect();
    let (day, rest) = match words[..] {
        [whole, ref rest @ ..] if joined(whole).is_some() => (joined(whole)?, rest),
        [a, b, c, ref rest @ ..] => {
            let (day, month) = match month(b) {
                Some(month) => (a, month),
                None => (b, month(a)?),
            };
            (sensible(NaiveDate::from_ymd_opt(year(c)?, month, day.parse().ok()?)?)?, rest)
        }
        _ => return None,
    };
    let time = match rest {
        [] => None,
        [time] => Some(clock(time)?),
        [time, half @ ("am" | "pm")] => {
            let time = clock(time)?;
            let hour = time.hour() % 12 + if *half == "pm" { 12 } else { 0 };
            Some(time.with_hour(hour)?)
        }
        _ => return None,
    };
    Some((day, time))
}
