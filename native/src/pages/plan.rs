//! Settings.

use rune::{El, col, row, text};
use rune_kit::{Kit, SegmentedControl, Switch};

use crate::App;
use crate::i18n::{self, t};
use crate::ui;

fn setting(name: &str, detail: impl Into<String>, control: Option<El>, k: &Kit) -> El {
    let words = col()
        .grow(1.0)
        .gap(4.0)
        .child(
            text(name.to_owned())
                .font(k.ty.ui_medium)
                .color(k.c.text_base),
        )
        .child(
            text(detail.into())
                .font(k.ty.small)
                .color(k.c.text_muted)
                .wrap(),
        );
    let line = row().w_full().gap(16.0).center_y().child(words);
    ui::card(k).w_full().padding(16.0).child(match control {
        Some(control) => line.child(control),
        None => line,
    })
}

pub fn settings(s: &App, k: &Kit, body: El) -> El {
    let language = SegmentedControl::new(
        &["English", "Indonesia"],
        Some(usize::from(i18n::is_indonesian())),
    )
    .label(t("Language"))
    .on_pick(|s: &mut App, index, _| {
        let indonesian = index == 1;
        i18n::set_indonesian(indonesian);
        s.store.write(|connection| {
            vestra_core::write_setting(
                connection,
                "native.language",
                if indonesian { "id" } else { "en" },
            )
        });
    })
    .build(k);
    let backup = s.store.setting("backup.auto_enabled").as_deref() != Some("false");
    let backup_switch = Switch::new(backup)
        .label(t("Automatic backup"))
        .hide_label()
        .on_toggle(move |s: &mut App| {
            s.store.write(|connection| {
                vestra_core::write_setting(
                    connection,
                    "backup.auto_enabled",
                    if backup { "false" } else { "true" },
                )
            });
        })
        .build(k);
    let folder = s
        .store
        .root
        .as_ref()
        .map(|root| root.display().to_string())
        .unwrap_or_default();
    body.child(setting(
        t("Language"),
        "English / Indonesia",
        Some(language),
        k,
    ))
    .child(setting(
        t("Workspace folder"),
        format!(
            "{folder}\n{}",
            t("Change the folder in the Vestra desktop app. This window follows it.")
        ),
        None,
        k,
    ))
    .child(setting(
        t("Automatic backup"),
        t("Keeps a daily copy of the workspace database"),
        Some(backup_switch),
        k,
    ))
    .child(setting(
        t("About"),
        format!(
            "Vestra {}. {}",
            env!("CARGO_PKG_VERSION"),
            t("Native window drawn by Rune, no webview")
        ),
        None,
        k,
    ))
}
