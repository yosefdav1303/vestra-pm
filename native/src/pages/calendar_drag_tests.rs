use std::collections::HashMap;

use chrono::NaiveDate;

use super::calendar_drag::over;

#[test]
fn over_finds_the_cell_under_the_pointer() {
    let first = NaiveDate::from_ymd_opt(2026, 12, 7).unwrap();
    let second = NaiveDate::from_ymd_opt(2026, 12, 8).unwrap();
    let mut days = HashMap::new();
    days.insert(first, [100.0, 50.0, 80.0, 60.0]);
    days.insert(second, [180.0, 50.0, 80.0, 60.0]);
    assert_eq!(over(&days, [120.0, 70.0]), Some(first));
    assert_eq!(over(&days, [180.0, 109.0]), Some(second));
    assert_eq!(over(&days, [120.0, 200.0]), None);
}
