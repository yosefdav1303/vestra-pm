//! The Notch's network speed test: a background download against Cloudflare's speed
//! endpoint, measured as plain throughput. One test at a time, process-wide, so every
//! Notch window watching it sees the same run.

use std::io::Read;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Where the measurement stands, newest run only.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Speed {
    Idle,
    Running,
    /// Download throughput in megabits per second.
    Done(f64),
    Failed,
}

static STATE: Mutex<Speed> = Mutex::new(Speed::Idle);

/// Cloudflare's speed test endpoint: 20 MB is enough for a few seconds of measure
/// on fast lines without punishing slow ones, since the read stops at `LONGEST`.
const URL: &str = "https://speed.cloudflare.com/__down?bytes=20000000";
/// The read gives up here even if the file isn't done: the measure uses what arrived.
const LONGEST: Duration = Duration::from_secs(10);

pub fn read() -> Speed {
    STATE.lock().map(|state| *state).unwrap_or(Speed::Idle)
}

/// Starts a test if none is running; the result lands in [`read`].
pub fn start() {
    {
        let Ok(mut state) = STATE.lock() else {
            return;
        };
        if *state == Speed::Running {
            return;
        }
        *state = Speed::Running;
    }
    std::thread::spawn(|| {
        let outcome = measure();
        if let Ok(mut state) = STATE.lock() {
            *state = outcome;
        }
        // The panel redraws on its next tick either way.
    });
}

fn measure() -> Speed {
    let started = Instant::now();
    let Ok(response) = ureq::get(URL)
        .timeout(std::time::Duration::from_secs(15))
        .call()
    else {
        return Speed::Failed;
    };
    let mut reader = response.into_reader();
    let mut buffer = [0_u8; 64 * 1024];
    let mut bytes = 0_u64;
    loop {
        if started.elapsed() >= LONGEST {
            break;
        }
        match reader.read(&mut buffer) {
            Ok(0) => break,
            Ok(got) => bytes += got as u64,
            Err(_) => break,
        }
    }
    let secs = started.elapsed().as_secs_f64();
    if bytes < 100_000 || secs <= 0.0 {
        return Speed::Failed;
    }
    Speed::Done(bytes as f64 * 8.0 / secs / 1_000_000.0)
}
