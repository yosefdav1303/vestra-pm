use chrono::{Local, TimeZone};

use super::quickadd::parse;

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
