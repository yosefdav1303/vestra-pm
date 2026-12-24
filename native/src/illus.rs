//! Small isometric drawings for cards: grey solids with one block in the item's colour.

use std::cell::RefCell;
use std::collections::HashMap;
use std::fmt::Write;

use rune::{El, Icon, el, icon};
use rune_kit::Kit;

use crate::ui;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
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
type Faces = [String; 3];

struct Sketch {
    out: String,
    grey: Faces,
    shadow: &'static str,
    ink: &'static str,
    block: Faces,
}

fn mix(tone: u32, share: f32, toward: u32) -> String {
    let part = |shift: u32| {
        let value = (tone >> shift & 255) as f32;
        (value + (toward as f32 - value) * share).round() as u32
    };
    format!("#{:02x}{:02x}{:02x}", part(16), part(8), part(0))
}

fn point(x: f32, y: f32, z: f32) -> (f32, f32) {
    (80.0 + (x - y) * 0.866, 92.0 + (x + y) * 0.5 - z)
}

impl Sketch {
    fn new(tone: u32, light: bool) -> Self {
        let own = |faces: [&str; 3]| faces.map(str::to_owned);
        let (grey, shadow, ink) = if light {
            (own(["#fbfaf8", "#dddad3", "#b9b5ac"]), "#e2dfd8", "#55524b")
        } else {
            (own(["#5c5c65", "#3b3b42", "#2b2b31"]), "#101012", "#8a8a94")
        };
        Self {
            out: String::new(),
            grey,
            shadow,
            ink,
            block: [
                mix(tone, 0.35, 255),
                mix(tone, 0.0, 0),
                mix(tone, 0.28, 0),
            ],
        }
    }

    fn face(&mut self, corners: [[f32; 3]; 4], fill: &str) {
        let path = corners
            .map(|[x, y, z]| {
                let (x, y) = point(x, y, z);
                format!("{x:.1} {y:.1}")
            })
            .join("L");
        let ink = self.ink;
        let _ = write!(
            self.out,
            r#"<path d="M{path}Z" fill="{fill}" stroke="{ink}" stroke-width="1" stroke-linejoin="round"/>"#
        );
    }

    /// A box from its near corner `at` with `size`; `lit` paints it in the item's colour.
    fn solid(&mut self, at: [f32; 3], size: [f32; 3], lit: bool) {
        let ([x, y, z], [w, d, h]) = (at, size);
        let [top, left, right] = if lit { &self.block } else { &self.grey }.clone();
        let (r, b, t) = (x + w, y + d, z + h);
        self.face([[x, b, z], [r, b, z], [r, b, t], [x, b, t]], &left);
        self.face([[r, y, z], [r, b, z], [r, b, t], [r, y, t]], &right);
        self.face([[x, y, t], [r, y, t], [r, b, t], [x, b, t]], &top);
    }

    fn line(&mut self, a: [f32; 3], b: [f32; 3], ink: &str, width: f32) {
        let ((x, y), (u, v)) = (point(a[0], a[1], a[2]), point(b[0], b[1], b[2]));
        let _ = write!(
            self.out,
            r#"<path d="M{x:.1} {y:.1}L{u:.1} {v:.1}" stroke="{ink}" stroke-width="{width}" stroke-linecap="round" fill="none"/>"#
        );
    }

    fn ground(&mut self, x: f32, y: f32, w: f32, d: f32) {
        let path = [(x, y), (x + w, y), (x + w, y + d), (x, y + d)]
            .map(|(x, y)| {
                let (x, y) = point(x, y, 0.0);
                format!("{:.1} {:.1}", x + 5.0, y + 5.0)
            })
            .join("L");
        let fill = self.shadow;
        let _ = write!(self.out, r#"<path d="M{path}Z" fill="{fill}"/>"#);
    }
}

fn draw(shape: Shape, tone: u32, light: bool) -> String {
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
            s.line([-22.0, 8.0, 16.2], [-2.0, 8.0, 16.2], "#ffffff", 2.0);
        }
        Shape::Cube => {
            s.ground(-26.0, -26.0, 52.0, 52.0);
            s.solid([-26.0, -26.0, 0.0], [52.0, 52.0, 26.0], false);
            s.solid([-10.0, -10.0, 26.0], [20.0, 20.0, 16.0], true);
            s.line([-26.0, 26.0, 13.0], [26.0, 26.0, 13.0], ink, 1.4);
        }
    }
    // One square view for every drawing, so they sit on the same line.
    format!(
        r#"<svg viewBox="16 6 128 128" xmlns="http://www.w3.org/2000/svg">{}</svg>"#,
        s.out
    )
}

thread_local! {
    /// Icons need `'static` text; the few shapes in the few project colours are kept for good.
    static DRAWN: RefCell<HashMap<(Shape, u32, bool), &'static Icon>> = RefCell::default();
}

/// The drawing for `shape` with its block in `tone` (`0xrrggbb`), `size` points square.
pub fn iso(shape: Shape, tone: u32, size: f32) -> El {
    let light = ui::theme().light;
    let glyph = DRAWN.with_borrow_mut(|drawn| {
        *drawn.entry((shape, tone, light)).or_insert_with(|| {
            let name = format!("vestra-iso-{}-{tone:06x}-{light}", shape as u8);
            Box::leak(Box::new(Icon::svg(
                Box::leak(name.into_boxed_str()),
                Box::leak(draw(shape, tone, light).into_boxed_str()),
            )))
        })
    });
    icon(glyph, size)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_shape_draws_its_block_in_the_given_tone() {
        for shape in [
            Shape::Bars,
            Shape::Sheets,
            Shape::Drawer,
            Shape::Steps,
            Shape::Board,
            Shape::Card,
            Shape::Cube,
        ] {
            for light in [true, false] {
                let svg = draw(shape, 0x22a5bb, light);
                assert!(svg.contains(r##"fill="#22a5bb""##));
                assert!(Icon::svg("test", Box::leak(svg.into_boxed_str())).view_box().is_some());
            }
        }
    }
}
