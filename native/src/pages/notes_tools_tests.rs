use super::notes_tools::{SLASH, link_query, links, moved, row_at, slash};

fn labels(found: Option<Vec<usize>>) -> Vec<&'static str> {
    found
        .unwrap_or_default()
        .into_iter()
        .map(|index| SLASH[index].label)
        .collect()
}

#[test]
fn slash_lists_every_block_then_narrows() {
    assert_eq!(slash("/").map(|all| all.len()), Some(SLASH.len()));
    assert_eq!(
        labels(slash("/head")),
        ["Heading 1", "Heading 2", "Heading 3"]
    );
    assert_eq!(labels(slash("/tabel")), ["Table"]);
    assert_eq!(slash("/zzz"), Some(Vec::new()));
    assert_eq!(slash("not a command"), None);
}

#[test]
fn link_query_is_the_text_after_an_open_bracket_pair() {
    assert_eq!(link_query("see [[Lau"), Some((4, "Lau")));
    assert_eq!(link_query("see [[Launch plan]] and"), None);
    assert_eq!(link_query("[[A]] then [["), Some((11, "")));
    assert_eq!(link_query("plain"), None);
}

#[test]
fn links_reads_each_title() {
    assert_eq!(
        links("see [[Launch plan]] and [[Meeting notes]]"),
        ["Launch plan", "Meeting notes"]
    );
    assert!(links("[[]] and [[open").is_empty());
}

#[test]
fn moved_reorders_lines() {
    let mut lines: Vec<String> = ["a", "b", "c", "d"].map(String::from).into();
    moved(&mut lines, 0, 2);
    assert_eq!(lines, ["b", "c", "a", "d"]);
    moved(&mut lines, 3, 0);
    assert_eq!(lines, ["d", "b", "c", "a"]);
    moved(&mut lines, 9, 0);
    assert_eq!(lines, ["d", "b", "c", "a"]);
}

#[test]
fn row_at_finds_the_block_under_the_pointer() {
    let rows = [
        [0.0, 100.0, 500.0, 30.0],
        [0.0, 130.0, 500.0, 0.0],
        [0.0, 130.0, 500.0, 40.0],
    ];
    assert_eq!(row_at(&rows, 110.0), Some(0));
    assert_eq!(row_at(&rows, 150.0), Some(2));
    assert_eq!(row_at(&rows, 400.0), Some(2));
    assert_eq!(row_at(&rows, 50.0), None);
}
