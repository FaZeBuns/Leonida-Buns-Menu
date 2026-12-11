//! Tools the first feature pass did not have, matching FurrVI's Player,
//! Vehicle, World and Chaos pages.
//!
//! Everything here follows the same rule as the other pages: the panel only
//! queues work, and the genuine game script thread (see [`crate::scriptvm`])
//! performs the native calls with valid TLS and heap state. The RVAs are the
//! ones this project already resolved for build `1794606036`; no FurrVI code
//! or binary is involved.
//!
//! * **Player** gains heal, auto-heal, clear/never wanted, invisible and fast
//!   run.
//! * **Vehicles** gains boost, flip upright, invincible, burst-proof tyres,
//!   shut doors and knocked-out windows.
//! * **World** is new: slow motion, clear area and an explosion ahead.
//! * **Chaos** is new: FurrVI's one-shot effects, including the timed ones.

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::menu::{self, Entry, Page};
use crate::pedpool::{
    entity_coords_native, invoke_slots, notify, player_ref, player_vehicle_guid,
    warp_entity_ref_no_offset, waypoint_coords,
};

const SET_ENTITY_HEALTH_RVA: usize = 0x3C1_3BE0;
const GET_ENTITY_MAX_HEALTH_RVA: usize = 0x3C0_A3E0;
const GET_ENTITY_HEALTH_RVA: usize = 0x3C0_9F50;
const SET_ENTITY_VISIBLE_RVA: usize = 0x3C1_4F80;
const SET_ENTITY_INVINCIBLE_RVA: usize = 0x3C1_4370;
const GET_ENTITY_FORWARD_RVA: usize = 0x3C0_9E60;

const CLEAR_PLAYER_WANTED_LEVEL_RVA: usize = 0x3E8_3400;
const SET_MAX_WANTED_LEVEL_RVA: usize = 0x3E9_0B70;
const GET_PLAYER_WANTED_LEVEL_RVA: usize = 0x3E8_85A0;

const SET_TIME_SCALE_RVA: usize = 0x3E9_1720;
const SET_PED_MOVE_RATE_RVA: usize = 0x4BD_6370;

const SET_VEHICLE_FORWARD_SPEED_RVA: usize = 0x4A9_33C0;
const SET_VEHICLE_ON_GROUND_RVA: usize = 0x4A9_4020;
const SET_VEHICLE_TYRES_CAN_BURST_RVA: usize = 0x4A9_4D40;
const SET_VEHICLE_DOORS_SHUT_RVA: usize = 0x4A9_3040;
const REMOVE_VEHICLE_WINDOW_RVA: usize = 0x4A8_D2D0;

const ADD_EXPLOSION_RVA: usize = 0x3C0_4930;
const CLEAR_AREA_RVA: usize = 0x3E8_2F40;
const SET_RANDOM_WEATHER_RVA: usize = 0x3E9_1440;

/// The mask shipped scripts pass to `CLEAR_AREA`; 0 clears nothing.
const CLEAR_AREA_MASK: u64 = 0x0B5C_0583;

const MOVE_RATES: &[&str] = &["1.2x", "1.5x", "2x", "3x"];
const TIME_SCALES: &[&str] = &["1x", "0.75x", "0.5x", "0.25x", "0.1x"];
const RADII: &[&str] = &["20 m", "40 m", "80 m", "150 m"];

/// How often the held switches are re-asserted on the script thread. The game
/// can clear invincibility or visibility on respawn or on a cutscene.
const HOLD_EVERY: Duration = Duration::from_millis(400);

/// Steps in one full hue circle. The hold tick is 400 ms, so a full rainbow
/// takes about 14 seconds.
const RAINBOW_STEPS: usize = 36;

/// The material part id GTA VI stores the primary paint colour in.
const PAINT_PART: u32 = 21;

/// The hue zones, for the status line.
const RAINBOW_NAMES: &[&str] = &[
    "red", "orange", "yellow", "lime", "green", "spring", "cyan", "azure", "blue",
    "violet", "magenta", "rose",
];

#[derive(Debug, Clone, Copy)]
enum Request {
    Heal,
    ClearWanted,
    Boost,
    Flip,
    ShutDoors,
    KnockWindows,
    VehicleInvincible,
    TimeScale(f32),
    ClearArea(f32),
    ExplodeAhead,
    Timed(Timed),
    RandomWeather,
    TeleportWaypoint,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Timed {
    God,
    Invisible,
    Sprint,
}

static PENDING_FLAG: AtomicBool = AtomicBool::new(false);
static PENDING: Mutex<Option<Request>> = Mutex::new(None);

/// Timed chaos effects that are still running.
static TIMERS: Mutex<Vec<(Timed, Instant)>> = Mutex::new(Vec::new());

/// Last value pushed to each held native, so a tick that changes nothing does
/// no native calls.
static APPLIED_VISIBLE: AtomicU32 = AtomicU32::new(u32::MAX);
static APPLIED_GOD: AtomicBool = AtomicBool::new(false);
static APPLIED_RATE: AtomicU32 = AtomicU32::new(0);
static APPLIED_SCALE: AtomicU32 = AtomicU32::new(0);
static NEVER_WANTED: AtomicBool = AtomicBool::new(false);

static LAST_HOLD: Mutex<Option<Instant>> = Mutex::new(None);

/// The last vehicle the two held switches were applied to, and the values they
/// were applied with, so turning a switch off (or changing cars) really clears
/// it instead of leaving that car invincible forever.
static VEHICLE_APPLIED: Mutex<Option<([u64; 2], bool, bool)>> = Mutex::new(None);
/// The car TEST ALL's one-shot invincibility touched, so the run can give it
/// back instead of leaving an NPC or player car permanently protected.
static TEST_VEHICLE: Mutex<Option<[u64; 2]>> = Mutex::new(None);
static REPORTED_VEHICLE_INVINCIBLE: AtomicBool = AtomicBool::new(false);
static REPORTED_VEHICLE_TYRES: AtomicBool = AtomicBool::new(false);
static REPORTED_RAINBOW: AtomicBool = AtomicBool::new(false);

struct RainbowState {
    vehicle: [u64; 2],
    entity: usize,
    step: usize,
}

/// Which car the rainbow loop is painting and how far around the hue circle
/// it has got.
static RAINBOW: Mutex<Option<RainbowState>> = Mutex::new(None);

/// `VICTORY_EXTRAS_TEST=<seconds>`: runs heal, clear wanted, clear area and an
/// air strike unattended, a few seconds apart, and logs each readback.
static TEST_STEP: AtomicUsize = AtomicUsize::new(0);
static TEST_START: Mutex<Option<Instant>> = Mutex::new(None);

/// Adds the pages and the extra Player/Vehicles items.
pub fn install(menu: &mut menu::Menu) {
    let player = [
        Entry::Readout("extras.status"),
        Entry::Action("self.first_person"),
        Entry::Action("extras.heal"),
        Entry::Toggle("extras.autoheal"),
        Entry::Action("extras.wanted.clear"),
        Entry::Toggle("extras.wanted.never"),
        Entry::Toggle("extras.invisible"),
        Entry::Choice("extras.moverate"),
        Entry::Toggle("extras.fastrun"),
    ];
    if let Some(page) = menu.pages.iter_mut().find(|page| page.name == "Self") {
        page.entries.splice(0..0, player);
    }
    let vehicles = [
        Entry::Readout("extras.vehicle.status"),
        Entry::Action("extras.vehicle.boost"),
        Entry::Action("extras.vehicle.flip"),
        Entry::Toggle("extras.vehicle.invincible"),
        Entry::Toggle("extras.vehicle.tyres"),
        Entry::Toggle("extras.vehicle.rainbow"),
        Entry::Action("extras.vehicle.doors"),
        Entry::Action("extras.vehicle.windows"),
    ];
    if let Some(page) = menu.pages.iter_mut().find(|page| page.name == "Vehicles") {
        page.entries.splice(0..0, vehicles);
    }
    menu.add_page(
        Page::new("World")
            .with(Entry::Readout("extras.world.status"))
            .with(Entry::Choice("extras.timescale"))
            .with(Entry::Action("extras.timescale.apply"))
            .with(Entry::Toggle("extras.timescale.hold"))
            .with(Entry::Choice("extras.radius"))
            .with(Entry::Action("extras.area.clear"))
            .with(Entry::Action("extras.explode.ahead"))
            .with(Entry::Submenu("Weather"))
            .with(Entry::Note("slow motion re-applies the chosen speed while switched on")),
    );
    menu.add_page(
        Page::new("Chaos")
            .with(Entry::Readout("extras.chaos.status"))
            .with(Entry::Action("extras.chaos.heal"))
            .with(Entry::Action("extras.chaos.god"))
            .with(Entry::Action("extras.chaos.invisible"))
            .with(Entry::Action("extras.chaos.sprint"))
            .with(Entry::Action("extras.chaos.strike"))
            .with(Entry::Action("extras.chaos.sweep"))
            .with(Entry::Action("extras.chaos.wanted"))
            .with(Entry::Action("extras.chaos.weather"))
            .with(Entry::Action("extras.chaos.teleport"))
            .with(Entry::Note("timed effects run for 20-30 s and then switch off")),
    );
    menu.set_options("extras.moverate", MOVE_RATES);
    menu.set_options("extras.timescale", TIME_SCALES);
    menu.set_options("extras.radius", RADII);
    menu.set_choice("extras.moverate", "1.5x");
    menu.set_choice("extras.radius", "80 m");
    menu.set_readout("extras.status", "heal and wanted tools are ready".to_owned());
    menu.set_readout(
        "extras.vehicle.status",
        "vehicle tools: get in a vehicle".to_owned(),
    );
    menu.set_readout("extras.world.status", "world tools ready".to_owned());
    menu.set_readout("extras.chaos.status", "pick an effect".to_owned());
}

/// Present thread: turns the panel's actions into one queued request.
/// `VICTORY_SHVI_CMD="player.bringsecond"` sends one command 20 s after the
/// first tick, so the channel can be checked without opening the menu.
fn shvi_selftest() {
    use std::sync::OnceLock;
    static DONE: OnceLock<bool> = OnceLock::new();
    static START: std::sync::Mutex<Option<std::time::Instant>> = std::sync::Mutex::new(None);
    if DONE.get().is_some() {
        return;
    }
    let Ok(cmd) = std::env::var("VICTORY_SHVI_CMD") else {
        let _ = DONE.set(true);
        return;
    };
    if cmd.trim().is_empty() {
        let _ = DONE.set(true);
        return;
    }
    let mut start = match START.lock() {
        Ok(s) => s,
        Err(_) => return,
    };
    let at = *start.get_or_insert_with(std::time::Instant::now);
    if at.elapsed() >= std::time::Duration::from_secs(20) {
        drop(start);
        crate::shvi_cmd::send(&cmd);
        crate::scan::log(&format!("shvi: self-test queued {cmd}"));
        let _ = DONE.set(true);
    }
}

/// F2 TEST ALL: heal through the normal queue, so the script thread reports
/// it to `extras.status`.
pub(crate) fn queue_test_heal() {
    queue(Request::Heal);
}

/// F2 TEST ALL: apply vehicle invincibility once and report it on the
/// Vehicles page, without relying on the player already sitting in a car.
pub(crate) fn queue_test_vehicle_invincible() {
    queue(Request::VehicleInvincible);
}

/// A launcher feature hotkey: the same action the panel queues, so the
/// script thread performs it and reports the result.
pub(crate) fn queue_boost() {
    queue(Request::Boost);
}

pub(crate) fn queue_flip() {
    queue(Request::Flip);
}

pub(crate) fn queue_heal() {
    queue(Request::Heal);
}

pub(crate) fn queue_wanted() {
    queue(Request::ClearWanted);
}

impl Request {
    /// The readout that owns this action: the vehicle tools report on the
    /// Vehicles page, everything else on Self.
    fn readout(&self) -> &'static str {
        match self {
            Request::Boost
            | Request::Flip
            | Request::ShutDoors
            | Request::KnockWindows
            | Request::VehicleInvincible => "extras.vehicle.status",
            _ => "extras.status",
        }
    }
}

pub fn tick() {
    crate::firstperson::tick();
    crate::shvi_cmd::tick();
    crate::emotes::tick();
    shvi_selftest();
    if let Some(request) = autotest() {
        queue(request);
        return;
    }
    if !menu::visible() {
        return;
    }
    // Say what the two held vehicle switches will do, and when they change.
    {
        let mut menu = menu::global();
        let invincible = menu.toggle("extras.vehicle.invincible");
        if invincible != REPORTED_VEHICLE_INVINCIBLE.swap(invincible, Ordering::AcqRel) {
            menu.set_readout(
                "extras.vehicle.status",
                if invincible {
                    "vehicle invincibility on — held for the car you drive"
                } else {
                    "vehicle invincibility off"
                },
            );
        }
        let tyres = menu.toggle("extras.vehicle.tyres");
        if tyres != REPORTED_VEHICLE_TYRES.swap(tyres, Ordering::AcqRel) {
            menu.set_readout(
                "extras.vehicle.status",
                if tyres {
                    "bulletproof tyres on — held for the car you drive"
                } else {
                    "bulletproof tyres off"
                },
            );
        }
        let rainbow = menu.toggle("extras.vehicle.rainbow");
        if rainbow != REPORTED_RAINBOW.swap(rainbow, Ordering::AcqRel) {
            menu.set_readout(
                "extras.vehicle.status",
                if rainbow {
                    "rainbow paint on — the car changes colour every 2.6 s"
                } else {
                    "rainbow paint off — colour stays where it is"
                },
            );
        }
    }
    let mut request: Option<Request> = None;
    let first_person = {
        let mut menu = menu::global();
        let first_person = menu.take_action("self.first_person");
        if first_person {
            // `firstperson::start` closes the panel and queues its own work.
        } else if menu.take_action("extras.heal") || menu.take_action("extras.chaos.heal") {
            request = Some(Request::Heal);
        } else if menu.take_action("extras.wanted.clear") || menu.take_action("extras.chaos.wanted")
        {
            request = Some(Request::ClearWanted);
        } else if menu.take_action("extras.vehicle.boost") {
            request = Some(Request::Boost);
        } else if menu.take_action("extras.vehicle.flip") {
            request = Some(Request::Flip);
        } else if menu.take_action("extras.vehicle.doors") {
            request = Some(Request::ShutDoors);
        } else if menu.take_action("extras.vehicle.windows") {
            request = Some(Request::KnockWindows);
        } else if menu.take_action("extras.timescale.apply") {
            request = Some(Request::TimeScale(time_scale(&menu)));
        } else if menu.take_action("extras.area.clear") || menu.take_action("extras.chaos.sweep") {
            request = Some(Request::ClearArea(radius_choice(&menu)));
        } else if menu.take_action("extras.explode.ahead") || menu.take_action("extras.chaos.strike")
        {
            request = Some(Request::ExplodeAhead);
        } else if menu.take_action("extras.chaos.god") {
            request = Some(Request::Timed(Timed::God));
        } else if menu.take_action("extras.chaos.invisible") {
            request = Some(Request::Timed(Timed::Invisible));
        } else if menu.take_action("extras.chaos.sprint") {
            request = Some(Request::Timed(Timed::Sprint));
        } else if menu.take_action("extras.chaos.weather") {
            request = Some(Request::RandomWeather);
        } else if menu.take_action("extras.chaos.teleport") {
            request = Some(Request::TeleportWaypoint);
        }
        first_person
    };
    if first_person {
        crate::firstperson::start();
    } else if let Some(request) = request {
        queue(request);
    }
}

/// `VICTORY_EXTRAS_TEST`: one action every three seconds, starting at the
/// given second of the run, so a smoke test can prove the natives execute.
fn autotest() -> Option<Request> {
    let seconds = std::env::var("VICTORY_EXTRAS_TEST")
        .ok()?
        .trim()
        .parse::<u64>()
        .ok()?;
    let start = {
        let mut slot = TEST_START.lock().ok()?;
        *slot.get_or_insert_with(Instant::now)
    };
    let step = TEST_STEP.load(Ordering::Relaxed);
    if step >= 4 {
        return None;
    }
    if start.elapsed() < Duration::from_secs(seconds + step as u64 * 3) {
        return None;
    }
    TEST_STEP.store(step + 1, Ordering::Relaxed);
    Some(match step {
        0 => Request::Heal,
        1 => Request::ClearWanted,
        2 => Request::ClearArea(40.0),
        _ => Request::ExplodeAhead,
    })
}

fn radius_choice(menu: &menu::Menu) -> f32 {
    match menu.choice("extras.radius") {
        Some("20 m") => 20.0,
        Some("150 m") => 150.0,
        Some("40 m") => 40.0,
        _ => 80.0,
    }
}

fn move_rate(menu: &menu::Menu) -> f32 {
    match menu.choice("extras.moverate") {
        Some("1.2x") => 1.2,
        Some("2x") => 2.0,
        Some("3x") => 3.0,
        _ => 1.5,
    }
}

fn time_scale(menu: &menu::Menu) -> f32 {
    match menu.choice("extras.timescale") {
        Some("0.1x") => 0.1,
        Some("0.25x") => 0.25,
        Some("0.5x") => 0.5,
        Some("0.75x") => 0.75,
        _ => 1.0,
    }
}

fn queue(request: Request) {
    // Report before publishing the request: the script thread can finish the
    // action and write its real result on the very next tick, and a "queued"
    // line posted after that would overwrite it.
    menu::set_readout(request.readout(), crate::scriptvm::status_short().to_owned());
    if let Ok(mut slot) = PENDING.lock() {
        *slot = Some(request);
        PENDING_FLAG.store(true, Ordering::Release);
    }
}

/// Script thread: performs the queued action, then re-asserts held switches.
pub fn script_thread_tick(image: usize) {
    if image == 0 {
        return;
    }
    crate::firstperson::script_thread_tick(image);
    if PENDING_FLAG.swap(false, Ordering::AcqRel) {
        let request = match PENDING.lock() {
            Ok(mut slot) => slot.take(),
            Err(_) => None,
        };
        if let Some(request) = request {
            let readout = request.readout();
            let line = run(image, request);
            crate::scan::log(&format!("extras: {line}"));
            menu::set_readout(readout, line.clone());
            notify(line);
        }
    }
    expire_timers();
    hold_switches(image);
}

fn run(image: usize, request: Request) -> String {
    match request {
        Request::Heal => heal(image),
        Request::ClearWanted => clear_wanted(image),
        Request::Boost => boost(image),
        Request::Flip => flip(image),
        Request::ShutDoors => shut_doors(image),
        Request::KnockWindows => knock_windows(image),
        Request::VehicleInvincible => vehicle_invincible(image),
        Request::TimeScale(scale) => {
            set_time_scale(image, scale);
            format!("time scale: {scale:.2}x")
        }
        Request::ClearArea(radius) => clear_area(image, radius),
        Request::ExplodeAhead => explode_ahead(image),
        Request::Timed(kind) => start_timed(kind),
        Request::RandomWeather => {
            invoke_slots(image, SET_RANDOM_WEATHER_RVA, &mut [], 0);
            "chaos: random weather".to_owned()
        }
        Request::TeleportWaypoint => teleport_waypoint(image),
    }
}

fn heal(image: usize) -> String {
    let Some(ped) = player_ref(image) else {
        return "heal: no player ped yet".to_owned();
    };
    let mut args = [ped[0], ped[1], 1];
    let max = invoke_slots(image, GET_ENTITY_MAX_HEALTH_RVA, &mut args, 1)[0] as i32;
    let health = if max > 0 { max } else { 200 };
    let mut args = [ped[0], ped[1], health as u64, 0, 0, 0, 0];
    invoke_slots(image, SET_ENTITY_HEALTH_RVA, &mut args, 0);
    let mut args = [ped[0], ped[1]];
    let after = invoke_slots(image, GET_ENTITY_HEALTH_RVA, &mut args, 1)[0];
    format!("healed to {health} (reads {after})")
}

fn clear_wanted(image: usize) -> String {
    let Some(ped) = player_ref(image) else {
        return "wanted: no player ped yet".to_owned();
    };
    let mut args = [ped[0], ped[1]];
    let before = invoke_slots(image, GET_PLAYER_WANTED_LEVEL_RVA, &mut args, 1)[0];
    let mut args = [ped[0], ped[1]];
    invoke_slots(image, CLEAR_PLAYER_WANTED_LEVEL_RVA, &mut args, 0);
    let mut args = [ped[0], ped[1]];
    let after = invoke_slots(image, GET_PLAYER_WANTED_LEVEL_RVA, &mut args, 1)[0];
    format!("wanted {before} -> {after}")
}

fn boost(image: usize) -> String {
    let Some(vehicle) = player_vehicle_guid(image) else {
        return "boost: get in a vehicle first".to_owned();
    };
    let mut args = [vehicle[0], vehicle[1], 40.0f32.to_bits() as u64, 0];
    invoke_slots(image, SET_VEHICLE_FORWARD_SPEED_RVA, &mut args, 0);
    "boost: 40 m/s".to_owned()
}

fn flip(image: usize) -> String {
    let Some(vehicle) = player_vehicle_guid(image) else {
        return "flip: get in a vehicle first".to_owned();
    };
    let mut args = [vehicle[0], vehicle[1], 1, 0, 0];
    let ok = invoke_slots(image, SET_VEHICLE_ON_GROUND_RVA, &mut args, 1)[0] & 0xFF;
    if ok != 0 {
        "flip: back on its wheels".to_owned()
    } else {
        "flip: the game refused".to_owned()
    }
}

fn shut_doors(image: usize) -> String {
    let Some(vehicle) = player_vehicle_guid(image) else {
        return "doors: get in a vehicle first".to_owned();
    };
    let mut args = [vehicle[0], vehicle[1], 1];
    invoke_slots(image, SET_VEHICLE_DOORS_SHUT_RVA, &mut args, 0);
    "doors: shut".to_owned()
}

fn knock_windows(image: usize) -> String {
    let Some(vehicle) = player_vehicle_guid(image) else {
        return "windows: get in a vehicle first".to_owned();
    };
    for window in 0..6u64 {
        let mut args = [vehicle[0], vehicle[1], window];
        invoke_slots(image, REMOVE_VEHICLE_WINDOW_RVA, &mut args, 0);
    }
    "windows: knocked out".to_owned()
}

fn clear_area(image: usize, radius: f32) -> String {
    let Some(ped) = player_ref(image) else {
        return "clear area: no player ped yet".to_owned();
    };
    let Some(pos) = entity_coords_native(image, ped) else {
        return "clear area: no position".to_owned();
    };
    let mut args = [
        crate::scriptvm::pack_xy(pos[0], pos[1]),
        pos[2].to_bits() as u64,
        radius.to_bits() as u64,
        CLEAR_AREA_MASK,
    ];
    invoke_slots(image, CLEAR_AREA_RVA, &mut args, 0);
    format!("cleared {radius:.0} m around you")
}

fn explode_ahead(image: usize) -> String {
    let Some(ped) = player_ref(image) else {
        return "strike: no player ped yet".to_owned();
    };
    let Some(pos) = entity_coords_native(image, ped) else {
        return "strike: no position".to_owned();
    };
    let mut args = [ped[0], ped[1]];
    let forward = invoke_slots(image, GET_ENTITY_FORWARD_RVA, &mut args, 2);
    let fx = f32::from_bits(forward[0] as u32);
    let fy = f32::from_bits((forward[0] >> 32) as u32);
    let len = (fx * fx + fy * fy).sqrt();
    let (dx, dy) = if len > 0.01 {
        (fx / len * 12.0, fy / len * 12.0)
    } else {
        (12.0, 0.0)
    };
    let at = [pos[0] + dx, pos[1] + dy, pos[2]];
    let mut args = [
        crate::scriptvm::pack_xy(at[0], at[1]),
        at[2].to_bits() as u64,
        0,
        1.0f32.to_bits() as u64,
        1,
        0,
        1.0f32.to_bits() as u64,
    ];
    invoke_slots(image, ADD_EXPLOSION_RVA, &mut args, 0);
    "air strike: 12 m ahead".to_owned()
}

fn teleport_waypoint(image: usize) -> String {
    let Some(marker) = waypoint_coords(image) else {
        return "teleport: no map waypoint set".to_owned();
    };
    let Some(ped) = player_ref(image) else {
        return "teleport: no player ped yet".to_owned();
    };
    let target = [marker[0], marker[1], marker[2].max(30.0)];
    warp_entity_ref_no_offset(image, ped, target);
    format!("teleported to {:.0}, {:.0}", target[0], target[1])
}

fn set_time_scale(image: usize, scale: f32) {
    APPLIED_SCALE.store(scale.to_bits(), Ordering::Release);
    let mut args = [scale.to_bits() as u64];
    invoke_slots(image, SET_TIME_SCALE_RVA, &mut args, 0);
}

fn start_timed(kind: Timed) -> String {
    let seconds = match kind {
        Timed::God => 30,
        Timed::Invisible => 20,
        Timed::Sprint => 30,
    };
    let until = Instant::now() + Duration::from_secs(seconds);
    if let Ok(mut timers) = TIMERS.lock() {
        timers.retain(|(running, _)| *running != kind);
        timers.push((kind, until));
    }
    let name = match kind {
        Timed::God => "god mode",
        Timed::Invisible => "invisible",
        Timed::Sprint => "super sprint",
    };
    format!("chaos: {name} for {seconds} s")
}

fn expire_timers() {
    let Ok(mut timers) = TIMERS.lock() else {
        return;
    };
    let now = Instant::now();
    timers.retain(|(_, until)| *until > now);
}

fn timed_active(kind: Timed) -> bool {
    let Ok(timers) = TIMERS.lock() else {
        return false;
    };
    timers.iter().any(|(running, _)| *running == kind)
}

/// Re-asserts every switch that is on. Skipped unless [`HOLD_EVERY`] passed, so
/// a quiet frame costs one lock and no native calls.
fn hold_switches(image: usize) {
    {
        let Ok(mut last) = LAST_HOLD.lock() else {
            return;
        };
        let now = Instant::now();
        if let Some(at) = *last
            && now.duration_since(at) < HOLD_EVERY
        {
            return;
        }
        *last = Some(now);
    }
    let Some(ped) = player_ref(image) else {
        return;
    };
    let (autoheal, never, hidden, fast, rate) = {
        let menu = menu::global();
        (
            menu.toggle("extras.autoheal"),
            menu.toggle("extras.wanted.never"),
            menu.toggle("extras.invisible"),
            menu.toggle("extras.fastrun"),
            move_rate(&menu),
        )
    };

    if autoheal {
        let mut args = [ped[0], ped[1], 1];
        let max = invoke_slots(image, GET_ENTITY_MAX_HEALTH_RVA, &mut args, 1)[0] as i32;
        let mut args = [ped[0], ped[1]];
        let health = invoke_slots(image, GET_ENTITY_HEALTH_RVA, &mut args, 1)[0] as i32;
        if max > 0 && health < max {
            let mut args = [ped[0], ped[1], max as u64, 0, 0, 0, 0];
            invoke_slots(image, SET_ENTITY_HEALTH_RVA, &mut args, 0);
        }
    }

    if never {
        if !NEVER_WANTED.swap(true, Ordering::AcqRel) {
            let mut args = [0];
            invoke_slots(image, SET_MAX_WANTED_LEVEL_RVA, &mut args, 0);
        }
        let mut args = [ped[0], ped[1]];
        let wanted = invoke_slots(image, GET_PLAYER_WANTED_LEVEL_RVA, &mut args, 1)[0];
        if wanted > 0 {
            let mut args = [ped[0], ped[1]];
            invoke_slots(image, CLEAR_PLAYER_WANTED_LEVEL_RVA, &mut args, 0);
        }
    } else if NEVER_WANTED.swap(false, Ordering::AcqRel) {
        let mut args = [5];
        invoke_slots(image, SET_MAX_WANTED_LEVEL_RVA, &mut args, 0);
    }

    let want_visible = !(hidden || timed_active(Timed::Invisible));
    let visible_bit = u32::from(want_visible);
    if APPLIED_VISIBLE.load(Ordering::Acquire) != visible_bit {
        APPLIED_VISIBLE.store(visible_bit, Ordering::Release);
        let mut args = [ped[0], ped[1], u64::from(want_visible)];
        invoke_slots(image, SET_ENTITY_VISIBLE_RVA, &mut args, 0);
    }

    let want_god = timed_active(Timed::God);
    if APPLIED_GOD.load(Ordering::Acquire) != want_god {
        APPLIED_GOD.store(want_god, Ordering::Release);
        let mut args = [ped[0], ped[1], u64::from(want_god)];
        invoke_slots(image, SET_ENTITY_INVINCIBLE_RVA, &mut args, 0);
    }

    let want_rate = if fast {
        rate
    } else if timed_active(Timed::Sprint) {
        1.6
    } else {
        1.0
    };
    let bits = want_rate.to_bits();
    if APPLIED_RATE.load(Ordering::Acquire) != bits {
        APPLIED_RATE.store(bits, Ordering::Release);
        let mut args = [ped[0], ped[1], bits as u64];
        invoke_slots(image, SET_PED_MOVE_RATE_RVA, &mut args, 0);
    }

    if menu::toggle("extras.timescale.hold") {
        let scale = {
            let menu = menu::global();
            time_scale(&menu)
        };
        if APPLIED_SCALE.load(Ordering::Acquire) != scale.to_bits() {
            set_time_scale(image, scale);
        }
    }

    hold_vehicle_switches(image);
    hold_rainbow(image);
}

/// Applies the two held vehicle switches to the car the player is driving and,
/// just as important, clears them on the last car when a switch goes off or the
/// player changes vehicle. Without the clear, one toggle left traffic cars
/// permanently invincible and burst-proof after the player got out.
fn hold_vehicle_switches(image: usize) {
    let current = player_vehicle_guid(image);
    let (invincible, tyres) = {
        let menu = menu::global();
        (
            menu.toggle("extras.vehicle.invincible"),
            menu.toggle("extras.vehicle.tyres"),
        )
    };
    let Ok(mut applied) = VEHICLE_APPLIED.lock() else {
        return;
    };
    if let Some((last, was_invincible, was_tyres)) = *applied {
        if current != Some(last) {
            if was_invincible {
                set_vehicle_invincible(image, last, false);
            }
            if was_tyres {
                set_vehicle_tyres_burst(image, last, true);
            }
            *applied = None;
        } else {
            if was_invincible != invincible {
                set_vehicle_invincible(image, last, invincible);
            }
            if was_tyres != tyres {
                set_vehicle_tyres_burst(image, last, !tyres);
            }
            *applied = Some((last, invincible, tyres));
            // Re-assert while the switch is on: a respawn, repair or re-entry
            // can clear the game-side flag, and the switch must still hold.
            // hold_switches already limits this to HOLD_EVERY, so it is cheap.
            if invincible {
                set_vehicle_invincible(image, last, true);
            }
            if tyres {
                set_vehicle_tyres_burst(image, last, false);
            }
            return;
        }
    }
    if let Some(vehicle) = current {
        if invincible {
            set_vehicle_invincible(image, vehicle, true);
        }
        if tyres {
            set_vehicle_tyres_burst(image, vehicle, false);
        }
        *applied = Some((vehicle, invincible, tyres));
    }
}

/// While the rainbow switch is on, writes the next hue into the car's primary
/// paint material on every hold tick. GTA VI has no colour setter, so this uses
/// the same colour record the game itself paints the car from: part 21 holds
/// three floats (red, green, blue). Switching off leaves the last colour.
fn hold_rainbow(image: usize) {
    if !menu::global().toggle("extras.vehicle.rainbow") {
        reset_rainbow();
        return;
    }
    let Some(guid) = player_vehicle_guid(image) else {
        reset_rainbow();
        return;
    };
    let Ok(mut slot) = RAINBOW.lock() else {
        return;
    };
    if slot.as_ref().is_none_or(|state| state.vehicle != guid) {
        let Some(entity) = crate::pedpool::player_vehicle_entity(image) else {
            return;
        };
        *slot = Some(RainbowState {
            vehicle: guid,
            entity,
            step: 0,
        });
    }
    let Some(state) = slot.as_mut() else {
        return;
    };
    let (red, green, blue) = rainbow_rgb(state.step, RAINBOW_STEPS);
    let name = RAINBOW_NAMES[state.step * RAINBOW_NAMES.len() / RAINBOW_STEPS];
    state.step = (state.step + 1) % RAINBOW_STEPS;
    let entity = state.entity;
    drop(slot);
    if set_vehicle_paint(entity, red, green, blue) {
        menu::set_readout("extras.vehicle.status", format!("rainbow: {name}"));
    } else {
        // The pointer may be stale if the game replaced the car under the same
        // reference; look it up afresh on the next tick instead of writing to
        // an address that no longer holds the car.
        reset_rainbow();
        menu::set_readout(
            "extras.vehicle.status",
            "rainbow: this car's paint record was not found".to_owned(),
        );
    }
}

fn reset_rainbow() {
    if let Ok(mut state) = RAINBOW.lock() {
        *state = None;
    }
}

/// A full-saturation colour for one step of the hue circle: red, yellow,
/// green, cyan, blue, magenta and back to red.
fn rainbow_rgb(step: usize, steps: usize) -> (f32, f32, f32) {
    let hue = (step % steps) as f32 / steps as f32 * 6.0;
    let x = 1.0 - (hue % 2.0 - 1.0).abs();
    match hue as u32 {
        0 => (1.0, x, 0.0),
        1 => (x, 1.0, 0.0),
        2 => (0.0, 1.0, x),
        3 => (0.0, x, 1.0),
        4 => (x, 0.0, 1.0),
        _ => (1.0, 0.0, x),
    }
}

fn read_u8(at: usize) -> Option<u8> {
    let mut bytes = [0u8; 1];
    crate::player::read_raw(at, &mut bytes).then_some(bytes[0])
}

fn read_u32(at: usize) -> Option<u32> {
    let mut bytes = [0u8; 4];
    crate::player::read_raw(at, &mut bytes).then(|| u32::from_le_bytes(bytes))
}

fn read_u64(at: usize) -> Option<u64> {
    let mut bytes = [0u8; 8];
    crate::player::read_raw(at, &mut bytes).then(|| u64::from_le_bytes(bytes))
}

fn read_f32(at: usize) -> Option<f32> {
    let mut bytes = [0u8; 4];
    crate::player::read_raw(at, &mut bytes).then(|| f32::from_le_bytes(bytes))
}

fn write_u8(at: usize, value: u8) -> bool {
    crate::player::is_writable(at, 1) && crate::player::write_bytes(at, &[value])
}

/// Writes a colour into the car's primary paint material. Every pointer and
/// the three old floats are checked first: when the layout is not the one this
/// build uses, the function returns false without writing anything.
fn set_vehicle_paint(vehicle: usize, red: f32, green: f32, blue: f32) -> bool {
    if vehicle < 0x1_0000 || !crate::player::is_readable(vehicle, 0xA0) {
        return false;
    }
    let Some(look) = read_u64(vehicle + 0x28).map(|at| at as usize) else {
        return false;
    };
    if look < 0x1_0000 || !crate::player::is_readable(look, 0x30) {
        return false;
    }
    let Some(flags) = read_u8(look + 0x2E) else {
        return false;
    };
    if flags & 0x10 == 0 {
        return false;
    }
    let Some(count) = read_u32(look + 0x1C) else {
        return false;
    };
    let Some(list) = read_u64(look + 0x20).map(|at| at as usize) else {
        return false;
    };
    if count == 0
        || count > 256
        || list < 0x1_0000
        || !crate::player::is_readable(list, 8 * count as usize)
    {
        return false;
    }
    for slot in 0..count as usize {
        let Some(part) = read_u64(list + slot * 8).map(|at| at as usize) else {
            continue;
        };
        if part < 0x1_0000 || !crate::player::is_readable(part, 0x160) {
            continue;
        }
        if read_u32(part + 0x10) != Some(PAINT_PART) {
            continue;
        }
        let (Some(old_red), Some(old_green), Some(old_blue)) = (
            read_f32(part + 0x150),
            read_f32(part + 0x154),
            read_f32(part + 0x158),
        ) else {
            continue;
        };
        if ![old_red, old_green, old_blue]
            .iter()
            .all(|value| value.is_finite() && *value >= -0.01 && *value <= 1.5)
        {
            continue;
        }
        if !crate::player::write_f32(part + 0x150, red)
            || !crate::player::write_f32(part + 0x154, green)
            || !crate::player::write_f32(part + 0x158, blue)
        {
            continue;
        }
        if read_u8(part + 0x18).is_some_and(|value| value & 2 == 0) {
            if let Some(owner) = read_u64(part + 8).map(|at| at as usize)
                && owner >= 0x1_0000
                && let Some(owner_flags) = read_u8(owner + 0x17)
            {
                write_u8(owner + 0x17, owner_flags | 0x80);
            }
            if let Some(part_flags) = read_u8(part + 0x18) {
                write_u8(part + 0x18, part_flags | 2);
            }
        }
        return true;
    }
    false
}

fn set_vehicle_invincible(image: usize, vehicle: [u64; 2], on: bool) {
    let mut args = [vehicle[0], vehicle[1], u64::from(on)];
    invoke_slots(image, SET_ENTITY_INVINCIBLE_RVA, &mut args, 0);
}

fn set_vehicle_tyres_burst(image: usize, vehicle: [u64; 2], burst: bool) {
    let mut args = [vehicle[0], vehicle[1], u64::from(burst)];
    invoke_slots(image, SET_VEHICLE_TYRES_CAN_BURST_RVA, &mut args, 0);
}

/// One-shot vehicle invincibility for TEST ALL: the player's car when they are
/// in one, otherwise the nearest car, so the native is exercised even on foot.
fn vehicle_invincible(image: usize) -> String {
    let mine = player_vehicle_guid(image);
    let Some(vehicle) = mine.or_else(|| crate::pedpool::nearest_vehicle_guid(image)) else {
        return "vehicle invincibility: no vehicle nearby (spawn one first)".to_owned();
    };
    set_vehicle_invincible(image, vehicle, true);
    if let Ok(mut slot) = TEST_VEHICLE.lock() {
        *slot = Some(vehicle);
    }
    if mine.is_some() {
        "vehicle invincibility on (your car)".to_owned()
    } else {
        "vehicle invincibility on (nearest car)".to_owned()
    }
}

/// Undoes TEST ALL's one-shot invincibility, unless the player's own held
/// switch covers the same car. Called when a run finishes, aborts or times
/// out, so a test on foot never leaves a traffic car protected for good.
pub(crate) fn end_test_vehicle() {
    let Some(vehicle) = TEST_VEHICLE.lock().ok().and_then(|mut slot| slot.take()) else {
        return;
    };
    // Leave the car alone only when the player's own held switch is on and
    // already applied to this exact car; an on-foot toggle owns no car and
    // must not keep a tested NPC car protected.
    let held_same = menu::global().toggle("extras.vehicle.invincible")
        && VEHICLE_APPLIED.lock().ok().and_then(|applied| *applied).is_some_and(
            |(last, was_invincible, _)| last == vehicle && was_invincible,
        );
    if held_same {
        return;
    }
    let image = crate::scan::image_base();
    if image != 0 {
        set_vehicle_invincible(image, vehicle, false);
        // The test's summary already recorded "on"; the page must now show
        // that the car was released, or it would contradict the world.
        menu::set_readout(
            "extras.vehicle.status",
            "test-all: vehicle invincibility released".to_owned(),
        );
        crate::scan::log("extras: test-all released its one-shot vehicle invincibility");
    }
}

/// The menu entry descriptions for this module's items.
pub fn describe(entry: &Entry) -> Option<&'static str> {
    Some(match entry {
        Entry::Readout("extras.status") => "What the last player or wanted action did",
        Entry::Action("self.first_person") => crate::firstperson::describe(),
        Entry::Action("extras.heal") => "Full health; gets you up if you are down",
        Entry::Toggle("extras.autoheal") => "Puts your health back to maximum when it drops",
        Entry::Action("extras.wanted.clear") => "Clears the stars you have now",
        Entry::Toggle("extras.wanted.never") => "Clears new stars and caps the wanted level at zero",
        Entry::Toggle("extras.invisible") => "Your character stops being drawn",
        Entry::Choice("extras.moverate") => "How fast the fast-run switch moves you",
        Entry::Toggle("extras.fastrun") => "Sprint, swim and walk faster than normal",
        Entry::Readout("extras.vehicle.status") => "What the last vehicle tool did",
        Entry::Action("extras.vehicle.boost") => "Shoots the vehicle you are in forward at 40 m/s",
        Entry::Action("extras.vehicle.flip") => "Puts the vehicle back on its wheels",
        Entry::Toggle("extras.vehicle.invincible") => "The vehicle you are in takes no damage",
        Entry::Toggle("extras.vehicle.tyres") => "Tyres can no longer burst",
        Entry::Toggle("extras.vehicle.rainbow") => {
            "Resprays the car you drive in a looping rainbow of paint colours"
        }
        Entry::Action("extras.vehicle.doors") => "Shuts every door of the vehicle you are in",
        Entry::Action("extras.vehicle.windows") => {
            "Knocks the windows out of the vehicle you are in"
        }
        Entry::Readout("extras.world.status") => "What the last world action did",
        Entry::Choice("extras.timescale") => "How fast the game runs; 1x is normal",
        Entry::Action("extras.timescale.apply") => "Sets the game speed to the chosen value",
        Entry::Toggle("extras.timescale.hold") => "Keeps re-applying the chosen game speed",
        Entry::Choice("extras.radius") => "How far clear area and the sweep reach",
        Entry::Action("extras.area.clear") => "Removes the traffic and people around you",
        Entry::Action("extras.explode.ahead") => {
            "Sets off an explosion twelve metres in front of you"
        }
        Entry::Readout("extras.chaos.status") => "What the last chaos effect did",
        Entry::Action("extras.chaos.heal") => "Full heal, one press",
        Entry::Action("extras.chaos.god") => "No damage for thirty seconds",
        Entry::Action("extras.chaos.invisible") => "Invisible for twenty seconds",
        Entry::Action("extras.chaos.sprint") => "Super sprint for thirty seconds",
        Entry::Action("extras.chaos.strike") => "Air strike twelve metres ahead",
        Entry::Action("extras.chaos.sweep") => "Clears the area at the chosen radius",
        Entry::Action("extras.chaos.wanted") => "Cops forgive you: stars cleared",
        Entry::Action("extras.chaos.weather") => "Lets the title pick new weather",
        Entry::Action("extras.chaos.teleport") => "Warp to the map waypoint",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rainbow_covers_the_whole_hue_circle() {
        let mut seen = std::collections::HashSet::new();
        for step in 0..RAINBOW_STEPS {
            let (red, green, blue) = rainbow_rgb(step, RAINBOW_STEPS);
            for value in [red, green, blue] {
                assert!((0.0..=1.0).contains(&value), "step {step} has {value}");
            }
            let key = (red * 1000.0) as u32 * 1_000_000
                + (green * 1000.0) as u32 * 1_000
                + (blue * 1000.0) as u32;
            assert!(seen.insert(key), "duplicate colour at step {step}");
        }
        assert_eq!(seen.len(), RAINBOW_STEPS);
        assert_eq!(rainbow_rgb(0, RAINBOW_STEPS), (1.0, 0.0, 0.0));
    }

    /// A mock colour record proves the writer follows the real field layout:
    /// a valid part 21 gets the new colour and the two dirty bits, and a wrong
    /// part id is left alone.
    #[cfg(windows)]
    #[test]
    fn a_mock_paint_record_gets_the_new_colour_and_dirty_bits() {
        let mut vehicle = Box::new([0u8; 0xA0]);
        let mut look = Box::new([0u8; 0x30]);
        let mut list = Box::new([0u8; 8]);
        let mut part = Box::new([0u8; 0x160]);
        let mut owner = Box::new([0u8; 0x18]);

        part[0x10..0x14].copy_from_slice(&PAINT_PART.to_le_bytes());
        put_f32(&mut part[..], 0x150, 0.5);
        put_f32(&mut part[..], 0x154, 0.5);
        put_f32(&mut part[..], 0x158, 0.5);
        put_u64(&mut part[..], 8, owner.as_mut_ptr() as u64);

        put_u64(&mut list[..], 0, part.as_mut_ptr() as u64);
        put_u32(&mut look[..], 0x1C, 1);
        put_u64(&mut look[..], 0x20, list.as_mut_ptr() as u64);
        look[0x2E] = 0x10;
        put_u64(&mut vehicle[..], 0x28, look.as_mut_ptr() as u64);

        assert!(set_vehicle_paint(
            vehicle.as_mut_ptr() as usize,
            1.0,
            0.0,
            0.0
        ));
        assert_eq!(read_f32(part.as_ptr() as usize + 0x150), Some(1.0));
        assert_eq!(read_f32(part.as_ptr() as usize + 0x154), Some(0.0));
        assert_eq!(read_f32(part.as_ptr() as usize + 0x158), Some(0.0));
        assert_eq!(part[0x18] & 2, 2);
        assert_eq!(owner[0x17] & 0x80, 0x80);
    }

    #[cfg(windows)]
    #[test]
    fn a_wrong_paint_part_id_is_not_written() {
        let mut vehicle = Box::new([0u8; 0xA0]);
        let mut look = Box::new([0u8; 0x30]);
        let mut list = Box::new([0u8; 8]);
        let mut part = Box::new([0u8; 0x160]);

        put_u32(&mut part[..], 0x10, PAINT_PART + 1);
        put_f32(&mut part[..], 0x150, 0.5);
        put_f32(&mut part[..], 0x154, 0.5);
        put_f32(&mut part[..], 0x158, 0.5);
        put_u64(&mut list[..], 0, part.as_mut_ptr() as u64);
        put_u32(&mut look[..], 0x1C, 1);
        put_u64(&mut look[..], 0x20, list.as_mut_ptr() as u64);
        look[0x2E] = 0x10;
        put_u64(&mut vehicle[..], 0x28, look.as_mut_ptr() as u64);

        assert!(!set_vehicle_paint(
            vehicle.as_mut_ptr() as usize,
            1.0,
            0.0,
            0.0
        ));
        assert_eq!(read_f32(part.as_ptr() as usize + 0x150), Some(0.5));
    }

    fn put_u32(bytes: &mut [u8], at: usize, value: u32) {
        bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
    }

    fn put_u64(bytes: &mut [u8], at: usize, value: u64) {
        bytes[at..at + 8].copy_from_slice(&value.to_le_bytes());
    }

    fn put_f32(bytes: &mut [u8], at: usize, value: f32) {
        bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
    }
}
