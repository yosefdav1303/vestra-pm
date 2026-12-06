use chrono::NaiveDate;

use super::timeline::{parse_day, range_start, span};

#[test]
fn span_clips_to_the_visible_range() {
    assert_eq!(span(Some(3), Some(5), 84), Some((3, 6)));
    assert_eq!(span(Some(-4), Some(2), 84), Some((0, 3)));
    assert_eq!(span(Some(80), Some(120), 84), Some((80, 84)));
    assert_eq!(span(None, Some(7), 84), Some((7, 8)));
    assert_eq!(span(Some(90), Some(95), 84), None);
    assert_eq!(span(Some(-9), Some(-2), 84), None);
    assert_eq!(span(None, None, 84), None);
}

#[test]
fn range_starts_on_the_monday_two_weeks_back() {
    let sunday = NaiveDate::from_ymd_opt(2026, 12, 6).unwrap();
    assert_eq!(
        range_start(sunday, 0),
        NaiveDate::from_ymd_opt(2026, 11, 16).unwrap()
    );
    assert_eq!(
        range_start(sunday, 4),
        NaiveDate::from_ymd_opt(2026, 12, 14).unwrap()
    );
}

#[test]
fn parse_day_reads_iso_dates_only() {
    assert_eq!(
        parse_day(" 2026-12-07 "),
        NaiveDate::from_ymd_opt(2026, 12, 7)
    );
    assert_eq!(parse_day("7/12/2026"), None);
}
