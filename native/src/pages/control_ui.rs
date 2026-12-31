//! UI for the #311 control safety foundation. No production actuator connected.
use super::{
    bot_view, notch,
    parts::{Look, btn},
};
use crate::{App, bots::control, i18n::t};
use rune::{El, Tx, col, row, text};
use rune_kit::Kit;

fn write_error(s: &mut App, message: &str) {
    s.bot_ui.error = Some(t(message).into());
}
fn toggle(s: &mut App, bot: i64, on: bool) {
    if s.bot_ui.active != bot {
        return;
    }
    let Some(root) = s.store.root.clone() else {
        return write_error(s, "Control workspace is unavailable.");
    };
    if s.store
        .write(|db| {
            control::set_enabled(db, bot, on)?;
            control::recover(db, &root)
        })
        .is_some()
    {
        s.bot_ui.error = None;
        super::focus::wake_windows();
    }
}
pub(super) fn stop(s: &mut App) {
    // This fence is immediate, even if the workspace cannot be written.
    control::stop_now();
    if let Some(root) = s.store.root.clone() {
        s.store.write(|db| {
            control::recover(db, &root)?;
            control::record_physical_stop(db, &root)
        });
    }
    super::focus::wake_windows();
}
pub(super) fn poll(s: &mut App, tx: &mut Tx) -> bool {
    if !control::supported() {
        return false;
    }
    let Some(root) = s.store.root.clone() else {
        return false;
    };
    let Some(wait) = control::next_check(&root) else {
        return false;
    };
    if !wait.is_zero() {
        tx.wake_after(wait);
        return false;
    }
    s.store.write(|db| control::recover(db, &root)).is_some()
}
fn lab_propose(s: &mut App, which: control::LabAction) {
    let Some(root) = s.store.root.clone() else {
        return write_error(s, "Control workspace is unavailable.");
    };
    let Some(chat) = s.chat.current else {
        return write_error(s, "Select a saved chat to review a synthetic lab action.");
    };
    if s.chat.history_locked {
        return write_error(s, "Select a saved chat to review a synthetic lab action.");
    }
    let bot = s.bot_ui.active;
    super::assistant::save_chats(s);
    if s.store
        .write(|db| control::fixture_propose(db, &root, bot, chat, which))
        .is_some()
    {
        s.bot_ui.error = None;
        super::focus::wake_windows();
    }
}
pub(super) fn profile(s: &App, k: &Kit) -> Option<El> {
    if !control::supported() {
        return None;
    }
    let bot = s.bot_ui.active;
    let enabled = s
        .store
        .read(|db| control::enabled(db, bot))
        .unwrap_or(false);
    let eligible = bot_view::active(s).is_some_and(|b| b.project.is_none());
    let mut card=col().w_full().gap(8.0)
        .child(bot_view::label(t("Computer Control Beta"),k))
        .child(bot_view::hint(t("Safety beta: only synthetic window and browser labs. No user apps or external sites. Each action needs fresh physical Accept in Notch."),k));
    if eligible {
        let key = if enabled {
            "bot-control-disable"
        } else {
            "bot-control-enable"
        };
        let title = if enabled {
            t("Disable computer control")
        } else {
            t("Enable control safety beta")
        };
        card = card.child(
            btn(
                None,
                title,
                if enabled { Look::Danger } else { Look::Outline },
                true,
                k,
            )
            .key(key)
            .on_press(move |s: &mut App| toggle(s, bot, !enabled)),
        );
    } else {
        card = card.child(bot_view::hint(
            t("Computer control is unavailable for project-limited bots."),
            k,
        ));
    }
    if enabled {
        let running = s
            .store
            .root
            .as_deref()
            .is_some_and(crate::control_fixture::has_worker);
        card=card.child(bot_view::label(t("Synthetic control lab"),k))
            .child(bot_view::hint(t("Only a disposable Vestra-owned test window. No real desktop data, user apps or model tools."),k));
        if running {
            for (name, key, which) in [
                (
                    "Click fixture counter",
                    "bot-fixture-click",
                    control::LabAction::Click,
                ),
                (
                    "Type fixed sample",
                    "bot-fixture-type",
                    control::LabAction::Type,
                ),
                (
                    "Capture fixture window locally",
                    "bot-fixture-capture",
                    control::LabAction::Capture,
                ),
            ] {
                card = card.child(
                    btn(None, t(name), Look::Outline, true, k)
                        .key(key)
                        .on_press(move |s: &mut App| lab_propose(s, which)),
                );
            }
        } else {
            card = card.child(
                btn(None, t("Open synthetic lab review"), Look::Outline, true, k)
                    .key("bot-fixture-launch")
                    .on_press(|s: &mut App| lab_propose(s, control::LabAction::Launch)),
            );
        }
        let browser = s
            .store
            .root
            .as_deref()
            .is_some_and(crate::control_browser_lab::has_worker);
        card=card.child(bot_view::label(t("Synthetic browser lab"),k))
            .child(bot_view::hint(t("Dedicated disposable Chromium profile, fixed local fixture only. No external sites, personal profile or model tools."),k));
        if browser {
            for (name, key, op) in [
                (
                    "Navigate fixed fixture page",
                    "bot-browser-lab-navigate",
                    control::BrowserOp::Navigate,
                ),
                (
                    "Verify fixed fixture label",
                    "bot-browser-lab-read",
                    control::BrowserOp::Read,
                ),
                (
                    "Fill fixed browser sample",
                    "bot-browser-lab-fill",
                    control::BrowserOp::Fill,
                ),
                (
                    "Click fixed browser counter",
                    "bot-browser-lab-click",
                    control::BrowserOp::Click,
                ),
            ] {
                card = card.child(
                    btn(None, t(name), Look::Outline, true, k)
                        .key(key)
                        .on_press(move |s: &mut App| {
                            lab_propose(s, control::LabAction::Browser(op))
                        }),
                );
            }
        } else {
            card = card.child(
                btn(
                    None,
                    t("Open synthetic browser review"),
                    Look::Outline,
                    !running,
                    k,
                )
                .key("bot-browser-lab-launch")
                .on_press(|s: &mut App| {
                    lab_propose(s, control::LabAction::Browser(control::BrowserOp::Launch))
                }),
            );
        }
        card=card.child(btn(None,t("Emergency stop"),Look::Danger,true,k).key("bot-control-stop").on_press(stop))
            .child(bot_view::hint(t("Stop the next action from Notch or Ctrl+Alt+Esc. A completed external action cannot be undone."),k));
    }
    let audit = s
        .store
        .read(|db| control::recent(db, bot))
        .unwrap_or_default();
    card = card.child(bot_view::label(t("Control audit (local)"), k));
    if audit.is_empty() {
        card = card.child(bot_view::hint(t("No control actions recorded."), k));
    } else {
        for line in audit {
            use chrono::TimeZone;
            let when = chrono::Local
                .timestamp_opt(line.at, 0)
                .single()
                .map(|d| d.format("%Y-%m-%d %H:%M:%S").to_string())
                .unwrap_or_default();
            card = card.child(bot_view::hint(
                &format!(
                    "{when} · {} / {} · {} · {}",
                    line.action, line.target, line.state, line.reason
                ),
                k,
            ));
        }
    }
    Some(card)
}
pub(super) fn notch_stop(s: &App) -> Option<El> {
    if !control::supported() {
        return None;
    }
    let active = s
        .store
        .read(|db| Ok(control::any_enabled(db)))
        .unwrap_or(false)
        || s.store
            .root
            .as_deref()
            .is_some_and(|root| !control::reviews(root).is_empty());
    active.then(|| {
        notch::button(None, t("Stop"), false)
            .key("notch-control-stop")
            .label(t("Emergency stop computer control"))
            .on_press(stop)
    })
}
fn decide(s: &mut App, review: &control::Review, decision: control::Decision) {
    let Some(root) = s.store.root.clone() else {
        return write_error(s, "Control workspace is unavailable.");
    };
    if control::fixture_review(review) {
        control::decide_fixture_async(root, review.clone(), decision);
        super::focus::wake_windows();
        return;
    }
    if s.store
        .write(|db| control::decide_ui(db, &root, review, decision))
        .is_none()
    {
        s.bot_ui.error = Some(
            t("The control review could not be completed; nothing will be retried automatically.")
                .into(),
        );
    }
    super::focus::wake_windows();
}
pub(super) fn notch_review(s: &App) -> Option<El> {
    if !control::supported() {
        return None;
    }
    if control::fixture_active() {
        return Some(col().w_full().h_full().gap(8.0)
            .child(notch::heading(t("Synthetic lab control active")))
            .child(text(t("Only the approved synthetic fixture is being controlled. Stop from Notch; user actions are never automatic.")).font(notch::face(12.0,500.0)).color(notch::ink(0.92)).wrap())
            .child(notch::button(None,t("Stop"),false).key("notch-fixture-active-stop").label(t("Emergency stop computer control")).on_press(stop)));
    }
    let review = control::reviews(s.store.root.as_deref()?)
        .into_iter()
        .next()?;
    let accept = review.clone();
    let reject = review.clone();
    let preview=col().w_full().gap(5.0)
        .child(notch::heading(t("Computer control: review exact action")))
        .child(text(format!("Bot #{} · Chat #{}",review.bot(),review.chat())).font(notch::face(11.0,500.0)).color(notch::ink(0.8)).wrap())
        .child(text(review.target().to_owned()).font(notch::face(12.0,650.0)).color(notch::ink(0.96)).wrap())
        .child(text(review.action().to_owned()).font(notch::face(12.0,500.0)).color(notch::ink(0.92)).wrap())
        .child(text(format!("Review {}",&review.fingerprint()[..12])).font(notch::face(10.0,400.0)).color(notch::ink(0.7)))
        .child(text(t("Only this exact action is reviewed. Synthetic lab actions cannot access user apps or the desktop.")).font(notch::face(11.0,500.0)).color(notch::ink(0.8)).wrap());
    Some(
        col()
            .w_full()
            .h_full()
            .gap(5.0)
            .child(notch::scroll(preview))
            .child(
                row()
                    .w_full()
                    .gap(8.0)
                    .child(
                        notch::button(None, t("Accept"), true)
                            .key("notch-control-accept")
                            .label(t("Accept exact computer control review"))
                            .on_press(move |s: &mut App| {
                                decide(s, &accept, control::Decision::Accept)
                            }),
                    )
                    .child(
                        notch::button(None, t("Reject"), false)
                            .key("notch-control-reject")
                            .label(t("Reject computer control review"))
                            .on_press(move |s: &mut App| {
                                decide(s, &reject, control::Decision::Reject)
                            }),
                    ),
            ),
    )
}
