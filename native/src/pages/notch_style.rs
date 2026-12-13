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

pub const PETS: [(&str, &str); 8] = [
    ("cat", "Orange cat"),
    ("corgi", "Corgi"),
    ("rabbit", "Rabbit"),
    ("panda", "Panda"),
    ("owl", "Owl"),
    ("penguin", "Penguin"),
    ("capybara", "Capybara"),
    ("whale", "Whale"),
];

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Idle {
    Animal,
    Weather,
    Clock,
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

fn weather_row(code: i64, day: bool) -> usize {
    match code {
        0 | 1 if day => 0,
        0 | 1 => 5,
        2 if day => 1,
        2 => 7,
        45 | 48 => 4,
        51..=57 => 9,
        61..=67 | 80..=82 => 2,
        71..=77 | 85 | 86 => 8,
        95..=99 => 3,
        _ => 6,
    }
}

pub fn weather(code: i64, day: bool, frame: usize) -> El {
    static ART: OnceLock<Vec<Pixels>> = OnceLock::new();
    let art = ART.get_or_init(|| frames(include_bytes!("../../assets/notch-weather.png"), 10));
    let row = weather_row(code, day);
    el().size(24.0, 22.0).pixels(&art[row * FRAMES + frame])
}

#[cfg(test)]
#[test]
fn weather_art_tracks_the_forecast_and_time_of_day() {
    for (code, daytime, nighttime) in [
        (0, 0, 5),
        (1, 0, 5),
        (2, 1, 7),
        (3, 6, 6),
        (48, 4, 4),
        (51, 9, 9),
        (65, 2, 2),
        (73, 8, 8),
        (80, 2, 2),
        (86, 8, 8),
        (95, 3, 3),
    ] {
        assert_eq!(weather_row(code, true), daytime);
        assert_eq!(weather_row(code, false), nighttime);
        let _ = weather(code, false, FRAMES - 1);
    }
}
