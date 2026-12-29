//! A bot's own colour (#315). `None` means the animal's colour, as before. The colour is one
//! `#rrggbb` per bot, so later looks (#316) can derive their shades from it.

use rune::Color;

/// Preset swatches: the animals' colours, the accent, the done green and the fox silver.
pub const PRESETS: [(&str, &str); 8] = [
    ("c08a74", "Bear"),
    ("7f9ab6", "Cat"),
    ("8ea68a", "Rabbit"),
    ("a68aa5", "Deer"),
    ("a19e97", "Dog"),
    ("ff9f5a", "Orange"),
    ("3fc777", "Green"),
    ("dddfea", "Silver"),
];

/// `#RRGGBB` or `RRGGBB`, spaces around it ignored. Anything else is no colour.
pub fn parse(input: &str) -> Option<[u8; 3]> {
    let hex = input.trim();
    let hex = hex.strip_prefix('#').unwrap_or(hex);
    if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let byte = |at: usize| u8::from_str_radix(&hex[at..at + 2], 16).ok();
    Some([byte(0)?, byte(2)?, byte(4)?])
}

pub fn to_hex(color: [u8; 3]) -> String {
    format!("#{:02x}{:02x}{:02x}", color[0], color[1], color[2])
}

/// A stored colour. Empty or unreadable counts as no choice, so old bots keep their look.
pub fn stored(raw: Option<String>) -> Option<[u8; 3]> {
    raw.and_then(|raw| parse(&raw))
}

pub fn paint(color: [u8; 3]) -> Color {
    Color {
        r: f32::from(color[0]) / 255.0,
        g: f32::from(color[1]) / 255.0,
        b: f32::from(color[2]) / 255.0,
        a: 1.0,
    }
}

fn luminance(color: Color) -> f32 {
    let part = |v: f32| {
        if v <= 0.040_45 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * part(color.r) + 0.7152 * part(color.g) + 0.0722 * part(color.b)
}

/// WCAG contrast ratio, 1 to 21.
pub fn contrast(a: Color, b: Color) -> f32 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// Below this a graphic is hard to make out (WCAG non-text contrast).
pub const MIN_CONTRAST: f32 = 3.0;
