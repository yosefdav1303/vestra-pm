//! The Notch's views of the desk: the weather card, the song with its lyrics, and the device.

use rune::{El, Icon, Tx, col, el, icon, row, text};
use rune_kit::{Kit, TextInput};

use super::notch::{
    AMBER, CITY, INK, OK, action, boxed, buckets, face, hint, ink, stat, tool,
};
use crate::desk::{Lyrics, Sky, Weather, sky_name};
use crate::i18n::t;
use crate::{App, ui};

/// The icon for a WMO weather code.
/// The weather icon's slow float, as the React client's `wx-float`.
static FLOAT: [rune::Beat; 3] = [
    rune::Beat::new(0.0),
    rune::Beat::new(1.6).translate(0.0, -2.0),
    rune::Beat::new(3.2),
];

pub(super) fn sky_icon(code: i64, day: bool) -> &'static Icon {
    match code {
        0 | 1 if day => &ui::SUN,
        0 | 1 => &ui::MOON,
        2 => &ui::CLOUD_SUN,
        45 | 48 => &ui::CLOUD_FOG,
        51..=57 => &ui::CLOUD_DRIZZLE,
        61..=67 | 80..=82 => &ui::CLOUD_RAIN,
        71..=77 | 85 | 86 => &ui::CLOUD_SNOW,
        95.. => &ui::CLOUD_LIGHTNING,
        _ => &ui::CLOUD,
    }
}

fn save_city(s: &mut App, _: &mut Tx) {
    let city = s.island.city.text.trim().to_owned();
    if city.is_empty() {
        return;
    }
    let saved = s
        .store
        .write(|connection| vestra_core::write_setting(connection, CITY, &city));
    if saved.is_some() {
        s.island.city = rune::TextEdit::new("");
        s.island.city_edit = false;
        crate::desk::set_city(&city);
        // The same city again is asked again: that is how a failed load is retried.
        crate::desk::retry_sky();
    }
}

fn wash(code: Option<(i64, bool)>) -> rune::Color {
    match code {
        Some((0 | 1, true)) => ui::rgb("#e8b04a").alpha(0.24),
        Some((0 | 1, false)) => ui::rgb("#5b4fa8").alpha(0.3),
        _ => ui::rgb("#3f8fd6").alpha(0.22),
    }
}

fn band(code: Option<(i64, bool)>) -> El {
    row()
        .w_full()
        .min_h(34.0)
        .gap(10.0)
        .px(10.0)
        .py(8.0)
        .center_y()
        .radius(10.0)
        .border(1.0, ink(0.08))
        .linear_gradient(
            120.0_f32.to_radians(),
            [(0.0, wash(code)), (1.0, ink(0.04))],
        )
}

fn degrees(value: f64) -> String {
    format!("{}°", value.round() as i64)
}

fn known(weather: &Weather) -> El {
    let mut more = format!("{} {}", t("Feels"), degrees(weather.feels_like));
    if let (Some(high), Some(low)) = (weather.high, weather.low) {
        more.push_str(&format!(
            " · {} {} {} {}",
            t("H"),
            degrees(high),
            t("L"),
            degrees(low)
        ));
    }
    if let Some(rain) = weather.rain {
        more.push_str(&format!(" · {} {}%", t("Rain"), rain.round() as i64));
    }
    more.push_str(&format!(
        " · {} {}%",
        t("Humidity"),
        weather.humidity.round() as i64
    ));
    let head = band(Some((weather.code, weather.day)))
        .child(
            icon(sky_icon(weather.code, weather.day), 24.0)
                .color(ui::rgb(INK))
                .sequence(rune::Sequence::new(&FLOAT).repeating())
                .key("notch-sky-float"),
        )
        .child(
            text(degrees(weather.temperature))
                .font(ui::display(22.0, 800.0))
                .color(ui::rgb(INK)),
        )
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .child(
                    text(format!("{} · {}", t(sky_name(weather.code)), weather.city))
                        .font(face(12.0, 500.0))
                        .color(ui::rgb(INK))
                        .truncate(),
                )
                .child(
                    text(more)
                        .font(face(10.0, 450.0))
                        .color(ink(0.55))
                        .truncate(),
                ),
        )
        .child(
            tool(&ui::PENCIL, t("Change city").to_owned())
                .on_press(|s: &mut App| {
                    let city = s.store.setting(CITY).unwrap_or_default();
                    s.island.city = rune::TextEdit::new(city);
                    s.island.city_edit = true;
                })
                .key("notch-city-edit"),
        );
    let mut card = col().w_full().gap(6.0).child(head);
    if !weather.hours.is_empty() {
        let mut hours = row().w_full().gap(6.0);
        for hour in &weather.hours {
            hours = hours.child(
                col()
                    .grow(1.0)
                    .w(0.0)
                    .py(4.0)
                    .gap(1.0)
                    .items_center()
                    .radius(8.0)
                    .fill(ink(0.04))
                    .child(
                        text(format!("{:02}:00", hour.hour))
                            .font(face(9.5, 450.0))
                            .color(ink(0.5)),
                    )
                    .child(
                        row()
                            .gap(4.0)
                            .center_y()
                            .child(icon(sky_icon(hour.code, hour.day), 13.0).color(ui::rgb(INK)))
                            .child(
                                text(degrees(hour.temperature))
                                    .font(face(11.5, 700.0))
                                    .color(ui::rgb(INK)),
                            )
                            .child(
                                text(hour.rain.map_or_else(
                                    || "–".to_owned(),
                                    |rain| format!("{}%", rain.round() as i64),
                                ))
                                .font(face(9.5, 450.0))
                                .color(ui::rgb("#7fb2e8")),
                            ),
                    ),
            );
        }
        card = card.child(hours);
    }
    card
}

/// The weather row on the Today tab: the city's weather, or where to type the city.
pub(super) fn weather(s: &App, k: &Kit) -> El {
    let city = s.store.setting(CITY).unwrap_or_default();
    let sky = &s.island.desk.sky;
    if !s.island.city_edit && !city.is_empty() {
        match sky {
            Sky::Known(weather) => return known(weather),
            Sky::Loading | Sky::Unset => {
                return band(None).child(hint(t("Loading weather…")));
            }
            Sky::Missing | Sky::Failed => {}
        }
    }
    let word = |name: &'static str| {
        el().child(text(t(name)).font(face(11.0, 700.0)).color(ui::rgb(AMBER)))
            .role("button")
            .label(t(name))
    };
    let mut form = boxed(
        &ui::CLOUD_SUN,
        TextInput::new(&s.island.city)
            .placeholder(t("Your city for weather, e.g. Jakarta"))
            .on_edit(|s: &mut App| &mut s.island.city)
            .on_submit(save_city),
        k,
        34.0,
    )
    .child(word("Save").on_press_tx(save_city).key("notch-city-save"));
    if s.island.city_edit {
        form = form.child(
            word("Cancel")
                .on_press(|s: &mut App| s.island.city_edit = false)
                .key("notch-city-cancel"),
        );
    }
    let mut card = col().w_full().gap(6.0).child(form);
    if !s.island.city_edit && !city.is_empty() {
        let problem = if *sky == Sky::Missing {
            format!(
                "\"{city}\" {}",
                t("was not found. Try the nearest city, e.g. Jakarta.")
            )
        } else {
            t("Could not load the weather. Check the internet connection, then press Save again.")
                .to_owned()
        };
        card = card.child(
            text(problem)
                .font(face(11.0, 450.0))
                .color(ui::rgb("#f5857d"))
                .wrap(),
        );
    }
    card
}

fn minutes(seconds: f64) -> String {
    let whole = seconds.max(0.0) as i64;
    format!("{}:{:02}", whole / 60, whole % 60)
}

fn nothing_playing() -> El {
    col().w_full().grow(1.0).center().child(
        text(t(
            "Nothing is playing. Play a song in a Windows music app and its controls show up here.",
        ))
        .font(face(10.5, 450.0))
        .color(ink(0.5))
        .wrap()
        .align(rune::Align::Center),
    )
}

pub(super) fn media_tab(s: &App, accent: rune::Color) -> El {
    let desk = &s.island.desk;
    let Some(media) = &desk.media else {
        return nothing_playing();
    };
    let small = |words: String| text(words).font(face(10.5, 450.0)).color(ink(0.5));
    let or = |words: &str, fallback: &'static str| {
        if words.is_empty() {
            t(fallback).to_owned()
        } else {
            words.to_owned()
        }
    };
    let mut by = or(&media.artist, "Unknown artist");
    if !media.album.is_empty() {
        by.push_str(&format!(" · {}", media.album));
    }
    let play = el()
        .size(32.0, 28.0)
        .radius(14.0)
        .center()
        .fill(ui::rgb("#e5e5e5"))
        .child(
            icon(if media.playing { &ui::PAUSE } else { &ui::PLAY }, 14.0)
                .color(ui::rgb("#000000")),
        )
        .role("button")
        .label(t(if media.playing { "Pause" } else { "Play" }))
        .on_press(|_: &mut App| crate::desk::control("toggle"))
        .key("media-toggle");
    let head = row()
        .w_full()
        .gap(12.0)
        .child(
            el().size(76.0, 76.0)
                .radius(12.0)
                .center()
                .fill(accent)
                .child(icon(&ui::DISC, 26.0).color(ink(0.5))),
        )
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(2.0)
                .child(
                    text(or(&media.title, "Untitled"))
                        .font(face(14.0, 700.0))
                        .color(ui::rgb(INK))
                        .truncate(),
                )
                .child(small(by).truncate())
                .child(
                    row()
                        .gap(14.0)
                        .pt(8.0)
                        .center_y()
                        .child(
                            tool(&ui::SKIP_BACK, t("Previous").to_owned())
                                .on_press(|_: &mut App| crate::desk::control("previous"))
                                .key("media-previous"),
                        )
                        .child(play)
                        .child(
                            tool(&ui::SKIP, t("Up next").to_owned())
                                .on_press(|_: &mut App| crate::desk::control("next"))
                                .key("media-next"),
                        ),
                ),
        );
    let now = desk.position();
    let share = if media.duration > 0.0 {
        (now / media.duration).clamp(0.0, 1.0) as f32
    } else {
        0.0
    };
    let bar = row()
        .w_full()
        .gap(8.0)
        .center_y()
        .child(small(minutes(now)))
        .child(
            row()
                .grow(1.0)
                .h(3.0)
                .radius(2.0)
                .fill(ink(0.12))
                .child(
                    el().h(3.0)
                        .radius(2.0)
                        .fill(ui::rgb(INK))
                        .grow(share.max(0.0001)),
                )
                .child(el().grow((1.0 - share).max(0.0001))),
        )
        .child(small(minutes(media.duration)));
    let mut lyrics = col().w_full().min_h(62.0).py(6.0).gap(5.0).center();
    match (&desk.lyrics, desk.lyric()) {
        (Lyrics::Loading, _) => lyrics = lyrics.child(small(t("Looking for lyrics…").to_owned())),
        (Lyrics::Lines(lines), sung) if !lines.is_empty() => {
            let (before, line, after) = sung.unwrap_or((None, "", lines.first().map(|l| &*l.1)));
            lyrics = lyrics
                .child(small(before.unwrap_or(" ").to_owned()).truncate())
                .child(
                    text(line.to_owned())
                        .font(face(14.0, 700.0))
                        .color(ui::rgb(INK))
                        .wrap()
                        .align(rune::Align::Center),
                )
                .child(small(after.unwrap_or(" ").to_owned()).truncate());
        }
        _ => {
            lyrics = lyrics.child(small(t("No lyrics available for this song.").to_owned()));
        }
    }
    let mut body = col()
        .w_full()
        .grow(1.0)
        .gap(10.0)
        .child(head)
        .child(bar)
        .child(lyrics)
        .child(el().grow(1.0));
    if let Some(output) = &desk.power.audio {
        body = body.child(
            row().child(
                row()
                    .h(24.0)
                    .px(8.0)
                    .gap(6.0)
                    .center_y()
                    .radius(7.0)
                    .fill(ink(0.07))
                    .child(icon(&ui::AUDIO, 12.0).color(ink(0.6)))
                    .child(small(or(output, "Active device")).truncate()),
            ),
        );
    }
    body
}

pub(super) fn system_tab(s: &App) -> El {
    let found = buckets(&s.store.tasks);
    let power = &s.island.desk.power;
    let windows = cfg!(windows);
    let none = || "—".to_owned();
    let battery = match power.battery {
        Some(percent) => stat(
            if power.charging {
                &ui::BATTERY_CHARGING
            } else {
                &ui::BATTERY
            },
            "Battery",
            format!("{percent}%"),
            t(if power.charging {
                "charging"
            } else {
                "on battery"
            })
            .into(),
        ),
        None => stat(&ui::BATTERY, "Battery", none(), t("unavailable").into()),
    };
    let source = if windows {
        stat(
            &ui::POWER,
            "Power",
            if power.plugged {
                "AC".to_owned()
            } else {
                t("Battery").to_owned()
            },
            t("active power source").into(),
        )
    } else {
        stat(&ui::POWER, "Power", none(), t("unavailable").into())
    };
    let audio = match &power.audio {
        Some(name) => stat(
            &ui::AUDIO,
            "Audio",
            t("Active").into(),
            if name.is_empty() {
                t("active device").to_owned()
            } else {
                name.clone()
            },
        ),
        None => stat(&ui::AUDIO, "Audio", t("None").into(), t("no output").into()),
    };
    // The stat cards scroll when the panel is short; the Quick actions and their buttons
    // stay pinned under them so the rail never covers them.
    let stats = col()
        .w_full()
        .gap(8.0)
        .child(row().w_full().gap(8.0).child(battery).child(source))
        .child(row().w_full().gap(8.0).child(audio).child(stat(
            &ui::TASKS,
            "Open tasks",
            found.open.to_string(),
            format!("{} {}", found.overdue.len(), t("overdue")),
        )))
        .child(row().w_full().gap(8.0).child(speed_card()));
    col()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .gap(8.0)
        .child(
            col()
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(rune::ScrollSpec::default())
                .child(stats),
        )
        .child(
            row()
                .w_full()
                .h(20.0)
                .px(7.0)
                .center_y()
                .radius(5.0)
                .fill(ink(0.06))
                .border_sides([1.0, 1.0, 2.0, 1.0], ink(0.14))
                .child(
                    text(t("Quick actions"))
                        .font(face(9.0, 800.0))
                        .color(ink(0.55)),
                )
                .child(el().grow(1.0))
                .child(el().size(6.0, 6.0).radius(3.0).fill(ui::rgb(OK)))
                .child(el().w(4.0))
                .child(hint(format!(
                    "Local · {}",
                    chrono::Local::now().format("%H:%M")
                ))),
        )
        .child(
            row()
                .gap(6.0)
                .child(action(&ui::WINDOW, "Open Vestra", None))
                // NAV in settings.rs: App group is Appearance, Notch, Shortcuts — Notch is 1.
                .child(action(&ui::SETTINGS, "Notch settings", Some(crate::NotchJump::Settings(1))))
                .child(speed_button()),
        )
}

/// The three bars a playing song shows in the pill.
/// One equalizer bar's beat, as the React client's `eq` keyframes: down to 3 points and back.
const fn eq_beats(tall: f32) -> [rune::Beat; 3] {
    [
        rune::Beat::new(0.0),
        rune::Beat::new(0.9).translate(0.0, tall - 3.0),
        rune::Beat::new(1.8),
    ]
}

static EQ: [[rune::Beat; 3]; 3] = [eq_beats(5.0), eq_beats(11.0), eq_beats(7.0)];
const EQ_TALL: [f32; 3] = [5.0, 11.0, 7.0];

/// The three bars beside a lyric, bouncing like the React client's equalizer.
pub(super) fn bars() -> El {
    let bar = |index: usize| {
        let tall = EQ_TALL[index];
        el().size(2.0, 11.0).clip_rounded(1.0).pt(11.0 - tall).child(
            el().size(2.0, tall)
                .radius(1.0)
                .fill(ui::rgb(OK))
                .sequence(
                    rune::Sequence::new(&EQ[index])
                        .delay(index as f64 * 0.2)
                        .repeating(),
                )
                .key(format!("notch-eq-{index}")),
        )
    };
    row().gap(2.0).h(11.0).child(bar(0)).child(bar(1)).child(bar(2))
}

/// The speed test stat card: the latest result, or progress while a run is out.
fn speed_card() -> El {
    let (value, note) = match super::notch_speed::read() {
        super::notch_speed::Speed::Idle => ("—".to_owned(), t("tap Run speed test").to_owned()),
        super::notch_speed::Speed::Running => {
            ("…".to_owned(), t("measuring download").to_owned())
        }
        super::notch_speed::Speed::Done(mbps) => {
            (format!("{mbps:.1} Mbps"), t("download throughput").to_owned())
        }
        super::notch_speed::Speed::Failed => {
            (t("Failed").to_owned(), t("check the connection").to_owned())
        }
    };
    stat(&ui::GAUGE, "Speed test", value, note)
}

/// Starts a download measurement; a running test is left alone.
fn speed_button() -> El {
    row()
        .h(28.0)
        .px(10.0)
        .gap(7.0)
        .center()
        .radius(8.0)
        .fill(ink(0.07))
        .border(1.0, ink(0.1))
        .child(icon(&ui::GAUGE, 14.0).color(ink(0.9)))
        .child(
            text(t("Run speed test"))
                .font(face(11.5, 650.0))
                .color(ink(1.0)),
        )
        .role("button")
        .label(t("Run speed test"))
        .focusable(true)
        .press_on_return()
        .on_press(|_: &mut App| super::notch_speed::start())
        .key("notch-speed-test")
}
