use super::desk_widget_cards::clock;
use super::desk_widgets::{ALL, Widget, parse, parse_place, position, switched};

fn display(x: i32, primary: bool) -> rune::Display {
    rune::Display {
        id: None,
        name: None,
        position: (x, 0),
        size: (1920, 1080),
        scale: 1.0,
        primary,
    }
}

#[test]
fn no_widget_shows_until_one_is_switched_on() {
    assert!(parse("").is_empty());
    assert!(parse("{").is_empty());
    let shown = switched(Vec::new(), Widget::Note);
    assert_eq!(shown, [Widget::Note]);
    assert!(switched(shown, Widget::Note).is_empty());
}

#[test]
fn a_saved_list_keeps_only_widgets_that_exist() {
    assert_eq!(
        parse(r#"["today","gone","sprint"]"#),
        [Widget::Today, Widget::Sprint]
    );
    for widget in ALL {
        assert_eq!(Widget::named(widget.id()), Some(widget));
    }
}

#[test]
fn a_widget_returns_to_where_it_was_left() {
    let displays = [display(0, true), display(1920, false)];
    assert_eq!(parse_place("2100, 300"), Some((2100, 300)));
    assert_eq!(
        position(Widget::Today, Some((2100, 300)), &displays),
        Some((2100, 300))
    );
}

#[test]
fn a_place_on_an_unplugged_display_falls_back_to_the_primary() {
    let displays = [display(0, true)];
    let first = position(Widget::Today, None, &displays).unwrap();
    assert_eq!(first, (1920 - 24 - 328, 72));
    assert_eq!(
        position(Widget::Today, Some((2100, 300)), &displays),
        Some(first)
    );
    assert_eq!(parse_place("left"), None);
}

#[test]
fn first_places_do_not_overlap() {
    let displays = [display(0, true)];
    let boxes: Vec<_> = ALL
        .into_iter()
        .map(|widget| (position(widget, None, &displays).unwrap(), widget.size()))
        .collect();
    for (index, ((x, y), (w, h))) in boxes.iter().enumerate() {
        for ((ox, oy), (ow, oh)) in &boxes[index + 1..] {
            let apart = x + *w as i32 <= *ox
                || ox + *ow as i32 <= *x
                || y + *h as i32 <= *oy
                || oy + *oh as i32 <= *y;
            assert!(apart);
        }
    }
}

#[test]
fn the_focus_clock_reads_minutes_and_seconds() {
    assert_eq!(clock(18 * 60 + 42), "18:42");
    assert_eq!(clock(5), "00:05");
}

#[test]
fn first_places_stay_on_a_small_scaled_display() {
    let mut small = display(0, true);
    (small.size, small.scale) = ((1366, 768), 2.0);
    for widget in ALL {
        let (x, y) = position(widget, None, std::slice::from_ref(&small)).unwrap();
        let (_, height) = widget.size();
        assert!((0..1366).contains(&x));
        assert!(y >= 0 && y + (height * 2.0) as i32 <= 768);
    }
}

fn settle(rt: &mut rune::Runtime<crate::App>) {
    for _ in 0..12 {
        rt.frame(1.0 / 60.0);
    }
}

#[test]
fn widget_colors_from_real_settings_persist_and_reset() {
    use super::desk_widgets::{color_choice, color_override};
    let dir = tempfile::tempdir().unwrap();
    let mut app = crate::test_app(dir.path());
    app.store.write(|db| {
        vestra_core::write_setting(db, "native.onboarded", "1")?;
        vestra_core::write_setting(db, "widgets.shown", r#"["focus"]"#)?;
        vestra_core::write_setting(db, "widgets.on_top", "true")?;
        vestra_core::write_setting(db, "widgets.place.focus", "300,200")
    }).unwrap();
    app.page = crate::Page::Settings;
    let mut rt = rune::Runtime::new(app, crate::view, (1440.0, 900.0), rune::Env::new(true, 1.0));
    settle(&mut rt);
    rt.click("set-nav-3");
    settle(&mut rt);
    for width in [1440.0, 1024.0, 800.0] {
        rt.set_viewport((width, 900.0), 1.0);
        settle(&mut rt);
        let key = "widget-color-focus";
        let element = rt.elements().into_iter().find(|el| el.key.as_deref() == Some(key)).expect("color trigger");
        let [x, _, w, _] = element.rect;
        assert!(element.focusable && x >= 0.0 && x + w <= width, "{width}");
        rt.click(key);
        settle(&mut rt);
        for index in 0..=5 {
            assert!(rt.find(&format!("{key}-{index}")).is_some(), "choice {index}");
        }
        rt.click("widget-color-focus-3");
        settle(&mut rt);
        assert_eq!(color_choice(&rt.state, Widget::Focus), 3);
        assert_eq!(color_override(&rt.state, Widget::Focus).unwrap().0, "blue");
        assert!(rt.find("set-widget-focus").is_some());
        assert_eq!(color_choice(&rt.state, Widget::Today), 0);
    }
    let mut restarted = crate::test_app(dir.path());
    assert_eq!(color_choice(&restarted, Widget::Focus), 3);
    assert_eq!(super::desk_widgets::shown(&restarted), [Widget::Focus]);
    assert!(super::desk_widgets::on_top(&restarted));
    assert_eq!(super::desk_widgets::saved_place(&restarted.store, Widget::Focus), Some((300, 200)));
    super::desk_widgets::save_color(&mut restarted, Widget::Focus, 0);
    assert!(color_override(&restarted, Widget::Focus).is_none());
    assert_eq!(color_choice(&crate::test_app(dir.path()), Widget::Focus), 0);
}

#[test]
fn open_widget_frame_updates_without_reopening_and_note_keeps_its_color() {
    use super::desk_widgets::save_color;
    use super::desk_widget_cards::{notes, note_tint};
    let dir = tempfile::tempdir().unwrap();
    let mut settings = crate::test_app(dir.path());
    assert!(super::notch::add_note(&mut settings, "QA sticky".into(), None, Some("pink")));
    let mut app = crate::test_app(dir.path());
    app.widget = Some(Widget::Note);
    let mut rt = rune::Runtime::new(app, crate::view, Widget::Note.size(), rune::Env::new(true, 1.0));
    settle(&mut rt);
    let capture = |rt: &mut rune::Runtime<crate::App>| rt.capture_subtree_pixels("widget-frame-note").unwrap().to_rgba().unwrap().2;
    let before = capture(&mut rt);
    save_color(&mut settings, Widget::Note, 3);
    rt.invalidate();
    settle(&mut rt);
    assert_ne!(capture(&mut rt), before);
    assert_eq!(notes(&rt.state)[0].color.as_deref(), Some("pink"));
    rt.click("widget-note-edit");
    settle(&mut rt);
    assert_eq!(rt.state.wv.color, 3);
    assert_eq!(note_tint(&rt.state).0, "pink");
    save_color(&mut settings, Widget::Note, 0);
    rt.invalidate();
    settle(&mut rt);
    assert_eq!(note_tint(&rt.state).0, "pink");
    assert_eq!(notes(&rt.state)[0].color.as_deref(), Some("pink"));
    assert!(rt.find("widget-note-color-pink").is_some());
}
