//! The bots' animal faces (#316). Each face follows the Vestra logo style: two-tone split
//! head (light left, shaded right), dark inner ears, and dark almond eyes with an orange slit
//! (or light slit on dark bot colours). All shades derive from one bot colour (#315).

use crate::bots::color::{self, MIN_CONTRAST};
use crate::bots::{Animal, Motion};
use crate::{App, Page};
use rune::{Color, El, Icon, Tx, el, icon};
use rune_kit::Kit;
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

const INK: &str = "#0c0b0c";
const ORANGE: &str = "#ffac68";
const LIGHT_SLIT: &str = "#f4f4f5";

/// A face in the bot's own colour, `None` for the animal's default colour. `surface` is
/// what the face stands on, so a colour too close to it gets an edge that sets it apart.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tint {
    pub color: Option<[u8; 3]>,
    pub surface: Color,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Tones {
    pub base: [u8; 3],
    pub light: [u8; 3],
    pub shade: [u8; 3],
    pub inner: [u8; 3],
}

fn mix(a: [u8; 3], b: [u8; 3], t: f32) -> [u8; 3] {
    [0, 1, 2].map(|i| {
        (f32::from(a[i]) + (f32::from(b[i]) - f32::from(a[i])) * t)
            .round()
            .clamp(0.0, 255.0) as u8
    })
}

fn lum(c: [u8; 3]) -> f32 {
    let f = |v: u8| {
        let v = f32::from(v) / 255.0;
        if v <= 0.03928 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * f(c[0]) + 0.7152 * f(c[1]) + 0.0722 * f(c[2])
}

/// Default colour for each animal from the #316 mockup.
pub(crate) fn default_color(animal: Animal) -> [u8; 3] {
    match animal {
        Animal::Fox => [0xe3, 0xe5, 0xee],
        Animal::Bear => [0xd7, 0x9a, 0x7e],
        Animal::Cat => [0x86, 0xa9, 0xd6],
        Animal::Rabbit => [0x9c, 0xc7, 0x9a],
        Animal::Deer => [0xc4, 0x9b, 0xc4],
        Animal::Dog => [0xd8, 0xb2, 0x7a],
    }
}

/// Derive all mascot shades from one bot colour (or the animal's default).
pub(crate) fn tones(animal: Animal, custom: Option<[u8; 3]>) -> Tones {
    if custom.is_none() && animal == Animal::Fox {
        return Tones {
            base: [0xe3, 0xe5, 0xee],
            light: [0xff, 0xff, 0xff],
            shade: [0xa9, 0xab, 0xb8],
            inner: [0x7d, 0x80, 0x8c],
        };
    }
    let base = custom.unwrap_or_else(|| default_color(animal));
    Tones {
        base,
        light: mix(base, [255, 255, 255], 0.28),
        shade: mix(base, [0, 0, 0], 0.22),
        inner: mix(base, [0, 0, 0], 0.45),
    }
}

fn mirror(body: &str) -> String {
    format!(r#"<g transform="matrix(-1 0 0 1 160 0)">{body}</g>"#)
}

fn perk(body: &str, pivot: &str, perked: bool) -> String {
    if perked {
        format!(r#"<g transform="rotate(-10 {pivot})">{body}</g>"#)
    } else {
        body.to_owned()
    }
}

fn eyes_svg(lx: f32, rx: f32, cy: f32, face_base: [u8; 3], w: f32, shut: bool) -> String {
    let dark = lum(face_base) < 0.10;
    if shut {
        let ink = if dark { LIGHT_SLIT } else { INK };
        return format!(
            r#"<path d="M{:.1} {:.1}h14M{:.1} {:.1}h14" fill="none" stroke="{ink}" stroke-width="7" stroke-linecap="round"/>"#,
            lx - 7.0,
            cy + 2.0,
            rx - 7.0,
            cy + 2.0,
        );
    }
    let slit = if dark { LIGHT_SLIT } else { ORANGE };
    let mut out = String::new();
    for (cx, s) in [(lx, 1.0_f32), (rx, -1.0_f32)] {
        let d = format!(
            "M{:.1} {:.1} Q{:.1} {:.1} {:.1} {:.1} Q{:.1} {:.1} {:.1} {:.1}Z",
            cx - w * s,
            cy - 4.0,
            cx - 2.0 * s,
            cy - 8.0,
            cx + (w - 2.0) * s,
            cy + 8.0,
            cx - s,
            cy + 12.0,
            cx - w * s,
            cy - 4.0,
        );
        out.push_str(&format!(r#"<path d="{d}" fill="{INK}"/>"#));
        out.push_str(&format!(
            r#"<rect x="{:.2}" y="{:.1}" width="5.5" height="14" rx="2.75" fill="{slit}"/>"#,
            cx + 0.5 * s - 2.75,
            cy - 3.0,
        ));
    }
    out
}

fn nose_svg(cx: f32, cy: f32, w: f32, h: f32) -> String {
    format!(
        r#"<path d="M{} {} {} {} {} {}Z" fill="{ORANGE}" stroke="{ORANGE}" stroke-width="3" stroke-linejoin="round"/>"#,
        cx - w,
        cy,
        cx + w,
        cy,
        cx,
        cy + h,
    )
}

fn split_head(left: &str, right: &str, light: &str, shade: &str, sw: u8) -> String {
    format!(
        r#"<path d="{left}" fill="{light}" stroke="{light}" stroke-width="{sw}" stroke-linejoin="round"/><path d="{right}" fill="{shade}" stroke="{shade}" stroke-width="{sw}" stroke-linejoin="round"/>"#
    )
}

fn build_body(animal: Animal, t: Tones, perked: bool, shut: bool) -> String {
    let base = color::to_hex(t.base);
    let light = color::to_hex(t.light);
    let shade = color::to_hex(t.shade);
    let inner = color::to_hex(t.inner);
    let muz = color::to_hex(mix(t.light, [255, 255, 255], 0.35));

    match animal {
        Animal::Fox => {
            let left_ear = format!(
                r#"<path d="M22 82 24 12 74 56Z" fill="{light}" stroke="{light}" stroke-width="5" stroke-linejoin="round"/><path d="M31 68 33 27 62 53Z" fill="{inner}"/>"#
            );
            let right_ear = mirror(&format!(
                r#"<path d="M22 82 24 12 74 56Z" fill="{base}" stroke="{shade}" stroke-width="5" stroke-linejoin="round"/><path d="M31 68 33 27 62 53Z" fill="{inner}"/>"#
            ));
            let mut b = perk(&left_ear, "46 66", perked) + &right_ear;
            b.push_str(&split_head(
                "M80 44Q52 44 30 58L10 94Q34 102 52 122 66 142 80 144Z",
                "M80 44Q108 44 130 58L150 94Q126 102 108 122 94 142 80 144Z",
                &light,
                &shade,
                4,
            ));
            b.push_str(&eyes_svg(50.0, 110.0, 84.0, t.base, 15.0, shut));
            b.push_str(&nose_svg(80.0, 124.0, 8.0, 6.5));
            b
        }
        Animal::Bear => {
            let left_ear = format!(
                r#"<circle cx="35" cy="36" r="21" fill="{light}" stroke="{light}" stroke-width="5"/><circle cx="35" cy="37" r="10" fill="{inner}"/>"#
            );
            let right_ear = format!(
                r#"<circle cx="125" cy="36" r="21" fill="{base}" stroke="{shade}" stroke-width="5"/><circle cx="125" cy="37" r="10" fill="{inner}"/>"#
            );
            let mut b = perk(&left_ear, "46 56", perked) + &right_ear;
            b.push_str(&split_head(
                "M80 40C46 40 20 62 20 92 20 124 46 146 80 146Z",
                "M80 40C114 40 140 62 140 92 140 124 114 146 80 146Z",
                &light,
                &shade,
                4,
            ));
            b.push_str(&format!(r#"<ellipse cx="80" cy="122" rx="27" ry="18" fill="{muz}"/>"#));
            b.push_str(&eyes_svg(52.0, 108.0, 84.0, t.base, 15.0, shut));
            b.push_str(&format!(r#"<ellipse cx="80" cy="116" rx="8" ry="5.5" fill="{INK}"/>"#));
            b
        }
        Animal::Cat => {
            let left_ear = format!(
                r#"<path d="M24 86 26 20 76 50Z" fill="{light}" stroke="{light}" stroke-width="5" stroke-linejoin="round"/><path d="M33 72 35 34 64 50Z" fill="{inner}"/>"#
            );
            let right_ear = format!(
                r#"<path d="M136 86 134 20 84 50Z" fill="{base}" stroke="{shade}" stroke-width="5" stroke-linejoin="round"/><path d="M127 72 125 34 96 50Z" fill="{inner}"/>"#
            );
            let mut b = perk(&left_ear, "46 68", perked) + &right_ear;
            b.push_str(&split_head(
                "M80 42C44 42 18 64 18 92 18 122 44 144 80 144Z",
                "M80 42C116 42 142 64 142 92 142 122 116 144 80 144Z",
                &light,
                &shade,
                4,
            ));
            b.push_str(&eyes_svg(51.0, 109.0, 84.0, t.base, 15.0, shut));
            b.push_str(&nose_svg(80.0, 112.0, 7.0, 6.0));
            b
        }
        Animal::Rabbit => {
            let left_ear = format!(
                r#"<rect x="40" y="4" width="27" height="92" rx="13.5" transform="rotate(-8 53 80)" fill="{light}" stroke="{light}" stroke-width="5"/><rect x="48" y="14" width="11" height="64" rx="5.5" transform="rotate(-8 53 80)" fill="{inner}"/>"#
            );
            let right_ear = format!(
                r#"<rect x="93" y="4" width="27" height="92" rx="13.5" transform="rotate(8 107 80)" fill="{base}" stroke="{shade}" stroke-width="5"/><rect x="101" y="14" width="11" height="64" rx="5.5" transform="rotate(8 107 80)" fill="{inner}"/>"#
            );
            let mut b = perk(&left_ear, "57 78", perked) + &right_ear;
            b.push_str(&split_head(
                "M80 62C48 62 28 82 28 104 28 128 50 146 80 146Z",
                "M80 62C112 62 132 82 132 104 132 128 110 146 80 146Z",
                &light,
                &shade,
                4,
            ));
            b.push_str(&eyes_svg(56.0, 104.0, 96.0, t.base, 13.0, shut));
            b.push_str(&nose_svg(80.0, 122.0, 6.5, 5.5));
            b
        }
        Animal::Deer => {
            let ant = format!(
                r#"<path d="M62 62C60 44 44 44 42 12M46 38 22 24" fill="none" stroke="{inner}" stroke-width="9" stroke-linecap="round" stroke-linejoin="round"/>"#
            );
            let left_ear = format!(
                r#"<path d="M52 88Q14 92 6 62 34 56 56 72Z" fill="{light}" stroke="{light}" stroke-width="5" stroke-linejoin="round"/><path d="M46 82Q24 84 18 68 34 64 48 74Z" fill="{inner}"/>"#
            );
            let right_ear = format!(
                r#"<path d="M108 88Q146 92 154 62 126 56 104 72Z" fill="{base}" stroke="{shade}" stroke-width="5" stroke-linejoin="round"/><path d="M114 82Q136 84 142 68 126 64 112 74Z" fill="{inner}"/>"#
            );
            let mut b = format!("{ant}{}{}{right_ear}", mirror(&ant), perk(&left_ear, "46 80", perked));
            b.push_str(&split_head(
                "M80 56Q52 54 42 70 36 96 52 118 62 146 80 148Z",
                "M80 56Q108 54 118 70 124 96 108 118 98 146 80 148Z",
                &light,
                &shade,
                4,
            ));
            b.push_str(&eyes_svg(56.0, 104.0, 88.0, t.base, 13.0, shut));
            b.push_str(&format!(r#"<ellipse cx="80" cy="134" rx="8" ry="5.5" fill="{INK}"/>"#));
            b
        }
        Animal::Dog => {
            let right_inner = color::to_hex(mix(t.inner, [0, 0, 0], 0.25));
            let left_ear = format!(
                r#"<rect x="10" y="34" width="34" height="84" rx="17" transform="rotate(12 27 40)" fill="{inner}" stroke="{inner}" stroke-width="4"/>"#
            );
            let right_ear = format!(
                r#"<rect x="116" y="34" width="34" height="84" rx="17" transform="rotate(-12 133 40)" fill="{right_inner}" stroke="{right_inner}" stroke-width="4"/>"#
            );
            let mut b = perk(&left_ear, "40 44", perked) + &right_ear;
            b.push_str(&split_head(
                "M80 22C52 22 34 40 34 66V104C34 130 54 146 80 146Z",
                "M80 22C108 22 126 40 126 66V104C126 130 106 146 80 146Z",
                &light,
                &shade,
                5,
            ));
            b.push_str(&format!(r#"<ellipse cx="80" cy="122" rx="26" ry="18" fill="{muz}"/>"#));
            b.push_str(&eyes_svg(54.0, 106.0, 76.0, t.base, 15.0, shut));
            b.push_str(&format!(r#"<ellipse cx="80" cy="114" rx="9" ry="6" fill="{INK}"/>"#));
            b
        }
    }
}

/// Solid silhouette in `edge_hex` drawn behind the mascot when contrast against the surface is low.
fn build_edge_body(animal: Animal, edge_hex: &str, perked: bool) -> String {
    let t = Tones {
        base: color::parse(edge_hex).unwrap_or([255, 255, 255]),
        light: color::parse(edge_hex).unwrap_or([255, 255, 255]),
        shade: color::parse(edge_hex).unwrap_or([255, 255, 255]),
        inner: color::parse(edge_hex).unwrap_or([255, 255, 255]),
    };
    let c = edge_hex;
    let body = match animal {
        Animal::Fox => {
            let l = format!(r#"<path d="M22 82 24 12 74 56Z" fill="{c}" stroke="{c}" stroke-width="5" stroke-linejoin="round"/>"#);
            format!("{}{}{}", perk(&l, "46 66", perked), mirror(&l), split_head(
                "M80 44Q52 44 30 58L10 94Q34 102 52 122 66 142 80 144Z",
                "M80 44Q108 44 130 58L150 94Q126 102 108 122 94 142 80 144Z",
                c, c, 4,
            ))
        }
        Animal::Bear => {
            let l = format!(r#"<circle cx="35" cy="36" r="21" fill="{c}" stroke="{c}" stroke-width="5"/>"#);
            let r = format!(r#"<circle cx="125" cy="36" r="21" fill="{c}" stroke="{c}" stroke-width="5"/>"#);
            format!("{}{r}{}", perk(&l, "46 56", perked), split_head(
                "M80 40C46 40 20 62 20 92 20 124 46 146 80 146Z",
                "M80 40C114 40 140 62 140 92 140 124 114 146 80 146Z",
                c, c, 4,
            ))
        }
        Animal::Cat => {
            let l = format!(r#"<path d="M24 86 26 20 76 50Z" fill="{c}" stroke="{c}" stroke-width="5" stroke-linejoin="round"/>"#);
            let r = format!(r#"<path d="M136 86 134 20 84 50Z" fill="{c}" stroke="{c}" stroke-width="5" stroke-linejoin="round"/>"#);
            format!("{}{r}{}", perk(&l, "46 68", perked), split_head(
                "M80 42C44 42 18 64 18 92 18 122 44 144 80 144Z",
                "M80 42C116 42 142 64 142 92 142 122 116 144 80 144Z",
                c, c, 4,
            ))
        }
        Animal::Rabbit => {
            let l = format!(r#"<rect x="40" y="4" width="27" height="92" rx="13.5" transform="rotate(-8 53 80)" fill="{c}" stroke="{c}" stroke-width="5"/>"#);
            let r = format!(r#"<rect x="93" y="4" width="27" height="92" rx="13.5" transform="rotate(8 107 80)" fill="{c}" stroke="{c}" stroke-width="5"/>"#);
            format!("{}{r}{}", perk(&l, "57 78", perked), split_head(
                "M80 62C48 62 28 82 28 104 28 128 50 146 80 146Z",
                "M80 62C112 62 132 82 132 104 132 128 110 146 80 146Z",
                c, c, 4,
            ))
        }
        Animal::Deer => {
            let ant = format!(r#"<path d="M62 62C60 44 44 44 42 12M46 38 22 24" fill="none" stroke="{c}" stroke-width="9" stroke-linecap="round" stroke-linejoin="round"/>"#);
            let l = format!(r#"<path d="M52 88Q14 92 6 62 34 56 56 72Z" fill="{c}" stroke="{c}" stroke-width="5" stroke-linejoin="round"/>"#);
            let r = format!(r#"<path d="M108 88Q146 92 154 62 126 56 104 72Z" fill="{c}" stroke="{c}" stroke-width="5" stroke-linejoin="round"/>"#);
            format!("{ant}{}{}{r}{}", mirror(&ant), perk(&l, "46 80", perked), split_head(
                "M80 56Q52 54 42 70 36 96 52 118 62 146 80 148Z",
                "M80 56Q108 54 118 70 124 96 108 118 98 146 80 148Z",
                c, c, 4,
            ))
        }
        Animal::Dog => {
            let _ = t;
            let l = format!(r#"<rect x="10" y="34" width="34" height="84" rx="17" transform="rotate(12 27 40)" fill="{c}" stroke="{c}" stroke-width="4"/>"#);
            let r = format!(r#"<rect x="116" y="34" width="34" height="84" rx="17" transform="rotate(-12 133 40)" fill="{c}" stroke="{c}" stroke-width="4"/>"#);
            format!("{}{r}{}", perk(&l, "40 44", perked), split_head(
                "M80 22C52 22 34 40 34 66V104C34 130 54 146 80 146Z",
                "M80 22C108 22 126 40 126 66V104C126 130 106 146 80 146Z",
                c, c, 5,
            ))
        }
    };
    body
}

fn mascot_icon(animal: Animal, custom: Option<[u8; 3]>, perked: bool, shut: bool) -> &'static Icon {
    type Key = (u8, Option<[u8; 3]>, bool, bool);
    static KEPT: OnceLock<Mutex<HashMap<Key, &'static Icon>>> = OnceLock::new();
    let tag = animal as u8;
    let mut kept = KEPT.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner());
    *kept.entry((tag, custom, perked, shut)).or_insert_with(|| {
        let t = tones(animal, custom);
        let body: &'static str = Box::leak(build_body(animal, t, perked, shut).into_boxed_str());
        let suffix = custom.map(color::to_hex).unwrap_or_else(|| "def".into());
        let name: &'static str = Box::leak(
            format!("vestra-mascot-{tag}-{suffix}-{}-{}", u8::from(perked), u8::from(shut))
                .into_boxed_str(),
        );
        Box::leak(Box::new(Icon { name, view: 160.0, body }))
    })
}

fn edge_icon(animal: Animal, edge_hex: &str, perked: bool) -> &'static Icon {
    type Key = (u8, String, bool);
    static KEPT: OnceLock<Mutex<HashMap<Key, &'static Icon>>> = OnceLock::new();
    let tag = animal as u8;
    let mut kept = KEPT.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner());
    *kept.entry((tag, edge_hex.to_owned(), perked)).or_insert_with(|| {
        let body: &'static str = Box::leak(build_edge_body(animal, edge_hex, perked).into_boxed_str());
        let name: &'static str = Box::leak(
            format!("vestra-mascot-edge-{tag}-{edge_hex}-{}", u8::from(perked)).into_boxed_str(),
        );
        Box::leak(Box::new(Icon { name, view: 160.0, body }))
    })
}

fn channels(color: Color) -> [u8; 3] {
    [color.r, color.g, color.b].map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8)
}

/// A face at rest, or in the pose its motion allows, in the animal's default colour.
pub fn face(animal: Animal, moving: Option<(Motion, bool, Pose)>, size: f32, k: &Kit) -> El {
    face_in(animal, moving, size, None, k)
}

/// A face at rest, or in the pose its motion allows, in the bot's own colour when it has one.
pub fn face_in(
    animal: Animal,
    moving: Option<(Motion, bool, Pose)>,
    size: f32,
    tint: Option<Tint>,
    k: &Kit,
) -> El {
    let pose = moving.map_or_else(Pose::default, |(motion, working, pose)| {
        pose.seen(motion, working)
    });
    let custom = tint.and_then(|t| t.color);
    let surface = tint.map(|t| t.surface).unwrap_or(k.c.page);
    let t = tones(animal, custom);
    let fill = color::paint(t.base);
    let dark_edge = rune::color::hex("#18181a").unwrap_or(Color::BLACK);
    let light_edge = rune::color::hex("#f2f2f2").unwrap_or(Color::WHITE);

    let mut face = el()
        .size(size, size)
        .rotate(f32::from(pose.lean) * 2f32.to_radians());

    let mut inset_edge = false;
    if color::contrast(fill, surface) < MIN_CONTRAST {
        let edge = if color::contrast(light_edge, surface) >= MIN_CONTRAST {
            light_edge
        } else {
            dark_edge
        };
        let edge_hex = color::to_hex(channels(edge));
        inset_edge = true;
        let grow = 1.0 + 3.0 / size.max(1.0);
        face = face.child(
            el().pin(Some(0.0), Some(0.0), None, None)
                .child(icon(edge_icon(animal, &edge_hex, pose.ear), size).color(edge))
                .scale(grow),
        );
    }

    let mut front = el()
        .pin(Some(0.0), Some(0.0), None, None)
        .child(icon(mascot_icon(animal, custom, pose.ear, pose.shut), size).color(fill));
    if inset_edge {
        // The copy behind is clipped by the face's box, so a slightly smaller face over a
        // full-size copy in the edge colour draws the outline inside the box.
        front = front.scale(1.0 - 3.0 / size.max(1.0));
    }
    face.child(front)
}

/// The colour of an animal's face; the fox is drawn in the colour of the text.
fn ink(animal: Animal, k: &Kit) -> Color {
    let hex = match animal {
        Animal::Fox => return k.c.text_base,
        Animal::Bear => "#c08a74",
        Animal::Cat => "#7f9ab6",
        Animal::Rabbit => "#8ea68a",
        Animal::Deer => "#a68aa5",
        Animal::Dog => "#a19e97",
    };
    rune::color::hex(hex).unwrap_or(k.c.text_base)
}

/// The user's bubble in a chat with this bot, and its words: dark or white, whichever reads better.
/// The bubble takes the bot's own colour when it has one, otherwise the animal's colour.
pub fn bubble(animal: Animal, chosen: Option<[u8; 3]>, k: &Kit) -> (Color, Color) {
    let fill = chosen.map_or_else(|| ink(animal, k), color::paint);
    let dark = rune::color::hex("#18181a").unwrap_or(Color::BLACK);
    let reads = |words| crate::ui::contrast(words, fill);
    (fill, if reads(dark) >= reads(Color::WHITE) { dark } else { Color::WHITE })
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pose {
    shut: bool,
    ear: bool,
    lean: u8,
}

/// One gesture every five seconds, then rest: when each pose starts, in milliseconds.
const CYCLE: u64 = 5000;
const POSES: [(u64, Pose); 10] = {
    const fn pose(shut: bool, ear: bool, lean: u8) -> Pose {
        Pose { shut, ear, lean }
    }
    [
        (0, pose(false, false, 0)),
        (1600, pose(true, false, 0)),
        (1760, pose(false, false, 0)),
        (2500, pose(false, false, 1)),
        (2580, pose(false, false, 2)),
        (2900, pose(false, true, 2)),
        (3080, pose(false, false, 2)),
        (3240, pose(false, true, 2)),
        (3420, pose(false, false, 1)),
        (3500, pose(false, false, 0)),
    ]
};

/// The pose at `elapsed`, and how long until the next one.
pub(super) fn at(elapsed: u64) -> (Pose, u64) {
    let now = elapsed % CYCLE;
    let index = POSES.iter().rposition(|(from, _)| *from <= now).unwrap_or(0);
    let next = POSES.get(index + 1).map_or(CYCLE, |(from, _)| *from);
    (POSES[index].1, next - now)
}

/// Milliseconds since shortly before Vestra first asked, the same in every window.
pub(super) fn clock() -> u64 {
    static START: OnceLock<Instant> = OnceLock::new();
    2 * CYCLE + START.get_or_init(Instant::now).elapsed().as_millis() as u64
}

impl Pose {
    /// The part of this pose a face with `motion` shows. A working bot uses every gesture.
    fn seen(self, motion: Motion, working: bool) -> Pose {
        let may = |wanted: Motion| working || motion == wanted;
        Pose {
            shut: self.shut && (working || !matches!(motion, Motion::Tilt | Motion::Still)),
            ear: self.ear && may(Motion::Ears),
            lean: if may(Motion::Tilt) { self.lean } else { 0 },
        }
    }
}

/// Which gestures the faces on screen can show; `None` when every face is at rest.
pub(super) fn moving(s: &App) -> Option<(Motion, bool)> {
    if s.island.reduced_motion.get() || s.page != Page::Assistant {
        return None;
    }
    // The profile previews every motion, so it needs every pose.
    let all = s.chat.busy() || super::bot_view::profile_open(s);
    let bots = &s.bot_ui.fleet.bots;
    let motion = bots.iter().find(|b| b.id == s.bot_ui.active).map(|b| b.motion)?;
    // Outside those, only the welcome screen of an empty chat has a moving face.
    let welcome = s.chat.thread.is_empty() && s.chat.error.is_none();
    (all || welcome && motion != Motion::Still).then_some((motion, all))
}

/// How long each of the three dots beside a working face stays lit, in milliseconds.
const BEAT: u64 = 300;

/// The dot that is lit at `elapsed`, and how long until the next one.
pub(super) fn lit(elapsed: u64) -> (usize, u64) {
    ((elapsed / BEAT % 3) as usize, BEAT - elapsed % BEAT)
}

/// The dot that is lit now. None while nothing works, and under reduced motion.
fn beat(s: &App) -> Option<usize> {
    let works = s.page == Page::Assistant
        && (s.chat.busy() || super::bot_routine::busy())
        && !s.island.reduced_motion.get();
    works.then(|| lit(clock()).0)
}

/// Whether the pose on screen changed or the next dot is lit.
pub fn tick(s: &mut App, tx: &mut Tx) -> bool {
    let pose = moving(s).map_or_else(Pose::default, |(motion, working)| {
        let (pose, wait) = at(clock());
        tx.wake_after(Duration::from_millis(wait));
        pose.seen(motion, working)
    });
    let dot = beat(s);
    if dot.is_some() {
        tx.wake_after(Duration::from_millis(lit(clock()).1));
    }
    let stepped = std::mem::replace(&mut s.bot_ui.beat, dot) != dot;
    let posed = std::mem::replace(&mut s.bot_ui.pose, pose) != pose;
    stepped || posed
}
