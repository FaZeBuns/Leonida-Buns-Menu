//! The mod surface.
//!
//! Four pieces, each usable on its own:
//!
//! * [`menu`] — the in-game menu's state: pages, toggles, choices, readouts and
//!   the keys that move through them. It holds no graphics; the host GPU draws
//!   [`menu::lines`] as a texture over the presented frame.
//! * [`art`] — the panel painter: the picture Hydra's compositor uploads and
//!   the fork overlay blits, so every build draws the same panel.
//! * [`hooks`] — installing a jump over a function in memory we did not write,
//!   with a trampoline back into the original, plus the pattern scan that finds
//!   the function in the first place.
//! * [`keys`] — the keyboard edges the menu consumes, read from the host.
//! * [`dump`] — a JSON snapshot of what the runtime knows, written outside the
//!   repository.
//!
//! Nothing here reads game files. The menu and the dump describe this process;
//! a hook is installed on an address the caller already resolved.

pub mod art;
pub mod autobody;
pub mod banner;
pub mod codehook;
pub mod crashlog;
pub mod dump;
pub mod aim;
pub mod extras;
pub mod firstperson;
pub mod perf;
pub mod hooks;
pub mod kbm;
pub mod keys;
pub mod menu;
pub mod money;
pub mod emotes;
pub mod pad;
#[cfg(test)]
mod parity;
pub mod native_ids;
pub mod natives;
pub mod shvi_cmd;
pub mod pedpool;
pub mod pedpos;
pub mod player;
pub mod scan;
pub mod scriptvm;
pub mod selfdrive;
pub mod test_all;
pub mod vehicles;
pub mod wardrobe;
pub mod weapons;
pub mod weather;
pub mod writewatch;

/// Set by `buns_overlay::install_larp`: Larp owns most of its keyboard path,
/// so the shared mod hotkey thread only acts on the three world hotkeys Larp
/// shares (F5 god, F6 no-clip, F12 waypoint). It still runs the money
/// automation and samples the no-clip movement keys, and leaves Larp's own
/// F-row (including its F10 settings tree) alone.
static LARP_HOST: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn set_larp_host() {
    LARP_HOST.store(true, std::sync::atomic::Ordering::Release);
}

pub fn larp_host() -> bool {
    LARP_HOST.load(std::sync::atomic::Ordering::Acquire)
}

pub use dump::{Json, Snapshot, write_snapshot};
pub use codehook::RemapFn;
pub use hooks::{Code, Hook, ImportHook, Pattern};
pub use menu::{Entry, Kind, Line, Menu, Page};

/// Runs the whole feature layer on a present-thread host. Hydra calls this
/// from `victory-gpu/src/mods.rs`; the overlay calls it from its window timer
/// for every other build. One list, so a new feature cannot be wired into only
/// one host (which is how the forks lost money, weapons and vehicle buttons).
pub fn tick_all() {
    pedpool::auto();
    vehicles::tick();
    wardrobe::tick();
    weapons::tick();
    weather::tick();
    money::tick();
    extras::tick();
    selfdrive::tick();
    test_all::tick();
}
