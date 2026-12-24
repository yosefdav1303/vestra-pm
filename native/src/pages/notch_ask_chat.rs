//! Questions and answers in the Notch Ask tab.

use rune::{Color, El, col, el, icon, row, text};

use super::notch::{face, ink};
use crate::ui;

pub(super) fn answer_lines(content: &str, color: Color) -> Vec<El> {
    content
        .lines()
        .map(|line| {
            text(if line.is_empty() { " " } else { line })
                .font(face(13.0, 480.0))
                .color(color)
                .wrap()
        })
        .collect()
}

/// What was asked, quiet above its answer.
pub(super) fn asked(question: &str) -> El {
    row()
        .w_full()
        .gap(10.0)
        .items_start()
        .child(el().size(24.0, 18.0).center().child(icon(&ui::MESSAGE, 13.0).color(ink(0.5))))
        .child(
            el().grow(1.0).min_w(0.0).child(
                text(question.to_owned())
                    .font(face(12.0, 500.0).lh(18.0))
                    .color(ink(0.62))
                    .wrap(),
            ),
        )
}

/// An answer with the assistant's mark beside it.
pub(super) fn answered(lines: Vec<El>) -> El {
    row()
        .w_full()
        .gap(10.0)
        .items_start()
        .child(
            el().size(24.0, 24.0)
                .center()
                .radius(7.0)
                .fill(ink(0.1))
                .child(icon(&ui::ASSISTANT, 13.0).color(ink(0.8))),
        )
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(2.0)
                .pt(2.0)
                .children(lines),
        )
}

pub(super) fn chat_turn(question: &str, answer: &str) -> El {
    col()
        .w_full()
        .gap(6.0)
        .child(asked(question))
        .child(answered(answer_lines(answer, ink(0.96))))
}
