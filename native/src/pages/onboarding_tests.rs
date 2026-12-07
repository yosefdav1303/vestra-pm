use super::*;

#[test]
fn the_welcome_shows_until_answered_or_a_name_exists() {
    assert!(pending(None, None));
    assert!(pending(None, Some("  ".into())));
    assert!(!pending(None, Some("Yosef".into())));
    assert!(!pending(Some("1".into()), None));
}

#[test]
fn a_name_is_trimmed_and_capped() {
    assert_eq!(name_of("  Yosef "), "Yosef");
    assert_eq!(name_of(&"é".repeat(50)).chars().count(), 40);
    assert_eq!(name_of("   "), "");
}
