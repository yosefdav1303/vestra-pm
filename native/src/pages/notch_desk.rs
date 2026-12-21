//! The Notch's views of the desk: the weather card, the song with its lyrics, and the device.

use rune::{El, Tx, col, el, icon, row, text};
use rune_kit::{Kit, TextInput};

use super::notch::{AMBER, CITY, INK, OK, boxed, face, hint, ink, tool};
use super::notch_style::{self, WeatherIcons, WeatherSlot};
use crate::desk::{Lyrics, Sky, Weather, sky_name};
use crate::i18n::t;
use crate::{App, ui};

fn save_city(s: &mut App, _: &mut Tx) {
    let city = s.island.city.text.trim().to_owned();
    if !city.is_empty() && set_weather_city(s, &city) {
        s.island.city = rune::TextEdit::new("");
        s.island.city_edit = false;
    }
}

pub(super) fn set_weather_city(s: &mut App, city: &str) -> bool {
    if s.store
        .write(|connection| vestra_core::write_setting(connection, CITY, city))
        .is_none()
    {
        return false;
    }
    crate::desk::set_city(city);
    if !city.is_empty() {
        crate::desk::retry_sky();
    }
    true
}

fn band() -> El {
    row().w_full().min_h(42.0).gap(12.0).py(10.0).center_y()
}

fn degrees(value: f64) -> String {
    format!("{}°", value.round() as i64)
}

fn known(weather: &Weather, frame: usize, style: WeatherIcons) -> El {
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
    let head = band()
        .child(notch_style::weather(
            weather.code,
            weather.day,
            frame,
            style,
            WeatherSlot::Current,
        ))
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
                    text(weather.city.clone())
                        .font(face(12.0, 500.0))
                        .color(ui::rgb(INK))
                        .wrap(),
                )
                .child(
                    text(format!(
                        "{} · {}",
                        t(sky_name(weather.code)),
                        weather.local_time
                    ))
                    .font(face(11.5, 500.0))
                    .color(ui::rgb(INK)),
                )
                .child(text(more).font(face(11.5, 450.0)).color(ink(0.68)).wrap()),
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
    let mut card = row().w_full().gap(12.0).center_y().child(head.w(308.0));
    if !weather.hours.is_empty() {
        let mut hours = row().grow(1.0).min_w(0.0).gap(6.0);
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
                        col()
                            .gap(5.0)
                            .items_center()
                            .child(notch_style::weather(
                                hour.code,
                                hour.day,
                                frame,
                                style,
                                WeatherSlot::Hourly,
                            ))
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
            Sky::Known(weather) => {
                return known(weather, s.island.frame, s.island.shell.prefs.weather_icons);
            }
            Sky::Loading | Sky::Unset => {
                return band().child(hint(t("Loading weather…")));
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
            t("Location unclear. Enter a city or add the region.").to_owned()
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
    col()
        .w_full()
        .h_full()
        .center()
        .gap(3.0)
        .child(icon(&ui::MUSIC, 30.0).color(ink(0.55)))
        .child(
            text(t("Nothing playing"))
                .font(face(16.0, 650.0))
                .color(ink(0.96)),
        )
        .child(
            text(t("Start a song or video to see playback controls."))
                .font(face(12.5, 480.0))
                .color(ink(0.68))
                .wrap()
                .align(rune::Align::Center),
        )
}

pub(super) fn media_tab(s: &App) -> El {
    let desk = &s.island.desk;
    let Some(media) = &desk.media else {
        return nothing_playing();
    };
    let small = |words: String| text(words).font(face(12.0, 450.0)).color(ink(0.7));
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
        .focusable(true)
        .press_on_return()
        .label(t(if media.playing { "Pause" } else { "Play" }))
        .on_press(|_: &mut App| crate::desk::control("toggle"))
        .key("media-toggle");
    let art = el()
        .size(52.0, 52.0)
        .radius(11.0)
        .clip_rounded(11.0)
        .center()
        .fill(ink(0.06));
    let art = match &desk.cover {
        Some(cover) => art.child(
            el().w_full()
                .h_full()
                .pixels_fit(&cover.0, rune::SurfaceFit::Fill),
        ),
        None => art.child(icon(&ui::DISC, 32.0).color(ink(0.65))),
    };
    let show_lyrics = s.island.shell.prefs.lyrics;
    let visibility = tool(
        if show_lyrics { &ui::EYE } else { &ui::EYE_OFF },
        t(if show_lyrics {
            "Hide lyrics when collapsed"
        } else {
            "Show lyrics when collapsed"
        })
        .to_owned(),
    )
    .on_press(move |s: &mut App| {
        super::settings::save(
            s,
            "notch.pill_lyrics",
            if show_lyrics { "false" } else { "true" },
        );
    })
    .key("media-lyrics-visibility");
    let head = row().w_full().gap(14.0).center_y().child(art).child(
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
                    .pt(1.0)
                    .center_y()
                    .child(
                        tool(&ui::SKIP_BACK, t("Previous").to_owned())
                            .on_press(|_: &mut App| crate::desk::control("previous"))
                            .key("media-previous"),
                    )
                    .child(play)
                    .child(
                        tool(&ui::SKIP, t("Next").to_owned())
                            .on_press(|_: &mut App| crate::desk::control("next"))
                            .key("media-next"),
                    )
                    .child(visibility)
                    .child(
                        tool(&ui::PANEL, t("Show lyrics only").to_owned())
                            .on_press(|s: &mut App| {
                                super::settings::save(s, "notch.media_lyrics_only", "true");
                            })
                            .key("media-lyrics-only"),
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
    let alone = s.island.shell.prefs.lyrics_only;
    // Lyrics on their own have the width of the panel; the lock is for reading across a room.
    let (sung_size, near_size) = match (alone, s.island.shell.prefs.lyrics_lock) {
        (true, true) => (22.0, 14.0),
        (true, false) => (18.0, 13.0),
        _ => (15.0, 11.0),
    };
    let near = |words: &str, alpha: f32| {
        text(words.to_owned())
            .font(face(near_size, 400.0))
            .color(ink(alpha))
            .truncate()
            .align(rune::Align::Center)
    };
    let mut lyrics = col().grow(1.0).min_w(0.0).center();
    match (&desk.lyrics, desk.lyric()) {
        (Lyrics::Loading, _) => lyrics = lyrics.child(small(t("Looking for lyrics…").to_owned())),
        (Lyrics::Lines(lines), sung) if !lines.is_empty() => {
            let (before, line, after) = sung.unwrap_or((None, "", lines.first().map(|l| &*l.1)));
            let mut lines_view = col()
                .w_full()
                .gap(5.0)
                .center()
                .child(near(before.unwrap_or(" "), 0.42))
                .child(
                    text(line.to_owned())
                        .font(face(sung_size, 700.0))
                        .color(ui::rgb(INK))
                        .truncate()
                        .align(rune::Align::Center),
                )
                .child(near(after.unwrap_or(" "), 0.65));
            if media.playing {
                lines_view = roll(lines_view, s.island.lyric_cues);
            }
            lyrics = lyrics.child(lines_view);
        }
        _ => {
            lyrics = lyrics.child(small(t("No lyrics available for this song.").to_owned()));
        }
    }
    let mut playback = col().w(274.0).gap(2.0).child(head).child(bar);
    if let Some(output) = &desk.power.audio {
        playback = playback.child(
            row()
                .w_full()
                .gap(4.0)
                .center_y()
                .child(icon(&ui::AUDIO, 11.0).color(ink(0.65)))
                .child(small(or(output, "Active device")).max_w(252.0).truncate()),
        );
    }
    let mut body = row().w_full().center_y().gap(14.0);
    let locked = s.island.shell.prefs.lyrics_lock;
    let lock = tool(
        if locked { &ui::LOCK } else { &ui::LOCK_OPEN },
        t(if locked {
            "Let the Notch close"
        } else {
            "Keep the Notch open on lyrics"
        })
        .to_owned(),
    )
    .on_press(move |s: &mut App| {
        super::settings::save(
            s,
            "notch.media_lyrics_lock",
            if locked { "false" } else { "true" },
        );
    })
    .key("media-lyrics-lock");
    let moving = media.playing && !s.island.reduced_motion.get();
    if alone {
        // Both sides take the same width, so the lines sit in the middle of the panel.
        const SIDE: f32 = 62.0;
        let mut right = row().w(SIDE).center_y().child(el().grow(1.0));
        if moving {
            right = right.child(bars());
        }
        return body
            .child(
                row()
                    .w(SIDE)
                    .gap(6.0)
                    .center_y()
                    .child(
                        tool(&ui::PANEL, t("Show player").to_owned())
                            .on_press(|s: &mut App| {
                                super::settings::save(s, "notch.media_lyrics_only", "false");
                            })
                            .key("media-lyrics-only"),
                    )
                    .child(lock),
            )
            .child(lyrics)
            .child(right);
    }
    body = body
        .child(playback)
        .child(super::notch::divider())
        .child(lyrics);
    if moving {
        body = body.child(bars());
    }
    body
}

/// Keep the current line readable from the first frame of each cue.
pub(super) fn roll(line: El, cue: usize) -> El {
    static ROLL: [rune::Beat; 3] = [
        rune::Beat::new(0.0)
            .translate(0.0, 7.0)
            .opacity(0.55)
            .scale(0.975),
        rune::Beat::new(0.13).translate(0.0, 1.0).opacity(0.95),
        rune::Beat::new(0.22),
    ];
    line.sequence(rune::Sequence::new(&ROLL).fps(30.0))
        .key(format!("notch-lyric-{cue}"))
}

const fn wave(height: f32, seconds: f64) -> [rune::Beat; 5] {
    [
        rune::Beat::new(0.0),
        rune::Beat::new(seconds * 0.24).translate(0.0, height - 3.0),
        rune::Beat::new(seconds * 0.48).translate(0.0, 1.0),
        rune::Beat::new(seconds * 0.69).translate(0.0, height * 0.46),
        rune::Beat::new(seconds),
    ]
}

pub(super) fn bars() -> El {
    const HEIGHT: [f32; 5] = [7., 11., 14., 10., 6.];
    static WAVES: [[rune::Beat; 5]; 5] = [
        wave(HEIGHT[0], 1.1),
        wave(HEIGHT[1], 0.82),
        wave(HEIGHT[2], 1.24),
        wave(HEIGHT[3], 0.94),
        wave(HEIGHT[4], 1.12),
    ];
    let mut bars = row().gap(2.0).h(14.0);
    for (index, height) in HEIGHT.iter().copied().enumerate() {
        bars = bars.child(
            el().size(2.0, 14.0)
                .clip_rounded(1.0)
                .pt(14.0 - height)
                .child(
                    el().size(2.0, height)
                        .radius(1.0)
                        .fill(ui::rgb(OK))
                        .sequence(rune::Sequence::new(&WAVES[index]).repeating().fps(20.0))
                        .key(format!("notch-eq-{index}")),
                ),
        );
    }
    bars
}
