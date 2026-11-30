//! Unattended walk through the real in-game menu.
//!
//! Enabled with `VICTORY_MENU_DRIVE=<seconds>`. It sends the same keys and
//! clicks the panel takes from a player: F8 opens it, `click` selects and
//! activates entries, Esc goes back. It is not OS input, so it cannot move the
//! real cursor, but every action goes through the menu page, choice and action
//! path rather than calling a feature directly.
//!
//! With `VICTORY_CAPTURE` and `VICTORY_CAPTURE_REQUESTS_ONLY=1` it asks for two
//! PNGs of presented frames: one before the menu is opened (the player as it
//! was) and one after the model-info swap is in place (the player as Lucia).
//! After that it keeps the swapped model on screen for 30 s of live frames,
//! sampling movement and the camera distance.

use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use crate::keys::Key;
use crate::menu::{self, Entry};
use crate::pedpool::{
    entity_model_key_raw, entity_world_pos_raw, guid_of, invoke_slots, notify, player_ped, u64_at,
};
use crate::wardrobe::{swapped_at, swapped_model_info};

const GET_ENTITY_MODEL_RVA: usize = 0x3C0_A460;
const IS_PED_MODEL_RVA: usize = 0x4BD_11A0;
const IS_PED_STILL_RVA: usize = 0x44C_0940;
const TASK_WANDER_RVA: usize = 0x44C_A780;
const GET_CAM_COORD_RVA: usize = 0x3CD_1E40;
const GET_CAM_ROT_RVA: usize = 0x3CD_1FC0;
const SET_ENTITY_COORDS_RVA: usize = 0x3C1_3760;
const GET_ENTITY_ALPHA_RVA: usize = 0x3C0_97E0;
const IS_ENTITY_ON_SCREEN_RVA: usize = 0x3C0_E320;
const IS_ENTITY_VISIBLE_RVA: usize = 0x3C0_E7D0;
const SET_ENTITY_VISIBLE_RVA: usize = 0x3C1_4F80;
const SET_ENTITY_ALPHA_RVA: usize = 0x3C1_2E30;
const IS_PED_IN_ANY_VEHICLE_RVA: usize = 0x4BF_5E90;
const DOES_ENTITY_HAVE_DRAWABLE_RVA: usize = 0x3C0_7570;
const IS_PED_READY_TO_RENDER_RVA: usize = 0x4BD_14F0;
const HAS_MODEL_LOADED_RVA: usize = 0x446_95E0;
const IS_MODEL_VALID_RVA: usize = 0x445_F9B0;
const LUCIA_MODEL_HASH: u32 = 0x3F95_9856;
const LUCIA_MODEL_KEY: u64 = 0x6B13_B6B4_3F95_9856;

/// No capture asked for.
const CAPTURE_NONE: u64 = u64::MAX;
/// A capture asked for, not yet tied to a frame.
const CAPTURE_WANTED: u64 = u64::MAX - 1;
static CAPTURE_AT: AtomicU64 = AtomicU64::new(CAPTURE_NONE);

/// Asks [`crate::selfdrive::capture_requested`] for the next presented frame.
pub fn request_capture() {
    CAPTURE_AT.store(CAPTURE_WANTED, Ordering::Release);
}

/// Whether frame `frame` is the one a [`request_capture`] asked for. Called
/// more than once for a frame: the first call ties the request to it.
pub fn capture_requested(frame: u64) -> bool {
    let at = CAPTURE_AT.load(Ordering::Acquire);
    if at == CAPTURE_WANTED {
        let _ = CAPTURE_AT.compare_exchange(
            CAPTURE_WANTED,
            frame,
            Ordering::AcqRel,
            Ordering::Acquire,
        );
        true
    } else {
        at == frame
    }
}

struct Drive {
    step: u8,
    next: Instant,
    walk: Option<[f32; 3]>,
    swap_applied: Option<Instant>,
}

static DRIVE: Mutex<Option<Drive>> = Mutex::new(None);

fn enabled_after() -> Option<u64> {
    std::env::var("VICTORY_MENU_DRIVE")
        .ok()
        .and_then(|value| value.trim().parse::<u64>().ok())
}

fn submenu_index(name: &str) -> Option<usize> {
    let menu = menu::global();
    menu.pages
        .first()?
        .entries
        .iter()
        .position(|entry| matches!(entry, Entry::Submenu(page) if *page == name))
}

pub fn tick() {
    let Some(secs) = enabled_after() else {
        return;
    };
    let now = Instant::now();
    let mut guard = match DRIVE.lock() {
        Ok(guard) => guard,
        Err(_) => return,
    };
    let drive = guard.get_or_insert_with(|| Drive {
        step: 0,
        next: now + Duration::from_secs(secs),
        walk: None,
        swap_applied: None,
    });
    if now < drive.next {
        return;
    }
    let image = crate::scan::image_base();
    match drive.step {
        0 => {
            teleport_player(image, false);
            drive.step = 1;
            drive.next = now + Duration::from_millis(900);
        }
        1 => {
            request_capture();
            log_step("asked for the baseline frame (menu closed, before any change)");
            drive.step = 2;
            drive.next = now + Duration::from_millis(1500);
        }
        2 => {
            menu::key(Key::F8);
            log_step("opened the menu");
            drive.step = 3;
            drive.next = now + Duration::from_millis(400);
        }
        3 => {
            if let Some(index) = submenu_index("Weather") {
                menu::click(index);
                log_step(&format!("opened Weather (root item {index})"));
                drive.step = 4;
                drive.next = now + Duration::from_millis(350);
            }
        }
        4 => {
            if menu::choice("weather.type") == Some("Thunderstorm") {
                drive.step = 5;
                drive.next = now + Duration::from_millis(150);
            } else if menu::click(1) {
                drive.next = now + Duration::from_millis(150);
            }
        }
        5 => {
            menu::click(2);
            log_step("pressed Weather > Set");
            drive.step = 6;
            drive.next = now + Duration::from_secs(3);
        }
        6 => {
            if menu::choice("weather.time") == Some("15:00") {
                menu::click(7);
                log_step("pressed Weather > Set time (15:00)");
                drive.step = 7;
                drive.next = now + Duration::from_secs(2);
            } else if menu::click(6) {
                drive.next = now + Duration::from_millis(150);
            }
        }
        7 => {
            menu::click(8);
            log_step("pressed Weather > Hold clock");
            drive.step = 8;
            drive.next = now + Duration::from_millis(500);
        }
        8 => {
            menu::key(Key::Esc);
            drive.step = 9;
            drive.next = now + Duration::from_millis(350);
        }
        9 => {
            if let Some(index) = submenu_index("Wardrobe") {
                menu::click(index);
                log_step(&format!("opened Wardrobe (root item {index})"));
                drive.step = 10;
                drive.next = now + Duration::from_millis(350);
            }
        }
        10 => {
            if menu::choice("wardrobe.character") == Some("Lucia") {
                drive.step = 11;
                drive.next = now + Duration::from_millis(150);
            } else if menu::click(11) {
                drive.next = now + Duration::from_millis(150);
            }
        }
        11 => {
            menu::click(12);
            log_step("pressed Wardrobe > model swap (Lucia)");
            drive.step = 12;
            drive.next = now + Duration::from_secs(18);
        }
        12 => {
            menu::key(Key::Esc);
            if let Some(index) = submenu_index("Money") {
                menu::click(index);
                log_step(&format!("opened Money (root item {index})"));
                drive.step = 13;
                drive.next = now + Duration::from_millis(350);
            }
        }
        13 => {
            menu::click(1);
            log_step("pressed Money > add cash");
            drive.step = 14;
            drive.next = now + Duration::from_secs(3);
        }
        14 => {
            menu::click(2);
            log_step("pressed Money > subtract cash");
            drive.step = 15;
            drive.next = now + Duration::from_secs(3);
        }
        15 => {
            menu::key(Key::Esc);
            log_step("closed the menu");
            drive.step = 16;
            drive.next = now + Duration::from_millis(1500);
        }
        16 => {
            if swapped_model_info() == 0 {
                log_step("waiting for the model-info swap before the after frame");
                drive.next = now + Duration::from_secs(2);
            } else {
                teleport_player(image, true);
                teleport_spawned(image);
                drive.step = 17;
                drive.next = now + Duration::from_millis(250);
            }
        }
        17 => {
            request_capture();
            drive.swap_applied = swapped_at();
            log_step("asked for the after frame (menu closed, Lucia centered in front of the camera)");
            drive.step = 18;
            drive.next = now + Duration::from_millis(1500);
        }
        18 => {
            drive.walk = verify(image);
            task_spawned_wander(image);
            if drive.swap_applied.is_none() {
                drive.swap_applied = swapped_at().or(Some(now));
            }
            drive.step = 19;
            drive.next = now + Duration::from_secs(4);
        }
        19 => {
            let applied = drive.swap_applied.get_or_insert(now);
            let age = now.saturating_duration_since(*applied);
            if let Some(before) = drive.walk {
                drive.walk = hold_check(image, before, age);
            }
            if age >= Duration::from_secs(32) {
                log_step(&format!(
                    "held the swapped model for {:.0} s of live frames",
                    age.as_secs_f32()
                ));
                drive.step = 20;
                drive.next = now + Duration::from_secs(2);
            } else {
                drive.next = now + Duration::from_secs(5);
            }
        }
        20 => {
            log_step("done");
            drive.step = 21;
            drive.next = now + Duration::from_secs(3600);
        }
        _ => {}
    }
}

fn log_step(what: &str) {
    crate::scan::log(&format!("selfdrive: {what}"));
}

/// The active camera's position and horizontal forward direction (the game's
/// own convention, as its noclip code uses: rot.x is pitch, rot.z is yaw).
fn camera_basis(image: usize) -> Option<([f32; 3], [f32; 3])> {
    let mut coord_args = [];
    let coord = invoke_slots(image, GET_CAM_COORD_RVA, &mut coord_args, 3);
    let cam = [
        f32::from_bits(coord[0] as u32),
        f32::from_bits((coord[0] >> 32) as u32),
        f32::from_bits(coord[1] as u32),
    ];
    let mut rot_args = [2];
    let rot = invoke_slots(image, GET_CAM_ROT_RVA, &mut rot_args, 3);
    let (pitch, yaw) = (
        f32::from_bits(rot[0] as u32).to_radians(),
        f32::from_bits(rot[1] as u32).to_radians(),
    );
    let mut fwd = [
        -yaw.sin() * pitch.cos(),
        yaw.cos() * pitch.cos(),
        pitch.sin(),
    ];
    let h = (fwd[0] * fwd[0] + fwd[1] * fwd[1]).sqrt();
    if !h.is_finite() || h < 0.01 {
        return None;
    }
    fwd[0] /= h;
    fwd[1] /= h;
    log_step(&format!(
        "camera {:.1},{:.1},{:.1} looking {:.2},{:.2},{:.2}",
        cam[0], cam[1], cam[2], fwd[0], fwd[1], fwd[2]
    ));
    Some((cam, fwd))
}

fn place_entity(image: usize, reference: [u64; 2], x: f32, y: f32, z: f32) {
    let pack = |a: f32, b: f32| u64::from(a.to_bits()) | (u64::from(b.to_bits()) << 32);
    let mut args = [
        reference[0],
        reference[1],
        pack(x, y),
        pack(z, 0.0),
        0,
        0,
        0,
        0,
        u64::from((-1.0f32).to_bits()),
    ];
    invoke_slots(image, SET_ENTITY_COORDS_RVA, &mut args, 0);
}

/// Puts the player in front of the active camera (or to its side for the after
/// frame), using the camera's forward vector rather than the old
/// camera-to-player line.
fn teleport_player(image: usize, side: bool) -> bool {
    let Some(ped) = player_ped(image) else {
        log_step("no player ped to place");
        return false;
    };
    let Some(guid) = guid_of(image, ped) else {
        log_step("no player ped ref to place");
        return false;
    };
    let Some((cam, fwd)) = camera_basis(image) else {
        return false;
    };
    let right = (-fwd[1], fwd[0]);
    let (x, y) = if side {
        (cam[0] + fwd[0] * 2.0 - right.0 * 2.0, cam[1] + fwd[1] * 2.0 - right.1 * 2.0)
    } else {
        (cam[0] + fwd[0] * 2.5, cam[1] + fwd[1] * 2.5)
    };
    let z = cam[2] - 1.2;
    place_entity(image, guid, x, y, z);
    let read = entity_world_pos_raw(image, ped).unwrap_or([x, y, z]);
    log_step(&format!(
        "placed the player {} the camera at {x:.1},{y:.1},{z:.1} (reads {:.1},{:.1},{:.1})",
        if side { "beside" } else { "in front of" },
        read[0], read[1], read[2]
    ));
    true
}

fn draw_state(image: usize, ped: usize, label: &str) -> String {
    let Some(guid) = guid_of(image, ped) else {
        return format!("{label}: no entity ref");
    };
    let mut has_args = [guid[0], guid[1]];
    let has = (invoke_slots(image, DOES_ENTITY_HAVE_DRAWABLE_RVA, &mut has_args, 1)[0] & 0xFF) != 0;
    let mut ready_args = [guid[0], guid[1]];
    let ready = (invoke_slots(image, IS_PED_READY_TO_RENDER_RVA, &mut ready_args, 1)[0] & 0xFF) != 0;
    let mut loaded_args = [u64::from(LUCIA_MODEL_HASH)];
    let loaded = (invoke_slots(image, HAS_MODEL_LOADED_RVA, &mut loaded_args, 1)[0] & 0xFF) != 0;
    let mut valid_args = [u64::from(LUCIA_MODEL_HASH)];
    let valid = (invoke_slots(image, IS_MODEL_VALID_RVA, &mut valid_args, 1)[0] & 0xFF) != 0;
    let handler = u64_at(ped.wrapping_add(0x28)).unwrap_or(0);
    let drawable = if handler > 0x1_0000 {
        u64_at((handler as usize).wrapping_add(8)).unwrap_or(0)
    } else {
        0
    };
    format!(
        "{label} ped {ped:X} handler {handler:X} drawable {drawable:X} has-drawable {has} ready {ready} model-loaded {loaded} model-valid {valid}"
    )
}

fn verify(image: usize) -> Option<[f32; 3]> {
    let Some(ped) = player_ped(image) else {
        log_step("verify has no player ped");
        return None;
    };
    let Some(guid) = guid_of(image, ped) else {
        log_step("verify has no player ped ref");
        return None;
    };
    let mut model_args = [guid[0], guid[1]];
    let model = invoke_slots(image, GET_ENTITY_MODEL_RVA, &mut model_args, 1)[0] as u32;
    let mut is_args = [guid[0], guid[1], u64::from(LUCIA_MODEL_HASH)];
    let is_lucia = (invoke_slots(image, IS_PED_MODEL_RVA, &mut is_args, 1)[0] & 0xFF) != 0;
    let mut key_args = [guid[0], guid[1], LUCIA_MODEL_KEY];
    let is_lucia_key = (invoke_slots(image, IS_PED_MODEL_RVA, &mut key_args, 1)[0] & 0xFF) != 0;
    let key = entity_model_key_raw(ped);
    let info = u64_at(ped.wrapping_add(0x20)).unwrap_or(0);
    let target_info = swapped_model_info();
    let info_index = u64_at((info as usize).wrapping_add(0x58))
        .map(|word| (word >> 32) as u32 & 0x3F_FFFF)
        .unwrap_or(0);
    let target_index = u64_at(target_info.wrapping_add(0x58))
        .map(|word| (word >> 32) as u32 & 0x3F_FFFF)
        .unwrap_or(0);
    let mut still_args = [guid[0], guid[1]];
    let still = (invoke_slots(image, IS_PED_STILL_RVA, &mut still_args, 1)[0] & 0xFF) != 0;
    let before = entity_world_pos_raw(image, ped);
    crate::scan::log(&format!(
        "selfdrive: verify player {ped:X} ref {guid:016X?} entity-model 0x{model:08X} is-Lucia-hash {is_lucia} is-Lucia-key {is_lucia_key} key {key:X?} model-info {info:X} index {info_index} (swapped target {target_info:X} index {target_index}, equal {}) still {still} pos {before:X?}",
        info == target_info as u64
    ));
    log_step(&draw_state(image, ped, "player at verify"));
    if let Some(source_ref) = crate::scriptvm::last_ped_spawn() {
        let source = crate::wardrobe::resolve_ref(image, source_ref);
        if source != 0 {
            log_step(&draw_state(image, source, "source at verify"));
        }
    }
    let mut task = [guid[0], guid[1], 0u64, 0];
    invoke_slots(image, TASK_WANDER_RVA, &mut task, 0);
    log_step("tasked the player to wander for the movement check");
    before
}

/// Places the spawned Lucia ped centered on the camera's forward ray, so the
/// after picture can show the model the spawn actually renders. The player is
/// moved to the side first, so it does not cover her.
fn teleport_spawned(image: usize) {
    let Some(target) = crate::scriptvm::last_ped_spawn() else {
        log_step("after: no spawned ped to place");
        return;
    };
    let Some((cam, fwd)) = camera_basis(image) else {
        return;
    };
    // The road is above the camera's ray at 3 m; use the player's actual feet
    // height, or the ped ends up under the pavement and is not drawn.
    let ground = player_ped(image)
        .and_then(|player| entity_world_pos_raw(image, player))
        .map_or(cam[2] - 0.1, |pos| pos[2]);
    // Off the car and out in the open lot: 3.5 m along the view, 4 m to the
    // side of it, where the parked vehicle cannot hide her.
    let right = (-fwd[1], fwd[0]);
    let (x, y, z) = (
        cam[0] + fwd[0] * 3.5 + right.0 * 4.0,
        cam[1] + fwd[1] * 3.5 + right.1 * 4.0,
        ground,
    );
    place_entity(image, target, x, y, z);
    let mut model_args = [target[0], target[1]];
    let model = invoke_slots(image, GET_ENTITY_MODEL_RVA, &mut model_args, 1)[0] as u32;
    let mut key_args = [target[0], target[1], LUCIA_MODEL_KEY];
    let is_lucia = (invoke_slots(image, IS_PED_MODEL_RVA, &mut key_args, 1)[0] & 0xFF) != 0;
    let ptr = crate::wardrobe::resolve_ref(image, target);
    let at = if ptr != 0 {
        entity_world_pos_raw(image, ptr)
            .map(|p| format!("{:.1},{:.1},{:.1}", p[0], p[1], p[2]))
            .unwrap_or_else(|| "unreadable".into())
    } else {
        "unresolved".into()
    };
    let mut visible_args = [target[0], target[1]];
    let visible = (invoke_slots(image, IS_ENTITY_VISIBLE_RVA, &mut visible_args, 1)[0] & 0xFF) != 0;
    let mut screen_args = [target[0], target[1]];
    let on_screen =
        (invoke_slots(image, IS_ENTITY_ON_SCREEN_RVA, &mut screen_args, 1)[0] & 0xFF) != 0;
    let mut alpha_args = [target[0], target[1]];
    let alpha = invoke_slots(image, GET_ENTITY_ALPHA_RVA, &mut alpha_args, 1)[0] & 0xFF;
    let mut veh_args = [target[0], target[1], 0, 0, 0];
    let in_vehicle =
        (invoke_slots(image, IS_PED_IN_ANY_VEHICLE_RVA, &mut veh_args, 1)[0] & 0xFF) != 0;
    log_step(&format!(
        "after: spawned ped {target:016X?} ptr {ptr:X} at {at}, visible {visible}, alpha {alpha}, on-screen {on_screen}, in-vehicle {in_vehicle}; entity-model 0x{model:08X}, is-Lucia-key {is_lucia}"
    ));
    if !visible {
        let mut args = [target[0], target[1], 1];
        invoke_slots(image, SET_ENTITY_VISIBLE_RVA, &mut args, 0);
        log_step("spawned ped was invisible: made visible");
    }
    if alpha < 255 {
        let mut args = [target[0], target[1], u64::from(255u32), 1];
        invoke_slots(image, SET_ENTITY_ALPHA_RVA, &mut args, 0);
        log_step(&format!("spawned ped alpha {alpha}: set to 255"));
    }
}

fn task_spawned_wander(image: usize) {
    let Some(target) = crate::scriptvm::last_ped_spawn() else {
        return;
    };
    let mut task = [target[0], target[1], 0u64, 0];
    invoke_slots(image, TASK_WANDER_RVA, &mut task, 0);
    log_step("tasked the spawned Lucia ped to wander");
}

fn hold_check(image: usize, before: [f32; 3], age: Duration) -> Option<[f32; 3]> {
    let Some(ped) = player_ped(image) else {
        return None;
    };
    let Some(guid) = guid_of(image, ped) else {
        return None;
    };
    let after = entity_world_pos_raw(image, ped).unwrap_or(before);
    let delta = ((after[0] - before[0]).powi(2)
        + (after[1] - before[1]).powi(2)
        + (after[2] - before[2]).powi(2))
    .sqrt();
    let mut still_args = [guid[0], guid[1]];
    let still = (invoke_slots(image, IS_PED_STILL_RVA, &mut still_args, 1)[0] & 0xFF) != 0;
    let mut cam_args = [];
    let cam = invoke_slots(image, GET_CAM_COORD_RVA, &mut cam_args, 3);
    let cam_xy = (
        f32::from_bits(cam[0] as u32),
        f32::from_bits((cam[0] >> 32) as u32),
    );
    let cam_z = f32::from_bits(cam[1] as u32);
    let d = ((cam_xy.0 - after[0]).powi(2)
        + (cam_xy.1 - after[1]).powi(2)
        + (cam_z - after[2]).powi(2))
    .sqrt();
    let msg = format!(
        "hold +{:.0} s after the model swap: moved {delta:.2} m (still {still}), camera {:.1},{:.1},{:.1} is {d:.1} m from the ped",
        age.as_secs_f32(),
        cam_xy.0,
        cam_xy.1,
        cam_z
    );
    crate::scan::log(&format!("selfdrive: {msg}"));
    menu::set_readout("wardrobe.status", msg.clone());
    notify(msg);
    let mut task = [guid[0], guid[1], 0u64, 0];
    invoke_slots(image, TASK_WANDER_RVA, &mut task, 0);
    Some(after)
}
