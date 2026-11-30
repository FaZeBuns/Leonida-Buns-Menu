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
use crate::pedpool::{guid_of, invoke_slots, notify, player_ped, player_ped_ref};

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
/// `HAS_PED_GOT_WEAPON(ped, weaponHash, p2, onlyCheckPlayerInventory)` -> bool.
const HAS_PED_GOT_WEAPON_RVA: usize = 0x4A8_81D0;

/// Weapon hashes the shipped scripts pass (the trainer's 46-item read-back
/// list). A collection replaces the ped's loadout, so we count these after
/// each candidate to see which collection actually handed weapons over.
const KNOWN_WEAPONS: &[u32] = &[
    0x5595_784F, 0x5875_B5DC, 0x9C77_67FE, 0x9F8B_DBF9, 0x9B87_7501, 0x298D_4E30,
    0xEBA4_BBDE, 0xD17E_2826, 0x74FB_F8D2, 0x0555_971D, 0xF238_661C, 0x5AAE_9333,
    0x13A8_DC79, 0x25EA_E03C, 0x59AF_43D5, 0xF591_E1D5, 0x0208_AC5F, 0x1D1E_ABBB,
    0x2B14_D923, 0x6D3C_24F6, 0xD39B_ACD9, 0xE957_8D10, 0x241C_85A2, 0x517A_B3F0,
    0x25DC_BACC, 0x5DD5_E66D, 0xA0F6_D6A7, 0x362C_337E, 0x6EE1_85AC, 0xA120_AF7B,
    0xA602_3444, 0xF6F0_83A9, 0x163B_0DF6, 0x29E4_8687, 0x2F82_4957, 0x4E58_5B87,
    0x6B99_2EEE, 0x85E4_1350, 0xCECD_88AB, 0x1F1A_340C, 0x817F_229B, 0x42A2_194A,
    0x6AF5_3031, 0x82AC_E2D4, 0xC24E_18BF, 0xF2FB_85F4,
];

/// Collections to try for the full-loadout button. The first is the game's
/// generic default, which is *not* the big one; the rest are the collections
/// the shipped scripts use most after it.
const SCAN_ORDER: &[usize] = &[0, 1, 2, 3, 4, 5];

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

struct CollectionScan {
    /// Index into [`SCAN_ORDER`] to apply next.
    next: usize,
    next_at: Instant,
    best: Option<(usize, u32)>,
}

static SCAN: Mutex<Option<CollectionScan>> = Mutex::new(None);
/// How long the engine needs before a handed-over loadout is readable.
const SCAN_STEP: Duration = Duration::from_millis(3500);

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
        "pick a loadout, or press Give full to test them all".to_owned(),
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
pub fn script_thread_tick(image: usize, thread: usize) {
    if image == 0 {
        return;
    }

    hold_infinite_clip(image);
    step_collection_scan(image, thread);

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
        Request::GiveSelected => give_selected(image, thread),
        Request::GiveFull => start_collection_scan(image, thread),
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

    #[test]
    fn the_full_loadout_scan_only_uses_known_collections() {
        assert!(!SCAN_ORDER.is_empty());
        assert!(SCAN_ORDER.iter().all(|&i| i < COLLECTIONS.len()));
        assert_eq!(SCAN_ORDER[0], 0);
        assert!(!KNOWN_WEAPONS.is_empty());
    }
}

fn player_guid(image: usize) -> Option<[u64; 2]> {
    let ped = player_ped(image)?;
    guid_of(image, ped)
}

/// Inventory natives get the game's own `PLAYER_PED_ID` reference first.
fn inventory_ped_ref(image: usize) -> Option<[u64; 2]> {
    player_ped_ref(image).or_else(|| player_guid(image))
}

fn give_selected(image: usize, thread: usize) -> String {
    let Some(label) = menu::global().choice("weapons.collection") else {
        return "no loadout selected".to_owned();
    };
    let Some(entry) = COLLECTIONS.iter().find(|c| c.label == label) else {
        return "no loadout selected".to_owned();
    };
    give_collection(image, thread, entry.hash, entry.label)
}

fn give_collection(image: usize, thread: usize, collection: u32, label: &str) -> String {
    if !give_collection_now(image, thread, collection, label) {
        return "no player ped yet".to_owned();
    }
    format!("gave {label} — weapons arrive over a few seconds")
}

/// Sends one collection to the game through the script VM, falling back to a
/// direct handler call when the script wrapper is unavailable. Returns false
/// when there is no ped ref.
fn give_collection_now(image: usize, thread: usize, collection: u32, label: &str) -> bool {
    let Some(guid) = inventory_ped_ref(image) else {
        return false;
    };
    let mut via = "direct";
    match crate::scriptvm::give_weapon_collection(
        image,
        thread,
        guid,
        collection,
        LOADOUT_REASON as u32,
    ) {
        Ok(()) => via = "scriptvm",
        Err(err) => crate::scan::log(&format!(
            "weapons: script wrapper failed for '{label}': {err}; calling the handler directly"
        )),
    }
    if via == "direct" {
        let mut args = [guid[0], guid[1], collection as u64, LOADOUT_REASON];
        invoke_slots(image, GIVE_WEAPON_COLLECTION_RVA, &mut args, 0);
    }
    crate::scan::log(&format!(
        "weapons: collection '{label}' (0x{collection:08X}) on {:016x}:{:016x} via {via}",
        guid[0], guid[1]
    ));
    true
}

/// Counts the shipped-script weapons the player currently carries.
fn carried_weapon_count(image: usize) -> u32 {
    let Some(guid) = inventory_ped_ref(image) else {
        return 0;
    };
    KNOWN_WEAPONS
        .iter()
        .filter(|&&weapon| {
            let mut args = [guid[0], guid[1], weapon as u64, 0, 0];
            (invoke_slots(image, HAS_PED_GOT_WEAPON_RVA, &mut args, 1)[0] & 0xFF) != 0
        })
        .count() as u32
}

/// The default collection is not the full one. The reference trainer proves
/// collections work in game by applying each and counting the weapons that
/// follow, so do the same here and finish on the largest one found.
fn start_collection_scan(image: usize, thread: usize) -> String {
    if inventory_ped_ref(image).is_none() {
        return "no player ped yet".to_owned();
    }
    let first = SCAN_ORDER[0];
    give_collection_now(image, thread, COLLECTIONS[first].hash, COLLECTIONS[first].label);
    if let Ok(mut scan) = SCAN.lock() {
        *scan = Some(CollectionScan {
            next: 1,
            next_at: Instant::now() + SCAN_STEP,
            best: None,
        });
    }
    let msg = format!(
        "trying {} loadouts — first {}, give it a few seconds",
        SCAN_ORDER.len(),
        COLLECTIONS[first].label
    );
    crate::scan::log(&format!("weapons: {msg}"));
    msg
}

fn step_collection_scan(image: usize, thread: usize) {
    let mut scan = match SCAN.lock() {
        Ok(mut slot) => slot.take(),
        Err(_) => None,
    };
    let Some(mut scan) = scan.take() else {
        return;
    };
    if Instant::now() < scan.next_at {
        if let Ok(mut slot) = SCAN.lock() {
            *slot = Some(scan);
        }
        return;
    }

    // The collection applied at the previous step has had time to arrive.
    let prev = SCAN_ORDER[scan.next - 1];
    let count = carried_weapon_count(image);
    if scan.best.map(|(_, best)| count > best).unwrap_or(true) {
        scan.best = Some((prev, count));
    }
    crate::scan::log(&format!(
        "weapons: collection '{}' -> {count} known weapons",
        COLLECTIONS[prev].label
    ));

    if scan.next < SCAN_ORDER.len() {
        let idx = SCAN_ORDER[scan.next];
        let entry = &COLLECTIONS[idx];
        give_collection_now(image, thread, entry.hash, entry.label);
        scan.next += 1;
        scan.next_at = Instant::now() + SCAN_STEP;
        let msg = format!(
            "trying {} ({}/{}) — {count} weapons on the last try",
            entry.label,
            scan.next,
            SCAN_ORDER.len()
        );
        menu::set_readout("weapons.status", msg.clone());
        if let Ok(mut slot) = SCAN.lock() {
            *slot = Some(scan);
        }
        return;
    }

    let (best_idx, best_count) = scan.best.unwrap_or((SCAN_ORDER[0], 0));
    let best = &COLLECTIONS[best_idx];
    give_collection_now(image, thread, best.hash, best.label);
    let msg = if best_count > 0 {
        format!(
            "gave {} — {best_count} known weapons carried (loadout settles now)",
            best.label
        )
    } else {
        format!(
            "no known weapon appeared — engine kept the old loadout (try Give selected)"
        )
    };
    crate::scan::log(&format!("weapons: scan done, best '{}' with {best_count}", best.label));
    menu::set_readout("weapons.status", msg.clone());
    notify(msg);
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
