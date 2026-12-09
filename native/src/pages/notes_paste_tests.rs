use super::{Piece, entities, html_pieces, tab_table};

#[test]
fn paragraphs_become_lines() {
    let html = "<p>First paragraph</p><p>Second paragraph</p>";
    assert_eq!(
        html_pieces(html),
        vec![
            Piece::Line("First paragraph".to_owned()),
            Piece::Line("Second paragraph".to_owned()),
        ]
    );
}

#[test]
fn divs_and_breaks_split_lines() {
    let html = "<div>one</div><div>two<br>three</div>";
    assert_eq!(
        html_pieces(html),
        vec![
            Piece::Line("one".to_owned()),
            Piece::Line("two".to_owned()),
            Piece::Line("three".to_owned()),
        ]
    );
}

#[test]
fn images_keep_their_sources_in_place() {
    let html = r#"<p>before</p><img src="https://x.test/a.png"><p>after</p>"#;
    assert_eq!(
        html_pieces(html),
        vec![
            Piece::Line("before".to_owned()),
            Piece::Image("https://x.test/a.png".to_owned()),
            Piece::Line("after".to_owned()),
        ]
    );
}

#[test]
fn entities_decode_in_text_and_sources() {
    assert_eq!(entities("a &amp; b &lt;c&gt; &#65;"), "a & b <c> A");
    let html = r#"<img src="data:image/png;base64,aaaa&amp;bbbb">"#;
    assert_eq!(
        html_pieces(html),
        vec![Piece::Image("data:image/png;base64,aaaa&bbbb".to_owned())]
    );
}

#[test]
fn inline_tags_do_not_split_words() {
    let html = "<p>one <b>two</b> <i>three</i></p>";
    assert_eq!(html_pieces(html), vec![Piece::Line("one two three".to_owned())]);
}

#[test]
fn scripts_are_dropped() {
    let html = "<div>keep</div><script>var x = 1;</script><div>here</div>";
    assert_eq!(
        html_pieces(html),
        vec![Piece::Line("keep".to_owned()), Piece::Line("here".to_owned())]
    );
}

#[test]
fn whitespace_collapses_as_html_renders() {
    let html = "<p>lots   of\n\n   space</p>";
    assert_eq!(html_pieces(html), vec![Piece::Line("lots of space".to_owned())]);
}

#[test]
fn html_tables_keep_their_rows_and_cells() {
    let html = "<p>before</p><table><tr><th>Name</th><th>Status</th></tr><tr><td>Alpha</td><td>Done</td></tr></table><p>after</p>";
    assert_eq!(
        html_pieces(html),
        vec![
            Piece::Line("before".to_owned()),
            Piece::Table(vec![
                vec!["Name".to_owned(), "Status".to_owned()],
                vec!["Alpha".to_owned(), "Done".to_owned()],
            ]),
            Piece::Line("after".to_owned()),
        ]
    );
}

#[test]
fn tab_separated_text_becomes_table_lines() {
    assert_eq!(
        tab_table("Name\tStatus\nAlpha\tDone"),
        Some(vec![
            "| Name | Status |".to_owned(),
            "| --- | --- |".to_owned(),
            "| Alpha | Done |".to_owned(),
        ])
    );
    assert_eq!(tab_table("plain\ntext"), None);
}

#[test]
fn spreadsheet_comments_and_declarations_are_dropped() {
    let html = "<!DOCTYPE html><!--StartFragment--><table><tr><td>A</td><td>B</td></tr></table><!--EndFragment-->";
    assert_eq!(
        html_pieces(html),
        vec![Piece::Table(vec![vec!["A".to_owned(), "B".to_owned()]])]
    );
}
