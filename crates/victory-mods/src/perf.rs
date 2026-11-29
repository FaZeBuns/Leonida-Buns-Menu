//! Frame timing in the log, so one run can be compared with the last.
//!
//! F7 draws the frame rate on screen, which is no use for comparing a Series S
//! run with a Series X one after the fact. This keeps the same numbers and
//! writes a line every five seconds: average, worst frame, and the frames
//! counted, so a launcher change can be measured instead of eyeballed.

use std::sync::Mutex;
use std::time::Instant;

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
