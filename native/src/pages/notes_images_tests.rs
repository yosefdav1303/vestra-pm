use super::notes_images::{image_line, reference};

#[test]
fn image_line_round_trips_through_reference() {
    let line = image_line("shot [1].png", 42);
    assert_eq!(line, "![shot  1 .png](vestra-file:42)");
    assert_eq!(reference(&line), Some(("shot  1 .png", 42)));
}

#[test]
fn reference_ignores_other_lines() {
    assert_eq!(reference("![x](https://example.com/x.png)"), None);
    assert_eq!(reference("plain text"), None);
}
