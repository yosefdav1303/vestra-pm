use super::*;

fn looks(line: &str) -> Vec<(&str, u8)> {
    runs(line)
        .into_iter()
        .map(|(range, look)| (&line[range], look))
        .collect()
}

fn shown(line: &str) -> String {
    letters(line, 0..line.len())
        .into_iter()
        .map(|l| l.0)
        .collect()
}

#[test]
fn bold_code_italic_and_page_links_hide_their_markers() {
    let line = "**1. Wrapper** uses `SWIFT` and *this* in [[Plan]]";
    assert_eq!(
        looks(line),
        [
            ("1. Wrapper", BOLD),
            ("SWIFT", CODE),
            ("this", ITALIC),
            ("Plan", LINK)
        ]
    );
    assert_eq!(shown(line), "1. Wrapper uses SWIFT and this in Plan");
}

#[test]
fn unclosed_or_spaced_markers_stay_text() {
    for line in [
        "2 * 3 * 4",
        "a ** b",
        "`open",
        "**half",
        "a **",
        "****",
        "[[]]",
        "[[open",
    ] {
        assert!(runs(line).is_empty(), "{line}");
        assert_eq!(shown(line), line);
    }
}

#[test]
fn markers_inside_code_stay() {
    assert_eq!(looks("`a*b*c`"), [("a*b*c", CODE)]);
}

#[test]
fn looks_nest() {
    assert_eq!(looks("***x***"), [("x", BOLD | ITALIC)]);
    assert_eq!(looks("**a *b***"), [("a ", BOLD), ("b", BOLD | ITALIC)]);
    assert_eq!(looks("*a **b***"), [("a ", ITALIC), ("b", BOLD | ITALIC)]);
}

#[test]
fn a_look_goes_on_and_comes_off_again() {
    let line = "satu dua tiga";
    let (made, at) = toggle(line, 5..8, BOLD, true).unwrap();
    assert_eq!(made, "satu **dua** tiga");
    assert_eq!(&made[at.clone()], "dua");
    assert_eq!(has(&made, at.clone(), BOLD), Some(true));
    let (back, at) = toggle(&made, at, BOLD, false).unwrap();
    assert_eq!((back.as_str(), &back[at]), (line, "dua"));
}

#[test]
fn a_look_leaves_the_spaces_at_its_ends_alone() {
    let (made, _) = toggle("satu dua tiga", 4..9, ITALIC, true).unwrap();
    assert_eq!(made, "satu *dua* tiga");
    let (made, _) = toggle("**satu dua**", 7..10, BOLD, false).unwrap();
    assert_eq!(made, "**satu** dua");
}

#[test]
fn overlapping_looks_read_back_the_same() {
    let (made, _) = toggle("**satu dua** tiga", 7..17, ITALIC, true).unwrap();
    assert_eq!(shown(&made), "satu dua tiga");
    assert_eq!(
        looks(&made),
        [("satu", BOLD), ("dua", BOLD | ITALIC), ("tiga", ITALIC)]
    );
}

#[test]
fn a_cut_through_a_marker_closes_it_again() {
    let line = "**tebal** biasa";
    assert_eq!(joined(line, 5, line, 12), Some(("**teb**asa".into(), 5)));
    assert_eq!(joined(line, 9, line, 10), None);
}
