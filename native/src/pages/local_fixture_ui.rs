//! Actual profile opt-in and physical Notch review for host synthetic #373.
use super::{
    bot_view, notch,
    parts::{Look, btn},
};
use crate::{App, bots::local_fixture as fixture, i18n::t};
use rune::{El, Tx, col, row, text};
use rune_kit::Kit;

fn toggle(s: &mut App, bot: i64, on: bool) {
    if s.bot_ui.active != bot {
        return;
    }
    if s.store
        .write(|db| fixture::set_enabled(db, bot, on))
        .is_some()
    {
        s.bot_ui.error = None;
    }
    super::focus::wake_windows();
}
fn propose(s: &mut App, bot: i64, kind: fixture::Kind) {
    if s.bot_ui.active != bot {
        return;
    }
    let Some(root) = s.store.root.clone() else {
        return;
    };
    if s.store
        .write(|db| fixture::propose(db, &root, bot, kind))
        .is_some()
    {
        s.bot_ui.error = None;
    }
    super::focus::wake_windows();
}
pub(super) fn poll(s: &mut App, tx: &mut Tx) -> bool {
    if !fixture::supported() || !fixture::has_live() {
        return false;
    }
    let Some(root) = s.store.root.clone() else {
        return false;
    };
    let changed = if s.store.read(|db| fixture::due(db, &root)).unwrap_or(true) {
        s.store
            .write(|db| fixture::poll(db, &root))
            .unwrap_or(false)
    } else {
        false
    };
    if fixture::has_live() {
        tx.wake_after(std::time::Duration::from_millis(80));
    }
    if changed {
        super::focus::wake_windows();
    }
    changed
}
pub(super) fn profile(s: &App, k: &Kit) -> Option<El> {
    if !fixture::supported() {
        return None;
    }
    let bot = s.bot_ui.active;
    let eligible = bot_view::active(s).is_some_and(|b| b.project.is_none());
    let enabled = s
        .store
        .read(|db| fixture::enabled(db, bot))
        .unwrap_or(false);
    let mut card=col().w_full().gap(8.)
        .child(bot_view::label(t("Local fixture execution Beta"),k))
        .child(bot_view::hint(t("Synthetic scratch only. No shell, project files, or model tools. Every action requires fresh Notch Accept."),k));
    if eligible {
        card = card.child(
            btn(
                None,
                if enabled {
                    t("Disable local fixture")
                } else {
                    t("Enable local fixture")
                },
                if enabled { Look::Danger } else { Look::Outline },
                true,
                k,
            )
            .key(if enabled {
                "bot-local-fixture-disable"
            } else {
                "bot-local-fixture-enable"
            })
            .on_press(move |s: &mut App| toggle(s, bot, !enabled)),
        );
    }
    if enabled {
        let process_available = fixture::process_available();
        if !process_available {
            card = card.child(bot_view::hint(
                t("Verified fixture worker unavailable. Patch only."),
                k,
            ));
        }
        let active=s.store.root.as_deref().is_some_and(|root|fixture::review(root).is_some_and(|r|r.bot==bot)||fixture::running(root).is_some_and(|r|r.bot==bot));
        if s.bot_ui.profile_advanced || active {
        for (kind, title, key) in [
            (
                fixture::Kind::Check,
                t("Review fixture check"),
                "bot-local-fixture-check",
            ),
            (
                fixture::Kind::Timeout,
                t("Review fixture timeout"),
                "bot-local-fixture-timeout",
            ),
            (
                fixture::Kind::Patch,
                t("Review fixture patch"),
                "bot-local-fixture-patch",
            ),
        ] {
            if kind != fixture::Kind::Patch && !process_available {
                continue;
            }
            card = card.child(
                btn(None, title, Look::Outline, true, k)
                    .key(key)
                    .on_press(move |s: &mut App| propose(s, bot, kind)),
            );
        }
    }
    }
    let audit=s.store.read(|db|fixture::recent(db,bot)).unwrap_or_default();
    if !s.bot_ui.profile_advanced {
        if let Some(a)=audit.iter().next(){card=card.child(bot_view::hint(&format!("{} · {}",a.state,a.reason),k));}
    } else {
    card = card.child(bot_view::label(t("Local fixture audit"), k));
    for a in audit {
        use chrono::TimeZone;
        let at = chrono::Local
            .timestamp_opt(a.at, 0)
            .single()
            .map(|d| d.format("%Y-%m-%d %H:%M:%S").to_string())
            .unwrap_or_default();
        card = card.child(bot_view::hint(
            &format!(
                "{at} · {} · {} · {} · exit={} {} {}",
                a.kind,
                a.state,
                a.reason,
                a.exit.map(|x| x.to_string()).unwrap_or_else(|| "n/a".into()),
                a.stdout,
                a.stderr
            ),
            k,
        ));
    }
    }
    Some(card)
}
fn decide(s: &mut App, r: &fixture::Review, yes: bool) {
    let Some(root) = s.store.root.clone() else {
        return;
    };
    if s.store
        .write(|db| fixture::decide(db, &root, r, yes))
        .is_some()
    {
        s.bot_ui.error = None;
    }
    super::focus::wake_windows();
}
pub(super) fn notch_review(s: &App) -> Option<El> {
    if !fixture::supported() {
        return None;
    }
    let root = s.store.root.as_deref()?;
    let Some(review) = fixture::review(root) else {
        let active = fixture::running(root)?;
        return Some(
            col()
                .key("local-fixture-running")
                .w_full()
                .gap(5.)
                .child(notch::heading(t("Local fixture action running")))
                .child(
                    text(format!("Bot #{} · {}", active.bot, active.kind.label()))
                        .font(notch::face(11., 500.))
                        .color(notch::ink(0.9))
                        .wrap(),
                )
                .child(
                    text(t("Accepted. Stop can cancel before completion."))
                        .font(notch::face(11., 500.))
                        .color(notch::ink(0.9))
                        .wrap(),
                ),
        );
    };
    let accept = review.clone();
    let reject = review.clone();
    let preview = col()
        .w_full()
        .gap(5.)
        .child(notch::heading(t("Review exact local fixture action")))
        .child(
            text(format!("Bot #{} · {}", review.bot, review.kind.label()))
                .font(notch::face(11., 500.))
                .color(notch::ink(0.9))
                .wrap(),
        )
        .child(
            text(review.preview())
                .key("local-fixture-exact-preview")
                .font(notch::face(11., 500.))
                .color(notch::ink(0.95))
                .wrap(),
        )
        .child(
            text(format!("Review {}", &review.digest[..12]))
                .font(notch::face(10., 400.))
                .color(notch::ink(0.7)),
        );
    Some(
        col()
            .key("local-fixture-review")
            .w_full()
            .h_full()
            .gap(5.)
            .child(notch::scroll(preview))
            .child(
                row()
                    .w_full()
                    .gap(8.)
                    .child(
                        notch::button(None, t("Accept"), true)
                            .key("notch-local-fixture-accept")
                            .label(t("Accept exact local fixture action"))
                            .on_press(move |s: &mut App| decide(s, &accept, true)),
                    )
                    .child(
                        notch::button(None, t("Reject"), false)
                            .key("notch-local-fixture-reject")
                            .label(t("Reject local fixture action"))
                            .on_press(move |s: &mut App| decide(s, &reject, false)),
                    ),
            ),
    )
}
