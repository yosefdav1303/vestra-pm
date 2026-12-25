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
        Kind::Note { .. } | Kind::Edit { .. } => vec![
            "Understand the workspace change request",
            "Prepare the change",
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
        Kind::Note { .. } => "Create note in workspace",
        Kind::Edit { .. } => "Change the task",
    };
    Plan {
        steps: vec!["Approval received", "Create undo checkpoint", write],
        at: 3,
    }
}

/// The step in hand pulses, so the plan reads as work in progress rather than a static list.
static PULSE: [rune::Beat; 3] = [
    rune::Beat::new(0.0).opacity(0.25),
    rune::Beat::new(0.65).opacity(1.0),
    rune::Beat::new(1.3).opacity(0.25),
];

pub fn view(plan: &Plan, k: &Kit) -> El {
    let c = &k.c;
    let mut list = col().key("chat-plan").w_full().gap(7.0).pt(10.0).pb(18.0);
    for (index, step) in plan.steps.iter().enumerate() {
        let mut check = el().size(14.0, 14.0).center();
        if index < plan.at {
            check = check.child(icon(&ui::CHECK, 14.0).color(c.success.fg));
        } else {
            let mut dot = el().size(6.0, 6.0).radius(3.0).fill(if index == plan.at {
                c.text_base
            } else {
                c.border_strong
            });
            if index == plan.at {
                dot = dot.sequence(rune::Sequence::new(&PULSE).repeating());
            }
            check = check.child(dot);
        }
        let color = match index.cmp(&plan.at) {
            std::cmp::Ordering::Less => c.text_muted,
            std::cmp::Ordering::Equal => c.text_base,
            std::cmp::Ordering::Greater => c.text_faint,
        };
        list = list.child(
            row().gap(8.0).center_y().child(check).child(
                text(t(step).to_owned())
                    .font(face(12.0, if index == plan.at { 500.0 } else { 400.0 }).lh(17.0))
                    .color(color)
                    .wrap()
                    .shrink(),
            ),
        );
    }
    col()
        .w_full()
        .child(
            row()
                .w_full()
                .gap(6.0)
                .center_y()
                .child(icon(&ui::LIST_CHECKS, 14.0).color(c.text_faint))
                .child(ui::eyebrow(t("AI plan"), k))
                .child(rune::spacer())
                .children(
                    (plan.at >= plan.steps.len())
                        .then(|| ui::pill(t("Done"), Some(ui::rgb("#4fcf8c")), k)),
                ),
        )
        .child(list)
}
