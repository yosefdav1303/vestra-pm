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

#[test]
fn reconstructed_case37_table() {
    let html = "<table>\n  <tr><th>Name</th><th>Value</th></tr>\n  <tr><td>alpha</td><td>10</td></tr>\n  <tr><td>beta</td><td>20</td></tr>\n</table>";
    let pieces = html_pieces(html);
    assert_eq!(
        pieces,
        vec![Piece::Table(vec![
            vec!["Name".to_owned(), "Value".to_owned()],
            vec!["alpha".to_owned(), "10".to_owned()],
            vec!["beta".to_owned(), "20".to_owned()],
        ])],
        "well-formed table round-trips"
    );
}

#[test]
fn browser_fragment_wrapper_table() {
    let html = "<html><body><!--StartFragment--><table><tr><td>alpha</td><td>10</td></tr><tr><td>beta</td><td>20</td></tr></table><!--EndFragment--></body></html>";
    let pieces = html_pieces(html);
    assert_eq!(
        pieces,
        vec![Piece::Table(vec![
            vec!["alpha".to_owned(), "10".to_owned()],
            vec!["beta".to_owned(), "20".to_owned()],
        ])],
        "browser fragment wrapper round-trips"
    );
}

#[test]
fn unbalanced_table_text_is_kept_not_dropped() {
    let html = "<table><tr><td>alpha</td><td>10</td></tr>beta<td>20</td></tr></table>";
    let pieces = html_pieces(html);
    match &pieces[..] {
        [Piece::Table(rows)] => {
            let flat: Vec<&str> = rows.iter().flatten().map(String::as_str).collect();
            assert!(flat.contains(&"beta"), "beta survived: {flat:?}");
            assert!(flat.contains(&"20"), "20 survived: {flat:?}");
        }
        other => panic!("expected one table, got {other:?}"),
    }
}

/// Excel marks the start of the copied part inside its table, so the `<table>` tag itself never
/// arrives, only the columns and rows.
#[test]
fn cells_copied_from_excel_become_a_table() {
    let html = " <col width=64 span=2 style='width:48pt'>\r\n <tr height=20 style='height:15.0pt'>\r\n  \
        <td height=20 class=xl65 width=64 style='height:15.0pt;width:48pt'>Item</td>\r\n  <td class=xl65 width=64>Qty</td>\r\n </tr>\r\n \
        <tr height=20>\r\n  <td height=20 class=xl66>Alpha</td>\r\n  <td class=xl66 align=right>2</td>\r\n </tr>\r\n \
        <tr height=20>\r\n  <td height=20 class=xl66>Beta</td>\r\n  <td class=xl66 align=right>3</td>\r\n </tr>\r\n";
    let rows = [["Item", "Qty"], ["Alpha", "2"], ["Beta", "3"]];
    let rows = rows.map(|row| row.map(str::to_owned).to_vec()).to_vec();
    assert_eq!(html_pieces(html), vec![Piece::Table(rows)]);
}
