//! When a job runs, in words that name the days, the time and the time zone.

use super::Job;
use super::jobs::{DAILY, DAYS, Trigger, clock_text, day_names, day_words};
use crate::i18n::{is_indonesian, t};
use chrono::{DateTime, Local, NaiveDateTime, Offset};

/// "Monday to Friday" for days in a row, else the days one by one.
fn day_span(days: u8) -> String {
    let first = days.trailing_zeros() as usize;
    let count = days.count_ones() as usize;
    let row = (u16::from(days) >> first) + 1 == 1 << count;
    if days == DAILY || count < 3 || !row {
        return day_names(days);
    }
    t("{0} to {1}").replace("{0}", t(DAYS[first])).replace("{1}", t(DAYS[first + count - 1]))
}

/// The first letter as a capital, for words that begin a line.
fn capital(words: &str) -> String {
    let mut letters = words.chars();
    letters.next().map(|first| first.to_uppercase().chain(letters).collect()).unwrap_or_default()
}

impl Job {
    /// "WIB", or "UTC+07:00" where the zone has no name everyone knows.
    pub fn zone_name(&self, now: DateTime<Local>) -> String {
        let minutes = self.zone.unwrap_or_else(|| now.offset().fix().local_minus_utc() / 60);
        match (minutes, self.zone.is_some() || is_indonesian()) {
            (420, true) => "WIB".into(),
            (480, true) => "WITA".into(),
            (540, true) => "WIT".into(),
            (0, _) => "UTC".into(),
            _ => format!("UTC{}{:02}:{:02}", if minutes < 0 { '-' } else { '+' }, minutes.abs() / 60, minutes.abs() % 60),
        }
    }

    /// "Monday to Friday, 08:45 WIB".
    pub fn plan(&self, now: DateTime<Local>) -> String {
        let zone = self.zone_name(now);
        match self.trigger {
            Trigger::Regular(days, Some(minute)) => format!("{}, {} {zone}", day_span(days), clock_text(minute)),
            Trigger::Regular(days, None) => format!("{}, {}", day_span(days), t("When you first open Vestra").to_lowercase()),
            Trigger::Interval(minutes) if minutes % 60 == 0 && minutes > 60 => {
                t("Every {0} hours").replace("{0}", &(minutes / 60).to_string())
            }
            Trigger::Interval(60) | Trigger::Web(_) => t("Every hour").to_owned(),
            Trigger::Interval(minutes) => t("Every {0} minutes").replace("{0}", &minutes.to_string()),
            Trigger::Once(ref day, minute) => {
                let today = self.local(now).date();
                let day = day.parse().map_or_else(|_| day.clone(), |day| capital(&day_words(day, today)));
                format!("{day}, {} {zone}", clock_text(minute))
            }
            Trigger::Watch(_) => t("When a due date changes").to_owned(),
            Trigger::Now => t("Only when you ask").to_owned(),
        }
    }

    /// The next planned start, when there is one and the job is not paused.
    pub fn upcoming(&self, now: DateTime<Local>) -> Option<String> {
        let timed = !matches!(self.trigger, Trigger::Regular(_, None));
        let at = self.next_run(now).filter(|_| self.enabled && timed)?;
        Some(self.moment(at, now))
    }

    fn moment(&self, at: NaiveDateTime, now: DateTime<Local>) -> String {
        let day = capital(&day_words(at.date(), self.local(now).date()));
        format!("{day}, {} {}", at.format("%H:%M"), self.zone_name(now))
    }

    /// A moment in milliseconds since 1970, told in the job's own time.
    pub fn told(&self, at: i64, now: DateTime<Local>) -> String {
        self.read_time(at).map(|at| self.moment(at, now)).unwrap_or_default()
    }

    /// Only the clock of that moment, "08:47 WIB".
    pub fn clock(&self, at: i64, now: DateTime<Local>) -> String {
        self.read_time(at)
            .map(|at| format!("{} {}", at.format("%H:%M"), self.zone_name(now)))
            .unwrap_or_default()
    }

    fn read_time(&self, at: i64) -> Option<NaiveDateTime> {
        Some(self.local(DateTime::from_timestamp_millis(at)?.with_timezone(&Local)))
    }
}

#[cfg(test)]
mod tests {
    use super::super::routine::{Ask, When};
    use super::*;
    use chrono::{Duration, TimeZone};

    fn job(when: When, zone: Option<i32>, now: DateTime<Local>) -> Job {
        let mut job = Job::asking(0, Ask { what: "Jobs".into(), ..Default::default() }, when, now).unwrap();
        job.zone = zone;
        job.retime(when, now).unwrap();
        job
    }

    #[test]
    fn after_friday_the_next_working_day_is_monday_also_from_another_zone() {
        // Friday 1 January 2027, 08:46 in Jakarta, whatever zone this computer has.
        let now = chrono::Utc.with_ymd_and_hms(2027, 1, 1, 1, 46, 0).unwrap().with_timezone(&Local);
        let job = job(When::Days(0b0011111, 8 * 60 + 45), Some(420), now);
        assert_eq!(job.plan(now), "Monday to Friday, 08:45 WIB");
        assert_eq!(job.upcoming(now).unwrap(), "Monday 4 Jan, 08:45 WIB");
        let before = now - Duration::minutes(2);
        let job = self::job(When::Days(0b0011111, 8 * 60 + 45), Some(420), before);
        assert_eq!(job.next_run(before).unwrap().to_string(), "2027-01-01 08:45:00");
        assert_eq!(job.told(now.timestamp_millis(), now), "Today, Friday 1 Jan, 08:46 WIB");
    }

    #[test]
    fn days_are_named_as_people_say_them() {
        for (days, words) in [
            (0b0011111, "Monday to Friday"),
            (0b0000111, "Monday to Wednesday"),
            (0b1111111, "Every day"),
            (0b0000101, "Every Monday, Wednesday"),
            (0b0010101, "Every Monday, Wednesday, Friday"),
            (0b1100000, "Every Saturday, Sunday"),
        ] {
            assert_eq!(day_span(days), words);
        }
    }

    #[test]
    fn a_paused_job_has_no_next_time() {
        let now = Local::now();
        let mut job = job(When::Days(0b1111111, 9 * 60), Some(-210), now);
        assert!(job.plan(now).ends_with("09:00 UTC-03:30"));
        assert!(job.upcoming(now).is_some());
        job.enabled = false;
        assert!(job.upcoming(now).is_none());
    }
}
