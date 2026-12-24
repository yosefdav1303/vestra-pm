//! Shared artwork and appearance choices for the Notch and Settings.
use std::sync::OnceLock;

use resvg::tiny_skia::{IntRect, Pixmap};
use rune::{El, Pixels, el};

use crate::ui;

pub const THEMES: [(&str, &str, &str); 6] = [
    ("graphite", "Graphite", "#42434b"),
    ("steel", "Steel blue", "#32465b"),
    ("sage", "Sage", "#334d46"),
    ("mocha", "Mocha", "#534236"),
    ("plum", "Plum", "#514053"),
    ("black", "Plain black", "#000000"),
];

pub const DEFAULT_THEME: usize = 5;

pub const PETS: [(&str, &str); 30] = [
    ("cat", "Orange cat"),
    ("corgi", "Corgi"),
    ("rabbit", "Rabbit"),
    ("panda", "Panda"),
    ("owl", "Owl"),
    ("penguin", "Penguin"),
    ("capybara", "Capybara"),
    ("whale", "Whale"),
    ("fox", "Fox"),
    ("frog", "Frog"),
    ("duck", "Duck"),
    ("axolotl", "Axolotl"),
    ("otter", "Otter"),
    ("bat", "Bat"),
    ("turtle", "Turtle"),
    ("bee", "Bee"),
    ("octopus", "Octopus"),
    ("hamster", "Hamster"),
    ("chick", "Chick"),
    ("crab", "Crab"),
    ("koala", "Koala"),
    ("seal", "Seal"),
    ("hedgehog", "Hedgehog"),
    ("jellyfish", "Jellyfish"),
    ("racecar", "Race car"),
    ("motorbike", "Motorbike"),
    ("robot", "Robot"),
    ("dragon", "Dragon"),
    ("rocket", "Rocket"),
    ("football", "Football"),
];

pub const HEROES: [(&str, &str); 6] = [
    ("kilat", "Bolt"),
    ("bara", "Ember"),
    ("duri", "Spike"),
    ("salju", "Frost"),
    ("lontar", "Flick"),
    ("ombak", "Wave"),
];

const PET_ROWS: usize = PETS.len() + HEROES.len();
pub const ATTACK_FRAMES: usize = 60;
pub const ATTACK_FRAME_MS: u128 = 50;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Idle {
    Animal,
    Weather,
    Clock,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum WeatherIcons {
    Color,
    Grayscale,
    Classic,
}

pub fn tint(shape: El, theme: usize, glass: bool) -> El {
    let alpha = if glass { 0.85 } else { 1.0 };
    let base = ui::rgb("#0a0a0c").alpha(alpha);
    let top = THEMES[theme].2;
    if theme == DEFAULT_THEME {
        return shape.fill(ui::rgb(top).alpha(alpha));
    }
    shape.linear_gradient(
        2.68,
        [(0.0, ui::rgb(top).alpha(alpha)), (0.69, base), (1.0, base)],
    )
}

/// How the bar's top corner leaves the screen edge: `size` is the corner's width and height,
/// and the returned controls and end sit on its left side, measured from the outer tip.
fn flare(size: f32) -> [[f32; 2]; 3] {
    [[size * 0.6, 0.0], [size, size * 0.4], [size, size]]
}

/// The bar as one closed outline: it flares out of the screen edge at the top, runs down both
/// sides and rounds off at the bottom. `bar` is its size without the flares, `ear` a flare's
/// width and `round` the bottom radius.
fn outline(bar: (f32, f32), ear: f32, round: f32) -> rune::shape::Path {
    let (w, h) = (bar.0 + 2.0 * ear, bar.1);
    let (left, right, bend) = (ear, w - ear, round * 0.42);
    let [first, second, end] = flare(ear);
    rune::shape::Path::new()
        .move_to([0.0, 0.0])
        .cubic_to(first, second, end)
        .line_to([left, h - round])
        .cubic_to([left, h - bend], [left + bend, h], [left + round, h])
        .line_to([right - round, h])
        .cubic_to([right - bend, h], [right, h - bend], [right, h - round])
        .line_to([right, end[1]])
        .cubic_to([w - second[0], second[1]], [w - first[0], 0.0], [w, 0.0])
        .close()
}

/// The hanging bar behind the Notch. Plain black is a single shape, so no seam shows where the
/// corners meet the bar; a tinted theme keeps its gradient on the bar between two corners.
pub fn bar(theme: usize, bar: (f32, f32), ear: f32, round: f32, body: El) -> El {
    if theme == DEFAULT_THEME {
        let path = outline(bar, ear, round);
        let black = ui::rgb(THEMES[theme].2);
        return el()
            .size(bar.0 + 2.0 * ear, bar.1)
            .child(
                rune::canvas(rune::shape::Shape::new().fill_path(&path, black))
                    .size(bar.0 + 2.0 * ear, bar.1)
                    .absolute(0.0, 0.0),
            )
            .child(body.absolute(ear, 0.0));
    }
    rune::row()
        .size(bar.0 + 2.0 * ear, bar.1)
        .child(corner(theme, bar, ear, false))
        .child(tint(body, theme, false).corners([0.0, 0.0, round, round]))
        .child(corner(theme, bar, ear, true))
}

/// One of a tinted bar's top corners, in the colour `tint` gives that corner of the bar.
fn corner(theme: usize, bar: (f32, f32), size: f32, right: bool) -> El {
    let base = ui::rgb("#0a0a0c");
    let top = ui::rgb(THEMES[theme].2);
    // Where the bar's top corner falls along the gradient `tint` paints: 0 at the top left.
    let (across, down) = (2.68_f32.sin() * bar.0, -2.68_f32.cos() * bar.1);
    let at = if right {
        across / (across + down).max(1.0)
    } else {
        0.0
    };
    let mix = (at / 0.69).clamp(0.0, 1.0);
    let blend = |from: f32, to: f32| from + (to - from) * mix;
    let color = rune::Color {
        r: blend(top.r, base.r),
        g: blend(top.g, base.g),
        b: blend(top.b, base.b),
        a: 1.0,
    };
    let at = |[x, y]: [f32; 2]| [if right { size - x } else { x }, y];
    let [first, second, end] = flare(size);
    let path = rune::shape::Path::new()
        .move_to(at([0.0, 0.0]))
        .cubic_to(at(first), at(second), at(end))
        .line_to(at([size, 0.0]))
        .close();
    rune::canvas(rune::shape::Shape::new().fill_path(&path, color)).size(size, size)
}

// Each row is a six-second loop. Decode once and reuse the pixel handles across monitors.
pub const FRAMES: usize = 40;
pub const FRAME_MS: u128 = 150;

fn frames(bytes: &[u8], rows: usize, columns: usize) -> Vec<Pixels> {
    let sheet = Pixmap::decode_png(bytes).expect("embedded Notch artwork");
    let width = sheet.width() / columns as u32;
    let height = sheet.height() / rows as u32;
    (0..rows * columns)
        .map(|i| {
            let x = (i % columns) as u32 * width;
            let y = (i / columns) as u32 * height;
            let rect = IntRect::from_xywh(x as i32, y as i32, width, height).unwrap();
            let image = sheet.clone_rect(rect).unwrap();
            Pixels::from_rgba(width, height, image.take_demultiplied())
        })
        .collect()
}

pub fn pet(index: usize, frame: usize) -> El {
    static ART: OnceLock<Vec<Pixels>> = OnceLock::new();
    let art = ART.get_or_init(|| {
        frames(
            include_bytes!("../../assets/notch-pets.png"),
            PET_ROWS,
            FRAMES,
        )
    });
    el().size(30.0, 22.0).pixels(&art[index * FRAMES + frame])
}

fn digit_offset(hero: &str, frame: usize, column: usize) -> (f32, f32) {
    let seconds = (frame as f32 * ATTACK_FRAME_MS as f32 - 1500.0) / 1000.0;
    let delay = match hero {
        "salju" => 0.10,
        "ombak" => 0.13,
        "bara" => 0.07,
        "lontar" => 0.0,
        _ => 0.05,
    };
    let t = seconds - delay * column as f32;
    if t < 0.0 {
        return (0.0, 0.0);
    }
    let bounce = (-4.5 * t).exp() * (17.0 * t).sin();
    match hero {
        "lontar" if column <= 2 => {
            let pull = (t / 0.3).min(1.0);
            let release = ((t - 0.3) / 0.15).clamp(0.0, 1.0);
            (-5.0 * (pull - release), 0.0)
        }
        "lontar" => (0.0, 0.0),
        "ombak" | "bara" => (0.0, -6.5 * bounce),
        "salju" => (0.0, 5.0 * bounce),
        "duri" => (2.0 * bounce, -4.5 * bounce),
        _ => {
            let lift = if column % 2 == 0 { -6.0 } else { 4.0 };
            (bounce, lift * bounce)
        }
    }
}

pub(super) fn hero_clock(hero: usize, idle: usize, attack: Option<usize>, time: &str) -> El {
    let sprite = if let Some(frame) = attack {
        static ART: OnceLock<Vec<Pixels>> = OnceLock::new();
        let art = ART.get_or_init(|| {
            frames(
                include_bytes!("../../assets/notch-attacks.png"),
                HEROES.len(),
                ATTACK_FRAMES,
            )
        });
        el().size(86.0, 30.0)
            .absolute(0.0, 0.0)
            .pixels(&art[hero * ATTACK_FRAMES + frame])
    } else {
        pet(PETS.len() + hero, idle).absolute(0.0, 4.0)
    };
    let mut line = el().size(86.0, 30.0).child(sprite);
    let centers = [39.0, 48.5, 55.5, 62.5, 72.0];
    for (i, (digit, center)) in time.chars().zip(centers).enumerate() {
        let (dx, dy) = attack
            .map(|frame| digit_offset(HEROES[hero].0, frame, i))
            .unwrap_or_default();
        line = line.child(
            el().size(12.0, 20.0)
                .absolute(center - 6.0 + dx, 5.0 + dy)
                .center()
                .child(
                    rune::text(digit.to_string())
                        .font(super::notch::face(14.0, 650.0))
                        .color(rune::Color::WHITE)
                        .text_shadow(0.0, 0.0, 2.0, rune::Color::BLACK),
                ),
        );
    }
    line
}

fn weather_art(code: i64, day: bool) -> (usize, &'static rune::Icon) {
    match code {
        0 | 1 if day => (0, &ui::SUN),
        0 | 1 => (5, &ui::MOON),
        2 if day => (1, &ui::CLOUD_SUN),
        2 => (7, &ui::CLOUD_MOON),
        45 | 48 => (4, &ui::CLOUD_FOG),
        51..=57 => (9, &ui::CLOUD_DRIZZLE),
        61..=67 | 80..=82 => (2, &ui::CLOUD_RAIN),
        71..=77 | 85 | 86 => (8, &ui::CLOUD_SNOW),
        95..=99 => (3, &ui::CLOUD_LIGHTNING),
        _ => (6, &ui::OVERCAST),
    }
}

pub enum WeatherSlot {
    Compact,
    /// Beside the date on the Today tab.
    Inline,
    Current,
    Hourly,
}

// The original Notch float rises two points in 1.6 seconds and settles over the next 1.6.
pub const FLOAT_FRAME_MS: u128 = 160;

fn float_offset(frame: usize) -> f32 {
    let phase = (frame as u128 * FLOAT_FRAME_MS) % 3200;
    (std::f32::consts::TAU * phase as f32 / 3200.0).cos() - 1.0
}

fn weather_frame(row: usize, frame: usize, style: WeatherIcons) -> &'static Pixels {
    static ART: OnceLock<Vec<Pixels>> = OnceLock::new();
    static GRAY: [OnceLock<Pixels>; 10 * FRAMES] = [const { OnceLock::new() }; 10 * FRAMES];
    let art =
        ART.get_or_init(|| frames(include_bytes!("../../assets/notch-weather.png"), 10, FRAMES));
    let index = row * FRAMES + frame;
    if style == WeatherIcons::Color {
        return &art[index];
    }
    GRAY[index].get_or_init(|| {
        let (width, height, mut data) = art[index].to_rgba().unwrap();
        for pixel in data.chunks_exact_mut(4) {
            let [r, g, b] = [pixel[0], pixel[1], pixel[2]].map(u16::from);
            let gray = ((54 * r + 183 * g + 19 * b) >> 8) as u8;
            pixel[..3].fill(gray);
        }
        Pixels::from_rgba(width, height, data)
    })
}

pub fn weather(code: i64, day: bool, frame: usize, style: WeatherIcons, slot: WeatherSlot) -> El {
    let (row, symbol) = weather_art(code, day);
    let (width, height, size) = match slot {
        WeatherSlot::Compact => (24., 22., 18.),
        WeatherSlot::Inline => (20., 18., 15.),
        WeatherSlot::Current => (58., 53., 40.),
        WeatherSlot::Hourly => (24., 22., 17.),
    };
    let area = el().size(width, height);
    if style == WeatherIcons::Classic {
        let mut glyph = rune::icon(symbol, size).color(ui::rgb(super::notch::INK));
        if !matches!(slot, WeatherSlot::Hourly) {
            glyph = glyph.offset(0., float_offset(frame));
        }
        return area.center().child(glyph);
    }
    area.pixels(weather_frame(row, frame, style))
}

#[cfg(test)]
#[test]
fn weather_art_tracks_the_forecast_and_time_of_day() {
    for (code, day, row, symbol) in [
        (0, true, 0, &ui::SUN),
        (1, false, 5, &ui::MOON),
        (2, true, 1, &ui::CLOUD_SUN),
        (2, false, 7, &ui::CLOUD_MOON),
        (3, true, 6, &ui::OVERCAST),
        (48, false, 4, &ui::CLOUD_FOG),
        (51, true, 9, &ui::CLOUD_DRIZZLE),
        (65, false, 2, &ui::CLOUD_RAIN),
        (73, true, 8, &ui::CLOUD_SNOW),
        (80, false, 2, &ui::CLOUD_RAIN),
        (86, false, 8, &ui::CLOUD_SNOW),
        (95, true, 3, &ui::CLOUD_LIGHTNING),
    ] {
        let (index, glyph) = weather_art(code, day);
        assert_eq!(index, row);
        assert_eq!(glyph.name, symbol.name);
    }
}

#[cfg(test)]
#[test]
fn grayscale_preserves_animation_and_opacity_for_every_forecast() {
    for row in 0..10 {
        let first = weather_frame(row, 0, WeatherIcons::Grayscale).rgba();
        let mut moves = false;
        for frame in 0..FRAMES {
            let color = weather_frame(row, frame, WeatherIcons::Color).rgba();
            let gray = weather_frame(row, frame, WeatherIcons::Grayscale).rgba();
            moves |= first != gray;
            assert_eq!(color.len(), gray.len());
            for (original, pixel) in color.chunks_exact(4).zip(gray.chunks_exact(4)) {
                assert_eq!(pixel[0], pixel[1]);
                assert_eq!(pixel[1], pixel[2]);
                assert_eq!(pixel[3], original[3]);
            }
        }
        assert!(moves, "weather row {row} is static");
    }
}

#[cfg(test)]
#[test]
fn classic_weather_floats_and_returns_to_rest() {
    assert_eq!(float_offset(0), 0.);
    assert_eq!(float_offset(10), -2.);
    assert_eq!(float_offset(20), 0.);
}

#[cfg(test)]
#[test]
fn every_pet_has_a_complete_animated_row() {
    let sheet = Pixmap::decode_png(include_bytes!("../../assets/notch-pets.png")).unwrap();
    assert_eq!(sheet.width() as usize, 30 * FRAMES);
    assert_eq!(sheet.height() as usize, 22 * PET_ROWS);
    let art = frames(
        include_bytes!("../../assets/notch-pets.png"),
        PET_ROWS,
        FRAMES,
    );
    for ((key, _), row) in PETS.iter().chain(&HEROES).zip(art.chunks_exact(FRAMES)) {
        assert!(
            row.iter().any(|frame| frame.rgba() != row[0].rgba()),
            "{key} has no motion"
        );
    }
}

#[cfg(test)]
#[test]
fn each_attack_reaches_the_clock_and_moves_the_digits() {
    let sheet = Pixmap::decode_png(include_bytes!("../../assets/notch-attacks.png")).unwrap();
    assert_eq!(sheet.width() as usize, 100 * ATTACK_FRAMES);
    assert_eq!(sheet.height() as usize, 35 * HEROES.len());
    for (row, &(key, _)) in HEROES.iter().enumerate() {
        let reaches_clock = (0..ATTACK_FRAMES).any(|frame| {
            let rect =
                IntRect::from_xywh((frame * 100 + 44) as i32, (row * 35) as i32, 48, 35).unwrap();
            sheet
                .clone_rect(rect)
                .unwrap()
                .pixels()
                .iter()
                .any(|p| p.alpha() > 128)
        });
        assert!(reaches_clock, "{key} never reaches the clock");
        assert_eq!(digit_offset(key, 0, 0), (0.0, 0.0));
        assert_ne!(digit_offset(key, 32, 0), (0.0, 0.0));
    }
}

#[cfg(test)]
#[test]
fn the_plain_bar_is_one_simple_shape() {
    for (size, ear, round) in [((102.0, 36.0), 9.0, 15.0), ((736.0, 204.0), 16.0, 26.0)] {
        let path = outline(size, ear, round);
        let shape = rune::shape::Shape::new().fill_path(&path, rune::Color::BLACK);
        assert!(!shape.is_empty() && !shape.overlaps());
    }
}
