//! Hydra's own settings, as pages in the mod menu.
//!
//! The table is Hydra's: same variables, same labels, same choices, same live
//! or restart behaviour. The pages are ours, grouped so each one fits the
//! panel, and the values are written back through Hydra's own apply path so a
//! live setting takes effect immediately and a restart setting lands in
//! `victory-settings.txt` exactly as it always did.

use std::sync::OnceLock;

use victory_mods::menu::{self, Entry, Page};

use super::menu as hydra;

/// The groups, in panel order. Every variable Hydra has appears once.
const GROUPS: &[(&str, &[&str])] = &[
    (
        "Hydra Visual",
        &[
            "VICTORY_AMBIENT",
            "VICTORY_AMBIENT_SPECULAR",
            "VICTORY_AMBIENT_SPECULAR_ALPHA",
            "VICTORY_AMBIENT_ONCE",
            "VICTORY_AMBIENT_AIR",
            "VICTORY_AMBIENT_REFLECT",
            "VICTORY_WATER_LIGHT",
            "VICTORY_LOW_SHADOWS",
            "VICTORY_LOW_VOLUMETRIC",
            "VICTORY_LOD_SCALE",
            "VICTORY_SMALL_CULL",
            "VICTORY_VEHICLE_LOD_BIAS",
            "VICTORY_EARLY_DEPTH",
            "VICTORY_SKIP_RT_TRACE",
            "VICTORY_LEAVE_OUT",
        ],
    ),
    (
        "Hydra Output",
        &[
            "VICTORY_MENU_OUTPUT",
            "VICTORY_RENDER_SCALE",
            "VICTORY_MENU_DLSS",
            "VICTORY_DLSS_PRESET",
            "VICTORY_MENU_FRAMEGEN",
            "VICTORY_MENU_FG_TYPE",
            "VICTORY_MENU_FPS",
        ],
    ),
    (
        "Hydra Input",
        &[
            "VICTORY_KBM_GTA",
            "VICTORY_MOUSE_SENS",
            "VICTORY_MOUSE_INVERT_Y",
        ],
    ),
    (
        "Hydra Performance",
        &[
            "VICTORY_TEXTURE_NO_WAIT",
            "VICTORY_ROOT_BIND_CACHE",
            "VICTORY_WC_NO_BACK",
            "VICTORY_GPU_DETILE",
            "VICTORY_VRS",
            "VICTORY_FPS_LINE",
            "VICTORY_PANEL",
        ],
    ),
    ("Hydra Debug", &["VICTORY_PIX", "VICTORY_PROF"]),
];

struct Preset {
    action: &'static str,
    label: &'static str,
    values: &'static [(&'static str, &'static str)],
}

/// FurrVI's launcher ships low/mid/high presets over the game's settings.xml
/// plus host switches. These are the same idea for the knobs this engine
/// exposes live in Hydra: one action sets the whole supported set, and the
/// normal sync path applies it (live now, or saved for the next start when the
/// knob is restart-only).
const PRESETS: &[Preset] = &[
    Preset {
        action: "hydra.preset.low",
        label: "Low-end PC",
        values: &[
            ("VICTORY_MENU_OUTPUT", "1280x720"),
            ("VICTORY_RENDER_SCALE", "0.667"),
            ("VICTORY_MENU_DLSS", "performance"),
            ("VICTORY_DLSS_PRESET", ""),
            ("VICTORY_MENU_FRAMEGEN", "0"),
            ("VICTORY_MENU_FG_TYPE", "auto"),
            ("VICTORY_MENU_FPS", "60"),
            ("VICTORY_AMBIENT", "constant:0.8"),
            ("VICTORY_AMBIENT_SPECULAR", "0"),
            ("VICTORY_AMBIENT_SPECULAR_ALPHA", "0"),
            ("VICTORY_AMBIENT_ONCE", "1"),
            ("VICTORY_AMBIENT_AIR", "0"),
            ("VICTORY_AMBIENT_REFLECT", "0"),
            ("VICTORY_WATER_LIGHT", "0"),
            ("VICTORY_LOW_SHADOWS", "2"),
            ("VICTORY_LOW_VOLUMETRIC", "1"),
            ("VICTORY_LOD_SCALE", "0.15"),
            ("VICTORY_SMALL_CULL", "4.5"),
            ("VICTORY_VEHICLE_LOD_BIAS", "1.0"),
            ("VICTORY_VRS", "2x2"),
            ("VICTORY_TEXTURE_NO_WAIT", "1"),
            ("VICTORY_ROOT_BIND_CACHE", "1"),
            ("VICTORY_WC_NO_BACK", "1"),
            ("VICTORY_GPU_DETILE", "1"),
            ("VICTORY_EARLY_DEPTH", "1"),
            ("VICTORY_SKIP_RT_TRACE", "1"),
            ("VICTORY_LEAVE_OUT", "02384a60fda6f2d0,731a39171b568298"),
            ("VICTORY_FPS_LINE", "1"),
            ("VICTORY_PANEL", "0"),
        ],
    },
    Preset {
        action: "hydra.preset.mid",
        label: "Mid-tier PC",
        values: &[
            ("VICTORY_MENU_OUTPUT", "1920x1080"),
            ("VICTORY_RENDER_SCALE", "0.75"),
            ("VICTORY_MENU_DLSS", "quality"),
            ("VICTORY_DLSS_PRESET", "k"),
            ("VICTORY_MENU_FRAMEGEN", "0"),
            ("VICTORY_MENU_FG_TYPE", "auto"),
            ("VICTORY_MENU_FPS", "120"),
            ("VICTORY_AMBIENT", "0.8"),
            ("VICTORY_AMBIENT_SPECULAR", "0.6"),
            ("VICTORY_AMBIENT_SPECULAR_ALPHA", "0"),
            ("VICTORY_AMBIENT_ONCE", "0"),
            ("VICTORY_AMBIENT_AIR", "1.5"),
            ("VICTORY_AMBIENT_REFLECT", "0"),
            ("VICTORY_WATER_LIGHT", "1"),
            ("VICTORY_LOW_SHADOWS", "1"),
            ("VICTORY_LOW_VOLUMETRIC", "0"),
            ("VICTORY_LOD_SCALE", "0.35"),
            ("VICTORY_SMALL_CULL", "2.0"),
            ("VICTORY_VEHICLE_LOD_BIAS", "0.5"),
            ("VICTORY_VRS", "0"),
            ("VICTORY_TEXTURE_NO_WAIT", "0"),
            ("VICTORY_ROOT_BIND_CACHE", "1"),
            ("VICTORY_WC_NO_BACK", "1"),
            ("VICTORY_GPU_DETILE", "1"),
            ("VICTORY_EARLY_DEPTH", "1"),
            ("VICTORY_SKIP_RT_TRACE", "1"),
            ("VICTORY_LEAVE_OUT", ""),
            ("VICTORY_FPS_LINE", "1"),
            ("VICTORY_PANEL", "0"),
        ],
    },
    Preset {
        action: "hydra.preset.high",
        label: "High-end PC",
        values: &[
            ("VICTORY_MENU_OUTPUT", "2560x1440"),
            ("VICTORY_RENDER_SCALE", "1.0"),
            ("VICTORY_MENU_DLSS", "dlaa"),
            ("VICTORY_DLSS_PRESET", "k"),
            ("VICTORY_MENU_FRAMEGEN", "0"),
            ("VICTORY_MENU_FG_TYPE", "auto"),
            ("VICTORY_MENU_FPS", "0"),
            ("VICTORY_AMBIENT", "1.0"),
            ("VICTORY_AMBIENT_SPECULAR", "1"),
            ("VICTORY_AMBIENT_SPECULAR_ALPHA", "1"),
            ("VICTORY_AMBIENT_ONCE", "0"),
            ("VICTORY_AMBIENT_AIR", "1.0"),
            ("VICTORY_AMBIENT_REFLECT", "1.0"),
            ("VICTORY_WATER_LIGHT", "1"),
            ("VICTORY_LOW_SHADOWS", "0"),
            ("VICTORY_LOW_VOLUMETRIC", "0"),
            ("VICTORY_LOD_SCALE", "0"),
            ("VICTORY_SMALL_CULL", "0"),
            ("VICTORY_VEHICLE_LOD_BIAS", "0"),
            ("VICTORY_VRS", "0"),
            ("VICTORY_TEXTURE_NO_WAIT", "0"),
            ("VICTORY_ROOT_BIND_CACHE", "1"),
            ("VICTORY_WC_NO_BACK", "1"),
            ("VICTORY_GPU_DETILE", "1"),
            ("VICTORY_EARLY_DEPTH", "0"),
            ("VICTORY_SKIP_RT_TRACE", "0"),
            ("VICTORY_LEAVE_OUT", ""),
            ("VICTORY_FPS_LINE", "1"),
            ("VICTORY_PANEL", "0"),
        ],
    },
];

/// Labels and values per variable, kept for the sync.
static TABLE: OnceLock<Vec<(&'static str, &'static [&'static str], &'static [&'static str])>> =
    OnceLock::new();

/// Adds the Hydra pages to the shared menu and seeds them from Hydra's state.
pub(super) fn install(menu: &mut hydra::Menu) {
    let rows = hydra::setting_rows();
    let mut table = Vec::new();
    {
        let mut shared = menu::global();
        if !shared.pages.first().is_some_and(|root| {
            root.entries
                .iter()
                .any(|entry| matches!(entry, Entry::Submenu("Hydra")))
        }) {
            shared.add_root(Entry::Submenu("Hydra"));
        }
        let mut hub = Page::new("Hydra");
        for (name, _) in GROUPS {
            hub = hub.with(Entry::Submenu(name));
        }
        hub = hub
            .with(Entry::Submenu("Hydra Presets"))
            .with(Entry::Note("Linked live to Hydra's own settings"));
        shared.add_page(hub);
        for (name, vars) in GROUPS {
            let mut page = Page::new(name);
            // What the title actually presents, not what was asked for.
            if *name == "Hydra Output" {
                page = page.with(Entry::Readout("frame"));
            }
            for var in *vars {
                let Some((_, _, choices, _)) = rows.iter().find(|row| row.0 == *var) else {
                    continue;
                };
                let labels: &'static [&'static str] =
                    Box::leak(choices.iter().map(|(_, label)| *label).collect::<Vec<_>>().into_boxed_slice());
                let values: &'static [&'static str] =
                    Box::leak(choices.iter().map(|(value, _)| *value).collect::<Vec<_>>().into_boxed_slice());
                shared.set_options(var, labels);
                if let Some(current) = menu.setting_value(var) {
                    if let Some((_, label)) = choices.iter().find(|(value, _)| *value == current) {
                        shared.set_choice(var, label);
                    }
                }
                table.push((*var, labels, values));
                page = page.with(Entry::Choice(var));
            }
            shared.add_page(page);
        }
        let mut presets = Page::new("Hydra Presets")
            .with(Entry::Readout("hydra.preset.status"));
        for preset in PRESETS {
            presets = presets.with(Entry::Action(preset.action));
        }
        presets = presets.with(Entry::Note(
            "saves the whole preset, then restarts once so every value applies",
        ));
        shared.add_page(presets);
        shared.set_readout(
            "hydra.preset.status",
            "choose a preset; it saves and restarts the title".to_owned(),
        );
    }
    let _ = TABLE.set(table);
}

/// Pushes the panel's choices onto Hydra's settings. Called every frame the
/// panel is open; a setting only moves when the value actually differs.
pub(super) fn sync(menu: &mut hydra::Menu) {
    let Some(table) = TABLE.get() else { return };
    let mut shared = menu::global();
    for preset in PRESETS {
        if !shared.take_action(preset.action) {
            continue;
        }
        // Do not push a dozen live renderer changes through the frame's menu
        // lock. Save the whole preset first, then restart once; the next start
        // reads every value, including resolution, shadows and LOD.
        let applied = menu.apply_preset(preset.values);
        for (var, value) in preset.values {
            let Some((_, labels, values)) = table.iter().find(|row| row.0 == *var) else {
                continue;
            };
            let Some(at) = values.iter().position(|known| *known == *value) else {
                continue;
            };
            shared.set_choice(*var, labels[at]);
        }
        shared.set_readout(
            "hydra.preset.status",
            format!(
                "{}: saved {applied} setting(s); restarting for all of them",
                preset.label
            ),
        );
        tracing::info!(
            preset = preset.action,
            applied,
            "hydra preset saved; restarting title"
        );
        drop(shared);
        menu.restart_after_preset();
        return;
    }
    for (var, labels, values) in table {
        let Some(label) = shared.choice(var) else { continue };
        let Some(at) = labels.iter().position(|known| *known == label) else {
            continue;
        };
        let value = values[at];
        if menu.setting_value(var).as_deref() != Some(value) {
            menu.apply_setting(var, value);
        }
    }
}


#[cfg(test)]
mod tests {
    /// The pages build, and the root reaches them.
    #[test]
    fn every_preset_value_is_a_real_hydra_option() {
        let rows = super::hydra::setting_rows();
        for preset in super::PRESETS {
            for (var, value) in preset.values {
                let Some((_, _, choices, _)) = rows.iter().find(|row| row.0 == *var) else {
                    panic!("{} names unknown {var}", preset.label);
                };
                assert!(
                    choices.iter().any(|(known, _)| known == value),
                    "{} sets {var}={value:?}, which is not one of its options",
                    preset.label
                );
            }
        }
    }

    #[test]
    fn pages_build() {
        let mut hydra = super::hydra::Menu::new();
        super::install(&mut hydra);
        let names: Vec<&str> = victory_mods::menu::global()
            .pages
            .iter()
            .map(|page| page.name)
            .collect();
        for wanted in [
            "Hydra",
            "Hydra Visual",
            "Hydra Output",
            "Hydra Input",
            "Hydra Performance",
            "Hydra Debug",
            "Hydra Presets",
        ] {
            assert!(names.contains(&wanted), "missing {wanted}: {names:?}");
        }
        let lines = victory_mods::menu::lines();
        assert!(lines.iter().any(|line| line.text == "Hydra"));
    }
}
