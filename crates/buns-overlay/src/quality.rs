//! The per-build quality page.
//!
//! Hydra's own runtime builds a full Hydra settings tree; the forks do not have
//! that renderer settings object, so their Buns menu used to have no quality
//! page at all. This adds one that is the forks' equivalent: the same knobs,
//! the same labels and the same values Hydra's table uses, saved into the
//! build's own `victory-settings.txt` and applied on the next start.
//!
//! The launcher passes `VICTORY_BUILD_SETTINGS` (and the same path as
//! `VICTORY_MENU_FILE`); without it the file beside the runtime is used, so a
//! manually started build keeps its own choices too. Startup applies the file
//! to the environment before the renderer reads those variables, which is why
//! a change asks for a restart instead of pretending to be live.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::OnceLock;

use victory_mods::menu::{self, Entry, Page};

struct Knob {
    var: &'static str,
    labels: &'static [&'static str],
    values: &'static [&'static str],
    /// The value a build starts on when neither the file nor the environment
    /// names one. It only seeds the page; nothing is written until a change.
    initial: &'static str,
}

const fn knob(
    var: &'static str,
    labels: &'static [&'static str],
    values: &'static [&'static str],
    initial: &'static str,
) -> Knob {
    Knob {
        var,
        labels,
        values,
        initial,
    }
}

/// The quality and detail rows, using Hydra's own labels. A row's value is the
/// environment value the runtime already reads through `victory-gpu`.
#[rustfmt::skip]
const KNOBS: &[Knob] = &[
    knob("VICTORY_MENU_OUTPUT",
        &["3840X2160 (4K)", "2560X1440 (QHD)", "1920X1080 (FHD)", "1280X720 (FAST)"],
        &["3840x2160", "2560x1440", "1920x1080", "1280x720"],
        "3840x2160"),
    knob("VICTORY_RENDER_SCALE",
        &["TITLE DEFAULT (2/3)", "0.75X", "0.85X", "1.0X (NATIVE)"],
        &["0.667", "0.75", "0.85", "1.0"],
        "0.667"),
    knob("VICTORY_LOW_SHADOWS",
        &["STOCK (CONSOLE)", "OPT 1536PX", "LOW 1280PX", "ULTRA-LOW 1024PX"],
        &["0", "1536", "1", "2"],
        "0"),
    knob("VICTORY_LOW_VOLUMETRIC",
        &["STOCK (256PX/8M)", "LOW (128PX/7M)"],
        &["0", "1"],
        "0"),
    knob("VICTORY_LOD_SCALE",
        &["STOCK (0.50 / 525M)", "OPT (0.35 / 382M)", "LOW (0.25 / 287M)", "PERF (0.15 / 192M)"],
        &["0", "0.35", "0.25", "0.15"],
        "0"),
    knob("VICTORY_VRS",
        &["OFF", "SOFT (TIER2)", "TITLE", "1X2", "2X2"],
        &["0", "soft", "title", "1x2", "2x2"],
        "0"),
    knob("VICTORY_AMBIENT",
        &["ESTIMATE 0.8 (GI)", "ESTIMATE 1.0 (GI)", "CONSTANT 0.8", "OFF"],
        &["0.8", "1.0", "constant:0.8", "off"],
        "0.8"),
    knob("VICTORY_TEXTURE_NO_WAIT",
        &["ON", "OFF"],
        &["1", "0"],
        "1"),
    knob("VICTORY_EARLY_DEPTH",
        &["ON", "OFF"],
        &["1", "0"],
        "1"),
];

/// One action sets this whole row of labels. The choice names are the
/// environment variables themselves, so the saved file and the menu agree.
struct Preset {
    action: &'static str,
    label: &'static str,
    values: &'static [(&'static str, &'static str)],
}

#[rustfmt::skip]
const PRESETS: &[Preset] = &[
    Preset {
        action: "quality.preset.4k",
        label: "Series X 4K",
        values: &[
            ("VICTORY_MENU_OUTPUT", "3840X2160 (4K)"),
            ("VICTORY_RENDER_SCALE", "TITLE DEFAULT (2/3)"),
            ("VICTORY_LOW_SHADOWS", "STOCK (CONSOLE)"),
            ("VICTORY_LOW_VOLUMETRIC", "STOCK (256PX/8M)"),
            ("VICTORY_LOD_SCALE", "STOCK (0.50 / 525M)"),
            ("VICTORY_VRS", "OFF"),
            ("VICTORY_AMBIENT", "ESTIMATE 1.0 (GI)"),
            ("VICTORY_TEXTURE_NO_WAIT", "ON"),
            ("VICTORY_EARLY_DEPTH", "ON"),
        ],
    },
    Preset {
        action: "quality.preset.high",
        label: "High-end PC",
        values: &[
            ("VICTORY_MENU_OUTPUT", "2560X1440 (QHD)"),
            ("VICTORY_RENDER_SCALE", "0.75X"),
            ("VICTORY_LOW_SHADOWS", "OPT 1536PX"),
            ("VICTORY_LOW_VOLUMETRIC", "STOCK (256PX/8M)"),
            ("VICTORY_LOD_SCALE", "OPT (0.35 / 382M)"),
            ("VICTORY_VRS", "OFF"),
            ("VICTORY_AMBIENT", "ESTIMATE 1.0 (GI)"),
            ("VICTORY_TEXTURE_NO_WAIT", "ON"),
            ("VICTORY_EARLY_DEPTH", "ON"),
        ],
    },
    Preset {
        action: "quality.preset.mid",
        label: "Mid-tier PC",
        values: &[
            ("VICTORY_MENU_OUTPUT", "1920X1080 (FHD)"),
            ("VICTORY_RENDER_SCALE", "0.75X"),
            ("VICTORY_LOW_SHADOWS", "LOW 1280PX"),
            ("VICTORY_LOW_VOLUMETRIC", "LOW (128PX/7M)"),
            ("VICTORY_LOD_SCALE", "LOW (0.25 / 287M)"),
            ("VICTORY_VRS", "OFF"),
            ("VICTORY_AMBIENT", "ESTIMATE 0.8 (GI)"),
            ("VICTORY_TEXTURE_NO_WAIT", "ON"),
            ("VICTORY_EARLY_DEPTH", "ON"),
        ],
    },
    Preset {
        action: "quality.preset.low",
        label: "Low-end PC",
        values: &[
            ("VICTORY_MENU_OUTPUT", "1280X720 (FAST)"),
            ("VICTORY_RENDER_SCALE", "TITLE DEFAULT (2/3)"),
            ("VICTORY_LOW_SHADOWS", "ULTRA-LOW 1024PX"),
            ("VICTORY_LOW_VOLUMETRIC", "LOW (128PX/7M)"),
            ("VICTORY_LOD_SCALE", "PERF (0.15 / 192M)"),
            ("VICTORY_VRS", "2X2"),
            ("VICTORY_AMBIENT", "CONSTANT 0.8"),
            ("VICTORY_TEXTURE_NO_WAIT", "ON"),
            ("VICTORY_EARLY_DEPTH", "ON"),
        ],
    },
];

/// What was last written, so a choice change saves once and a still menu does
/// not touch the disk every frame.
static WRITTEN: OnceLock<std::sync::Mutex<String>> = OnceLock::new();

fn written() -> &'static std::sync::Mutex<String> {
    WRITTEN.get_or_init(|| std::sync::Mutex::new(String::new()))
}

fn settings_path() -> PathBuf {
    if let Some(path) = std::env::var_os("VICTORY_BUILD_SETTINGS") {
        return PathBuf::from(path);
    }
    if let Some(path) = std::env::var_os("VICTORY_MENU_FILE") {
        return PathBuf::from(path);
    }
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| dir.join("victory-settings.txt")))
        .unwrap_or_else(|| PathBuf::from("victory-settings.txt"))
}

fn read_settings(path: &PathBuf) -> BTreeMap<String, String> {
    let mut values = BTreeMap::new();
    let Ok(text) = std::fs::read_to_string(path) else {
        return values;
    };
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((name, value)) = line.split_once('=') else {
            continue;
        };
        values.insert(name.trim().to_owned(), value.trim().to_owned());
    }
    values
}

fn current_values() -> Vec<(&'static str, &'static str)> {
    let mut values = Vec::with_capacity(KNOBS.len());
    for knob in KNOBS {
        let Some(label) = menu::choice(knob.var) else {
            continue;
        };
        if let Some(at) = knob.labels.iter().position(|known| *known == label) {
            values.push((knob.var, knob.values[at]));
        }
    }
    values
}

/// Writes only the rows this page owns. Everything else in the file (the
/// launcher's profile, Hydra's own settings) is kept as it is.
fn save() -> usize {
    let path = settings_path();
    let values = current_values();
    let previous = std::fs::read_to_string(&path).unwrap_or_default();
    let mut lines: Vec<String> = previous
        .lines()
        .filter(|line| {
            let name = line.split('=').next().unwrap_or("").trim();
            !values.iter().any(|(var, _)| *var == name)
        })
        .map(str::to_owned)
        .collect();
    if lines.is_empty() {
        lines.push("# saved by the Buns menu; restart to apply".to_owned());
    }
    for (var, value) in &values {
        lines.push(format!("{var}={value}"));
    }
    let text = lines.join("\r\n") + "\r\n";
    match std::fs::write(&path, &text) {
        Ok(()) => {
            *written()
                .lock()
                .unwrap_or_else(|poison| poison.into_inner()) = text;
            values.len()
        }
        Err(error) => {
            tracing::warn!(error = %error, path = %path.display(), "quality settings not saved");
            0
        }
    }
}

/// Applies the build's saved quality rows to the environment before the
/// renderer reads them. Only this page's variables are taken from the file;
/// the launcher's profile supplies the rest.
fn apply_saved() {
    let saved = read_settings(&settings_path());
    let mut applied = 0usize;
    for knob in KNOBS {
        let Some(value) = saved.get(knob.var) else {
            continue;
        };
        if !knob.values.iter().any(|known| *known == value) {
            continue;
        }
        // SAFETY: the overlay installs before the title's renderer reads its
        // settings, and the window thread is the only other caller later.
        unsafe { std::env::set_var(knob.var, value) };
        applied += 1;
    }
    tracing::info!(
        applied,
        path = %settings_path().display(),
        "quality: saved build settings applied"
    );
}

/// Adds the page to the shared menu. Call after `install_default` and before
/// `strip_dead_pages`, so the root's Hydra row now opens a real page.
pub fn install() {
    // Darner has its own full F1 quality tree and does not read the Victory
    // variables; a second page writing them would be a dead menu. Larp's F10
    // tree is the same: its quality and output switches are not VICTORY_*.
    if super::darner_build() || super::larp_build() {
        return;
    }
    apply_saved();
    let saved = read_settings(&settings_path());
    let mut shared = menu::global();
    for knob in KNOBS {
        shared.set_options(knob.var, knob.labels);
        let from_file = saved
            .get(knob.var)
            .and_then(|value| knob.values.iter().position(|known| known == value));
        let from_env = std::env::var(knob.var).ok().and_then(|value| {
            knob.values
                .iter()
                .position(|known| *known == value.as_str())
        });
        let initial = knob.values.iter().position(|known| known == &knob.initial);
        let at = from_file.or(from_env).or(initial).unwrap_or(0);
        shared.set_choice(knob.var, knob.labels[at]);
    }
    let has_root = shared.pages.first().is_some_and(|root| {
        root.entries
            .iter()
            .any(|entry| matches!(entry, Entry::Submenu("Hydra")))
    });
    if !has_root {
        shared.add_root(Entry::Submenu("Hydra"));
    }
    let mut page = Page::new("Hydra").with(Entry::Readout("quality.status"));
    for preset in PRESETS {
        page = page.with(Entry::Action(preset.action));
    }
    for knob in KNOBS {
        page = page.with(Entry::Choice(knob.var));
    }
    page = page.with(Entry::Action("quality.apply")).with(Entry::Note(
        "saved per build; the title restarts to apply it",
    ));
    shared.add_page(page);
    shared.set_readout("quality.status", "choose a preset, or tune the rows below");
    drop(shared);
    *written()
        .lock()
        .unwrap_or_else(|poison| poison.into_inner()) = values_text();
}

fn values_text() -> String {
    current_values()
        .iter()
        .map(|(var, value)| format!("{var}={value}"))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Runs once a frame from the overlay's tick.
pub fn tick() {
    // No page was installed on a runtime that owns its own quality tree.
    if super::darner_build() || super::larp_build() {
        return;
    }
    for preset in PRESETS {
        if !menu::take_action(preset.action) {
            continue;
        }
        {
            let mut shared = menu::global();
            for (var, label) in preset.values {
                shared.set_choice(var, label);
            }
        }
        let saved = save();
        menu::set_readout(
            "quality.status",
            format!("{}: saved {saved} setting(s); restarting", preset.label),
        );
        tracing::info!(preset = preset.action, saved, "quality preset saved");
        relaunch();
        return;
    }
    if menu::take_action("quality.apply") {
        let saved = save();
        menu::set_readout(
            "quality.status",
            format!("saved {saved} setting(s); restarting the title"),
        );
        relaunch();
        return;
    }
    // A row changed: keep the file in step even when the player closes the menu
    // without pressing the apply action. Nothing restarts on its own.
    let text = values_text();
    let changed = {
        let written = written()
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        *written != text
    };
    if changed {
        save();
        menu::set_readout("quality.status", "saved; restart the title to apply");
    }
}

/// Restarts the runtime with the file just written. The delayed `cmd.exe`
/// keeps the new process alive after this one is terminated, the same pattern
/// Hydra's presets use; a normal unload can deadlock in the frame-generation
/// DLLs.
fn relaunch() {
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let mut command = format!("\"{}\"", exe.display());
    for argument in std::env::args_os().skip(1) {
        let text = argument.to_string_lossy();
        if text.contains(' ') {
            command.push_str(&format!(" \"{text}\""));
        } else {
            command.push_str(&format!(" {text}"));
        }
    }
    let line = format!("ping 127.0.0.1 -n 3 >nul && {command}");
    match std::process::Command::new("cmd.exe")
        .args(["/c", &line])
        .spawn()
    {
        Ok(_) => tracing::info!(command, "quality: restarting the title"),
        Err(error) => {
            tracing::warn!(error = %error, "quality: could not schedule the restart");
            menu::set_readout("quality.status", "saved; restart the title yourself");
            return;
        }
    }
    unsafe {
        use windows_sys::Win32::System::Threading::{GetCurrentProcess, TerminateProcess};
        // SAFETY: this process is about to be replaced; terminating avoids
        // unloading the frame-generation DLLs while the title is still live.
        TerminateProcess(GetCurrentProcess(), 0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The page is built from the same rows the presets set, with options
    /// registered for every choice row, so the arrows have something to turn.
    #[test]
    fn the_hydra_page_carries_its_presets_and_detail_rows() {
        // The menu is process-wide: hold the shared test lock so the overlay
        // harness cannot read a half-built Hydra row mid-install.
        let _guard = crate::TEST_MENU_LOCK
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        menu::install_default();
        install();
        let shared = menu::global();
        let page = shared
            .pages
            .iter()
            .find(|page| page.name == "Hydra")
            .expect("the Hydra quality page");
        assert!(
            page.entries
                .iter()
                .any(|entry| matches!(entry, Entry::Action("quality.apply")))
        );
        for preset in PRESETS {
            assert!(
                page.entries.iter().any(
                    |entry| matches!(entry, Entry::Action(action) if *action == preset.action)
                ),
                "{} has no row",
                preset.label
            );
            for (var, label) in preset.values {
                let knob = KNOBS
                    .iter()
                    .find(|knob| knob.var == *var)
                    .expect("a preset variable with a row");
                assert!(
                    knob.labels.contains(label),
                    "{} sets a label the row does not offer",
                    preset.label
                );
            }
        }
        for knob in KNOBS {
            assert!(
                page.entries
                    .iter()
                    .any(|entry| matches!(entry, Entry::Choice(var) if *var == knob.var)),
                "{} has no row",
                knob.var
            );
            assert_eq!(
                knob.labels.len(),
                knob.values.len(),
                "{} labels and values differ",
                knob.var
            );
            assert!(
                shared.choice(knob.var).is_some(),
                "{} has no options",
                knob.var
            );
        }
    }

    #[test]
    fn every_preset_sets_every_row() {
        for preset in PRESETS {
            assert_eq!(
                preset.values.len(),
                KNOBS.len(),
                "{} leaves a row untouched",
                preset.label
            );
        }
    }
}
