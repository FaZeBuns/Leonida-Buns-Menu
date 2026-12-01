//! Frame timing in the log, so one run can be compared with the last.
//!
//! F7 draws the frame rate on screen, which is no use for comparing a Series S
//! run with a Series X one after the fact. This keeps the same numbers and
//! writes a line every five seconds: average, worst frame, and the frames
//! counted, so a launcher change can be measured instead of eyeballed.

use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::Instant;

/// The smoothed frame length as f32 bits, so the panel's FPS box reads it
/// without taking the log's mutex.
static FRAME_MS: AtomicU32 = AtomicU32::new(0);

/// Presented frames since the process started, so a HUD can take its own
/// sample over a window instead of smoothing one.
static FRAMES: AtomicU64 = AtomicU64::new(0);

/// Frames per second from the smoothed frame length; 0 before the first frame.
pub fn fps() -> f32 {
    let ms = frame_ms();
    if ms > 0.0 { 1000.0 / ms } else { 0.0 }
}

/// The smoothed frame length in milliseconds; 0 before the first frame.
pub fn frame_ms() -> f32 {
    f32::from_bits(FRAME_MS.load(Ordering::Relaxed))
}

/// Presented frames since the process started; `tick` advances it.
pub fn frames() -> u64 {
    FRAMES.load(Ordering::Relaxed)
}

struct Window {
    start: Instant,
    last: Option<Instant>,
    frames: u32,
    total: f64,
    worst: f64,
}

static WINDOW: Mutex<Option<Window>> = Mutex::new(None);

/// Called once per presented frame.
pub fn tick() {
    FRAMES.fetch_add(1, Ordering::Relaxed);
    let now = Instant::now();
    let mut slot = match WINDOW.lock() {
        Ok(slot) => slot,
        Err(_) => return,
    };
    let window = slot.get_or_insert(Window {
        start: now,
        last: None,
        frames: 0,
        total: 0.0,
        worst: 0.0,
    });
    let elapsed = now.duration_since(window.start).as_secs_f64();
    // The previous frame's length is the gap between the two ticks, which is
    // exactly what F7 shows.
    if let Some(last) = window.last {
        let frame = now.duration_since(last).as_secs_f64();
        window.frames += 1;
        window.total += frame;
        window.worst = window.worst.max(frame);
        // The panel's FPS box: an exponential average of the last frames, the
        // same number the log reports five seconds at a time.
        let observed = (frame * 1000.0) as f32;
        let smoothed = f32::from_bits(FRAME_MS.load(Ordering::Relaxed));
        let next = if smoothed > 0.0 {
            smoothed * 0.9 + observed * 0.1
        } else {
            observed
        };
        FRAME_MS.store(next.to_bits(), Ordering::Relaxed);
    }
    window.last = Some(now);
    if elapsed >= 5.0 && window.frames > 0 {
        let fps = window.frames as f64 / window.total.max(1e-6);
        let line = format!(
            "perf: {fps:.1} fps over {:.1} s ({} frames), worst {:.0} ms",
            elapsed,
            window.frames,
            window.worst * 1000.0
        );
        crate::scan::log(&line);
        *window = Window {
            start: now,
            last: Some(now),
            frames: 0,
            total: 0.0,
            worst: 0.0,
        };
    }
}
