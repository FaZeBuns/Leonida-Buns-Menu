//! The one-button First Person sequence.
//!
//! The panel action closes the menu, puts the player in a car, waits three
//! seconds, opens the phone, waits five seconds, then presses Backspace and M
//! together. The native calls happen on the game's script thread; the waits and
//! the keyboard events run on the present thread.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::menu;

/// How long the player sits in the car before the phone opens.
const AFTER_CAR: Duration = Duration::from_secs(3);
/// How long the phone stays open before the camera keys are sent.
const AFTER_PHONE: Duration = Duration::from_secs(5);
/// A spawn can take a few seconds while the model streams.
const ENTER_TIMEOUT: Duration = Duration::from_secs(20);
/// One car-occupancy check per this interval while a spawn is streaming.
const CAR_POLL: Duration = Duration::from_millis(100);

/// B is the phone / D-pad Up in the GTA keyboard stand-in.
const PHONE_KEY: u8 = b'B';
const VK_BACK: u8 = 0x08;
const VK_M: u8 = b'M';
const KEYEVENTF_KEYUP: u32 = 0x0002;

#[derive(Debug, Clone, Copy)]
enum Stage {
    /// The script thread is choosing, entering or spawning the car.
    Entering,
    /// In the car; the phone is due at `at + AFTER_CAR`.
    InCar(Instant),
    /// The phone is up; Backspace + M are due at `at + AFTER_PHONE`.
    Phone(Instant),
}

struct Run {
    stage: Stage,
    started: Instant,
}

static RUN: Mutex<Option<Run>> = Mutex::new(None);
static PENDING_ENTRY: AtomicBool = AtomicBool::new(false);
static IN_CAR: AtomicBool = AtomicBool::new(false);
static FAILURE: Mutex<Option<String>> = Mutex::new(None);
static LAST_CAR_POLL: Mutex<Option<Instant>> = Mutex::new(None);

fn active() -> bool {
    RUN.lock()
        .map(|run| run.is_some())
        .unwrap_or(false)
}

fn fail(line: impl Into<String>) {
    if let Ok(mut slot) = FAILURE.lock() {
        *slot = Some(line.into());
    }
}

/// The panel action: close the menu and start the sequence. A second press
/// while it is running only says so.
pub fn start() {
    if active() {
        menu::global().set_readout("extras.status", "First Person: already running");
        return;
    }
    if let Ok(mut run) = RUN.lock() {
        *run = Some(Run {
            stage: Stage::Entering,
            started: Instant::now(),
        });
    }
    IN_CAR.store(false, Ordering::Release);
    PENDING_ENTRY.store(true, Ordering::Release);
    if let Ok(mut failure) = FAILURE.lock() {
        *failure = None;
    }
    if let Ok(mut last) = LAST_CAR_POLL.lock() {
        *last = None;
    }
    let mut menu = menu::global();
    // The title has to receive the phone and camera keys, not the panel.
    menu.open = false;
    menu.set_readout("extras.status", "First Person: getting into a car...");
}

/// Present thread, every frame: the three-second and five-second waits.
pub fn tick() {
    let Ok(mut slot) = RUN.lock() else {
        return;
    };
    let Some(run) = slot.as_mut() else {
        return;
    };
    let now = Instant::now();
    match run.stage {
        Stage::Entering => {
            if let Ok(mut failure) = FAILURE.lock() {
                if let Some(line) = failure.take() {
                    drop(failure);
                    *slot = None;
                    menu::global().set_readout("extras.status", line);
                    return;
                }
            }
            if IN_CAR.load(Ordering::Acquire) {
                run.stage = Stage::InCar(now);
                menu::global().set_readout(
                    "extras.status",
                    "First Person: in the car — phone in 3 seconds",
                );
            } else if now.saturating_duration_since(run.started) >= ENTER_TIMEOUT {
                *slot = None;
                menu::global().set_readout(
                    "extras.status",
                    "First Person: no car could be entered",
                );
            }
        }
        Stage::InCar(at) if now.saturating_duration_since(at) >= AFTER_CAR => {
            send_keys(TelephoneKeys::Phone);
            run.stage = Stage::Phone(now);
            menu::global().set_readout(
                "extras.status",
                "First Person: phone up — Backspace + M in 5 seconds",
            );
        }
        Stage::Phone(at) if now.saturating_duration_since(at) >= AFTER_PHONE => {
            send_keys(TelephoneKeys::BackspaceAndM);
            *slot = None;
            menu::global().set_readout("extras.status", "First Person: glitch keys sent");
        }
        Stage::InCar(_) | Stage::Phone(_) => {}
    }
}

/// Script thread: enter the nearest car, or create one when none is nearby.
/// Called from [`crate::extras::script_thread_tick`] on every game script tick.
pub fn script_thread_tick(image: usize) {
    if image == 0 || !active() {
        return;
    }
    if PENDING_ENTRY.swap(false, Ordering::AcqRel) {
        if crate::pedpool::player_vehicle_guid(image).is_some() {
            IN_CAR.store(true, Ordering::Release);
        } else {
            let line = crate::pedpool::vehicle_enter(image);
            if line.starts_with("entered") {
                IN_CAR.store(true, Ordering::Release);
            } else if let Some((class, model)) = crate::vehicles::first_person_car() {
                let line = crate::pedpool::vehicle_spawn(
                    image,
                    class.name,
                    model.name,
                    model.key,
                    true,
                );
                if !line.starts_with("spawning")
                    && !line.starts_with("spawned")
                    && !line.starts_with("queued")
                {
                    fail(format!("First Person: {line}"));
                }
            } else {
                fail("First Person: no car model is available to spawn");
            }
        }
    }
    if IN_CAR.load(Ordering::Acquire) {
        return;
    }
    let check = {
        let Ok(mut last) = LAST_CAR_POLL.lock() else {
            return;
        };
        let now = Instant::now();
        if last.is_some_and(|at| now.saturating_duration_since(at) < CAR_POLL) {
            false
        } else {
            *last = Some(now);
            true
        }
    };
    if check && crate::pedpool::player_vehicle_guid(image).is_some() {
        IN_CAR.store(true, Ordering::Release);
    }
}

#[derive(Clone, Copy)]
enum TelephoneKeys {
    Phone,
    BackspaceAndM,
}

/// Sends the keys through the Windows input queue. One batch for Backspace + M
/// so the game sees them together, then both are released 120 ms later.
fn send_keys(keys: TelephoneKeys) {
    let keys: &'static [u8] = match keys {
        TelephoneKeys::Phone => &[PHONE_KEY],
        TelephoneKeys::BackspaceAndM => &[VK_BACK, VK_M],
    };
    #[cfg(windows)]
    {
        let _ = std::thread::Builder::new()
            .name("buns-first-person-keys".to_owned())
            .spawn(move || {
                if !foreground_is_ours() {
                    menu::global().set_readout(
                        "extras.status",
                        "First Person: the game lost focus; press it again",
                    );
                    return;
                }
                for key in keys {
                    // SAFETY: keybd_event injects a normal keyboard event.
                    unsafe { keybd_event(*key, 0, 0, 0) };
                }
                std::thread::sleep(Duration::from_millis(120));
                for key in keys.iter().rev() {
                    // SAFETY: releases the keys pressed above.
                    unsafe { keybd_event(*key, 0, KEYEVENTF_KEYUP, 0) };
                }
            });
    }
    #[cfg(not(windows))]
    {
        let _ = keys;
    }
}

#[cfg(windows)]
#[link(name = "user32")]
unsafe extern "system" {
    fn keybd_event(vk: u8, scan: u8, flags: u32, extra: usize);
}

#[cfg(windows)]
fn foreground_is_ours() -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetForegroundWindow, GetWindowThreadProcessId,
    };
    // SAFETY: plain foreground-window queries.
    let window = unsafe { GetForegroundWindow() };
    if window.is_null() {
        return false;
    }
    let mut process = 0u32;
    // SAFETY: the process id is written to a valid local.
    unsafe { GetWindowThreadProcessId(window, &mut process) };
    process == std::process::id()
}

/// The menu row's description.
pub fn describe() -> &'static str {
    "Puts you in a car, opens the phone, then presses Backspace + M for first person"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_waits_are_three_and_five_seconds() {
        assert_eq!(AFTER_CAR, Duration::from_secs(3));
        assert_eq!(AFTER_PHONE, Duration::from_secs(5));
    }

    #[test]
    fn the_glitch_is_the_two_keys_together() {
        assert_eq!([VK_BACK, VK_M], [0x08, b'M']);
    }
}
