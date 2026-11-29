//! The vehicle catalog, its class pages and the actions the menu can run.
//!
//! The table is the one supplied with the runtime's vehicle work: a display
//! name, the 32-bit model-name hash the native lookup takes, and, where the
//! local model table has it, the 64-bit model key. Class order follows the
//! source table; the group pages are only a way to keep the root readable.
//!
//! The runtime can move entities, call the game's vehicle getters and use the
//! title's own `CREATE_VEHICLE` wrapper. Summon finds the chosen model anywhere
//! in the loaded world and brings it to the player; Spawn creates a new one in
//! front of the player when its model is streamed.

use std::sync::OnceLock;
use std::sync::Mutex;

use crate::menu::{self, Entry, Page};

/// Class groups, in the order the panel shows them.
pub const GROUPS: &[&str] = &[
    "Cars",
    "Utility & work",
    "Two wheels & tracks",
    "Air & sea",
    "Emergency & service",
];

const SOURCE: &str = include_str!("../data/vehicles.txt");

#[derive(Debug, Clone, Copy)]
pub struct Vehicle {
    pub name: &'static str,
    /// The 32-bit name hash `GET_CLOSEST_VEHICLE` accepts.
    pub hash: u32,
    /// The 64-bit model key from the local model table, when known.
    pub key: Option<u64>,
}

#[derive(Debug)]
pub struct VehicleClass {
    pub name: &'static str,
    pub group: &'static str,
    pub choice: &'static str,
    pub summon: &'static str,
    pub models: &'static [Vehicle],
    pub options: &'static [&'static str],
}

static CLASSES: OnceLock<Vec<VehicleClass>> = OnceLock::new();
/// Menu actions only queue work; the game-thread hook runs it. Calling the
/// script natives from the present thread has no valid thread-local script
/// state and crashes inside the title.
static PENDING: Mutex<Option<Request>> = Mutex::new(None);

/// All classes, parsed once from the embedded table.
pub fn classes() -> &'static [VehicleClass] {
    CLASSES.get_or_init(build).as_slice()
}

fn build() -> Vec<VehicleClass> {
    let mut classes: Vec<VehicleClass> = Vec::new();
    for line in SOURCE.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let mut fields = line.split('|');
        let (Some(class), Some(name), Some(hash), Some(key)) =
            (fields.next(), fields.next(), fields.next(), fields.next())
        else {
            continue;
        };
        let Some(hash) = u32::from_str_radix(hash.trim_start_matches("0x"), 16).ok() else {
            continue;
        };
        let key = key
            .trim()
            .strip_prefix("0x")
            .and_then(|value| u64::from_str_radix(value, 16).ok());
        let class_name = leak(class);
        let name = leak(name);

        let at = classes.iter().position(|c| c.name == class_name);
        let at = match at {
            Some(at) => at,
            None => {
                classes.push(VehicleClass {
                    name: class_name,
                    group: group_for(class_name),
                    choice: leak(&format!("vehicle.class.{}", slug(class_name))),
                    summon: leak(&format!("vehicle.summon.{}", slug(class_name))),
                    models: &[],
                    options: &[],
                });
                classes.len() - 1
            }
        };

        let mut models = classes[at].models.to_vec();
        models.push(Vehicle { name, hash, key });
        let options = models.iter().map(|model| model.name).collect::<Vec<_>>();
        classes[at].models = Box::leak(models.into_boxed_slice());
        classes[at].options = Box::leak(options.into_boxed_slice());
    }
    classes
}

fn group_for(class: &str) -> &'static str {
    match class {
        "Super" | "Sports" | "Sports Classics" | "Muscle" | "Coupes" | "Sedans"
        | "Compacts" | "SUVs" => "Cars",
        "Off-road" | "Pickups" | "Vans" | "Commercial" | "Industrial" | "Utility" => {
            "Utility & work"
        }
        "Motorcycles" | "Bicycles" | "Trailers" | "Trains" => "Two wheels & tracks",
        "Boats" | "Helicopters" => "Air & sea",
        _ => "Emergency & service",
    }
}

fn slug(class: &str) -> String {
    class
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect::<String>()
        .split('-')
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("-")
}

fn leak(text: &str) -> &'static str {
    Box::leak(text.to_owned().into_boxed_str())
}

/// The class a page names, if it is a class page.
pub fn class_named(name: &str) -> Option<&'static VehicleClass> {
    classes().iter().find(|class| class.name == name)
}

/// The chosen model in a class, or the first one.
pub fn selected(class: &VehicleClass, choice: Option<&str>) -> Option<&'static Vehicle> {
    let name = choice
        .filter(|name| class.models.iter().any(|model| model.name == *name))
        .or_else(|| class.models.first().map(|model| model.name))?;
    class.models.iter().find(|model| model.name == name)
}

/// The class and model that own a 64-bit model key.
pub fn key(key: u64) -> Option<(&'static VehicleClass, &'static Vehicle)> {
    for class in classes() {
        if let Some(model) = class.models.iter().find(|model| model.key == Some(key)) {
            return Some((class, model));
        }
    }
    None
}

/// Adds the vehicle pages and their choices to a new menu.
pub fn install(menu: &mut menu::Menu) {
    let mut page = Page::new("Vehicles")
        .with(Entry::Readout("vehicle.nearest"))
        .with(Entry::Readout("vehicle.status"))
        .with(Entry::Note("select a class, then a model"))
        .with(Entry::Action("vehicle.bring"))
        .with(Entry::Action("vehicle.repair"))
        .with(Entry::Action("vehicle.enter"))
        .with(Entry::Action("vehicle.refresh"));
    for group in GROUPS {
        page = page.with(Entry::Submenu(group));
    }
    menu.add_page(page);

    for group in GROUPS {
        let mut page = Page::new(group);
        for class in classes().iter().filter(|class| class.group == *group) {
            page = page.with(Entry::Submenu(class.name));
        }
        menu.add_page(page);
    }

    for class in classes() {
        let page = Page::new(class.name)
            .with(Entry::Readout("vehicle.nearest"))
            .with(Entry::Choice(class.choice))
            .with(Entry::Readout("vehicle.picked"))
            .with(Entry::Action(class.summon))
            .with(Entry::Action("vehicle.spawn"))
            .with(Entry::Action("vehicle.bring"))
            .with(Entry::Action("vehicle.repair"))
            .with(Entry::Action("vehicle.enter"))
            .with(Entry::Note("summon moves a loaded model; spawn creates a new one in front"));
        menu.add_page(page);
        menu.set_options(class.choice, class.options);
    }
    menu.set_readout(
        "vehicle.status",
        "pick a class and model, then Summon selected".to_owned(),
    );
    menu.set_readout(
        "vehicle.nearest",
        "not scanned — press Refresh nearest".to_owned(),
    );
}

/// Handles the menu's vehicle actions and keeps the readouts current.
///
/// Called once per presented frame by the GPU host. Nothing runs while the
/// panel is closed. A world lookup only happens for an explicit action:
/// opening the panel or a catalog page never calls the closest-vehicle native.
pub fn tick() {
    if !menu::visible() {
        return;
    }
    let image = crate::scan::image_base();
    if image == 0 {
        menu::set_readout("vehicle.nearest", "game image not ready".to_owned());
        return;
    }

    let mut requested = None;
    let mut refresh = false;
    {
        let mut menu = menu::global();
        let current_class = menu.current().and_then(|page| class_named(page.name));
        if let Some(class) = current_class {
            if let Some(model) = selected(class, menu.choice(class.choice)) {
                let key = model
                    .key
                    .map(|key| format!("  ·  {key:#018X}"))
                    .unwrap_or_default();
                menu.set_readout(
                    "vehicle.picked",
                    format!("{}  ·  {:#010X}{key}", model.name, model.hash),
                );
            }
        }
        if menu.take_action("vehicle.bring") {
            requested = Some(Action::Bring);
        }
        if menu.take_action("vehicle.repair") {
            requested = Some(Action::Repair);
        }
        if menu.take_action("vehicle.enter") {
            requested = Some(Action::Enter);
        }
        if menu.take_action("vehicle.spawn") {
            if let Some(class) = current_class {
                if let Some(model) = selected(class, menu.choice(class.choice)) {
                    requested = Some(Action::Spawn(class, model));
                }
            }
        }
        if menu.take_action("vehicle.refresh") {
            refresh = true;
        }
        for class in classes() {
            if menu.take_action(class.summon) {
                if let Some(model) = selected(class, menu.choice(class.choice)) {
                    requested = Some(Action::Summon(class, model));
                }
                break;
            }
        }
    }

    if let Some(action) = requested {
        menu::set_readout("vehicle.status", "queued for the game thread".to_owned());
        queue(Request::Action(action));
    } else if refresh {
        queue(Request::Nearest);
    }
    // The actual lookup and warp happen in `game_thread_tick`, called from the
    // transform-setter hook. Doing them here would run the script natives on the
    // present thread, which has no script-thread state.
}

/// Runs queued vehicle work on the game thread. Called from the transform
/// setter callback, which already owns the title's script-thread context.
pub fn game_thread_tick() {
    let image = crate::scan::image_base();
    if image != 0 {
        // A spawn whose model was still streaming when the action ran is
        // advanced here, on the game thread, once per frame.
        crate::pedpool::retry_spawn(image);
    }
    if !PENDING_FLAG.load(std::sync::atomic::Ordering::Relaxed) {
        return;
    }
    if IN_ACTION.swap(true, std::sync::atomic::Ordering::SeqCst) {
        return;
    }
    PENDING_FLAG.store(false, std::sync::atomic::Ordering::Relaxed);
    let request = PENDING.lock().unwrap_or_else(|e| e.into_inner()).take();
    let Some(request) = request else {
        IN_ACTION.store(false, std::sync::atomic::Ordering::SeqCst);
        return;
    };
    if image != 0 {
        match request {
            Request::Nearest => {
                let nearest = crate::pedpool::vehicle_nearest(image);
                menu::set_readout("vehicle.nearest", nearest);
            }
            Request::Action(action) => {
                let result = match action {
                    Action::Bring => crate::pedpool::vehicle_bring(image),
                    Action::Repair => crate::pedpool::vehicle_repair(image),
                    Action::Enter => crate::pedpool::vehicle_enter(image),
                    Action::Summon(class, model) => crate::pedpool::vehicle_summon(
                        image,
                        class.name,
                        model.name,
                        model.key,
                    ),
                    Action::Spawn(class, model) => crate::pedpool::vehicle_spawn(
                        image,
                        class.name,
                        model.name,
                        model.hash,
                        model.key,
                    ),
                };
                menu::set_readout("vehicle.status", result);
                menu::set_readout(
                    "vehicle.nearest",
                    "action done — press Refresh nearest".to_owned(),
                );
            }
        }
    }
    IN_ACTION.store(false, std::sync::atomic::Ordering::SeqCst);
}

fn queue(request: Request) {
    if let Ok(mut pending) = PENDING.lock() {
        *pending = Some(request);
        PENDING_FLAG.store(true, std::sync::atomic::Ordering::Relaxed);
    }
}

/// F4's nearest-vehicle action also goes through the game thread.
pub fn request_bring() {
    menu::set_readout("vehicle.status", "queued for the game thread".to_owned());
    queue(Request::Action(Action::Bring));
}

enum Request {
    Nearest,
    Action(Action),
}

enum Action {
    Bring,
    Repair,
    Enter,
    Summon(&'static VehicleClass, &'static Vehicle),
    Spawn(&'static VehicleClass, &'static Vehicle),
}

static PENDING_FLAG: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static IN_ACTION: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_supplied_catalog_is_complete_and_classified() {
        let classes = classes();
        let models = classes.iter().map(|class| class.models.len()).sum::<usize>();
        assert_eq!(models, 313, "every supplied model is in one class");
        assert!(classes.len() >= 20, "the source table has 23 classes");
        for group in GROUPS {
            assert!(
                classes.iter().any(|class| class.group == *group),
                "empty group: {group}"
            );
        }
        for class in classes {
            assert!(!class.models.is_empty(), "empty class: {}", class.name);
            assert_eq!(class.options.len(), class.models.len());
            assert!(class.models.iter().all(|model| model.hash != 0));
        }
    }

    #[test]
    fn the_supplied_hashes_and_keys_stay_paired() {
        let emerus = class_named("Super")
            .and_then(|class| selected(class, Some("Emerus")))
            .expect("Emerus is in Super");
        assert_eq!(emerus.hash, 0x4EE7_4355);
        assert_eq!(emerus.key, Some(0x9132_B1FA_6B15_6C7C));

        let (class, model) = key(0x9132_B1FA_6B15_6C7C).expect("the 64-bit key resolves");
        assert_eq!((class.name, model.name), ("Super", "Emerus"));
        assert!(key(0).is_none());
    }

    #[test]
    fn the_vehicle_pages_are_installed() {
        let mut menu = menu::Menu::new();
        install(&mut menu);
        let names: Vec<&str> = menu.pages.iter().map(|page| page.name).collect();
        assert!(names.contains(&"Vehicles"));
        for group in GROUPS {
            assert!(names.contains(group), "missing group page: {group}");
        }
        assert!(names.contains(&"Super"));
        assert!(names.contains(&"Helicopters"));
        assert_eq!(
            menu.readout("vehicle.nearest"),
            "not scanned — press Refresh nearest",
            "opening the catalog must not start a world scan"
        );

        let super_class = class_named("Super").unwrap();
        assert_eq!(menu.choice(super_class.choice), Some("Emerus"));
        assert_eq!(
            selected(super_class, Some("not a model")).map(|model| model.name),
            Some("Emerus"),
            "an invalid saved choice falls back to the first model"
        );
    }
}
