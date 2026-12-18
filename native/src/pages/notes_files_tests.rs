use super::notes_files::{file_line, reference};

#[test]
fn document_reference_reads_plain_and_bracketed_names() {
    assert_eq!(
        reference("[spec.pdf](vestra-file:12)"),
        Some(("spec.pdf", 12))
    );
    assert_eq!(
        reference("[spec [draft].pdf](vestra-file:13)"),
        Some(("spec [draft].pdf", 13))
    );
    assert_eq!(reference("![img.png](vestra-file:12)"), None);
    assert_eq!(reference("[page](vestra-note:12)"), None);
    assert_eq!(reference("[broken](vestra-file:x)"), None);
}

#[test]
fn document_line_round_trips() {
    let line = file_line("Project brief.docx", 42);
    assert_eq!(line, "[Project brief.docx](vestra-file:42)");
    assert_eq!(reference(&line), Some(("Project brief.docx", 42)));
}
