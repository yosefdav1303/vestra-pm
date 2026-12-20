use chrono::{Local, TimeZone};

use super::quickadd::parse;

#[test]
fn picked_clock_controls_rollover_unless_a_day_was_named() {
    let now = Local.with_ymd_and_hms(2026, 12, 7, 10, 0, 0).unwrap();
    for (words, hour, day) in [
        ("Call 09:00", 14, 7),
        ("Call 14:00", 9, 8),
        ("Call tomorrow 09:00", 14, 8),
        ("Call hari ini 14:00", 9, 7),
    ] {
        let expected = Local.with_ymd_and_hms(2026, 12, day, hour, 0, 0).unwrap();
        let quick = super::quickadd::parse_with_clock(words, now, Some(expected.time()), false);
        assert_eq!(quick.title, "Call");
        assert_eq!(quick.due, Some(expected.timestamp()));
    }
}

#[test]
fn reminder_accepts_a_single_minute_digit_without_changing_task_titles() {
    let now = Local.with_ymd_and_hms(2026, 12, 7, 10, 0, 0).unwrap();
    let expected = Local.with_ymd_and_hms(2026, 12, 8, 9, 5, 0).unwrap();
    for words in ["Call Sam at 9:5", "Telepon besok 9:5"] {
        let quick = super::quickadd::parse_with_clock(words, now, None, true);
        assert_eq!(quick.due, Some(expected.timestamp()));
    }
    assert_eq!(parse("Score 2:1", now).title, "Score 2:1");
    let words = "Review the 2:1 ratio tomorrow at 16:00";
    let quick = super::quickadd::parse_with_clock(words, now, None, true);
    let afternoon = Local.with_ymd_and_hms(2026, 12, 8, 16, 0, 0).unwrap();
    assert_eq!(quick.due, Some(afternoon.timestamp()));
}

#[test]
fn a_sentence_becomes_title_date_priority_and_repeat() {
    // A Monday morning.
    let now = Local.with_ymd_and_hms(2026, 12, 7, 9, 0, 0).unwrap();
    let at = |d: u32, h: u32, m: u32| {
        Some(
            Local
                .with_ymd_and_hms(2026, 12, d, h, m, 0)
                .unwrap()
                .timestamp(),
        )
    };

    let quick = parse("follow up vendor tomorrow priority high every week", now);
    assert_eq!(quick.title, "follow up vendor");
    assert_eq!(
        (quick.due, quick.priority, quick.repeat),
        (at(8, 12, 0), "high", "weekly")
    );

    let quick = parse("Kirim laporan besok jam 3 sore", now);
    assert_eq!(
        (quick.title.as_str(), quick.due),
        ("Kirim laporan", at(8, 15, 0))
    );

    let quick = parse("Call Budi at 8", now);
    assert_eq!(
        (quick.title.as_str(), quick.due),
        ("Call Budi", at(8, 8, 0))
    );

    let quick = parse("Standup friday 14:30 urgent", now);
    assert_eq!(
        (quick.title.as_str(), quick.due, quick.priority),
        ("Standup", at(11, 14, 30), "urgent")
    );

    let plain = parse("Upgrade to version 2.10 for 3 users", now);
    assert_eq!(
        (plain.title.as_str(), plain.due),
        ("Upgrade to version 2.10 for 3 users", None)
    );
}
