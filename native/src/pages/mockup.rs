//! Draws one Canvas mockup element in a design preset's colors and shapes.

use rune::{Color, El, TextStyle, col, el, row, text};
use vestra_core::{DesignPreset, UiElement};

use crate::ui::rgb;

struct Look {
    surface: Color,
    hairline: Color,
    ink: Color,
    body: Color,
    mute: Color,
    accent: Color,
    on_accent: Color,
    radius: f32,
    control: f32,
    zoom: f32,
}

impl Look {
    fn words(&self, value: &str, size: f32, weight: f32, color: Color) -> El {
        let size = size * self.zoom;
        text(value.to_owned())
            .font(TextStyle::new(size, weight).lh(size * 1.35))
            .color(color)
            .truncate()
    }

    fn panel(&self) -> El {
        col()
            .fill(self.surface)
            .border(1.0, self.hairline)
            .radius(self.radius * self.zoom)
    }
}

/// The semantic colors keep their meaning in every preset; the rest follow the preset's accent.
fn accent(color: &str, preset: &DesignPreset) -> Color {
    rgb(match color {
        "red" => "#dc2626",
        "amber" if preset.accent != "#f5a524" => "#d97706",
        _ => preset.accent,
    })
}

pub fn mockup(element: &UiElement, preset: &DesignPreset, zoom: f32) -> El {
    let look = Look {
        surface: rgb(preset.surface),
        hairline: rgb(preset.hairline),
        ink: rgb(preset.ink),
        body: rgb(preset.body),
        mute: rgb(preset.mute),
        accent: accent(&element.color, preset),
        on_accent: rgb(preset.on_accent),
        radius: preset.radius,
        control: preset.control_radius,
        zoom,
    };
    let z = zoom;
    let (w, h) = (element.w as f32 * z, element.h as f32 * z);
    let label = element.label.as_str();
    let detail = element.detail.as_deref().unwrap_or("");
    let items: &[String] = element.items.as_deref().unwrap_or(&[]);
    let pad = 12.0 * z;
    let inner = match element.kind.as_str() {
        "frame" => col()
            .fill(rgb(preset.canvas))
            .border(1.0, look.hairline)
            .radius(look.radius * z),
        "browser" => col()
            .fill(rgb(preset.canvas))
            .border(1.0, look.hairline)
            .radius(10.0 * z)
            .child(
                row()
                    .w_full()
                    .h(36.0 * z)
                    .px(pad)
                    .gap(6.0 * z)
                    .center_y()
                    .fill(look.surface)
                    .child(
                        el().size(8.0 * z, 8.0 * z)
                            .radius(4.0 * z)
                            .fill(look.hairline),
                    )
                    .child(
                        el().size(8.0 * z, 8.0 * z)
                            .radius(4.0 * z)
                            .fill(look.hairline),
                    )
                    .child(
                        el().size(8.0 * z, 8.0 * z)
                            .radius(4.0 * z)
                            .fill(look.hairline),
                    )
                    .child(look.words(label, 11.0, 500.0, look.mute)),
            ),
        "phone" => col()
            .fill(rgb(preset.canvas))
            .border(2.0, look.hairline)
            .radius(36.0 * z)
            .child(
                row().w_full().h(30.0 * z).center().child(
                    el().size(72.0 * z, 5.0 * z)
                        .radius(3.0 * z)
                        .fill(look.hairline),
                ),
            ),
        "sidebar" => {
            let mut side = col()
                .fill(look.surface)
                .border(1.0, look.hairline)
                .padding(pad)
                .gap(8.0 * z);
            side = side.child(look.words(label, 14.0, 600.0, look.ink));
            for (index, item) in items.iter().enumerate() {
                side = side.child(look.words(
                    item,
                    13.0,
                    500.0,
                    if index == 0 { look.ink } else { look.body },
                ));
            }
            side
        }
        "nav" | "header" => {
            let mut bar = row()
                .px(pad)
                .gap(16.0 * z)
                .center_y()
                .child(look.words(label, 15.0, 600.0, look.ink));
            bar = bar.child(el().grow(1.0));
            for item in items {
                bar = bar.child(look.words(item, 13.0, 500.0, look.body));
            }
            bar
        }
        "hero" => col()
            .padding(pad)
            .gap(10.0 * z)
            .center()
            .child(look.words(label, 34.0, 700.0, look.ink))
            .child(look.words(detail, 16.0, 400.0, look.body)),
        "heading" => col().child(look.words(
            label,
            (element.h as f32 * 0.62).clamp(16.0, 40.0),
            650.0,
            look.ink,
        )),
        "text" => col().child(
            text(label.to_owned())
                .font(TextStyle::new(14.0 * z, 400.0).lh(21.0 * z))
                .color(look.body)
                .wrap(),
        ),
        "button" => {
            let quiet = matches!(
                element.variant.as_deref(),
                Some("secondary" | "outline" | "ghost")
            );
            let base = row().center().radius((look.control * z).min(h / 2.0));
            if quiet {
                base.border(1.0, look.hairline)
                    .child(look.words(label, 13.0, 600.0, look.ink))
            } else {
                base.fill(look.accent)
                    .child(look.words(label, 13.0, 600.0, look.on_accent))
            }
        }
        "input" => row()
            .px(pad)
            .center_y()
            .fill(look.surface)
            .border(1.0, look.hairline)
            .radius((look.control * z).min(h / 2.0))
            .child(look.words(
                if detail.is_empty() { label } else { detail },
                13.0,
                400.0,
                look.mute,
            )),
        "image" => look
            .panel()
            .center()
            .child(look.words(label, 12.0, 500.0, look.mute)),
        "chart" => {
            let bars = items.len().clamp(5, 8);
            let mut plot = row().w_full().grow(1.0).gap(6.0 * z).padding(pad);
            for index in 0..bars {
                let share = 0.35 + 0.6 * ((index * 37 + label.len() * 11) % 10) as f32 / 10.0;
                plot = plot.child(
                    col()
                        .grow(1.0)
                        .h_full()
                        .child(el().grow(1.0 - share))
                        .child(el().w_full().grow(share).radius(3.0 * z).fill(
                            if index + 1 == bars {
                                look.accent
                            } else {
                                look.hairline
                            },
                        )),
                );
            }
            look.panel()
                .child(
                    row()
                        .px(pad)
                        .pt(pad)
                        .child(look.words(label, 13.0, 600.0, look.ink)),
                )
                .child(plot)
        }
        "table" => {
            let mut table = look.panel().child(
                row()
                    .px(pad)
                    .py(8.0 * z)
                    .child(look.words(label, 13.0, 600.0, look.ink)),
            );
            for item in items {
                let mut line = row()
                    .w_full()
                    .px(pad)
                    .py(7.0 * z)
                    .gap(12.0 * z)
                    .border_sides([1.0, 0.0, 0.0, 0.0], look.hairline);
                for (index, cell) in item.split('|').enumerate() {
                    line = line.child(row().grow(1.0).min_w(0.0).child(look.words(
                        cell.trim(),
                        12.0,
                        400.0,
                        if index == 0 { look.ink } else { look.body },
                    )));
                }
                table = table.child(line);
            }
            table
        }
        "avatar" => {
            let initials: String = label
                .split_whitespace()
                .filter_map(|word| word.chars().next())
                .take(2)
                .collect();
            row()
                .center()
                .radius(w.min(h) / 2.0)
                .fill(look.surface)
                .border(1.0, look.hairline)
                .child(look.words(&initials, 12.0, 600.0, look.ink))
        }
        "badge" => row()
            .center()
            .radius(h / 2.0)
            .border(1.0, look.hairline)
            .child(look.words(label, 11.0, 600.0, look.accent)),
        "metric" => look
            .panel()
            .padding(pad)
            .gap(4.0 * z)
            .child(look.words(label, 12.0, 500.0, look.mute))
            .child(look.words(detail, 26.0, 650.0, look.ink)),
        "list" => {
            let mut list = col()
                .gap(8.0 * z)
                .child(look.words(label, 13.0, 600.0, look.ink));
            for item in items {
                list = list.child(look.words(item, 13.0, 400.0, look.body));
            }
            list
        }
        "progress" => col()
            .gap(6.0 * z)
            .child(look.words(label, 12.0, 500.0, look.body))
            .child(
                row()
                    .w_full()
                    .h(6.0 * z)
                    .radius(3.0 * z)
                    .fill(look.hairline)
                    .child(el().h(6.0 * z).radius(3.0 * z).fill(look.accent).grow(0.62))
                    .child(el().grow(0.38)),
            ),
        "tabs" => {
            let mut tabs = row()
                .gap(18.0 * z)
                .center_y()
                .border_sides([0.0, 0.0, 1.0, 0.0], look.hairline);
            for (index, item) in items.iter().enumerate() {
                tabs = tabs.child(look.words(
                    item,
                    13.0,
                    if index == 0 { 600.0 } else { 400.0 },
                    if index == 0 { look.ink } else { look.mute },
                ));
            }
            tabs
        }
        "divider" => col()
            .center()
            .child(el().w_full().h(1.0).fill(look.hairline)),
        _ => {
            let mut card = look
                .panel()
                .padding(pad)
                .gap(6.0 * z)
                .child(look.words(label, 14.0, 600.0, look.ink));
            if !detail.is_empty() {
                card = card.child(
                    text(detail.to_owned())
                        .font(TextStyle::new(12.5 * z, 400.0).lh(18.0 * z))
                        .color(look.body)
                        .wrap(),
                );
            }
            for item in items {
                card = card.child(look.words(item, 12.0, 400.0, look.body));
            }
            card
        }
    };
    // Rows are content: the height is a floor for them, as in the desktop app.
    if matches!(element.kind.as_str(), "table" | "list") {
        return inner.w(w).min_h(h).clip_rounded(0.0);
    }
    inner.size(w, h).clip_rounded(0.0)
}
