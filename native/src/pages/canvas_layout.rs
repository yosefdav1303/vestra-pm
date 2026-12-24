//! Measure captions in canvas coordinates. Zoom changes their scale, never their line breaks.
use std::collections::{HashMap, VecDeque};

use rune::text::{RichLayoutOptions, measure, measure_lines_with};
use vestra_core::{CanvasBounds, CanvasItem};

use super::canvas::height;
use super::parts::face;

pub(super) struct Caption {
    pub lines: Vec<String>,
    pub width: f32,
    pub size: f32,
}

impl Caption {
    pub fn view(&self, zoom: f32, color: rune::Color) -> rune::El {
        let size = self.size * zoom;
        let mut column = rune::col().items_center();
        for line in &self.lines {
            column = column.child(
                rune::text(line.clone())
                    .font(face(size, 500.0).lh(size * 1.3))
                    .h(size * 1.3)
                    .color(color),
            );
        }
        column
    }

    pub fn new(words: &str, size: f32, width: f32) -> Self {
        let style = face(size, 500.0).lh(size * 1.3);
        let mut widest = 0.0_f32;
        let lines = measure_lines_with(
            words,
            style,
            Some(width.max(20.0)),
            RichLayoutOptions::new().wrap_anywhere(),
        )
        .into_iter()
        .map(|(range, _)| {
            let line = words[range].trim();
            widest = widest.max(measure(line, &[], style, None).0);
            line.to_owned()
        })
        .collect();
        Self {
            lines,
            width: widest.ceil(),
            size,
        }
    }

    pub fn height(&self) -> f32 {
        self.lines.len() as f32 * self.size * 1.3
    }

    pub fn link(text: &str) -> Self {
        Self::new(text.trim_start_matches('→').trim(), 12.0, 100.0)
    }

    pub fn shape(item: &CanvasItem) -> Self {
        let (shape, label) = item.text.split_once('\n').unwrap_or(("", ""));
        let fraction = match shape {
            "diamond" => 0.59,
            "ellipse" => 0.77,
            _ => 1.0,
        };
        Self::new(label, 14.0, (item.w as f32 * fraction - 20.0).max(64.0))
    }
}

pub(super) fn sized_node(item: &CanvasItem, task_title: Option<&str>) -> CanvasBounds {
    let mut node = CanvasBounds::from(item);
    node.h = height(item);
    if item.kind == "shape" {
        let label = Caption::shape(item);
        if !label.lines.is_empty() {
            let (portion, min_width) = match item.text.lines().next() {
                Some("diamond") => (0.39, 158.0),
                Some("ellipse") => (0.55, 120.0),
                Some("arrow") => (0.42, 100.0),
                _ => (1.0, 90.0),
            };
            node.w = node.w.max(min_width);
            node.h = node
                .h
                .max(((label.height() as f64 + 10.0) / portion).ceil() + 8.0);
        }
    } else {
        let (size, weight, padding, header, min_width) = match item.kind.as_str() {
            "sticky" => (12.0, 450.0, 32.0, 32.0, 100.0),
            "task" => (12.5, 700.0, 28.0, 48.0, 200.0),
            "text" => (22.0, 500.0, 0.0, 4.0, 80.0),
            _ => return node,
        };
        let style = face(size, weight).lh(size * 1.4);
        let text = task_title.unwrap_or(&item.text);
        let longest = measure(text, &[], style, Some(0.0)).0;
        node.w = node
            .w
            .max(min_width)
            .max((longest + padding + 4.0).ceil() as f64);
        let inner = node.w as f32 - padding;
        node.h = node
            .h
            .max((measure(text, &[], style, Some(inner)).1 + header).ceil() as f64);
    }
    node
}

/// Peel off sources in order. For a cycle, start at the first remaining member
/// with the fewest incoming edges and treat its incoming links as return paths.
fn layers(nodes: &[CanvasBounds], edges: &[(i64, i64)]) -> Vec<Vec<usize>> {
    let index: HashMap<_, _> = nodes.iter().enumerate().map(|(i, n)| (n.id, i)).collect();
    let mut next = vec![vec![]; nodes.len()];
    let mut incoming = vec![0; nodes.len()];
    for (from, to) in edges {
        if let (Some(&a), Some(&b)) = (index.get(from), index.get(to)) {
            next[a].push(b);
            incoming[b] += 1;
        }
    }
    let mut ready: VecDeque<_> = (0..nodes.len()).filter(|&i| incoming[i] == 0).collect();
    let mut ranks = vec![0; nodes.len()];
    let mut used = vec![false; nodes.len()];
    let mut layers = Vec::new();
    for _ in nodes {
        let i = ready.pop_front().unwrap_or_else(|| {
            (0..nodes.len())
                .filter(|&i| !used[i])
                .min_by_key(|&i| incoming[i])
                .unwrap()
        });
        used[i] = true;
        if ranks[i] == layers.len() {
            layers.push(Vec::new());
        }
        layers[ranks[i]].push(i);
        for &other in &next[i] {
            if !used[other] {
                ranks[other] = ranks[other].max(ranks[i] + 1);
                incoming[other] -= 1;
                if incoming[other] == 0 {
                    ready.push_back(other);
                }
            }
        }
    }
    layers
}

/// Fold long chains at the ends of rows so consecutive steps remain neighbours.
/// Each column gets the width of its widest item, each row the height of its tallest branch.
pub(super) fn arrange(
    nodes: &mut [CanvasBounds],
    edges: &[(i64, i64)],
    gap: (f64, f64),
    viewport: (f32, f32),
) {
    if nodes.is_empty() {
        return;
    }
    let mut layers = layers(nodes, edges);
    if layers.len() == 1 && layers[0].len() > 1 {
        layers = (0..nodes.len()).map(|i| vec![i]).collect();
    }
    let left = nodes.iter().map(|n| n.x).fold(f64::INFINITY, f64::min);
    let top = nodes.iter().map(|n| n.y).fold(f64::INFINITY, f64::min);
    let heights: Vec<_> = layers
        .iter()
        .map(|layer| layer.iter().map(|&i| nodes[i].h + 40.0).sum::<f64>() - 40.0)
        .collect();
    let slot = |i: usize, columns: usize| {
        if (i / columns).is_multiple_of(2) {
            i % columns
        } else {
            columns - 1 - i % columns
        }
    };
    let mut best = f64::INFINITY;
    let mut widths = Vec::new();
    let mut rows = Vec::new();
    // Bound the number of alternatives for large boards.
    let limit = ((layers.len() as f64).sqrt() * 3.0).ceil() as usize;
    for columns in 1..=layers.len().min(limit) {
        let mut across = vec![0.0_f64; columns];
        let mut down = vec![0.0_f64; layers.len().div_ceil(columns)];
        for (i, layer) in layers.iter().enumerate() {
            let col = slot(i, columns);
            for &j in layer {
                across[col] = across[col].max(nodes[j].w);
            }
            down[i / columns] = down[i / columns].max(heights[i]);
        }
        let width = across.iter().sum::<f64>() + gap.0 * (columns - 1) as f64;
        let height = down.iter().sum::<f64>() + gap.1 * (down.len() - 1) as f64;
        let score = (width / viewport.0 as f64).max(height / viewport.1 as f64);
        if score < best {
            best = score;
            widths = across;
            rows = down;
        }
    }
    let columns = widths.len();
    let mut y = top;
    for (i, layer) in layers.iter().enumerate() {
        let row = i / columns;
        if i > 0 && i % columns == 0 {
            y += rows[row - 1] + gap.1;
        }
        let col = slot(i, columns);
        let x = left + widths[..col].iter().sum::<f64>() + gap.0 * col as f64;
        let mut at = y + (rows[row] - heights[i]) * 0.5;
        for &j in layer {
            let node = &mut nodes[j];
            node.x = (x + (widths[col] - node.w) * 0.5).round();
            node.y = at.round();
            at += node.h + 40.0;
        }
    }
}
