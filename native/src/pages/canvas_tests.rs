use super::canvas::{grid_step, grid_tile, past_drag_slop, wheel_move};
use rune::{Mods, WheelEvent};

#[test]
fn precise_trackpad_deltas_pan_the_canvas_in_both_directions() {
    let wheel = WheelEvent::new(18.0, -27.0).precise(true);

    let (pan, zoom) = wheel_move(&wheel);

    assert_eq!(pan, (18.0, -27.0));
    assert_eq!(zoom, None);
}

#[test]
fn fractional_non_notched_deltas_from_windows_precision_touchpads_pan() {
    let wheel = WheelEvent::new(7.5, -12.5).ticks(Some(-0.25));

    let (pan, zoom) = wheel_move(&wheel);

    assert_eq!(pan, (7.5, -12.5));
    assert_eq!(zoom, None);
}

#[test]
fn touch_panning_uses_the_same_canvas_pan_as_a_trackpad() {
    let wheel = WheelEvent::new(-11.0, 23.0).touch(true);

    let (pan, zoom) = wheel_move(&wheel);

    assert_eq!(pan, (-11.0, 23.0));
    assert_eq!(zoom, None);
}

#[test]
fn a_notched_mouse_wheel_still_zooms_and_horizontal_deltas_pan() {
    let vertical = wheel_move(&WheelEvent::new(0.0, 120.0).notch(true));
    assert_eq!(vertical.0, (0.0, 0.0));
    assert!(vertical.1.expect("vertical wheel zoom") > 1.0);

    let horizontal = wheel_move(&WheelEvent::new(-34.0, 0.0).notch(true));
    assert_eq!(horizontal.0, (-34.0, 0.0));
    assert_eq!(horizontal.1, None);
}

#[test]
fn ctrl_wheel_zooms_even_when_a_trackpad_marks_it_precise() {
    let ctrl = Mods {
        ctrl: true,
        ..Mods::default()
    };
    let wheel = WheelEvent::new(18.0, -30.0).precise(true).mods(ctrl);

    let (pan, zoom) = wheel_move(&wheel);

    assert_eq!(pan, (0.0, 0.0));
    assert!(zoom.expect("ctrl wheel zoom") < 1.0);
}

#[test]
fn the_repeating_grid_tile_carries_one_dot_at_the_tile_origin() {
    let key = 88;
    let tile = grid_tile(key);
    let rgba = tile.rgba();
    let alpha = |x: usize, y: usize| rgba[(y * key as usize + x) * 4 + 3];

    assert_eq!(rgba.len(), key as usize * key as usize * 4);
    assert!(alpha(3, 3) > 20);
    assert_eq!(alpha(20, 20), 0);
}

#[test]
fn grid_steps_snap_to_quarter_points_for_tile_reuse() {
    assert_eq!(grid_step(22.06), (88, 22.0));
    assert_eq!(grid_step(22.1), (88, 22.0));
    assert_eq!(grid_step(22.2), (89, 22.25));
}

#[test]
fn subpixel_presses_do_not_start_canvas_drags() {
    assert!(!past_drag_slop(1.8, 1.0));
    assert!(past_drag_slop(1.8, 1.3));
}
