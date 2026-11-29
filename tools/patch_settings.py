"""Ports Hydra's settings into the mod menu as grouped submenus."""

import pathlib

root = pathlib.Path(".")

# 1. The shared menu gains the few operations a page built elsewhere needs.
p = root / "crates/victory-mods/src/menu.rs"
s = p.read_text(encoding="utf-8")
if "pub fn set_options" not in s:
    anchor = '''    /// Adds a page and returns its index, for callers that build a tree.
    pub fn push_page(&mut self, page: Page) -> usize {'''
    add = '''    /// Registers a choice's options, for pages built outside this module.
    pub fn set_options(&mut self, name: &'static str, options: &'static [&'static str]) {
        self.choices.entry(name).or_insert((options, 0));
    }

    /// Points a choice at the option with this label.
    pub fn set_choice(&mut self, name: &'static str, label: &str) {
        if let Some((options, index)) = self.choices.get_mut(name) {
            if let Some(at) = options.iter().position(|option| *option == label) {
                *index = at;
            }
        }
    }

    /// Adds an entry to the root page.
    pub fn add_root(&mut self, entry: Entry) {
        if let Some(page) = self.pages.first_mut() {
            page.entries.push(entry);
        }
    }

'''
    assert anchor in s
    s = s.replace(anchor, add + anchor, 1)
    p.write_text(s, encoding="utf-8")
    print("menu api added")

# 2. Hydra's own table, exposed read/write.
p = root / "crates/victory-gpu/src/host/menu.rs"
s = p.read_text(encoding="utf-8")
if "pub(super) fn setting_rows" not in s:
    anchor = "const NOTICE_FOR: Duration = Duration::from_secs(20);"
    add = '''/// The settings table, for the mod panel's own Hydra pages: variable, label,
/// its choices as (value, label), and whether a change applies without a
/// restart.
pub(super) fn setting_rows() -> Vec<(
    &'static str,
    &'static str,
    &'static [(&'static str, &'static str)],
    bool,
)> {
    ITEMS
        .iter()
        .map(|item| (item.var, item.label, item.values, item.live))
        .collect()
}

impl Menu {
    /// The value currently stored for a setting.
    pub(super) fn setting_value(&self, var: &str) -> Option<String> {
        ITEMS
            .iter()
            .position(|item| item.var == var)
            .map(|i| self.values[i].clone())
    }

    /// Applies `value` to `var`: live when the setting is live, otherwise saved
    /// for the next start. Returns whether anything changed.
    pub(super) fn apply_setting(&mut self, var: &str, value: &str) -> bool {
        let Some(i) = ITEMS.iter().position(|item| item.var == var) else {
            return false;
        };
        if self.values[i] == value {
            return false;
        }
        self.values[i] = value.to_owned();
        if ITEMS[i].live {
            self.apply_live(i);
        }
        self.changed = true;
        self.note = if ITEMS[i].live {
            "APPLIED LIVE"
        } else {
            "SAVED - RESTART TO APPLY"
        }
        .to_owned();
        self.save();
        true
    }
}

'''
    assert anchor in s
    s = s.replace(anchor, add + anchor, 1)
    p.write_text(s, encoding="utf-8")
    print("hydra setting bridge added")

# 3. The pages themselves, and the sync that drives Hydra's state.
(root / "crates/victory-gpu/src/host/modsettings.rs").write_text(r'''//! Hydra's own settings, as pages in the mod menu.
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
            "VICTORY_MENU_DLSS",
            "VICTORY_DLSS_PRESET",
            "VICTORY_MENU_FRAMEGEN",
            "VICTORY_MENU_FG_TYPE",
            "VICTORY_MENU_FPS",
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

/// Labels and values per variable, kept for the sync.
static TABLE: OnceLock<Vec<(&'static str, &'static [&'static str], &'static [&'static str])>> =
    OnceLock::new();

/// Adds the Hydra pages to the shared menu and seeds them from Hydra's state.
pub(super) fn install(menu: &mut hydra::Menu) {
    let rows = hydra::setting_rows();
    let mut table = Vec::new();
    {
        let mut shared = menu::global();
        shared.add_root(Entry::Submenu("Hydra"));
        let mut hub = Page::new("Hydra");
        for (name, _) in GROUPS {
            hub = hub.with(Entry::Submenu(name));
        }
        hub = hub.with(Entry::Note("Linked live to Hydra's own settings"));
        shared.add_page(hub);
        for (name, vars) in GROUPS {
            let mut page = Page::new(name);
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
    }
    let _ = TABLE.set(table);
}

/// Pushes the panel's choices onto Hydra's settings. Called every frame the
/// panel is open; a setting only moves when the value actually differs.
pub(super) fn sync(menu: &mut hydra::Menu) {
    let Some(table) = TABLE.get() else { return };
    let shared = menu::global();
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
''', encoding="utf-8")
print("modsettings written")

# 4. The panel drives the pages: install once, sync while open.
p = root / "crates/victory-gpu/src/host/modpanel.rs"
s = p.read_text(encoding="utf-8")
s = s.replace("use super::modart;", "use super::modart;\nuse super::modsettings;", 1)
s = s.replace('''    surface: Option<Surface>,
    /// Surfaces replaced by a frame-size change stay alive: a queued command
    /// list may still be reading them, and D3D12 will not wait.
    retired: Vec<Surface>,
    painted: Option<String>,
    ticks: std::sync::atomic::AtomicUsize,
}''', '''    surface: Option<Surface>,
    /// Surfaces replaced by a frame-size change stay alive: a queued command
    /// list may still be reading them, and D3D12 will not wait.
    retired: Vec<Surface>,
    painted: Option<String>,
    ticks: std::sync::atomic::AtomicUsize,
    settings_ready: bool,
}''', 1)
s = s.replace('''            painted: None,
            ticks: std::sync::atomic::AtomicUsize::new(0),
        }''', '''            painted: None,
            ticks: std::sync::atomic::AtomicUsize::new(0),
            settings_ready: false,
        }''', 1)
s = s.replace('''    pub(super) fn draw(
        &mut self,
        host: &Host,''', '''    pub(super) fn draw(
        &mut self,
        menu: &mut super::menu::Menu,
        host: &Host,''', 1)
s = s.replace('''        poll_keys();
        if !victory_mods::menu::visible() || width == 0 || height == 0 {
            return;
        }''', '''        poll_keys();
        if !self.settings_ready {
            modsettings::install(menu);
            self.settings_ready = true;
        }
        if !victory_mods::menu::visible() || width == 0 || height == 0 {
            return;
        }
        modsettings::sync(menu);''', 1)
p.write_text(s, encoding="utf-8")
print("panel wired")

# 5. Host call and module declaration.
p = root / "crates/victory-gpu/src/host.rs"
s = p.read_text(encoding="utf-8")
s = s.replace("mod modart;", "mod modart;\nmod modsettings;", 1)
s = s.replace("p.modpanel.draw(self, copy, &back, (width, height), format);",
              "p.modpanel.draw(&mut p.menu, self, copy, &back, (width, height), format);", 1)
p.write_text(s, encoding="utf-8")
print("host wired")
