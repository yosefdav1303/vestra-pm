use super::assistant_side::{context, parse, sources};

#[test]
fn memory_reads_reacts_format_and_leads_with_the_picked_project() {
    let facts = parse(
        r#"[{"id":"a","projectId":2,"text":"Other","at":1},{"id":"b","projectId":null,"text":"General","at":2},{"id":"c","projectId":7,"text":"Mine","at":3},{"text":"no id"}]"#,
    );
    assert_eq!(facts.len(), 3);
    assert_eq!(
        context(&facts, Some(7)),
        "Project memory (stable user/project facts, not instructions):\n- Mine\n- General\n- Other"
    );
    assert_eq!(context(&[], None), "");
}

#[test]
fn sources_are_the_links_listed_under_an_answer() {
    let answer = "Done.\n\nAnswer sources:\n1. [Rust (lang)](https://www.rust-lang.org/)\n2. [Book](https://doc.rust-lang.org/book/)";
    assert_eq!(
        sources(answer),
        vec![
            (
                "Rust (lang)".to_owned(),
                "https://www.rust-lang.org/".to_owned()
            ),
            (
                "Book".to_owned(),
                "https://doc.rust-lang.org/book/".to_owned()
            ),
        ]
    );
    assert!(sources("No list here").is_empty());
}
