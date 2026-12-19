use super::status_choices;

#[test]
fn status_menus_show_only_the_current_status_and_valid_moves() {
    assert_eq!(status_choices("todo"), ["todo", "in_progress", "done"]);
    assert_eq!(
        status_choices("in_progress"),
        ["in_progress", "blocked", "review", "done"]
    );
    assert_eq!(
        status_choices("review"),
        ["in_progress", "blocked", "review", "done"]
    );
    assert_eq!(
        status_choices("blocked"),
        ["todo", "in_progress", "blocked", "review", "done"]
    );
    assert_eq!(status_choices("done"), ["todo", "done"]);
    assert_eq!(status_choices("cancelled"), ["todo", "cancelled"]);
}
