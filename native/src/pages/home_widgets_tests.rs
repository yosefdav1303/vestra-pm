use super::home_widgets::{parse, switched};

#[test]
fn switching_a_widget_hides_it_then_shows_it_again() {
    let hidden = switched(Vec::new(), "focus");
    assert_eq!(hidden, ["focus"]);
    assert!(switched(hidden, "focus").is_empty());
}

#[test]
fn a_broken_saved_list_shows_every_widget() {
    assert!(parse("{").is_empty());
    assert_eq!(parse(r#"["agenda"]"#), ["agenda"]);
}
