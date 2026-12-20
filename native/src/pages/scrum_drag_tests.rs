use super::scrum_drag::{Lanes, over};

const LANES: Lanes = Lanes {
    board: [250.0, 200.0, 1136.0, 500.0],
    columns: COLUMNS,
};

const COLUMNS: [[f32; 4]; 5] = [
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
    assert_eq!(over(&Lanes::default(), [0.0, 0.0]), None);
}

#[test]
fn a_column_scrolled_out_of_the_board_takes_no_drop() {
    let lanes = Lanes {
        board: [250.0, 200.0, 700.0, 500.0],
        columns: COLUMNS,
    };
    assert_eq!(over(&lanes, [800.0, 300.0]), Some(2));
    assert_eq!(over(&lanes, [1000.0, 300.0]), None);
    assert_eq!(over(&lanes, [200.0, 300.0]), None);
}
