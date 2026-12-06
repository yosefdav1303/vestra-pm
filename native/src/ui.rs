//! Small pieces every page shares.

use chrono::{Local, NaiveDate, TimeZone};
use rune::{Color, El, Family, Icon, TextStyle, col, el, row, text};
use rune_kit::Kit;
use vestra_core::Task;

use crate::i18n::t;

pub fn rgb(value: &str) -> Color {
    rune::color::hex(value).unwrap_or(Color::WHITE)
}

pub const STATUSES: [&str; 4] = ["todo", "in_progress", "blocked", "done"];
pub const PRIORITIES: [&str; 4] = ["low", "medium", "high", "urgent"];

pub fn is_open(task: &Task) -> bool {
    !matches!(task.status.as_str(), "done" | "cancelled")
}

pub fn status_label(status: &str) -> &'static str {
    match status {
        "in_progress" => t("In progress"),
        "blocked" => t("Blocked"),
        "done" => t("Done"),
        "cancelled" => t("Archived"),
        _ => t("To do"),
    }
}

pub fn priority_label(priority: &str) -> &'static str {
    match priority {
        "low" => t("Low"),
        "high" => t("High"),
        "urgent" => t("Urgent"),
        _ => t("Medium"),
    }
}

pub fn status_color(status: &str, k: &Kit) -> Color {
    match status {
        "done" => k.c.success.fg,
        "blocked" => k.c.danger.fg,
        "in_progress" => k.c.warning.fg,
        _ => k.c.icon_faint,
    }
}

pub fn day_of(timestamp: i64) -> Option<NaiveDate> {
    Local
        .timestamp_opt(timestamp, 0)
        .single()
        .map(|moment| moment.date_naive())
}

/// Noon local time, so a daylight-saving shift never moves a due date to the day before.
pub fn noon(day: NaiveDate) -> Option<i64> {
    Local
        .from_local_datetime(&day.and_hms_opt(12, 0, 0)?)
        .earliest()
        .map(|moment| moment.timestamp())
}

pub fn today() -> NaiveDate {
    Local::now().date_naive()
}

/// The heading face: Manrope, as `--display` in the desktop app.
pub fn display(size: f32, weight: f32) -> TextStyle {
    TextStyle {
        family: Family::Named("Manrope"),
        tracking: -0.01 * size,
        ..TextStyle::new(size, weight).lh(size * 1.25)
    }
}

/// A card's title with its count in a chip.
pub fn heading(title: &str, count: usize, k: &Kit) -> El {
    row()
        .gap(8.0)
        .center_y()
        .child(
            text(title.to_owned())
                .font(display(14.0, 800.0))
                .color(k.c.text_base),
        )
        .child(
            row()
                .h(19.0)
                .px(7.0)
                .center()
                .radius(9.5)
                .fill(k.c.layer_02)
                .child(
                    text(count.to_string())
                        .font(TextStyle::new(10.5, 650.0))
                        .color(k.c.text_muted),
                ),
        )
}

/// A group label: small, bold, spaced capitals.
pub fn eyebrow(words: &str, k: &Kit) -> El {
    text(words.to_uppercase())
        .font(TextStyle {
            tracking: 1.0,
            ..TextStyle::new(10.0, 700.0)
        })
        .color(k.c.text_faint)
}

pub fn muted(message: impl Into<String>, k: &Kit) -> El {
    text(message.into()).font(k.ty.ui).color(k.c.text_muted)
}

pub fn label(message: impl Into<String>, k: &Kit) -> El {
    text(message.into()).font(k.ty.small).color(k.c.text_faint)
}

pub fn card(k: &Kit) -> El {
    col()
        .radius(12.0)
        .fill(k.c.layer_01)
        .border(1.0, k.c.border_muted)
}

pub fn bar(done: usize, total: usize, k: &Kit) -> El {
    let share = if total == 0 {
        0.0
    } else {
        done as f32 / total as f32
    };
    row()
        .w_full()
        .h(4.0)
        .radius(2.0)
        .fill(k.c.border_muted)
        .child(
            el().h(4.0)
                .radius(2.0)
                .fill(k.c.success.fg)
                .grow(share.max(0.0001)),
        )
        .child(el().h(4.0).grow((1.0 - share).max(0.0001)))
}

macro_rules! icon {
    ($ident:ident, $name:literal, $body:literal) => {
        pub static $ident: Icon = Icon {
            name: $name,
            view: 24.0,
            body: $body,
        };
    };
}

icon!(
    HOME,
    "vestra-house",
    r#"<path d="M15 21v-8a1 1 0 0 0-1-1h-4a1 1 0 0 0-1 1v8" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M3 10a2 2 0 0 1 .709-1.528l7-6a2 2 0 0 1 2.582 0l7 6A2 2 0 0 1 21 10v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    SEARCH,
    "vestra-search",
    r#"<path d="m21 21-4.34-4.34" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><circle cx="11" cy="11" r="8" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    TEMPLATES,
    "vestra-layout-template",
    r#"<rect width="18" height="7" x="3" y="3" rx="1" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><rect width="9" height="7" x="3" y="14" rx="1" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><rect width="5" height="7" x="16" y="14" rx="1" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    TODAY,
    "vestra-sun",
    r#"<circle cx="12" cy="12" r="4" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M12 2v2" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M12 20v2" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="m4.93 4.93 1.41 1.41" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="m17.66 17.66 1.41 1.41" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M2 12h2" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M20 12h2" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="m6.34 17.66-1.41 1.41" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="m19.07 4.93-1.41 1.41" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    TASKS,
    "vestra-table-2",
    r#"<path d="M3 9h18" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M9 3v18" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><rect x="3" y="3" width="18" height="18" rx="2" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    SCRUM,
    "vestra-square-kanban",
    r#"<rect width="18" height="18" x="3" y="3" rx="2" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M8 7v7" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M12 7v4" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M16 7v9" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    PROJECTS,
    "vestra-briefcase",
    r#"<path d="M16 20V4a2 2 0 0 0-2-2h-4a2 2 0 0 0-2 2v16" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><rect width="20" height="14" x="2" y="6" rx="2" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    CALENDAR,
    "vestra-calendar-days",
    r#"<path d="M8 2v3" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M16 2v3" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><rect x="3" y="3" width="18" height="18" rx="2" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M3 9h18" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M8 13h.01" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M12 13h.01" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M16 13h.01" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M8 17h.01" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M12 17h.01" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M16 17h.01" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    FOCUS,
    "vestra-timer",
    r#"<line x1="10" x2="14" y1="2" y2="2" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><line x1="12" x2="15" y1="14" y2="11" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><circle cx="12" cy="14" r="8" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    SETTINGS,
    "vestra-settings-2",
    r#"<path d="M14 17H5" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M19 7h-9" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><circle cx="17" cy="17" r="3" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><circle cx="7" cy="7" r="3" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    NOTES,
    "vestra-file-text",
    r#"<path d="M6 22a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h8a2.4 2.4 0 0 1 1.704.706l3.588 3.588A2.4 2.4 0 0 1 20 8v12a2 2 0 0 1-2 2z" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M14 2v5a1 1 0 0 0 1 1h5" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M10 9H8" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M16 13H8" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M16 17H8" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    FILES,
    "vestra-folder-open",
    r#"<path d="m6 14 1.5-2.9A2 2 0 0 1 9.24 10H20a2 2 0 0 1 1.94 2.5l-1.54 6a2 2 0 0 1-1.95 1.5H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h3.9a2 2 0 0 1 1.69.9l.81 1.2a2 2 0 0 0 1.67.9H18a2 2 0 0 1 2 2v2" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    ARCHIVE,
    "vestra-archive",
    r#"<rect width="20" height="5" x="2" y="3" rx="1" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M4 8v11a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M10 12h4" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    ASSISTANT,
    "vestra-sparkles",
    r#"<path d="M11.017 2.814a1 1 0 0 1 1.966 0l1.051 5.558a2 2 0 0 0 1.594 1.594l5.558 1.051a1 1 0 0 1 0 1.966l-5.558 1.051a2 2 0 0 0-1.594 1.594l-1.051 5.558a1 1 0 0 1-1.966 0l-1.051-5.558a2 2 0 0 0-1.594-1.594l-5.558-1.051a1 1 0 0 1 0-1.966l5.558-1.051a2 2 0 0 0 1.594-1.594z" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M20 2v4" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M22 4h-4" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><circle cx="4" cy="20" r="2" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    CANVAS,
    "vestra-shapes",
    r#"<path d="M8.3 10a.7.7 0 0 1-.626-1.079L11.4 3a.7.7 0 0 1 1.198-.043L16.3 8.9a.7.7 0 0 1-.572 1.1Z" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><rect x="3" y="14" width="7" height="7" rx="1" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><circle cx="17.5" cy="17.5" r="3.5" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    PLUS,
    "vestra-plus",
    r#"<path d="M5 12h14" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M12 5v14" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    PLAY,
    "vestra-play",
    r#"<path d="M5 5a2 2 0 0 1 3.008-1.728l11.997 6.998a2 2 0 0 1 .003 3.458l-12 7A2 2 0 0 1 5 19z" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    CHEVRON_UP,
    "vestra-chevron-up",
    r#"<path d="m18 15-6-6-6 6" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    SUN,
    "vestra-sun",
    r#"<circle cx="12" cy="12" r="4" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M12 2v2" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M12 20v2" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="m4.93 4.93 1.41 1.41" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="m17.66 17.66 1.41 1.41" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M2 12h2" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M20 12h2" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="m6.34 17.66-1.41 1.41" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="m19.07 4.93-1.41 1.41" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    TIMER,
    "vestra-timer",
    r#"<line x1="10" x2="14" y1="2" y2="2" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><line x1="12" x2="15" y1="14" y2="11" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><circle cx="12" cy="14" r="8" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    MUSIC,
    "vestra-music-4",
    r#"<path d="M21 16V3a1 1 0 0 0-1.28-.96l-10 2.917a1 1 0 0 0-.72.96V19" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M21 6 9 9.5" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><circle cx="18" cy="16" r="3" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><circle cx="6" cy="19" r="3" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    BELL,
    "vestra-bell",
    r#"<path d="M10.268 21a2 2 0 0 0 3.464 0" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M3.262 15.326A1 1 0 0 0 4 17h16a1 1 0 0 0 .74-1.673C19.41 13.956 18 12.499 18 8A6 6 0 0 0 6 8c0 4.499-1.411 5.956-2.738 7.326" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    GAUGE,
    "vestra-gauge",
    r#"<path d="m12 14 4-4" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M3.34 19a10 10 0 1 1 17.32 0" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    SKIP,
    "vestra-skip-forward",
    r#"<path d="M21 4v16" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M6.029 4.285A2 2 0 0 0 3 6v12a2 2 0 0 0 3.029 1.715l9.997-5.998a2 2 0 0 0 .003-3.432z" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    RESET,
    "vestra-rotate-ccw",
    r#"<path d="M3 12a9 9 0 1 0 9-9 9.75 9.75 0 0 0-6.74 2.74L3 8" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M3 3v5h5" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    CHECK,
    "vestra-check",
    r#"<path d="M20 6 9 17l-5-5" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    BATTERY,
    "vestra-battery",
    r#"<path d="M 22 14 L 22 10" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><rect x="2" y="6" width="16" height="12" rx="2" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    POWER,
    "vestra-plug",
    r#"<path d="M12 22v-5" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M15 8V2" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M17 8a1 1 0 0 1 1 1v4a4 4 0 0 1-4 4h-4a4 4 0 0 1-4-4V9a1 1 0 0 1 1-1z" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M9 8V2" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    AUDIO,
    "vestra-headphones",
    r#"<path d="M3 14h3a2 2 0 0 1 2 2v3a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-7a9 9 0 0 1 18 0v7a2 2 0 0 1-2 2h-1a2 2 0 0 1-2-2v-3a2 2 0 0 1 2-2h3" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    CLOUD,
    "vestra-cloud-sun",
    r#"<path d="M12 2v2" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="m4.93 4.93 1.41 1.41" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M20 12h2" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="m19.07 4.93-1.41 1.41" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M15.947 12.65a4 4 0 0 0-5.925-4.128" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M13 22H7a5 5 0 1 1 4.9-6H13a3 3 0 0 1 0 6Z" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    MOON,
    "vestra-moon",
    r#"<path d="M20.985 12.486a9 9 0 1 1-9.473-9.472c.405-.022.617.46.402.803a6 6 0 0 0 8.268 8.268c.344-.215.825-.004.803.401" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    TRASH,
    "vestra-trash-2",
    r#"<path d="M10 11v6" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M14 11v6" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M3 6h18" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M8 6V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    PANEL,
    "vestra-panel-left-close",
    r#"<rect width="18" height="18" x="3" y="3" rx="2" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M9 3v18" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="m16 15-3-3 3-3" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    CHEVRONS,
    "vestra-chevrons-up-down",
    r#"<path d="m7 15 5 5 5-5" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="m7 9 5-5 5 5" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    MONITOR,
    "vestra-monitor-play",
    r#"<path d="M15.033 9.44a.647.647 0 0 1 0 1.12l-4.065 2.352a.645.645 0 0 1-.968-.56V7.648a.645.645 0 0 1 .967-.56z" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M12 17v4" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M8 21h8" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><rect x="2" y="3" width="20" height="14" rx="2" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    SQUARE_CHECK,
    "vestra-square-check",
    r#"<rect width="18" height="18" x="3" y="3" rx="2" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="m16 9-5.5 5.5L8 12" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    WINDOW,
    "vestra-app-window",
    r#"<rect x="2" y="4" width="20" height="16" rx="2" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M10 4v4" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M2 8h20" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M6 4v4" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    IMAGE,
    "vestra-image",
    r#"<rect width="18" height="18" x="3" y="3" rx="2" ry="2" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><circle cx="9" cy="9" r="2" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="m21 15-3.086-3.086a2 2 0 0 0-2.828 0L6 21" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    MINIMIZE,
    "vestra-minus",
    r#"<path d="M5 12h14" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    MAXIMIZE,
    "vestra-square",
    r#"<rect width="18" height="18" x="3" y="3" rx="2" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    CLOSE,
    "vestra-x",
    r#"<path d="M18 6 6 18" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="m6 6 12 12" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    CALENDAR_PLAIN,
    "vestra-calendar",
    r#"<path d="M8 2v3" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M16 2v3" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><rect x="3" y="3" width="18" height="18" rx="2" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M3 9h18" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    MARK,
    "vestra-mark",
    r#"<path d="M3.5 4.5H9.3L12.9 14.2L17.6 2.5H20.5L13.4 19.5H9.6Z" fill="currentColor"/>"#
);
