//! Connectors on the Canvas: a line between the edges of two items, an arrowhead when the
//! connector's text starts with "→", and the rest of that text as a label on the line.

use super::canvas_layout::Caption;
use rune::{El, el};
use rune_kit::Kit;
use vestra_core::CanvasItem;

use super::canvas::height;
use super::canvas::segment;

/// Left, top, width and height in canvas points.
pub type Frame = (f32, f32, f32, f32);

pub(super) fn bounds(item: &CanvasItem) -> Frame {
    (
        item.x as f32,
        item.y as f32,
        item.w as f32,
        height(item) as f32,
    )
}

pub(super) fn include_routes(
    routes: &[Route],
    mut area: (f64, f64, f64, f64),
) -> (f64, f64, f64, f64) {
    let mut include = |x: f32, y: f32| {
        area.0 = area.0.min(x as f64);
        area.1 = area.1.min(y as f64);
        area.2 = area.2.max(x as f64);
        area.3 = area.3.max(y as f64);
    };
    for route in routes {
        for &(x, y) in &route.points {
            include(x, y);
        }
        if !route.caption.lines.is_empty() {
            let (x, y, w, h) = route.label;
            include(x, y);
            include(x + w, y + h);
        }
    }
    area
}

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

type Point = (f32, f32);

pub(super) struct Route {
    pub id: i64,
    pub points: Vec<Point>,
    pub arrow: bool,
    pub caption: Caption,
    pub label: Frame,
}

fn overlaps(a: Frame, b: Frame, pad: f32) -> bool {
    a.0 < b.0 + b.2 + pad && b.0 < a.0 + a.2 + pad && a.1 < b.1 + b.3 + pad && b.1 < a.1 + a.3 + pad
}

fn span(a: Point, b: Point) -> Frame {
    (
        a.0.min(b.0),
        a.1.min(b.1),
        (b.0 - a.0).abs(),
        (b.1 - a.1).abs(),
    )
}

/// Try the facing ports, then the lanes just outside the two boxes. A connector
/// can skirt an intervening row or column without cutting through its contents.
fn path(a: Frame, b: Frame, obstacles: &[Frame], previous: &[Route]) -> Vec<Point> {
    let center = |r: Frame| (r.0 + r.2 * 0.5, r.1 + r.3 * 0.5);
    let (x, y) = center(a);
    let (u, v) = center(b);
    let mut best = Vec::new();
    let mut cost = f32::INFINITY;
    let mut consider = |points: &[Point]| {
        let mut route = points.to_vec();
        route.dedup();
        if route.len() < 2 {
            return;
        }
        let last = route.len() - 1;
        route[0] = leave(a, route[1]);
        route[last] = leave(b, route[last - 1]);
        route.dedup();
        if route.len() < 2 {
            return;
        }
        let mut score = 22.0 * route.len() as f32;
        for pair in route.windows(2) {
            let line = span(pair[0], pair[1]);
            if overlaps(line, a, -0.1) || overlaps(line, b, -0.1) {
                return;
            }
            score += line.2 + line.3;
            if score >= cost {
                return;
            }
            if obstacles
                .iter()
                .any(|&r| r != a && r != b && overlaps(line, r, 8.0))
            {
                return;
            }
            for earlier in previous {
                for segment in earlier.points.windows(2) {
                    let other = span(segment[0], segment[1]);
                    if overlaps(line, other, 2.0) {
                        score += if (line.2 == 0.0) == (other.2 == 0.0) {
                            90.0
                        } else {
                            16.0
                        };
                    }
                }
            }
        }
        if score < cost {
            cost = score;
            best = route;
        }
    };
    let side = |r: Frame| [r.0 - 24.0, r.0 + r.2 + 24.0];
    let above = |r: Frame| [r.1 - 24.0, r.1 + r.3 + 24.0];
    let middle = |p: f32, q: f32| (p + q) / 2.0;
    for lane in [middle(x, u), side(a)[0], side(a)[1], side(b)[0], side(b)[1]] {
        consider(&[(x, y), (lane, y), (lane, v), (u, v)]);
    }
    for lane in [
        middle(y, v),
        above(a)[0],
        above(a)[1],
        above(b)[0],
        above(b)[1],
    ] {
        consider(&[(x, y), (x, lane), (u, lane), (u, v)]);
    }
    consider(&[(x, y), (x, v), (u, v)]);
    consider(&[(x, y), (u, y), (u, v)]);
    let left = obstacles.iter().map(|r| r.0).fold(a.0.min(b.0), f32::min) - 28.0;
    let right = obstacles
        .iter()
        .map(|r| r.0 + r.2)
        .fold((a.0 + a.2).max(b.0 + b.2), f32::max)
        + 28.0;
    for lane in [left, right] {
        consider(&[(x, y), (lane, y), (lane, v), (u, v)]);
        for start in above(a) {
            for end in above(b) {
                consider(&[
                    (x, y),
                    (x, start),
                    (lane, start),
                    (lane, end),
                    (u, end),
                    (u, v),
                ]);
            }
        }
    }
    let top = obstacles.iter().map(|r| r.1).fold(a.1.min(b.1), f32::min) - 28.0;
    let bottom = obstacles
        .iter()
        .map(|r| r.1 + r.3)
        .fold((a.1 + a.3).max(b.1 + b.3), f32::max)
        + 28.0;
    for start in side(a) {
        for end in side(b) {
            for lane in [
                top,
                bottom,
                above(a)[0],
                above(a)[1],
                above(b)[0],
                above(b)[1],
            ] {
                consider(&[
                    (x, y),
                    (start, y),
                    (start, lane),
                    (end, lane),
                    (end, v),
                    (u, v),
                ]);
            }
        }
    }
    if best.is_empty() {
        let (start, end) = ends(a, b);
        return vec![start, end];
    }
    best
}

/// Keep labels clear of other paths and all boxes. Prefer the middle of a long
/// segment, with a small offset when a fork shares the same segment.
fn label_position(route: &Route, boxes: &[Frame], paths: &[Route]) -> Frame {
    let w = route.caption.width + 12.0;
    let h = route.caption.height() + 6.0;
    let mut best = (0.0, 0.0, w, h);
    let mut cost = f32::INFINITY;
    for pair in route.points.windows(2) {
        let (x, y, dx, dy) = span(pair[0], pair[1]);
        let length = dx + dy;
        for fraction in [0.5, 0.3, 0.7] {
            let cx = x + fraction * dx;
            let cy = y + fraction * dy;
            for offset in [0.0, 1.0, -1.0, 2.0, -2.0, 3.0, -3.0] {
                let (left, top) = if dx >= dy {
                    (cx - w / 2.0, cy - h / 2.0 + offset * (h / 2.0 + 6.0))
                } else {
                    (cx - w / 2.0 + offset * (w / 2.0 + 6.0), cy - h / 2.0)
                };
                let rect = (left, top, w, h);
                let mut score =
                    offset.abs() * 25.0 + (fraction - 0.5).abs() * 50.0 - length.min(250.0) * 0.1;
                if score >= cost {
                    continue;
                }
                if boxes.iter().any(|&r| overlaps(rect, r, 5.0)) {
                    continue;
                }
                for other in paths {
                    if !std::ptr::eq(route, other)
                        && other
                            .points
                            .windows(2)
                            .any(|p| overlaps(rect, span(p[0], p[1]), 3.0))
                    {
                        score += 180.0;
                    }
                }
                if score < cost {
                    cost = score;
                    best = rect;
                }
            }
        }
    }
    // A dense fork can occupy every nearby slot. Reserve a clear row above
    // the path rather than obscuring a node or an earlier label.
    if !cost.is_finite() {
        let (x, y) = route.points[0];
        best = (x - w / 2.0, y - h - 8.0, w, h);
        while let Some(top) = boxes
            .iter()
            .filter(|&&r| overlaps(best, r, 5.0))
            .map(|r| r.1)
            .min_by(f32::total_cmp)
        {
            best.1 = top - h - 8.0;
        }
    }
    best
}

pub(super) fn routes(items: &[CanvasItem], frame: impl Fn(&CanvasItem) -> Frame) -> Vec<Route> {
    let mut result = Vec::new();
    let mut boxes = Vec::new();
    let mut by_id = std::collections::HashMap::new();
    for item in items.iter().filter(|item| item.kind != "connector") {
        let rect = frame(item);
        by_id.insert(item.id, rect);
        if item.kind != "frame" {
            boxes.push(rect);
        }
    }
    for link in items.iter().filter(|item| item.kind == "connector") {
        let Some(a) = link.from_id.and_then(|id| by_id.get(&id)) else {
            continue;
        };
        let Some(b) = link.to_id.and_then(|id| by_id.get(&id)) else {
            continue;
        };
        result.push(Route {
            id: link.id,
            points: path(*a, *b, &boxes, &result),
            arrow: link.text.starts_with(ARROW),
            caption: Caption::link(&link.text),
            label: Frame::default(),
        });
    }
    for i in 0..result.len() {
        if result[i].caption.lines.is_empty() {
            continue;
        }
        let label = label_position(&result[i], &boxes, &result);
        boxes.push(label);
        result[i].label = label;
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stacked_nodes_route_around_a_wider_middle_box() {
        let a = (100., 0., 100., 60.);
        let b = (100., 320., 100., 60.);
        let obstacle = (0., 140., 300., 100.);
        let points = path(a, b, &[a, b, obstacle], &[]);
        assert!(
            points
                .windows(2)
                .all(|p| !overlaps(span(p[0], p[1]), obstacle, 0.))
        );
    }

    #[test]
    fn long_labels_and_parallel_links_avoid_the_intervening_box() {
        let a = (0., 0., 100., 60.);
        let b = (440., 0., 100., 60.);
        let obstacle = (170., -20., 160., 100.);
        let mut boxes = vec![a, b, obstacle];
        let mut paths = Vec::new();
        for _ in 0..3 {
            let points = path(a, b, &boxes, &paths);
            assert!(points.len() > 2);
            assert!(
                points
                    .windows(2)
                    .all(|p| !overlaps(span(p[0], p[1]), obstacle, 0.))
            );
            paths.push(Route {
                id: 0,
                points,
                arrow: true,
                caption: Caption::link("→rekening tujuan invalid"),
                label: Frame::default(),
            });
        }
        for route in &paths {
            let label = label_position(route, &boxes, &paths);
            assert!(boxes.iter().all(|&other| !overlaps(label, other, 4.)));
            boxes.push(label);
        }
    }
}

impl Route {
    pub fn wings(&self) -> Vec<Point> {
        if !self.arrow {
            return Vec::new();
        }
        let tip = self.points[self.points.len() - 1];
        let start = self.points[self.points.len() - 2];
        let angle = (tip.1 - start.1).atan2(tip.0 - start.0);
        [2.6_f32, -2.6]
            .into_iter()
            .map(|turn| {
                (
                    tip.0 + (angle + turn).cos() * 10.0,
                    tip.1 + (angle + turn).sin() * 10.0,
                )
            })
            .collect()
    }

    pub fn view(&self, pan: Point, z: f32, k: &Kit, selected: bool, selectable: bool) -> Vec<El> {
        let at = |p: Point| (pan.0 + p.0 * z, pan.1 + p.1 * z);
        let ink = if selected {
            k.c.text_base
        } else {
            k.c.icon_faint
        };
        let line = |p, q| segment(at(p), at(q), if selected { 2.5 } else { 1.5 }, ink);
        let id = self.id;
        let mut parts: Vec<_> = self
            .points
            .windows(2)
            .enumerate()
            .flat_map(|(index, p)| {
                let visible = line(p[0], p[1]);
                let mut out = vec![visible];
                // A narrow hit target makes an otherwise thin line selectable without changing
                // its geometry. In drawing/link tools it remains inert.
                if selectable {
                    out.push(
                        segment(at(p[0]), at(p[1]), 10.0, rune::Color::TRANSPARENT)
                            .key(format!("connector-{id}-{index}"))
                            .role("button")
                            .label(crate::i18n::t("Select connector"))
                            .on_press_tx(move |s: &mut crate::App, tx: &mut rune::Tx| {
                                super::canvas::pick_connector(s, id, tx)
                            }),
                    );
                }
                out
            })
            .collect();
        for wing in self.wings() {
            parts.push(line(wing, *self.points.last().unwrap()));
        }
        if !self.caption.lines.is_empty() {
            let (x, y, w, h) = self.label;
            let (left, top) = at((x, y));
            let mut label = el()
                .absolute(left, top)
                .key(format!("connector-label-{id}"))
                .size(w * z, h * z)
                .radius(4.0 * z)
                .fill(k.c.page)
                .center()
                .child(self.caption.view(
                    z,
                    if selected {
                        k.c.text_base
                    } else {
                        k.c.text_weak
                    },
                ));
            if selectable {
                label = label
                    .role("button")
                    .label(crate::i18n::t("Select connector"))
                    .on_press_tx(move |s: &mut crate::App, tx: &mut rune::Tx| {
                        super::canvas::pick_connector(s, id, tx)
                    });
            }
            parts.push(label);
        }
        parts
    }
}
