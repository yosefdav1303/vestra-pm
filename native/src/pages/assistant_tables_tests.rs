use super::assistant_tables::{reply_pieces, tables_tsv, Piece};

const WIDE: &str = "| Task | Owner | Status | Due date | Notes |\n| --- | --- | --- | --- | --- |\n| Prepare the quarterly treasury report | Ana | In progress | 2026-12-30 | Waiting on the bank statement |\n| Review settlement | Budi | Done | 2026-12-20 | None |";

#[test]
fn tables_in_a_reply_become_tab_separated_rows() {
    let reply = format!("Here is the plan:\n\n{WIDE}\n\nAnd a second one:\n\n| A | B |\n|---|---|\n| `x\\|y` | **bold** [link](https://a.b) |\n\nDone.");
    assert_eq!(
        tables_tsv(&reply),
        vec![
            "Task\tOwner\tStatus\tDue date\tNotes\nPrepare the quarterly treasury report\tAna\tIn progress\t2026-12-30\tWaiting on the bank statement\nReview settlement\tBudi\tDone\t2026-12-20\tNone".to_owned(),
            "A\tB\nx|y\tbold link".to_owned(),
        ]
    );
    assert!(tables_tsv("No table here.\n\n```\n| a | b |\n|---|---|\n```").is_empty());
}

#[test]
fn a_reply_is_split_into_text_and_tables_in_order() {
    let reply = format!("Here is the plan:\n\n{WIDE}\n\nDone.");
    let pieces = reply_pieces(&reply);
    assert_eq!(pieces.len(), 3, "{pieces:?}");
    assert!(matches!(&pieces[0], Piece::Text(t) if t.trim() == "Here is the plan:"));
    assert!(matches!(&pieces[1], Piece::Table { source, tsv } if source.contains("| Review settlement |") && tsv.starts_with("Task\tOwner")));
    assert!(matches!(&pieces[2], Piece::Text(t) if t.trim() == "Done."));
    // Without a table the reply stays one piece, drawn as before.
    assert_eq!(reply_pieces("Just words."), vec![Piece::Text("Just words.".to_owned())]);
}

fn chat_elements(reply: &str) -> Vec<rune::ElementInfo> {
    let root = tempfile::tempdir().unwrap();
    let mut app = crate::test_app(root.path());
    super::bot_view::load(&mut app);
    // A workspace with a task is past the welcome card.
    app.store.write(|db| vestra_core::create_task(db, "Task".into(), String::new(), "medium".into(), None, None)).unwrap();
    app.page = crate::Page::Assistant;
    app.chat.thread = vec![(true, "buat tabel".into()), (false, reply.to_owned())];
    let mut rt = rune::Runtime::new(app, crate::view, (1280., 850.), rune::Env::new(true, 1.0));
    for _ in 0..4 {
        rt.frame(1.0 / 60.0);
    }
    rt.elements()
}

#[test]
fn a_wide_table_in_a_chat_reply_scrolls_sideways() {
    let elements = chat_elements(WIDE);
    assert!(
        elements.iter().any(|el| el.scroll_axes[0]),
        "wide table should sit in a horizontal scroll viewport"
    );
}

#[test]
fn each_table_in_a_chat_reply_has_its_own_copy_button() {
    let reply = format!("{WIDE}\n\nBetween.\n\n| A | B |\n|---|---|\n| 1 | 2 |");
    let elements = chat_elements(&reply);
    for key in ["chat-table-copy-1-0", "chat-table-copy-1-1"] {
        let button = elements.iter().find(|el| el.key.as_deref() == Some(key));
        assert!(button.is_some(), "missing {key}");
    }
    assert!(!elements.iter().any(|el| el.key.as_deref() == Some("chat-table-copy-1-2")));
}

#[test]
fn a_long_code_line_in_a_chat_reply_still_wraps() {
    let long = "x".repeat(400);
    let elements = chat_elements(&format!("```\n{long}\n```"));
    let code = elements.iter().find(|el| el.text.as_deref() == Some(long.as_str())).expect("code text");
    assert!(code.rect[3] > 30.0, "code line should wrap onto several lines: {:?}", code.rect);
    assert!(!elements.iter().any(|el| el.scroll_axes[0]), "code block should not scroll sideways");
}

