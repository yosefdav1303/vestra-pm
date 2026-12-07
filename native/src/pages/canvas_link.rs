//! Connectors on the Canvas: a line between the edges of two items, an arrowhead when the
//! connector's text starts with "→", and the rest of that text as a label on the line.

use rune::{El, el, text};
use rune_kit::Kit;

use super::canvas::segment;
use super::parts::face;

/// Left, top, width and height on screen.
pub type Frame = (f32, f32, f32, f32);

const ARROW: char = '→';

/// Where the line from the center of `frame` toward `other` leaves `frame`.
fn leave(frame: Frame, other: (f32, f32)) -> (f32, f32) {
    let (cx, cy) = (frame.0 + frame.2 / 2.0, frame.1 + frame.3 / 2.0);
    let (dx, dy) = (other.0 - cx, other.1 - cy);
    if dx == 0.0 && dy == 0.0 {
        return (cx, cy);
    }
    let across = if dx == 0.0 {
        f32::INFINITY
    } else {
        frame.2 / 2.0 / dx.abs()
    };
    let down = if dy == 0.0 {
        f32::INFINITY
    } else {
        frame.3 / 2.0 / dy.abs()
    };
    let reach = across.min(down).min(1.0);
    (cx + dx * reach, cy + dy * reach)
}

/// The two ends of a connector, on the edges of the items it joins.
pub fn ends(from: Frame, to: Frame) -> ((f32, f32), (f32, f32)) {
    let middle = |frame: Frame| (frame.0 + frame.2 / 2.0, frame.1 + frame.3 / 2.0);
    (leave(from, middle(to)), leave(to, middle(from)))
}

pub fn view(words: &str, from: Frame, to: Frame, z: f32, k: &Kit) -> Vec<El> {
    let (start, tip) = ends(from, to);
    let color = k.c.icon_faint;
    let mut parts = vec![segment(start, tip, 1.5, color)];
    let Some(label) = words.strip_prefix(ARROW) else {
        return parts;
    };
    let angle = (tip.1 - start.1).atan2(tip.0 - start.0);
    for turn in [2.6_f32, -2.6] {
        let wing = (
            tip.0 + (angle + turn).cos() * 9.0 * z.max(0.6),
            tip.1 + (angle + turn).sin() * 9.0 * z.max(0.6),
        );
        parts.push(segment(wing, tip, 1.5, color));
    }
    let label = label.trim();
    if !label.is_empty() {
        let (x, y) = ((start.0 + tip.0) / 2.0, (start.1 + tip.1) / 2.0);
        let wide = 120.0 * z;
        parts.push(
            el().absolute(x - wide / 2.0, y - 9.0 * z)
                .size(wide, 18.0 * z)
                .center()
                .child(
                    el().px(4.0 * z).radius(4.0 * z).fill(k.c.page).child(
                        text(label.to_owned())
                            .font(face(10.5 * z, 500.0))
                            .color(k.c.text_weak),
                    ),
                ),
        );
    }
    parts
}
