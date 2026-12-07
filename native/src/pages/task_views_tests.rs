use super::{Saved, parse, with};

fn view(name: &str, sort: u8) -> Saved {
    Saved {
        name: name.into(),
        filter: 1,
        sort,
        group: 2,
        compact: true,
    }
}

#[test]
fn a_view_of_the_same_name_is_replaced() {
    let list = with(
        with(vec![view("Mine", 0)], view("Late", 1)),
        view("Mine", 3),
    );
    assert_eq!(list, vec![view("Late", 1), view("Mine", 3)]);
}

#[test]
fn saved_views_round_trip_and_bad_json_is_empty() {
    let list = vec![view("Mine", 2)];
    let raw = serde_json::to_string(&list).unwrap();
    assert_eq!(parse(&raw), list);
    assert!(parse("not json").is_empty());
}
