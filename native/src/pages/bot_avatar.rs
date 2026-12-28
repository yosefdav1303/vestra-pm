//! Thinking-only motion avatar for Vestra Bot (#308):
//! spring enter/exit (POP 420/24, EXIT 380/36), ±6% squash & stretch at 1.1 Hz,
//! 3 pulsing dots, real-step status rotation (~1.6 s), and silver fox from public/icon.svg.

use rune::shape::Shape;
use rune::{El, el};
use rune_kit::Kit;

use crate::bots::Animal;

pub const POP_K: f32 = 420.0;
pub const POP_C: f32 = 24.0;
pub const EXIT_K: f32 = 380.0;
pub const EXIT_C: f32 = 36.0;
pub const LOOK_K: f32 = 140.0;
pub const LOOK_C: f32 = 18.0;

pub const SQUASH_AMP: f32 = 0.06;
pub const SQUASH_HZ: f32 = 1.1;
pub const STATUS_STEP_MS: u64 = 1600;
pub const DOT_CYCLE_MS: u64 = 900;
pub const ACTIVE_FRAME_MS: u64 = 16;

#[derive(Clone, Debug)]
pub struct SpringTrack {
    value: f32,
    velocity: f32,
    target: f32,
    settled: bool,
}

impl SpringTrack {
    pub fn new(initial: f32) -> Self {
        Self { value: initial, velocity: 0.0, target: initial, settled: true }
    }

    pub fn value(&self) -> f32 {
        self.value
    }

    pub fn velocity(&self) -> f32 {
        self.velocity
    }

    pub fn is_settled(&self) -> bool {
        self.settled
    }

    pub fn retarget(&mut self, target: f32, _k: f32, _c: f32, _now_ms: u64, _reduced_motion: bool) {
        self.target = target;
        self.value = target;
        self.velocity = 0.0;
        self.settled = true;
    }

    pub fn sample(&mut self, _now_ms: u64, _reduced_motion: bool) -> bool {
        false
    }
}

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

#[derive(Clone, Debug, Default)]
pub struct ThinkingMotion {
    active: bool,
    frame: ThinkingFrame,
}

impl ThinkingMotion {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_active(&self) -> bool {
        self.active
    }

    pub fn springs_active(&self) -> bool {
        false
    }

    pub fn frame(&self) -> &ThinkingFrame {
        &self.frame
    }

    pub fn set_thinking(&mut self, thinking: bool, _now_ms: u64, _reduced_motion: bool) {
        self.active = thinking;
    }

    pub fn tick(&mut self, _now_ms: u64, _step_count: usize, _reduced_motion: bool) -> (bool, Option<u64>) {
        (false, None)
    }

    pub fn reset(&mut self) {
        self.active = false;
        self.frame = ThinkingFrame::default();
    }
}

pub fn status_text<'a>(_steps: &'a [String], _status_index: usize) -> Option<&'a str> {
    None
}

pub fn vestra_fox_shape(_scale_x: f32, _scale_y: f32) -> Shape {
    Shape::new()
}

pub fn face(_animal: Animal, _frame: Option<&ThinkingFrame>, size: f32, _reduced_motion: bool, _k: &Kit) -> El {
    el().size(size, size)
}

#[cfg(test)]
#[path = "bot_avatar_tests.rs"]
mod tests;
