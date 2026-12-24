//! Small pieces the library pages share: buttons, tabs, table cells, relative time.

use chrono::Local;
use rune::{El, Icon, TextStyle, col, el, icon, row, text};
use rune_kit::Kit;

use crate::i18n::t;
use crate::ui::{self, Finish};

pub fn face(size: f32, weight: f32) -> TextStyle {
    TextStyle::new(size, weight)
}

pub fn ago(at: i64) -> String {
    let minutes = (Local::now().timestamp() - at).max(0) / 60;
    match minutes {
        0 => t("just now").to_owned(),
        1..=59 => format!("{minutes} {}", t("m ago")),
        60..=1439 => format!("{} {}", minutes / 60, t("h ago")),
        _ => format!("{} {}", minutes / 1440, t("d ago")),
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Look {
    Outline,
    Ghost,
    Primary,
    Danger,
}

/// A button: 32 tall, or 28 when `small`.
pub fn btn(glyph: Option<&'static Icon>, words: &str, look: Look, small: bool, k: &Kit) -> El {
    let ink = match look {
        Look::Outline => k.c.text_base,
        Look::Ghost => k.c.text_muted,
        Look::Primary => ui::rgb("#171717"),
        Look::Danger => k.c.danger.fg,
    };
    let mut item = row()
        .h(if small { 28.0 } else { 32.0 })
        .px(if small { 10.0 } else { 12.0 })
        .gap(8.0)
        .center()
        .radius(8.0)
        .role("button")
        .label(words.to_owned())
        .focusable(true)
        .press_on_return();
    item = match look {
        Look::Primary => item.fill(ui::rgb("#e5e5e5")),
        Look::Ghost => item.hover_fill(k.c.hover),
        _ => item.raised(k),
    };
    if let Some(glyph) = glyph {
        item = item.child(icon(glyph, if small { 14.0 } else { 15.0 }).color(ink));
    }
    item.child(
        text(words.to_owned())
            .font(face(if small { 12.0 } else { 13.0 }, 500.0))
            .color(ink),
    )
}

/// A 28 px square icon button.
pub fn tool(glyph: &'static Icon, label: &str, on: bool, k: &Kit) -> El {
    let mut item = el()
        .size(28.0, 28.0)
        .center()
        .radius(8.0)
        .hover_fill(k.c.hover)
        .role("button")
        .label(label.to_owned())
        .focusable(true)
        .press_on_return()
        .child(icon(glyph, 15.0).color(if on { k.c.text_base } else { k.c.text_muted }));
    if on {
        item = item.fill(k.c.layer_02);
    }
    item
}

/// One underlined tab with its count.
pub fn tab(words: &str, count: usize, on: bool, k: &Kit) -> El {
    row()
        .h(32.0)
        .px(10.0)
        .gap(6.0)
        .center_y()
        .role("tab")
        .label(words.to_owned())
        .focusable(true)
        .press_on_return()
        .border_sides(
            [0.0, 0.0, 2.0, 0.0],
            if on {
                k.c.text_base
            } else {
                k.c.text_base.alpha(0.0)
            },
        )
        .child(text(words.to_owned()).font(face(13.0, 500.0)).color(if on {
            k.c.text_base
        } else {
            k.c.text_muted
        }))
        .child(
            text(count.to_string())
                .font(face(13.0, 500.0))
                .color(k.c.text_faint),
        )
}

/// The row that holds tabs, with the rule under it.
pub fn tabs(k: &Kit) -> El {
    row()
        .w_full()
        .gap(2.0)
        .center_y()
        .border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_muted)
}

/// The track a set of `segment`s sits in.
pub fn segments(k: &Kit) -> El {
    row()
        .padding(3.0)
        .gap(2.0)
        .radius(10.0)
        .fill(k.c.layer_01)
        .border(1.0, k.c.border_muted)
}

/// One choice of a few that swap what the page shows.
pub fn segment(words: &str, on: bool, k: &Kit) -> El {
    let item = row()
        .h(28.0)
        .px(12.0)
        .center()
        .radius(7.0)
        .role("tab")
        .label(words.to_owned())
        .focusable(true)
        .press_on_return()
        .child(text(words.to_owned()).font(face(13.0, 500.0)).color(if on {
            k.c.text_base
        } else {
            k.c.text_muted
        }));
    if on {
        item.fill(k.c.layer_02)
    } else {
        item.hover_fill(k.c.hover)
    }
}

pub fn square_chip(words: String, k: &Kit) -> El {
    ui::pill(words, None, k)
}

pub fn page_icon(glyph: &'static Icon, k: &Kit) -> El {
    el().size(20.0, 20.0)
        .radius(6.0)
        .center()
        .fill(k.c.layer_02)
        .child(icon(glyph, 13.0).color(k.c.text_muted))
}

pub fn search(k: &Kit, width: f32, field: El) -> El {
    row()
        .w(width)
        .h(32.0)
        .px(10.0)
        .gap(8.0)
        .center_y()
        .radius(8.0)
        .fill(ui::sunk(k))
        .border(1.0, k.c.border_muted)
        .child(icon(&ui::SEARCH, 15.0).color(k.c.text_faint))
        .child(field)
}

/// A header cell on the table's strip; `width` 0 grows.
pub fn th(words: &str, width: f32, _last: bool, k: &Kit) -> El {
    let item = row().h(32.0).px(12.0).center_y().min_w(0.0).child(
        text(words.to_owned())
            .font(face(12.0, 500.0))
            .color(k.c.text_faint)
            .truncate(),
    );
    if width > 0.0 {
        item.w(width)
    } else {
        item.grow(1.0).w(0.0)
    }
}

pub fn cell(width: f32, height: f32, _last: bool, _k: &Kit) -> El {
    let item = row().h(height).px(12.0).gap(8.0).center_y().min_w(0.0);
    if width > 0.0 {
        item.w(width)
    } else {
        item.grow(1.0).w(0.0)
    }
}

pub fn dim(words: String, k: &Kit) -> El {
    text(words)
        .font(face(13.0, 400.0))
        .color(k.c.text_muted)
        .truncate()
}

pub fn strong(words: String, k: &Kit) -> El {
    text(words)
        .font(face(13.0, 500.0))
        .color(k.c.text_base)
        .truncate()
}

pub fn title(words: &str, about: &str, k: &Kit) -> El {
    col()
        .gap(2.0)
        .child(
            text(words.to_owned())
                .font(ui::display(26.0, 500.0))
                .color(k.c.text_base),
        )
        .child(
            text(about.to_owned())
                .font(face(14.0, 400.0).lh(20.0))
                .color(k.c.text_muted),
        )
}
