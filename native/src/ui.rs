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
            view: 16.0,
            body: $body,
        };
    };
}

icon!(
    HOME,
    "vestra-home",
    r#"<path d="M2.5 7.5L8 2.75L13.5 7.5V13H9.75V9.5H6.25V13H2.5Z" stroke="currentColor" stroke-width="1.2" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    SEARCH,
    "vestra-search",
    r#"<circle cx="7" cy="7" r="4.25" stroke="currentColor" stroke-width="1.2" fill="none"/><path d="M10.25 10.25L13.5 13.5" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" fill="none"/>"#
);
icon!(
    TEMPLATES,
    "vestra-templates",
    r#"<path d="M2.5 2.5H13.5V6H2.5ZM2.5 8H7V13.5H2.5ZM9 8H13.5V13.5H9Z" stroke="currentColor" stroke-width="1.2" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    TODAY,
    "vestra-today",
    r#"<circle cx="8" cy="8" r="5.25" stroke="currentColor" stroke-width="1.2" fill="none"/><path d="M8 5V8L10 9.5" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" fill="none"/>"#
);
icon!(
    TASKS,
    "vestra-tasks",
    r#"<path d="M3 4.5L4.5 6L7 3.5M3 10.5L4.5 12L7 9.5M9.5 5H13M9.5 11H13" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    SCRUM,
    "vestra-scrum",
    r#"<path d="M3 3.5H5.5V12.5H3ZM6.75 3.5H9.25V9.5H6.75ZM10.5 3.5H13V11H10.5Z" stroke="currentColor" stroke-width="1.2" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    PROJECTS,
    "vestra-projects",
    r#"<path d="M2.5 5V12.5H13.5V5.5H8L6.5 3.5H2.5Z" stroke="currentColor" stroke-width="1.2" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    CALENDAR,
    "vestra-calendar",
    r#"<path d="M2.5 4H13.5V13H2.5ZM2.5 7H13.5M5.5 2.5V5M10.5 2.5V5" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    FOCUS,
    "vestra-focus",
    r#"<circle cx="8" cy="8" r="5.25" stroke="currentColor" stroke-width="1.2" fill="none"/><circle cx="8" cy="8" r="1.75" stroke="currentColor" stroke-width="1.2" fill="none"/>"#
);
icon!(
    SETTINGS,
    "vestra-settings",
    r#"<path d="M3 5H8M11 5H13M3 11H5M8 11H13" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" fill="none"/><circle cx="9.5" cy="5" r="1.5" stroke="currentColor" stroke-width="1.2" fill="none"/><circle cx="6.5" cy="11" r="1.5" stroke="currentColor" stroke-width="1.2" fill="none"/>"#
);
icon!(
    NOTES,
    "vestra-notes",
    r#"<path d="M4 2.5H10L12.5 5V13.5H4ZM6 7H10.5M6 9.5H10.5" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    FILES,
    "vestra-files",
    r#"<path d="M9 2.5L4.5 7A2.1 2.1 0 0 0 7.5 10L11.5 6A1.4 1.4 0 0 0 9.5 4L5.5 8" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round" fill="none" transform="translate(0 1.5)"/>"#
);
icon!(
    ARCHIVE,
    "vestra-archive",
    r#"<path d="M2.5 3.5H13.5V6H2.5ZM3.5 6V12.5H12.5V6M6.5 8.5H9.5" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    ASSISTANT,
    "vestra-assistant",
    r#"<path d="M8 2.5L9.4 6.6L13.5 8L9.4 9.4L8 13.5L6.6 9.4L2.5 8L6.6 6.6Z" stroke="currentColor" stroke-width="1.2" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    CANVAS,
    "vestra-canvas",
    r#"<path d="M2.5 3.5H8.5V8.5H2.5ZM10 9.5H13.5V12.5H10ZM8.5 6H11.75V9.5" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);

icon!(
    PLUS,
    "vestra-plus",
    r#"<path d="M8 3V13M3 8H13" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" fill="none"/>"#
);
icon!(
    PLAY,
    "vestra-play",
    r#"<path d="M5 3.25L12 8L5 12.75Z" stroke="currentColor" stroke-width="1.2" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    CHEVRON_UP,
    "vestra-chevron-up",
    r#"<path d="M4 10L8 6L12 10" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    SUN,
    "vestra-sun",
    r#"<circle cx="8" cy="8" r="2.75" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M8 1.5V3M8 13V14.5M1.5 8H3M13 8H14.5M3.4 3.4L4.45 4.45M11.55 11.55L12.6 12.6M3.4 12.6L4.45 11.55M11.55 4.45L12.6 3.4" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    TIMER,
    "vestra-timer",
    r#"<circle cx="8" cy="9" r="5" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M6.5 1.75H9.5M8 9L10 6.75" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    MUSIC,
    "vestra-music",
    r#"<path d="M6 12V3.5L13 2.25V10.75" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round" fill="none"/><circle cx="4.25" cy="12" r="1.75" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round" fill="none"/><circle cx="11.25" cy="10.75" r="1.75" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    BELL,
    "vestra-bell",
    r#"<path d="M4 6.5C4 4.3 5.8 2.5 8 2.5S12 4.3 12 6.5C12 10 13.5 11 13.5 11H2.5S4 10 4 6.5ZM6.75 13.25C7.05 13.7 7.5 14 8 14S8.95 13.7 9.25 13.25" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    GAUGE,
    "vestra-gauge",
    r#"<path d="M2.5 11.5A6 6 0 1 1 13.5 11.5M8 9.5L10.75 6" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    SKIP,
    "vestra-skip",
    r#"<path d="M4 3.25L10 8L4 12.75ZM12 3.5V12.5" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    RESET,
    "vestra-reset",
    r#"<path d="M2.75 8A5.25 5.25 0 1 0 4.5 4.1L2.75 5.75M2.75 2.75V5.75H5.75" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    CHECK,
    "vestra-check",
    r#"<path d="M3.25 8.5L6.5 11.5L12.75 4.75" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    BATTERY,
    "vestra-battery",
    r#"<rect x="1.75" y="5" width="10.5" height="6" rx="1.5" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M14.25 7V9" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    POWER,
    "vestra-power",
    r#"<path d="M6 1.75V4.5M10 1.75V4.5M4.25 4.5H11.75V7.5A3.75 3.75 0 0 1 4.25 7.5ZM8 11.25V14.25" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    AUDIO,
    "vestra-audio",
    r#"<path d="M2.5 10V8A5.5 5.5 0 0 1 13.5 8V10M2.5 10V11.5A1.25 1.25 0 0 0 5 11.5V10A1.25 1.25 0 0 0 2.5 10ZM11 10V11.5A1.25 1.25 0 0 0 13.5 11.5V10A1.25 1.25 0 0 0 11 10Z" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    CLOUD,
    "vestra-cloud",
    r#"<path d="M4.75 12.5A3 3 0 0 1 4.5 6.5A4 4 0 0 1 12 7.25A2.65 2.65 0 0 1 11.75 12.5Z" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
