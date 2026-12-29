//! Thinking-only motion avatar for Vestra Bot (#308):
//! - Spring enter/exit (POP 420/24 with overshoot, EXIT 380/36 without overshoot) via `rune::Spring`
//! - ±6% opposite-axis squash & stretch at ~1.1 Hz while thinking
//! - 3 dots pulsing in turn + real-step status text rotating every ~1.6 s
//! - Silver fox from `public/icon.svg` (#ffffff/#dddfea/#a3a5b0, ear tips #7d808c,
//!   eye sockets #0c0b0c, eyes & nose #ffac68) for Vestra; `mascot.rs` animals for other bots
//! - Zero animation and zero scheduled wakes outside thinking or when reduced motion is on.

use std::f32::consts::TAU;

use rune::shape::{Gradient, Shape};
use rune::{Color, El, canvas, el};
use rune_kit::Kit;

use super::mascot;
use crate::bots::Animal;
use crate::ui;

/// Enter-thinking spring (mass = 1): high stiffness, medium-low damping -> ~10% overshoot.
pub const POP_K: f32 = 420.0;
pub const POP_C: f32 = 24.0;
/// Exit-thinking spring (mass = 1): settles cleanly without overshoot.
pub const EXIT_K: f32 = 380.0;
pub const EXIT_C: f32 = 36.0;
/// Look / residual spring (mass = 1) from prototype table.
pub const LOOK_K: f32 = 140.0;
pub const LOOK_C: f32 = 18.0;

/// Opposite-axis squash & stretch amplitude (±6%).
pub const SQUASH_AMP: f32 = 0.06;
/// Squash & stretch frequency (~1.1 Hz).
pub const SQUASH_HZ: f32 = 1.1;
/// Status text rotation interval (~1.6 s).
pub const STATUS_STEP_MS: u64 = 1600;
/// 3-dot pulse cycle duration (ms).
pub const DOT_CYCLE_MS: u64 = 900;
/// Frame step while POP/EXIT springs are settling (~60 fps).
pub const ACTIVE_FRAME_MS: u64 = 16;
/// Frame step during steady-state thinking squash/dots (~30 fps) to cut software-render CPU.
pub const THINKING_FRAME_MS: u64 = 33;

const SETTLE_EPS: f32 = 0.001;
const FOX_VIEW: f32 = 512.0;

/// Stateful 1D spring track powered by Rune's closed-form `rune::Spring`.
/// Never uses linear interpolation; stops waking once settled.
#[derive(Clone, Debug)]
pub struct SpringTrack {
    spring: rune::Spring,
    from: f32,
    from_vel: f32,
    target: f32,
    started_at_ms: u64,
    settle_after_ms: u64,
    value: f32,
    velocity: f32,
    settled: bool,
}

impl SpringTrack {
    pub fn new(initial: f32) -> Self {
        Self {
            spring: rune::Spring::from_stiffness_damping(POP_K, POP_C, 1.0),
            from: initial,
            from_vel: 0.0,
            target: initial,
            started_at_ms: 0,
            settle_after_ms: 0,
            value: initial,
            velocity: 0.0,
            settled: true,
        }
    }

    pub fn value(&self) -> f32 {
        self.value
    }

    #[allow(dead_code)]
    pub fn velocity(&self) -> f32 {
        self.velocity
    }

    pub fn is_settled(&self) -> bool {
        self.settled
    }

    /// Retargets this spring with stiffness `k` and damping `c` (mass = 1).
    /// Under `reduced_motion`, snaps immediately to `target` with zero velocity.
    pub fn retarget(&mut self, target: f32, k: f32, c: f32, now_ms: u64, reduced_motion: bool) {
        if reduced_motion {
            self.snap(target);
            return;
        }
        if !self.settled {
            let _ = self.sample(now_ms, false);
        }
        if (self.value - target).abs() < SETTLE_EPS && self.velocity.abs() < SETTLE_EPS * 10.0 {
            self.snap(target);
            return;
        }
        let spring = rune::Spring::from_stiffness_damping(k, c, 1.0);
        self.spring = spring;
        self.from = self.value;
        self.from_vel = self.velocity;
        self.target = target;
        self.started_at_ms = now_ms;
        let settle_s = spring.settling_duration_from(self.from, self.from_vel, target, SETTLE_EPS);
        self.settle_after_ms = (settle_s * 1000.0).ceil().max(1.0) as u64;
        self.settled = false;
    }

    pub fn snap(&mut self, value: f32) {
        self.from = value;
        self.from_vel = 0.0;
        self.target = value;
        self.value = value;
        self.velocity = 0.0;
        self.settle_after_ms = 0;
        self.settled = true;
    }

    /// Evaluates the spring at `now_ms`. Returns true if value or settled state changed.
    pub fn sample(&mut self, now_ms: u64, reduced_motion: bool) -> bool {
        if self.settled {
            return false;
        }
        if reduced_motion {
            let changed = (self.value - self.target).abs() > 1e-6;
            self.snap(self.target);
            return changed;
        }
        let elapsed_ms = now_ms.saturating_sub(self.started_at_ms);
        if elapsed_ms >= self.settle_after_ms {
            self.snap(self.target);
            return true;
        }
        let (pos, vel) = self
            .spring
            .sample(self.from, self.from_vel, self.target, elapsed_ms as f32 / 1000.0);
        let changed = (pos - self.value).abs() > 1e-5;
        self.value = pos;
        self.velocity = vel;
        changed
    }
}

/// Snapshot of one thinking-motion frame.
#[derive(Clone, Debug, PartialEq)]
pub struct ThinkingFrame {
    pub progress: f32,
    pub scale_x: f32,
    pub scale_y: f32,
    pub dots: [f32; 3],
    pub status_index: usize,
}

impl Default for ThinkingFrame {
    fn default() -> Self {
        Self {
            progress: 0.0,
            scale_x: 1.0,
            scale_y: 1.0,
            dots: [0.55; 3],
            status_index: 0,
        }
    }
}

/// Thinking-only avatar motion controller.
/// Schedules wakes ONLY while thinking or while the exit spring is settling.
#[derive(Clone, Debug)]
pub struct ThinkingMotion {
    active: bool,
    enter_exit: SpringTrack,
    started_at_ms: Option<u64>,
    exit_wave: f32,
    frame: ThinkingFrame,
}

impl Default for ThinkingMotion {
    fn default() -> Self {
        Self::new()
    }
}

impl ThinkingMotion {
    pub fn new() -> Self {
        Self {
            active: false,
            enter_exit: SpringTrack::new(0.0),
            started_at_ms: None,
            exit_wave: 0.0,
            frame: ThinkingFrame::default(),
        }
    }

    pub fn is_active(&self) -> bool {
        self.active
    }

    pub fn springs_active(&self) -> bool {
        !self.enter_exit.is_settled()
    }

    pub fn frame(&self) -> &ThinkingFrame {
        &self.frame
    }

    /// Transitions into or out of thinking using POP (420/24) on enter and EXIT (380/36) on exit.
    pub fn set_thinking(&mut self, thinking: bool, now_ms: u64, reduced_motion: bool) {
        if thinking == self.active {
            if reduced_motion && !self.enter_exit.is_settled() {
                self.enter_exit.snap(if thinking { 1.0 } else { 0.0 });
                self.frame.progress = self.enter_exit.value();
            }
            return;
        }
        self.active = thinking;
        if thinking {
            self.started_at_ms = Some(now_ms);
            self.enter_exit.retarget(1.0, POP_K, POP_C, now_ms, reduced_motion);
        } else {
            self.enter_exit.retarget(0.0, EXIT_K, EXIT_C, now_ms, reduced_motion);
        }
        if reduced_motion {
            self.frame.progress = self.enter_exit.value();
            self.frame.scale_x = 1.0;
            self.frame.scale_y = 1.0;
            self.frame.dots = [0.55; 3];
            if !thinking {
                self.frame.status_index = 0;
            }
        }
    }

    /// Advances thinking motion at `now_ms`. Returns `(changed, next_wake_ms)`.
    /// Returns `None` wake whenever not thinking and the exit spring has settled (T06/T07/T08).
    pub fn tick(&mut self, now_ms: u64, step_count: usize, reduced_motion: bool) -> (bool, Option<u64>) {
        // Nothing thinking and spring completely settled: zero work, zero wakes.
        if !self.active && self.enter_exit.is_settled() {
            let rest = ThinkingFrame::default();
            let changed = self.frame != rest;
            self.frame = rest;
            return (changed, None);
        }

        if reduced_motion {
            let s_changed = self.enter_exit.sample(now_ms, true);
            if !self.active {
                let rest = ThinkingFrame::default();
                let changed = s_changed || self.frame != rest;
                self.frame = rest;
                return (changed, None);
            }
            let started = *self.started_at_ms.get_or_insert(now_ms);
            let elapsed = now_ms.saturating_sub(started);
            let status_index = if step_count > 1 {
                (elapsed / STATUS_STEP_MS) as usize
            } else {
                0
            };
            let next = ThinkingFrame {
                progress: 1.0,
                scale_x: 1.0,
                scale_y: 1.0,
                dots: [0.55; 3],
                status_index,
            };
            let changed = s_changed || self.frame != next;
            self.frame = next;
            let wake = if step_count > 1 {
                Some(STATUS_STEP_MS - (elapsed % STATUS_STEP_MS))
            } else {
                None
            };
            return (changed, wake);
        }

        let s_changed = self.enter_exit.sample(now_ms, false);
        let progress = self.enter_exit.value();
        if self.active {
            let started = *self.started_at_ms.get_or_insert(now_ms);
            let elapsed_ms = now_ms.saturating_sub(started);
            let elapsed_s = elapsed_ms as f32 / 1000.0;
            // ±6% opposite-axis squash & stretch at ~1.1 Hz, envelope-driven by POP spring (T01/T03).
            let wave = (TAU * SQUASH_HZ * elapsed_s).sin();
            self.exit_wave = wave;
            let amp = SQUASH_AMP * progress.clamp(0.0, 1.0);
            let scale_x = 1.0 + amp * wave;
            let scale_y = 1.0 - amp * wave;
            // 3 dots pulsing in turn (120° phase offset each), blended by spring progress.
            let dot_blend = progress.clamp(0.0, 1.0);
            let dot_phase = TAU * (elapsed_ms % DOT_CYCLE_MS) as f32 / DOT_CYCLE_MS as f32;
            let dots = [0, 1, 2].map(|i| {
                let s = (dot_phase - (i as f32) * (TAU / 3.0)).sin();
                let pulse = 0.28 + 0.67 * (0.5 + 0.5 * s);
                0.55 + dot_blend * (pulse - 0.55)
            });
            let status_index = if step_count > 1 {
                (elapsed_ms / STATUS_STEP_MS) as usize
            } else {
                0
            };
            let next = ThinkingFrame {
                progress,
                scale_x,
                scale_y,
                dots,
                status_index,
            };
            let changed = s_changed || self.frame != next;
            self.frame = next;
            let step_ms = if self.enter_exit.is_settled() {
                THINKING_FRAME_MS
            } else {
                ACTIVE_FRAME_MS
            };
            return (changed, Some(step_ms));
        }

        // Exiting thinking: ease scale smoothly via EXIT spring until settled, then stop all wakes (T03/T04/T06).
        let settled = self.enter_exit.is_settled();
        let exit_amp = if settled { 0.0 } else { SQUASH_AMP * progress.clamp(0.0, 1.0) };
        let next = ThinkingFrame {
            progress,
            scale_x: 1.0 + exit_amp * self.exit_wave,
            scale_y: 1.0 - exit_amp * self.exit_wave,
            dots: [0.55; 3],
            status_index: 0,
        };
        let changed = s_changed || self.frame != next;
        self.frame = next;
        let wake = (!settled).then_some(ACTIVE_FRAME_MS);
        (changed, wake)
    }

    pub fn reset(&mut self) {
        self.active = false;
        self.started_at_ms = None;
        self.exit_wave = 0.0;
        self.enter_exit.snap(0.0);
        self.frame = ThinkingFrame::default();
    }
}

/// Picks the real status step to display for `status_index`.
/// Returns `None` when no real steps exist — never invents fake steps (T02).
pub fn status_text<'a>(steps: &'a [String], status_index: usize) -> Option<&'a str> {
    if steps.is_empty() {
        None
    } else {
        Some(steps[status_index % steps.len()].as_str())
    }
}

fn scale_pt(pt: [f32; 2], sx: f32, sy: f32) -> [f32; 2] {
    let cx = FOX_VIEW * 0.5;
    let cy = FOX_VIEW * 0.5;
    [cx + (pt[0] - cx) * sx, cy + (pt[1] - cy) * sy]
}

fn quad_socket(p0: [f32; 2], c1: [f32; 2], p1: [f32; 2], c2: [f32; 2], sx: f32, sy: f32) -> Vec<[f32; 2]> {
    const N: usize = 8;
    let mut pts = Vec::with_capacity(N * 2);
    for i in 0..N {
        let t = i as f32 / N as f32;
        let mt = 1.0 - t;
        let x = mt * mt * p0[0] + 2.0 * mt * t * c1[0] + t * t * p1[0];
        let y = mt * mt * p0[1] + 2.0 * mt * t * c1[1] + t * t * p1[1];
        pts.push(scale_pt([x, y], sx, sy));
    }
    for i in 0..N {
        let t = i as f32 / N as f32;
        let mt = 1.0 - t;
        let x = mt * mt * p1[0] + 2.0 * mt * t * c2[0] + t * t * p0[0];
        let y = mt * mt * p1[1] + 2.0 * mt * t * c2[1] + t * t * p0[1];
        pts.push(scale_pt([x, y], sx, sy));
    }
    pts
}

/// Builds the Vestra silver fox from `public/icon.svg` with squash & stretch `(scale_x, scale_y)`.
/// Palette (T09): #ffffff, #dddfea, #a3a5b0, ear tips #7d808c, sockets #0c0b0c, eyes/nose #ffac68.
pub fn vestra_fox_shape(scale_x: f32, scale_y: f32) -> Shape {
    let sx = scale_x.clamp(0.85, 1.15);
    let sy = scale_y.clamp(0.85, 1.15);
    let pt = |x: f32, y: f32| scale_pt([x, y], sx, sy);

    let left_half = vec![pt(104.0, 112.0), pt(256.0, 236.0), pt(256.0, 420.0), pt(112.0, 300.0)];
    let right_half = vec![pt(408.0, 112.0), pt(256.0, 236.0), pt(256.0, 420.0), pt(400.0, 300.0)];
    let left_ear = vec![pt(104.0, 112.0), pt(196.0, 187.0), pt(150.0, 210.0)];
    let right_ear = vec![pt(408.0, 112.0), pt(316.0, 187.0), pt(362.0, 210.0)];
    let left_socket = quad_socket([150.0, 262.0], [190.0, 252.0], [222.0, 290.0], [180.0, 300.0], sx, sy);
    let right_socket = quad_socket([362.0, 262.0], [322.0, 252.0], [290.0, 290.0], [332.0, 300.0], sx, sy);
    let nose = vec![pt(240.0, 346.0), pt(272.0, 346.0), pt(256.0, 366.0)];

    let silver = Gradient::linear(
        pt(256.0, 112.0),
        pt(408.0, 420.0),
        [
            (0.0, ui::rgb("#ffffff")),
            (0.5, ui::rgb("#dddfea")),
            (1.0, ui::rgb("#a3a5b0")),
        ],
    );
    let ear_tip = ui::rgb("#7d808c");
    let socket = ui::rgb("#0c0b0c");
    let amber = ui::rgb("#ffac68");

    let eye_rect = |x: f32, y: f32, w: f32, h: f32| {
        let p0 = pt(x, y);
        let p1 = pt(x + w, y + h);
        [p0[0], p0[1], (p1[0] - p0[0]).max(1.0), (p1[1] - p0[1]).max(1.0)]
    };

    Shape::new()
        .view_box(FOX_VIEW, FOX_VIEW)
        .fill(left_half, Color::WHITE)
        .fill_gradient(right_half, silver)
        .fill(left_ear, ear_tip)
        .fill(right_ear, ear_tip)
        .fill(left_socket, socket)
        .fill(right_socket, socket)
        .rounded_rect(eye_rect(181.0, 262.0, 12.0, 32.0), 6.0 * sx, amber)
        .rounded_rect(eye_rect(319.0, 262.0, 12.0, 32.0), 6.0 * sx, amber)
        .fill(nose, amber)
}

/// Draws a bot's avatar face in the Notch pill:
/// - A fox without a colour of its own is the silver fox from `public/icon.svg` (T09).
/// - Every other face comes from `mascot.rs`, in the bot's own colour when it has one.
/// - Only applies squash & stretch when `frame` is `Some` (thinking) and `!reduced_motion`.
pub fn face(
    animal: Animal,
    frame: Option<&ThinkingFrame>,
    size: f32,
    reduced_motion: bool,
    tint: Option<mascot::Tint>,
    k: &Kit,
) -> El {
    let (sx, sy) = match frame {
        Some(f) if !reduced_motion => {
            let p = f.progress.clamp(0.0, 1.25);
            let pop = 1.0 + (p - 1.0).max(0.0) * 0.5;
            (
                (1.0 + (f.scale_x - 1.0) * p.min(1.0)) * pop,
                (1.0 + (f.scale_y - 1.0) * p.min(1.0)) * pop,
            )
        }
        _ => (1.0, 1.0),
    };
    if animal == Animal::Fox && tint.is_none_or(|tint| tint.color.is_none()) {
        canvas(vestra_fox_shape(sx, sy)).size(size, size)
    } else {
        let inner = mascot::face_in(animal, None, size, tint, k);
        if (sx - 1.0).abs() > 1e-4 || (sy - 1.0).abs() > 1e-4 {
            el().size(size, size).center().child(
                el().size(size * sx, size * sy).center().child(inner),
            )
        } else {
            inner
        }
    }
}

#[cfg(test)]
#[path = "bot_avatar_tests.rs"]
mod tests;
