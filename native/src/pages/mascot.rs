//! The bots' animal faces. The main window keeps engine motion off, so a face moves by
//! swapping still poses and the window redraws only when a pose changes.

use crate::bots::color::{self, MIN_CONTRAST};
use crate::bots::{Animal, Motion};
use crate::{App, Page};
use rune::{Color, El, Icon, Tx, el, icon};
use rune_kit::Kit;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

/// Both ears, the right one mirrored; the left one turned by `$turn` around its base.
macro_rules! ears {
    ($ear:literal, $base:literal, $turn:literal) => {
        concat!(
            r#"<g transform="rotate("#, $turn, " ", $base, r#")">"#, $ear,
            r#"</g><g transform="matrix(-1 0 0 1 160 0)">"#, $ear, "</g>"
        )
    };
}

macro_rules! face {
    ($still:ident, $perked:ident, $name:literal, $ink:literal, $ear:literal, $base:literal, $head:literal) => {
        static $still: Icon = Icon {
            name: concat!("vestra-bot-", $name),
            view: 160.0,
            body: concat!(
                r#"<g fill=""#, $ink, r#"" stroke=""#, $ink,
                r#"" stroke-width="6" stroke-linejoin="round">"#,
                ears!($ear, $base, "0"), $head, "</g>"
            ),
        };
        static $perked: Icon = Icon {
            name: concat!("vestra-bot-", $name, "-ear"),
            view: 160.0,
            body: concat!(
                r#"<g fill=""#, $ink, r#"" stroke=""#, $ink,
                r#"" stroke-width="6" stroke-linejoin="round">"#,
                ears!($ear, $base, "-10"), $head, "</g>"
            ),
        };
    };
}

macro_rules! eyes {
    ($open:ident, $shut:ident, $name:literal, $top:literal, $middle:literal) => {
        static $open: Icon = Icon {
            name: concat!("vestra-bot-eyes-", $name),
            view: 160.0,
            body: concat!(
                r#"<path d="M58 "#, $top, "l8 26M102 ", $top,
                r#"l-8 26" fill="none" stroke="currentColor" stroke-width="13" stroke-linecap="round"/>"#
            ),
        };
        static $shut: Icon = Icon {
            name: concat!("vestra-bot-eyes-shut-", $name),
            view: 160.0,
            body: concat!(
                r#"<path d="M56 "#, $middle, "h12M92 ", $middle,
                r#"h12" fill="none" stroke="currentColor" stroke-width="7" stroke-linecap="round"/>"#
            ),
        };
    };
}

face!(FOX, FOX_EAR, "fox", "currentColor", r#"<path d="M25 80 27 15 72 58Z"/>"#, "46 66", r#"<path d="M32 62Q80 46 128 62L150 97Q124 105 108 124 92 147 80 147 68 147 52 124 36 105 10 97Z"/>"#);
face!(BEAR, BEAR_EAR, "bear", "#c08a74", r#"<circle cx="33" cy="42" r="19"/>"#, "46 56", r#"<ellipse cx="80" cy="90" rx="61" ry="54"/>"#);
face!(CAT, CAT_EAR, "cat", "#7f9ab6", r#"<path d="M23 88 29 29 74 52Z"/>"#, "46 68", r#"<ellipse cx="80" cy="94" rx="62" ry="48"/>"#);
face!(RABBIT, RABBIT_EAR, "rabbit", "#8ea68a", r#"<rect x="42" y="6" width="26" height="88" rx="13" transform="rotate(-7 55 80)"/>"#, "57 78", r#"<ellipse cx="80" cy="107" rx="49" ry="41"/>"#);
face!(DEER, DEER_EAR, "deer", "#a68aa5", r#"<path d="M50 90Q14 94 7 64 34 58 54 74Z"/>"#, "46 80", r#"<path d="M64 64C62 46 44 46 41 13M46 38 22 25M96 64C98 46 116 46 119 13M114 38 138 25" fill="none" stroke-width="11" stroke-linecap="round"/><path d="M44 68Q80 52 116 68 126 96 109 120 102 149 80 149 58 149 51 120 34 96 44 68Z"/>"#);
face!(DOG, DOG_EAR, "dog", "#a19e97", r#"<rect x="13" y="36" width="31" height="78" rx="15.5" transform="rotate(14 28 40)"/>"#, "40 44", r#"<rect x="35" y="24" width="90" height="118" rx="43"/>"#);

eyes!(EYES_FOX, SHUT_FOX, "fox", "75", "88");
eyes!(EYES_BEAR, SHUT_BEAR, "bear", "77", "90");
eyes!(EYES_CAT, SHUT_CAT, "cat", "81", "94");
eyes!(EYES_RABBIT, SHUT_RABBIT, "rabbit", "94", "107");
eyes!(EYES_DOG, SHUT_DOG, "dog", "73", "86");

/// Face, face with an ear turned, open eyes and shut eyes.
fn parts(animal: Animal) -> [&'static Icon; 4] {
    match animal {
        Animal::Fox => [&FOX, &FOX_EAR, &EYES_FOX, &SHUT_FOX],
        Animal::Bear => [&BEAR, &BEAR_EAR, &EYES_BEAR, &SHUT_BEAR],
        Animal::Cat => [&CAT, &CAT_EAR, &EYES_CAT, &SHUT_CAT],
        Animal::Rabbit => [&RABBIT, &RABBIT_EAR, &EYES_RABBIT, &SHUT_RABBIT],
        // The deer's eyes sit where the cat's do.
        Animal::Deer => [&DEER, &DEER_EAR, &EYES_CAT, &SHUT_CAT],
        Animal::Dog => [&DOG, &DOG_EAR, &EYES_DOG, &SHUT_DOG],
    }
}

/// A face in the bot's own colour, `None` for the animal's colour as before. `surface` is
/// what the face stands on, so a colour too close to it gets an edge that sets it apart.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tint {
    pub color: Option<[u8; 3]>,
    pub surface: Color,
}

/// The colour an animal's face is drawn in when the bot has none of its own.
fn ink_of(animal: Animal) -> &'static str {
    match animal {
        Animal::Fox => "currentColor",
        Animal::Bear => "#c08a74",
        Animal::Cat => "#7f9ab6",
        Animal::Rabbit => "#8ea68a",
        Animal::Deer => "#a68aa5",
        Animal::Dog => "#a19e97",
    }
}

/// `shape` painted in `hex` instead of its own ink. Kept once per shape and colour, since an
/// icon's body must live as long as the program.
fn painted(shape: &'static Icon, animal: Animal, hex: &str) -> &'static Icon {
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};
    static KEPT: OnceLock<Mutex<HashMap<(&'static str, String), &'static Icon>>> = OnceLock::new();
    let mut kept = KEPT.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner());
    kept.entry((shape.name, hex.to_owned()))
        .or_insert_with(|| {
            let body: &'static str = Box::leak(shape.body.replace(ink_of(animal), hex).into_boxed_str());
            let name: &'static str = Box::leak(format!("{}-{hex}", shape.name).into_boxed_str());
            Box::leak(Box::new(Icon { name, view: shape.view, body }))
        })
}

fn channels(color: Color) -> [u8; 3] {
    [color.r, color.g, color.b].map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8)
}

/// A face at rest, or in the pose its motion allows, in the bot's own colour when it has one.
pub fn face_in(
    animal: Animal,
    moving: Option<(Motion, bool, Pose)>,
    size: f32,
    tint: Option<Tint>,
    k: &Kit,
) -> El {
    let Some(Tint { color: Some(chosen), surface }) = tint else {
        return face(animal, moving, size, k);
    };
    let pose = moving.map_or_else(Pose::default, |(motion, working, pose)| {
        pose.seen(motion, working)
    });
    let [still, perked, open, shut] = parts(animal);
    let fill = color::paint(chosen);
    let hex = color::to_hex(chosen);
    let dark_eyes = rune::color::hex("#18181a").unwrap_or(Color::BLACK);
    let light_eyes = rune::color::hex("#f2f2f2").unwrap_or(Color::WHITE);
    let eyes = if color::contrast(dark_eyes, fill) >= MIN_CONTRAST {
        dark_eyes
    } else {
        light_eyes
    };
    let shape = if pose.ear { perked } else { still };
    let layer = |shape: &'static Icon, ink| {
        el().pin(Some(0.0), Some(0.0), None, None)
            .child(icon(shape, size).color(ink))
    };
    let mut face = el()
        .size(size, size)
        .rotate(f32::from(pose.lean) * 2f32.to_radians());
    if color::contrast(fill, surface) < MIN_CONTRAST {
        // Too close to what it stands on: a slightly larger copy behind draws a thin edge.
        let edge = if color::contrast(light_eyes, surface) >= MIN_CONTRAST {
            light_eyes
        } else {
            dark_eyes
        };
        let edge_hex = color::to_hex(channels(edge));
        let grow = 1.0 + 3.0 / size.max(1.0);
        face = face.child(
            el().pin(Some(0.0), Some(0.0), None, None)
                .child(icon(painted(shape, animal, &edge_hex), size).color(edge))
                .scale(grow),
        );
    }
    face.child(layer(painted(shape, animal, &hex), fill))
        .child(layer(if pose.shut { shut } else { open }, eyes))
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

/// A face at rest, or in the pose its motion allows.
pub fn face(animal: Animal, moving: Option<(Motion, bool, Pose)>, size: f32, k: &Kit) -> El {
    let pose = moving.map_or_else(Pose::default, |(motion, working, pose)| {
        pose.seen(motion, working)
    });
    let [still, perked, open, shut] = parts(animal);
    // The fox takes the text color, so its eyes take the page's.
    let eyes = if animal == Animal::Fox {
        k.c.page
    } else {
        crate::ui::rgb("#18181a")
    };
    let layer = |shape: &'static Icon, ink| {
        el().pin(Some(0.0), Some(0.0), None, None)
            .child(icon(shape, size).color(ink))
    };
    el().size(size, size)
        .rotate(f32::from(pose.lean) * 2f32.to_radians())
        .child(layer(if pose.ear { perked } else { still }, k.c.text_base))
        .child(layer(if pose.shut { shut } else { open }, eyes))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cycle_ends_at_rest_and_always_schedules_the_next_pose() {
        assert_eq!(at(0).0, Pose::default());
        assert_eq!(at(CYCLE - 1).0, Pose::default());
        assert!(at(1650).0.shut);
        for elapsed in 0..CYCLE * 2 {
            let (pose, wait) = at(elapsed);
            assert!(wait > 0);
            assert_eq!(at(elapsed + wait - 1).0, pose);
        }
    }

    #[test]
    fn a_face_shows_only_the_gestures_of_its_motion() {
        let changes = |motion, working| {
            let mut last = Pose::default();
            POSES
                .iter()
                .filter(|(_, pose)| {
                    let seen = pose.seen(motion, working);
                    std::mem::replace(&mut last, seen) != seen
                })
                .count()
        };
        assert_eq!(changes(Motion::Still, false), 0);
        assert_eq!(changes(Motion::Still, true), 9);
        assert_eq!(changes(Motion::Tilt, false), 4);
    }
}
