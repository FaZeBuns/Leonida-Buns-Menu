//! Weapons page for GTA VI (Xbox build `1794606036`).
//!
//! GTA VI has no `GIVE_WEAPON_TO_PED`. A weapon is an inventory item, and the
//! game itself hands the player a whole loadout with the synchronous
//! `_GIVE_WEAPON_COLLECTION_TO_PED(ped, collection, 0x066532DD "LoadOut")`
//! native (confirmed in game with the reference trainer). Ammo is managed with
//! the ped weapon natives. Everything here runs strictly on the idle game
//! script thread via [`script_thread_tick`]; the present thread only reads the
//! menu and queues a request.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use crate::menu::{self, Entry, Page};
use crate::pedpool::{guid_of, invoke_slots, notify, player_ped};

// ---------------------------------------------------------------------------
// Verified build 1794606036 RVAs (native table)
// ---------------------------------------------------------------------------

/// `_GIVE_WEAPON_COLLECTION_TO_PED(ped, collectionHash, reasonHash)` -> void.
const GIVE_WEAPON_COLLECTION_RVA: usize = 0x4A8_7EA0;
/// `SET_PED_INFINITE_AMMO_CLIP(ped, bool)` -> void.
const SET_INFINITE_CLIP_RVA: usize = 0x4A9_0C30;
/// `_REFILL_AMMO_IN_CURRENT_PED_WEAPON(ped)` -> bool.
const REFILL_AMMO_RVA: usize = 0x4A8_CA20;
/// `GET_BEST_PED_WEAPON(ped, bool, bool)` -> uint.
const GET_BEST_PED_WEAPON_RVA: usize = 0x4A8_21A0;
/// `GET_MAX_AMMO_IN_CLIP(ped, weaponHash)` -> int.
const GET_MAX_AMMO_IN_CLIP_RVA: usize = 0x4A8_4280;
/// `SET_AMMO_IN_CLIP(ped, weaponHash, ammo)` -> bool.
const SET_AMMO_IN_CLIP_RVA: usize = 0x4A8_E1C0;
/// `_REMOVE_ALL_PED_AMMO(ped)` -> void.
const REMOVE_ALL_AMMO_RVA: usize = 0x4A8_CD80;

/// The reason hash every shipped script passes when it hands over a loadout
/// (`"LoadOut"`, 610 call sites in the scripts).
const LOADOUT_REASON: u64 = 0x0665_32DD;

// ---------------------------------------------------------------------------
// Loadout catalog (collection hashes seen in the shipped scripts)
// ---------------------------------------------------------------------------

pub struct Collection {
    pub label: &'static str,
    hash: u32,
}

pub const COLLECTIONS: &[Collection] = &[
    Collection {
        label: "Full loadout",
        hash: 0xAFEF_2A99,
    },
    Collection {
        label: "All weapons (32)",
        hash: 0x8DB3_5C42,
    },
    Collection {
        label: "All weapons (25)",
        hash: 0xADBC_0C67,
    },
    Collection {
        label: "Melee",
        hash: 0x3B8F_078A,
    },
    Collection {
        label: "Fists or knife",
        hash: 0x9D55_58E1,
    },
    Collection {
        label: "Default",
        hash: 0xE4DF_46D5,
    },
];

pub const COLLECTION_LABELS: &[&str] = &[
    "Full loadout",
    "All weapons (32)",
    "All weapons (25)",
    "Melee",
    "Fists or knife",
    "Default",
];

// ---------------------------------------------------------------------------
// Menu installation & present-thread polling
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy)]
enum Request {
    GiveSelected,
    GiveFull,
    Refill,
    FillClip,
    RemoveAmmo,
}

static PENDING_FLAG: AtomicBool = AtomicBool::new(false);
static PENDING: Mutex<Option<Request>> = Mutex::new(None);
/// Whether the menu's infinite-clip switch is on, mirrored for the script
/// thread (reading the menu lock from the script thread is unnecessary).
static INFINITE_WANTED: AtomicBool = AtomicBool::new(false);
static LAST_INFINITE: OnceLock<Mutex<Option<(bool, Instant)>>> = OnceLock::new();

/// Registers the Weapons page on the in-game menu.
pub fn install(menu: &mut menu::Menu) {
    menu.add_page(
        Page::new("Weapons")
            .with(Entry::Readout("weapons.status"))
            .with(Entry::Choice("weapons.collection"))
            .with(Entry::Action("weapons.give.collection"))
            .with(Entry::Action("weapons.give.full"))
            .with(Entry::Toggle("weapons.infinite.clip"))
            .with(Entry::Action("weapons.refill"))
            .with(Entry::Action("weapons.fillclip"))
            .with(Entry::Action("weapons.removeammo"))
            .with(Entry::Note(
                "loadouts replace carried weapons; ammo options act on the current weapon",
            )),
    );
    menu.set_options("weapons.collection", COLLECTION_LABELS);
    menu.set_readout(
        "weapons.status",
        "pick a loadout, then press Give selected".to_owned(),
    );
}

/// Reads menu actions on the present thread and queues them for the script VM.
pub fn tick() {
    if !menu::visible() {
        return;
    }
    let image = crate::scan::image_base();
    if image == 0 {
        return;
    }

    let mut req: Option<Request> = None;
    {
        let mut menu = menu::global();
        INFINITE_WANTED.store(menu.toggle("weapons.infinite.clip"), Ordering::Release);
        if menu.take_action("weapons.give.full") {
            req = Some(Request::GiveFull);
        } else if menu.take_action("weapons.give.collection") {
            req = Some(Request::GiveSelected);
        } else if menu.take_action("weapons.refill") {
            req = Some(Request::Refill);
        } else if menu.take_action("weapons.fillclip") {
            req = Some(Request::FillClip);
        } else if menu.take_action("weapons.removeammo") {
            req = Some(Request::RemoveAmmo);
        }
    }

    if let Some(request) = req {
        menu::set_readout("weapons.status", "queued for script thread...".to_owned());
        queue(request);
    }
}

fn queue(request: Request) {
    if let Ok(mut slot) = PENDING.lock() {
        *slot = Some(request);
        PENDING_FLAG.store(true, Ordering::Release);
    }
}

// ---------------------------------------------------------------------------
// Script-thread execution (safe game thread only)
// ---------------------------------------------------------------------------

/// Runs queued weapon actions and the infinite-clip hold strictly on the
/// genuine idle game script thread (`scriptvm::maybe_tick`).
pub fn script_thread_tick(image: usize) {
    if image == 0 {
        return;
    }

    hold_infinite_clip(image);

    if !PENDING_FLAG.swap(false, Ordering::AcqRel) {
        return;
    }
    let request = match PENDING.lock() {
        Ok(mut slot) => slot.take(),
        Err(_) => None,
    };
    let Some(request) = request else {
        return;
    };

    let msg = match request {
        Request::GiveSelected => give_selected(image),
        Request::GiveFull => give_collection(image, COLLECTIONS[0].hash, COLLECTIONS[0].label),
        Request::Refill => refill(image),
        Request::FillClip => fill_clip(image),
        Request::RemoveAmmo => remove_ammo(image),
    };
    menu::set_readout("weapons.status", msg.clone());
    notify(msg);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn collection_catalog_matches_labels_and_is_not_empty() {
        assert_eq!(COLLECTIONS.len(), COLLECTION_LABELS.len());
        assert!(COLLECTIONS.iter().all(|c| c.hash != 0));
        assert_eq!(COLLECTIONS[0].label, "Full loadout");
        assert_eq!(COLLECTIONS[0].hash, 0xAFEF_2A99);
    }
}

fn player_guid(image: usize) -> Option<[u64; 2]> {
    let ped = player_ped(image)?;
    guid_of(image, ped)
}

fn give_selected(image: usize) -> String {
    let Some(label) = menu::global().choice("weapons.collection") else {
        return "no loadout selected".to_owned();
    };
    let Some(entry) = COLLECTIONS.iter().find(|c| c.label == label) else {
        return "no loadout selected".to_owned();
    };
    give_collection(image, entry.hash, entry.label)
}

fn give_collection(image: usize, collection: u32, label: &str) -> String {
    let Some(guid) = player_guid(image) else {
        return "no player ped yet".to_owned();
    };
    let mut args = [guid[0], guid[1], collection as u64, LOADOUT_REASON];
    invoke_slots(image, GIVE_WEAPON_COLLECTION_RVA, &mut args, 0);
    let msg = format!("gave {label} — weapons arrive over a few seconds");
    crate::scan::log(&format!(
        "weapons: collection '{}' (0x{collection:08X}) on {:016x}:{:016x}",
        label, guid[0], guid[1]
    ));
    msg
}

fn refill(image: usize) -> String {
    let Some(guid) = player_guid(image) else {
        return "no player ped yet".to_owned();
    };
    let mut args = [guid[0], guid[1]];
    let ok = (invoke_slots(image, REFILL_AMMO_RVA, &mut args, 1)[0] & 0xFF) != 0;
    if ok {
        "refilled the current weapon".to_owned()
    } else {
        "refill was refused — hold a weapon first".to_owned()
    }
}

fn fill_clip(image: usize) -> String {
    let Some(guid) = player_guid(image) else {
        return "no player ped yet".to_owned();
    };
    let mut best_args = [guid[0], guid[1], 0, 1];
    let weapon = invoke_slots(image, GET_BEST_PED_WEAPON_RVA, &mut best_args, 1)[0] as u32;
    if weapon == 0 {
        return "no weapon in hand to fill".to_owned();
    }
    let mut max_args = [guid[0], guid[1], weapon as u64];
    let max = invoke_slots(image, GET_MAX_AMMO_IN_CLIP_RVA, &mut max_args, 1)[0] as u32;
    if max == 0 {
        return "this weapon reports no clip size".to_owned();
    }
    let mut set_args = [guid[0], guid[1], weapon as u64, max as u64];
    let ok = (invoke_slots(image, SET_AMMO_IN_CLIP_RVA, &mut set_args, 1)[0] & 0xFF) != 0;
    if ok {
        format!("filled the clip to {max}")
    } else {
        "the clip fill was refused".to_owned()
    }
}

fn remove_ammo(image: usize) -> String {
    let Some(guid) = player_guid(image) else {
        return "no player ped yet".to_owned();
    };
    let mut args = [guid[0], guid[1]];
    invoke_slots(image, REMOVE_ALL_AMMO_RVA, &mut args, 0);
    "removed all carried ammo".to_owned()
}

fn hold_infinite_clip(image: usize) {
    let want = INFINITE_WANTED.load(Ordering::Acquire);
    let state = LAST_INFINITE.get_or_init(|| Mutex::new(None));
    let Ok(mut last) = state.lock() else {
        return;
    };
    let now = Instant::now();
    let due = match *last {
        Some((applied, at)) => applied != want || now.duration_since(at) >= Duration::from_millis(750),
        None => true,
    };
    if !due {
        return;
    }
    let Some(guid) = player_guid(image) else {
        return;
    };
    let mut args = [guid[0], guid[1], u64::from(want)];
    invoke_slots(image, SET_INFINITE_CLIP_RVA, &mut args, 0);
    *last = Some((want, now));
}
