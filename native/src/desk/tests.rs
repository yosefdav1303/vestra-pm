use super::*;

#[test]
fn artwork_is_shared_until_the_track_or_source_changes() {
    let mut desk = Desk::default();
    let mut track = Media {
        source: "Spotify".into(),
        title: "One".into(),
        ..Default::default()
    };
    desk.set_media(Some(track.clone()));
    let cover = Cover(rune::Pixels::from_rgba(1, 1, vec![255; 4]), [1; 32]);
    assert!(desk.finish_cover(&track, cover.clone()));
    track.position = 10.;
    track.playing = true;
    desk.set_media(Some(track.clone()));
    assert_eq!(desk.cover.as_ref(), Some(&cover));
    let updated = Cover(rune::Pixels::from_rgba(1, 1, vec![128; 4]), [2; 32]);
    assert!(desk.finish_cover(&track, updated.clone()));
    assert_eq!(desk.cover.as_ref(), Some(&updated));
    for next in [
        Media {
            title: "Two".into(),
            ..track.clone()
        },
        Media {
            album: "Live".into(),
            ..track.clone()
        },
        Media {
            source: "Another player".into(),
            ..track.clone()
        },
    ] {
        desk.set_media(Some(next.clone()));
        assert!(desk.cover.is_none());
        assert!(!desk.finish_cover(&track, cover.clone()));
        assert!(desk.finish_cover(&next, cover.clone()));
    }
    desk.set_media(None);
    assert!(desk.cover.is_none());
    assert!(!desk.finish_cover(&track, cover));
}

#[test]
fn cover_decode_bounds_memory_and_rejects_broken_images() {
    let mut bytes = std::io::Cursor::new(Vec::new());
    image::RgbImage::new(640, 320)
        .write_to(&mut bytes, image::ImageFormat::Png)
        .unwrap();
    let cover = decode_cover(bytes.get_ref(), None).unwrap();
    assert_eq!(cover.0.size(), (160, 80));
    assert!(decode_cover(bytes.get_ref(), Some(cover.1)).is_none());
    assert!(decode_cover(bytes.get_ref(), Some([0; 32])).is_some());
    assert!(decode_cover(b"broken", None).is_none());
    let mut oversized = std::io::Cursor::new(Vec::new());
    image::RgbImage::new(4097, 1)
        .write_to(&mut oversized, image::ImageFormat::Png)
        .unwrap();
    assert!(decode_cover(oversized.get_ref(), None).is_none());
}

#[test]
fn lrc_lines_come_out_in_time_order_without_metadata() {
    let lines = parse_lrc("[ar:Artist]\n[00:12.50] second\n[00:01.00][01:00] first\nplain");
    let times: Vec<f64> = lines.iter().map(|(time, _)| *time).collect();
    assert_eq!(times, [1.0, 12.5, 60.0]);
    assert_eq!(lines[0].1, "first");
    assert_eq!(lines[1].1, "second");
    assert!(parse_lrc("").is_empty());
    assert_eq!(parse_lrc("[offset:+250]\n[00:03.50] early")[0].0, 3.25);
    assert_eq!(parse_lrc("[00:03.50] late\n[offset:-250]")[0].0, 3.75);
    assert!(parse_lrc("[00:NaN] invalid").is_empty());
}

#[test]
fn the_lyric_follows_the_song() {
    let desk = Desk {
        media: Some(Media {
            position: 13.0,
            duration: 100.0,
            ..Media::default()
        }),
        lyrics: Lyrics::Lines(parse_lrc("[00:01] one\n[00:12] two\n[00:20] three").into()),
        ..Desk::default()
    };
    assert_eq!(desk.lyric(), Some((Some("one"), "two", Some("three"))));
}

#[test]
fn stale_windows_timeline_advances_once_and_ignores_missing_or_future_stamps() {
    let now = Duration::from_secs(1_800_000_000);
    let stamp = 134_444_736_000_000_000;
    assert_eq!(timeline_age(0, now), 0.0);
    assert_eq!(timeline_age(stamp + 10_000_000, now), 0.0);
    let age = timeline_age(stamp - 25_000_000, now);
    assert_eq!(age, 2.5);
    let desk = Desk {
        media: Some(Media {
            playing: true,
            position: 10.0 + age,
            duration: 60.0,
            ..Media::default()
        }),
        lyrics: Lyrics::Lines(parse_lrc("[00:12] first\n[00:12.75] second").into()),
        ..Desk::default()
    };
    assert_eq!(desk.lyric_timing(), (1, Some(Duration::from_millis(250))));
}

#[test]
fn a_late_response_cannot_replace_the_new_songs_lyrics() {
    let mut shared = Shared {
        song: Some(("artist".into(), "next".into())),
        ..Shared::default()
    };
    let lines = Lyrics::Lines(parse_lrc("[00:01] next").into());
    assert!(shared.finish_lyrics(("artist".into(), "next".into()), lines.clone()));
    assert!(!shared.finish_lyrics(("artist".into(), "previous".into()), Lyrics::None));
    assert_eq!(shared.desk.lyrics, lines);
}

#[test]
fn redraw_at_each_cue_between_player_samples() {
    let mut desk = Desk {
        media: Some(Media {
            playing: true,
            duration: 60.0,
            ..Media::default()
        }),
        lyrics: Lyrics::Lines(
            parse_lrc("[00:00.25] first\n[00:00.50] second\n[00:00.75] last").into(),
        ),
        ..Desk::default()
    };
    let quarter = Some(Duration::from_millis(250));
    assert_eq!(desk.lyric_timing(), (0, quarter));
    assert_eq!(desk.lyric(), None);
    desk.media.as_mut().unwrap().position = 0.25;
    assert_eq!(desk.lyric_timing(), (1, quarter));
    assert_eq!(desk.lyric().unwrap().1, "first");
    desk.media.as_mut().unwrap().position = 0.75;
    assert_eq!(desk.lyric_timing(), (3, None));
    let media = desk.media.as_mut().unwrap();
    media.position = 0.5;
    media.playing = false;
    assert_eq!(desk.lyric_timing(), (2, None));
    assert_eq!(desk.lyric().unwrap().1, "second");
    desk.media.as_mut().unwrap().playing = true;
    assert_eq!(desk.lyric_timing(), (2, quarter));
    desk.heard = Some(Instant::now() - Duration::from_millis(300));
    assert_eq!(desk.lyric().unwrap().1, "last");
    assert_eq!(desk.lyric_timing(), (3, None));
}

#[test]
fn district_names_fall_back_to_the_city() {
    assert_eq!(
        city_names("Kota Jakarta Selatan"),
        ["Kota Jakarta Selatan", "Jakarta Selatan", "Jakarta"]
    );
    let places = [
        serde_json::json!({"name": "London", "country": "United Kingdom"}),
        serde_json::json!({"name": "London", "admin1": "Ontario", "country": "Canada"}),
    ];
    let place = resolve("London, Ontario", |_| Ok(places.to_vec()))
        .unwrap()
        .unwrap();
    assert_eq!(place["country"], "Canada");
    assert!(
        resolve("London Ontario nowhere", |_| Ok(places.to_vec()))
            .unwrap()
            .is_none()
    );
}

#[test]
fn weather_matches_unaccented_input_and_keeps_display_accents() {
    let lookup = |_: &str| {
        Ok(vec![
            serde_json::json!({"name":"São Paulo","country":"Brasil"}),
        ])
    };
    let place = resolve("Sao Paulo", lookup).unwrap().unwrap();
    assert_eq!(place_label(&place).unwrap(), "São Paulo, Brasil");
    assert!(resolve("Sao Paolo", lookup).unwrap().is_none());
}

#[test]
fn country_qualifiers_match_both_localizations() {
    let lookup = |name: &str, language: &str| {
        let country = if language == "id" { "Jepang" } else { "Japan" };
        Ok(if name == "Tokyo" {
            vec![serde_json::json!({"name":"Tokyo","country":country})]
        } else {
            vec![]
        })
    };
    for name in ["Tokyo, Japan", "Tokyo, Jepang"] {
        assert_eq!(
            resolve_localized(name, lookup).unwrap().unwrap()["name"],
            "Tokyo"
        );
    }
    assert!(
        resolve_localized("Tokyo, Canada", lookup)
            .unwrap()
            .is_none()
    );
}

#[test]
fn named_district_must_match_the_neighbourhood() {
    let lookup = |name: &str| {
        Ok(match name {
            "cikoko" => vec![
                serde_json::json!({"name":"Cikokol","admin2_id":42}),
                serde_json::json!({"name":"Cikoko","admin2":"Kotamadya Jakarta Selatan",
                "admin2_id":1642905,"latitude":-6.24528,"longitude":106.85356}),
            ],
            "pancoran" => vec![
                serde_json::json!({"name":"Pancoran","admin2_id":1637365}),
                serde_json::json!({"name":"Pancoran","admin2_id":1642905,"latitude":-6.2489,"longitude":106.8382}),
            ],
            _ => vec![],
        })
    };
    let found = resolve("cikoko pancoran", lookup).unwrap().unwrap();
    assert_eq!(place_label(&found).unwrap(), "Cikoko, Jakarta Selatan");
    assert_eq!(found["latitude"], -6.24528);
    for invalid in ["cikoko palsu", "cikoko jakarta palsu", "pancoran", "cikok"] {
        assert!(resolve(invalid, lookup).unwrap().is_none());
    }
}

#[test]
fn reads_an_open_meteo_forecast() {
    let forecast = serde_json::json!({
        "timezone":"Asia/Jakarta",
        "current": {"time":"2026-12-07T13:45", "temperature_2m": 30.4, "apparent_temperature": 35.0,
            "relative_humidity_2m": 70.0, "weather_code": 2, "is_day": 1},
        "daily": {"temperature_2m_max": [32.0], "temperature_2m_min": [25.0]},
        "hourly": {
            "time": ["2026-12-07T13:00", "2026-12-07T14:00", "2026-12-07T15:00"],
            "temperature_2m": [30.0, 31.0, 29.0],
            "weather_code": [2, 61, 3],
            "is_day": [1, 1, 1],
            "precipitation_probability": [10.0, 40.0, 80.0]
        }
    });
    let weather = weather_from("Jakarta", &forecast).unwrap();
    assert_eq!((weather.temperature, weather.code), (30.4, 2));
    assert_eq!(weather.local_time, "13:45 WIB");
    assert_eq!(weather.humidity, 70.0);
    assert_eq!((weather.high, weather.low), (Some(32.0), Some(25.0)));
    assert_eq!(weather.rain, Some(40.0));
    assert_eq!(weather.hours[0].hour, 14);
    assert_eq!(weather.hours[0].rain, Some(80.0));
    assert_eq!(sky_name(weather.hours[0].code), "Rain");
    let mut later = forecast;
    later["current"]["time"] = "2026-12-07T14:15".into();
    let next = weather_from("Jakarta", &later).unwrap();
    assert_eq!(next.rain, Some(80.0));
    assert_eq!(next.hours[0].hour, 15);
    assert_eq!(next.hours[0].rain, None);
    assert!(weather_from("Jakarta", &serde_json::json!({})).is_none());
}

#[test]
fn untimed_lines_stay_inside_the_songs_middle() {
    let times = spread_plain(10, 200.0);
    assert_eq!(times.len(), 10);
    assert!((times[0] - 14.0).abs() < 0.001);
    assert!((times[9] - 186.0).abs() < 0.001);
    assert!(spread_plain(0, 200.0).is_empty());
    assert!(spread_plain(3, 0.0).is_empty());
}
