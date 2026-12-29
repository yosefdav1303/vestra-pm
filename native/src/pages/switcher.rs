//! The name at the top left. It opens a menu that switches between Vestra and Vestra Bot.

use super::parts::{Look, btn, face};
use crate::i18n::t;
use crate::ui::{self, Finish};
use crate::{App, Page};
use rune::{El, HasPopup, Tx, col, el, icon, row, text};
use rune_kit::Kit;

/// The value of `App::open` while the menu is shown.
const OPEN: &str = "app-switch";

/// Saved once Vestra Bot was opened or the card about it was closed.
const INTRO: &str = "native.bot_intro";

fn waiting(s: &App) -> usize {
    s.bot_ui.fleet.runs.iter().filter(|run| run.unread()).count()
}

/// The logo of the side: the same in the button and in its menu.
fn mark(bot: bool, size: f32, k: &Kit) -> El {
    if bot { super::mascot::face(Default::default(), None, size, k) } else { icon(&ui::MARK, size) }
}

/// How many new reports wait in Vestra Bot, drawn like the number beside Today.
fn count(news: usize, k: &Kit) -> El {
    ui::pill(news.to_string(), Some(ui::rgb("#6bbfe8")), k).h(18.0).radius(9.0)
}

fn told(news: usize) -> String {
    match news {
        1 => t("1 new report in Vestra Bot").to_owned(),
        n => t("{0} new reports in Vestra Bot").replace("{0}", &n.to_string()),
    }
}

/// The button with the name of the side that is open. `small` shows the mark alone.
pub fn button(s: &App, small: bool, k: &Kit) -> El {
    let c = &k.c;
    let bot = s.page == Page::Assistant;
    let news = if bot { 0 } else { waiting(s) };
    let open = s.open.as_deref() == Some(OPEN);
    let name = if bot { "Vestra Bot" } else { "Vestra" };
    let mut button = row()
        .key("app-switch")
        .h(30.0)
        .px(if small { 2.0 } else { 8.0 })
        .gap(if small { 1.0 } else { 8.0 })
        .center_y()
        .radius(8.0)
        .raised(k)
        .role("button")
        .label(t("Switch between Vestra and Vestra Bot").to_owned())
        .a11y_value(name)
        .has_popup(HasPopup::Menu)
        .expanded(open)
        .focusable(true)
        .press_on_return()
        .on_hover_change(|s: &mut App, over: bool, _: &mut Tx| s.bot_ui.tip = over)
        .on_press(|s: &mut App| {
            s.bot_ui.tip = false;
            s.open = if s.open.as_deref() == Some(OPEN) { None } else { Some(OPEN.to_owned()) };
        });
    if open {
        button = button.fill(c.layer_02);
    }
    if news > 0 {
        button = button.description(told(news));
    }
    button = button.child(mark(bot, if small { 20.0 } else { 22.0 }, k));
    if !small {
        button = button
            .child(text(name).font(ui::display(13.0, 500.0)).color(c.text_base))
            .children((news > 0).then(|| count(news, k).key("app-switch-news")));
    }
    button.child(icon(&ui::CHEVRON_DOWN, if small { 10.0 } else { 14.0 }).color(c.text_base))
}

fn unmet(s: &App) -> bool {
    s.store.reader().is_some() && s.store.setting(INTRO).is_none()
}

/// Vestra Bot is known from here on, so its card does not come back.
pub(super) fn met(s: &mut App) {
    if unmet(s) {
        super::settings::save(s, INTRO, "1");
    }
}

/// Tells a person who never opened Vestra Bot that it is there.
pub fn intro(s: &App, k: &Kit) -> Option<El> {
    let c = &k.c;
    unmet(s).then(|| {
        ui::card(k)
            .key("bot-intro")
            .w_full()
            .padding(12.0)
            .gap(6.0)
            .child(
                row()
                    .w_full()
                    .gap(8.0)
                    .center_y()
                    .child(super::mascot::face(Default::default(), None, 22.0, k))
                    .child(text("Vestra Bot").font(face(13.0, 650.0)).color(c.text_base))
                    .child(ui::pill(t("New"), Some(ui::rgb("#6bbfe8")), k).h(18.0)),
            )
            .child(
                text(t("Ask about your work, search the web or set a reminder. Open it any time from the menu at the top left."))
                    .font(face(12.0, 400.0).lh(17.0))
                    .color(c.text_muted)
                    .w_full()
                    .wrap(),
            )
            .child(
                row()
                    .pt(4.0)
                    .gap(6.0)
                    .child(
                        btn(None, t("Try Vestra Bot"), Look::Primary, true, k)
                            .key("bot-intro-open")
                            .on_press(|s: &mut App| go(s, true)),
                    )
                    .child(btn(None, t("Later"), Look::Ghost, true, k).key("bot-intro-later").on_press(met)),
            )
    })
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

#[cfg(test)]
thread_local! {
    /// A bot subtitle set by a test, so a long one can be drawn without changing the menu.
    pub(crate) static TEST_BOT_SUBTITLE: std::cell::Cell<Option<&'static str>> = const { std::cell::Cell::new(None) };
}

/// The bot row's subtitle: the usual words, or in tests the ones a test set.
fn bot_subtitle() -> &'static str {
    #[cfg(test)]
    if let Some(words) = TEST_BOT_SUBTITLE.with(|slot| slot.get()) {
        return words;
    }
    "Ask, search and automate"
}

/// The menu itself, over the page.
pub fn menu(s: &App, k: &Kit, layer: &mut Vec<El>) {
    let c = &k.c;
    let on_bot = s.page == Page::Assistant;
    if s.open.as_deref() != Some(OPEN) {
        let news = if on_bot { 0 } else { waiting(s) };
        if s.bot_ui.tip && news > 0 {
            layer.push(
                el().key("app-switch-tip")
                    .px(8.0)
                    .py(5.0)
                    .radius(7.0)
                    .floating(k)
                    .absolute(8.0, if cfg!(target_os = "macos") { 74.0 } else { 46.0 })
                    .child(text(told(news)).font(face(12.0, 500.0)).color(c.text_base)),
            );
        }
        return;
    }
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
            .child(mark(bot, 22.0, k))
            .child(
                col()
                    .grow(1.0)
                    .w(0.0)
                    .gap(1.0)
                    .child(text(name).font(face(13.0, 650.0)).color(c.text_base))
                    .child(text(t(about)).font(face(12.0, 400.0)).color(c.text_muted).truncate().w_full()),
            )
            .children((news > 0).then(|| count(news, k)))
            .children(here.then(|| icon(&ui::CHECK, 13.0).color(c.text_base).key("switch-here")))
            .on_press(move |s: &mut App| go(s, bot))
    };
    let top = match () {
        _ if on_bot && s.bot_ui.menu => 88.0,
        _ if cfg!(target_os = "macos") && !on_bot => 74.0,
        _ => 46.0,
    };
    layer.push(
        col()
            .key("app-switch-menu")
            .w(284.0)
            .padding(4.0)
            .gap(1.0)
            .radius(10.0)
            .floating(k)
            .absolute(8.0, top)
            .child(item("switch-vestra", "Vestra", "Notes, tasks and projects", false))
            .child(item("switch-bot", "Vestra Bot", bot_subtitle(), true)),
    );
}

#[cfg(test)]
mod tests {
    use super::super::bot_view::{enter, leave};
    use super::super::migration_gate_tests::{ENV, fixture_workspace, start};
    use super::*;

    #[test]
    fn the_card_is_due_until_vestra_bot_was_opened_once() {
        let _one = ENV.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let _dir = fixture_workspace();
        let mut app = start();
        assert!(unmet(&app));
        enter(&mut app, true);
        leave(&mut app);
        assert!(!unmet(&app));
        assert!(!unmet(&start()));
    }

    #[test]
    fn a_closed_card_stays_closed_after_a_restart() {
        let _one = ENV.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let _dir = fixture_workspace();
        let mut app = start();
        met(&mut app);
        assert!(!unmet(&app));
        assert!(!unmet(&start()));
    }
}
