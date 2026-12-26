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

#[test]
fn a_written_date_is_the_day_that_counts() {
    // A Monday morning.
    let now = Local.with_ymd_and_hms(2026, 12, 7, 10, 0, 0).unwrap();
    let at = |y: i32, m: u32, d: u32, h: u32, min: u32| {
        Some(Local.with_ymd_and_hms(y, m, d, h, min, 0).unwrap().timestamp())
    };
    for (words, due) in [
        ("Bayar pajak 28 desember jam 9", at(2026, 12, 28, 9, 0)),
        ("Bayar pajak tanggal 28 jam 9", at(2026, 12, 28, 9, 0)),
        ("Bayar pajak tgl 5 jam 9 pagi", at(2027, 1, 5, 9, 0)),
        ("Call Sam Dec 28 at 9", at(2026, 12, 28, 9, 0)),
        ("Call Sam on December 28th, 2027 at 9", at(2027, 12, 28, 9, 0)),
        ("Rapat Senin, 28 Desember 14:30", at(2026, 12, 28, 14, 30)),
        ("Rapat 28/12 14:30", at(2026, 12, 28, 14, 30)),
        ("Rapat 3/1 14:30", at(2027, 1, 3, 14, 30)),
        ("Rapat 28/12/2027 14:30", at(2027, 12, 28, 14, 30)),
        ("Rapat 2026-12-28 14:30", at(2026, 12, 28, 14, 30)),
        ("Perpanjang paspor 3 januari", at(2027, 1, 3, 12, 0)),
        ("Hari ini juga boleh, 7 desember 15:00", at(2026, 12, 7, 15, 0)),
        ("Besok jam 9", at(2026, 12, 8, 9, 0)),
    ] {
        let read = super::quickadd::parse_with_clock(words, now, None, true);
        assert_eq!(read.due, due, "{words}");
    }
    let task = parse("Rapat Senin, 28 Desember soal gaji 14:30 urgent", now);
    assert_eq!(task.title, "Rapat, soal gaji");
    assert_eq!((task.due, task.priority), (at(2026, 12, 28, 14, 30), "urgent"));
}

#[test]
fn numbers_that_are_no_date_stay_in_the_title() {
    let now = Local.with_ymd_and_hms(2026, 12, 7, 10, 0, 0).unwrap();
    for words in ["Support 24/7 for Sam", "Baca bab 3/4", "We may 5 times retry", "Beli 28 buku", "Render 16/9 clip"] {
        let read = parse(words, now);
        assert_eq!((read.title.as_str(), read.due), (words, None), "{words}");
    }
}
