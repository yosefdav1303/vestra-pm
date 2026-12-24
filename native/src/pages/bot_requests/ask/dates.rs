//! Reads a day, a range of days or a clock time from a message, in Indonesian and English.

use super::words::{Word, says};
use crate::i18n::t;
use chrono::{DateTime, Datelike, Duration, Local, NaiveDate, NaiveTime};
use std::ops::Range;

/// The days a message names. `until` is the first day after them.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Span {
    pub from: Option<NaiveDate>,
    pub until: Option<NaiveDate>,
    /// Morning, noon, afternoon or evening of that day, when it was said.
    pub part: Option<NaiveTime>,
}

impl Span {
    pub fn day(&self) -> Option<NaiveDate> {
        let from = self.from?;
        (self.until == from.succ_opt()).then_some(from)
    }

    pub fn holds(&self, day: NaiveDate) -> bool {
        self.from.is_none_or(|from| day >= from) && self.until.is_none_or(|until| day < until)
    }
}

/// What the message is about decides which day a bare "Jumat" or "tanggal 5" means.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Ask {
    /// Something that is planned.
    Ahead,
    /// Something that is over.
    Past,
    /// The day something should move to.
    Target,
}

const DAYS: [&str; 7] = ["senin", "selasa", "rabu", "kamis", "jumat", "sabtu", "sunday"];
const MONTHS: [&str; 12] = [
    "januari january jan",
    "februari february feb pebruari",
    "maret march mar",
    "april apr",
    "mei may",
    "juni june jun",
    "juli july jul",
    "agustus august aug agu agt",
    "september sept sep",
    "oktober october oct okt",
    "november nov nopember",
    "desember december dec des",
];
const NUMBERS: [&str; 10] = [
    "satu one sebuah",
    "dua two",
    "tiga three",
    "empat four",
    "lima five",
    "enam six",
    "tujuh seven",
    "delapan eight",
    "sembilan nine",
    "sepuluh ten",
];

fn listed(table: &[&str], word: &str) -> Option<u32> {
    table
        .iter()
        .position(|forms| forms.split(' ').any(|form| form == word))
        .map(|at| at as u32 + 1)
}

pub(super) fn number(word: &Word) -> Option<i64> {
    if word.used {
        return None;
    }
    let digits = ["st", "nd", "rd", "th"]
        .iter()
        .find_map(|end| word.typed.strip_suffix(end))
        .unwrap_or(&word.typed);
    (digits.len() <= 4)
        .then(|| digits.parse().ok())
        .flatten()
        .or_else(|| listed(&NUMBERS, &word.typed).map(i64::from))
}

fn plus(day: NaiveDate, days: i64) -> NaiveDate {
    day.checked_add_signed(Duration::days(days)).unwrap_or(day)
}

/// The first day of the month that lies `months` after the month of `day`.
fn month(day: NaiveDate, months: i32) -> NaiveDate {
    let index = day.year() * 12 + day.month0() as i32 + months;
    NaiveDate::from_ymd_opt(index.div_euclid(12), index.rem_euclid(12) as u32 + 1, 1).unwrap_or(day)
}

fn monday(day: NaiveDate) -> NaiveDate {
    plus(day, -i64::from(day.weekday().num_days_from_monday()))
}

struct Reader<'a> {
    words: &'a [Word],
    today: NaiveDate,
    ask: Ask,
}

type Found = (usize, NaiveDate, NaiveDate);

impl Reader<'_> {
    fn says(&self, at: usize, phrase: &str) -> bool {
        says(self.words, at, phrase)
    }

    fn is(&self, at: usize, meaning: &str) -> bool {
        self.says(at, meaning)
    }

    fn typed(&self, at: usize) -> &str {
        self.words.get(at).filter(|w| !w.used).map_or("", |w| &w.typed)
    }

    fn number(&self, at: usize) -> Option<i64> {
        self.words.get(at).and_then(number)
    }

    /// How many days a unit has, for "2 minggu lagi".
    fn unit(&self, at: usize, count: i64, from: NaiveDate) -> Option<NaiveDate> {
        let word = self.words.get(at).filter(|w| !w.used)?;
        match word.is {
            "hari" => Some(plus(from, count)),
            "minggu" | "pekan" => Some(plus(from, count * 7)),
            "bulan" => {
                let first = month(from, i32::try_from(count).ok()?);
                (0..4).find_map(|back| first.with_day(from.day().checked_sub(back)?))
            }
            _ => None,
        }
    }

    /// "3 hari lagi", "2 weeks ago", "7 hari terakhir", "next 3 days".
    fn counted(&self, at: usize) -> Option<Found> {
        let one = |len, day| Some((len, day, plus(day, 1)));
        let (count, unit, len) = match self.words.get(at)?.is {
            _ if self.words[at].used => return None,
            "seminggu" => (7, None, 1),
            "sebulan" => (30, None, 1),
            _ => (self.number(at)?, Some(at + 1), 2),
        };
        let moved = |sign: i64| match unit {
            Some(unit) => self.unit(unit, count * sign, self.today),
            None => Some(plus(self.today, count * sign)),
        };
        let end = moved(1)?;
        let next = at + len;
        let lead = |word: &str| at > 0 && self.is(at - 1, word);
        if self.is(next, "lagi") || self.is(next, "dari") && self.typed(next + 1) == "now" {
            return one(len + if self.is(next, "lagi") { 1 } else { 2 }, end);
        }
        if self.says(next, "ke depan") || self.says(next, "depan") {
            let extra = if self.is(next, "ke") { 2 } else { 1 };
            return Some((len + extra, self.today, plus(end, 1)));
        }
        if self.says(next, "ke belakang") || self.is(next, "terakhir") || lead("terakhir") {
            let extra = usize::from(!lead("terakhir")) * if self.is(next, "ke") { 2 } else { 1 };
            return Some((len + extra, plus(moved(-1)?, 1), plus(self.today, 1)));
        }
        if self.is(next, "lalu") || self.typed(next) == "yang" && self.is(next + 1, "lalu") {
            let extra = if self.is(next, "lalu") { 1 } else { 2 };
            return one(len + extra, moved(-1)?);
        }
        if lead("depan") {
            return Some((len, self.today, plus(end, 1)));
        }
        if lead("lalu") {
            return Some((len, plus(moved(-1)?, 1), plus(self.today, 1)));
        }
        if lead("dalam") || lead("di") && self.ask == Ask::Target {
            return match self.ask {
                Ask::Target => one(len, end),
                _ => Some((len, self.today, plus(end, 1))),
            };
        }
        None
    }

    fn weekday(&self, at: usize) -> Option<Found> {
        let lead = |word: &str| at > 0 && self.is(at - 1, word);
        let word = self.words.get(at).filter(|w| !w.used)?;
        // "Minggu" is Sunday only when it can not be a week.
        let sunday = word.is == "minggu"
            && !["ini", "depan", "lalu", "terakhir"].iter().any(|next| self.is(at + 1, next))
            && (lead("hari") || self.ask == Ask::Target);
        let index = if sunday {
            6
        } else {
            DAYS.iter().position(|day| *day == word.is)?
        };
        let same = plus(monday(self.today), index as i64);
        let past = self.ask == Ask::Past;
        // "Jumat minggu depan" and "Friday next week".
        for unit in ["minggu", "pekan"] {
            for (word, weeks) in [("ini", 0), ("depan", 1), ("lalu", -1)] {
                if self.says(at + 1, &format!("{unit} {word}"))
                    || self.says(at + 1, &format!("{word} {unit}"))
                {
                    let day = plus(same, weeks * 7);
                    return Some((3, day, plus(day, 1)));
                }
            }
        }
        let (len, day) = if self.is(at + 1, "depan") || lead("depan") {
            (1 + usize::from(!lead("depan")), plus(same, 7))
        } else if self.is(at + 1, "ini") || lead("ini") {
            (1 + usize::from(!lead("ini")), same)
        } else if self.is(at + 1, "lalu") || self.is(at + 1, "kemarin") || lead("lalu") {
            let back = if same < self.today { 0 } else { -7 };
            (1 + usize::from(!lead("lalu")), plus(same, back))
        } else if past {
            (1, plus(same, if same <= self.today { 0 } else { -7 }))
        } else {
            let passed = same < self.today || same == self.today && self.ask == Ask::Target;
            (1, plus(same, if passed { 7 } else { 0 }))
        };
        Some((len, day, plus(day, 1)))
    }

    /// "tanggal 5", "5 Januari 2027", "January 5", "5/1/2027", "2027-01-05".
    fn dated(&self, at: usize) -> Option<Found> {
        let one = |len, day: Option<NaiveDate>| day.map(|day| (len, day, plus(day, 1)));
        let typed = self.typed(at);
        if let Ok(day) = NaiveDate::parse_from_str(typed, "%Y-%m-%d") {
            return one(1, Some(day));
        }
        let near = |month: u32, day: u32| {
            let years = match self.ask {
                Ask::Past => [0, -1],
                _ => [0, 1],
            };
            let mut found = years.iter().filter_map(|year| {
                NaiveDate::from_ymd_opt(self.today.year() + year, month, day)
            });
            found.find(|date| match self.ask {
                Ask::Past => *date <= self.today,
                _ => *date >= self.today,
            })
        };
        let year = |at: usize| {
            let year = self.typed(at).parse::<i32>().ok();
            year.filter(|year| (1990..2100).contains(year))
        };
        let parts: Vec<u32> = typed.split(['/', '-']).filter_map(|p| p.parse().ok()).collect();
        if typed.contains(['/', '-']) && typed.split(['/', '-']).count() == parts.len() {
            return match parts[..] {
                [day, month] if self.led(at) || typed.contains('/') => one(1, near(month, day)),
                [day, month, year] => {
                    let year = if year < 100 { 2000 + year } else { year };
                    one(1, NaiveDate::from_ymd_opt(year as i32, month, day))
                }
                _ => None,
            };
        }
        let holiday = match typed {
            "natal" | "christmas" | "xmas" => Some((1, 12, 25)),
            _ if self.is(at, "tahun") && self.typed(at + 1) == "baru" => Some((2, 1, 1)),
            "new" if self.is(at + 1, "tahun") => Some((2, 1, 1)),
            _ => None,
        };
        // "Beli kado natal" keeps its title, "sebelum natal" is a day.
        let day_said = ["sebelum", "sampai", "setelah", "ke", "hari", "tenggat", "jadi"];
        if let Some((len, month, day)) = holiday
            && (self.ask != Ask::Target || at > 0 && day_said.iter().any(|lead| self.is(at - 1, lead)))
        {
            return one(len, near(month, day));
        }
        let day = self.number(at).filter(|n| (1..=31).contains(n)).map(|n| n as u32);
        if let (Some(day), Some(month)) = (day, listed(&MONTHS, self.typed(at + 1))) {
            return match year(at + 2) {
                Some(year) => one(3, NaiveDate::from_ymd_opt(year, month, day)),
                None => one(2, near(month, day)),
            };
        }
        if let Some(day) = day.filter(|_| self.led(at) || typed.ends_with("th")) {
            let step = if self.ask == Ask::Past { -1 } else { 1 };
            let found = (0..13).find_map(|n| {
                let date = month(self.today, n * step).with_day(day)?;
                (if step < 0 { date <= self.today } else { date >= self.today }).then_some(date)
            });
            return one(1, found);
        }
        let named = listed(&MONTHS, typed)?;
        // "31 februari" is no day, and does not mean the whole month either.
        if at > 0 && self.number(at - 1).is_some_and(|n| (1..=31).contains(&n)) {
            return None;
        }
        if let Some(day) = self.number(at + 1).filter(|n| (1..=31).contains(n)) {
            return match year(at + 2) {
                Some(year) => one(3, NaiveDate::from_ymd_opt(year, named, day as u32)),
                None => one(2, near(named, day as u32)),
            };
        }
        // "may", "mar" and "jun" are also other words, so a bare month needs its full name.
        if typed.len() < 4 && !(typed == "mei" || at > 0 && self.is(at - 1, "bulan")) {
            return None;
        }
        let (len, year) = match year(at + 1) {
            Some(year) => (2, year),
            None => {
                let now = self.today.month();
                let year = match self.ask {
                    Ask::Past if named > now => -1,
                    Ask::Past => 0,
                    _ if named < now => 1,
                    _ => 0,
                };
                (1, self.today.year() + year)
            }
        };
        let first = NaiveDate::from_ymd_opt(year, named, 1)?;
        Some((len, first, month(first, 1)))
    }

    fn led(&self, at: usize) -> bool {
        at > 0 && self.is(at - 1, "tanggal")
    }

    fn at(&self, at: usize) -> Option<Found> {
        let day = |len, offset| {
            let day = plus(self.today, offset);
            Some((len, day, plus(day, 1)))
        };
        let week = monday(self.today);
        let weeks = |len, n: i64| Some((len, plus(week, n * 7), plus(week, n * 7 + 7)));
        let months = |len, n| Some((len, month(self.today, n), month(self.today, n + 1)));
        let says = |phrase: &str| self.says(at, phrase);
        if says("hari ini") {
            return day(2, 0);
        }
        if says("harinya") {
            return day(1, 0);
        }
        for part in ["pagi", "siang", "sore", "malam"] {
            if says(&format!("{part} ini")) || says(&format!("ini {part}")) || says(&format!("nanti {part}")) {
                return day(2, 0);
            }
        }
        // "Tadi malam" and "last night" are yesterday, "tadi pagi" is today.
        if says("tadi malam") || says("malam tadi") || self.typed(at) == "last" && self.typed(at + 1) == "night" {
            return day(2, -1);
        }
        if says("semalam") {
            return day(1, -1);
        }
        if ["tadi pagi", "tadi siang", "tadi sore"].iter().any(|phrase| says(phrase)) {
            return day(2, 0);
        }
        if self.typed(at) == "tonight" {
            return day(1, 0);
        }
        if self.typed(at) == "day" && self.typed(at + 1) == "after" && self.is(at + 2, "besok") {
            return day(3, 2);
        }
        if says("besok lusa") {
            return day(2, 2);
        }
        if says("besok") {
            return day(1, 1);
        }
        if says("lusa") {
            return day(1, 2);
        }
        if says("kemarin lusa") {
            return day(2, -2);
        }
        if says("kemarin") {
            return day(1, -1);
        }
        for (phrase, len) in [("akhir pekan", 2), ("akhir minggu", 2), ("weekend", 1)] {
            if says(phrase) || says(&format!("ini {phrase}")) || says(&format!("depan {phrase}")) {
                let led = usize::from(!says(phrase));
                let next = self.is(at + len, "depan") || self.is(at, "depan");
                let tail = usize::from(led == 0 && (next || self.is(at + len, "ini")));
                let from = plus(week, if next { 12 } else { 5 });
                return Some((led + len + tail, from, plus(from, 2)));
            }
        }
        for unit in ["minggu", "pekan", "bulan", "tahun"] {
            for (word, n) in [("ini", 0), ("depan", 1), ("lalu", -1), ("kemarin", -1), ("terakhir", -1)] {
                if !(says(&format!("{unit} {word}")) || says(&format!("{word} {unit}"))) {
                    continue;
                }
                return match unit {
                    "bulan" => months(2, n as i32),
                    "tahun" => {
                        let year = self.today.year() + n as i32;
                        let first = |year| NaiveDate::from_ymd_opt(year, 1, 1);
                        Some((2, first(year)?, first(year + 1)?))
                    }
                    _ => weeks(2, n),
                };
            }
        }
        for (phrase, len) in [("akhir bulan", 2), ("akhir di bulan", 3), ("awal bulan", 2), ("awal di bulan", 3)] {
            let skip = usize::from(says("akhir di the") || says("awal di the"));
            if self.says(at, phrase) || skip > 0 && self.is(at + 3, "bulan") {
                let len = if skip > 0 { 4 } else { len };
                let next = self.is(at + len, "depan");
                let tail = usize::from(next || self.is(at + len, "ini"));
                let first = month(self.today, i32::from(next));
                return if phrase.starts_with("akhir") {
                    let last = plus(month(first, 1), -1);
                    let from = match self.ask {
                        // Asked as a filter, "akhir bulan" is everything up to its last day.
                        Ask::Ahead => first.max(self.today),
                        _ => last,
                    };
                    Some((len + tail, from, plus(last, 1)))
                } else {
                    Some((len + tail, first, plus(first, 1)))
                };
            }
        }
        self.counted(at).or_else(|| self.dated(at)).or_else(|| self.weekday(at))
    }
}

/// The part of the day after a date: "besok pagi", "Friday evening".
fn part(words: &[Word], at: usize) -> Option<NaiveTime> {
    let hour = match words.get(at).filter(|w| !w.used)?.is {
        "pagi" => 9,
        "siang" => 13,
        "sore" => 16,
        "malam" => 19,
        _ => return None,
    };
    NaiveTime::from_hms_opt(hour, 0, 0)
}

/// Words that only lead a date.
const LEADS: [&str; 8] = ["hari", "tanggal", "di", "buat", "ini", "depan", "lalu", "terakhir"];

/// Finds one date expression, starting the search at `from`, without marking it.
fn find(words: &[Word], from: usize, today: NaiveDate, ask: Ask) -> Option<(Range<usize>, Span)> {
    let reader = Reader { words, today, ask };
    (from..words.len()).find_map(|at| {
        if words[at].used {
            return None;
        }
        let (len, first, until) = reader.at(at)?;
        let mut start = at;
        while start > from && !words[start - 1].used && LEADS.contains(&words[start - 1].is) {
            start -= 1;
        }
        let part = part(words, at + len);
        let end = at + len + usize::from(part.is_some());
        let span = Span { from: Some(first), until: Some(until), part };
        Some((start..end, span))
    })
}

fn mark(words: &mut [Word], range: Range<usize>) {
    words[range].iter_mut().for_each(|word| word.used = true);
}

/// The days a question is limited to, with "sebelum", "sampai", "setelah" and "dari … sampai".
pub(super) fn range(words: &mut [Word], today: NaiveDate, ask: Ask) -> Option<Span> {
    let (at, mut span) = find(words, 0, today, ask)?;
    let lead = |word: &str| at.start > 0 && says(words, at.start - 1, word);
    let last = at.start >= 2 && says(words, at.start - 2, "paling lambat");
    if let Some((next, second)) = find(words, at.end, today, ask)
        && next.start == at.end + 1
        && ["sampai", "dan", "ke"].iter().any(|word| says(words, at.end, word))
        && (says(words, at.end, "sampai") || lead("dari") || lead("antara"))
        && second.from >= span.from
    {
        span.until = second.until;
        let start = at.start - usize::from(lead("dari") || lead("antara"));
        mark(words, start..next.end);
        return Some(span);
    }
    // "Besok dan lusa".
    if let Some((next, second)) = find(words, at.end, today, ask)
        && next.start == at.end + 1
        && says(words, at.end, "dan")
        && second.from == span.until
    {
        span.until = second.until;
        mark(words, at.start..next.end);
        return Some(span);
    }
    let mut start = at.start;
    if lead("sebelum") {
        span = Span { from: None, until: span.from, part: None };
        start -= 1;
    } else if lead("sampai") || last {
        let from = if ask == Ask::Past { None } else { Some(today) };
        span.from = from;
        start -= if last { 2 } else { 1 };
    } else if lead("setelah") {
        let since = words[start - 1].typed == "sejak" || words[start - 1].typed == "since";
        span = Span { from: if since { span.from } else { span.until }, until: None, part: None };
        start -= 1;
    } else if lead("dari") {
        span.until = None;
        start -= 1;
    }
    mark(words, start..at.end);
    Some(span)
}

/// The day something should get, which is the last one said: "pindahkan rapat besok ke Jumat".
pub(super) fn target(words: &mut [Word], today: NaiveDate) -> Option<(Range<usize>, Span)> {
    let mut last = None;
    let mut from = 0;
    while let Some((at, span)) = find(words, from, today, Ask::Target) {
        from = at.end;
        last = Some((at, span));
    }
    let (at, span) = last?;
    let mut start = at.start;
    // "deadline", "paling lambat" and "ke" belong to the date, not to the title.
    while start > 0
        && !words[start - 1].used
        && matches!(
            words[start - 1].is,
            "ke" | "jadi" | "di" | "tenggat" | "sebelum" | "sampai" | "paling" | "lambat"
                | "dalam" | "jatuh" | "tempo" | "batas" | "waktu"
        )
    {
        start -= 1;
    }
    mark(words, start..at.end);
    Some((start..at.end, span))
}

/// A clock time: "jam 9", "jam 2 siang", "5pm", "14:30", "setengah 3 sore".
pub(super) fn clock(words: &mut [Word]) -> Option<NaiveTime> {
    let mut found = None;
    for at in 0..words.len() {
        if words[at].used {
            continue;
        }
        if ["noon", "midday"].contains(&words[at].typed.as_str())
            && !found.as_ref().is_some_and(|(held, _): &(Range<usize>, NaiveTime)| held.contains(&at))
        {
            let led = at > 0 && !words[at - 1].used && words[at - 1].typed == "at";
            found = NaiveTime::from_hms_opt(12, 0, 0).map(|time| (at - usize::from(led)..at + 1, time));
            continue;
        }
        let half = at > 0 && says(words, at - 1, "tengah");
        let first = at - usize::from(half);
        let typed = words[at].typed.as_str();
        let led = first > 0
            && !words[first - 1].used
            && (words[first - 1].is == "jam" || words[first - 1].typed == "at");
        let (digits, mut marker) = match typed.strip_suffix("pm").or(typed.strip_suffix("am")) {
            Some(digits) => (digits, &typed[digits.len()..]),
            None => (typed, ""),
        };
        let mut end = at + 1;
        if marker.is_empty()
            && let Some(next) = words.get(end).filter(|w| !w.used)
        {
            marker = match (next.typed.as_str(), next.is) {
                ("am" | "pm", _) => next.typed.as_str(),
                (_, part @ ("pagi" | "siang" | "sore" | "malam")) => part,
                _ => "",
            };
            end += usize::from(!marker.is_empty());
        }
        let (hour, minute) = digits.split_once([':', '.']).unwrap_or((digits, "0"));
        let split = digits.contains([':', '.']);
        if split && minute.len() != 2 || hour.len() > 2 {
            continue;
        }
        let (Ok(mut hour), Ok(mut minute)) = (hour.parse::<u32>(), minute.parse::<u32>()) else {
            continue;
        };
        if !(led || !marker.is_empty() || digits.contains(':')) {
            continue;
        }
        if half {
            hour = if hour == 1 { 12 } else { hour.max(1) - 1 };
            minute = 30;
        }
        match marker {
            "pm" | "sore" if hour < 12 => hour += 12,
            "siang" if hour < 7 => hour += 12,
            "malam" if (5..12).contains(&hour) => hour += 12,
            "am" | "malam" if hour == 12 => hour = 0,
            // Nobody plans a meeting at two at night without saying so.
            "" if !split && (1..=5).contains(&hour) => hour += 12,
            _ => {}
        }
        if let Some(time) = NaiveTime::from_hms_opt(hour, minute, 0) {
            found = Some((first - usize::from(led)..end, time));
        }
    }
    let (at, time) = found?;
    mark(words, at);
    Some(time)
}

/// "2 jam lagi", "30 menit lagi", "sejam lagi", "in 2 hours".
pub(super) fn soon(words: &mut [Word], now: DateTime<Local>) -> Option<i64> {
    let typed = |at: usize| words.get(at).filter(|w| !w.used).map_or("", |w| w.typed.as_str());
    let (from, until, minutes) = (0..words.len()).find_map(|at| {
        let (count, len) = match typed(at) {
            "sejam" => (60, 1),
            "setengah" if typed(at + 1) == "jam" => (30, 2),
            number => {
                let number = number.parse::<i64>().ok().filter(|n| (1..=999).contains(n))?;
                match typed(at + 1) {
                    "jam" | "hour" | "hours" => (number * 60, 2),
                    "menit" | "mnt" | "minute" | "minutes" | "mins" => (number, 2),
                    _ => return None,
                }
            }
        };
        let end = at + len;
        if ["lagi", "lg"].contains(&typed(end)) {
            Some((at, end + 1, count))
        } else if at > 0 && typed(at - 1) == "in" {
            Some((at - 1, end, count))
        } else {
            None
        }
    })?;
    mark(words, from..until);
    Some((now + Duration::minutes(minutes)).timestamp())
}

/// The moment a new or moved task gets. Without a clock it keeps the time in `keep`.
pub(super) fn moment(
    span: Option<&Span>,
    clock: Option<NaiveTime>,
    keep: NaiveTime,
    now: DateTime<Local>,
) -> Option<i64> {
    let today = now.date_naive();
    let day = match (span, clock) {
        // A range such as "minggu depan" means its first day, "minggu ini" its last one.
        (Some(span), _) => match (span.from?, span.until?) {
            (from, until) if from < today && until > today => until.pred_opt()?,
            (from, _) => from,
        },
        (None, Some(time)) => plus(today, i64::from(time <= now.time())),
        (None, None) => return None,
    };
    let time = clock.or(span.and_then(|span| span.part)).unwrap_or(keep);
    day.and_time(time).and_local_timezone(Local).earliest().map(|at| at.timestamp())
}

pub(super) fn local(at: i64) -> Option<DateTime<Local>> {
    chrono::DateTime::from_timestamp(at, 0).map(|at| at.with_timezone(&Local))
}

/// "besok, Jumat 25 Des", with the year only when it is not near.
pub(super) fn day(day: NaiveDate, today: NaiveDate) -> String {
    const NAMES: [&str; 7] =
        ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];
    let id = crate::i18n::is_indonesian();
    let months = if id {
        ["Jan", "Feb", "Mar", "Apr", "Mei", "Jun", "Jul", "Agu", "Sep", "Okt", "Nov", "Des"]
    } else {
        ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"]
    };
    let mut text = format!(
        "{} {} {}",
        t(NAMES[day.weekday().num_days_from_monday() as usize]),
        day.day(),
        months[day.month0() as usize]
    );
    let away = (day - today).num_days();
    if away.abs() > 180 {
        text.push_str(&format!(" {}", day.year()));
    }
    match away {
        0 => format!("{}, {text}", t("today")),
        1 => format!("{}, {text}", t("tomorrow")),
        2 if id => format!("lusa, {text}"),
        -1 => format!("{}, {text}", t("yesterday")),
        _ => text,
    }
}

/// The same, with the time when one was set. Noon is how a date without a time is stored.
pub(super) fn when(at: i64, today: NaiveDate) -> String {
    let Some(at) = local(at) else {
        return String::new();
    };
    let time = at.format("%H:%M").to_string();
    let day = day(at.date_naive(), today);
    if time == "12:00" { day } else { format!("{day} {time}") }
}

impl Span {
    /// The range as the answer repeats it: "besok, Jumat 25 Des" or "Senin 21 Des – Minggu 27 Des".
    pub fn label(&self, today: NaiveDate) -> String {
        let last = self.until.and_then(|until| until.pred_opt());
        match (self.from, last) {
            (Some(from), Some(last)) if from == last => day(from, today),
            (Some(from), Some(last)) => format!("{} – {}", day(from, today), day(last, today)),
            (None, Some(last)) => t("until {0}").replace("{0}", &day(last, today)),
            (Some(from), None) => t("from {0}").replace("{0}", &day(from, today)),
            (None, None) => String::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pages::bot_requests::ask::words::split;

    /// Thursday 24 December 2026.
    fn today() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 12, 24).unwrap()
    }

    fn days(text: &str, ask: Ask) -> Option<(Option<i64>, Option<i64>)> {
        let span = range(&mut split(text, &[]), today(), ask)?;
        let away = |day: Option<NaiveDate>| day.map(|day| (day - today()).num_days());
        Some((away(span.from), away(span.until)))
    }

    #[test]
    fn dates_in_words() {
        for (text, from, until) in [
            ("hri ini", 0, 1),
            ("besok pagi", 1, 2),
            ("the day after tomorrow", 2, 3),
            ("minggu ini", -3, 4),
            ("next week", 4, 11),
            ("jumat", 1, 2),
            ("jumat minggu depan", 8, 9),
            ("senin depan", 4, 5),
            ("hari minggu", 3, 4),
            ("tgl 5", 12, 13),
            ("5 januari 2027", 12, 13),
            ("January 5", 12, 13),
            ("31/12", 7, 8),
            ("2 minggu lagi", 14, 15),
            ("in the next 7 days", 0, 8),
            ("akhir bulan", 0, 8),
            ("bulan depan", 8, 39),
            ("dari senin sampai rabu", 4, 7),
            ("weekend", 2, 4),
            ("besok dan lusa", 1, 3),
            ("buat hari sabtu", 2, 3),
        ] {
            assert_eq!(days(text, Ask::Ahead), Some((Some(from), Some(until))), "{text}");
        }
        assert_eq!(days("sebelum senin", Ask::Ahead), Some((None, Some(4))));
        assert_eq!(days("setelah senin", Ask::Ahead), Some((Some(5), None)));
        assert_eq!(days("senin", Ask::Past), Some((Some(-3), Some(-2))));
        assert_eq!(days("tadi malem", Ask::Past), Some((Some(-1), Some(0))));
        assert_eq!(days("30 hari terakhir", Ask::Past), Some((Some(-29), Some(1))));
        assert_eq!(days("2 days ago", Ask::Past), Some((Some(-2), Some(-1))));
        for text in ["tugas minggu", "5 tugas", "maybe", "31 februari"] {
            assert_eq!(days(text, Ask::Ahead), None, "{text}");
        }
    }

    #[test]
    fn clock_times() {
        for (text, hour, minute) in [
            ("jam 9", 9, 0),
            ("jam 2 siang", 14, 0),
            ("jam 2", 14, 0),
            ("at 5pm", 17, 0),
            ("pukul 08.45", 8, 45),
            ("14:30", 14, 30),
            ("jam setengah 3 sore", 14, 30),
            ("jam 7 malam", 19, 0),
            ("jam 12 siang", 12, 0),
        ] {
            assert_eq!(clock(&mut split(text, &[])), NaiveTime::from_hms_opt(hour, minute, 0), "{text}");
        }
        for text in ["versi 2.5", "beli 3 kabel", "jam tangan"] {
            assert_eq!(clock(&mut split(text, &[])), None, "{text}");
        }
    }
}
