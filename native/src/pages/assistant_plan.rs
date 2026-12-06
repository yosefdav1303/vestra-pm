//! The Assistant's working plan: the steps of the request in hand, shown above the sources.

use rune::{El, col, el, icon, row, text};
use rune_kit::Kit;

use super::assistant_act::Kind;
use super::assistant_make::Want;
use super::parts::face;
use crate::i18n::t;
use crate::ui;

/// The steps in order; the ones before `at` are done and the one at `at` is in hand.
#[derive(Default)]
pub struct Plan {
    pub steps: Vec<&'static str>,
    pub at: usize,
}

impl Plan {
    pub fn finish(&mut self) {
        self.at = self.steps.len();
    }
}

/// A question to the provider, waiting on its last step.
pub fn answering(want: Want, web: bool) -> Plan {
    let mut steps = vec![
        "Understand the request and recent chat",
        "Gather workspace evidence",
    ];
    if web {
        steps.push("Search the web");
    }
    steps.push(match want {
        Want::Diagram => "Design the diagram",
        Want::Design => "Design the UI/UX mockup",
        Want::Document => "Draft the document",
        Want::Chat => "Write the answer",
    });
    let at = steps.len() - 1;
    Plan { steps, at }
}

/// A workspace change that waits for approval.
pub fn proposing(kind: &Kind) -> Plan {
    let steps = match kind {
        Kind::Tidy { .. } => vec![
            "Understand the Canvas tool request",
            "Prepare guarded layout changes",
        ],
        Kind::Split { .. } => vec![
            "Understand the workspace change request",
            "Find the parent task",
        ],
        Kind::Schedule { .. } => vec![
            "Understand the workspace change request",
            "Parse the schedule",
        ],
        Kind::Create { .. } => vec![
            "Understand the workspace change request",
            "Parse task details",
        ],
    };
    let mut plan = Plan { steps, at: 2 };
    plan.steps.push("Wait for approval before writing data");
    plan
}

/// An approved workspace change, written.
pub fn applied(kind: &Kind) -> Plan {
    let write = match kind {
        Kind::Split { .. } => "Create subtasks in workspace",
        Kind::Schedule { .. } => "Update the task schedule",
        Kind::Tidy { .. } => "Update Canvas layout",
        Kind::Create { .. } => "Create task in workspace",
    };
    Plan {
        steps: vec!["Approval received", "Create undo checkpoint", write],
        at: 3,
    }
}

pub fn view(plan: &Plan, k: &Kit) -> El {
    let c = &k.c;
    let mut list = col().key("chat-plan").w_full().gap(7.0).pt(10.0).pb(18.0);
    for (index, step) in plan.steps.iter().enumerate() {
        let mut check = el()
            .size(14.0, 14.0)
            .radius(4.0)
            .border(1.0, c.border_strong)
            .center();
        if index < plan.at {
            check = check
                .fill(c.text_base)
                .child(icon(&ui::CHECK, 10.0).color(c.page));
        }
        let color = match index.cmp(&plan.at) {
            std::cmp::Ordering::Less => c.text_muted,
            std::cmp::Ordering::Equal => c.text_base,
            std::cmp::Ordering::Greater => c.text_faint,
        };
        list = list.child(
            row().gap(8.0).center_y().child(check).child(
                text(t(step).to_owned())
                    .font(face(12.0, if index == plan.at { 600.0 } else { 400.0 }).lh(17.0))
                    .color(color)
                    .wrap(),
            ),
        );
    }
    col()
        .w_full()
        .child(
            row()
                .gap(6.0)
                .center_y()
                .child(icon(&ui::LIST_CHECKS, 12.0).color(c.text_faint))
                .child(ui::eyebrow(t("AI plan"), k)),
        )
        .child(list)
}
