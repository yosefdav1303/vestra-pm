//! Settings: a section list on the left, the picked section's rows on the right.

use rune::{Color, El, Icon, TextEdit, Tx, col, el, icon, row, spacer, text};
use rune_kit::{Kit, Slider, TextInput};

use super::notch::CITY;
use super::notch_style::{self, Idle, PETS, THEMES};
use super::parts::face;
use crate::App;
use crate::i18n::{self, t};
use crate::ui::{self, Finish};

const NAME: &str = "native.name";
const THEME: &str = "native.theme";
const PALETTE: &str = "native.palette";
const OK: &str = "#4ade80";

#[derive(Default)]
pub struct SettingsView {
    pub section: usize,
    /// The Notch size while its slider is dragged, before it is saved.
    pub zoom: Option<f32>,
    pub name: TextEdit,
    pub city: TextEdit,
    pub loaded: bool,
    pub advanced: bool,
    pub said: Option<String>,
    /// The newest release, as last heard.
    pub update: crate::update::State,
    /// The startup entry is there; read when Settings opens.
    pub autostart: bool,
    /// The updates setting asked for a check when the app started, and it was made.
    pub safety: super::settings_backup::Safety,
    pub ai: super::settings_ai::Form,
    pub pack: super::skills::Pack,
    pub(super) morning: super::morning_brief::Form,
    pub(super) whatsapp: super::bot_whatsapp::Form,
    pub(super) phone: super::phone_capture::Form,
}

/// The section where an AI is connected.
pub(super) const AI: usize = 6;

/// Each section keeps its number wherever it stands in the list.
const NAV: [(&str, &[(usize, &str, &Icon)]); 4] = [
    (
        "App",
        &[
            (0, "Appearance", &ui::PALETTE),
            (1, "Notch", &ui::MONITOR),
            (2, "Shortcuts", &ui::KEYBOARD),
            (3, "Widgets", &ui::GRID),
        ],
    ),
    ("AI", &[(AI, "AI provider", &ui::ASSISTANT), (9, "WhatsApp Beta", &ui::ASSISTANT), (26,"Phone capture Beta",&ui::MONITOR)]),
    (
        "Data",
        &[
            (4, "Workspace", &ui::DATABASE),
            (5, "Backup & restore", &ui::DRIVE),
        ],
    ),
    (
        "Other",
        &[
            (7, "Updates", &ui::REFRESH),
            (8, "About", &ui::INFO),
        ],
    ),
];

/// Desktop palette id, name, dark surface and accent.
const PALETTES: [(&str, &str, &str, &str); 11] = [
    ("vestra", "Vestra", "#0a0a0a", "#e8e8e8"),
    ("pink", "Pink", "#201920", ui::PINK_DARK),
    ("cursor", "Cursor", "#181818", "#88c0d0"),
    ("catppuccin", "Catppuccin", "#1e1e2e", "#b4befe"),
    ("dracula", "Dracula", "#1d1e28", "#bd93f9"),
    ("nord", "Nord", "#2e3440", "#88c0d0"),
    ("gruvbox", "Gruvbox", "#282828", "#83a598"),
    ("tokyonight", "Tokyo Night", "#1a1b26", "#7aa2f7"),
    ("ayu", "Ayu", "#0b0e14", "#39bae6"),
    ("one-dark", "One Dark", "#282c34", "#61afef"),
    ("github", "GitHub", "#0d1117", "#58a6ff"),
];

const SHORTCUTS: [(&str, &[&str]); 5] = [
    ("Open search and commands", &["Ctrl", "K"]),
    ("Save the current page", &["Ctrl", "S"]),
    ("Block menu in the editor", &["/"]),
    ("Notes: previous / next line", &["↑", "↓"]),
    ("Quick add: save", &["Ctrl", "Enter"]),
];

pub fn section_name(s: &App) -> &'static str {
    NAV.iter()
        .flat_map(|(_, items)| items.iter())
        .find(|(id, ..)| *id == s.set.section)
        .map_or("", |(_, name, _)| t(name))
}

pub(super) fn saved(s: &App, key: &str, fallback: &str) -> String {
    s.store.setting(key).unwrap_or_else(|| fallback.to_owned())
}

pub(super) fn on(s: &App, key: &str, fallback: bool) -> bool {
    match s.store.setting(key).as_deref() {
        Some("true") => true,
        Some("false") => false,
        _ => fallback,
    }
}

pub(super) fn save(s: &mut App, key: &'static str, value: &str) {
    let value = value.to_owned();
    s.store
        .write(move |connection| vestra_core::write_setting(connection, key, &value));
    if key.starts_with("notch.") {
        super::island::prefs_saved();
    }
}

/// The React `.set-row`: a title with a note, then the control.
/// One setting: its name and note on the left, its control on the right, or below them when
/// the window is too narrow for both.
pub(super) fn line(title: &str, note: &str, control: Option<El>, k: &Kit) -> El {
    let mut words = col().grow(1.0).w(0.0).min_w(110.0).child(
        text(title.to_owned())
            .font(face(13.0, 500.0).lh(18.0))
            .color(k.c.text_base),
    );
    if !note.is_empty() {
        words = words.child(
            text(note.to_owned())
                .font(face(12.0, 400.0).lh(16.0))
                .color(k.c.text_faint)
                .wrap(),
        );
    }
    let mut item = row()
        .w_full()
        .min_h(56.0)
        .py(9.0)
        .gap(16.0)
        .center_y()
        .flex_wrap()
        .border_sides([1.0, 0.0, 0.0, 0.0], k.c.border_muted)
        .child(words);
    if let Some(control) = control {
        item = item.child(control.shrink());
    }
    item
}

/// The card a run of `line`s sits in. The first line's rule is tucked under the card's edge.
pub(super) fn board(lines: El, k: &Kit) -> El {
    col().w_full().radius(14.0).surface(k).child(
        el().w_full()
            .px(20.0)
            .py(3.0)
            .clip_rounded(14.0)
            .child(lines.w_full().mt(-4.0)),
    )
}

pub(super) fn head(title: &str, about: &str, k: &Kit) -> El {
    col()
        .w_full()
        .child(
            text(title.to_owned())
                .font(ui::display(26.0, 500.0).lh(32.0))
                .color(k.c.text_base),
        )
        .child(
            row().w_full().pt(2.0).pb(18.0).child(
                col().grow(1.0).w(0.0).child(
                    text(about.to_owned())
                        .font(face(14.0, 400.0).lh(20.0))
                        .color(k.c.text_muted)
                        .wrap(),
                ),
            ),
        )
}

pub(super) fn chip(words: &str, picked: bool, k: &Kit) -> El {
    let mut item = el()
        .h(26.0)
        .px(9.0)
        .center()
        .radius(7.0)
        .fill(k.c.layer_02)
        .role("button")
        .label(words.to_owned())
        .focusable(true)
        .press_on_return()
        .child(
            text(words.to_owned())
                .font(face(12.0, 500.0))
                .color(if picked {
                    ui::active_ink(k)
                } else {
                    k.c.text_muted
                }),
        );
    if picked {
        item = item.border(1.0, ui::active_ink(k));
    }
    item
}

pub(super) fn tint(words: String, ink: Color) -> El {
    el().h(19.0)
        .px(7.0)
        .center()
        .radius(10.0)
        .fill(ink.alpha(0.14))
        .child(text(words).font(face(12.0, 500.0)).color(ink))
}
pub(super) fn muted(words: String, k: &Kit) -> El {
    text(words).font(face(13.0, 400.0)).color(k.c.text_muted)
}

/// The React `.sw` switch, drawn `lit` or not.
pub(super) fn toggle(lit: bool, label: &str, k: &Kit) -> El {
    let track = row()
        .size(36.0, 20.0)
        .radius(10.0)
        .px(2.0)
        .center_y()
        .fill(if lit { ui::rgb(OK) } else { k.c.border_base })
        .child(el().w(if lit { 16.0 } else { 0.0 }))
        .child(el().size(16.0, 16.0).radius(8.0).fill(Color::WHITE));
    // Taller to press than it looks.
    row()
        .size(36.0, 24.0)
        .my(-2.0)
        .center_y()
        .radius(10.0)
        .role("switch")
        .checked(lit)
        .label(label.to_owned())
        .focusable(true)
        .press_on_return()
        .child(track)
}

fn switch(s: &App, key: &'static str, fallback: bool, label: &str, k: &Kit) -> El {
    let lit = on(s, key, fallback);
    toggle(lit, label, k)
        .key(format!("set-switch-{key}"))
        .on_press(move |s: &mut App| save(s, key, if lit { "false" } else { "true" }))
}

/// The sunken track the choices of a setting sit in.
pub(super) fn track(k: &Kit) -> El {
    super::parts::segments(k)
        .fill(ui::sunk(k))
        .border(1.0, k.c.border_muted)
}

fn choice(
    s: &App,
    key: &'static str,
    fallback: &str,
    options: &[(&'static str, &str)],
    k: &Kit,
) -> El {
    let now = saved(s, key, fallback);
    options
        .iter()
        .fold(track(k), |line, (id, name)| {
            let id = *id;
            line.child(
                super::parts::segment(name, now == id, k)
                    .key(format!("set-{key}-{id}"))
                    .on_press(move |s: &mut App| {
                        save(s, key, id);
                        if key == "native.language" {
                            i18n::set_indonesian(id == "id");
                        }
                    }),
            )
        })
}

fn field(edit: &TextEdit, hint: &str, width: f32, k: &Kit) -> TextInput {
    let _ = k;
    TextInput::new(edit).placeholder(hint).width(Some(width))
}

/// Saves the name when it differs from the saved one.
pub fn save_name(s: &mut App) {
    let name = s.set.name.text.trim().to_owned();
    if s.set.loaded && name != saved(s, NAME, "") {
        save(s, NAME, &name);
    }
}

fn save_city(s: &mut App, _: &mut Tx) {
    let city = s.set.city.text.trim().to_owned();
    if super::notch_desk::set_weather_city(s, &city) {
        s.set.city = TextEdit::new(city);
    }
}

fn appearance(s: &App, k: &Kit) -> El {
    let stored = saved(s, PALETTE, "vestra");
    let palette = if PALETTES.iter().any(|(id, _, _, _)| *id == stored) {
        stored
    } else {
        "vestra".to_owned()
    };
    let mut grid = col().w_full().gap(8.0).pt(4.0).pb(16.0);
    for group in PALETTES.chunks(4) {
        let mut cells = row().w_full().gap(8.0);
        for (id, name, neutral, primary) in group {
            let id = *id;
            let (neutral, primary) = if id == "pink" && ui::theme().light {
                ("#fff7fa", ui::PINK_LIGHT)
            } else {
                (*neutral, *primary)
            };
            cells = cells.child(
                row()
                    .grow(1.0)
                    .w(0.0)
                    .min_h(46.0)
                    .px(10.0)
                    .py(8.0)
                    .gap(8.0)
                    .center_y()
                    .radius(10.0)
                    .border(
                        1.0,
                        if palette == id {
                            ui::active_ink(k)
                        } else {
                            k.c.border_muted
                        },
                    )
                    .hover_fill(k.c.hover)
                    .role("button")
                    .label((*name).to_owned())
                    .focusable(true)
                    .press_on_return()
                    .child(
                        el().size(30.0, 20.0)
                            .radius(5.0)
                            .center()
                            .fill(ui::rgb(neutral))
                            .border(1.0, ui::rgb("#808080").alpha(0.3))
                            .child(el().size(9.0, 9.0).radius(5.0).fill(ui::rgb(primary))),
                    )
                    .child(
                        text((*name).to_owned())
                            .font(face(13.0, 500.0).lh(16.0))
                            .color(k.c.text_base)
                            .wrap()
                            .grow(1.0)
                            .w(0.0),
                    )
                    .children(
                        (palette == id).then(|| icon(&ui::CHECK, 14.0).color(ui::active_ink(k))),
                    )
                    .key(format!("set-palette-{id}"))
                    .on_press(move |s: &mut App| save(s, PALETTE, id)),
            );
        }
        for _ in group.len()..4 {
            cells = cells.child(el().grow(1.0).w(0.0).px(10.0));
        }
        grid = grid.child(cells);
    }
    let lines = col()
        .child(line(
            t("Your name"),
            t("Shown in the greeting on Home."),
            Some(
                field(&s.set.name, t("Your name"), 200.0, k)
                    .on_edit(|s: &mut App| &mut s.set.name)
                    .on_submit(|s: &mut App, _: &mut Tx| save_name(s))
                    .on_focus_change(|s: &mut App, focused, _| {
                        if !focused {
                            save_name(s);
                        }
                    })
                    .build(k)
                    .key("set-name"),
            ),
            k,
        ))
        .child(line(
            t("Language"),
            t("Menu names stay in English."),
            Some(choice(
                s,
                "native.language",
                "en",
                &[("en", "English"), ("id", "Indonesia")],
                k,
            )),
            k,
        ))
        .child(line(
            t("Theme"),
            t("Applies to this window only. The Notch always stays dark."),
            Some(choice(
                s,
                THEME,
                "dark",
                &[("dark", t("Dark")), ("light", t("Light"))],
                k,
            )),
            k,
        ))
        .child(line(
            t("Color theme"),
            t("Each theme has a dark and a light version."),
            None,
            k,
        ))
        .child(grid);
    col()
        .w_full()
        .child(head(
            t("Appearance"),
            t("Language and theme of the main window."),
            k,
        ))
        .child(board(lines, k))
}

fn notch_appearance(s: &App, k: &Kit) -> El {
    let prefs = super::notch_prefs(s);
    let mut grid = col()
        .w_full()
        .gap(8.0)
        .child(ui::eyebrow(t("Notch theme"), k));
    for (group, themes) in THEMES.chunks(3).enumerate() {
        let mut cells = row().w_full().gap(8.0);
        for (column, &(key, name, _)) in themes.iter().enumerate() {
            let index = group * 3 + column;
            let selected = prefs.theme == index;
            let mut sample = row()
                .grow(1.0)
                .w(0.0)
                .h(50.0)
                .px(12.0)
                .center_y()
                .radius(10.0)
                .border(1.0, Color::WHITE.alpha(if selected { 0.8 } else { 0.14 }))
                .role("button")
                .label(t(name))
                .focusable(true)
                .press_on_return()
                .child(text(t(name)).font(face(13.0, 500.0)).color(Color::WHITE));
            if selected {
                sample = sample
                    .child(spacer())
                    .child(icon(&ui::CHECK, 15.0).color(Color::WHITE));
            }
            cells = cells.child(
                notch_style::tint(sample, index, false)
                    .key(format!("notch-theme-{key}"))
                    .on_press(move |s: &mut App| save(s, "notch.theme", key)),
            );
        }
        grid = grid.child(cells);
    }
    if prefs.idle == Idle::Animal {
        grid = grid
            .child(ui::eyebrow(
                t("Heroes attack the clock every 30 seconds"),
                k,
            ))
            .child(pet_grid(
                s,
                k,
                prefs.pet,
                &notch_style::HEROES,
                PETS.len(),
                3,
            ))
            .child(ui::eyebrow(t("Animals"), k))
            .child(pet_grid(s, k, prefs.pet, &PETS, 0, 4));
    }
    grid
}

/// What the closed Notch shows, and how it draws the weather.
fn weather_lines(s: &App, k: &Kit) -> El {
    col()
        .child(line(
        t("When idle"),
        t("Choose what appears when the Notch is idle."),
        Some(choice(
            s,
            "notch.idle",
            "animal",
            &[
                ("animal", t("Animal")),
                ("weather", t("Weather")),
                ("clock", t("Clock")),
            ],
            k,
        )),
        k,
    ))
        .child(line(
        t("Weather icons"),
        "",
        Some(choice(
            s,
            "notch.weather_icons",
            "color",
            &[
                ("color", t("Full color")),
                ("gray", t("Grayscale")),
                ("mono", t("Black and white")),
            ],
            k,
        )),
        k,
    ))
}

fn pet_grid(
    s: &App,
    k: &Kit,
    current: usize,
    pets: &[(&'static str, &'static str)],
    offset: usize,
    columns: usize,
) -> El {
    let mut grid = col().w_full().gap(8.0);
    for (group, pets) in pets.chunks(columns).enumerate() {
        let mut cells = row().w_full().gap(8.0);
        for (column, &(key, name)) in pets.iter().enumerate() {
            let index = offset + group * columns + column;
            let selected = current == index;
            let frame = if selected { s.island.frame } else { 0 };
            cells = cells.child(
                row()
                    .grow(1.0)
                    .w(0.0)
                    .h(44.0)
                    .gap(6.0)
                    .center()
                    .radius(9.0)
                    .border(
                        1.0,
                        if selected {
                            k.c.text_muted
                        } else {
                            k.c.border_muted
                        },
                    )
                    .fill(if selected {
                        k.c.layer_02
                    } else {
                        Color::BLACK.alpha(0.0)
                    })
                    .hover_fill(k.c.hover)
                    .role("button")
                    .label(t(name))
                    .focusable(true)
                    .press_on_return()
                    .child(notch_style::pet(index, frame))
                    .child(text(t(name)).font(face(12.0, 500.0)).color(k.c.text_base))
                    .key(format!("notch-pet-{key}"))
                    .on_press(move |s: &mut App| save(s, "notch.pet", key)),
            );
        }
        grid = grid.child(cells);
    }
    grid
}

fn notch(s: &App, k: &Kit) -> El {
    let city_hint = if !s.set.city.text.is_empty() && s.set.city.text.trim() == saved(s, CITY, "") {
        match crate::desk::read().sky {
            crate::desk::Sky::Known(weather) => format!("{} · {}", weather.city, weather.local_time),
            crate::desk::Sky::Loading => t("Loading weather…").to_owned(),
            crate::desk::Sky::Missing => t("Location unclear. Enter a city or add the region.").to_owned(),
            crate::desk::Sky::Failed => t("Could not load the weather. Check the internet connection, then press Save again.").to_owned(),
            crate::desk::Sky::Unset => String::new(),
        }
    } else {
        t("Press Enter to save. Clear the city to turn weather off.").to_owned()
    };
    let first = super::notch_prefs(s).first_tab;
    let reminders = on(s, "notch.task_reminders", true);
    let mut tabs = track(k);
    for (index, (name, glyph)) in super::notch::TABS.iter().enumerate() {
        let picked = index == first;
        let ink = if picked {
            k.c.text_base
        } else {
            k.c.text_muted
        };
        let mut item = row()
            .size(32.0, 28.0)
            .center()
            .radius(7.0)
            .role("tab")
            .label((*name).to_owned())
            .focusable(true)
            .press_on_return()
            .child(icon(glyph, 15.0).color(ink));
        item = if picked {
            item.fill(k.c.layer_02)
        } else {
            item.hover_fill(k.c.hover)
        };
        tabs = tabs.child(
            item.key(format!("set-notch-tab-{index}"))
                .on_press(move |s: &mut App| save(s, "notch.default_tab", &index.to_string())),
        );
    }
    let shape = col()
        .child(line(
            t("Notch style"),
            t("Attached to the top edge, floating, or glass."),
            Some(choice(
                s,
                "notch.style",
                "bar",
                &[
                    ("bar", t("Attached")),
                    ("island", t("Island")),
                    ("glass", t("Glass")),
                ],
                k,
            )),
            k,
        ))
        .child(line(
            t("Notch size"),
            t("Scales the pill and the panel."),
            Some(notch_size(s, k)),
            k,
        ))
        .child(line(
            t("When the cursor comes near"),
            t("How the Notch behaves over other apps."),
            Some(choice(
                s,
                "notch.behavior",
                "dodge",
                &[
                    ("dodge", t("Step aside")),
                    ("hide", t("Hide when idle")),
                    ("always", t("Open on hover")),
                ],
                k,
            )),
            k,
        ));
    let sky = weather_lines(s, k)
        .child(line(
            t("Weather city"),
            &city_hint,
            Some(row().gap(6.0).center_y().child(
                field(&s.set.city, t("e.g. Jakarta"), 150.0, k)
                    .on_edit(|s: &mut App| &mut s.set.city)
                    .on_submit(save_city).build(k).key("set-city"))
                .child(el().px(10.0).h(28.0).center().radius(6.0).fill(k.c.layer_02)
                    .hover_fill(k.c.hover).role("button").label(t("Save")).focusable(true).press_on_return()
                    .child(text(t("Save")).font(face(12.0, 500.0)).color(k.c.text_base))
                    .key("set-city-save").on_press_tx(save_city))),
            k,
        ));
    let news = col()
        .child(line(
            t("Task reminders in Notch"),
            t("Show recurring counts for overdue tasks and tasks due today."),
            Some(switch(s, "notch.task_reminders", true, t("Task reminders in Notch"), k)),
            k,
        ))
        .children(reminders.then(|| line(
            t("Overdue tasks in the pill"),
            t("Highest priority when collapsed"),
            Some(switch(
                s,
                "notch.pill_overdue",
                true,
                t("Show overdue task count in the pill"),
                k,
            )),
            k,
        )))
        .children(reminders.then(|| line(
            t("Today's agenda in the pill"),
            t("Number of tasks due today"),
            Some(switch(
                s,
                "notch.pill_agenda",
                true,
                t("Show today's task count in the pill"),
                k,
            )),
            k,
        )))
        .child(line(
            t("Focus timer in the pill"),
            t("Time left in the running session"),
            Some(switch(
                s,
                "notch.pill_focus",
                true,
                t("Show focus timer in the pill"),
                k,
            )),
            k,
        ))
        .child(line(
            t("Vestra Bot in the pill"),
            t("Its face while it thinks, and five seconds when it is done"),
            Some(switch(
                s,
                "notch.pill_bot",
                true,
                t("Show Vestra Bot in the pill"),
                k,
            )),
            k,
        ))
        .child(line(
            t("Lyrics while music plays"),
            t("LRCLIB, only title and artist are sent"),
            Some(switch(
                s,
                "notch.pill_lyrics",
                true,
                t("Show running lyrics in the pill"),
                k,
            )),
            k,
        ))
        .children(super::settings_system::startup(s, k))
        .child(line(
            t("Default tab when idle"),
            t("A running timer opens Focus. Otherwise, playback opens Media."),
            Some(tabs),
            k,
        ));
    let looks = col()
        .w_full()
        .padding(20.0)
        .radius(14.0)
        .surface(k)
        .child(notch_appearance(s, k));
    col()
        .w_full()
        .gap(16.0)
        .child(
            col()
                .w_full()
                .child(head(
                    "Notch",
                    t("Control what the notch at the top center of the screen shows and does. Applies immediately."),
                    k,
                ))
                .child(board(shape, k)),
        )
        .child(board(sky, k))
        .child(board(news, k))
        .child(board(super::morning_brief::settings_rows(s,k), k))
        .child(looks)
}

/// The Notch size as a percentage, dragged like a volume slider; the Notch follows as it moves.
fn notch_size(s: &App, k: &Kit) -> El {
    let (least, most) = super::island::ZOOM;
    let zoom = s.set.zoom.unwrap_or_else(|| {
        saved(s, "notch.size", "1")
            .parse::<f32>()
            .ok()
            .filter(|zoom| zoom.is_finite())
            .map_or(1.0, |zoom| zoom.clamp(least, most))
    });
    let percent = format!("{:.0}%", zoom * 100.0);
    row()
        .gap(10.0)
        .center_y()
        .child(
            Slider::new("set-notch-size", zoom * 100.0)
                .range(least * 100.0..=most * 100.0)
                .step(5.0)
                .label(t("Notch size"))
                .hide_label()
                .value_text(percent.clone())
                .width(180.0)
                .on_change(|s: &mut App, value: f32, done: bool| {
                    let zoom = (value / 5.0).round() * 5.0 / 100.0;
                    s.set.zoom = (!done).then_some(zoom);
                    save(s, "notch.size", &format!("{zoom:.2}"));
                })
                .build(k),
        )
        .child(
            text(percent)
                .font(face(12.0, 500.0))
                .color(k.c.text_base)
                .w(38.0),
        )
}

fn shortcuts(k: &Kit) -> El {
    let mut lines = col();
    for (name, keys) in SHORTCUTS {
        let caps = keys
            .iter()
            .fold(row().gap(4.0), |line, key| line.child(ui::cap(key, k)));
        lines = lines.child(line(t(name), "", Some(caps), k));
    }
    col()
        .w_full()
        .child(head(
            t("Shortcuts"),
            t("Keyboard shortcuts active in the main window."),
            k,
        ))
        .child(board(lines, k))
}

pub(super) fn root(s: &App) -> String {
    s.store
        .root
        .as_ref()
        .map(|root| vestra_core::display_path(root))
        .unwrap_or_else(|| "–".to_owned())
}

pub(super) fn open_folder(s: &mut App, inside: &str) {
    if let Some(root) = s.store.root.clone() {
        let target = if inside.is_empty() {
            root
        } else {
            root.join(inside)
        };
        if let Err(error) = vestra_core::open_in_os(&target) {
            s.store.error = Some(error);
        }
    }
}

pub(super) fn schema(s: &App) -> String {
    if s.store.root.is_none() {
        return "–".to_owned();
    }
    format!("v{}", vestra_core::SCHEMA_VERSION)
}

fn about(k: &Kit) -> El {
    let lines = col()
        .child(line(
            t("Interface"),
            "",
            Some(muted("Rune · Rust".to_owned(), k)),
            k,
        ))
        .child(line(
            t("Creator"),
            "",
            Some(muted("Yosef David".to_owned(), k)),
            k,
        ))
        .child(line(
            "Backend",
            "",
            Some(muted("Rust · SQLite".to_owned(), k)),
            k,
        ))
        .child(line(
            t("Storage"),
            "",
            Some(muted(t("Local on this device").to_owned(), k)),
            k,
        ));
    col()
        .w_full()
        .child(head(
            t("About"),
            t("Vestra PM, a local workspace for notes and work."),
            k,
        ))
        .child(board(lines, k))
}

/// The Notch pill over its stage, as the settings preview draws it.
fn preview(s: &App, k: &Kit, width: f32) -> El {
    let prefs = super::notch_prefs(s);
    let sky = crate::desk::read().sky;
    let state = super::island::Pill::pick(
        &prefs,
        super::island::Told {
            sky: matches!(sky, crate::desk::Sky::Known(_)),
            ..Default::default()
        },
    );
    let zoom = s.set.zoom.unwrap_or(prefs.zoom);
    let size = (state.width(&prefs), super::island::PILL.1);
    let pill = row()
        .size(size.0, size.1)
        .center()
        .child(super::notch::idle_line(&prefs, &sky, &s.island));
    let pill = super::notch::shell_shape(pill, &prefs, size, 0.0, false)
        .origin(0.5, 0.0)
        .scale(zoom.min((width - 24.0) / size.0));
    let (glyph, label) = if prefs.idle_text {
        (&ui::EYE, t("Hide idle text"))
    } else {
        (&ui::EYE_OFF, t("Show idle text"))
    };
    let visibility = super::parts::btn(Some(glyph), label, super::parts::Look::Outline, true, k)
        .key("notch-idle-text")
        .on_press(move |s: &mut App| {
            save(
                s,
                "notch.idle_text",
                if prefs.idle_text { "false" } else { "true" },
            );
        });
    col()
        .w_full()
        .gap(10.0)
        .child(
            row()
                .w_full()
                .center_y()
                .child(ui::eyebrow(t("Preview"), k))
                .child(spacer())
                .child(visibility),
        )
        .child(
            col()
                .w_full()
                .h(168.0)
                .pt(prefs.gap() * zoom)
                .radius(14.0)
                .clip_rounded(14.0)
                .items_center()
                .fill(ui::rgb("#3a3f4b"))
                .child(pill),
        )
}

/// Fills the name and city fields from the saved settings the first time the page shows.
pub fn load_settings(s: &mut App) {
    if !s.set.loaded {
        s.set.name = TextEdit::new(&saved(s, NAME, ""));
        s.set.city = TextEdit::new(&saved(s, CITY, ""));
        super::morning_brief::load_form(s);
        s.set.autostart = crate::autostart::enabled();
        s.set.loaded = true;
    }
    if s.set.safety.status.is_none() {
        super::settings_backup::refresh(s);
    }
}

pub fn select_settings(s: &mut App, section: usize) {
    save_name(s);
    s.set.section = section;
    s.set.said = None;
    // Saving replaces the editor. Until then, keep edits across navigation.
    if section == 1 { super::morning_brief::load_form(s); }
    if section == 1 && s.set.city.history_len().0 == 0 {
        s.set.city = TextEdit::new(saved(s, CITY, ""));
    }
}

/// `room` is the width beside the sidebar. A small window keeps only the icons of the
/// section list.
pub fn settings(s: &App, k: &Kit, room: f32) -> El {
    let narrow = room < 648.0;
    let mut nav = col()
        .w(if narrow { 48.0 } else { 210.0 })
        .h_full()
        .px(10.0)
        .py(16.0)
        .gap(1.0)
        .border_sides([0.0, 1.0, 0.0, 0.0], k.c.border_muted);
    for (place, (group, items)) in NAV.iter().enumerate() {
        nav = nav.child(
            el().px(8.0)
                .pt(if place == 0 { 0.0 } else { 14.0 })
                .pb(6.0)
                .children((!narrow).then(|| ui::eyebrow(t(group), k))),
        );
        for (here, name, glyph) in *items {
            let here = *here;
            let picked = s.set.section == here;
            let ink = if picked {
                ui::active_ink(k)
            } else {
                k.c.text_muted
            };
            let mut item = row()
                .w_full()
                .h(32.0)
                .px(8.0)
                .gap(8.0)
                .center_y()
                .radius(7.0)
                .hover_fill(k.c.hover)
                .role("button")
                .label(t(name).to_owned())
                .focusable(true)
                .press_on_return()
                .child(icon(glyph, if narrow { 15.0 } else { 16.0 }).color(ink))
                .children((!narrow).then(|| text(t(name)).font(face(13.0, 500.0)).color(ink)));
            if picked {
                item = item.fill(k.c.layer_02);
            }
            nav = nav.child(item.key(format!("set-nav-{here}")).on_press_tx(
                move |s: &mut App, tx: &mut Tx| {
                    tx.instant();
                    select_settings(s, here);
                },
            ));
        }
    }
    let section = match s.set.section {
        0 => appearance(s, k),
        1 => notch(s, k),
        2 => shortcuts(k),
        3 => super::desk_widgets::settings(s, k),
        4 => super::settings_system::workspace(s, k),
        5 => super::settings_backup::backup(s, k),
        AI => super::settings_ai::provider(s, k),
        26 => super::phone_capture::view(s,k),
        7 => super::settings_system::updates(s, k),
        9 => super::bot_whatsapp::view(s,k),
        _ => about(k),
    };
    let pictured = s.set.section == 1;
    let beside = pictured && room >= 1080.0;
    let mut lead = col().grow(1.0).w(0.0).max_w(720.0);
    if pictured && !beside {
        lead = lead.child(el().w_full().pb(20.0).child(preview(s, k, room - 290.0)));
    }
    let mut content = row().w_full().gap(32.0).child(lead.child(section));
    if beside {
        content = content.child(el().w(300.0).pt(70.0).child(preview(s, k, 300.0)));
    }
    let main = col()
        .grow(1.0)
        .w(0.0)
        .h_full()
        .min_h(0.0)
        .px(if narrow { 18.0 } else { 40.0 })
        .py(28.0)
        .scroll(rune::ScrollSpec::default())
        .child(content)
        .key(format!("settings-scroll-{}", s.set.section));
    row().w_full().h_full().child(nav).child(main)
}

#[cfg(test)]
#[path = "settings_whatsapp_tests.rs"]
mod whatsapp_beta_tests;
#[cfg(test)]
#[path = "settings_phone_tests.rs"]
mod phone_capture_tests;
