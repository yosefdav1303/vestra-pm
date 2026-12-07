use super::canvas_link::ends;

#[test]
fn a_connector_runs_between_the_facing_edges() {
    let (start, tip) = ends((0.0, 0.0, 100.0, 40.0), (300.0, 0.0, 100.0, 40.0));
    assert_eq!((start, tip), ((100.0, 20.0), (300.0, 20.0)));
    let (start, tip) = ends((0.0, 0.0, 100.0, 40.0), (0.0, 200.0, 100.0, 40.0));
    assert_eq!((start, tip), ((50.0, 40.0), (50.0, 200.0)));
}
