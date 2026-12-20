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
