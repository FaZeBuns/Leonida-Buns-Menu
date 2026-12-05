//! F2 / Home-button "TEST ALL": one press queues a safe check in every
//! script-thread feature at once.
//!
//! Each feature keeps its own queue and reports to its own Result readout as
//! its script-thread work lands (money, vehicle spawn, weapons, weather,
//! wardrobe swap, emote, heal). This module only fans the request out, posts
//! one summary toast plus a scan-log line per stage, and sequences the two
//! spawns: the vehicle and the ped share one script-side spawn slot, so the
//! ped is queued only after the vehicle resolves instead of orphaning it.
//! Everything goes through the features' normal queue paths, so the menu
//! buttons and this test exercise exactly the same code. No run lasts longer
//! than 10 minutes: each stage stalls out after 2 minutes and a whole-run
//! clock aborts the run at the 10-minute mark.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::{Duration, Instant};

/// Set by the F2 hotkey (the pedpool hotkey thread) from any state: menu
/// open or closed, in-world or still loading.
static REQUESTED: AtomicBool = AtomicBool::new(false);

/// Fan-out stage: 0 idle, 1 vehicle queued (waiting for the script thread to
/// pick it up), 2 vehicle tracked (waiting for it to resolve), 3 ped queued,
/// 4 ped tracked. A fresh press while a run is going is ignored instead of
/// orphaning the tracked spawn, the way double-pressing spawn in the menu
/// would.
static STAGE: AtomicU32 = AtomicU32::new(0);
static STAGE_AT: Mutex<Option<Instant>> = Mutex::new(None);
/// When the current run started. The whole TEST ALL run — all four stages
/// together — never exceeds `RUN_TIMEOUT`, so one press cannot wedge the
/// harness for longer than 10 minutes.
static RUN_STARTED: Mutex<Option<Instant>> = Mutex::new(None);
/// A stage that never advances (script thread stalled) ends the run after
/// this, so F2 works again instead of staying wedged. Any single 120 s stall
/// ends the run on its own; the 10-minute whole-run clock below only binds
/// runs that keep making progress.
const STAGE_TIMEOUT: Duration = Duration::from_secs(120);
/// Hard ceiling for a whole TEST ALL run, from fan-out to done/abort.
const RUN_TIMEOUT: Duration = Duration::from_secs(10 * 60);

/// Queue a full test-all run. Cheap and idempotent: the present-thread tick
/// consumes the flag once.
pub fn request() {
    REQUESTED.store(true, Ordering::Release);
}

fn stage_at_now() {
    if let Ok(mut slot) = STAGE_AT.lock() {
        *slot = Some(Instant::now());
    }
}

fn run_start_now() {
    let now = Instant::now();
    if let Ok(mut slot) = RUN_STARTED.lock() {
        *slot = Some(now);
    }
    if let Ok(mut slot) = STAGE_AT.lock() {
        *slot = Some(now);
    }
}

fn run_clear() {
    if let Ok(mut slot) = RUN_STARTED.lock() {
        *slot = None;
    }
    if let Ok(mut slot) = STAGE_AT.lock() {
        *slot = None;
    }
}

fn run_elapsed() -> Option<Duration> {
    RUN_STARTED.lock().ok()?.as_ref().map(|at| at.elapsed())
}

fn stage_started_ago() -> Option<Duration> {
    STAGE_AT.lock().ok()?.as_ref().map(|at| at.elapsed())
}

/// Abort a wedged run and report it. The whole-run 10-minute cap is checked
/// first so its message stays honest; the per-stage 2-minute timer catches
/// quieter stalls. Returns true when a run was aborted. Single place that
/// owns both clocks' expiry, so the two tick call sites cannot drift apart.
fn expire_if_stalled() -> bool {
    if STAGE.load(Ordering::Acquire) == 0 {
        return false;
    }
    if run_elapsed().is_some_and(|ago| ago >= RUN_TIMEOUT) {
        announce("test-all timed out after 10 min — run it again");
        STAGE.store(0, Ordering::Release);
        run_clear();
        return true;
    }
    if stage_started_ago().is_some_and(|ago| ago >= STAGE_TIMEOUT) {
        announce("script thread stalled — run it again");
        STAGE.store(0, Ordering::Release);
        // A stalled stage ends the run, so the 10-minute clock restarts with
        // the next press instead of leaking into it.
        run_clear();
        return true;
    }
    false
}

/// One summary line to the overlay toast and the scan log. Under test this
/// records into a buffer instead, so `cargo test` never appends to the
/// user's real scan log.
#[cfg(not(test))]
fn announce(line: &str) {
    crate::pedpool::notify(line.to_owned());
    crate::scan::log(&format!("test-all: {line}"));
}

#[cfg(test)]
static TEST_ANNOUNCED: Mutex<Vec<String>> = Mutex::new(Vec::new());

#[cfg(test)]
fn announce(line: &str) {
    if let Ok(mut slot) = TEST_ANNOUNCED.lock() {
        slot.push(line.to_owned());
    }
}

/// Present-thread fan-out. Called every frame from the Victory present-thread
/// tick (`victory-gpu/src/mods.rs`) and from the fork/Darner overlay timer, so
/// every build reaches it. Consuming the menu action here too keeps the Home
/// button and the F2 hotkey on the same path.
pub fn tick() {
    let from_key = REQUESTED.swap(false, Ordering::AcqRel);
    let from_menu = crate::menu::take_action("test.all");
    // Expire a wedged run first, so mashing F2 during a stall cannot wedge
    // past the cap: the abort lands on this press instead of the next frame.
    // When a press expires the old run we stop there — the user presses again
    // for a fresh run — so one press never reports both "timed out" and
    // "test-all sent" at once.
    if expire_if_stalled() && (from_key || from_menu) {
        return;
    }
    if from_key || from_menu {
        if STAGE.load(Ordering::Acquire) != 0 {
            announce("already running — wait for it to finish");
            return;
        } else if crate::scan::image_base() == 0 {
            announce("game image not ready — try again in-world");
        } else {
            // Every queue is single-slot per feature and each line below owns a
            // different queue — except the two spawns, which share one
            // script-side slot. The vehicle goes now; the ped follows once the
            // vehicle resolves (stage 2 below).
            crate::money::queue_test();
            crate::vehicles::queue_test_spawn();
            crate::weapons::queue_test();
            crate::weather::queue_test();
            crate::emotes::queue_test();
            crate::extras::queue_test_heal();
            announce("test-all sent: +$1k, Emerus, heal, weapons, storm, dance — Lucia next");
            STAGE.store(1, Ordering::Release);
            run_start_now();
        }
        if STAGE.load(Ordering::Acquire) == 0 {
            // A press that did not start a run (ignored or not-ready) never
            // reaches the stage machine below.
            return;
        }
        // A fresh press that just started a run (stage 1, clocks just set)
        // falls through to the stage machine below.
    }
    match STAGE.load(Ordering::Acquire) {
        0 => {}
        1 => {
            // The script thread picked the vehicle up: it owns the slot now.
            if !crate::scriptvm::spawn_idle() {
                announce("Emerus dispatching — waiting for the spawn");
                STAGE.store(2, Ordering::Release);
                stage_at_now();
            }
        }
        2 => {
            // The vehicle resolved (spawned, refused or timed out): the slot
            // is free, so the ped no longer orphans anything.
            if crate::scriptvm::spawn_idle() {
                crate::wardrobe::queue_test();
                announce("Emerus finished (see Vehicles) — Lucia queued");
                STAGE.store(3, Ordering::Release);
                stage_at_now();
            }
        }
        3 => {
            if !crate::scriptvm::spawn_idle() {
                announce("Lucia dispatching — waiting for the spawn");
                STAGE.store(4, Ordering::Release);
                stage_at_now();
            }
        }
        4 => {
            if crate::scriptvm::spawn_idle() {
                announce("test-all done: see money, vehicle, weapons, weather, wardrobe, emotes, extras");
                STAGE.store(0, Ordering::Release);
                run_clear();
            }
        }
        _ => {
            STAGE.store(0, Ordering::Release);
            run_clear();
        }
    }
    // The same expiry owns the tail end of the tick: a stage that stalled
    // while this frame ran aborts here instead of lingering.
    expire_if_stalled();
}

#[cfg(test)]
mod tests {
    use super::*;

    /// These tests share the module's statics, so they run one at a time.
    static LOCK: Mutex<()> = Mutex::new(());

    fn reset() {
        REQUESTED.store(false, Ordering::Release);
        STAGE.store(0, Ordering::Release);
        if let Ok(mut slot) = STAGE_AT.lock() {
            *slot = None;
        }
        if let Ok(mut slot) = RUN_STARTED.lock() {
            *slot = None;
        }
        if let Ok(mut announced) = TEST_ANNOUNCED.lock() {
            announced.clear();
        }
    }

    fn announced() -> Vec<String> {
        TEST_ANNOUNCED
            .lock()
            .map(|slot| slot.clone())
            .unwrap_or_default()
    }

    #[test]
    fn request_sets_the_flag_for_the_next_tick() {
        let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        reset();
        request();
        assert!(REQUESTED.load(Ordering::Acquire));
        reset();
    }

    #[test]
    fn menu_button_consumes_without_a_game_image() {
        let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        reset();
        crate::menu::install_default();
        // Cursor 0 on Home is the TEST ALL button; Enter arms its action.
        {
            let mut menu = crate::menu::global();
            menu.stack = vec![0];
            menu.cursor = 0;
            menu.activate();
        }
        assert!(crate::menu::take_action("test.all"));
        // Pends it again: with no game image the tick reports not-ready and
        // stays idle instead of starting a run.
        {
            let mut menu = crate::menu::global();
            menu.stack = vec![0];
            menu.cursor = 0;
            menu.activate();
        }
        tick();
        assert_eq!(STAGE.load(Ordering::Acquire), 0);
        assert!(!crate::menu::take_action("test.all"));
        assert_eq!(
            announced(),
            ["game image not ready — try again in-world"],
            "one honest line, no log spam"
        );
        reset();
    }

    #[test]
    fn press_while_running_is_ignored() {
        let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        reset();
        STAGE.store(2, Ordering::Release);
        stage_at_now();
        run_start_now();
        request();
        tick();
        // No restart, no orphan: the tracked spawn keeps the slot.
        assert_eq!(STAGE.load(Ordering::Acquire), 2);
        assert!(!REQUESTED.load(Ordering::Acquire));
        assert_eq!(
            announced(),
            ["already running — wait for it to finish"],
        );
        reset();
    }

    #[test]
    fn stalled_stage_resets_so_f2_works_again() {
        let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        reset();
        STAGE.store(1, Ordering::Release);
        // A healthy whole-run clock with a stale stage clock: the abort
        // below proves the per-stage branch, not the whole-run cap.
        run_start_now();
        if let Ok(mut slot) = STAGE_AT.lock() {
            *slot = Some(Instant::now() - STAGE_TIMEOUT - Duration::from_secs(1));
        }
        tick();
        assert_eq!(STAGE.load(Ordering::Acquire), 0);
        assert_eq!(announced(), ["script thread stalled — run it again"]);
        assert!(run_elapsed().is_none(), "the clock restarts with the next press");
        reset();
    }

    #[test]
    fn progressing_run_still_aborts_at_the_ten_minute_cap() {
        let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        reset();
        // Stage 2 would advance while the spawn slot sits idle in tests, and
        // its stage clock is fresh — so only the whole-run cap can abort it.
        STAGE.store(2, Ordering::Release);
        if let Ok(mut slot) = STAGE_AT.lock() {
            *slot = Some(Instant::now());
        }
        if let Ok(mut slot) = RUN_STARTED.lock() {
            *slot = Some(Instant::now() - RUN_TIMEOUT - Duration::from_secs(1));
        }
        tick();
        assert_eq!(STAGE.load(Ordering::Acquire), 0);
        assert_eq!(
            announced(),
            ["test-all timed out after 10 min — run it again"],
        );
        reset();
    }

    #[test]
    fn whole_run_cannot_outlive_ten_minutes() {
        let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        assert_eq!(
            RUN_TIMEOUT,
            Duration::from_secs(10 * 60),
            "the cap the menu promises"
        );
        assert!(
            STAGE_TIMEOUT * 4 < RUN_TIMEOUT,
            "one 120 s stall ends the run long before the 10 min cap"
        );
    }

    #[test]
    fn press_on_an_expired_run_aborts_without_restarting() {
        let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        reset();
        STAGE.store(3, Ordering::Release);
        if let Ok(mut slot) = STAGE_AT.lock() {
            *slot = Some(Instant::now());
        }
        if let Ok(mut slot) = RUN_STARTED.lock() {
            *slot = Some(Instant::now() - RUN_TIMEOUT - Duration::from_secs(1));
        }
        request();
        tick();
        // The wedged run is gone and the press did not stack a new run on
        // the same tick: one line, one action per press.
        assert_eq!(STAGE.load(Ordering::Acquire), 0);
        assert!(!REQUESTED.load(Ordering::Acquire));
        assert_eq!(
            announced(),
            ["test-all timed out after 10 min — run it again"],
        );
        reset();
    }

    #[test]
    fn run_aborts_at_the_ten_minute_cap() {
        let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        reset();
        // Stage 3 waits for the ped pickup, so with no spawn active in tests
        // it sits still: the abort below proves the whole-run cap, not the
        // per-stage timer or a stage transition.
        STAGE.store(3, Ordering::Release);
        if let Ok(mut slot) = STAGE_AT.lock() {
            *slot = Some(Instant::now());
        }
        if let Ok(mut slot) = RUN_STARTED.lock() {
            *slot = Some(Instant::now() - RUN_TIMEOUT - Duration::from_secs(1));
        }
        tick();
        assert_eq!(STAGE.load(Ordering::Acquire), 0);
        assert_eq!(
            announced(),
            ["test-all timed out after 10 min — run it again"],
        );
        assert!(run_elapsed().is_none(), "the clock restarts with the next press");
        reset();
    }
}
