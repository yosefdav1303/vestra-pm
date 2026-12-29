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
        let expected_wake = if motion.springs_active() { ACTIVE_FRAME_MS } else { THINKING_FRAME_MS };
        assert_eq!(wake, Some(expected_wake), "T01: active thinking should run 60fps during spring and 30fps steady-state");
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
    let mut v_16 = 0.0_f32;
    let mut v_96 = 0.0_f32;
    for t in (0..=1500).step_by(16) {
        pop.sample(t, false);
        max_pop = max_pop.max(pop.value());
        if t == 16 { v_16 = pop.value(); }
        if t == 96 { v_96 = pop.value(); }
    }
    assert!(
        max_pop > 1.05,
        "T03: POP spring (420/24) must visibly overshoot 1.0, got peak {max_pop}"
    );
    assert!(pop.is_settled(), "T03: POP spring must settle within 1.5s");
    assert!((pop.value() - 1.0).abs() < 1e-3);

    // Confirm non-linear curve
    let ratio = (v_96 / 96.0) / (v_16 / 16.0).max(1e-6);
    assert!((ratio - 1.0).abs() > 0.25, "T03: POP spring must not be linear (ratio {ratio})");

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

/// T01 (QA-MUT-3): Squash & stretch frequency must be ~1.1 Hz (2–3 cycles in 2 s), not 5 Hz.
#[test]
fn t01_squash_frequency_is_around_1_1_hz() {
    let mut motion = ThinkingMotion::new();
    motion.set_thinking(true, 0, false);

    let mut prev = 0.0_f32;
    let mut rising_crossings = 0_u32;
    for t in (0..=2000).step_by(16) {
        motion.tick(t, 1, false);
        let cur = motion.frame().scale_x - 1.0;
        if prev <= 0.0 && cur > 0.0 {
            rising_crossings += 1;
        }
        prev = cur;
    }
    assert!(
        (2..=3).contains(&rising_crossings),
        "T01: expected 2-3 rising crossings in 2s at ~1.1 Hz, got {rising_crossings}"
    );
}

/// T03 (QA-MUT-1 + QA-MUT-2 + exit easing):
/// ThinkingMotion enter uses POP (overshoots > 1.05), exit eases scale smoothly via EXIT spring
/// instead of snapping to 1.0, and stops waking once settled.
#[test]
fn t03_thinking_motion_enter_uses_pop_and_exit_eases_scale_via_progress() {
    let mut motion = ThinkingMotion::new();
    motion.set_thinking(true, 0, false);

    let mut max_progress = 0.0_f32;
    let mut peak_t = 0_u64;
    let mut peak_dev = 0.0_f32;
    for t in (0..=1200).step_by(16) {
        motion.tick(t, 1, false);
        let f = motion.frame();
        max_progress = max_progress.max(f.progress);
        let dev = (f.scale_x - 1.0).abs();
        if t >= 600 && dev > peak_dev {
            peak_dev = dev;
            peak_t = t;
        }
    }
    assert!(
        max_progress > 1.05,
        "T03: ThinkingMotion enter must use POP spring with >5% overshoot, got {max_progress}"
    );
    assert!(
        (motion.frame().progress - 1.0).abs() < 0.02,
        "T03: settled active thinking progress must be ~1.0, got {}",
        motion.frame().progress
    );

    // Exit from a clearly deformed moment so scale must ease back rather than snap to 1.0.
    let mut motion2 = ThinkingMotion::new();
    motion2.set_thinking(true, 0, false);
    for t in (0..=peak_t).step_by(16) {
        motion2.tick(t, 1, false);
    }
    let before_exit_dev = (motion2.frame().scale_x - 1.0).abs();
    assert!(before_exit_dev > 0.04, "expected deformed frame at t={peak_t}");

    motion2.set_thinking(false, peak_t, false);
    let (_, wake1) = motion2.tick(peak_t + 16, 0, false);
    assert!(wake1.is_some(), "T03: exit spring must schedule wakes while settling");
    let mid_p = motion2.frame().progress;
    let mid_dev = (motion2.frame().scale_x - 1.0).abs();
    assert!(
        mid_p > 0.2 && mid_p < 0.99,
        "T03: exit progress should ease smoothly, got {mid_p}"
    );
    assert!(
        mid_dev > 0.01 && mid_dev < before_exit_dev,
        "T03: exit scale_x should ease smoothly via EXIT spring, not snap to 1.0 (before={before_exit_dev}, mid={mid_dev})"
    );

    // Drain until settled; verify 0 wakes afterwards.
    let mut now = peak_t + 16;
    let mut steps = 0_u32;
    while let (_, Some(wait)) = motion2.tick(now, 0, false) {
        now += wait;
        steps += 1;
        assert!(steps < 200, "T06: exit spring must settle");
    }
    assert_eq!(motion2.frame().progress, 0.0);
    assert_eq!(motion2.frame().scale_x, 1.0);
    assert_eq!(motion2.frame().scale_y, 1.0);
    assert_eq!(motion2.tick(now + 100, 0, false), (false, None));
}

fn capture_face_pixels(animal: Animal, frame: Option<ThinkingFrame>, reduced_motion: bool) -> Vec<u8> {
    let env = rune::Env::new(true, 1.0);
    let mut rt = rune::Runtime::new(
        (animal, frame, reduced_motion),
        |state, _cx| {
            let k = rune_kit::Kit::neutral(true);
            rune::el()
                .key("face-shot")
                .size(32.0, 32.0)
                .center()
                .child(face(state.0, state.1.as_ref(), 24.0, state.2, None, &k))
        },
        (32.0, 32.0),
        env,
    );
    rt.frame(1.0 / 60.0);
    rt.capture_subtree_pixels("face-shot").unwrap().rgba().to_vec()
}

/// T03 + T05 + T09 (QA-MUT-2, QA-MUT-5, QA-MUT-7):
/// face() reads frame.progress, respects reduced_motion, and renders distinct non-Fox animals.
#[test]
fn t03_t05_t09_face_wiring_progress_reduced_motion_and_non_fox_animals() {
    let rest_fox = capture_face_pixels(Animal::Fox, None, false);
    let active_frame = ThinkingFrame {
        progress: 1.0,
        scale_x: 1.06,
        scale_y: 0.94,
        dots: [0.9, 0.4, 0.5],
        status_index: 0,
    };
    let zero_progress_frame = ThinkingFrame {
        progress: 0.0,
        ..active_frame.clone()
    };

    let active_fox = capture_face_pixels(Animal::Fox, Some(active_frame.clone()), false);
    let zero_prog_fox = capture_face_pixels(Animal::Fox, Some(zero_progress_frame), false);
    let reduced_fox = capture_face_pixels(Animal::Fox, Some(active_frame), true);

    assert_ne!(active_fox, rest_fox, "T01/T03: active thinking fox must deform");
    assert_eq!(
        zero_prog_fox, rest_fox,
        "T03 (QA-MUT-2): progress=0.0 must produce rest face without deformation"
    );
    assert_ne!(
        active_fox, zero_prog_fox,
        "T03 (QA-MUT-2): face() must be driven by ThinkingFrame.progress"
    );
    assert_eq!(
        reduced_fox, rest_fox,
        "T05 (QA-MUT-7): face() must ignore deformation when reduced_motion is true"
    );

    // T09 (QA-MUT-5): non-Fox animals must render their own mascot, not all Cat.
    let bear = capture_face_pixels(Animal::Bear, None, false);
    let cat = capture_face_pixels(Animal::Cat, None, false);
    assert_ne!(bear, cat, "T09 (QA-MUT-5): Bear must not render as Cat");
}

/// QA gap 2: steady-state thinking wakes every literal 33 ms (~30 fps), not 16 ms.
/// Compares against the literal, not `THINKING_FRAME_MS`, so changing the constant is caught.
#[test]
fn t01_steady_thinking_wakes_every_33ms_literal() {
    let mut motion = ThinkingMotion::new();
    motion.set_thinking(true, 0, false);
    let mut steady = 0_u32;
    for t in (0..=2000).step_by(16) {
        let (_, wake) = motion.tick(t, 1, false);
        if !motion.springs_active() {
            steady += 1;
            assert_eq!(
                wake,
                Some(33),
                "T01: steady-state thinking must wake every 33 ms (~30 fps), got {wake:?} at t={t}"
            );
        }
    }
    assert!(steady > 10, "T01: POP spring must settle so steady-state frames are checked, got {steady}");
}

/// QA gap 4: the POP overshoot (progress > 1) must reach face() as a scale > 1.05.
/// A non-Fox face wraps the mascot in an element sized `size * scale`, so its laid-out
/// width/height over the rest size is the scale face() applied.
#[test]
fn t03_face_receives_pop_overshoot_scale_above_1_05() {
    let size = 24.0_f32;
    let render = |frame: Option<ThinkingFrame>| {
        let env = rune::Env::new(true, 1.0);
        let mut rt = rune::Runtime::new(
            frame,
            |state, _cx| {
                let k = rune_kit::Kit::neutral(true);
                rune::el().size(48.0, 48.0).center().child(face(Animal::Bear, state.as_ref(), 24.0, false, None, &k))
            },
            (48.0, 48.0),
            env,
        );
        rt.frame(1.0 / 60.0);
        rt.elements().iter().map(|e| (e.rect[2], e.rect[3])).filter(|r| r.0 < 40.0).fold((0.0_f32, 0.0_f32), |acc, r| (acc.0.max(r.0), acc.1.max(r.1)))
    };
    // Drive the real POP spring to its overshoot peak.
    let mut motion = ThinkingMotion::new();
    motion.set_thinking(true, 0, false);
    let mut peak = ThinkingFrame::default();
    for t in (0..=600).step_by(16) {
        motion.tick(t, 1, false);
        if motion.frame().progress > peak.progress {
            peak = motion.frame().clone();
        }
    }
    assert!(peak.progress > 1.1, "T03: POP spring must overshoot past 1.1, got {}", peak.progress);

    let rest = render(None);
    assert!((rest.0 - size).abs() < 0.01 && (rest.1 - size).abs() < 0.01, "rest face must be {size}px, got {rest:?}");

    // Isolate the overshoot: no squash, only progress at the POP peak.
    let overshoot = ThinkingFrame { scale_x: 1.0, scale_y: 1.0, ..peak.clone() };
    let expected = 1.0 + (peak.progress.min(1.25) - 1.0) * 0.5;
    let got = render(Some(overshoot));
    let (sx, sy) = (got.0 / rest.0, got.1 / rest.1);
    assert!(
        sx > 1.05 && sy > 1.05,
        "T03: POP overshoot scale (>1.05) must reach face(), got scale ({sx}, {sy}) at progress {}",
        peak.progress
    );
    assert!(
        (sx - expected).abs() < 0.005 && (sy - expected).abs() < 0.005,
        "T03: face() overshoot scale must be {expected}, got ({sx}, {sy})"
    );

    // Reduced motion still ignores the frame entirely.
    let env = rune::Env::new(true, 1.0);
    let mut rt = rune::Runtime::new(
        (),
        |_, _| {
            let k = rune_kit::Kit::neutral(true);
            let f = ThinkingFrame { progress: 1.2, scale_x: 1.0, scale_y: 1.0, dots: [0.55; 3], status_index: 0 };
            rune::el().size(48.0, 48.0).center().child(face(Animal::Bear, Some(&f), 24.0, true, None, &k))
        },
        (48.0, 48.0),
        env,
    );
    rt.frame(1.0 / 60.0);
    let still = rt.elements().iter().map(|e| e.rect[2]).filter(|w| *w < 40.0).fold(0.0_f32, f32::max);
    assert!((still - size).abs() < 0.01, "T05: reduced motion must ignore POP overshoot, got {still}");
}

/// QA gap 5: squash & stretch amplitude follows POP progress while entering thinking.
#[test]
fn t03_squash_amplitude_follows_pop_progress() {
    let mut motion = ThinkingMotion::new();
    motion.set_thinking(true, 0, false);
    let mut checked = 0_u32;
    for t in (16..=128).step_by(16) {
        motion.tick(t, 1, false);
        let f = motion.frame();
        let wave = (TAU * SQUASH_HZ * t as f32 / 1000.0).sin();
        if f.progress >= 0.95 || wave.abs() < 0.2 {
            continue;
        }
        let amp_x = (f.scale_x - 1.0) / wave;
        let amp_y = (1.0 - f.scale_y) / wave;
        let expected = SQUASH_AMP * f.progress;
        assert!(
            (amp_x - expected).abs() < 0.002 && (amp_y - expected).abs() < 0.002,
            "T03: squash must be scaled by POP progress {} at t={t}: expected amp {expected}, got ({amp_x}, {amp_y})",
            f.progress
        );
        assert!(
            amp_x < SQUASH_AMP * 0.95,
            "T03: squash during POP entry (progress {}) must be smaller than full ±6%, got amp {amp_x}",
            f.progress
        );
        checked += 1;
    }
    assert!(checked >= 4, "T03: expected several POP entry samples, got {checked}");
}
