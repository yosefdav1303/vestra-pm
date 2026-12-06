use chrono::NaiveDate;

use super::project_page::{days_left, percent, track};

fn day(month: u32, day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, month, day).unwrap()
}

#[test]
fn days_left_goes_negative_past_the_target() {
    assert_eq!(days_left(Some(day(12, 10)), day(12, 7)), Some(3));
    assert_eq!(days_left(Some(day(12, 1)), day(12, 7)), Some(-6));
    assert_eq!(days_left(None, day(12, 7)), None);
}

#[test]
fn percent_rounds_and_survives_no_tasks() {
    assert_eq!(percent(0, 0), 0);
    assert_eq!(percent(1, 3), 33);
    assert_eq!(percent(2, 3), 67);
}

#[test]
fn track_covers_at_least_two_weeks() {
    let (left, width) = track(day(12, 8), day(12, 8), day(12, 7), day(12, 9));
    assert!((left - 1.0 / 14.0).abs() < 1e-5);
    assert!((width - 1.0 / 14.0).abs() < 1e-5);
    let (left, width) = track(day(12, 7), day(12, 27), day(12, 7), day(12, 27));
    assert_eq!(left, 0.0);
    assert!((width - 1.0).abs() < 1e-5);
}
