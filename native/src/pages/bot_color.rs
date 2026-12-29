//! The Colour section of "Add bot" and "Bot profile" (#315): Default and preset swatches. The
//! choice waits in `bot_ui` until Save or Create.

use super::bot_view::label;
use crate::App;
use crate::bots::color::{self, MIN_CONTRAST, PRESETS};
use crate::i18n::t;
use rune::{El, col, el, icon, row};
use rune_kit::Kit;

/// What the user picked in the Colour section.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Pick {
    #[default]
    Default,
    Preset(usize),
    /// A colour of its own from 0.10.0, which had a field for it. It stays until another is picked.
    Own([u8; 3]),
}

/// The colour a pick stands for. `None` is Default.
pub fn chosen(pick: Pick) -> Option<[u8; 3]> {
    match pick {
        Pick::Default => None,
        Pick::Preset(at) => PRESETS.get(at).and_then(|(hex, _)| color::parse(hex)),
        Pick::Own(color) => Some(color),
    }
}

/// The pick that shows a saved colour.
pub fn pick_of(saved: Option<[u8; 3]>) -> Pick {
    let Some(saved) = saved else {
        return Pick::Default;
    };
    PRESETS
        .iter()
        .position(|(preset, _)| color::parse(preset) == Some(saved))
        .map_or(Pick::Own(saved), Pick::Preset)
}

fn swatch(key: String, name: &str, on: bool, fill: Option<rune::Color>, k: &Kit) -> El {
    let mut dot = el().size(22.0, 22.0).radius(11.0).center();
    dot = match fill {
        Some(fill) => dot.fill(fill),
        None => dot.border(1.5, k.c.text_muted),
    };
    if on {
        let ink = match fill {
            Some(fill) if color::contrast(fill, rune::Color::BLACK) < MIN_CONTRAST => {
                rune::Color::WHITE
            }
            Some(_) => rune::Color::BLACK,
            None => k.c.text_base,
        };
        dot = dot.child(icon(&crate::ui::CHECK, 13.0).color(ink).key(format!(
            "bot-color-check-{}",
            key.trim_start_matches("bot-color-")
        )));
    }
    col()
        .key(key)
        .items_center()
        .gap(3.0)
        .px(3.0)
        .py(3.0)
        .radius(9.0)
        .border(1.5, if on { k.c.text_base } else { k.c.layer_02 })
        .hover_fill(k.c.hover)
        .role("radio")
        .label(name.to_owned())
        .focusable(true)
        .press_on_return()
        .child(dot)
}

/// The Colour section.
pub fn section(s: &App, k: &Kit) -> El {
    let ui = &s.bot_ui;
    let pick = ui.color;
    let mut choices = row().w_full().gap(4.0);
    choices = choices.child(
        swatch(
            "bot-color-default".into(),
            t("Default"),
            pick == Pick::Default,
            None,
            k,
        )
        .on_press(|s: &mut App| s.bot_ui.color = Pick::Default),
    );
    for (at, (hex, name)) in PRESETS.iter().enumerate() {
        let fill = color::parse(hex).map(color::paint);
        choices = choices.child(
            swatch(
                format!("bot-color-{hex}"),
                t(name),
                pick == Pick::Preset(at),
                fill,
                k,
            )
            .on_press(move |s: &mut App| s.bot_ui.color = Pick::Preset(at)),
        );
    }
    if let Pick::Own(own) = ui.saved_color {
        choices = choices.child(
            swatch(
                "bot-color-own".into(),
                t("Current color"),
                pick == Pick::Own(own),
                Some(color::paint(own)),
                k,
            )
            .on_press(move |s: &mut App| s.bot_ui.color = Pick::Own(own)),
        );
    }
    col()
        .key("bot-color")
        .w_full()
        .gap(7.0)
        .child(label(t("Color"), k))
        .child(choices)
}
