use super::{
    Fleet, Job,
    jobs::{DAILY, DAYS, Output, Trigger, WEEKDAYS, WEEKEND},
    t,
};
use chrono::{DateTime, Datelike, Duration, Local, NaiveDate, Timelike};
use vestra_core::{Project, Task};

const ID_DAYS: [&str; 7] = [
    "senin", "selasa", "rabu", "kamis", "jumat", "sabtu", "minggu",
];

pub(super) fn normalize(words: &str) -> String {
    words
        .to_lowercase()
        .replace([',', '?', '!', ';', '"', '“', '”'], " ")
        .replace(['’', '‘'], "'")
        .replace("jum'at", "jumat")
        .split_whitespace()
        .map(|w| w.trim_end_matches('.'))
        .collect::<Vec<_>>()
        .join(" ")
}

pub(super) fn contains(words: &str, phrases: &[&str]) -> bool {
    phrases.iter().any(|p| {
        words.match_indices(p).any(|(at, s)| {
            (at == 0 || words[..at].ends_with(' '))
                && (at + s.len() == words.len() || words[at + s.len()..].starts_with(' '))
        })
    })
}

/// The minutes from UTC of a time zone the words name.
pub(super) fn zone_named(words: &str) -> Option<i32> {
    let text = normalize(words);
    [("wib", 420), ("wita", 480), ("wit", 540), ("utc", 0)]
        .into_iter()
        .rfind(|(zone, _)| contains(&text, &[zone]))
        .map(|(_, offset)| offset)
}

pub(super) const EVERY: [&str; 4] = ["every", "each", "tiap", "setiap"];

const DUE_TOMORROW: &[&str] = &[
    "due tomorrow",
    "for tomorrow",
    "jatuh tempo besok",
    "tenggat besok",
    "untuk besok",
];

const NUMBERS: [[&str; 2]; 12] = [
    ["one", "satu"],
    ["two", "dua"],
    ["three", "tiga"],
    ["four", "empat"],
    ["five", "lima"],
    ["six", "enam"],
    ["seven", "tujuh"],
    ["eight", "delapan"],
    ["nine", "sembilan"],
    ["ten", "sepuluh"],
    ["eleven", "sebelas"],
    ["twelve", "duabelas"],
];

pub(super) fn number(word: &str) -> Option<u32> {
    word.parse().ok().or_else(|| {
        let at = NUMBERS.iter().position(|names| names.contains(&word))?;
        Some(at as u32 + 1)
    })
}

pub(super) fn day(word: &str) -> Option<u8> {
    let word = if word == "ahad" { "minggu" } else { word };
    (0..7).find(|i| {
        let english = DAYS[usize::from(*i)].to_lowercase();
        word == ID_DAYS[usize::from(*i)] || word.strip_suffix('s').unwrap_or(word) == english
    })
}

/// Splits "senin-jumat" and "senin/kamis" so each day is its own token.
pub(super) fn day_tokens(text: &str) -> Vec<&str> {
    let mut tokens = Vec::new();
    for word in text.split_whitespace() {
        let pair = [("-", "-"), ("–", "-"), ("/", "dan")]
            .iter()
            .find_map(|(mark, link)| {
                let (a, b) = word.split_once(mark)?;
                (day(a).is_some() && day(b).is_some()).then_some([a, link, b])
            });
        match pair {
            Some(parts) => tokens.extend(parts),
            None => tokens.push(word),
        }
    }
    tokens
}

#[derive(Default)]
pub(super) struct Days {
    /// Days for the schedule or a one-time check.
    pub mask: u8,
    /// A bare "minggu", which can be Sunday or a week.
    pub unsure: bool,
    /// A named day limits due dates, as in "due Friday".
    due: bool,
    /// The limit is a range, as in "due by Friday".
    until: bool,
}

pub(super) fn days(text: &str) -> Days {
    let tokens = day_tokens(text);
    let word = |i: usize| tokens.get(i).copied().unwrap_or("");
    let filler = |w: &str| ["hari", "on", "pada", "di", "the"].contains(&w);
    // "Minggu ini" and "minggu depan" are weeks, not Sundays.
    let week = |i: usize| {
        word(i) == "minggu"
            && [
                "ini",
                "lalu",
                "depan",
                "kemarin",
                "sebelumnya",
                "berikutnya",
                "sekali",
            ]
            .contains(&word(i + 1))
    };
    let (mut anchored, mut plain, mut due) = (0u8, 0u8, 0u8);
    let mut result = Days::default();
    let mut i = 0;
    while i < tokens.len() {
        let Some(first) = day(tokens[i]) else {
            i += 1;
            continue;
        };
        let mut lead = i;
        while lead > 0 && filler(word(lead - 1)) {
            lead -= 1;
        }
        let before = if lead > 0 { word(lead - 1) } else { "" };
        let named = i > 0 && word(i - 1) == "hari" || word(i) != "minggu";
        let mut mask = 1u8 << first;
        let (mut last, mut linked, mut end) = (first, false, i + 1);
        loop {
            let link = word(end);
            let range = [
                "-", "to", "through", "until", "sampai", "hingga", "s/d", "sd",
            ]
            .contains(&link);
            let joined = range || ["dan", "and", "&", "atau", "or", "serta"].contains(&link);
            let mut next = end + usize::from(joined);
            while filler(word(next)) || (joined && EVERY.contains(&word(next))) {
                next += 1;
            }
            let Some(found) = day(word(next)).filter(|_| !week(next)) else {
                break;
            };
            // "Tiap minggu, Senin" can mean a week or a list. Three days in a row are a list.
            if !named && !linked && !joined {
                let more = next + 1 + usize::from(["dan", "and", "&"].contains(&word(next + 1)));
                if next != end || day(word(more)).is_none() {
                    break;
                }
            }
            if range {
                let mut step = last;
                while step != found {
                    step = (step + 1) % 7;
                    mask |= 1 << step;
                }
            }
            mask |= 1 << found;
            (last, linked, end) = (found, true, next + 1);
        }
        if !named && !linked {
            let sunday = !week(i)
                && !matches!(before, "akhir" | "awal" | "per" | "dalam")
                && number(before).is_none();
            result.unsure |= sunday;
            if sunday && day(word(end)).is_some() {
                end += 1;
            }
        } else {
            let limit = [
                "by", "before", "until", "sebelum", "lambat", "sampai", "hingga",
            ]
            .contains(&before);
            result.until |= limit;
            result.due |= limit || matches!(before, "due" | "tempo" | "tenggat" | "deadline");
            if limit || matches!(before, "due" | "tempo" | "tenggat" | "deadline") {
                due |= mask;
            } else if EVERY.contains(&before)
                || matches!(before, "dan" | "and") && anchored != 0
                || tokens[i] != "minggu" && tokens[i].ends_with("days")
            {
                anchored |= mask;
            } else {
                plain |= mask;
            }
        }
        i = end;
    }
    result.mask = [anchored, plain].into_iter().find(|m| *m != 0).unwrap_or(0);
    if result.mask == 0 && !recurs(text) && !result.until {
        result.mask = due;
    }
    result.unsure &= result.mask == 0;
    result
}

/// In "move from Monday to Tuesday" only the part after "to" is the new schedule.
fn moved(text: &str) -> &str {
    [" to ", " ke ", " jadi ", " menjadi "]
        .iter()
        .filter_map(|word| text.split_once(word).map(|(_, rest)| rest))
        .filter(|rest| days(rest).mask != 0)
        .max_by_key(|rest| rest.len())
        .unwrap_or(text)
}

fn has_clock(text: &str) -> bool {
    matches!(clock(text, false), Err(_) | Ok(Some(_)))
}

/// True when the words ask for repetition. "Every overdue task" and "weekly report" do not.
pub(super) fn recurs(text: &str) -> bool {
    let tokens = day_tokens(text);
    let after = |i: usize| tokens.get(i).copied().unwrap_or("");
    let unit = |w: &str| {
        [
            "hari", "day", "week", "minggu", "pekan", "month", "bulan", "year", "tahun", "hour",
            "jam", "minute", "menit", "quarter", "kuartal",
        ]
        .contains(&w.strip_suffix('s').unwrap_or(w))
    };
    let repeated = tokens.iter().enumerate().any(|(i, word)| {
        if word.ends_with("days") && day(word).is_some() {
            return true;
        }
        let next = after(i + 1);
        EVERY.contains(word)
            && (unit(next)
                || day(next).is_some()
                || [
                    "pagi",
                    "siang",
                    "sore",
                    "malam",
                    "morning",
                    "afternoon",
                    "evening",
                    "night",
                    "noon",
                    "midnight",
                    "weekday",
                    "workday",
                    "weekend",
                    "kali",
                    "time",
                ]
                .contains(&next)
                || next == "tanggal" && number(after(i + 2)).is_some()
                || (["other", "single", "akhir", "awal", "tengah"].contains(&next)
                    || number(next).is_some())
                    && (unit(after(i + 2))
                        || day(after(i + 2)).is_some()
                        || after(i + 2) == "malam")
                || next.starts_with(|c: char| c.is_ascii_digit())
                    && next.ends_with(['t', 'd', 'h']))
    });
    let has = |p: &[&str]| contains(text, p);
    let once_per = tokens.windows(2).any(|pair| {
        pair[1] == "sekali"
            && (unit(pair[0]) || matches!(pair[0], "sehari" | "seminggu" | "sebulan"))
    });
    let kind = ["daily", "harian"].iter().any(|word| {
        has(&[word])
            && !["review", "report", "summary", "digest"]
                .iter()
                .any(|name| has(&[&format!("{word} {name}")]))
            && !["laporan", "ringkasan", "tinjauan"]
                .iter()
                .any(|name| has(&[&format!("{name} {word}")]))
    });
    repeated
        || once_per
        || kind
        || (has(&["daily", "harian"]) && has_clock(text))
        || has(&[
            "seterusnya",
            "everyday",
            "hourly",
            "weekdays",
            "rutin",
            "ulangi",
            "repeat",
            "weekly on",
            "weekly at",
            "once a day",
            "once a week",
            "once a month",
        ])
        || (has(&["jadwalkan", "jadwalin", "schedule"])
            && has(&[
                "weekly", "mingguan", "daily", "harian", "monthly", "bulanan",
            ]))
}

/// Repeats that a saved job cannot express.
pub(super) fn unsupported(text: &str) -> bool {
    let tokens = day_tokens(text);
    let after = |i: usize| tokens.get(i).copied().unwrap_or("");
    let long = |w: &str| {
        [
            "hari", "day", "week", "minggu", "pekan", "month", "bulan", "year", "tahun", "quarter",
            "kuartal",
        ]
        .contains(&w.strip_suffix('s').unwrap_or(w))
    };
    tokens.iter().enumerate().any(|(i, word)| {
        let next = after(i + 1);
        EVERY.contains(word)
            && ([
                "other", "month", "bulan", "year", "tahun", "quarter", "kuartal",
            ]
            .contains(&next.strip_suffix('s').unwrap_or(next))
                || next == "tanggal" && number(after(i + 2)).is_some()
                || number(next).is_some_and(|n| n > 1) && long(after(i + 2))
                || next.starts_with(|c: char| c.is_ascii_digit())
                    && ["st", "nd", "rd", "th"]
                        .iter()
                        .any(|end| next.ends_with(end)))
            || number(word).is_some_and(|n| n > 1) && long(next) && after(i + 2) == "sekali"
    }) || contains(
        text,
        &[
            "sebulan sekali",
            "once a month",
            "of the month",
            "selang sehari",
            "biweekly",
        ],
    ) || (contains(text, &["jadwalkan", "jadwalin", "schedule"])
        && contains(text, &["monthly", "bulanan"]))
}

/// Converts an hour with a day part such as "siang" or "at night" to 24 hours.
fn day_part(hour: u32, part: &str) -> u32 {
    if hour == 0 || hour > 12 {
        return hour;
    }
    let morning = match part {
        "am" | "a.m" | "pagi" | "subuh" | "dini" | "morning" => true,
        "siang" | "noon" => matches!(hour, 10 | 11),
        "malam" | "night" | "midnight" | "tonight" => hour == 12 || hour <= 4,
        _ => false,
    };
    hour % 12 + if morning { 0 } else { 12 }
}

/// Reads the last clock time. With `ask`, times that limit due dates are skipped
/// and an hour without a day part is an error that asks which one is meant.
fn clock(text: &str, ask: bool) -> Result<Option<u32>, String> {
    let tokens: Vec<_> = text.split_whitespace().collect();
    let word = |i: usize| tokens.get(i).copied().unwrap_or("");
    let part = |w: &&str| {
        [
            "pagi",
            "siang",
            "sore",
            "malam",
            "subuh",
            "dini",
            "morning",
            "afternoon",
            "evening",
            "night",
            "tonight",
            "noon",
            "midnight",
        ]
        .contains(w)
    };
    for index in (0..tokens.len()).rev() {
        let raw = tokens[index];
        let token = raw
            .strip_suffix("am")
            .or_else(|| raw.strip_suffix("pm"))
            .filter(|rest| rest.ends_with(|c: char| c.is_ascii_digit()))
            .unwrap_or(raw);
        let explicit = raw != token;
        let (h, m) = token
            .split_once(['.', ':'])
            .map_or((token, None), |(h, m)| (h, Some(m)));
        let Some(mut hour) = number(h) else {
            continue;
        };
        let meridiem = matches!(word(index + 1), "am" | "pm" | "a.m" | "p.m");
        let previous = if index > 0 { word(index - 1) } else { "" };
        let half = previous == "setengah" || previous == "past" && word(index.max(2) - 2) == "half";
        let digits = h.starts_with(|c: char| c.is_ascii_digit());
        let named = matches!(previous, "at" | "jam" | "pukul")
            || digits && matches!(previous, "ke" | "to") && word(index.max(2) - 2) != "up";
        if m.is_none() && !explicit && !meridiem && !half && !named {
            continue;
        }
        let mut minute = m.unwrap_or("0").parse::<u32>().unwrap_or(99);
        if hour > 23 || minute > 59 || m.is_some_and(|m| m.len() != 2) {
            return Err(t("Invalid local time").into());
        }
        if ask {
            let mut lead = index;
            while lead > 0
                && [
                    "jam", "pukul", "at", "hari", "ini", "today", "on", "tomorrow", "besok",
                ]
                .contains(&word(lead - 1))
                || lead > 0 && day(word(lead - 1)).is_some()
            {
                lead -= 1;
            }
            let due = [
                "due", "tempo", "tenggat", "deadline", "before", "by", "sebelum",
            ];
            if lead > 0 && due.contains(&word(lead - 1)) {
                continue;
            }
        }
        if half {
            minute = 30;
        }
        // Indonesian "setengah 9" is half an hour before nine.
        if previous == "setengah" {
            hour = if hour == 1 {
                12
            } else {
                hour.saturating_sub(1)
            };
        } else if m.is_none()
            && let Some(extra) = number(word(index + 2)).filter(|n| (1..60).contains(n))
        {
            match word(index + 1) {
                "lewat" | "lebih" => minute = extra,
                "kurang" => {
                    hour = if hour == 1 {
                        12
                    } else {
                        hour.saturating_sub(1)
                    };
                    minute = 60 - extra;
                }
                _ => {}
            }
        }
        let rest = &tokens[index + 1..];
        let near = rest
            .iter()
            .find(|w| {
                !(EVERY.contains(w)
                    || number(w).is_some()
                    || day(w).is_some()
                    || [
                        "wib", "wita", "wit", "utc", "in", "the", "at", "o'clock", "hari",
                        "tengah", "lewat", "lebih", "kurang", "besok", "tomorrow",
                    ]
                    .contains(*w))
            })
            .filter(|w| part(w));
        let earlier = tokens[..index].iter().rev().find(|w| part(w));
        let later = rest.iter().find(|w| m.is_none() && part(w));
        let period = if explicit {
            Some(&raw[token.len()..])
        } else if meridiem {
            Some(word(index + 1))
        } else {
            near.or(earlier).or(later).copied()
        };
        if let Some(part) = period {
            hour = day_part(hour, part);
        } else if ask && m.is_none() && !h.starts_with('0') && (1..=12).contains(&hour) {
            return Err(t("Which time do you mean, {0} or {1}?")
                .replace("{0}", &format!("{:02}:{minute:02}", hour % 12))
                .replace("{1}", &format!("{:02}:{minute:02}", hour % 12 + 12)));
        }
        return Ok(Some(hour * 60 + minute));
    }
    if ask && contains(text, &["midnight", "tengah malam"]) {
        return Ok(Some(0));
    }
    if ask && contains(text, &["noon", "tengah hari"]) {
        return Ok(Some(12 * 60));
    }
    Ok(None)
}

/// A clock without a day part, read the way people plan work: 1 to 5 is the afternoon.
pub(super) fn assumed_clock(text: &str) -> Result<Option<u32>, String> {
    clock(text, true).or_else(|_| {
        let read = clock(text, false)?;
        Ok(read.map(|minute| match minute {
            60..360 => minute + 12 * 60,
            _ => minute,
        }))
    })
}

pub(super) fn interval(text: &str) -> Result<Option<u32>, String> {
    let words = text.split_whitespace().collect::<Vec<_>>();
    for (i, word) in words.iter().enumerate() {
        let next = words.get(i + 1).copied().unwrap_or("");
        let after = words.get(i + 2).copied().unwrap_or("");
        // "Setiap jam 8" is a daily time, not an hourly check.
        let timed = after == "setengah"
            || after.starts_with(|c: char| c.is_ascii_digit())
            || number(after).is_some();
        if *word == "hourly" || EVERY.contains(word) && (next == "hour" || next == "jam" && !timed)
        {
            return Ok(Some(60));
        }
        if !EVERY.contains(word) {
            continue;
        }
        let Some(n) = number(next) else {
            continue;
        };
        let unit = match after {
            "menit" | "minute" | "minutes" => 1,
            "jam" | "hour" | "hours" => 60,
            _ => continue,
        };
        return n
            .checked_mul(unit)
            .filter(|m| (1..=10080).contains(m))
            .map(Some)
            .ok_or_else(|| t("Invalid local time").into());
    }
    Ok(None)
}

fn next_date(from: NaiveDate, mask: u8) -> NaiveDate {
    (0..7)
        .map(|n| from + Duration::days(n))
        .find(|date| mask & (1 << date.weekday().num_days_from_monday()) != 0)
        .unwrap_or(from)
}

impl Job {
    /// True when the words ask for a repeating job, not a single answer.
    pub fn repeats(words: &str) -> bool {
        recurs(&normalize(words))
    }

    /// Joins a short time or day reply to the request that asked for it.
    pub fn answer(request: &str, reply: &str) -> Option<String> {
        let text = normalize(reply);
        let tokens = day_tokens(&text);
        let digit = text.starts_with(|c: char| c.is_ascii_digit());
        let timing = |w: &&str| {
            day(w).is_some()
                || number(w).is_some()
                || EVERY.contains(w)
                || w.starts_with(|c: char| c.is_ascii_digit())
                || [
                    "hari",
                    "day",
                    "on",
                    "at",
                    "pada",
                    "jam",
                    "pukul",
                    "dan",
                    "and",
                    "sampai",
                    "to",
                    "pagi",
                    "siang",
                    "sore",
                    "malam",
                    "am",
                    "pm",
                    "in",
                    "the",
                    "morning",
                    "afternoon",
                    "evening",
                    "night",
                    "wib",
                    "wita",
                    "wit",
                    "utc",
                ]
                .contains(w)
        };
        if tokens.is_empty() || !(digit || text.starts_with("jam ") || tokens.iter().all(timing)) {
            return None;
        }
        // The mark keeps the reply apart from words such as "deadline" before it.
        let rest = text
            .trim_start_matches("setiap ")
            .trim_start_matches("tiap ")
            .trim_start_matches("every ")
            .trim_start_matches("on ")
            .trim_start_matches("pada ")
            .trim_start_matches("hari ");
        let lead = rest.split_whitespace().next().unwrap_or("");
        Some(
            if day_tokens(lead).first().is_some_and(|w| day(w).is_some()) {
                let every = if Self::repeats(request) {
                    "setiap "
                } else {
                    ""
                };
                format!("{request} · {every}hari {rest}")
            } else if digit {
                format!("{request} · jam {text}")
            } else {
                format!("{request} · {text}")
            },
        )
    }

    /// Explains the part of the request that this job does not cover.
    pub fn gap(&self) -> Option<&'static str> {
        let text = normalize(&self.request);
        let named = days(&text);
        if matches!(self.trigger, Trigger::Watch(_)) {
            return (recurs(&text) && (named.mask != 0 || has_clock(&text))).then(|| {
                t("Due date changes are watched while Vestra is running, not at a set time.")
            });
        }
        let window = named.until
            || contains(
                &text,
                &[
                    "this week",
                    "next week",
                    "this month",
                    "next month",
                    "minggu ini",
                    "minggu depan",
                    "pekan ini",
                    "pekan depan",
                    "bulan ini",
                    "bulan depan",
                ],
            )
            || !self.immediate() && (named.due || contains(&text, DUE_TOMORROW));
        (self.output == Output::Brief && window).then(|| {
            t("I can’t filter by that due date range yet. This covers overdue tasks and tasks due today.")
        })
    }
}

fn project<'a>(text: &str, projects: &'a [Project]) -> Result<Option<&'a Project>, String> {
    let Some(rest) = ["proyek ", "project ", "projek "]
        .iter()
        .find_map(|p| text.split_once(p).map(|(_, s)| s))
    else {
        if contains(text, &["proyek", "project", "projek"]) {
            return Err(t("Which project should I use?").into());
        }
        return Ok(None);
    };
    let mut options: Vec<_> = projects
        .iter()
        .filter(|p| {
            let name = normalize(&p.name);
            rest.strip_prefix(&name)
                .is_some_and(|tail| tail.is_empty() || tail.starts_with(' '))
        })
        .collect();
    options.sort_by_key(|p| std::cmp::Reverse(p.name.len()));
    match options.as_slice() {
        [] => Err(t("Which project should I use?").into()),
        [a, b, ..] if a.name.len() == b.name.len() => Err(t("Which project should I use?").into()),
        [p, ..] => Ok(Some(*p)),
    }
}

fn watch_target(job: &mut Job, text: &str, tasks: &[Task]) -> Result<(), String> {
    if contains(
        text,
        &[
            "semua tugas",
            "semua task",
            "all tasks",
            "all deadlines",
            "all due dates",
            "semua tenggat",
        ],
    ) {
        job.task = None;
        job.task_name.clear();
        return Ok(());
    }
    let candidates: Vec<_> = tasks
        .iter()
        .filter(|v| {
            v.deleted_at.is_none()
                && !matches!(v.status.as_str(), "done" | "cancelled")
                && job.project.is_none_or(|p| v.project_id == Some(p))
        })
        .collect();
    let mut named: Vec<_> = candidates
        .iter()
        .filter(|v| {
            let title = normalize(&v.title);
            contains(
                text,
                &[&title, &format!("#{}", v.id), &format!("tsk-{:03}", v.id)],
            ) || title.split_whitespace().any(|w| {
                w.len() >= 4
                    && !matches!(
                        w,
                        "kirim"
                            | "send"
                            | "buat"
                            | "task"
                            | "tugas"
                            | "date"
                            | "tanggal"
                            | "review"
                            | "cek"
                            | "deadline"
                            | "tenggat"
                            | "check"
                            | "saya"
                            | "pesan"
                            | "draf"
                            | "draft"
                            | "klien"
                    )
                    && contains(text, &[w])
            })
        })
        .collect();
    // "Rapat vendor" in full wins over "Rapat tim", which only shares a word with it.
    let whole = |v: &Task| {
        let title = normalize(&v.title);
        (title.contains(' ') && contains(text, &[&title])).then_some(title.len())
    };
    if let Some(longest) = named.iter().filter_map(|v| whole(v)).max() {
        named.retain(|v| whole(v) == Some(longest));
    }
    let selected = match named.as_slice() {
        [v] => Some(**v),
        [] if job.project.is_some() && contains(text, &["proyek", "project", "projek"]) => {
            job.task = None;
            job.task_name.clear();
            return Ok(());
        }
        [] => candidates
            .iter()
            .find(|v| Some(v.id) == job.task.or(job.reference))
            .copied(),
        _ => None,
    };
    let task = selected.ok_or_else(|| t("Which task or project should I monitor?").to_owned())?;
    job.task = Some(task.id);
    job.task_name = task.title.clone();
    Ok(())
}

#[cfg(test)]
pub fn parse(
    words: &str,
    bot: i64,
    projects: &[Project],
    tasks: &[Task],
    previous: Option<&Job>,
) -> Option<Result<Job, String>> {
    parse_at(words, bot, projects, tasks, previous, Local::now())
}

pub fn parse_at(
    words: &str,
    bot: i64,
    projects: &[Project],
    tasks: &[Task],
    previous: Option<&Job>,
    now: DateTime<Local>,
) -> Option<Result<Job, String>> {
    let previous = previous.filter(|j| j.bot == bot && j.web_url().is_none() && j.ask().is_none());
    let text = normalize(words);
    let has = |p: &[&str]| contains(&text, p);
    if [
        "buat tugas ",
        "buatkan tugas ",
        "tambah tugas ",
        "buat task ",
        "create a task ",
        "create task ",
        "add task ",
        "add a task ",
        "/task ",
        "jadwalkan tugas ",
        "schedule task ",
        "pecah tugas ",
        "split task ",
    ]
    .iter()
    .any(|prefix| text.starts_with(prefix))
    {
        return None;
    }
    // A task called "Rapat vendor" can be watched like any other.
    let topic = tasks
        .iter()
        .map(|task| normalize(&task.title))
        .filter(|title| title.contains(' '))
        .fold(text.clone(), |text, title| text.replace(&title, " "));
    if contains(&topic, &[
        "web",
        "situs",
        "website",
        "email",
        "rapat",
        "meeting",
        "notes",
        "catatan",
        "file",
        "dokumen",
        "document",
        "stop",
        "jeda",
        "pause",
        "batalkan",
        "cancel",
        "cari keputusan",
        "search",
        "cari di",
        "bot baru",
        "buat bot",
        "create bot",
    ]) {
        return None;
    }
    let tomorrow = has(&["besok", "tomorrow"]);
    let first = has(&[
        "mulai kerja",
        "first open",
        "open vestra",
        "buka vestra",
        "membuka vestra",
        "start work",
    ]);
    let recurring = recurs(&text);
    let deadline = has(&[
        "tenggat",
        "deadline",
        "deadlines",
        "due dates",
        "due date",
        "tanggal",
        "date",
        "jatuh tempo",
    ]);
    let monitoring = deadline
        && has(&[
            "pantau",
            "monitor",
            "awasi",
            "if",
            "when the deadline changes",
            "kalau",
            "jika",
            "watch",
            "kabarin",
            "beri tahu",
            "alert",
            "notify",
            "berubah",
            "mundur",
            "changes",
            "postponed",
            "moves later",
        ]);
    let priority = has(&[
        "prioritas",
        "prioritasnya",
        "priorities",
        "priority",
        "terpenting",
        "paling penting",
        "most important",
        "mulai dari mana",
        "where should i start",
        "what should i do first",
        "what should i start",
        "what should i work on",
        "apa yang perlu aku kerjakan",
        "apa yang harus aku kerjakan",
        "what to do first",
        "top three",
        "top 3",
    ]);
    let overdue = has(&["telat", "terlambat", "overdue", "late", "lewat tenggat"]);
    let tasks_asked = has(&[
        "tugas",
        "task",
        "tasks",
        "daily review",
        "tinjauan harian",
        "jatuh tempo",
        "due today",
        "due tomorrow",
    ]);
    let report = has(&[
        "ringkas",
        "ringkasan",
        "laporan",
        "summary",
        "report",
        "review",
        "siapin",
        "siapkan",
        "show",
        "list",
        "tampilkan",
        "cek",
        "periksa",
        "check",
        "ada",
        "what",
        "apa",
        "lihat",
        "pilih",
        "apa saja",
        "give me",
        "apa yang",
        "kapan",
        "deadline",
        "tenggat",
    ]);
    let additional = has(&["also", "another", "additional", "tambahkan juga", "tambah lagi", "buat lagi", "juga setiap", "jadwal baru"]);
    let previous = previous.filter(|_| !additional);
    let adjusting = previous.is_some()
        && (recurring
            || first
            || has(&[
                "geser",
                "ganti",
                "ubah",
                "pindah",
                "reschedule",
                "move",
                "change",
                "shift",
                "instead",
                "hari kerja",
                "weekday",
                "hanya",
                "saja",
                "aja",
                "seperti tadi",
                "kayak tadi",
                "like before",
                "same as before",
                "like last time",
                "only",
            ])
            || text.chars().next().is_some_and(|c| c.is_ascii_digit()));
    let once_like_before = !recurring
        && !first
        && has(&[
            "seperti tadi",
            "kayak tadi",
            "like before",
            "like last time",
            "same as before",
        ]);
    let workdays = has(&["hari kerja", "weekday", "weekdays", "workdays", "workday"]);
    let routine = !once_like_before
        && (recurring
            || first
            || (adjusting
                && (workdays
                    || previous.is_some_and(|job| {
                        matches!(job.trigger, Trigger::Regular(..) | Trigger::Interval(_))
                    }))));
    let rescheduled = adjusting
        && !routine
        && !once_like_before
        && previous.is_some_and(|job| matches!(job.trigger, Trigger::Once(..)));
    let moving = adjusting
        && has(&[
            "geser",
            "ganti",
            "ubah",
            "pindah",
            "reschedule",
            "move",
            "change",
            "shift",
        ]);
    let named = days(if moving { moved(&text) } else { &text });
    let later = !routine
        && (tomorrow || named.mask != 0)
        && has(&[
            "tolong cek",
            "tolong periksa",
            "please check",
            "remind me",
            "ingatkan",
            "check which",
            "check for",
            "please review",
            "please tell me",
        ]);
    let routine_report = has(&[
        "ringkas",
        "ringkasan",
        "laporan",
        "summary",
        "report",
        "review",
        "tiga poin",
        "three points",
        "briefing",
        "digest",
        "rangkum",
    ]);
    let standalone = monitoring
        || priority
        || overdue
        || (tasks_asked && (routine || report || tomorrow))
        || (routine && routine_report);
    if !(standalone || adjusting) {
        return None;
    }
    let parsed: Result<(Job, bool), String> = (|| {
        let mut job = if adjusting || monitoring {
            previous.cloned().unwrap_or_else(|| Job::new(bot, words))
        } else {
            Job::new(bot, words)
        };
        let mut retimed_any = false;
        job.request = words.to_owned();
        job.english |= has(&[
            "in english",
            "use english",
            "bahasa inggris",
            "pakai inggris",
        ]);
        if once_like_before {
            job.id = 0;
            job.trigger = Trigger::Now;
            job.last = None;
            job.original = job.request.clone();
        }
        if monitoring && !job.monitoring() {
            job.id = 0;
            job.enabled = true;
            job.last = None;
            job.original = job.request.clone();
            job.filter.clear();
        }
        if let Some(p) = project(&text, projects)? {
            if job.project != Some(p.id) {
                job.task = None;
                job.reference = None;
                job.task_name.clear();
            }
            job.restrict(p);
        }
        if monitoring || (adjusting && job.monitoring() && !recurring) {
            watch_target(&mut job, &text, tasks)?;
            let postponed = has(&[
                "mundur",
                "diundur",
                "ditunda",
                "postponed",
                "postpone",
                "delayed",
                "moves later",
                "pushed back",
                "slips",
                "gets later",
            ]);
            job.trigger = Trigger::Watch(
                postponed
                    || (job.trigger == Trigger::Watch(true) && !has(&["semua", "all", "any"])),
            );
            job.output = Output::Brief;
            job.draft = has(&[
                "draf", "draft", "pesan", "message", "balasan", "response", "reply",
            ]) || job.draft;
            return Ok((job, true));
        }
        let minute = clock(&text, routine || later || rescheduled)?;
        job.zone = zone_named(&text).or(job.zone);
        if !routine && named.unsure {
            return Err(t("Do you mean Sunday or another day of the week?").into());
        }
        if !routine && named.mask.count_ones() > 1 {
            return Err(t("Which day of the week should I use?").into());
        }
        let local = job.local(now);
        let mut day = local.date() + Duration::days(i64::from(tomorrow));
        if !routine && !tomorrow && named.mask != 0 {
            let passed = (later || rescheduled)
                && minute.is_some_and(|m| m <= local.hour() * 60 + local.minute());
            day = next_date(day + Duration::days(i64::from(passed)), named.mask);
        }
        if has(&["invoice", "invoices"]) {
            job.filter = "invoice".into();
        }
        // Overdue tasks together with those of today are what a brief shows.
        let both = overdue
            && has(&[
                "due today", "tempo hari ini", "tenggat hari ini", "tenggatnya hari ini", "deadline hari ini",
                "dan hari ini", "sama hari ini", "and today",
            ]);
        if both {
            job.output = Output::Brief;
        } else if overdue {
            job.output = Output::Overdue;
        } else if priority || has(&["tiga poin", "three points"]) {
            job.output = Output::Priorities;
        } else if !routine
            && !later
            && !rescheduled
            && (tomorrow
                || minute.is_some()
                || named.mask != 0
                || has(&["due today", "jatuh tempo hari ini"]))
        {
            job.output = Output::Due(day.to_string(), minute);
        } else if !adjusting && (tasks_asked || report) {
            job.output = Output::Brief;
        }
        if later {
            job.trigger = Trigger::Once(
                day.to_string(),
                minute.ok_or_else(|| t("What time should I check?").to_owned())?,
            );
        } else if rescheduled && let Trigger::Once(date, time) = &mut job.trigger {
            if tomorrow || named.mask != 0 {
                *date = day.to_string();
            }
            *time = minute.unwrap_or(*time);
        } else if routine {
            if unsupported(&text) {
                return Err(t("I can’t repeat every few days, weeks or months yet. Choose days of the week, or an interval in minutes or hours.").into());
            }
            let every_day = has(&["setiap hari", "tiap hari", "every day", "everyday"]);
            let weekend = has(&["weekend", "weekends", "akhir pekan", "akhir minggu"]);
            let retimed = recurring
                || first
                || tomorrow
                || workdays
                || weekend
                || named.unsure
                || named.mask != 0
                || minute.is_some();
            retimed_any = retimed;
            if !retimed {
                return Ok((job, false));
            }
            if let Some(minutes) = interval(&text)? {
                job.trigger = Trigger::Interval(minutes);
            } else {
                let (old_days, old_time) = match job.trigger {
                    Trigger::Regular(days, minute) => (days, minute),
                    _ => (DAILY, None),
                };
                let days = if named.mask != 0 {
                    named.mask
                } else if workdays {
                    WEEKDAYS
                } else if weekend {
                    WEEKEND
                } else if every_day {
                    DAILY
                } else if named.unsure {
                    return Err(t("Do you mean Sunday or another day of the week?").into());
                } else if recurring
                    && has(&[
                        "every week",
                        "each week",
                        "once a week",
                        "weekly",
                        "mingguan",
                        "seminggu sekali",
                        "minggu sekali",
                        "setiap pekan",
                        "tiap pekan",
                        "awal minggu",
                    ])
                {
                    return Err(t("Which day of the week should I use?").into());
                } else if has(&["daily", "harian"]) {
                    DAILY
                } else {
                    old_days
                };
                let time = if first { None } else { minute.or(old_time) };
                job.trigger = Trigger::Regular(days, time);
            }
            job.plan_start(now, tomorrow && !has(DUE_TOMORROW));
        }
        Ok((job, retimed_any))
    })();
    match parsed {
        Err(e) => Some(Err(e)),
        Ok((job, retimed_any)) => {
            if !standalone && !once_like_before && !retimed_any
                && let Some(prev) = previous
                && job.project == prev.project
                && job.english == prev.english
                && job.filter == prev.filter
                && job.output == prev.output
                && job.zone == prev.zone
                && job.trigger == prev.trigger
                && job.draft == prev.draft
                && job.task == prev.task
            {
                return None;
            }
            Some(Ok(job))
        }
    }
}

impl Fleet {
    pub fn pause_match(&self, words: &str, bot: i64) -> Option<Result<i64, String>> {
        let text = normalize(words);
        if !contains(&text, &["stop", "pause", "jeda", "hentikan", "berhenti"]) {
            return None;
        }
        let monitor = contains(
            &text,
            &[
                "pantau",
                "pemantauan",
                "monitor",
                "monitoring",
                "tenggat",
                "deadline",
            ],
        );
        let report = contains(
            &text,
            &["laporan", "ringkasan", "report", "summary", "prioritas"],
        );
        let named = days(&text);
        let day = match named.mask {
            0 if named.unsure => Some(1 << 6),
            0 => None,
            mask => Some(mask),
        };
        if !monitor && !report && day.is_none() {
            return None;
        }
        let result: Vec<_> = self
            .jobs
            .iter()
            .filter(|j| j.bot == bot && j.enabled)
            .filter(|j| !monitor || j.monitoring())
            .filter(|j| !report || !j.monitoring())
            .filter(|j| day.is_none_or(|day| matches!(j.trigger,Trigger::Regular(d,_) if day==d)))
            .filter(|j| {
                !contains(&text, &["project", "proyek"])
                    || (!j.project_name.is_empty()
                        && contains(&text, &[&normalize(&j.project_name)]))
            })
            .collect();
        Some(match result.as_slice() {
            [job] => Ok(job.id),
            _ => Err(t("Which job should I pause?").to_owned()),
        })
    }
}
