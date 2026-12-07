use super::*;

#[test]
fn an_answer_is_counted_for_its_provider_this_month() {
    let once = tallied("", "2026-12", "claude", Some(120));
    let twice = tallied(&once, "2026-12", "claude", None);
    let both = tallied(&twice, "2026-12", "chatgpt", Some(7));
    let mut rows = tally(&both, "2026-12");
    rows.sort();
    assert_eq!(
        rows,
        vec![("chatgpt".to_owned(), 1, 7), ("claude".to_owned(), 2, 120)]
    );
}

#[test]
fn another_month_starts_from_nothing() {
    let december = tallied("", "2026-12", "claude", Some(120));
    assert!(tally(&december, "2027-01").is_empty());
    let january = tallied(&december, "2027-01", "claude", Some(5));
    assert_eq!(
        tally(&january, "2027-01"),
        vec![("claude".to_owned(), 1, 5)]
    );
}

#[test]
fn a_broken_record_reads_as_empty() {
    assert!(tally("not json", "2026-12").is_empty());
}

#[test]
fn tokens_are_grouped_by_thousands() {
    assert_eq!(grouped(7), "7");
    assert_eq!(grouped(1234), "1,234");
    assert_eq!(grouped(1234567), "1,234,567");
}

#[test]
fn reset_time_shows_the_hour_today_and_the_date_otherwise() {
    let now = Local.with_ymd_and_hms(2026, 12, 7, 9, 0, 0).unwrap();
    let today = now + chrono::Duration::hours(5);
    assert!(resets(&today.timestamp().to_string(), now).ends_with("14:00"));
    let later = now + chrono::Duration::days(2);
    assert!(resets(&later.to_rfc3339(), now).ends_with("Wed 9 Dec"));
    assert_eq!(resets("soon", now), "");
}
