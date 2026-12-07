use super::*;

#[test]
fn custom_fields_round_trip_through_lines() {
    let json = custom_json("client: Acme\nno key here\n: empty\nurl: http://a.b");
    assert_eq!(custom_lines(&json), "client: Acme\nurl: http://a.b");
    assert_eq!(custom_lines("not json"), "");
}

#[test]
fn a_typed_date_clears_keeps_or_moves() {
    let before = ui::noon(NaiveDate::from_ymd_opt(2026, 12, 7).unwrap()).map(|at| at + 3600);
    assert_eq!(typed_date("", before), None);
    assert_eq!(typed_date("7 Dec", before), before);
    assert_eq!(typed_date("2026-12-07", before), before);
    assert_eq!(
        typed_date("2026-12-09", before),
        ui::noon(NaiveDate::from_ymd_opt(2026, 12, 9).unwrap())
    );
}

#[test]
fn a_start_after_the_due_date_moves_the_due_date() {
    assert_eq!(ordered(Some(9), Some(4)), (Some(9), Some(9)));
    assert_eq!(ordered(Some(2), Some(4)), (Some(2), Some(4)));
    assert_eq!(ordered(Some(2), None), (Some(2), None));
}
