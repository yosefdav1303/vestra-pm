use super::scrum_drag::over;

const LANES: [[f32; 4]; 5] = [
    [250.0, 200.0, 240.0, 500.0],
    [504.0, 200.0, 240.0, 500.0],
    [758.0, 200.0, 120.0, 500.0],
    [892.0, 200.0, 240.0, 500.0],
    [1146.0, 200.0, 240.0, 500.0],
];

#[test]
fn pointer_picks_the_column_it_is_over() {
    assert_eq!(over(&LANES, [260.0, 300.0]), Some(0));
    assert_eq!(over(&LANES, [800.0, 900.0]), Some(2));
    assert_eq!(over(&LANES, [1000.0, 10.0]), Some(3));
    assert_eq!(over(&LANES, [1200.0, 10.0]), Some(4));
}

#[test]
fn gaps_and_outside_pick_nothing() {
    assert_eq!(over(&LANES, [498.0, 300.0]), None);
    assert_eq!(over(&LANES, [10.0, 300.0]), None);
    assert_eq!(over(&[[0.0; 4]; 5], [0.0, 0.0]), None);
}
