use super::notes_table::{cells, is_rule, line, range, written};

fn owned(words: &[&str]) -> Vec<String> {
    words.iter().map(|word| (*word).to_owned()).collect()
}

#[test]
fn cells_round_trip_with_an_escaped_bar() {
    let row = cells("| a | b \\| c |  |");
    assert_eq!(row, ["a", "b | c", ""]);
    assert_eq!(line(&row), "| a | b \\| c |  |");
}

#[test]
fn the_rule_is_told_from_a_row() {
    assert!(is_rule("| --- | :---: |"));
    assert!(!is_rule("| a | - |"));
    assert!(!is_rule("|  |  |"));
}

#[test]
fn a_table_is_the_run_of_bar_lines() {
    let all = owned(&["intro", "| a |", "| --- |", "| b |", "", "| c |"]);
    assert_eq!(range(&all, 3), (1, 3));
    assert_eq!(range(&all, 5), (5, 5));
}

#[test]
fn the_rule_follows_the_first_row() {
    let rows = vec![owned(&["a", "b"]), owned(&["1", "2"])];
    assert_eq!(written(&rows), ["| a | b |", "| --- | --- |", "| 1 | 2 |"]);
}
