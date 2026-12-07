use super::templates_mine::{from_page, parse};

#[test]
fn a_page_becomes_a_template_with_a_fallback_folder() {
    let made = from_page("Weekly sync", "", "team", "## Agenda", 7);
    assert_eq!(made.id, "custom-7");
    assert_eq!(made.folder, "Work");
    assert_eq!(made.body, "## Agenda");
    assert!(made.about.ends_with("\"Weekly sync\""));
}

#[test]
fn saved_templates_survive_a_round_trip_and_bad_data_reads_as_none() {
    let list = vec![from_page("A", "Notes", "", "body", 1)];
    let raw = serde_json::to_string(&list).unwrap();
    assert_eq!(parse(&raw), list);
    assert!(parse("not json").is_empty());
}
