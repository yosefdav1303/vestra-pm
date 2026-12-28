use super::*;
use rune::shape::Op;

fn shape_bounds(shape: &Shape) -> (f32, f32, f32, f32) {
    let mut min_x = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    let mut visit = |[x, y]: [f32; 2]| {
        min_x = min_x.min(x);
        max_x = max_x.max(x);
        min_y = min_y.min(y);
        max_y = max_y.max(y);
    };
    for op in &shape.ops {
        match op {
            Op::Fill { points, .. } | Op::FillGradient { points, .. } => {
                for &p in points { visit(p); }
            }
            Op::Rect { rect, .. } | Op::RectGradient { rect, .. } => {
                visit([rect[0], rect[1]]);
                visit([rect[0] + rect[2], rect[1] + rect[3]]);
            }
            _ => {}
        }
    }
    (min_x, max_x, min_y, max_y)
}

/// T01: While thinking, avatar squashes & stretches ±6% (opposite X/Y) at ~1.1 Hz
/// and 3 dots pulse in turn.
#[test]
fn t01_thinking_squash_stretch_6pct_at_1_1hz_and_3_pulsing_dots() {
    let mut motion = ThinkingMotion::new();
    motion.set_thinking(true, 0, false);

    let mut min_sx = f32::INFINITY;
    let mut max_sx = f32::NEG_INFINITY;
    let mut dot_leaders = [false; 3];

    for t in (0..=1200).step_by(16) {
        let (_, wake) = motion.tick(t, 1, false);
        assert_eq!(wake, Some(ACTIVE_FRAME_MS), "T01: active thinking should tick smoothly");
        let f = motion.frame();
        min_sx = min_sx.min(f.scale_x);
        max_sx = max_sx.max(f.scale_x);
        assert!(
            ((f.scale_x - 1.0) + (f.scale_y - 1.0)).abs() < 1e-4,
            "T01: scale_x ({}) and scale_y ({}) must move oppositely",
            f.scale_x,
            f.scale_y
        );
        let best = (0..3)
            .max_by(|&a, &b| f.dots[a].total_cmp(&f.dots[b]))
            .unwrap();
        if f.dots[best] - f.dots[(best + 1) % 3] > 0.05 {
            dot_leaders[best] = true;
        }
    }

    assert!(
        max_sx >= 1.055 && max_sx <= 1.065,
        "T01: max scale_x should be ~1.06 (+6%), got {max_sx}"
    );
    assert!(
        min_sx >= 0.935 && min_sx <= 0.945,
        "T01: min scale_x should be ~0.94 (-6%), got {min_sx}"
    );
    assert_eq!(
        dot_leaders,
        [true, true, true],
        "T01: all 3 dots must take turns pulsing brightest"
    );
}

/// T02: Status text rotates every ~1.6 s and ONLY names steps that actually happened.
#[test]
fn t02_status_text_rotates_every_1_6s_and_only_shows_real_steps() {
    let empty: Vec<String> = Vec::new();
    assert_eq!(status_text(&empty, 0), None, "T02: must never invent fake steps when empty");

    let one = vec!["Thinking".to_owned()];
    assert_eq!(status_text(&one, 0), Some("Thinking"));
    assert_eq!(status_text(&one, 3), Some("Thinking"));

    let real = vec![
        "Looking through your notes and tasks".to_owned(),
        "Writing the answer".to_owned(),
    ];
    let mut motion = ThinkingMotion::new();
    motion.set_thinking(true, 1000, false);

    motion.tick(1000, real.len(), false);
    assert_eq!(status_text(&real, motion.frame().status_index), Some("Looking through your notes and tasks"));

    motion.tick(2550, real.len(), false);
    assert_eq!(status_text(&real, motion.frame().status_index), Some("Looking through your notes and tasks"));

    motion.tick(2600, real.len(), false);
    assert_eq!(status_text(&real, motion.frame().status_index), Some("Writing the answer"));

    motion.tick(4200, real.len(), false);
    assert_eq!(status_text(&real, motion.frame().status_index), Some("Looking through your notes and tasks"));
}

/// T03: Enter uses POP spring (420/24) with visible overshoot; exit uses EXIT spring (380/36)
/// with no overshoot; neither is linear.
#[test]
fn t03_pop_spring_overshoots_and_exit_spring_settles_without_overshoot() {
    let mut pop = SpringTrack::new(0.0);
    pop.retarget(1.0, POP_K, POP_C, 0, false);
    assert!(!pop.is_settled(), "T03: POP spring must be active after retarget");

    let mut max_pop = 0.0_f32;
    let mut v_48 = 0.0_f32;
    let mut v_144 = 0.0_f32;
    for t in (0..=1500).step_by(16) {
        pop.sample(t, false);
        max_pop = max_pop.max(pop.value());
        if t == 48 { v_48 = pop.value(); }
        if t == 144 { v_144 = pop.value(); }
    }
    assert!(
        max_pop > 1.05,
        "T03: POP spring (420/24) must visibly overshoot 1.0, got peak {max_pop}"
    );
    assert!(pop.is_settled(), "T03: POP spring must settle within 1.5s");
    assert!((pop.value() - 1.0).abs() < 1e-3);

    // Confirm non-linear curve
    let ratio = (v_144 / 144.0) / (v_48 / 48.0).max(1e-6);
    assert!((ratio - 1.0).abs() > 0.12, "T03: POP spring must not be linear (ratio {ratio})");

    // EXIT spring (380/36): 1.0 -> 0.0 without overshoot
    let mut exit = SpringTrack::new(1.0);
    exit.retarget(0.0, EXIT_K, EXIT_C, 0, false);
    let mut min_exit = 1.0_f32;
    for t in (0..=1500).step_by(16) {
        exit.sample(t, false);
        min_exit = min_exit.min(exit.value());
    }
    assert!(
        min_exit >= -0.01,
        "T03: EXIT spring (380/36) should settle without overshoot, got min {min_exit}"
    );
    assert!(exit.is_settled());
    assert!(exit.value().abs() < 1e-3);
}

/// T04 + T06 + T08: Leaving thinking runs the exit spring, then stops all wakes completely.
/// Zero motion and zero wakes outside thinking.
#[test]
fn t04_t06_t08_exit_thinking_settles_and_stops_all_wakes() {
    let mut motion = ThinkingMotion::new();
    motion.set_thinking(true, 0, false);
    motion.tick(300, 1, false);
    assert!(motion.is_active());

    motion.set_thinking(false, 300, false);
    assert!(!motion.is_active());
    assert!(motion.springs_active(), "T04: exit spring should animate out");

    let mut now = 300_u64;
    let mut ticks = 0_u32;
    while let (_, Some(wait)) = motion.tick(now, 0, false) {
        now += wait;
        ticks += 1;
        assert!(ticks < 200, "T06: exit spring failed to settle");
    }

    assert!(!motion.springs_active(), "T06: springs must be settled after exit");
    assert_eq!(motion.frame().scale_x, 1.0, "T08: no residual squash outside thinking");
    assert_eq!(motion.frame().scale_y, 1.0, "T08: no residual stretch outside thinking");

    // T07: Repeatable idle wake check — 30 full seconds with zero wakes
    let mut idle_wakes = 0_u32;
    for t in (now + 100..=now + 30_000).step_by(100) {
        let (changed, wake) = motion.tick(t, 0, false);
        assert!(!changed, "T06/T08: no redraw when not thinking at t={t}");
        if wake.is_some() {
            idle_wakes += 1;
        }
    }
    assert_eq!(idle_wakes, 0, "T06/T07: avatar must schedule 0 wakes when not thinking");
}

/// T05: Reduced motion snaps enter/exit instantly, disables squash and dot pulsing,
/// while keeping 3 static dots and readable status text.
#[test]
fn t05_reduced_motion_snaps_without_squash_or_dot_pulse() {
    let mut motion = ThinkingMotion::new();
    motion.set_thinking(true, 0, true);
    assert!(!motion.springs_active(), "T05: reduced motion must snap immediately");

    let (_, wake_single) = motion.tick(0, 1, true);
    assert_eq!(wake_single, None, "T05: no animation wake needed with 1 step under reduced motion");
    assert_eq!(motion.frame().progress, 1.0);
    assert_eq!(motion.frame().scale_x, 1.0);
    assert_eq!(motion.frame().scale_y, 1.0);
    assert_eq!(motion.frame().dots[0], motion.frame().dots[1]);
    assert_eq!(motion.frame().dots[1], motion.frame().dots[2]);

    // With 2 real steps, status still rotates every 1.6s without squash or dot pulsing
    let (_, wake_multi) = motion.tick(0, 2, true);
    assert_eq!(wake_multi, Some(STATUS_STEP_MS));
    motion.tick(STATUS_STEP_MS, 2, true);
    assert_eq!(motion.frame().status_index, 1);
    assert_eq!(motion.frame().scale_x, 1.0);
    assert_eq!(motion.frame().scale_y, 1.0);

    // Exit snaps instantly with 0 wakes
    motion.set_thinking(false, 2000, true);
    let (_, wake_exit) = motion.tick(2000, 0, true);
    assert_eq!(wake_exit, None);
    assert_eq!(motion.frame().progress, 0.0);
}

/// T09: Vestra avatar is the silver fox from public/icon.svg with #ffac68 eyes on #0c0b0c sockets,
/// and squash & stretch visibly deforms its rendered geometry.
#[test]
fn t09_vestra_silver_fox_palette_and_squash_geometry() {
    let rest = vestra_fox_shape(1.0, 1.0);
    assert!(rest.ops.len() >= 8, "T09: silver fox must include face halves, ear tips, sockets, eyes, nose");

    let mut has_eye_amber = false;
    let mut has_socket_dark = false;
    let mut has_ear_silver = false;
    let mut has_silver_grad = false;
    let eye_c = crate::ui::rgb("#ffac68");
    let sock_c = crate::ui::rgb("#0c0b0c");
    let ear_c = crate::ui::rgb("#7d808c");

    for op in &rest.ops {
        match op {
            Op::Fill { color, .. } | Op::Rect { color, .. } => {
                if *color == eye_c { has_eye_amber = true; }
                if *color == sock_c { has_socket_dark = true; }
                if *color == ear_c { has_ear_silver = true; }
            }
            Op::FillGradient { gradient, .. } => {
                if gradient.stops().len() >= 3 { has_silver_grad = true; }
            }
            _ => {}
        }
    }
    assert!(has_silver_grad, "T09: silver fox must use silver gradient");
    assert!(has_ear_silver, "T09: silver fox must have #7d808c ear tips");
    assert!(has_socket_dark, "T09: silver fox must have #0c0b0c eye sockets");
    assert!(has_eye_amber, "T09: silver fox must have #ffac68 eyes/nose");

    let squashed = vestra_fox_shape(1.06, 0.94);
    let (rx0, rx1, ry0, ry1) = shape_bounds(&rest);
    let (sx0, sx1, sy0, sy1) = shape_bounds(&squashed);
    assert!(
        (sx1 - sx0) > (rx1 - rx0) * 1.04,
        "T09/T01: squashed fox must be wider in X"
    );
    assert!(
        (sy1 - sy0) < (ry1 - ry0) * 0.96,
        "T09/T01: squashed fox must be shorter in Y"
    );
}
