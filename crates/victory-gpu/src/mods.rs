//! The mod layer, started beside Hydra's own runtime.
//!
//! Nothing here touches Hydra's F1 settings, its FPS line or its stats panel:
//! this only drives the mod's hotkeys (F5 god, F6 no-clip, F12 marker teleport),
//! its vehicle actions and its scan. `auto` throttles itself, so it is called
//! every frame; the hotkey thread starts on the first call.

/// Called once per presented frame.
pub(crate) fn tick() {
    victory_mods::pedpool::auto();
    victory_mods::vehicles::tick();
    victory_mods::wardrobe::tick();
    victory_mods::weapons::tick();
    victory_mods::weather::tick();
    victory_mods::money::tick();
    victory_mods::extras::tick();
    victory_mods::selfdrive::tick();
    victory_mods::test_all::tick();
    // Toggles and choices only mark the menu dirty. Writing them here, on the
    // present thread, means a normal exit or a crash cannot lose the last
    // change; `autosave` is a no-op unless something actually changed.
    victory_mods::menu::autosave();
}
