//! Tells the user a new version is out: once through Windows, then as a card in the sidebar
//! and a row in the Notch, both with a way to update now or be asked again tomorrow.

use std::sync::Mutex;

use rune::{El, TextStyle, col, icon, row, spacer, text};
use rune_kit::Kit;

use super::parts::{Look, btn};
use crate::i18n::t;
use crate::update::{self, Info, State};
use crate::{App, ui};

/// The version Windows already announced.
const TOLD: &str = "updates.told";
/// The version the user put off, and until when.
const LATER: &str = "updates.later";
const A_DAY: i64 = 86_400;

fn put_off(saved: Option<&str>, version: &str, now: i64) -> bool {
    saved
        .and_then(|saved| saved.split_once(' '))
        .is_some_and(|(what, until)| {
            what == version && until.parse::<i64>().is_ok_and(|until| now < until)
        })
}

/// The new version to tell about now. A focus session and "Later" keep it quiet; a download
/// the user started is always shown.
pub(super) fn news(s: &App) -> Option<&Info> {
    let state = &s.set.update;
    let info = state.info().filter(|info| info.available)?;
    if matches!(state, State::Downloading(_)) {
        return Some(info);
    }
    let later = s.store.setting(LATER);
    let now = chrono::Local::now().timestamp();
    let quiet = super::notch::holding(s) && !matches!(state, State::Failed(..));
    (!quiet && !put_off(later.as_deref(), &info.latest, now)).then_some(info)
}

fn later(s: &mut App) {
    let Some(info) = s.set.update.info() else {
        return;
    };
    let until = chrono::Local::now().timestamp() + A_DAY;
    let value = format!("{} {until}", info.latest);
    s.store
        .write(|db| vestra_core::write_setting(db, LATER, &value));
}

fn start(s: &mut App) {
    if s.set.update.info().is_some_and(|info| info.installable) {
        update::install(super::focus::wake_windows);
    } else {
        super::settings_system::open_page(s);
    }
}

/// Announces a new version through Windows, once for each version and by one window only.
pub(super) fn tick(s: &mut App) {
    static CLAIMED: Mutex<String> = Mutex::new(String::new());
    let Some(version) = news(s).map(|info| info.latest.clone()) else {
        return;
    };
    let Ok(mut claimed) = CLAIMED.lock() else {
        return;
    };
    if *claimed == version {
        return;
    }
    claimed.clone_from(&version);
    drop(claimed);
    if s.store.setting(TOLD).as_deref() == Some(version.as_str()) {
        return;
    }
    s.store
        .write(|db| vestra_core::write_setting(db, TOLD, &version));
    crate::tray::notify(
        &title(&version),
        t("Click here to open Vestra and update. Your work stays as it is."),
    );
}

fn title(version: &str) -> String {
    t("Vestra {version} is out").replace("{version}", version)
}

/// What the card and the row say, and what their button does, for each step of the update.
fn words(state: &State, info: &Info) -> (String, Option<&'static str>) {
    match state {
        State::Downloading(_) => (t("Downloading…").to_owned(), None),
        State::Failed(error, _) => (t(error).to_owned(), Some("Try again")),
        _ if info.installable => (
            t("Vestra closes, installs it and opens again.").to_owned(),
            Some("Update now"),
        ),
        _ => (
            t("Opens the download page in your browser").to_owned(),
            Some("Download"),
        ),
    }
}

/// The card above Settings in the sidebar.
pub fn update_card(s: &App, k: &Kit) -> Option<El> {
    let info = news(s)?;
    let (note, act) = words(&s.set.update, info);
    let failed = matches!(s.set.update, State::Failed(..));
    let mut card = ui::card(k)
        .key("update-card")
        .w_full()
        .mb(8.0)
        .padding(12.0)
        .gap(4.0)
        .child(
            text(title(&info.latest))
                .font(TextStyle::new(13.0, 600.0).lh(18.0))
                .color(k.c.text_base)
                .wrap(),
        )
        .child(
            text(note)
                .font(TextStyle::new(12.0, 400.0).lh(17.0))
                .color(if failed {
                    k.c.danger.fg
                } else {
                    k.c.text_muted
                })
                .wrap(),
        );
    if let Some(act) = act {
        card = card.child(
            row()
                .w_full()
                .pt(6.0)
                .gap(6.0)
                .center_y()
                .child(
                    btn(None, t(act), Look::Primary, true, k)
                        .key("update-now")
                        .on_press(start),
                )
                .child(
                    btn(None, t("Later"), Look::Ghost, true, k)
                        .key("update-later")
                        .on_press(later),
                )
                .child(spacer()),
        );
    }
    Some(card)
}

/// The row on top of the Notch's Today list.
pub(super) fn notch_row(s: &App) -> Option<El> {
    use super::notch::{button, ink, title_of, tool};
    let info = news(s)?;
    let (note, act) = words(&s.set.update, info);
    let said = match act {
        Some("Try again") | None => note,
        _ => title(&info.latest),
    };
    let mut line = row()
        .w_full()
        .h(30.0)
        .gap(10.0)
        .center_y()
        .child(icon(&ui::DOWNLOAD, 15.0).color(ink(0.8)))
        .child(title_of(&said));
    if let Some(act) = act {
        line = line
            .child(
                button(None, t(act), true)
                    .h(24.0)
                    .px(10.0)
                    .key("notch-update-now")
                    .on_press(start),
            )
            .child(
                tool(&ui::CLOSE, t("Later").to_owned())
                    .key("notch-update-later")
                    .on_press(later),
            );
    }
    Some(col().w_full().child(line.key("notch-update")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn later_is_kept_for_that_version_and_that_day_only() {
        assert!(put_off(Some("0.8.40 200"), "0.8.40", 199));
        assert!(!put_off(Some("0.8.40 200"), "0.8.40", 200));
        assert!(!put_off(Some("0.8.40 200"), "0.8.41", 100));
        assert!(!put_off(Some("0.8.40"), "0.8.40", 100));
        assert!(!put_off(None, "0.8.40", 100));
    }
}
