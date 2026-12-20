use super::status_choices;

#[test]
fn status_menus_show_only_the_current_status_and_valid_moves() {
    assert_eq!(
        status_choices("backlog"),
        ["backlog", "todo", "in_progress", "done"]
    );
    assert_eq!(
        status_choices("todo"),
        ["backlog", "todo", "in_progress", "done"]
    );
    assert_eq!(
        status_choices("in_progress"),
        ["todo", "in_progress", "review", "done"]
    );
    assert_eq!(
        status_choices("review"),
        ["todo", "in_progress", "review", "done"]
    );
    assert_eq!(
        status_choices("done"),
        ["backlog", "todo", "in_progress", "review", "done"]
    );
    assert_eq!(status_choices("cancelled"), ["todo", "cancelled"]);
}
