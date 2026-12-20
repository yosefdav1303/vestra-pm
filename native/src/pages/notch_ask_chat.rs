//! Chat bubbles for the Notch Ask tab.

use rune::{Color, El, col, el, row, text};

use super::notch::{face, ink};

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

pub(super) fn user_bubble(question: &str, accent: Color) -> El {
    row().w_full().justify_end().child(
        el().max_w(500.0)
            .px(11.0)
            .py(7.0)
            .corners([13.0, 13.0, 4.0, 13.0])
            .fill(accent.alpha(0.18))
            .border(1.0, accent.alpha(0.24))
            .child(
                text(question.to_owned())
                    .font(face(12.5, 560.0).lh(17.0))
                    .color(ink(0.92))
                    .wrap(),
            ),
    )
}

pub(super) fn assistant_bubble(lines: Vec<El>) -> El {
    let mut bubble = col()
        .max_w(540.0)
        .px(11.0)
        .py(8.0)
        .gap(2.0)
        .corners([13.0, 13.0, 13.0, 4.0])
        .fill(ink(0.055))
        .border(1.0, ink(0.07));
    for line in lines {
        bubble = bubble.child(line);
    }
    row().w_full().child(bubble)
}

pub(super) fn chat_turn(question: &str, answer: &str, accent: Color) -> El {
    col()
        .w_full()
        .gap(6.0)
        .child(user_bubble(question, accent))
        .child(assistant_bubble(answer_lines(answer, ink(0.9))))
}
