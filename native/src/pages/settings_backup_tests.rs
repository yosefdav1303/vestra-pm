use std::path::Path;

use super::*;

#[test]
fn a_markdown_file_is_named_by_its_first_heading_else_by_the_file() {
    assert_eq!(
        page_from("\n# Launch plan\n\nShip it.\n", "file"),
        ("Launch plan".to_owned(), "Ship it.".to_owned())
    );
    assert_eq!(
        page_from("Just text\nmore", "Meeting"),
        ("Meeting".to_owned(), "Just text\nmore".to_owned())
    );
}

#[test]
fn markdown_links_follow_the_imported_source_even_if_its_old_id_is_taken() {
    let mut db = vestra_core::open_database(Path::new(":memory:")).unwrap();
    let page = |id, title: &str, body: &str| ImportedPage {
        export_id: Some(id),
        title: title.into(),
        body: body.into(),
    };
    insert_pages(&mut db, vec![page(1, "Other", "Keep")]).unwrap();
    let example =
        "```md title=example\n[Source](vestra-note:1)\n```\n~~~\n[Demo](vestra-note:3)\n~~~";
    insert_pages(
        &mut db,
        vec![
            page(
                2,
                "Decision",
                &format!("{example}\n[Source](vestra-note:1)\n[Other](vestra-note:3)"),
            ),
            page(1, "Meeting", "Notes"),
        ],
    )
    .unwrap();
    assert_eq!(vestra_core::get_note(&db, 1).unwrap().body, "Keep");
    assert_eq!(
        vestra_core::get_note(&db, 2).unwrap().body,
        format!(
            "{example}\n[Source](vestra-note:3)\nOther · #3 ({})",
            t("unavailable")
        )
    );
}

#[test]
fn a_notion_file_name_loses_its_id() {
    assert_eq!(
        page_name(Path::new("Roadmap 0123456789abcdef0123456789abcdef.md")),
        "Roadmap"
    );
    assert_eq!(page_name(Path::new("Two words.md")), "Two words");
}

#[test]
fn csv_cells_keep_commas_quotes_and_line_breaks_inside_quotes() {
    let rows = csv_rows("title,notes\r\n\"Pay, then file\",\"say \"\"hi\"\"\nagain\"\n\n");
    assert_eq!(
        rows,
        vec![
            vec!["title".to_owned(), "notes".to_owned()],
            vec!["Pay, then file".to_owned(), "say \"hi\"\nagain".to_owned()],
        ]
    );
}

#[test]
fn tasks_are_read_by_column_name_and_rows_without_a_title_are_skipped() {
    let rows = csv_rows("Priority,Task,Body\nHigh,Send invoice,today\nlow,,nothing\n");
    assert_eq!(
        tasks_from(&rows).unwrap(),
        vec![(
            "Send invoice".to_owned(),
            "today".to_owned(),
            "high".to_owned()
        )]
    );
    assert!(tasks_from(&csv_rows("owner,when\nme,now\n")).is_err());
    assert!(tasks_from(&csv_rows("title\n")).is_err());
}
