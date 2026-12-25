use super::notes_tools::{SLASH, kinds};

fn labels(query: &str) -> Vec<&'static str> {
    kinds(query).map(|index| SLASH[index].label).collect()
}

#[test]
fn slash_lists_every_block_then_narrows() {
    assert_eq!(labels("").len(), SLASH.len());
    assert_eq!(labels("head"), ["Heading 1", "Heading 2", "Heading 3"]);
    assert_eq!(labels("Tabel"), ["Table"]);
    assert!(labels("zzz").is_empty());
}
