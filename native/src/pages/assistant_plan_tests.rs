use super::assistant_act::Kind;
use super::assistant_make::Want;
use super::assistant_plan::{answering, applied, proposing};

#[test]
fn a_question_waits_on_its_last_step() {
    let plan = answering(Want::Chat, true);
    assert_eq!(plan.steps[2..], ["Search the web", "Write the answer"]);
    assert_eq!(plan.at, 3);
    assert_eq!(
        answering(Want::Document, false).steps[2],
        "Draft the document"
    );
}

#[test]
fn a_change_waits_for_approval_then_ends_done() {
    let kind = Kind::Tidy { canvas: 1 };
    let plan = proposing(&kind);
    assert_eq!(plan.steps[plan.at], "Wait for approval before writing data");
    let plan = applied(&kind);
    assert_eq!((plan.steps[2], plan.at), ("Update Canvas layout", 3));
}
