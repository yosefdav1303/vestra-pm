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
        export_id: Some((100, id)),
        title: title.into(),
        body: body.into(),
    };
    insert_pages(&mut db, vec![page(1, "Other", "Keep")]).unwrap();
    let example = concat!(
        "```md title=example\n[Source](vestra-note:1)\n```\n",
        "~~~\n[Demo](vestra-note:3)\n~~~\n",
        "```sql SELECT 1\n``` print('hello')\n\n---"
    );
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
fn only_pages_from_the_same_export_can_supply_a_source() {
    use std::io::Read;

    let root = tempfile::tempdir().unwrap();
    vestra_core::ensure_layout(root.path()).unwrap();
    let mut db = vestra_core::open_database(&vestra_core::database_path(root.path())).unwrap();
    let link = "[Source](vestra-note:1)";
    insert_pages(&mut db, vec![imported_page("Minutes", "Meeting")]).unwrap();
    vestra_core::create_note(
        &db,
        "Decision".into(),
        String::new(),
        String::new(),
        link.into(),
        None,
        None,
    )
    .unwrap();
    let path = vestra_core::export_notes_markdown_zip(root.path()).unwrap();
    let mut zip = zip::ZipArchive::new(std::fs::File::open(path).unwrap()).unwrap();
    let mut read = |name| {
        let mut text = String::new();
        zip.by_name(name)
            .unwrap()
            .read_to_string(&mut text)
            .unwrap();
        imported_page(&text, "Renamed")
    };
    let meeting = read("Inbox/Meeting-1.md");
    let decision = read("Inbox/Decision-2.md");
    assert_eq!(meeting.body, "Minutes");
    assert_eq!(decision.body, link);
    assert_eq!(meeting.export_id.unwrap().0, decision.export_id.unwrap().0);
    let mut other = read("Inbox/Meeting-1.md");
    other.export_id.as_mut().unwrap().0 ^= 1;
    insert_pages(
        &mut db,
        vec![decision, other, imported_page("Other", "Roadmap-1")],
    )
    .unwrap();
    assert_eq!(
        vestra_core::get_note(&db, 3).unwrap().body,
        format!("Source · #1 ({})", t("unavailable"))
    );
    insert_pages(&mut db, vec![meeting, read("Inbox/Decision-2.md")]).unwrap();
    assert_eq!(
        vestra_core::get_note(&db, 7).unwrap().body,
        "[Source](vestra-note:6)"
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
