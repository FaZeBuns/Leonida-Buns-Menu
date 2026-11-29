//! The ported mod layer, started beside Hydra's own UI.
//!
//! Nothing here touches Hydra's F1 menu, its FPS line or its stats panel: this
//! only drives the mod's own hotkeys (F5 god, F6 no-clip, F12 marker teleport)
//! and its scan. `auto` throttles itself, so it is called every frame exactly
//! as pavl's overlay does; the hotkey thread starts on the first call.

/// Called once per presented frame.
pub(crate) fn tick() {
    victory_mods::pedpool::auto();
    // Toggles and choices only mark the menu dirty. Writing them here, on the
    // present thread, means a normal exit or a crash cannot lose the last
    // change; `autosave` is a no-op unless something actually changed.
    victory_mods::menu::autosave();
}
