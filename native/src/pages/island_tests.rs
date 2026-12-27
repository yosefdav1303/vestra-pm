use super::*;

#[test]
fn restoring_a_hidden_or_dodged_notch_refits_and_redraws_the_pill() {
    for minimized in [true, false] {
        let mut state = shell(Behavior::Dodge);
        state.display_width = 1280.0;
        state.minimized = minimized;
        state.mode = Mode::Dodged;
        state.approach = Some((18.0, Instant::now()));
        state.hover = Some(Event::Entered(Some(18.0)));
        state.size = (700.0, 300.0);
        state.shape = (100.0, 3.0);
        state.restore();
        assert!(!state.minimized && state.redraw);
        assert!(state.approach.is_none() && state.hover.is_none());
        assert_eq!(state.mode, Mode::Pill);
        assert_eq!(state.size, (0.0, 0.0));
        assert_eq!(state.shape, (0.0, 0.0));
        assert_eq!(state.display_width, 1280.0);
        assert_eq!(state.prefs.behavior, Behavior::Dodge);
    }
}

#[test]
fn opening_prefers_running_timer_then_playback_then_the_saved_tab() {
    let prefs = Prefs {
        first_tab: 4,
        ..Prefs::default()
    };
    let mut track = crate::desk::Media {
        playing: true,
        ..Default::default()
    };
    assert_eq!(prefs.opening_tab(true, Some(&track)), 2);
    assert_eq!(prefs.opening_tab(true, None), 2);
    assert_eq!(prefs.opening_tab(false, Some(&track)), 3);
    track.playing = false;
    assert_eq!(prefs.opening_tab(false, Some(&track)), 4);
    assert_eq!(prefs.opening_tab(false, None), 4);
}

#[test]
fn a_quick_return_resumes_calendar_on_each_hover_path() {
    for behavior in [Behavior::Dodge, Behavior::Hide, Behavior::Always] {
        for exit in [Event::Left, look(false, false)] {
            let mut notch = shell(behavior);
            notch.step(Event::Open, true);
            notch.step(exit, true);
            assert_eq!(notch.mode, Mode::Pill);
            notch.step(Event::Entered(Some(0.0)), true);
            if behavior == Behavior::Hide {
                notch.since = Instant::now() - OPEN_AFTER;
                notch.step(Event::Tick, true);
            }
            assert!(notch.open());
            let close = Instant::now() - Duration::from_secs(29);
            assert_eq!(notch.tab_on_open(true, None, Some((4, close))), 4);
        }
    }
}

#[test]
fn expiry_or_deliberate_close_restores_normal_tab_priority() {
    let mut notch = shell(Behavior::Always);
    let track = crate::desk::Media {
        playing: true,
        ..Default::default()
    };
    notch.step(Event::Open, true);
    notch.step(Event::Left, true);
    notch.step(look(true, false), true);
    let expired = Instant::now() - Duration::from_secs(30);
    assert_eq!(
        notch.tab_on_open(false, Some(&track), Some((4, expired))),
        3
    );
    notch.step(Event::Handle, true);
    notch.step(Event::Open, true);
    assert_eq!(notch.tab_on_open(true, Some(&track), None), 2);
}

#[test]
fn a_quick_return_on_one_notch_resumes_calendar_on_another() {
    let other = shell(Behavior::Dodge);
    let close = Instant::now() - Duration::from_secs(2);
    assert_eq!(other.tab_on_open(true, None, Some((4, close))), 4);

    let expired = Instant::now() - Duration::from_secs(30);
    assert_eq!(other.tab_on_open(true, None, Some((4, expired))), 2);
}

#[test]
fn pointer_closes_are_shared_and_handles_forget_them() {
    for exit in [Event::Left, look(false, false)] {
        record_pointer_close(exit, 4);
        let close = take_pointer_close().expect("pointer close is remembered");
        assert_eq!(close.0, 4);
        assert!(close.1.elapsed() < RESUME_TAB_FOR);
    }

    record_pointer_close(Event::Left, 4);
    record_pointer_close(Event::Handle, 0);
    assert!(take_pointer_close().is_none());
}

#[test]
fn summoning_ask_keeps_the_panel_open_until_the_pointer_visits() {
    for behavior in [Behavior::Dodge, Behavior::Hide, Behavior::Always] {
        let mut notch = shell(behavior);
        notch.step(Event::Summon, true);
        notch.step(look(false, false), true);
        notch.step(Event::Left, true);
        assert_eq!(notch.mode, Mode::Open);
        notch.step(Event::Entered(Some(12.0)), true);
        notch.step(Event::Left, true);
        assert_eq!(notch.mode, Mode::Pill);
        notch.step(Event::Open, true);
        assert_eq!(notch.mode, Mode::Open);
    }
}

#[test]
fn pinned_ask_waits_for_an_outside_click_instead_of_hover_loss() {
    for behavior in [Behavior::Dodge, Behavior::Hide, Behavior::Always] {
        let mut notch = shell(behavior);
        notch.step(Event::Open, true);
        notch.pinned = true;
        notch.step(Event::Left, true);
        assert_eq!(notch.mode, Mode::Open);
        notch.step(look(false, false), true);
        assert_eq!(notch.mode, Mode::Open);
        notch.step(Event::OutsideClick, true);
        assert_eq!(notch.mode, Mode::Pill);
    }
}

#[test]
fn the_unpinned_panel_still_closes_when_the_pointer_leaves() {
    let mut notch = shell(Behavior::Always);
    notch.step(Event::Open, true);
    notch.step(Event::Left, true);
    assert_eq!(notch.mode, Mode::Pill);
}

fn shell(behavior: Behavior) -> Shell {
    Shell {
        prefs: Prefs {
            behavior,
            ..Prefs::default()
        },
        ..Shell::default()
    }
}

#[test]
fn step_aside_keeps_the_pill_visible_on_the_way_to_the_top() {
    let mut notch = shell(Behavior::Dodge);
    notch.step(Event::Entered(Some(32.0)), true);
    assert_eq!(notch.mode, Mode::Pill);
    assert_eq!(notch.wake(true), Some(APPROACH_CHECK));
    notch.approach.as_mut().unwrap().1 -= DODGE_PAUSE;
    notch.step(look(true, false), true);
    assert_eq!(notch.mode, Mode::Pill);
    notch.approach.as_mut().unwrap().1 -= DODGE_PAUSE;
    notch.step(Event::Entered(Some(8.0)), true);
    assert_eq!(notch.mode, Mode::Pill);
    notch.step(look(true, true), true);
    assert_eq!(notch.mode, Mode::Open);
    assert!(notch.approach.is_none());
}

#[test]
fn step_aside_cancels_a_pending_dodge_when_the_pointer_leaves() {
    for exit in [Event::Left, look(false, false)] {
        let mut notch = shell(Behavior::Dodge);
        notch.step(look(true, false), true);
        notch.approach.as_mut().unwrap().1 -= DODGE_PAUSE;
        notch.step(exit, true);
        notch.step(Event::Tick, true);
        assert_eq!(notch.mode, Mode::Pill);
        assert!(notch.approach.is_none());
    }
}

#[test]
fn step_aside_dodges_from_below_and_opens_from_the_top_edge() {
    let mut notch = shell(Behavior::Dodge);
    notch.step(Event::Entered(Some(20.0)), true);
    notch.approach.as_mut().unwrap().1 -= DODGE_PAUSE;
    notch.step(look(true, false), true);
    assert_eq!(notch.mode, Mode::Dodged);
    notch.step(
        Event::Pointer {
            near_pill: true,
            on_panel: true,
            at_edge: false,
            pill_depth: None,
        },
        true,
    );
    assert_eq!(notch.mode, Mode::Dodged);
    notch.step(Event::Entered(Some(1.0)), true);
    assert_eq!(notch.mode, Mode::Open);
    notch.step(Event::Left, true);
    assert_eq!(notch.mode, Mode::Pill);

    let mut notch = shell(Behavior::Dodge);
    notch.step(Event::Entered(None), true);
    notch.step(
        Event::Pointer {
            near_pill: false,
            on_panel: false,
            at_edge: false,
            pill_depth: None,
        },
        true,
    );
    assert_eq!(notch.mode, Mode::Pill);
    notch.step(Event::Entered(Some(2.0)), true);
    assert_eq!(notch.mode, Mode::Open);
}

#[test]
fn open_on_hover_opens_at_once_and_closes_when_the_pointer_is_off_the_panel() {
    let mut notch = shell(Behavior::Always);
    notch.step(Event::Entered(Some(20.0)), true);
    assert_eq!(notch.mode, Mode::Open);
    notch.step(
        Event::Pointer {
            near_pill: false,
            on_panel: true,
            at_edge: false,
            pill_depth: None,
        },
        true,
    );
    assert_eq!(notch.mode, Mode::Open);
    notch.step(
        Event::Pointer {
            near_pill: false,
            on_panel: false,
            at_edge: false,
            pill_depth: None,
        },
        true,
    );
    assert_eq!(notch.mode, Mode::Pill);
}

#[test]
fn hide_when_idle_tucks_only_an_idle_untouched_pill() {
    let mut notch = shell(Behavior::Hide);
    notch.since = Instant::now() - TUCK_AFTER;
    notch.step(Event::Tick, false);
    assert_eq!(notch.mode, Mode::Pill);
    notch.step(Event::Tick, true);
    assert_eq!(notch.mode, Mode::Tucked);
    notch.step(Event::Entered(None), true);
    assert_eq!(notch.mode, Mode::Pill);
    notch.since = Instant::now() - OPEN_AFTER;
    notch.step(Event::Tick, true);
    assert_eq!(notch.mode, Mode::Open);
}

#[test]
fn settings_set_the_window_size_and_the_pill() {
    let prefs = Prefs::read(|key| {
        match key {
            "notch.style" => Some("island"),
            "notch.size" => Some("1.4"),
            "notch.pill_overdue" => Some("false"),
            _ => None,
        }
        .map(str::to_owned)
    });
    assert_eq!((prefs.style, prefs.zoom), (Style::Island, 1.4));
    let told = Told {
        overdue: 2,
        today: 1,
        lyric: true,
        ..Told::default()
    };
    assert_eq!(
        Pill::pick(&prefs, told),
        Pill::Tasks {
            overdue: 0,
            today: 1
        }
    );
    assert_eq!(
        Pill::pick(&Prefs::default(), told),
        Pill::Tasks {
            overdue: 2,
            today: 1
        }
    );
    let quiet = Told {
        overdue: 0,
        today: 0,
        ..told
    };
    assert_eq!(Pill::pick(&prefs, quiet), Pill::Lyric);
    let mut notch = Shell {
        prefs,
        ..Shell::default()
    };
    assert_eq!(notch.window(Pill::Idle), (102.0 * 1.4, 44.0 * 1.4));
    notch.mode = Mode::Open;
    assert_eq!(
        notch.window(Pill::Idle),
        (736.0 * 1.4, (PANEL.1 + 8.0) * 1.4)
    );
    notch.mode = Mode::Dodged;
    assert_eq!(notch.window(Pill::Idle), (102.0 * 1.4, 3.0));
}

#[test]
fn step_aside_opens_when_the_screen_says_the_pointer_is_at_the_top_edge() {
    let mut notch = shell(Behavior::Dodge);
    notch.step(Event::Entered(Some(20.0)), true);
    notch.approach.as_mut().unwrap().1 -= DODGE_PAUSE;
    notch.step(Event::Blind, true);
    notch.step(Event::Left, true);
    assert_eq!(notch.mode, Mode::Dodged);
    notch.step(
        Event::Pointer {
            near_pill: true,
            on_panel: true,
            at_edge: true,
            pill_depth: Some(0.0),
        },
        true,
    );
    assert_eq!(notch.mode, Mode::Open);
}

fn look(on_pill: bool, at_edge: bool) -> Event {
    Event::Pointer {
        near_pill: on_pill || at_edge,
        on_panel: on_pill || at_edge,
        at_edge,
        pill_depth: on_pill.then_some(if at_edge { 0.0 } else { 20.0 }),
    }
}

#[test]
fn step_aside_follows_the_screen_when_no_enter_arrives() {
    let mut notch = shell(Behavior::Dodge);
    // Entered from far below, then let back: the pointer now rests on the pill unheard.
    notch.step(Event::Entered(Some(60.0)), true);
    notch.step(look(false, false), true);
    assert_eq!(notch.mode, Mode::Pill);
    notch.step(look(true, false), true);
    assert_eq!(notch.mode, Mode::Pill);
    notch.approach.as_mut().unwrap().1 -= DODGE_PAUSE;
    notch.step(look(true, false), true);
    assert_eq!(notch.mode, Mode::Dodged);
    notch.step(Event::Entered(Some(20.0)), true);
    assert_eq!(notch.mode, Mode::Dodged);
    notch.step(look(true, true), true);
    assert_eq!(notch.mode, Mode::Open);
}

#[test]
fn open_on_hover_follows_the_screen_too() {
    let mut notch = shell(Behavior::Always);
    notch.step(look(true, false), true);
    assert_eq!(notch.mode, Mode::Open);
}

#[test]
fn the_size_slider_saves_any_percentage_within_its_range() {
    let zoom = |saved: &'static str| {
        Prefs::read(|key| (key == "notch.size").then(|| saved.to_owned())).zoom
    };
    assert_eq!(zoom("1.05"), 1.05);
    assert_eq!(zoom("0.85"), 0.85);
    assert_eq!(zoom("3"), 1.6);
    assert_eq!(zoom("0.1"), 0.6);
    assert_eq!(zoom("NaN"), 1.0);
}

#[test]
fn a_new_notch_defaults_to_plain_black() {
    assert_eq!(THEMES[DEFAULT_THEME].0, "black");
    assert_eq!(Prefs::default().theme, DEFAULT_THEME);
    let unknown = Prefs::read(|key| (key == "notch.theme").then(|| "unknown".to_owned()));
    assert_eq!(unknown.theme, DEFAULT_THEME);
}

#[test]
fn weather_icon_settings_distinguish_classic_lines_from_grayscale_art() {
    assert_eq!(Prefs::default().weather_icons, WeatherIcons::Color);
    for (value, expected) in [
        ("color", WeatherIcons::Color),
        ("gray", WeatherIcons::Grayscale),
        ("mono", WeatherIcons::Classic),
        ("unknown", WeatherIcons::Color),
    ] {
        let prefs = Prefs::read(|key| (key == "notch.weather_icons").then(|| value.to_owned()));
        assert_eq!(prefs.weather_icons, expected);
    }
}

#[test]
fn idle_modes_are_exclusive_and_weather_falls_back_to_clock() {
    let sky = Told {
        sky: true,
        ..Default::default()
    };
    let mut prefs = Prefs::read(|key| match key {
        "notch.theme" => Some("mocha".into()),
        "notch.pet" => Some("owl".into()),
        _ => None,
    });
    assert_eq!((prefs.theme, prefs.pet), (3, 4));
    assert_eq!(Pill::pick(&prefs, sky), Pill::Idle);
    prefs.idle = Idle::Clock;
    assert_eq!(Pill::pick(&prefs, sky), Pill::Clock);
    prefs.idle = Idle::Weather;
    assert_eq!(Pill::pick(&prefs, sky), Pill::Sky);
    assert_eq!(Pill::pick(&prefs, Told::default()), Pill::Clock);
    assert_eq!(
        Pill::pick(
            &prefs,
            Told {
                timing: true,
                ..sky
            }
        ),
        Pill::Focus
    );
    assert!(Pill::Clock.width(&prefs) < Pill::Idle.width(&prefs));
    assert!(Pill::Idle.width(&prefs) < Pill::Sky.width(&prefs));
}

#[test]
fn icons_only_shrinks_idle_states_and_keeps_active_feedback_readable() {
    let prefs = Prefs::read(|key| (key == "notch.idle_text").then(|| "false".into()));
    for pill in [Pill::Idle, Pill::Sky, Pill::Clock] {
        assert_eq!(pill.width(&prefs), 56.0);
    }
    for pill in [
        Pill::Level,
        Pill::Focus,
        Pill::Lyric,
        Pill::Tasks {
            overdue: 0,
            today: 1,
        },
        Pill::Tasks {
            overdue: 2,
            today: 1,
        },
    ] {
        assert_eq!(pill.width(&prefs), pill.width(&Prefs::default()));
    }
}

#[test]
fn the_turn_phase_flips_on_wall_clock_time() {
    let (resting, left) = turn_phase();
    assert!(left <= TASK_TURN + REST_TURN);
    assert!(left > Duration::ZERO);
    // The phase boundary is deterministic: two windows reading it moments apart agree.
    let (again, _) = turn_phase();
    assert_eq!(resting, again);
}

#[test]
fn quiet_task_counts_leave_lyrics_and_focus_available() {
    let prefs = Prefs::read(|key| (key == "notch.task_reminders").then(|| "false".into()));
    let told = Told {
        overdue: 2,
        today: 3,
        lyric: true,
        ..Default::default()
    };
    assert_eq!(Pill::pick(&prefs, told), Pill::Lyric);
    assert_eq!(
        Pill::pick(
            &prefs,
            Told {
                timing: true,
                ..told
            }
        ),
        Pill::Focus
    );
    let legacy = Prefs::read(|key| (key == "notch.pill_overdue").then(|| "false".into()));
    assert_eq!(
        Pill::pick(&legacy, told),
        Pill::Tasks {
            overdue: 0,
            today: 3
        }
    );
}

#[test]
fn rain_on_the_way_takes_the_temperatures_place() {
    let mut prefs = Prefs::read(|key| (key == "notch.idle").then(|| "weather".into()));
    let told = Told {
        sky: true,
        rain: Some(16),
        ..Told::default()
    };
    assert_eq!(Pill::pick(&prefs, told), Pill::Rain(16));
    assert!(Pill::Rain(16).idle() && Pill::Rain(16).width(&prefs) > Pill::Sky.width(&prefs));
    // Icons only has no room for the hour, and other idle art never asked for the weather.
    prefs.idle_text = false;
    assert_eq!(Pill::pick(&prefs, told), Pill::Sky);
    prefs.idle = Idle::Animal;
    assert_eq!(Pill::pick(&prefs, told), Pill::Idle);
}

#[test]
fn the_bars_corners_grow_with_the_panel_and_only_the_bar_has_ears() {
    let mut prefs = Prefs::default();
    assert_eq!((prefs.ear(0.0), prefs.ear(1.0)), EAR);
    assert_eq!((prefs.round(0.0), prefs.round(1.0)), ROUND);
    let mut notch = Shell::default();
    assert_eq!(notch.window(Pill::Idle), (PILL.0 + 2.0 * EAR.0, PILL.1));
    notch.mode = Mode::Open;
    assert_eq!(notch.window(Pill::Idle), (PANEL.0 + 2.0 * EAR.1, PANEL.1));
    prefs.style = Style::Island;
    assert_eq!((prefs.ear(1.0), prefs.round(0.0)), (0.0, PILL.1 / 2.0));
}

#[test]
fn level_feedback_temporarily_overrides_tasks_and_reveals_the_hidden_pill() {
    let mut notch = shell(Behavior::Hide);
    notch.mode = Mode::Tucked;
    let told = Told {
        level: true,
        overdue: 2,
        lyric: true,
        ..Default::default()
    };
    let pill = Pill::pick(&notch.prefs, told);
    assert_eq!(pill, Pill::Level);
    notch.step(Event::Tick, pill.idle());
    assert_eq!(notch.mode, Mode::Pill);
    assert_eq!(
        Pill::pick(
            &notch.prefs,
            Told {
                level: false,
                ..told
            }
        ),
        Pill::Tasks {
            overdue: 2,
            today: 0
        }
    );
}

#[test]
fn panel_fits_each_display_without_changing_preferred_zoom() {
    let mut notch = shell(Behavior::Always);
    notch.prefs.zoom = 1.2;
    notch.display_width = 640.0;
    notch.mode = Mode::Open;
    assert!((notch.window(Pill::Idle).0 - 624.0).abs() < 0.01);
    notch.display_width = 1920.0;
    assert_eq!(notch.zoom(), 1.2);
}

#[test]
fn ask_panel_grows_and_other_tabs_return_to_the_base_height() {
    assert_eq!(next_panel_height(true, Fill::Base), PANEL.1);
    assert_eq!(next_panel_height(true, Fill::Chat(20, 3)), ASK_PANEL.1);
    assert!(next_panel_height(true, Fill::Chat(1, 1)) < ASK_PANEL.1);
    assert_eq!(next_panel_height(false, Fill::Chat(20, 3)), PANEL.1);
    assert_eq!(next_panel_height(true, Fill::Lyrics), PANEL.1 - RAIL);
}

#[test]
fn a_list_adds_height_only_for_the_rows_it_has() {
    let height = |rows| next_panel_height(true, Fill::Rows(rows));
    assert_eq!(height(0), PANEL.1);
    assert_eq!(height(3), PANEL.1);
    assert_eq!(height(4), PANEL.1 + ROW);
    assert_eq!(height(5), height(40));
    assert!(height(40) <= ASK_PANEL.1);
    let hits = |count| next_panel_height(true, Fill::Hits(count));
    assert!(hits(0) < hits(1) && hits(1) < hits(5));
    assert!(hits(5) == hits(40) && hits(40) <= ASK_PANEL.1);
}

#[test]
fn a_shrunk_panel_keeps_only_the_taller_hover_boundary() {
    let mut notch = shell(Behavior::Always);
    notch.shrunk_from = Some(ASK_PANEL.1);
    let base = (PANEL.1 + notch.prefs.gap()) * notch.zoom();
    let ask = (ASK_PANEL.1 + notch.prefs.gap()) * notch.zoom();
    assert_eq!(notch.open_bottom(base), ask);
    notch.clear_shrink_grace();
    assert_eq!(notch.open_bottom(base), base);
}

#[test]
fn horizontal_expansion_leads_height_and_retraces_on_close() {
    let mut notch = shell(Behavior::Always);
    let mut previous = PILL;
    for i in 0..=20 {
        notch.transition = Some(Expansion {
            start: Instant::now(),
            from: 0.0,
            progress: i as f32 / 20.0,
        });
        notch.mode = Mode::Open;
        let size = notch.visible_size(Pill::Idle);
        assert!(size.0 >= previous.0 && size.1 >= previous.1);
        if i == 3 {
            assert!(size.0 > 2.0 * PILL.0);
            assert_eq!(size.1, PILL.1);
        }
        notch.mode = Mode::Pill;
        assert_eq!(notch.visible_size(Pill::Idle), size);
        previous = size;
    }
    assert_eq!(previous, PANEL);
}

#[test]
fn only_heroes_with_a_visible_clock_attack_every_thirty_seconds() {
    for (index, &(key, _)) in PETS.iter().chain(&HEROES).enumerate() {
        let mut prefs = Prefs::read(|name| (name == "notch.pet").then(|| key.to_owned()));
        assert_eq!(prefs.pet, index);
        assert_eq!(prefs.clock_hero(), index.checked_sub(PETS.len()));
        prefs.idle_text = false;
        assert_eq!(prefs.clock_hero(), None);
        prefs.idle_text = true;
        prefs.idle = Idle::Weather;
        assert_eq!(prefs.clock_hero(), None);
    }
    for start in [0, 30_000, 60_000] {
        assert_eq!(attack_frame(start), Some(0));
        assert_eq!(attack_frame(start + 1500), Some(30));
        assert_eq!(attack_frame(start + 2999), Some(59));
        assert_eq!(attack_frame(start + 3000), None);
        assert_eq!(attack_frame(start + 29_999), None);
    }
}

#[test]
fn the_card_of_a_reminder_stays_until_it_is_closed() {
    for behavior in [Behavior::Dodge, Behavior::Hide, Behavior::Always] {
        for mode in [Mode::Pill, Mode::Tucked, Mode::Dodged] {
            let mut notch = shell(behavior);
            (notch.mode, notch.ringing) = (mode, true);
            for event in [
                Event::Tick,
                Event::Entered(Some(20.0)),
                Event::Entered(Some(0.0)),
                look(true, false),
                look(true, true),
                Event::Left,
                Event::Blind,
                Event::Handle,
            ] {
                notch.since = Instant::now() - 2 * TUCK_AFTER;
                notch.step(event, false);
                assert_eq!(notch.mode, Mode::Pill, "{behavior:?} {mode:?} {event:?}");
                assert!(notch.approach.is_none());
            }
            // A click on its words still opens the Notch, and leaving that shows the card again.
            notch.step(Event::Open, false);
            assert!(notch.open());
            notch.step(Event::Left, false);
            assert_eq!(notch.mode, Mode::Pill);
            // Once it is closed the pill behaves as before.
            notch.ringing = false;
            notch.step(look(true, true), true);
            assert!(notch.open() || behavior == Behavior::Hide);
        }
    }
}

#[test]
fn the_card_of_a_reminder_comes_before_everything_else_and_fits_the_window() {
    let off = Prefs::read(|key| (key == "notch.task_reminders").then(|| "false".into()));
    let told = Told { alert: Some(true), level: true, overdue: 3, timing: true, lyric: true, ..Told::default() };
    for prefs in [Prefs::default(), off] {
        assert_eq!(Pill::pick(&prefs, told), Pill::Alert(true));
    }
    for style in [Style::Bar, Style::Island, Style::Glass] {
        let mut notch = shell(Behavior::Dodge);
        notch.prefs.style = style;
        for long in [false, true] {
            let card = Pill::Alert(long);
            assert!(!card.idle() && !card.takes_turns());
            let (size, frame) = (notch.window(card), notch.frame(card));
            assert!(size.1 > notch.window(Pill::Idle).1 && size.0 <= frame.0 && size.1 <= frame.1);
        }
    }
}

#[test]
fn notch_today_panel_rows_leave_out_tomorrow_reminders() {
    use super::super::migration_gate_tests::{ENV, fixture_workspace, start};
    use chrono::{Duration, Local, TimeZone};
    let _env = ENV.lock().unwrap_or_else(|error| error.into_inner());
    let _dir = fixture_workspace();
    let today = crate::ui::today();
    let at = |day: chrono::NaiveDate, hour: u32| {
        Local
            .from_local_datetime(&day.and_hms_opt(hour, 0, 0).unwrap())
            .earliest()
            .unwrap()
            .timestamp()
    };
    let app_with = |items: serde_json::Value| {
        let mut app = start();
        app.store
            .write(|db: &mut rusqlite::Connection| {
                vestra_core::write_setting(db, "notch.reminders", &items.to_string())
            })
            .unwrap();
        app.island.tab = 0;
        app.island.detail = None;
        app
    };
    let rows = |app: &crate::App| match fill_of(app, false) {
        Fill::Rows(count) => count,
        other => panic!("Notch Today sizes by rows, got {other:?}"),
    };
    let none = rows(&app_with(serde_json::json!([])));
    let tomorrow = rows(&app_with(serde_json::json!([
        { "id": 3, "text": "Tomorrow", "at": at(today + Duration::days(1), 9) },
    ])));
    let mixed = rows(&app_with(serde_json::json!([
        { "id": 1, "text": "Today", "at": at(today, 12) },
        { "id": 3, "text": "Tomorrow", "at": at(today + Duration::days(1), 9) },
        { "id": 4, "text": "Undated", "at": null },
    ])));
    assert_eq!(tomorrow, none, "a reminder for tomorrow adds no row to the Notch Today panel");
    assert_eq!(mixed, none + 2, "today and undated reminders each add a row, tomorrow does not");
}
