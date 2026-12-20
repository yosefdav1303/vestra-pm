use super::*;

#[test]
fn bold_code_and_italic_hide_their_markers() {
    let line = "**1. Wrapper** uses `SWIFT` and *this*";
    let (styled, hidden) = inline(line);
    let words: Vec<_> = styled.iter().map(|(r, s)| (&line[r.clone()], *s)).collect();
    assert_eq!(
        words,
        [
            ("1. Wrapper", Style::Bold),
            ("SWIFT", Style::Code),
            ("this", Style::Italic)
        ]
    );
    let gone: String = hidden.iter().map(|r| &line[r.clone()]).collect();
    assert_eq!(gone, "****``**");
}

#[test]
fn unclosed_or_spaced_markers_stay_text() {
    assert!(inline("2 * 3 * 4").0.is_empty());
    assert!(inline("a ** b").0.is_empty());
    assert!(inline("`open").0.is_empty());
}

#[test]
fn markers_inside_code_stay() {
    let line = "`a*b*c`";
    let (styled, _) = inline(line);
    assert_eq!(styled, [(1..6, Style::Code)]);
}
