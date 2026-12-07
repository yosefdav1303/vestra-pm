use super::assistant_attach::{Doc, outgoing, shown};
use std::path::PathBuf;

fn doc(name: &str, text: &str) -> Doc {
    Doc {
        name: name.to_owned(),
        text: text.to_owned(),
        image: None,
        source: None,
    }
}

#[test]
fn a_first_question_without_documents_is_sent_as_typed() {
    assert_eq!(outgoing(&[], &[], "hello"), "hello");
    assert_eq!(shown("hello", &[]), "hello");
}

#[test]
fn earlier_turns_and_documents_come_before_the_question() {
    let earlier = vec![(true, "who?".to_owned()), (false, "Ana".to_owned())];
    let sent = outgoing(&earlier, &[doc("plan.md", "ship friday")], "when?");
    let turns = sent.find("User: who?\nAssistant: Ana").unwrap();
    let file = sent.find("[plan.md]\nship friday").unwrap();
    let question = sent.find("Question:\nwhen?").unwrap();
    assert!(turns < file && file < question);
    assert!(shown("when?", &[doc("plan.md", "")]).ends_with("plan.md"));
}

#[test]
fn long_documents_are_cut_to_the_shared_budget() {
    let long = "x".repeat(40_000);
    let sent = outgoing(&[], &[doc("a.txt", &long), doc("b.txt", &long)], "sum");
    assert!(sent.len() < 25_000);
    assert!(sent.contains("[b.txt]"));
}

#[test]
fn spreadsheet_attachment_metadata_round_trips_through_saved_chats() {
    let saved = serde_json::json!({
        "chats": [{
            "id": 7,
            "title": "Excel",
            "folder": "",
            "turns": [],
            "acts": [],
            "attachments": [{ "name": "budget.xlsx", "path": "/tmp/budget.xlsx" }]
        }]
    });
    let chats = super::assistant::read_chats(&saved);
    assert_eq!(chats[0].attachments.len(), 1);
    assert_eq!(chats[0].attachments[0].name, "budget.xlsx");
    assert_eq!(
        chats[0].attachments[0].path,
        PathBuf::from("/tmp/budget.xlsx")
    );
}
