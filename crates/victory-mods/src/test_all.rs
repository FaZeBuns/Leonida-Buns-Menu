//! F2 / Home-button "TEST ALL": one press queues a safe check in every
//! script-thread feature at once.
//!
//! Each feature keeps its own queue and reports to its own Result readout as
//! its script-thread work lands (money, vehicle spawn, vehicle repair, vehicle
//! invincibility, weapons, infinite clip, weather, wardrobe swap, emote, heal).
//! This module only fans the request out, posts one summary toast plus a
//! scan-log line per stage, and sequences the work the game itself serialises:
//! the vehicle and the ped share one script-side spawn slot, and the vehicle
//! queue holds one action, so the ped is queued only after the vehicle has
//! resolved and the repair has had time to run. Everything goes through the
//! features' normal queue paths, so the menu buttons and this test exercise
//! exactly the same code. No run lasts longer than 10 minutes: each stage
//! stalls out after 2 minutes and a whole-run clock aborts the run at the
//! 10-minute mark.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::{Duration, Instant};

/// Set by the F2 hotkey (the pedpool hotkey thread) from any state: menu
/// open or closed, in-world or still loading.
static REQUESTED: AtomicBool = AtomicBool::new(false);

/// Fan-out stage: 0 idle, 1 vehicle queued (waiting for the script thread to
/// pick it up), 2 vehicle tracked (waiting for it to resolve), 3 repair queued,
/// 4 invincibility queued, 5 ped queued, 6 ped tracked. A fresh press while a
/// run is going is ignored instead of orphaning the tracked spawn, the way
/// double-pressing spawn in the menu would.
static STAGE: AtomicU32 = AtomicU32::new(0);
static STAGE_AT: Mutex<Option<Instant>> = Mutex::new(None);
/// When the current run started. The whole TEST ALL run — all six stages
/// together — never exceeds `RUN_TIMEOUT`, so one press cannot wedge the
/// harness for longer than 10 minutes.
static RUN_STARTED: Mutex<Option<Instant>> = Mutex::new(None);
/// When the next timed stage may fire. Repair and the one-shot invincibility
/// test each get a short settle window so their script-thread work lands before
/// the next action reuses a queue.
static NEXT_AT: Mutex<Option<Instant>> = Mutex::new(None);
/// A stage that never advances (script thread stalled) ends the run after
/// this, so F2 works again instead of staying wedged. Any single 120 s stall
/// ends the run on its own; the 10-minute whole-run clock below only binds
/// runs that keep making progress.
const STAGE_TIMEOUT: Duration = Duration::from_secs(120);
/// Hard ceiling for a whole TEST ALL run, from fan-out to done/abort.
const RUN_TIMEOUT: Duration = Duration::from_secs(10 * 60);
/// Time allowed for the repair native to run before the next tool is queued.
const REPAIR_SETTLE: Duration = Duration::from_secs(4);
/// Time allowed for the one-shot invincibility test before the ped is queued.
const TOOL_SETTLE: Duration = Duration::from_secs(3);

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

fn settle_in(after: Duration) {
    if let Ok(mut slot) = NEXT_AT.lock() {
        *slot = Some(Instant::now() + after);
    }
}

fn settle_due() -> bool {
    NEXT_AT
        .lock()
        .ok()
        .and_then(|slot| *slot)
        .is_none_or(|at| Instant::now() >= at)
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
    if let Ok(mut slot) = NEXT_AT.lock() {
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
        end_test_effects();
        STAGE.store(0, Ordering::Release);
        run_clear();
        return true;
    }
    if stage_started_ago().is_some_and(|ago| ago >= STAGE_TIMEOUT) {
        announce("script thread stalled — run it again");
        end_test_effects();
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

/// Under test, what the fan-out queued, so a unit test can prove the press
/// reaches every feature without a running title.
#[cfg(test)]
static TEST_DISPATCHED: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());

#[cfg(test)]
fn dispatched(name: &'static str) {
    if let Ok(mut slot) = TEST_DISPATCHED.lock() {
        slot.push(name);
    }
}

#[cfg(not(test))]
fn dispatched(_name: &'static str) {}

/// One press's fan-out: every feature that owns a private queue now, plus the
/// vehicle spawn that owns the shared spawn slot. Repair, invincibility and the
/// outfit follow from the stage machine because they reuse the vehicle queue
/// and the shared spawn slot.
fn fan_out() {
    crate::money::queue_test();
    dispatched("money");
    crate::vehicles::queue_test_spawn();
    dispatched("vehicle");
    crate::weapons::queue_test();
    dispatched("weapons");
    crate::weapons::queue_test_infinite();
    dispatched("infinite clip");
    crate::weather::queue_test();
    dispatched("weather");
    crate::emotes::queue_test();
    dispatched("emote");
    crate::extras::queue_test_heal();
    dispatched("heal");
    announce(
        "test-all sent: +$1k, Emerus, weapons + infinite clip, storm, dance, heal — repair, invincibility and Lucia next",
    );
    STAGE.store(1, Ordering::Release);
    run_start_now();
}

/// What the stage machine does on this frame. Kept pure so the whole sequence
/// is unit-tested without a title.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Advance {
    Wait,
    VehicleTookSlot,
    SpawnFreeQueueRepair,
    RepairSettledQueueInvincible,
    ToolsSettledQueuePed,
    PedTookSlot,
    Done,
}

fn advance(stage: u32, spawn_idle: bool, settle_due: bool) -> Advance {
    match stage {
        0 => Advance::Wait,
        1 if !spawn_idle => Advance::VehicleTookSlot,
        2 if spawn_idle => Advance::SpawnFreeQueueRepair,
        3 if settle_due => Advance::RepairSettledQueueInvincible,
        4 if settle_due => Advance::ToolsSettledQueuePed,
        5 if !spawn_idle => Advance::PedTookSlot,
        6 if spawn_idle => Advance::Done,
        1..=6 => Advance::Wait,
        _ => Advance::Done,
    }
}

/// Releases everything TEST ALL held or changed: the infinite-clip hold (the
/// saved switch is untouched) and the one-shot vehicle invincibility, unless
/// the player's own held switch owns the same car.
fn end_test_effects() {
    crate::weapons::end_test_infinite();
    crate::extras::end_test_vehicle();
}

/// Ends a completed run: captures every feature's Result line, releases the
/// test's effects, logs the results, and announces one short summary. The
/// weapon item route may still be running after the loadout scan; it reports
/// on its own.
fn finish() {
    let (money, vehicle, tools, weapons, weather, wardrobe, emotes, extras) = {
        let menu = crate::menu::global();
        (
            menu.readout("money.status").to_owned(),
            menu.readout("vehicle.status").to_owned(),
            menu.readout("extras.vehicle.status").to_owned(),
            menu.readout("weapons.status").to_owned(),
            menu.readout("weather.status").to_owned(),
            menu.readout("wardrobe.status").to_owned(),
            menu.readout("emotes.status").to_owned(),
            menu.readout("extras.status").to_owned(),
        )
    };
    end_test_effects();
    crate::scan::log(&format!(
        "test-all results: money=[{money}] vehicle=[{vehicle}] tools=[{tools}] weapons=[{weapons}] weather=[{weather}] wardrobe=[{wardrobe}] emotes=[{emotes}] extras=[{extras}]"
    ));
    announce(
        "test-all done: money, vehicle spawn + repair + invincibility, weapons + infinite clip, weather, outfit, emote, heal — read each page's Result",
    );
    STAGE.store(0, Ordering::Release);
    run_clear();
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
        } else if !crate::scriptvm::is_installed() {
            // The buttons queue work the game's script thread has to drain.
            // Say why nothing can run instead of starting a run that stalls.
            announce("script VM hook is inactive on this build — features cannot run");
        } else if !crate::scriptvm::is_ready() {
            announce("game scripts are still loading — press F2 once you are in-world");
        } else {
            fan_out();
        }
        if STAGE.load(Ordering::Acquire) == 0 {
            // A press that did not start a run (ignored or not-ready) never
            // reaches the stage machine below.
            return;
        }
        // A fresh press that just started a run (stage 1, clocks just set)
        // falls through to the stage machine below.
    }
    // An abort (or a press that started nothing) leaves the machine idle; do
    // not run the stage machine on stage 0, or an abort would also report the
    // run as complete in the same frame.
    if STAGE.load(Ordering::Acquire) == 0 {
        return;
    }
    let stage = STAGE.load(Ordering::Acquire);
    // Stage 1 is about the vehicle *queue*, not the spawn slot: a spawn that
    // is accepted and fails inside one script tick is never observed as
    // "busy", so waiting on `spawn_idle` alone could stall for two minutes.
    // Passing `pending()` as the idle bit advances only after the request was
    // consumed; stage 2 then waits for the real slot to free.
    let idle = if stage == 1 {
        crate::vehicles::pending()
    } else {
        crate::scriptvm::spawn_idle()
    };
    let next = advance(stage, idle, settle_due());
    match next {
        Advance::Wait => {}
        Advance::VehicleTookSlot => {
            // The script thread picked the vehicle up: it owns the slot now.
            announce("Emerus dispatching — waiting for the spawn");
            STAGE.store(2, Ordering::Release);
            stage_at_now();
        }
        Advance::SpawnFreeQueueRepair => {
            // The vehicle resolved (spawned, refused or timed out): the slot is
            // free and the vehicle queue is idle, so repair what just arrived.
            crate::vehicles::queue_test_repair();
            announce("Emerus finished (see Vehicles) — testing Repair & wash");
            STAGE.store(3, Ordering::Release);
            stage_at_now();
            settle_in(REPAIR_SETTLE);
        }
        Advance::RepairSettledQueueInvincible => {
            crate::extras::queue_test_vehicle_invincible();
            announce("repair sent — testing vehicle invincibility");
            STAGE.store(4, Ordering::Release);
            stage_at_now();
            settle_in(TOOL_SETTLE);
        }
        Advance::ToolsSettledQueuePed => {
            crate::wardrobe::queue_test();
            announce("invincibility sent — Lucia queued");
            STAGE.store(5, Ordering::Release);
            stage_at_now();
        }
        Advance::PedTookSlot => {
            announce("Lucia dispatching — waiting for the spawn");
            STAGE.store(6, Ordering::Release);
            stage_at_now();
        }
        Advance::Done => finish(),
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
        if let Ok(mut slot) = NEXT_AT.lock() {
            *slot = None;
        }
        if let Ok(mut announced) = TEST_ANNOUNCED.lock() {
            announced.clear();
        }
        if let Ok(mut sent) = TEST_DISPATCHED.lock() {
            sent.clear();
        }
        crate::weapons::end_test_infinite();
    }

    fn announced() -> Vec<String> {
        TEST_ANNOUNCED
            .lock()
            .map(|slot| slot.clone())
            .unwrap_or_default()
    }

    fn dispatched() -> Vec<&'static str> {
        TEST_DISPATCHED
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
    fn fan_out_reaches_every_immediately_queueable_feature() {
        let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        reset();
        crate::menu::install_default();
        fan_out();
        assert_eq!(
            dispatched(),
            [
                "money",
                "vehicle",
                "weapons",
                "infinite clip",
                "weather",
                "emote",
                "heal"
            ],
            "the press queues one check per feature, and the stages add repair, invincibility and the outfit"
        );
        assert_eq!(STAGE.load(Ordering::Acquire), 1);
        assert!(run_elapsed().is_some());
        reset();
    }

    #[test]
    fn the_stage_machine_sequences_spawn_then_tools_then_ped() {
        // Stage 1 waits until the spawn takes the shared slot.
        assert_eq!(advance(1, true, true), Advance::Wait);
        assert_eq!(advance(1, false, true), Advance::VehicleTookSlot);
        // Stage 2 waits for the spawn to resolve, then repair takes the queue.
        assert_eq!(advance(2, false, true), Advance::Wait);
        assert_eq!(advance(2, true, true), Advance::SpawnFreeQueueRepair);
        // Stages 3 and 4 each wait for their settle window.
        assert_eq!(advance(3, true, false), Advance::Wait);
        assert_eq!(advance(3, true, true), Advance::RepairSettledQueueInvincible);
        assert_eq!(advance(4, true, false), Advance::Wait);
        assert_eq!(advance(4, true, true), Advance::ToolsSettledQueuePed);
        // Stage 5 waits for the ped spawn to take the slot; stage 6 for it to
        // resolve.
        assert_eq!(advance(5, true, true), Advance::Wait);
        assert_eq!(advance(5, false, true), Advance::PedTookSlot);
        assert_eq!(advance(6, false, true), Advance::Wait);
        assert_eq!(advance(6, true, true), Advance::Done);
        // An unknown stage ends the run instead of wedging it.
        assert_eq!(advance(99, true, true), Advance::Done);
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
        assert!(REPAIR_SETTLE < STAGE_TIMEOUT);
        assert!(TOOL_SETTLE < STAGE_TIMEOUT);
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
        // Stage 3 waits for its settle window, so with a fresh stage clock it
        // sits still: the abort below proves the whole-run cap, not the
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
