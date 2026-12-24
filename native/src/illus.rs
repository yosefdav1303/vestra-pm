//! Small isometric drawings for cards: grey solids with one block in the item's colour.

use rune::shape::{LineCap, Shape as Drawing};
use rune::{Color, El, canvas, el};
use rune_kit::Kit;

use crate::ui;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    Bars,
    Sheets,
    Drawer,
    Steps,
    Board,
    Card,
    Cube,
}

/// Top, left and right faces of a solid.
type Faces = [Color; 3];

struct Sketch {
    out: Drawing,
    grey: Faces,
    shadow: Color,
    ink: Color,
    block: Faces,
}

fn hex(value: &str) -> Color {
    rune::color::hex(value).unwrap_or(Color::BLACK)
}

/// Where a corner lands in the 128 point square every drawing shares.
fn point(x: f32, y: f32, z: f32) -> [f32; 2] {
    [64.0 + (x - y) * 0.866, 86.0 + (x + y) * 0.5 - z]
}

impl Sketch {
    fn new(tone: u32, light: bool) -> Self {
        let (grey, shadow, ink) = if light {
            (["#fbfaf8", "#dddad3", "#b9b5ac"], "#e2dfd8", "#55524b")
        } else {
            (["#5c5c65", "#3b3b42", "#2b2b31"], "#101012", "#8a8a94")
        };
        let tone = ui::solid(tone);
        Self {
            out: Drawing::new(),
            grey: grey.map(hex),
            shadow: hex(shadow),
            ink: hex(ink),
            block: [
                ui::blend(tone, Color::WHITE, 0.35),
                tone,
                ui::blend(tone, Color::BLACK, 0.28),
            ],
        }
    }

    fn face(&mut self, corners: [[f32; 3]; 4], fill: Color) {
        let corners = corners.map(|[x, y, z]| point(x, y, z));
        self.out = std::mem::take(&mut self.out)
            .fill(corners, fill)
            .stroke_with(corners, true, 1.0, LineCap::Round, self.ink);
    }

    /// A box from its far corner `at` with `size`; `lit` paints it in the item's colour.
    fn solid(&mut self, at: [f32; 3], size: [f32; 3], lit: bool) {
        let ([x, y, z], [w, d, h]) = (at, size);
        let [top, left, right] = if lit { self.block } else { self.grey };
        let (r, b, t) = (x + w, y + d, z + h);
        self.face([[x, b, z], [r, b, z], [r, b, t], [x, b, t]], left);
        self.face([[r, y, z], [r, b, z], [r, b, t], [r, y, t]], right);
        self.face([[x, y, t], [r, y, t], [r, b, t], [x, b, t]], top);
    }

    fn line(&mut self, a: [f32; 3], b: [f32; 3], ink: Color, width: f32) {
        self.out = std::mem::take(&mut self.out).line(
            point(a[0], a[1], a[2]),
            point(b[0], b[1], b[2]),
            width,
            LineCap::Round,
            ink,
        );
    }

    fn ground(&mut self, x: f32, y: f32, w: f32, d: f32) {
        let corners = [(x, y), (x + w, y), (x + w, y + d), (x, y + d)].map(|(x, y)| {
            let [x, y] = point(x, y, 0.0);
            [x + 5.0, y + 5.0]
        });
        self.out = std::mem::take(&mut self.out).fill(corners, self.shadow);
    }
}

fn draw(shape: Shape, tone: u32, light: bool) -> Drawing {
    let mut s = Sketch::new(tone, light);
    let ink = s.ink;
    match shape {
        Shape::Bars => {
            s.ground(-34.0, -14.0, 72.0, 30.0);
            s.solid([-34.0, -12.0, 0.0], [18.0, 26.0, 20.0], false);
            s.solid([-10.0, -12.0, 0.0], [18.0, 26.0, 40.0], true);
            s.solid([14.0, -12.0, 0.0], [18.0, 26.0, 58.0], false);
        }
        Shape::Sheets => {
            s.ground(-30.0, -26.0, 60.0, 52.0);
            for z in [0.0, 11.0, 22.0] {
                s.solid([-30.0, -26.0, z], [60.0, 52.0, 5.0], false);
            }
            for (y, end) in [(-14.0, 20.0), (-4.0, 20.0), (6.0, 6.0)] {
                s.line([-20.0, y, 27.2], [end, y, 27.2], ink, 1.4);
            }
            s.solid([-20.0, 14.0, 27.0], [16.0, 6.0, 3.0], true);
        }
        Shape::Drawer => {
            s.ground(-32.0, -24.0, 64.0, 48.0);
            s.solid([-24.0, -18.0, 24.0], [40.0, 4.0, 28.0], false);
            s.solid([-20.0, -8.0, 24.0], [40.0, 4.0, 24.0], true);
            s.solid([-32.0, -24.0, 0.0], [64.0, 48.0, 28.0], false);
            s.line([-10.0, 24.0, 14.0], [10.0, 24.0, 14.0], ink, 3.0);
            s.solid([-22.0, 2.0, 28.0], [44.0, 4.0, 14.0], false);
        }
        Shape::Steps => {
            s.ground(-36.0, -20.0, 72.0, 40.0);
            for (x, h) in [(-36.0, 12.0), (-12.0, 26.0), (12.0, 40.0)] {
                s.solid([x, -20.0, 0.0], [24.0, 40.0, h], false);
            }
            s.solid([18.0, -8.0, 40.0], [12.0, 14.0, 12.0], true);
        }
        Shape::Board => {
            s.ground(-38.0, -28.0, 76.0, 56.0);
            s.solid([-38.0, -28.0, 0.0], [76.0, 56.0, 8.0], false);
            for (x, y, h, lit) in [
                (-30.0, -20.0, 8.0, false),
                (-30.0, 2.0, 8.0, false),
                (-8.0, -20.0, 14.0, true),
                (-8.0, 2.0, 8.0, false),
                (14.0, -20.0, 8.0, false),
            ] {
                s.solid([x, y, 8.0], [18.0, 14.0, h], lit);
            }
        }
        Shape::Card => {
            s.ground(-36.0, -22.0, 72.0, 44.0);
            s.solid([-36.0, -22.0, 0.0], [72.0, 44.0, 6.0], false);
            s.solid([-30.0, -16.0, 12.0], [60.0, 36.0, 4.0], true);
            s.line([-22.0, 8.0, 16.2], [-2.0, 8.0, 16.2], Color::WHITE, 2.0);
        }
        Shape::Cube => {
            s.ground(-26.0, -26.0, 52.0, 52.0);
            s.solid([-26.0, -26.0, 0.0], [52.0, 52.0, 26.0], false);
            s.solid([-10.0, -10.0, 26.0], [20.0, 20.0, 16.0], true);
            s.line([-26.0, 26.0, 13.0], [26.0, 26.0, 13.0], ink, 1.4);
        }
    }
    s.out.view_box(128.0, 128.0)
}

/// The drawing for `shape` with its block in `tone` (`0xrrggbb`), `size` points square.
pub fn iso(shape: Shape, tone: u32, size: f32) -> El {
    canvas(draw(shape, tone, ui::theme().light)).size(size, size)
}

/// A sunken stage with the drawing in its middle.
pub fn stage(shape: Shape, tone: u32, height: f32, k: &Kit) -> El {
    el().w_full()
        .h(height)
        .radius(10.0)
        .fill(ui::sunk(k))
        .center()
        .child(iso(shape, tone, (height - 4.0).min(116.0)))
}
