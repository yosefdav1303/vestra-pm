use chrono::NaiveDate;

use super::timeline::{Grab, dates_after, pixel_days, range_start, span};
use crate::ui::noon;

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
fn dragging_moves_start_and_due_together() {
    let start = noon(NaiveDate::from_ymd_opt(2027, 1, 5).unwrap()).unwrap();
    let due = noon(NaiveDate::from_ymd_opt(2027, 1, 8).unwrap()).unwrap();
    let (next_start, next_due) = dates_after(Some(start), Some(due), Grab::Move, 3);
    assert_eq!(
        next_start,
        noon(NaiveDate::from_ymd_opt(2027, 1, 8).unwrap())
    );
    assert_eq!(
        next_due,
        noon(NaiveDate::from_ymd_opt(2027, 1, 11).unwrap())
    );
}

#[test]
fn resizing_never_crosses_the_other_end() {
    let start = noon(NaiveDate::from_ymd_opt(2027, 1, 5).unwrap()).unwrap();
    let due = noon(NaiveDate::from_ymd_opt(2027, 1, 8).unwrap()).unwrap();
    assert_eq!(
        dates_after(Some(start), Some(due), Grab::Start, 30),
        (Some(due), Some(due))
    );
    assert_eq!(
        dates_after(Some(start), Some(due), Grab::End, -30),
        (Some(start), Some(start))
    );
}

#[test]
fn pixels_snap_to_whole_days() {
    assert_eq!(pixel_days(49.9, 100.0, 10), 5);
    assert_eq!(pixel_days(-24.9, 100.0, 10), -2);
    assert_eq!(pixel_days(50.0, 100.0, 10), 5);
    assert_eq!(pixel_days(10.0, 0.0, 10), 0);
}
