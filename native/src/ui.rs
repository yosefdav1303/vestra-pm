//! Small pieces every page shares.

use chrono::{Local, NaiveDate, TimeZone};
use rune::{Color, El, Family, Icon, TextStyle, col, el, icon, row, text};
use rune_kit::Kit;
use vestra_core::Task;

use crate::i18n::t;

thread_local! {
    static THEME: std::cell::Cell<Theme> = const { std::cell::Cell::new(Theme::CLASSIC) };
}

#[derive(Clone, Copy)]
pub struct Theme {
    pub light: bool,
    pub pink: bool,
    /// The Notch and the desktop widgets keep the colours they were drawn with.
    pub classic: bool,
    /// The sidebar, the top bar and the side panels.
    pub side: Color,
    /// Inset panels, table heads and fields.
    pub sunk: Color,
}

impl Theme {
    pub const CLASSIC: Self = Self {
        light: false,
        pink: false,
        classic: true,
        side: Color::BLACK,
        sunk: Color::BLACK,
    };
}

pub fn set_theme(theme: Theme) {
    THEME.set(theme);
}

pub fn theme() -> Theme {
    THEME.get()
}

pub const PINK_DARK: &str = "#f3a9c5";
pub const PINK_LIGHT: &str = "#b52461";

fn pink_color(value: &str, light: bool) -> &str {
    let (dark, pale) = match value {
        "#e5e5e5" => (PINK_DARK, PINK_LIGHT),
        "#171717" => ("#301220", "#ffffff"),
        "#0c0e11" => ("#191319", "#fff7fa"),
        "#111112" | "#10141d" => ("#201920", "#ffffff"),
        "#171b23" | "#171d2a" => ("#402735", "#fce4ef"),
        "#fbbf24" if light => return "#8a5405",
        _ => return value,
    };
    if light { pale } else { dark }
}

/// The light theme's value for one of the classic dark surface colours.
fn light_of(value: &str) -> &str {
    match value {
        "#e5e5e5" => "#1c1c1c",
        "#171717" => "#fafafa",
        "#0c0e11" => "#f5f5f5",
        "#111112" | "#10141d" => "#fafafa",
        "#171b23" | "#171d2a" | "#1c1f26" => "#ececec",
        "#6bbfe8" => "#1f66b3",
        "#f2716b" => "#c8312f",
        "#edbe5a" => "#99660f",
        "#a78bfa" => "#6d28d9",
        "#4fcf8c" | "#4ade80" => "#0f7a43",
        other => other,
    }
}

/// The window's own value for a colour the pages name: warm paper by day, soft black by night.
fn window_of(value: &str, light: bool) -> &str {
    let (dark, pale) = match value {
        "#e5e5e5" => ("#f4f4f5", "#1e1d1a"),
        "#171717" => ("#141416", "#ffffff"),
        "#0c0e11" => ("#141416", "#fbfbf9"),
        "#111112" | "#10141d" => ("#19191c", "#ffffff"),
        "#171b23" | "#171d2a" | "#1c1f26" => ("#26262a", "#eceae6"),
        "#6bbfe8" | "#60a5fa" => ("#4aa8f0", "#2c68d6"),
        "#f2716b" | "#e5484d" => ("#f2607a", "#c33845"),
        "#edbe5a" | "#fbbf24" | "#f5a524" => ("#e3ab2e", "#995f09"),
        "#a78bfa" => ("#a892f6", "#7455dc"),
        "#4fcf8c" | "#4ade80" | "#34d399" => ("#3fc777", "#1b7c4a"),
        "#ff9f5a" => ("#ff9f5a", "#af5311"),
        // The same orange for marks and lines, where no small text sits on it.
        "#e8722a" => ("#ff9f5a", "#e8722a"),
        "#35b9cf" => ("#35b9cf", "#0e788c"),
        "#8b95a5" => ("#95959e", "#706d66"),
        other => return other,
    };
    if light { pale } else { dark }
}

pub fn rgb(value: &str) -> Color {
    let Theme {
        light,
        pink,
        classic,
        ..
    } = theme();
    let value = if pink {
        pink_color(value, light)
    } else {
        value
    };
    let value = match (classic, light) {
        (true, true) => light_of(value),
        (true, false) => value,
        (false, _) => window_of(value, light),
    };
    rune::color::hex(value).unwrap_or(Color::WHITE)
}

/// How far two colours are apart in lightness, from 1 to 21, as WCAG counts it.
pub fn contrast(a: Color, b: Color) -> f32 {
    let light = |color: Color| {
        let part = color.premul_srgb(1.0).map(|part| {
            if part <= 0.040_45 {
                part / 12.92
            } else {
                ((part + 0.055) / 1.055).powf(2.4)
            }
        });
        0.2126 * part[0] + 0.7152 * part[1] + 0.0722 * part[2]
    };
    let (a, b) = (light(a), light(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// `ink` taken just far enough toward `strong` to be read as small text on every surface.
pub fn legible(ink: Color, strong: Color, on: &[Color]) -> Color {
    (0..=20)
        .map(|step| blend(ink, strong, step as f32 / 20.0))
        .find(|ink| on.iter().all(|surface| contrast(*ink, *surface) >= 4.5))
        .unwrap_or(strong)
}

/// `share` of the way from `from` to `to`, as the eye and CSS mix them.
/// (`Color::mix` works in linear light, where a little white turns a dark surface grey.)
pub fn blend(from: Color, to: Color, share: f32) -> Color {
    let (a, b) = (from.premul_srgb(1.0), to.premul_srgb(1.0));
    let part = |at: usize| {
        ((a[at] + (b[at] - a[at]) * share) * 255.0)
            .round()
            .clamp(0.0, 255.0)
    };
    let [r, g, b] = [0, 1, 2].map(|at| part(at) as u32);
    solid(r << 16 | g << 8 | b)
}

/// The sidebar, the top bar and the side panels.
pub fn side() -> Color {
    theme().side
}

/// Inset panels, table heads and fields.
pub fn sunk(k: &Kit) -> Color {
    let theme = theme();
    if theme.classic {
        k.c.layer_02
    } else {
        theme.sunk
    }
}

pub fn active_ink(k: &Kit) -> Color {
    if theme().pink {
        k.c.bg_contrast
    } else {
        k.c.text_base
    }
}

pub const STATUSES: [&str; 5] = ["backlog", "todo", "in_progress", "review", "done"];
pub const PRIORITIES: [&str; 4] = ["low", "medium", "high", "urgent"];

pub fn is_open(task: &Task) -> bool {
    !matches!(task.status.as_str(), "done" | "cancelled")
}

pub fn status_label(status: &str) -> &'static str {
    t(status_name(status))
}

/// The English name, for text that is not always in the app's language.
pub fn status_name(status: &str) -> &'static str {
    match status {
        "backlog" => "Backlog",
        "in_progress" => "In progress",
        "review" => "Review",
        "done" => "Done",
        "cancelled" => "Archived",
        _ => "To do",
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
    // Manrope runs light: the window's headings need the next weight up to hold their line.
    let weight = if theme().classic {
        weight
    } else {
        weight.max(600.0)
    };
    TextStyle {
        family: Family::Named("Manrope"),
        tracking: -0.01 * size,
        ..TextStyle::new(size, weight).lh(size * 1.25)
    }
}

/// A group label: small and quiet, in sentence case.
pub fn eyebrow(words: &str, k: &Kit) -> El {
    if theme().classic {
        return text(words.to_uppercase())
            .font(TextStyle {
                tracking: 1.0,
                ..TextStyle::new(10.0, 700.0)
            })
            .color(k.c.text_faint);
    }
    text(words.to_owned())
        .font(TextStyle::new(12.0, 500.0).lh(16.0))
        .color(k.c.text_faint)
}

pub fn muted(message: impl Into<String>, k: &Kit) -> El {
    text(message.into()).font(k.ty.ui).color(k.c.text_muted)
}

pub fn label(message: impl Into<String>, k: &Kit) -> El {
    text(message.into()).font(k.ty.small).color(k.c.text_faint)
}

pub fn card(k: &Kit) -> El {
    if theme().classic {
        return col()
            .radius(12.0)
            .fill(k.c.layer_01)
            .border(1.0, k.c.border_muted);
    }
    col().radius(14.0).surface(k)
}

pub fn bar(done: usize, total: usize, k: &Kit) -> El {
    meter(done, total, k.c.success.fg, k)
}

/// A plain progress bar in `tone`.
pub fn meter(done: usize, total: usize, tone: Color, k: &Kit) -> El {
    let share = if total == 0 {
        0.0
    } else {
        (done as f32 / total as f32).min(1.0)
    };
    let track = if theme().classic {
        k.c.border_muted
    } else {
        k.c.layer_02
    };
    row()
        .w_full()
        .h(4.0)
        .radius(2.0)
        .fill(track)
        .child(el().h(4.0).radius(2.0).fill(tone).grow(share.max(0.0001)))
        .child(el().h(4.0).grow((1.0 - share).max(0.0001)))
}

/// Finishes shared by the window's cards, buttons and floating bars.
pub trait Finish {
    /// A card: its fill, a hairline and, by day, a light shadow.
    fn surface(self, k: &Kit) -> Self;
    /// An outlined button.
    fn raised(self, k: &Kit) -> Self;
    /// A bar or a menu that floats over the page.
    fn floating(self, k: &Kit) -> Self;
}

impl Finish for El {
    fn surface(self, k: &Kit) -> Self {
        let card = self.fill(k.c.layer_01).border(1.0, k.c.border_muted);
        if theme().light {
            card.shadow(1.0, 2.0, Color::BLACK.alpha(0.05))
        } else {
            card
        }
    }

    fn raised(self, k: &Kit) -> Self {
        let Theme { light, classic, .. } = theme();
        if classic {
            return self
                .border(1.0, k.c.text_base.alpha(0.16))
                .hover_fill(k.c.hover);
        }
        let item = self.border(1.0, k.c.border_base);
        if light {
            item.fill(k.c.layer_01)
                .hover_fill(sunk(k))
                .shadow(1.0, 1.0, Color::BLACK.alpha(0.04))
        } else {
            item.fill(k.c.layer_02)
                .hover_fill(blend(k.c.layer_02, k.c.text_base, 0.06))
        }
    }

    fn floating(self, k: &Kit) -> Self {
        let alpha = if theme().light { 0.12 } else { 0.45 };
        self.fill(k.c.layer_01).border(1.0, k.c.border_base).shadow(
            8.0,
            24.0,
            Color::BLACK.alpha(alpha),
        )
    }
}

/// The colour a task's status wears everywhere.
pub fn status_tone(status: &str) -> Color {
    rgb(match status {
        "todo" => "#6bbfe8",
        "in_progress" => "#ff9f5a",
        "review" => "#a78bfa",
        "done" => "#4fcf8c",
        _ => "#8b95a5",
    })
}

pub fn status_icon(status: &str) -> &'static Icon {
    match status {
        "todo" => &STATUS_TODO,
        "in_progress" => &STATUS_PROGRESS,
        "review" => &STATUS_REVIEW,
        "done" => &STATUS_DONE,
        _ => &STATUS_BACKLOG,
    }
}

/// The colour a task's priority wears everywhere; `None` stays grey.
pub fn priority_tone(priority: &str) -> Option<Color> {
    Some(rgb(match priority {
        "urgent" => "#f2716b",
        "high" => "#ff9f5a",
        "low" => return None,
        _ => "#6bbfe8",
    }))
}

/// A pastel pill, the one place a word gets a colour. `None` is the grey one.
pub fn pill(words: impl Into<String>, tone: Option<Color>, k: &Kit) -> El {
    pill_with(None, words, tone, k)
}

pub fn pill_with(
    glyph: Option<&'static Icon>,
    words: impl Into<String>,
    tone: Option<Color>,
    k: &Kit,
) -> El {
    let share = if theme().light { 0.10 } else { 0.16 };
    let ink = tone.unwrap_or(k.c.text_muted);
    let mut item = row()
        .h(22.0)
        .px(8.0)
        .gap(6.0)
        .center()
        .radius(11.0)
        .fill(tone.map_or(k.c.layer_02, |tone| tone.alpha(share)));
    if let Some(glyph) = glyph {
        item = item.child(icon(glyph, 14.0).color(ink));
    }
    item.child(
        text(words.into())
            .font(TextStyle::new(12.0, 500.0).lh(16.0))
            .color(ink),
    )
}

/// A small solid tile with a white glyph: projects, kinds of note, files.
pub fn tile(glyph: &'static Icon, tone: u32, size: f32) -> El {
    let radius = if size >= 28.0 {
        8.0
    } else if size >= 18.0 {
        6.0
    } else {
        4.0
    };
    el().size(size, size)
        .center()
        .radius(radius)
        .fill(solid(tone))
        .child(icon(glyph, if size >= 28.0 { 16.0 } else { size * 0.7 }).color(Color::WHITE))
}

pub fn solid(tone: u32) -> Color {
    rune::color::hex(&format!("#{tone:06x}")).unwrap_or(Color::WHITE)
}

/// The tile colours projects share, by day and by night: coral, teal, amber, green, violet, blue.
const TONES: [(u32, u32); 6] = [
    (0xec6a6f, 0xe2566b),
    (0x22a5bb, 0x1c93b0),
    (0xdfa02c, 0xc98a14),
    (0x5fae4f, 0x4d9f52),
    (0x8f78ea, 0x8069dc),
    (0x3f83ee, 0x3b78dc),
];
static GLYPHS: [&Icon; 6] = [
    &MARK_CARD,
    &MARK_FLAG,
    &MARK_DOC,
    &MARK_GLOBE,
    &MARK_CUBE,
    &MARK_SPARK,
];

pub fn tone(index: usize) -> u32 {
    let (pale, dark) = TONES[index % TONES.len()];
    if theme().light { pale } else { dark }
}

/// A project's colour: the one picked for it, else one of the shared six by its id.
pub fn project_tone(id: i64, picked: &str) -> u32 {
    match picked {
        "#ef6b6b" => tone(0),
        "#e5b454" => tone(2),
        "#5fd08f" => tone(3),
        "#b48cff" => tone(4),
        "#5b9dff" => tone(5),
        other => other
            .strip_prefix('#')
            .filter(|hex| hex.len() == 6)
            .and_then(|hex| u32::from_str_radix(hex, 16).ok())
            .unwrap_or_else(|| tone((id - 1).max(0) as usize)),
    }
}

/// A project's tile: its colour with its own glyph, the same on every page.
pub fn project_tile(project: &vestra_core::Project, size: f32) -> El {
    tile(
        GLYPHS[(project.id - 1).max(0) as usize % GLYPHS.len()],
        project_tone(project.id, &project.color),
        size,
    )
}

/// What stands before a task: its project's tile, or a blue tick when it has no project.
pub fn task_tile(project: Option<&vestra_core::Project>, size: f32) -> El {
    project.map_or_else(
        || tile(&SQUARE_CHECK, tone(5), size),
        |project| project_tile(project, size),
    )
}

/// A person's initial in a grey round.
pub fn avatar(name: &str, size: f32, k: &Kit) -> El {
    let initial = name.trim().chars().next().unwrap_or('?').to_uppercase();
    el().size(size, size)
        .center()
        .radius(size / 2.0)
        .fill(blend(k.c.layer_02, k.c.text_base, 0.10))
        .child(
            text(initial.to_string())
                .font(TextStyle::new((size * 0.48).max(10.0), 500.0).lh(size * 0.6))
                .color(k.c.text_base),
        )
}

/// The square tick box, without its press.
pub fn tick(done: bool, k: &Kit) -> El {
    let ink = if done {
        k.c.success.fg
    } else {
        // The outline is all there is to see of an empty box.
        k.c.text_base.alpha(if theme().light { 0.5 } else { 0.38 })
    };
    let mut item = el()
        .size(16.0, 16.0)
        .center()
        .radius(4.0)
        .border(1.5, ink);
    if done {
        let glyph = if theme().light {
            Color::WHITE
        } else {
            k.c.page
        };
        item = item
            .fill(k.c.success.fg)
            .child(icon(&CHECK, 11.0).color(glyph));
    }
    press_box(item, done, 16.0)
}

/// The press around a tick box of `size`: 24 wide, and no more room in the row than the box.
pub fn press_box(item: El, on: bool, size: f32) -> El {
    let over = (size - 24.0) / 2.0;
    el().size(24.0, 24.0)
        .mx(over)
        .my(over)
        .center()
        .radius(6.0)
        .role("checkbox")
        .checked(on)
        .focusable(true)
        .press_on_return()
        .child(item)
}

/// A key cap.
pub fn cap(words: &str, k: &Kit) -> El {
    row()
        .h(20.0)
        .px(6.0)
        .center()
        .radius(6.0)
        .fill(sunk(k))
        .border(1.0, k.c.border_muted)
        .child(
            text(words.to_owned())
                .font(TextStyle::new(11.0, 500.0).lh(14.0))
                .color(k.c.text_faint),
        )
}

/// A double frame: the card, with an inset panel inside it.
pub fn bezel(k: &Kit) -> El {
    col().padding(4.0).radius(14.0).surface(k)
}

pub fn inset(k: &Kit) -> El {
    col().radius(10.0).fill(sunk(k))
}

/// The quiet strip a table's column names sit on.
pub fn table_head(k: &Kit) -> El {
    row().w_full().h(32.0).center_y().radius(8.0).fill(sunk(k))
}

/// A card whose rows sit under a quiet strip with its name and a word about it.
pub fn group(name: &str, about: &str, ink: Color, k: &Kit) -> El {
    bezel(k).w_full().pb(0.0).child(
        table_head(k)
            .px(12.0)
            .gap(8.0)
            .child(
                text(name.to_owned())
                    .font(TextStyle::new(13.0, 500.0).lh(18.0))
                    .color(ink),
            )
            .child(
                text(about.to_owned())
                    .font(TextStyle::new(13.0, 400.0).lh(18.0))
                    .color(k.c.text_faint),
            ),
    )
}

/// A row in a group or a table; the hairline above it is left off on the first.
pub fn line(first: bool, height: f32, k: &Kit) -> El {
    let item = row()
        .w_full()
        .min_h(height)
        .px(12.0)
        .gap(12.0)
        .center_y()
        .hover_fill(k.c.hover);
    if first {
        item
    } else {
        item.border_sides([1.0, 0.0, 0.0, 0.0], k.c.border_muted)
    }
}

/// The glyph and tile colour of a kind of note.
pub fn folder_mark(folder: &str) -> (&'static Icon, u32) {
    let (glyph, pale, dark): (&'static Icon, u32, u32) = match folder {
        "Decision" | "Decisions" => (&DIAMOND, 0xdfa02c, 0xc98a14),
        "Work" => (&PROJECTS, 0x4a86ea, 0x2f7fd1),
        "Meeting" | "Meetings" => (&USERS, 0x8f78e6, 0x7a63d6),
        "Research" => (&FLASK, 0x22a5bb, 0x1c93b0),
        "Personal" => (&STAR, 0xe27ba4, 0xcf5c8a),
        "" => (&NOTES, 0xa5a299, 0x5c5c65),
        _ => (&NOTES, 0x3f83ee, 0x3b78dc),
    };
    (glyph, if theme().light { pale } else { dark })
}

/// A figure on its own card: glyph, what it is, the figure and one quiet line under it.
pub fn stat(
    glyph: &'static Icon,
    label: &str,
    value: String,
    foot: String,
    tone: Option<Color>,
    k: &Kit,
) -> El {
    let badge = el()
        .size(28.0, 28.0)
        .center()
        .radius(8.0)
        .fill(if theme().light {
            k.c.layer_01
        } else {
            k.c.layer_02
        })
        .border(1.0, k.c.border_muted)
        .child(icon(glyph, 16.0).color(k.c.text_base));
    bezel(k)
        .grow(1.0)
        .w(0.0)
        .child(
            inset(k)
                .w_full()
                .padding(12.0)
                .gap(4.0)
                .child(
                    row().w_full().gap(8.0).center_y().child(badge).child(
                        text(label.to_owned())
                            .font(TextStyle::new(13.0, 500.0).lh(18.0))
                            .color(k.c.text_muted)
                            .truncate()
                            .grow(1.0)
                            .w(0.0),
                    ),
                )
                .child(
                    el().pl(36.0)
                        .child(text(value).font(display(24.0, 500.0)).color(k.c.text_base)),
                ),
        )
        .child(
            row().w_full().h(32.0).px(12.0).center_y().child(
                text(foot)
                    .font(TextStyle::new(12.0, 500.0).lh(16.0))
                    .color(tone.unwrap_or(k.c.text_faint))
                    .truncate()
                    .w_full(),
            ),
        )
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
    BOOK,
    "vestra-book-open",
    r#"<path d="M12 5v16" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M20.001 19A2 2 0 0022 17V5a2 2 0 00-1.999-2L16 3.002A5 5 0 0012 5a5 5 0 00-4-2H4a2 2 0 00-2 2v12a2 2 0 001.999 2H8a5 5 0 014 2 5 5 0 014-2z" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    CODE,
    "vestra-code",
    r#"<path d="m7 7-5 5 5 5m10-10 5 5-5 5M14 4l-4 16" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round"/>"#
);
icon!(
    QUOTE,
    "vestra-quote",
    r#"<path d="M3 6h7v7q0 5-6 6l3-6H3zM14 6h7v7q0 5-6 6l3-6h-4z" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linejoin="round"/>"#
);
icon!(
    EYE,
    "vestra-eye",
    r#"<g fill="none" stroke="currentColor" stroke-width="1.75"><path d="M2 12Q12 -4 22 12Q12 28 2 12Z"/><circle cx="12" cy="12" r="3"/></g>"#
);
icon!(
    EYE_OFF,
    "vestra-eye-off",
    r#"<path d="M3 3L21 21M9 4.8Q16 2.8 22 12L19 16M15 19Q8 21 2 12L5 8M10 10a3 3 0 0 0 4 4" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round"/>"#
);
icon!(
    LOCK,
    "vestra-lock",
    r#"<rect width="16" height="10" x="4" y="11" rx="2" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round"/><path d="M8 11V7a4 4 0 0 1 8 0v4" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round"/>"#
);
icon!(
    LOCK_OPEN,
    "vestra-lock-open",
    r#"<rect width="16" height="10" x="4" y="11" rx="2" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round"/><path d="M8 11V7a4 4 0 0 1 7.5-2" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round"/>"#
);
icon!(
    CLOCK,
    "vestra-clock",
    r#"<g fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round"><circle cx="12" cy="12" r="9"/><path d="M12 6V12L16 14"/></g>"#
);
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
    MINUS,
    "vestra-minus",
    r#"<path d="M5 12h14" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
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
    VOLUME,
    "vestra-volume",
    r#"<path d="M3 9h4l5-4v14l-5-4H3zM16 9q3 3 0 6M19 6q6 6 0 12" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    MUTED,
    "vestra-muted",
    r#"<path d="M3 9h4l5-4v14l-5-4H3zM16 10l5 5m0-5-5 5" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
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
    PANEL_RIGHT_CLOSE,
    "vestra-panel-right-close",
    r#"<rect width="18" height="18" x="3" y="3" rx="2" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M15 3v18" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="m8 9 3 3-3 3" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    PANEL_RIGHT_OPEN,
    "vestra-panel-right-open",
    r#"<rect width="18" height="18" x="3" y="3" rx="2" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M15 3v18" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="m11 9-3 3 3 3" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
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
    ZAP,
    "vestra-zap",
    r#"<path d="M15.914 4a1.5 1.5 0 00-2.474-1.561l-9 9A1.5 1.5 0 005.5 14h4.002a.5.5 0 01.471.666L8.086 20a1.5 1.5 0 002.475 1.56l9-9A1.5 1.5 0 0018.5 10h-3.997a.5.5 0 01-.472-.667z" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    SHEET,
    "vestra-file-spreadsheet",
    r#"<path d="M6 22a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h8a2.4 2.4 0 0 1 1.704.706l3.588 3.588A2.4 2.4 0 0 1 20 8v12a2 2 0 0 1-2 2z" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M14 2v5a1 1 0 0 0 1 1h5" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M8 13h2" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M14 13h2" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M8 17h2" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M14 17h2" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    LIST,
    "vestra-list",
    r#"<path d="M3 5h.01" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M3 12h.01" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M3 19h.01" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M8 5h13" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M8 12h13" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M8 19h13" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    FILTER,
    "vestra-list-filter",
    r#"<path d="M2 5h20" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M6 12h12" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M9 19h6" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    SORT,
    "vestra-arrow-up-down",
    r#"<path d="m21 16-4 4-4-4" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M17 20V4" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="m3 8 4-4 4 4" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M7 4v16" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    DIAMOND,
    "vestra-diamond",
    r#"<path d="M2.7 10.3a2.41 2.41 0 0 0 0 3.41l7.59 7.59a2.41 2.41 0 0 0 3.41 0l7.59-7.59a2.41 2.41 0 0 0 0-3.41l-7.59-7.59a2.41 2.41 0 0 0-3.41 0Z" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    ROWS,
    "vestra-rows-3",
    r#"<rect width="18" height="18" x="3" y="3" rx="2" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M21 9H3" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M21 15H3" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    SAVE,
    "vestra-save",
    r#"<path d="M15.2 3a2 2 0 0 1 1.4.6l3.8 3.8a2 2 0 0 1 .6 1.4V19a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2z" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M17 21v-7a1 1 0 0 0-1-1H8a1 1 0 0 0-1 1v7" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M7 3v4a1 1 0 0 0 1 1h7" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    HASH,
    "vestra-hash",
    r#"<line x1="4" x2="20" y1="9" y2="9" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><line x1="4" x2="20" y1="15" y2="15" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><line x1="10" x2="8" y1="3" y2="21" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><line x1="16" x2="14" y1="3" y2="21" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    TYPE,
    "vestra-type",
    r#"<path d="M12 4v16" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M4 7V5a1 1 0 0 1 1-1h14a1 1 0 0 1 1 1v2" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M9 20h6" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    CIRCLE_DOT,
    "vestra-circle-dot",
    r#"<circle cx="12" cy="12" r="1" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><circle cx="12" cy="12" r="10" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    STATUS_BACKLOG,
    "vestra-status-backlog",
    r#"<circle cx="12" cy="12" r="9" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-dasharray="3.2 3.87"/>"#
);
icon!(
    STATUS_TODO,
    "vestra-status-todo",
    r#"<circle cx="12" cy="12" r="9" fill="none" stroke="currentColor" stroke-width="2"/>"#
);
icon!(
    STATUS_PROGRESS,
    "vestra-status-progress",
    r#"<circle cx="12" cy="12" r="9" fill="none" stroke="currentColor" stroke-width="2"/><path d="M12 6a6 6 0 0 1 0 12Z" fill="currentColor"/>"#
);
icon!(
    STATUS_REVIEW,
    "vestra-status-review",
    r#"<circle cx="12" cy="12" r="9" fill="none" stroke="currentColor" stroke-width="2"/><path d="M12 6a6 6 0 1 1-6 6h6Z" fill="currentColor"/>"#
);
icon!(
    STATUS_DONE,
    "vestra-status-done",
    r#"<path fill="currentColor" fill-rule="evenodd" d="M12 2a10 10 0 1 0 0 20a10 10 0 1 0 0-20ZM6.6 13 10.5 16.9 17.4 9.8 15.7 8.1 10.5 13.5 8.3 11.3Z"/>"#
);
icon!(
    FLAG,
    "vestra-flag",
    r#"<path d="M4 22V4a1 1 0 0 1 .4-.8A6 6 0 0 1 8 2c3 0 5 2 7.333 2q2 0 3.067-.8A1 1 0 0 1 20 4v10a1 1 0 0 1-.4.8A6 6 0 0 1 16 16c-3 0-5-2-8-2a6 6 0 0 0-4 1.528" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    USER,
    "vestra-user",
    r#"<path d="M19 21v-2a4 4 0 0 0-4-4H9a4 4 0 0 0-4 4v2" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><circle cx="12" cy="7" r="4" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    REPEAT,
    "vestra-repeat",
    r#"<path d="m17 2 4 4-4 4" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M3 11v-1a4 4 0 0 1 4-4h14" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="m7 22-4-4 4-4" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M21 13v1a4 4 0 0 1-4 4H3" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    SWAP,
    "vestra-swap",
    r#"<path d="M8 3 4 7l4 4M4 7h16m-4 14 4-4-4-4m4 4H4" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    CHEVRON_DOWN,
    "vestra-chevron-down",
    r#"<path d="m6 9 6 6 6-6" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    CHEVRON_RIGHT,
    "vestra-chevron-right",
    r#"<path d="m9 18 6-6-6-6" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    ARROW_LEFT,
    "vestra-arrow-left",
    r#"<path d="m12 19-7-7 7-7" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M19 12H5" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    CHEVRON_LEFT,
    "vestra-chevron-left",
    r#"<path d="m15 18-6-6 6-6" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    TIMELINE,
    "vestra-chart-gantt",
    r#"<path d="M10 6h8" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M12 16h6" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M3 3v16a2 2 0 0 0 2 2h16" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M8 11h7" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    LAYERS,
    "vestra-layers",
    r#"<path d="M12.83 2.18a2 2 0 0 0-1.66 0L2.6 6.08a1 1 0 0 0 0 1.83l8.58 3.91a2 2 0 0 0 1.66 0l8.58-3.9a1 1 0 0 0 0-1.83z" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M2 12a1 1 0 0 0 .58.91l8.6 3.91a2 2 0 0 0 1.65 0l8.58-3.9A1 1 0 0 0 22 12" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M2 17a1 1 0 0 0 .58.91l8.6 3.91a2 2 0 0 0 1.65 0l8.58-3.9A1 1 0 0 0 22 17" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    PAPERCLIP,
    "vestra-paperclip",
    r#"<path d="m16 6-8.414 8.586a2 2 0 0 0 2.829 2.829l8.414-8.586a4 4 0 1 0-5.657-5.657l-8.379 8.551a6 6 0 1 0 8.485 8.485l8.379-8.551" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    HISTORY,
    "vestra-history",
    r#"<path d="M3 12a9 9 0 1 0 9-9 9.75 9.75 0 0 0-6.74 2.74L3 8" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M3 3v5h5" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M12 7v5l4 2" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    GRIP,
    "vestra-grip-vertical",
    r#"<circle cx="9" cy="12" r="1" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><circle cx="9" cy="5" r="1" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><circle cx="9" cy="19" r="1" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><circle cx="15" cy="12" r="1" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><circle cx="15" cy="5" r="1" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><circle cx="15" cy="19" r="1" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    ENTER,
    "vestra-corner-down-left",
    r#"<path d="M20 4v7a4 4 0 0 1-4 4H4" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="m9 10-5 5 5 5" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    ALERT,
    "vestra-octagon-alert",
    r#"<path d="M12 16h.01" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M12 8v4" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M15.312 2a2 2 0 0 1 1.414.586l4.688 4.688A2 2 0 0 1 22 8.688v6.624a2 2 0 0 1-.586 1.414l-4.688 4.688a2 2 0 0 1-1.414.586H8.688a2 2 0 0 1-1.414-.586l-4.688-4.688A2 2 0 0 1 2 15.312V8.688a2 2 0 0 1 .586-1.414l4.688-4.688A2 2 0 0 1 8.688 2z" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    STAR,
    "vestra-star",
    r#"<path d="M11.525 2.295a.53.53 0 0 1 .95 0l2.31 4.679a2.123 2.123 0 0 0 1.595 1.16l5.166.756a.53.53 0 0 1 .294.904l-3.736 3.638a2.123 2.123 0 0 0-.611 1.878l.882 5.14a.53.53 0 0 1-.771.56l-4.618-2.428a2.122 2.122 0 0 0-1.973 0L6.396 21.01a.53.53 0 0 1-.77-.56l.881-5.139a2.122 2.122 0 0 0-.611-1.879L2.16 9.795a.53.53 0 0 1 .294-.906l5.165-.755a2.122 2.122 0 0 0 1.597-1.16z" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    PAUSE,
    "vestra-pause",
    r#"<rect x="14" y="3" width="5" height="18" rx="1" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><rect x="5" y="3" width="5" height="18" rx="1" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    GRID,
    "vestra-layout-grid",
    r#"<rect width="7" height="7" x="3" y="3" rx="1" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><rect width="7" height="7" x="14" y="3" rx="1" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><rect width="7" height="7" x="14" y="14" rx="1" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><rect width="7" height="7" x="3" y="14" rx="1" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    LIST_CHECKS,
    "vestra-list-checks",
    r#"<path d="M13 5h8" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M13 12h8" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M13 19h8" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="m3 17 2 2 4-4" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="m3 7 2 2 4-4" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    USERS,
    "vestra-users",
    r#"<path d="M16 21v-2a4 4 0 0 0-4-4H6a4 4 0 0 0-4 4v2" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M16 3.128a4 4 0 0 1 0 7.744" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M22 21v-2a4 4 0 0 0-3-3.87" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><circle cx="9" cy="7" r="4" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    CALENDAR_CHECK,
    "vestra-calendar-check",
    r#"<path d="M8 2v3" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M16 2v3" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><rect x="3" y="3" width="18" height="18" rx="2" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M3 9h18" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="m9 15 2 2 4-4" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    FLASK,
    "vestra-flask-conical",
    r#"<path d="M14 2v6a2 2 0 0 0 .245.96l5.51 10.08A2 2 0 0 1 18 22H6a2 2 0 0 1-1.755-2.96l5.51-10.08A2 2 0 0 0 10 8V2" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M6.453 15h11.094" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M8.5 2h7" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    KANBAN,
    "vestra-folder-kanban",
    r#"<path d="M4 20h16a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.93a2 2 0 0 1-1.66-.9l-.82-1.2A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13c0 1.1.9 2 2 2Z" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M8 10v4" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M12 10v2" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M16 10v6" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    UNDO,
    "vestra-undo-2",
    r#"<path d="M9 14 4 9l5-5" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M4 9h10.5a5.5 5.5 0 0 1 5.5 5.5a5.5 5.5 0 0 1-5.5 5.5H11" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    EXTERNAL,
    "vestra-external-link",
    r#"<path d="M15 3h6v6" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M10 14 21 3" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M18 13v6a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h6" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    FOLDER_SEARCH,
    "vestra-folder-search",
    r#"<path d="M10.7 20H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h3.9a2 2 0 0 1 1.69.9l.81 1.2a2 2 0 0 0 1.67.9H20a2 2 0 0 1 2 2v4.1" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="m21 21-1.9-1.9" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><circle cx="17" cy="17" r="3" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    UPLOAD_CLOUD,
    "vestra-cloud-upload",
    r#"<path d="M12 13v8" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M4 14.899A7 7 0 1 1 15.71 8h1.79a4.5 4.5 0 0 1 2.5 8.242" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="m8 17 4-4 4 4" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    WARN,
    "vestra-triangle-alert",
    r#"<path d="m21.73 18-8-14a2 2 0 0 0-3.48 0l-8 14A2 2 0 0 0 4 21h16a2 2 0 0 0 1.73-3" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M12 9v4" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M12 17h.01" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    FOLDER,
    "vestra-folder",
    r#"<path d="M20 20a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.69-.9L9.6 3.9A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2Z" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    PALETTE,
    "vestra-palette",
    r#"<path d="M12 22a1 1 0 0 1 0-20 10 9 0 0 1 10 9 5 5 0 0 1-5 5h-2.25a1.75 1.75 0 0 0-1.4 2.8l.3.4a1.75 1.75 0 0 1-1.4 2.8z" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><circle cx="13.5" cy="6.5" r=".5" fill="currentColor" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><circle cx="17.5" cy="10.5" r=".5" fill="currentColor" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><circle cx="6.5" cy="12.5" r=".5" fill="currentColor" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><circle cx="8.5" cy="7.5" r=".5" fill="currentColor" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    KEYBOARD,
    "vestra-keyboard",
    r#"<path d="M10 8h.01" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M12 12h.01" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M14 8h.01" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M16 12h.01" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M18 8h.01" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M6 8h.01" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M7 16h10" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M8 12h.01" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><rect width="20" height="16" x="2" y="4" rx="2" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    DATABASE,
    "vestra-database",
    r#"<ellipse cx="12" cy="5" rx="9" ry="3" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M3 5V19A9 3 0 0 0 21 19V5" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M3 12A9 3 0 0 0 21 12" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    DRIVE,
    "vestra-hard-drive-download",
    r#"<path d="M12 2v8" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="m16 6-4 4-4-4" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><rect width="20" height="8" x="2" y="14" rx="2" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M6 18h.01" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M10 18h.01" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    REFRESH,
    "vestra-refresh-cw",
    r#"<path d="M3 12a9 9 0 0 1 9-9 9.75 9.75 0 0 1 6.74 2.74L21 8" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M21 3v5h-5" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M21 12a9 9 0 0 1-9 9 9.75 9.75 0 0 1-6.74-2.74L3 16" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M8 16H3v5" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    INFO,
    "vestra-info",
    r#"<circle cx="12" cy="12" r="10" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M12 16v-4" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M12 8h.01" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    SLIDERS,
    "vestra-sliders-horizontal",
    r#"<path d="M10 5H3" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M12 19H3" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M14 3v4" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M16 17v4" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M21 12h-9" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M21 19h-5" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M21 5h-7" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M8 10v4" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M8 12H3" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    ARROW_UP,
    "vestra-arrow-up",
    r#"<path d="m5 12 7-7 7 7" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M12 19V5" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    ARROW_UP_RIGHT,
    "vestra-arrow-up-right",
    r#"<path d="M7 7h10v10" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M7 17 17 7" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    INBOX,
    "vestra-inbox",
    r#"<polyline points="22 12 16 12 14 15 10 15 8 12 2 12" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M5.45 5.11 2 12v6a2 2 0 0 0 2 2h16a2 2 0 0 0 2-2v-6l-3.45-6.89A2 2 0 0 0 16.76 4H7.24a2 2 0 0 0-1.79 1.11z" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    WAND,
    "vestra-wand-sparkles",
    r#"<path d="m21.64 3.64-1.28-1.28a1.21 1.21 0 0 0-1.72 0L2.36 18.64a1.21 1.21 0 0 0 0 1.72l1.28 1.28a1.2 1.2 0 0 0 1.72 0L21.64 5.36a1.2 1.2 0 0 0 0-1.72" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="m14 7 3 3" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M5 6v4" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M19 14v4" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M10 2v2" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M7 8H3" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M21 16h-4" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M11 3H9" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    MOUSE,
    "vestra-mouse-pointer-2",
    r#"<path d="M4.037 4.688a.495.495 0 0 1 .651-.651l16 6.5a.5.5 0 0 1-.063.947l-6.124 1.58a2 2 0 0 0-1.438 1.435l-1.579 6.126a.5.5 0 0 1-.947.063z" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    STICKY,
    "vestra-sticky-note",
    r#"<path d="M21 9a2.4 2.4 0 0 0-.706-1.706l-3.588-3.588A2.4 2.4 0 0 0 15 3H5a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h14a2 2 0 0 0 2-2z" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M15 3v5a1 1 0 0 0 1 1h5" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    FRAME,
    "vestra-frame",
    r#"<line x1="22" x2="2" y1="6" y2="6" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><line x1="22" x2="2" y1="18" y2="18" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><line x1="6" x2="6" y1="2" y2="22" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><line x1="18" x2="18" y1="2" y2="22" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    PEN,
    "vestra-pen-line",
    r#"<path d="M13 21h8" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M21.174 6.812a1 1 0 0 0-3.986-3.987L3.842 16.174a2 2 0 0 0-.5.83l-1.321 4.352a.5.5 0 0 0 .623.622l4.353-1.32a2 2 0 0 0 .83-.497z" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    ERASER,
    "vestra-eraser",
    r#"<path d="M21 21H8a2 2 0 0 1-1.42-.587l-3.994-3.999a2 2 0 0 1 0-2.828l10-10a2 2 0 0 1 2.829 0l5.999 6a2 2 0 0 1 0 2.828L12.834 21" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="m5.082 11.09 8.828 8.828" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    LINK,
    "vestra-link-2",
    r#"<path d="M9 17H7A5 5 0 0 1 7 7h2" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M15 7h2a5 5 0 1 1 0 10h-2" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><line x1="8" x2="16" y1="12" y2="12" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    REDO,
    "vestra-redo-2",
    r#"<path d="m15 14 5-5-5-5" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M20 9H9.5A5.5 5.5 0 0 0 4 14.5A5.5 5.5 0 0 0 9.5 20H13" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    DOWNLOAD,
    "vestra-download",
    r#"<path d="M12 15V3" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="m7 10 5 5 5-5" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    FIT,
    "vestra-maximize",
    r#"<path d="M8 3H5a2 2 0 0 0-2 2v3" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M21 8V5a2 2 0 0 0-2-2h-3" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M3 16v3a2 2 0 0 0 2 2h3" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M16 21h3a2 2 0 0 0 2-2v-3" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
pub static MARK: Icon = Icon::svg("vestra-mark", include_str!("../../public/icon.svg"));
icon!(
    DISC,
    "vestra-disc-3",
    r#"<circle cx="12" cy="12" r="10" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M6 12c0-1.7.7-3.2 1.8-4.2" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><circle cx="12" cy="12" r="2" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M18 12c0 1.7-.7 3.2-1.8 4.2" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    SKIP_BACK,
    "vestra-skip-back",
    r#"<path d="M17.971 4.285A2 2 0 0 1 21 6v12a2 2 0 0 1-3.029 1.715l-9.997-5.998a2 2 0 0 1-.003-3.432z" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M3 20V4" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    COPY,
    "vestra-copy",
    r#"<rect width="14" height="14" x="8" y="8" rx="2" ry="2" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M4 16c-1.1 0-2-.9-2-2V4c0-1.1.9-2 2-2h10c1.1 0 2 .9 2 2" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    PENCIL,
    "vestra-pencil",
    r#"<path d="M21.174 6.812a1 1 0 0 0-3.986-3.987L3.842 16.174a2 2 0 0 0-.5.83l-1.321 4.352a.5.5 0 0 0 .623.622l4.353-1.32a2 2 0 0 0 .83-.497z" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="m15 5 4 4" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    MOON,
    "vestra-moon",
    r#"<path d="M20.985 12.486a9 9 0 1 1-9.473-9.472c.405-.022.617.46.402.803a6 6 0 0 0 8.268 8.268c.344-.215.825-.004.803.401" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    CLOUD_RAIN,
    "vestra-cloud-rain",
    r#"<path d="M4 14.899A7 7 0 1 1 15.71 8h1.79a4.5 4.5 0 0 1 2.5 8.242" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M16 14v6" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M8 14v6" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M12 16v6" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    CLOUD_SNOW,
    "vestra-cloud-snow",
    r#"<path d="M4 14.899A7 7 0 1 1 15.71 8h1.79a4.5 4.5 0 0 1 2.5 8.242" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M8 15h.01" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M8 19h.01" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M12 17h.01" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M12 21h.01" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M16 15h.01" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M16 19h.01" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    CLOUD_FOG,
    "vestra-cloud-fog",
    r#"<path d="M4 14.899A7 7 0 1 1 15.71 8h1.79a4.5 4.5 0 0 1 2.5 8.242" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M16 17H7" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M17 21H9" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    CLOUD_LIGHTNING,
    "vestra-cloud-lightning",
    r#"<path d="M6 16.326A7 7 0 1 1 15.71 8h1.79a4.5 4.5 0 0 1 .5 8.973" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="m13 12-3 5h4l-3 5" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    CLOUD_DRIZZLE,
    "vestra-cloud-drizzle",
    r#"<path d="M4 14.899A7 7 0 1 1 15.71 8h1.79a4.5 4.5 0 0 1 2.5 8.242" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M8 19v1" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M8 14v1" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M16 19v1" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M16 14v1" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M12 21v1" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M12 16v1" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    OVERCAST,
    "vestra-overcast",
    r#"<path d="M17.5 19H9a7 7 0 1 1 6.71-9h1.79a4.5 4.5 0 1 1 0 9Z" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    CLOUD_MOON,
    "vestra-cloud-moon",
    r#"<path d="M13 16a3 3 0 0 1 0 6H7a5 5 0 1 1 4.9-6z M18.376 14.512a6 6 0 0 0 3.461-4.127c.148-.625-.659-.97-1.248-.714a4 4 0 0 1-5.259-5.26c.255-.589-.09-1.395-.716-1.248a6 6 0 0 0-4.594 5.36" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    CLOUD_SUN,
    "vestra-cloud-sun",
    r#"<path d="M12 2v2" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="m4.93 4.93 1.41 1.41" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M20 12h2" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="m19.07 4.93-1.41 1.41" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M15.947 12.65a4 4 0 0 0-5.925-4.128" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M13 22H7a5 5 0 1 1 4.9-6H13a3 3 0 0 1 0 6Z" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    BATTERY_CHARGING,
    "vestra-battery-charging",
    r#"<path d="m11 7-3 5h4l-3 5" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M14.856 6H16a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2h-2.935" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M22 14v-4" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M5.14 18H4a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h2.936" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    SPARKLES,
    "vestra-sparkles",
    r#"<path d="M9.937 15.5A2 2 0 0 0 8.5 14.063l-6.135-1.582a.5.5 0 0 1 0-.962L8.5 9.936A2 2 0 0 0 9.937 8.5l1.582-6.135a.5.5 0 0 1 .963 0L14.063 8.5A2 2 0 0 0 15.5 9.937l6.135 1.581a.5.5 0 0 1 0 .964L15.5 14.063a2 2 0 0 0-1.437 1.437l-1.582 6.135a.5.5 0 0 1-.963 0z" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M20 3v4" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M22 5h-4" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M4 17v2" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M5 18H3" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    LANGUAGES,
    "vestra-languages",
    r#"<path d="m5 8 6 6" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="m4 14 6-6 2-3" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M2 5h12" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M7 2h1" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="m22 22-5-10-5 10" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M14 18h6" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    MESSAGE,
    "vestra-message",
    r#"<path d="M7.9 20A9 9 0 1 0 4 16.1L2 22Z" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);

icon!(
    TRAY,
    "vestra-notch-tray",
    r#"<path d="M3 13 6 5h12l3 8v6H3z M3 13h5l2 3h4l2-3h5" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);

icon!(
    TRAY_DROP,
    "vestra-notch-drop",
    r#"<path d="M3 14v5h18v-5M12 3v11M7 9l5 5 5-5" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    DOTS,
    "vestra-dots",
    r#"<g fill="currentColor"><circle cx="5" cy="12" r="1.6"/><circle cx="12" cy="12" r="1.6"/><circle cx="19" cy="12" r="1.6"/></g>"#
);
icon!(
    MARK_CARD,
    "vestra-mark-card",
    r#"<g fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="4" y="6.5" width="16" height="11" rx="2"/><path d="M4 10.5h16"/></g>"#
);
icon!(
    MARK_FLAG,
    "vestra-mark-flag",
    r#"<g fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M7 20V5M7 5h10l-2.5 3.5L17 12H7"/></g>"#
);
icon!(
    MARK_DOC,
    "vestra-mark-doc",
    r#"<g fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M7 4h10v16l-2.5-1.8L12 20l-2.5-1.8L7 20zM10 9h4M10 13h4"/></g>"#
);
icon!(
    MARK_GLOBE,
    "vestra-mark-globe",
    r#"<g fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="8"/><path d="M4 12h16M12 4c3 3 3 13 0 16M12 4c-3 3-3 13 0 16"/></g>"#
);
icon!(
    MARK_CUBE,
    "vestra-mark-cube",
    r#"<g fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 4l7 4v8l-7 4-7-4V8zM5 8l7 4 7-4M12 12v8"/></g>"#
);
icon!(
    MARK_SPARK,
    "vestra-mark-spark",
    r#"<g fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 4l2 6 6 2-6 2-2 6-2-6-6-2 6-2z"/></g>"#
);
