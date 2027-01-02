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
        // Keep the existing desktop Stop audit independent of a fixture
        // database failure; the shared atomic fence has already advanced.
        if crate::bots::local_fixture::has_live() {
            s.store.write(|db|crate::bots::local_fixture::poll(db,&root));
        }
    }
    super::focus::wake_windows();
}
pub(super) fn poll(s: &mut App, tx: &mut Tx) -> bool {
    let fixture_changed = super::local_fixture_ui::poll(s, tx);
    if !control::supported() {
        return fixture_changed;
    }
    let Some(root) = s.store.root.clone() else {
        return fixture_changed;
    };
    let Some(wait) = control::next_check(&root) else {
        return fixture_changed;
    };
    if !wait.is_zero() {
        tx.wake_after(wait);
        return fixture_changed;
    }
    s.store.write(|db| control::recover(db, &root)).is_some() || fixture_changed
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
// The emergency action belongs in the fixed profile footer, not the scrolling settings.
pub(super) fn profile_stop(s: &App, k: &Kit) -> Option<El> {
    if !control::supported() || !s.store.read(|db| control::enabled(db, s.bot_ui.active)).unwrap_or(false) {
        return None;
    }
    Some(btn(None, t("Emergency stop"), Look::Danger, true, k)
        .key("bot-control-stop").press_on_down().on_press(stop))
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
        .child(bot_view::hint(t("Safety beta: only the synthetic lab is available. No user apps or browser. Each action needs a fresh physical Accept in Notch."),k));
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
        let pending=s.store.root.as_deref().is_some_and(|root|control::reviews(root).iter().any(|review|review.bot()==bot));
        if s.bot_ui.profile_advanced || running || pending {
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
        }
        card=card.child(bot_view::hint(t("Stop the next action from Notch or Ctrl+Alt+Esc. A completed external action cannot be undone."),k));
    }
    let audit = s
        .store
        .read(|db| control::recent(db, bot))
        .unwrap_or_default();
    if !s.bot_ui.profile_advanced {
        if let Some(line)=audit.iter().next(){card=card.child(bot_view::hint(&format!("{} · {}",line.state,line.reason),k));}
    } else {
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
    }
    Some(card.children(super::local_fixture_ui::profile(s, k)))
}
pub(super) fn notch_stop(s: &App) -> Option<El> {
    if !control::supported() {
        return None;
    }
    let active = s
        .store
        .read(|db| Ok(control::any_enabled(db) || crate::bots::local_fixture::any_enabled(db)))
        .unwrap_or(false)
        || s.store
            .root
            .as_deref()
            .is_some_and(|root| !control::reviews(root).is_empty() || crate::bots::local_fixture::active_for(root));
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
            .child(text(t("Only the approved synthetic fixture is being controlled. Stop or take over in its window.")).font(notch::face(12.0,500.0)).color(notch::ink(0.92)).wrap())
            .child(notch::button(None,t("Stop"),false).key("notch-fixture-active-stop").label(t("Emergency stop computer control")).on_press(stop)));
    }
    let Some(review) = control::reviews(s.store.root.as_deref()?).into_iter().next() else {
        return super::local_fixture_ui::notch_review(s);
    };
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
