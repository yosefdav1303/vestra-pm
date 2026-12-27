//! A menu of named choices under a trigger, one of them current.

use rune::{El, Tx, col, icon, row, text};
use rune_kit::{Kit, Placement, Popover};

use super::parts::face;
use crate::App;
use crate::ui;

pub struct Menu {
    pub key: &'static str,
    pub label: &'static str,
    /// Each choice's name and whether it is the current one.
    pub choices: Vec<(String, bool)>,
    /// Called with the pressed choice's place in `choices`.
    pub pick: fn(&mut App, usize),
}

/// `trigger` opens the menu; pressing a choice picks it and closes the menu.
pub fn menu(s: &App, k: &Kit, layer: &mut Vec<El>, trigger: El, menu: Menu) -> El {
    let Menu {
        key,
        label,
        choices,
        pick,
    } = menu;
    // The current choice takes the keyboard, and the arrow keys walk through the others.
    let first = choices.iter().position(|(_, on)| *on).unwrap_or(0);
    let trigger = trigger.on_press_tx(move |s: &mut App, tx: &mut Tx| {
        if s.open.as_deref() == Some(key) {
            s.open = None;
        } else {
            s.open = Some(key.to_owned());
            tx.focus(format!("{key}-{first}"), false);
        }
    });
    let mut menu = Popover::new(key)
        .trigger(trigger)
        .open(s.open.as_deref() == Some(key))
        .padding(4.0)
        .placement(Placement::BottomStart)
        .on_close(|s: &mut App| s.open = None)
        .label(label)
        .width(200.0);
    let mut list = col().w_full().role("menu").label(label).focus_group();
    for (at, (name, current)) in choices.into_iter().enumerate() {
        let mut line = row()
            .key(format!("{key}-{at}"))
            .w_full()
            .h(28.0)
            .px(8.0)
            .gap(9.0)
            .center_y()
            .radius(7.0)
            .hover_fill(k.c.hover)
            .focusable(true)
            .press_on_return()
            .role("menuitemradio")
            .label(name.clone())
            .child(
                text(name)
                    .font(face(13.0, 500.0))
                    .color(k.c.text_base)
                    .grow(1.0)
                    .min_w(0.0)
                    .truncate(),
            )
            .on_press(move |s: &mut App| {
                pick(s, at);
                s.open = None;
            });
        if current {
            line = line.child(icon(&ui::CHECK, 14.0).color(k.c.text_muted));
        }
        list = list.child(line);
    }
    menu = menu.child(list);
    menu.build(k, layer)
}
