//! The Notch's views of the desk: the weather card, the song with its lyrics, and the device.

use rune::{El, Tx, col, el, icon, row, text};
use rune_kit::{Kit, TextInput};

use super::notch::{CITY, HOT, INK, boxed, divider, face, hint, ink, meter, text_link, tool};
use super::notch_style::{self, WeatherIcons, WeatherSlot};
use crate::desk::{Hour, Lyrics, Sky, Weather, sky_name};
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

/// Whether a forecast hour is a wet one: likely rain, or a rain code where no chance is given.
fn wet(hour: &Hour) -> bool {
    hour.rain
        .map_or_else(|| raining(hour.code), |chance| chance >= 50.0)
}

fn raining(code: i64) -> bool {
    matches!(code, 51..=67 | 80..=82 | 95..=99)
}

/// The hour rain starts, when it is dry now and the next hours turn wet.
pub(super) fn rain_start(weather: &Weather) -> Option<u8> {
    if raining(weather.code) {
        return None;
    }
    weather
        .hours
        .iter()
        .find(|hour| wet(hour))
        .and_then(|hour| u8::try_from(hour.hour).ok())
}

/// What the hours ahead mean for going out, in one line.
fn advice(weather: &Weather) -> String {
    let clock = |hour: i64| format!("{:02}:00", hour.rem_euclid(24));
    let hours = &weather.hours;
    if raining(weather.code) {
        return match hours.iter().find(|hour| !wet(hour)) {
            Some(dry) => format!("{} {}.", t("Rain now. It should clear by"), clock(dry.hour)),
            None => t("Rain for the next few hours.").to_owned(),
        };
    }
    let Some(start) = hours.iter().position(wet) else {
        return t("No rain expected in the next few hours.").to_owned();
    };
    let from = clock(hours[start].hour);
    match hours[start..].iter().find(|hour| !wet(hour)) {
        Some(dry) => format!(
            "{} {from}. {} {}.",
            t("Rain from"),
            t("Leave before then, or after"),
            clock(dry.hour)
        ),
        None => format!("{} {from}. {}", t("Rain from"), t("Leave before then.")),
    }
}

fn known(weather: &Weather, frame: usize, style: WeatherIcons) -> El {
    let quiet = |words: String| text(words).font(face(11.5, 500.0)).color(ink(0.62));
    let mut more = Vec::new();
    if let (Some(high), Some(low)) = (weather.high, weather.low) {
        more.push(format!(
            "{} {}  {} {}",
            t("H"),
            degrees(high),
            t("L"),
            degrees(low)
        ));
    }
    more.push(format!(
        "{} {}%",
        t("Humidity"),
        weather.humidity.round() as i64
    ));
    let now = row()
        .w(236.0)
        .gap(14.0)
        .center_y()
        .child(notch_style::weather(
            weather.code,
            weather.day,
            frame,
            style,
            WeatherSlot::Current,
        ))
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .child(
                    row()
                        .gap(6.0)
                        .center_y()
                        .child(
                            text(degrees(weather.temperature))
                                .font(ui::display(34.0, 750.0))
                                .color(rune::Color::WHITE),
                        )
                        .child(
                            tool(&ui::PENCIL, t("Change city").to_owned())
                                .on_press(|s: &mut App| {
                                    let city = s.store.setting(CITY).unwrap_or_default();
                                    s.island.city = rune::TextEdit::new(city);
                                    s.island.city_edit = true;
                                })
                                .key("notch-city-edit"),
                        ),
                )
                .child(
                    hint(format!(
                        "{} · {} {}",
                        weather.city,
                        t("Feels"),
                        degrees(weather.feels_like)
                    ))
                    .truncate(),
                )
                .child(quiet(t(sky_name(weather.code)).to_owned()).truncate())
                .child(quiet(more.join(" · ")).truncate()),
        );
    let mut ahead = col().grow(1.0).min_w(0.0).gap(9.0);
    if !weather.hours.is_empty() {
        let mut hours = row().w_full().gap(6.0);
        for hour in &weather.hours {
            let mut cell = col()
                .grow(1.0)
                .w(0.0)
                .gap(4.0)
                .items_center()
                .child(quiet(format!("{:02}:00", hour.hour)))
                .child(notch_style::weather(
                    hour.code,
                    hour.day,
                    frame,
                    style,
                    WeatherSlot::Hourly,
                ))
                .child(
                    text(degrees(hour.temperature))
                        .font(face(12.5, 650.0))
                        .color(ui::rgb(INK)),
                );
            if let Some(rain) = hour.rain {
                cell = cell.child(quiet(format!("{}%", rain.round() as i64)));
            }
            hours = hours.child(cell);
        }
        ahead = ahead.child(hours).child(
            row()
                .w_full()
                .gap(7.0)
                .center_y()
                .child(icon(&ui::CLOUD_RAIN, 14.0).color(ui::rgb(super::notch::BLUE)))
                .child(
                    text(advice(weather))
                        .font(face(12.5, 550.0))
                        .color(ui::rgb(INK))
                        .truncate(),
                ),
        );
    }
    row()
        .w_full()
        .h_full()
        .gap(20.0)
        .center_y()
        .child(now)
        .child(divider())
        .child(ahead)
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
    let word = |name: &'static str| text_link(t(name));
    let mut form = boxed(
        &ui::CLOUD_SUN,
        TextInput::new(&s.island.city)
            .placeholder(t("Your city for weather, e.g. Jakarta"))
            .on_edit(|s: &mut App| &mut s.island.city)
            .on_submit(save_city),
        k,
        34.0,
        "notch-field",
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
                .color(ui::rgb(super::notch::RED))
                .wrap(),
        );
    }
    card
}

fn minutes(seconds: f64) -> String {
    let whole = seconds.max(0.0) as i64;
    format!("{}:{:02}", whole / 60, whole % 60)
}

/// The album cover, or a disc where the player gives none.
pub(super) fn cover(s: &App, size: f32, round: f32) -> El {
    let art = el()
        .size(size, size)
        .radius(round)
        .clip_rounded(round)
        .center()
        .fill(ink(0.08));
    match &s.island.desk.cover {
        Some(cover) => art.child(
            el().w_full()
                .h_full()
                .pixels_fit(&cover.0, rune::SurfaceFit::Fill),
        ),
        None => art.child(icon(&ui::DISC, size * 0.6).color(ink(0.65))),
    }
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
        .size(32.0, 32.0)
        .radius(16.0)
        .center()
        .fill(ink(0.96))
        .hover_fill(ink(0.85))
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
    let controls = row()
        .w_full()
        .gap(4.0)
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
        .child(el().grow(1.0))
        .child(visibility)
        .child(
            tool(
                &ui::LOCK_OPEN,
                t("Keep the Notch open on lyrics").to_owned(),
            )
            .on_press_tx(|s: &mut App, tx: &mut Tx| {
                super::settings::save(s, "notch.media_lyrics_lock", "true");
                super::island::fit(s, tx);
            })
            .key("media-lyrics-lock"),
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
        .child(meter(share, ui::rgb(HOT)))
        .child(small(minutes(media.duration)));
    // The lock leaves the lyrics alone in the panel, to be read from across a room.
    let alone = s.island.shell.prefs.lyrics_lock;
    let (sung_size, near_size) = if alone { (22.0, 14.0) } else { (15.0, 12.0) };
    // Alone, the lines sit in the middle of the panel; beside the player they start at one edge.
    let align = if alone {
        rune::Align::Center
    } else {
        rune::Align::Start
    };
    let moving = media.playing && !s.island.reduced_motion.get();
    let near = |words: &str, alpha: f32| {
        text(words.to_owned())
            .font(face(near_size, 400.0))
            .color(ink(alpha))
            .w_full()
            .truncate()
            .align(align)
    };
    let mut lyrics = col().grow(1.0).min_w(0.0).justify_center();
    if alone {
        lyrics = lyrics.center();
    }
    match (&desk.lyrics, desk.lyric()) {
        (Lyrics::Loading, _) => lyrics = lyrics.child(small(t("Looking for lyrics…").to_owned())),
        (Lyrics::Lines(lines), sung) if !lines.is_empty() => {
            let (before, line, after) = sung.unwrap_or((None, "", lines.first().map(|l| &*l.1)));
            let mut sung_line = row().w_full().gap(9.0).center_y();
            if moving && !alone {
                sung_line = sung_line.child(bars());
            }
            let mut lines_view = col()
                .w_full()
                .gap(5.0)
                .child(near(before.unwrap_or(" "), 0.5))
                .child(
                    sung_line.child(
                        el().grow(1.0).min_w(0.0).child(
                            text(line.to_owned())
                                .font(face(sung_size, 700.0))
                                .color(rune::Color::WHITE)
                                .w_full()
                                .truncate()
                                .align(align),
                        ),
                    ),
                )
                .child(near(after.unwrap_or(" "), 0.62));
            if media.playing {
                lines_view = roll(lines_view, s.island.lyric_cues);
            }
            lyrics = lyrics.child(lines_view);
        }
        _ => {
            lyrics = lyrics.child(small(t("No lyrics available for this song.").to_owned()));
        }
    }
    let mut playback = col()
        .w(252.0)
        .gap(6.0)
        .child(
            col()
                .w_full()
                .gap(1.0)
                .child(
                    text(or(&media.title, "Untitled"))
                        .font(face(14.5, 700.0))
                        .color(rune::Color::WHITE)
                        .truncate(),
                )
                .child(small(by).truncate()),
        )
        .child(controls)
        .child(bar);
    if let Some(output) = &desk.power.audio {
        playback = playback.child(
            row()
                .w_full()
                .gap(5.0)
                .center_y()
                .child(icon(&ui::AUDIO, 12.0).color(ink(0.6)))
                .child(small(or(output, "Active device")).max_w(230.0).truncate()),
        );
    }
    let body = row().w_full().h_full().center_y().gap(18.0);
    if alone {
        // Both sides take the same width, so the lines sit in the middle of the panel.
        const SIDE: f32 = 40.0;
        let mut right = row().w(SIDE).center_y().child(el().grow(1.0));
        if moving {
            right = right.child(bars());
        }
        return body
            .child(
                row().w(SIDE).center_y().child(
                    tool(&ui::LOCK, t("Let the Notch close").to_owned())
                        .on_press_tx(|s: &mut App, tx: &mut Tx| {
                            super::settings::save(s, "notch.media_lyrics_lock", "false");
                            super::island::fit(s, tx);
                        })
                        .key("media-lyrics-lock"),
                ),
            )
            .child(lyrics)
            .child(right);
    }
    body.child(cover(s, 96.0, 11.0))
        .child(playback)
        .child(divider())
        .child(lyrics)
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

/// Every picture draws the whole Notch again, so the bars take only a few a second.
const BAR_FPS: f32 = 8.0;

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
                        .fill(ui::rgb(INK))
                        .sequence(rune::Sequence::new(&WAVES[index]).repeating().fps(BAR_FPS))
                        .key(format!("notch-eq-{index}")),
                ),
        );
    }
    bars
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hour(hour: i64, rain: Option<f64>, code: i64) -> Hour {
        Hour {
            hour,
            temperature: 27.0,
            code,
            day: true,
            rain,
        }
    }

    #[test]
    fn rain_is_named_before_it_falls_and_never_while_it_does() {
        let mut weather = Weather {
            code: 1,
            hours: vec![
                hour(15, Some(10.0), 1),
                hour(16, Some(70.0), 61),
                hour(17, Some(80.0), 61),
                hour(18, Some(20.0), 3),
            ],
            ..Weather::default()
        };
        assert_eq!(rain_start(&weather), Some(16));
        assert_eq!(
            advice(&weather),
            "Rain from 16:00. Leave before then, or after 18:00."
        );
        weather.code = 61;
        assert_eq!(rain_start(&weather), None);
        assert_eq!(advice(&weather), "Rain now. It should clear by 15:00.");
        weather.code = 1;
        weather.hours.truncate(1);
        assert_eq!(rain_start(&weather), None);
        assert_eq!(advice(&weather), "No rain expected in the next few hours.");
        // Without a chance of rain the forecast's own code decides.
        weather.hours = vec![hour(23, None, 80)];
        assert_eq!(rain_start(&weather), Some(23));
        assert_eq!(advice(&weather), "Rain from 23:00. Leave before then.");
    }
}
