use super::*;

#[test]
fn lrc_lines_come_out_in_time_order_without_metadata() {
    let lines = parse_lrc("[ar:Artist]\n[00:12.50] second\n[00:01.00][01:00] first\nplain");
    let times: Vec<f64> = lines.iter().map(|(time, _)| *time).collect();
    assert_eq!(times, [1.0, 12.5, 60.0]);
    assert_eq!(lines[0].1, "first");
    assert_eq!(lines[1].1, "second");
    assert!(parse_lrc("").is_empty());
}

#[test]
fn the_lyric_follows_the_song() {
    let desk = Desk {
        media: Some(Media {
            position: 13.0,
            duration: 100.0,
            ..Media::default()
        }),
        lyrics: Lyrics::Lines(parse_lrc("[00:01] one\n[00:12] two\n[00:20] three")),
        ..Desk::default()
    };
    assert_eq!(desk.lyric(), Some((Some("one"), "two", Some("three"))));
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
    let place = best_place("London Ontario", "London", &places).unwrap();
    assert_eq!(place["country"], "Canada");
}

#[test]
fn reads_an_open_meteo_forecast() {
    let forecast = serde_json::json!({
        "current": {"temperature_2m": 30.4, "apparent_temperature": 35.0,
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
    assert_eq!((weather.high, weather.low), (Some(32.0), Some(25.0)));
    assert_eq!(weather.rain, Some(40.0));
    assert_eq!(weather.hours[0].hour, 14);
    assert_eq!(weather.hours[0].rain, Some(80.0));
    assert_eq!(sky_name(weather.hours[0].code), "Rain");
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
