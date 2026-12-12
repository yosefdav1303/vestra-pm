//! The Notch's Messages tab: Windows toast notifications mirrored into the panel —
//! newest first, grouped by nothing, honest about access. A click opens the source app,
//! the X dismisses the toast in Windows itself.

use chrono::{Local, TimeZone};
use rune::{Color, El, col, el, icon, row, text};
use rune_kit::Kit;

use super::notch::{INK, face, ink};
use crate::App;
use crate::i18n::t;
use crate::ui;

/// The brand hue of the sender, like the toast itself carries.
pub(super) fn brand(app: &str) -> &'static str {
    match app {
        "whatsapp" => "#25D366",
        "telegram" => "#229ED9",
        "discord" => "#5865F2",
        "outlook" => "#0f6cbd",
        _ => "#b8c0cc",
    }
}

fn clock(at: i64) -> String {
    let Some(when) = Local.timestamp_millis_opt(at).single() else {
        return String::new();
    };
    let now = Local::now();
    if when.date_naive() == now.date_naive() {
        when.format("%H:%M").to_string()
    } else {
        when.format("%-d %b").to_string()
    }
}

fn card(item: &crate::notif::Notif) -> El {
    let accent = ui::rgb(brand(&item.app));
    let app_id = item.app_id.clone();
    let id = item.id;
    let mut title_row = row()
        .w_full()
        .gap(6.0)
        .center_y()
        .child(el().size(7.0, 7.0).radius(3.5).fill(accent))
        .child(
            text(item.app_name.clone())
                .font(face(9.5, 650.0))
                .color(accent),
        )
        .child(el().grow(1.0))
        .child(
            text(clock(item.at))
                .font(face(9.0, 500.0))
                .color(ink(0.4)),
        );
    title_row = title_row.child(
        text("×")
            .font(face(12.0, 600.0))
            .color(ink(0.45))
            .role("button")
            .label(t("Dismiss"))
            .on_press(move |_s: &mut App| crate::notif::dismiss(id))
            .key(format!("notif-x-{id}")),
    );
    let mut card = col()
        .w_full()
        .gap(2.0)
        .px(9.0)
        .py(7.0)
        .radius(10.0)
        .fill(ink(0.04))
        .border(1.0, ink(0.08))
        .child(title_row)
        .child(
            text(item.title.clone())
                .font(face(11.0, 650.0))
                .color(ui::rgb(INK))
                .truncate(),
        );
    if !item.body.is_empty() {
        card = card.child(
            text(item.body.clone())
                .font(face(10.0, 450.0))
                .color(ink(0.6))
                .truncate(),
        );
    }
    card.role("button")
        .label(format!("{} — {}", item.app_name, item.title))
        .on_press(move |_s: &mut App| crate::notif::open_app(app_id.clone()))
        .key(format!("notif-{id}"))
}

fn cta(label: &str, note: &str, button: &str) -> El {
    let mut page = col()
        .w_full()
        .grow(1.0)
        .center()
        .gap(10.0)
        .child(
            icon(&ui::BELL, 22.0).color(ink(0.35)),
        )
        .child(
            text(t(label))
                .font(face(12.0, 650.0))
                .color(ui::rgb(INK)),
        )
        .child(
            text(t(note))
                .font(face(10.0, 500.0))
                .color(ink(0.5))
                .wrap()
                .align(rune::Align::Center),
        );
    // Opening Windows settings only makes sense where those settings exist.
    if button.is_empty() {
        return page;
    }
    page.child(
            row()
                .h(28.0)
                .px(12.0)
                .center()
                .radius(8.0)
                .fill(ink(0.1))
                .border(1.0, ink(0.15))
                .child(
                    text(t(button))
                        .font(face(10.5, 600.0))
                        .color(ui::rgb(INK)),
                )
                .role("button")
                .label(t(button))
                .on_press(|_s: &mut App| crate::notif::open_settings())
                .key("notif-open-settings"),
        )
}

pub fn messages_tab(s: &App, _k: &Kit, _accent: Color) -> El {
    let access = crate::notif::access();
    if access == "denied" {
        return cta(
            "Notifications need your yes",
            "Windows keeps the choice: allow Vestra in its notification settings and messages start flowing in.",
            "Open Windows settings",
        );
    }
    if access != "allowed" {
        return cta(
            "Only Windows can mirror notifications",
            "This tab listens to Windows toasts; on this system there is nothing to hear.",
            "",
        );
    }
    let items = crate::notif::items();
    if items.is_empty() {
        return col()
            .w_full()
            .grow(1.0)
            .center()
            .gap(8.0)
            .child(icon(&ui::BELL, 22.0).color(ink(0.35)))
            .child(
                text(t("No notifications right now"))
                    .font(face(11.5, 600.0))
                    .color(ink(0.55)),
            )
            .child(
                text(t("New toasts from WhatsApp, Outlook, Discord and friends land here."))
                    .font(face(10.0, 500.0))
                    .color(ink(0.4))
                    .wrap()
                    .align(rune::Align::Center),
            );
    }
    let mut list = col().w_full().gap(6.0);
    for item in &items {
        list = list.child(card(item));
    }
    el()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(rune::ScrollSpec::default())
        .child(list)
        .key("notch-msg-scroll")
}

#[cfg(test)]
#[path = "notch_msg_tests.rs"]
mod tests;
