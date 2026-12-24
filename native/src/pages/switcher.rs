//! The name at the top left. It opens a menu that switches between Vestra and Vestra Bot.

use super::parts::face;
use crate::i18n::t;
use crate::{App, Page, ui};
use rune::{El, col, el, icon, row, spacer, text};
use rune_kit::Kit;

/// The value of `App::open` while the menu is shown.
const OPEN: &str = "app-switch";

fn waiting(s: &App) -> usize {
    s.bot_ui.fleet.runs.iter().filter(|run| run.unread()).count()
}

/// The button with the name of the side that is open. `small` shows the mark alone.
pub fn button(s: &App, small: bool, k: &Kit) -> El {
    let c = &k.c;
    let bot = s.page == Page::Assistant;
    let news = !bot && waiting(s) > 0;
    let name = if bot { "Vestra Bot" } else { crate::APP_TITLE };
    let mut button = row()
        .key("app-switch")
        .h(30.0)
        .px(if small { 4.0 } else { 6.0 })
        .gap(8.0)
        .center_y()
        .radius(7.0)
        .hover_fill(c.hover)
        .role("button")
        .label(t("Switch between Vestra and Vestra Bot").to_owned())
        .focusable(true)
        .press_on_return()
        .on_press(|s: &mut App| {
            s.open = if s.open.as_deref() == Some(OPEN) { None } else { Some(OPEN.to_owned()) };
        });
    if s.open.as_deref() == Some(OPEN) {
        button = button.fill(c.layer_02);
    }
    if !bot {
        button = button.child(icon(&ui::MARK, 22.0));
    }
    if small {
        return button;
    }
    button
        .child(text(name).font(ui::display(13.0, 700.0)).color(c.text_base))
        .children(news.then(|| super::bot_remind::dot(k)))
        .child(icon(&ui::CHEVRONS, 15.0).color(c.text_base))
}

/// Closes the menu. False when it was not open.
pub fn escape(s: &mut App) -> bool {
    let open = s.open.as_deref() == Some(OPEN);
    if open {
        s.open = None;
    }
    open
}

fn go(s: &mut App, bot: bool) {
    s.open = None;
    if bot == (s.page == Page::Assistant) {
        return;
    }
    if bot {
        super::flush_note(s);
        super::bot_view::enter(s, true);
    } else {
        super::bot_view::leave(s);
    }
}

/// The menu itself, over the page.
pub fn menu(s: &App, k: &Kit, layer: &mut Vec<El>) {
    if s.open.as_deref() != Some(OPEN) {
        return;
    }
    let c = &k.c;
    let on_bot = s.page == Page::Assistant;
    layer.push(
        el().absolute(0.0, 0.0)
            .w_full()
            .h_full()
            .key("app-switch-dismiss")
            .on_press(|s: &mut App| s.open = None),
    );
    let item = |key: &'static str, name: &'static str, about: &'static str, bot: bool| {
        let here = bot == on_bot;
        let news = if bot { waiting(s) } else { 0 };
        let mark = if bot {
            super::mascot::face(Default::default(), None, 22.0, k)
        } else {
            icon(&ui::MARK, 22.0)
        };
        row()
            .key(key)
            .w_full()
            .px(8.0)
            .py(7.0)
            .gap(10.0)
            .center_y()
            .radius(7.0)
            .hover_fill(c.hover)
            .role("button")
            .label(name)
            .focusable(true)
            .press_on_return()
            .child(mark)
            .child(
                col()
                    .gap(1.0)
                    .child(text(name).font(face(12.5, 650.0)).color(c.text_base))
                    .child(text(t(about)).font(face(11.0, 400.0)).color(c.text_muted)),
            )
            .child(spacer())
            .children((news > 0).then(|| text(news.to_string()).font(face(11.0, 600.0)).color(c.text_muted)))
            .children(here.then(|| icon(&ui::CHECK, 13.0).color(c.text_base)))
            .on_press(move |s: &mut App| go(s, bot))
    };
    let left = if on_bot && !s.bot_ui.menu { 40.0 } else { 8.0 };
    let top = match () {
        _ if on_bot && s.bot_ui.menu => 88.0,
        _ if cfg!(target_os = "macos") && !on_bot => 74.0,
        _ => 46.0,
    };
    layer.push(
        col()
            .key("app-switch-menu")
            .w(248.0)
            .padding(4.0)
            .gap(1.0)
            .radius(10.0)
            .fill(c.layer_01)
            .border(1.0, c.border_muted)
            .shadow(12.0, 32.0, rune::Color::BLACK.alpha(0.45))
            .absolute(left, top)
            .child(item("switch-vestra", "Vestra", "Notes, tasks and projects", false))
            .child(item("switch-bot", "Vestra Bot", "Ask, search and automate", true)),
    );
}
