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
    ("black", "Plain black", "#0a0a0c"),
];

pub const PETS: [(&str, &str); 24] = [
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
];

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
    if top == "#0a0a0c" {
        return shape.fill(base);
    }
    shape.linear_gradient(
        2.68,
        [(0.0, ui::rgb(top).alpha(alpha)), (0.69, base), (1.0, base)],
    )
}

// Each row is a six-second loop. Decode once and reuse the pixel handles across monitors.
pub const FRAMES: usize = 40;
pub const FRAME_MS: u128 = 150;

fn frames(bytes: &[u8], rows: usize) -> Vec<Pixels> {
    let sheet = Pixmap::decode_png(bytes).expect("embedded Notch artwork");
    let width = sheet.width() / FRAMES as u32;
    let height = sheet.height() / rows as u32;
    (0..rows * FRAMES)
        .map(|i| {
            let x = (i % FRAMES) as u32 * width;
            let y = (i / FRAMES) as u32 * height;
            let rect = IntRect::from_xywh(x as i32, y as i32, width, height).unwrap();
            let image = sheet.clone_rect(rect).unwrap();
            Pixels::from_rgba(width, height, image.take_demultiplied())
        })
        .collect()
}

pub fn pet(index: usize, frame: usize) -> El {
    static ART: OnceLock<Vec<Pixels>> = OnceLock::new();
    let art = ART.get_or_init(|| frames(include_bytes!("../../assets/notch-pets.png"), PETS.len()));
    el().size(30.0, 22.0).pixels(&art[index * FRAMES + frame])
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
    let art = ART.get_or_init(|| frames(include_bytes!("../../assets/notch-weather.png"), 10));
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
        WeatherSlot::Current => (38., 35., 24.),
        WeatherSlot::Hourly => (20., 18., 13.),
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
    assert_eq!(sheet.height() as usize, 22 * PETS.len());
    let art = frames(include_bytes!("../../assets/notch-pets.png"), PETS.len());
    for ((key, _), row) in PETS.iter().zip(art.chunks_exact(FRAMES)) {
        assert!(
            row.iter().any(|frame| frame.rgba() != row[0].rgba()),
            "{key} has no motion"
        );
    }
}
