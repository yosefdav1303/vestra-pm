//! The Colour section of "Add bot" and "Bot profile" (#315): Default, preset swatches and a
//! custom hex. The choice waits in `bot_ui` until Save or Create.

use super::bot_view::{hint, label};
use super::parts::face;
use crate::App;
use crate::bots::color::{self, MIN_CONTRAST, PRESETS};
use crate::i18n::t;
use rune::{El, col, el, icon, row, text};
use rune_kit::{Kit, TextInput};

/// What the user picked in the Colour section.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Pick {
    #[default]
    Default,
    Preset(usize),
    Custom,
}

/// The colour a pick stands for. `Ok(None)` is Default; `Err` is a custom hex that is not one.
pub fn chosen(pick: Pick, hex: &str) -> Result<Option<[u8; 3]>, String> {
    match pick {
        Pick::Default => Ok(None),
        Pick::Preset(at) => Ok(PRESETS.get(at).and_then(|(hex, _)| color::parse(hex))),
        Pick::Custom => color::parse(hex)
            .map(Some)
            .ok_or_else(|| t("Enter a colour as #RRGGBB, for example #4f8cff.").into()),
    }
}

/// The pick that shows a saved colour.
pub fn pick_of(saved: Option<[u8; 3]>) -> (Pick, String) {
    let Some(saved) = saved else {
        return (Pick::Default, String::new());
    };
    let hex = color::to_hex(saved);
    match PRESETS
        .iter()
        .position(|(preset, _)| color::parse(preset) == Some(saved))
    {
        Some(at) => (Pick::Preset(at), String::new()),
        None => (Pick::Custom, hex),
    }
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
    choices = choices.child(
        swatch(
            "bot-color-custom".into(),
            t("Custom"),
            pick == Pick::Custom,
            None,
            k,
        )
        .child(text("#").font(face(11.0, 650.0)).color(k.c.text_muted))
        .on_press(|s: &mut App| s.bot_ui.color = Pick::Custom),
    );
    let typed = ui.hex.text.clone();
    let low = pick == Pick::Custom
        && color::parse(&typed)
            .is_some_and(|c| color::contrast(color::paint(c), rune::Color::BLACK) < MIN_CONTRAST);
    col()
        .key("bot-color")
        .w_full()
        .gap(7.0)
        .child(label(t("Color"), k))
        .child(choices)
        .child(
            TextInput::new(&ui.hex)
                .width(None)
                .placeholder("#RRGGBB")
                .label(t("Custom colour, as #RRGGBB"))
                .on_edit(|s: &mut App| &mut s.bot_ui.hex)
                .on_change(|s: &mut App, _| s.bot_ui.color = Pick::Custom)
                .build(k)
                .label(t("Custom colour, as #RRGGBB"))
                .key("bot-color-hex"),
        )
        .children(low.then(|| {
            hint(
                t("This colour is hard to see on the black Notch, so the face gets a light edge."),
                k,
            )
            .key("bot-color-warning")
        }))
}
