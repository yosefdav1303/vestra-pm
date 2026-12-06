use super::assistant_act::flow;

#[test]
fn loose_items_flow_into_rows_from_the_top_left() {
    let items = [
        (1, 900.0, 300.0, 500.0, 100.0),
        (2, 10.0, 5.0, 500.0, 80.0),
        (3, 700.0, 5.0, 500.0, 120.0),
    ];
    assert_eq!(
        flow(&items),
        vec![(2, 40.0, 40.0), (3, 564.0, 40.0), (1, 40.0, 184.0)]
    );
}
