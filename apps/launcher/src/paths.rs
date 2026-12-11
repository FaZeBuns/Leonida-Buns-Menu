//! Where the launcher keeps itself, the runtime it installs and the game's
//! saves.
//!
//! The launcher and runtimes live under `%LOCALAPPDATA%\LeonidaBuns`, so a
//! normal user never needs administrator rights. The one save folder every
//! build reads is `%LOCALAPPDATA%\darner\data` (Darner fixes that location and
//! Larp and the Victory runtimes are pointed at it). `LEONIDA_BUNS_HOME` is a
//! test/portable override.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};

use crate::builds::Build;

pub const GAME_EXE: &str = "game_scarlett_master.exe";
pub const D3D12_DLL: &str = "D3D12Core.dll";
/// The title folder the game writes its saves and storage into.
pub const SAVE_TITLE: &str = "7952987A";

/// The keys the launcher's keybind window offers, with their Windows
/// virtual-key codes. Only plain keys are listed: no modifier-only keys, so a
/// binding never swallows Shift, Ctrl or Alt from the title.
pub const REMAP_KEYS: &[(&str, u32)] = &[
    ("F1", 0x70),
    ("F2", 0x71),
    ("F3", 0x72),
    ("F4", 0x73),
    ("F5", 0x74),
    ("F6", 0x75),
    ("F7", 0x76),
    ("F8", 0x77),
    ("F9", 0x78),
    ("F10", 0x79),
    ("F11", 0x7A),
    ("F12", 0x7B),
    ("Insert", 0x2D),
    ("Delete", 0x2E),
    ("Home", 0x24),
    ("End", 0x23),
    ("PageUp", 0x21),
    ("PageDown", 0x22),
    ("Space", 0x20),
    ("Tab", 0x09),
    ("A", 0x41),
    ("B", 0x42),
    ("C", 0x43),
    ("D", 0x44),
    ("E", 0x45),
    ("F", 0x46),
    ("G", 0x47),
    ("H", 0x48),
    ("I", 0x49),
    ("J", 0x4A),
    ("K", 0x4B),
    ("L", 0x4C),
    ("M", 0x4D),
    ("N", 0x4E),
    ("O", 0x4F),
    ("P", 0x50),
    ("Q", 0x51),
    ("R", 0x52),
    ("S", 0x53),
    ("T", 0x54),
    ("U", 0x55),
    ("V", 0x56),
    ("W", 0x57),
    ("X", 0x58),
    ("Y", 0x59),
    ("Z", 0x5A),
    ("0", 0x30),
    ("1", 0x31),
    ("2", 0x32),
    ("3", 0x33),
    ("4", 0x34),
    ("5", 0x35),
    ("6", 0x36),
    ("7", 0x37),
    ("8", 0x38),
    ("9", 0x39),
    ("Backtick", 0xC0),
    ("Minus", 0xBD),
    ("Equals", 0xBB),
    ("OpenBracket", 0xDB),
    ("CloseBracket", 0xDD),
    ("Backslash", 0xDC),
    ("Semicolon", 0xBA),
    ("Quote", 0xDE),
    ("Comma", 0xBC),
    ("Period", 0xBE),
    ("Slash", 0xBF),
];

/// The Windows virtual-key code for a saved key name. `0` means the action is
/// switched off or the name is not one the remapper offers. The three modifier
/// names are not offered as hotkeys, but they are the built-in no-clip
/// movement keys, so a saved config can still name them.
pub fn windows_key_code(name: &str) -> u32 {
    if let Some((_, code)) = REMAP_KEYS
        .iter()
        .find(|(label, _)| label.eq_ignore_ascii_case(name))
    {
        return *code;
    }
    match name.to_ascii_lowercase().as_str() {
        "shift" => 0x10,
        "ctrl" => 0x11,
        "alt" => 0x12,
        _ => 0,
    }
}

/// Every Buns hotkey the launcher lets a player change, or switch off with an
/// empty name. Off-by-default actions get a free letter key the first time
/// they are switched on.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hotkeys {
    #[serde(default = "default_god_key")]
    pub god: String,
    #[serde(default = "default_noclip_key")]
    pub noclip: String,
    /// Fly up while no-clip is on.
    #[serde(default = "default_noclip_up_key")]
    pub noclip_up: String,
    /// Fly down while no-clip is on.
    #[serde(default = "default_noclip_down_key")]
    pub noclip_down: String,
    #[serde(default = "default_waypoint_key")]
    pub waypoint: String,
    /// Bring the nearest vehicle.
    #[serde(default = "default_vehicle_key")]
    pub vehicle: String,
    /// Shoot the current vehicle forward.
    #[serde(default)]
    pub boost: String,
    /// Put the current vehicle back on its wheels.
    #[serde(default)]
    pub flip: String,
    /// Refill the player's health.
    #[serde(default)]
    pub heal: String,
    /// Clear the wanted level.
    #[serde(default)]
    pub wanted: String,
    /// Show or hide the FPS overlay.
    #[serde(default = "default_fps_key")]
    pub fps: String,
}

fn default_god_key() -> String {
    "F5".to_owned()
}

fn default_noclip_key() -> String {
    "F6".to_owned()
}

fn default_noclip_up_key() -> String {
    "Space".to_owned()
}

fn default_noclip_down_key() -> String {
    "Shift".to_owned()
}

fn default_waypoint_key() -> String {
    "F12".to_owned()
}

fn default_vehicle_key() -> String {
    "F4".to_owned()
}

fn default_fps_key() -> String {
    "F7".to_owned()
}

impl Default for Hotkeys {
    fn default() -> Self {
        Self {
            god: default_god_key(),
            noclip: default_noclip_key(),
            noclip_up: default_noclip_up_key(),
            noclip_down: default_noclip_down_key(),
            waypoint: default_waypoint_key(),
            vehicle: default_vehicle_key(),
            boost: String::new(),
            flip: String::new(),
            heal: String::new(),
            wanted: String::new(),
            fps: default_fps_key(),
        }
    }
}

impl Hotkeys {
    /// The `VICTORY_KEY_*` values the mod reads: a virtual-key code, `0` when
    /// the player switched the action off.
    pub fn env_pairs(&self) -> [(&'static str, String); 11] {
        [
            ("VICTORY_KEY_GOD", windows_key_code(&self.god).to_string()),
            ("VICTORY_KEY_NOCLIP", windows_key_code(&self.noclip).to_string()),
            (
                "VICTORY_KEY_NOCLIP_UP",
                windows_key_code(&self.noclip_up).to_string(),
            ),
            (
                "VICTORY_KEY_NOCLIP_DOWN",
                windows_key_code(&self.noclip_down).to_string(),
            ),
            (
                "VICTORY_KEY_WAYPOINT",
                windows_key_code(&self.waypoint).to_string(),
            ),
            (
                "VICTORY_KEY_VEHICLE",
                windows_key_code(&self.vehicle).to_string(),
            ),
            ("VICTORY_KEY_BOOST", windows_key_code(&self.boost).to_string()),
            ("VICTORY_KEY_FLIP", windows_key_code(&self.flip).to_string()),
            ("VICTORY_KEY_HEAL", windows_key_code(&self.heal).to_string()),
            (
                "VICTORY_KEY_WANTED",
                windows_key_code(&self.wanted).to_string(),
            ),
            ("VICTORY_KEY_FPS", windows_key_code(&self.fps).to_string()),
        ]
    }
}

#[derive(Debug, Clone)]
pub struct Paths {
    pub root: PathBuf,
    /// The one `data` folder the game writes saves into, shared by every
    /// build. Darner fixes this at `%LOCALAPPDATA%\darner\data`; the Victory
    /// runtimes and Larp are pointed here explicitly.
    shared_data: PathBuf,
    /// Per-build save folders earlier versions kept (Larp inside its package,
    /// Victory in `%LOCALAPPDATA%\victory`). The newest complete profile among
    /// them is merged into `shared_data`. Empty for tests and explicit roots,
    /// so a test never reads the real %LOCALAPPDATA%.
    save_sources: Vec<(String, PathBuf)>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct LauncherConfig {
    /// The folder the player selected, which must contain `game_scarlett_master.exe`.
    #[serde(default)]
    pub game_dir: Option<PathBuf>,
    /// The release tag whose runtime files are installed (Hydra's, for
    /// launchers from before the build selector).
    #[serde(default)]
    pub installed_version: Option<String>,
    /// The runtime the Play button starts.
    #[serde(default)]
    pub build: Build,
    /// The release tag installed for each build, by [`Build::id`].
    #[serde(default)]
    pub builds: BTreeMap<String, String>,
    /// One-time repair for settings saved before the keyboard-to-pad profile
    /// existed. New menu choices after this migration are left alone.
    #[serde(default)]
    pub keyboard_pad_migrated: bool,
    /// The Buns world hotkeys, changed in the launcher's keybind window.
    #[serde(default)]
    pub hotkeys: Hotkeys,
    /// The last per-build profile merged into the shared save, as
    /// `<label>|<newest mtime seconds>|<highest version>`. It keeps a deleted
    /// or reset shared save from being refilled by the same stale copy, while
    /// a source an older launcher advanced again still gets adopted.
    #[serde(default)]
    pub adopted_save: Option<String>,
}

impl Paths {
    /// Uses `LEONIDA_BUNS_HOME` when set (tests and portable installs), else
    /// `%LOCALAPPDATA%\LeonidaBuns`.
    pub fn discover() -> Self {
        let base = std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        // Darner always writes `%LOCALAPPDATA%\darner\data` and cannot be
        // pointed elsewhere, so that folder is the one every build shares,
        // even for a portable `LEONIDA_BUNS_HOME` install. Hydra used to reach
        // it through the `victory` junction; the launcher now passes it to the
        // Victory runtimes and Larp explicitly.
        let shared_data = base.join("darner").join("data");
        if let Some(root) = std::env::var_os("LEONIDA_BUNS_HOME").filter(|v| !v.is_empty()) {
            return Self {
                shared_data,
                root: PathBuf::from(root),
                save_sources: Vec::new(),
            };
        }
        let root = base.join("LeonidaBuns");
        let victory_data = base.join("victory").join("data");
        let mut paths = Self {
            shared_data,
            save_sources: Vec::new(),
            root,
        };
        let larp_data = paths.larp_package_data();
        paths.save_sources.push(("Larp".to_owned(), larp_data));
        // Only a real `victory` folder is a separate save; the junction is
        // the shared one and would count twice otherwise.
        if !same_path(&victory_data, &paths.shared_data) {
            paths.save_sources.push(("VIctory".to_owned(), victory_data));
        }
        paths
    }

    #[cfg(test)]
    pub fn at(root: impl Into<PathBuf>) -> Self {
        let root = root.into();
        Self {
            shared_data: root.join("data"),
            root,
            save_sources: Vec::new(),
        }
    }

    #[cfg(test)]
    pub fn at_with_saves(
        root: impl Into<PathBuf>,
        sources: impl IntoIterator<Item = (String, PathBuf)>,
    ) -> Self {
        let root = root.into();
        Self {
            shared_data: root.join("data"),
            root,
            save_sources: sources.into_iter().collect(),
        }
    }

    pub fn runtime_dir(&self) -> PathBuf {
        self.root.join("runtime")
    }

    /// Hydra keeps its old `runtime\victory.exe`; the forks live in
    /// `runtime\builds\<id>` so switching builds never overwrites one.
    pub fn build_dir(&self, build: Build) -> PathBuf {
        if build == Build::Hydra {
            self.runtime_dir()
        } else {
            self.runtime_dir().join("builds").join(build.id())
        }
    }

    pub fn build_exe(&self, build: Build) -> PathBuf {
        self.build_dir(build).join(build.exe_name())
    }

    /// The settings file the in-game quality page reads and writes. Hydra keeps
    /// its historical file beside the runtime; every other build gets one in
    /// its own folder, so a preset in one build never changes another.
    pub fn build_settings_path(&self, build: Build) -> PathBuf {
        if build == Build::Hydra {
            self.hydra_settings_path()
        } else {
            self.build_dir(build).join("victory-settings.txt")
        }
    }

    /// Writes the launch profile into a build's settings file when it does not
    /// exist yet, so the first run starts with the same quality defaults the
    /// launcher passes in the environment. Existing choices are never touched.
    pub fn seed_build_settings(&self, build: Build, profile: &[(&str, &str)]) -> Result<()> {
        // Darner and Larp own their settings (their own F1/F10 trees); the
        // Victory quality file would be a dead file for both.
        if matches!(build, Build::Darner | Build::Larp) {
            return Ok(());
        }
        let path = self.build_settings_path(build);
        if path.is_file() {
            return Ok(());
        }
        self.ensure_build_dir(build)?;
        let mut text =
            String::from("# saved by the Buns launcher; the in-game menu rewrites this\r\n");
        for (name, value) in profile {
            text.push_str(&format!("{name}={value}\r\n"));
        }
        std::fs::write(&path, text).with_context(|| format!("writing {}", path.display()))
    }

    /// Darner runs from the game's own folder, next to the title it translates.
    pub fn darner_in_game(&self, game_dir: &Path) -> PathBuf {
        game_dir.join(Build::Darner.exe_name())
    }

    pub fn build_d3d12(&self, build: Build) -> PathBuf {
        self.build_dir(build).join("D3D12").join(D3D12_DLL)
    }

    pub fn build_ready(&self, build: Build) -> bool {
        if build == Build::Larp {
            return larp_package_complete_at(&self.build_dir(build));
        }
        self.build_exe(build).is_file()
            && (!build.needs_d3d12() || self.build_d3d12(build).is_file())
    }

    pub fn selected_build(&self) -> Build {
        self.load_config().build
    }

    pub fn save_build(&self, build: Build) -> Result<()> {
        let mut config = self.load_config();
        config.build = build;
        self.save_config(&config)
    }

    pub fn ensure_build_dir(&self, build: Build) -> Result<()> {
        let dir = self.build_dir(build);
        std::fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))
    }

    /// Hydra's own settings file. It sits beside the runtime executable, which
    /// is also the launcher's working directory when it starts the game.
    pub fn hydra_settings_path(&self) -> PathBuf {
        self.runtime_dir().join("victory-settings.txt")
    }

    pub fn config_path(&self) -> PathBuf {
        self.root.join("launcher.toml")
    }

    pub fn load_config(&self) -> LauncherConfig {
        std::fs::read_to_string(self.config_path())
            .ok()
            .and_then(|text| toml::from_str(&text).ok())
            .unwrap_or_default()
    }

    /// The saved keybinds, or the defaults for a config written before the
    /// remapper existed.
    pub fn hotkeys(&self) -> Hotkeys {
        self.load_config().hotkeys
    }

    /// Saves the keybinds beside the game folder and build choice. The mod
    /// reads them as `VICTORY_KEY_*` on the next launch.
    pub fn save_hotkeys(&self, hotkeys: &Hotkeys) -> Result<()> {
        let mut config = self.load_config();
        config.hotkeys = hotkeys.clone();
        self.save_config(&config)
    }

    pub fn save_config(&self, config: &LauncherConfig) -> Result<()> {
        std::fs::create_dir_all(&self.root)
            .with_context(|| format!("creating {}", self.root.display()))?;
        let text = toml::to_string_pretty(config).context("encoding launcher settings")?;
        std::fs::write(self.config_path(), text)
            .with_context(|| format!("writing {}", self.config_path().display()))
    }

    /// The configured folder, even if it no longer contains the game.
    pub fn configured_game_dir(&self) -> Option<PathBuf> {
        self.load_config().game_dir.or_else(|| {
            std::env::var_os("VICTORY_GAME_DIR")
                .filter(|v| !v.is_empty())
                .map(PathBuf::from)
        })
    }

    pub fn is_game_dir(dir: &Path) -> bool {
        dir.join(GAME_EXE).is_file()
    }

    pub fn save_game_dir(&self, dir: &Path) -> Result<()> {
        let mut config = self.load_config();
        config.game_dir = Some(dir.to_path_buf());
        self.save_config(&config)
    }

    /// The `data` folder every build is pointed at: Larp's `LARP_DATA_DIR`
    /// and the Victory runtimes' `VICTORY_DATA_DIR`. Darner already writes it.
    pub fn save_data_root(&self) -> &Path {
        &self.shared_data
    }

    /// The game's save folder, `<data>\7952987A`: one folder for every build,
    /// so switching between Hydra, NVIDIA, Drumroll, Darner and Larp keeps the
    /// same story save.
    pub fn save_root(&self) -> PathBuf {
        self.shared_data.join(SAVE_TITLE)
    }

    /// The per-package data folder Larp used before the shared save. Its
    /// profile is merged into [`Self::save_root`] once and then left as a
    /// fallback copy.
    pub fn larp_package_data(&self) -> PathBuf {
        self.build_dir(Build::Larp).join("data")
    }

    /// The save library: one folder or zip per save the player exported or
    /// downloaded. It lives beside the launcher config so the SAVES window can
    /// list it without scanning the whole disk.
    pub fn library_dir(&self) -> PathBuf {
        self.root.join("saves")
    }

    /// Merges one complete profile into the shared save, keeping the previous
    /// profile beside it as `7952987A.before-<what>-<time>`. Returns the
    /// backup path when there was a previous save. Transactional: a failed
    /// copy restores the original.
    pub(crate) fn merge_into_shared(&self, source: &Path, what: &str) -> Result<Option<PathBuf>> {
        if !complete_profile(source) {
            bail!("the {what} save is incomplete");
        }
        let progress = save_progress(source);
        let dest = self.save_root();
        // Two loads in the same second must not collide on the backup name.
        let seconds = unix_seconds();
        let mut backup = dest.with_file_name(format!("{SAVE_TITLE}.before-{what}-{seconds}"));
        let mut serial = 2;
        while backup.exists() {
            backup = dest.with_file_name(format!("{SAVE_TITLE}.before-{what}-{seconds}-{serial}"));
            serial += 1;
        }
        let had_dest = dest.exists();
        if had_dest {
            if let Err(error) = std::fs::rename(&dest, &backup) {
                return Err(error).with_context(|| {
                    format!("keeping the current save at {}", backup.display())
                });
            }
        }
        let merged = (|| -> Result<()> {
            std::fs::create_dir_all(&dest)
                .with_context(|| format!("creating {}", dest.display()))?;
            if had_dest {
                // Start from the save that was already shared, then let the
                // selected profile replace the containers it holds.
                merge_profile(&backup, &dest)?;
            }
            merge_profile(source, &dest)
                .with_context(|| format!("merging the {what} save"))?;
            // A save-only folder (or one the game was still writing) must not
            // count as a shared save: the title would show a new game.
            if !complete_profile(&dest) {
                bail!("the merged {what} save is incomplete");
            }
            if save_progress(source) != progress {
                bail!("the {what} save changed during the merge; close the game and try again");
            }
            Ok(())
        })();
        if let Err(error) = merged {
            // Put the shared profile back rather than leave a half copy.
            let _ = std::fs::remove_dir_all(&dest);
            if had_dest {
                let _ = std::fs::rename(&backup, &dest);
            }
            return Err(error);
        }
        Ok(had_dest.then_some(backup))
    }

    /// One save for every build. Larp used to keep its profile inside its
    /// package and the Victory runtimes could fall back to a separate
    /// `%LOCALAPPDATA%\victory` folder, so switching builds left progress
    /// behind. The newest complete profile found there is merged into the
    /// shared folder, save containers are copied as whole units (never two
    /// versions of one object), and the replaced save is kept as
    /// `7952987A.before-merge-<time>`.
    ///
    /// Returns the source name when something was adopted. Safe on every
    /// launch: once the shared save is at least as new as a source, nothing
    /// is written.
    pub fn adopt_shared_saves(&self) -> Result<Option<String>> {
        // An older launcher wrote its import result here; one note is enough.
        let _ = std::fs::remove_file(self.root.join("larp-saves.txt"));
        let dest = self.save_root();
        let config = self.load_config();
        let loaded_at = self.library_load_seconds();
        let mut best: Option<(SaveProgress, String, PathBuf, String)> = None;
        for (label, data) in &self.save_sources {
            if same_path(data, &self.shared_data) {
                continue;
            }
            let candidate = data.join(SAVE_TITLE);
            if !complete_profile(&candidate) {
                continue;
            }
            let progress = save_progress(&candidate);
            // An explicit library load is authoritative. Its copied files keep
            // the source's old timestamps, so without this an older legacy
            // profile would merge back over the save the player chose.
            if progress
                .newest
                .duration_since(SystemTime::UNIX_EPOCH)
                .map(|elapsed| elapsed.as_secs())
                .unwrap_or(0)
                < loaded_at
            {
                continue;
            }
            let fingerprint = save_fingerprint(label, progress);
            // A source that was already merged is not a reason to refill a
            // shared save the player deliberately deleted or reset. If an
            // older launcher advanced it again, the fingerprint changes.
            if config.adopted_save.as_deref() == Some(fingerprint.as_str()) {
                continue;
            }
            if best
                .as_ref()
                .is_none_or(|(newest, _, _, _)| progress > *newest)
            {
                best = Some((progress, label.clone(), candidate, fingerprint));
            }
        }
        let Some((progress, label, source, fingerprint)) = best else {
            return Ok(None);
        };
        if complete_profile(&dest) && save_progress(&dest) >= progress {
            // The shared save was played at least as recently as this copy.
            return Ok(None);
        }
        let backup = match self.merge_into_shared(&source, "merge") {
            Ok(backup) => backup,
            Err(error) => {
                self.note_shared_saves(&format!(
                    "Could not merge the {label} save: {error:#}"
                ));
                return Err(error);
            }
        };
        let mut config = self.load_config();
        config.adopted_save = Some(fingerprint);
        let recorded = self.save_config(&config);
        let detail = backup
            .as_ref()
            .map(|backup| format!("The previous save is kept at {}.\n", backup.display()))
            .unwrap_or_default();
        self.note_shared_saves(&match recorded {
            Ok(()) => format!(
                "All builds now use the {label} save in {}.\n{detail}",
                dest.display()
            ),
            Err(error) => format!(
                "All builds now use the {label} save in {}, but recording it failed: {error:#}\n{detail}",
                dest.display()
            ),
        });
        Ok(Some(label))
    }

    /// Records an explicit library load. Startup adoption skips any legacy
    /// source older than this, so the save the player picked stays put.
    pub(crate) fn note_library_load(&self) {
        let _ = std::fs::create_dir_all(&self.root);
        let _ = std::fs::write(self.root.join("save-load.txt"), unix_seconds().to_string());
    }

    fn library_load_seconds(&self) -> u64 {
        std::fs::read_to_string(self.root.join("save-load.txt"))
            .ok()
            .and_then(|text| text.trim().parse().ok())
            .unwrap_or(0)
    }

    /// Writes the last save result beside the launcher config, so a failed or
    /// surprising merge is not silent. Read by support and the release notes.
    pub(crate) fn note_shared_saves(&self, message: &str) {
        let _ = std::fs::create_dir_all(&self.root);
        let _ = std::fs::write(self.root.join("saves.txt"), message);
    }

    pub fn installed_version_for(&self, build: Build) -> Option<String> {
        let config = self.load_config();
        let version = config.builds.get(build.id()).cloned().or_else(|| {
            (build == Build::Hydra)
                .then_some(config.installed_version)
                .flatten()
        });
        // Before 0.5.0 Darner was installed from its own release and recorded
        // upstream's date tag (`v2026.12.03.02`), which sorts above this
        // repository's `v0.5.0`. Treat that marker as unknown so the first
        // 0.5.0 check replaces the old unmodified Darner with the Buns build;
        // every install after that records the release tag instead.
        if build == Build::Darner && version.as_deref().is_some_and(|tag| tag.starts_with("v20")) {
            return None;
        }
        version
    }

    pub fn set_installed_version(&self, build: Build, version: &str) -> Result<()> {
        let mut config = self.load_config();
        config
            .builds
            .insert(build.id().to_owned(), version.to_owned());
        if build == Build::Hydra {
            config.installed_version = Some(version.to_owned());
        }
        self.save_config(&config)
    }

    pub fn ensure_runtime_dir(&self) -> Result<()> {
        std::fs::create_dir_all(self.runtime_dir())
            .with_context(|| format!("creating {}", self.runtime_dir().display()))
    }

    /// Older launcher builds saved `VICTORY_KBM_GTA=0` before the GTA-style
    /// pad existed. That saved value overrides the launcher profile and leaves
    /// mouse look and the menu's F5 cursor toggle dead. Repair it once; after
    /// this the player's own menu choice is authoritative again.
    pub fn migrate_keyboard_pad(&self) -> Result<()> {
        let mut config = self.load_config();
        if config.keyboard_pad_migrated {
            return Ok(());
        }
        let path = self.hydra_settings_path();
        if let Ok(text) = std::fs::read_to_string(&path) {
            let mut changed = false;
            let mut lines = Vec::new();
            for line in text.lines() {
                if line.trim() == "VICTORY_KBM_GTA=0" {
                    lines.push("VICTORY_KBM_GTA=1".to_owned());
                    changed = true;
                } else {
                    lines.push(line.to_owned());
                }
            }
            if changed {
                std::fs::write(&path, lines.join("\r\n") + "\r\n").with_context(|| {
                    format!("repairing the keyboard-pad setting in {}", path.display())
                })?;
            }
        }
        config.keyboard_pad_migrated = true;
        self.save_config(&config)
    }

    /// Writes the config the runtime reads from its working directory.
    pub fn write_victory_toml(&self, game_dir: &Path) -> Result<()> {
        #[derive(Serialize)]
        struct RuntimeConfig {
            paths: RuntimePaths,
        }
        #[derive(Serialize)]
        struct RuntimePaths {
            game_dir: String,
        }

        self.ensure_runtime_dir()?;
        let config = RuntimeConfig {
            paths: RuntimePaths {
                game_dir: game_dir.to_string_lossy().into_owned(),
            },
        };
        let text = toml::to_string(&config).context("encoding victory.toml")?;
        let path = self.runtime_dir().join("victory.toml");
        std::fs::write(&path, text).with_context(|| format!("writing {}", path.display()))
    }
}

/// Whether a profile is complete enough for the title to see it: a story save
/// and a non-empty `storage`. Copying only `saves` is the exact failure Larp's
/// docs warn about, so it must stay repairable rather than count as played.
pub(crate) fn complete_profile(root: &Path) -> bool {
    has_story_save(root) && has_files(&root.join("storage"))
}

/// The first save container whose newest version was never committed, if any.
/// A crash during a save leaves `vN` without `manifest`; merging such a
/// profile would silently drop that container, so an explicit load refuses it
/// and asks for a fresh export instead.
/// Whether the newest version of a save container was committed. Folders that
/// are not save containers count as complete, so this is safe to ask about any
/// directory.
pub(crate) fn container_complete(dir: &Path) -> bool {
    !is_save_container(dir) || save_container_complete(dir)
}

/// The first save container whose newest version was never committed, if any.
/// A crash during a save leaves `vN` without `manifest`; merging such a
/// profile would silently drop that container, so an explicit load refuses it
/// and asks for a fresh export instead.
pub(crate) fn uncommitted_container(profile: &Path) -> Option<String> {
    fn walk(dir: &Path) -> Option<String> {
        let entries = std::fs::read_dir(dir).ok()?;
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            if is_save_container(&path) && !save_container_complete(&path) {
                return Some(entry.file_name().to_string_lossy().into_owned());
            }
            if let Some(found) = walk(&path) {
                return Some(found);
            }
        }
        None
    }
    walk(&profile.join("saves"))
}

/// A short "Story v12 / Player v242" line for the save library and the SAVES
/// window. Versions are per container, so each one is reported separately.
pub(crate) fn save_progress_summary(profile: &Path) -> Option<String> {
    fn walk(dir: &Path, story: &mut u64, player: &mut u64, other: &mut u64) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            let name = entry.file_name();
            let name = name.to_string_lossy();
            let Some(version) = name.strip_prefix('v').and_then(|v| v.parse::<u64>().ok()) else {
                walk(&path, story, player, other);
                continue;
            };
            let container = path
                .parent()
                .and_then(|parent| parent.file_name())
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default();
            if container.starts_with("SARC0000") || container.starts_with("SARC0001") {
                *story = (*story).max(version);
            } else if container.starts_with("Player") {
                *player = (*player).max(version);
            } else {
                *other = (*other).max(version);
            }
        }
    }
    let (mut story, mut player, mut other) = (0, 0, 0);
    walk(&profile.join("saves"), &mut story, &mut player, &mut other);
    let mut parts = Vec::new();
    if story > 0 {
        parts.push(format!("Story v{story}"));
    }
    if player > 0 {
        parts.push(format!("Player v{player}"));
    }
    if parts.is_empty() && other > 0 {
        parts.push(format!("Data v{other}"));
    }
    (!parts.is_empty()).then(|| parts.join("  /  "))
}

/// Whether a profile has story progress. Larp's fresh profile creates the
/// `SARC0015` and settings containers; a story save adds `SARC0000` /
/// `SARC0001`. This tells a new game apart from a played one without relying
/// on timestamps.
fn has_story_save(root: &Path) -> bool {
    fn walk(dir: &Path) -> bool {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return false;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if (name.starts_with("SARC0000~") || name.starts_with("SARC0001~"))
                && save_container_complete(&path)
            {
                return true;
            }
            if walk(&path) {
                return true;
            }
        }
        false
    }
    walk(&root.join("saves"))
}

/// Whether a folder contains at least one file anywhere below it.
fn has_files(dir: &Path) -> bool {
    fn walk(dir: &Path) -> bool {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return false;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                if walk(&path) {
                    return true;
                }
            } else if path.is_file() {
                return true;
            }
        }
        false
    }
    walk(dir)
}

/// Copies a save tree, creating the destination. Used for `saves` and
/// `storage`, which must arrive together for Larp to see a profile.
fn copy_tree(from: &Path, to: &Path) -> Result<()> {
    if !from.is_dir() {
        return Ok(());
    }
    std::fs::create_dir_all(to).with_context(|| format!("creating {}", to.display()))?;
    for entry in std::fs::read_dir(from).with_context(|| format!("reading {}", from.display()))? {
        let entry = entry?;
        let path = entry.path();
        let target = to.join(entry.file_name());
        if path.is_dir() {
            copy_tree(&path, &target)?;
        } else if path.is_file() {
            std::fs::copy(&path, &target).with_context(|| format!("copying {}", path.display()))?;
        }
    }
    Ok(())
}

/// Copies one profile into another: `saves`, `storage` and Larp's
/// `settings.ini`. Save containers are replaced whole so the title never sees
/// two versions of the same object after a merge.
fn merge_profile(from: &Path, to: &Path) -> Result<()> {
    merge_tree(&from.join("saves"), &to.join("saves"))?;
    merge_tree(&from.join("storage"), &to.join("storage"))?;
    let settings = from.join("settings.ini");
    if settings.is_file() {
        std::fs::copy(&settings, to.join("settings.ini"))
            .with_context(|| format!("copying {}", settings.display()))?;
    }
    Ok(())
}

fn merge_tree(from: &Path, to: &Path) -> Result<()> {
    if !from.is_dir() {
        return Ok(());
    }
    std::fs::create_dir_all(to).with_context(|| format!("creating {}", to.display()))?;
    for entry in std::fs::read_dir(from).with_context(|| format!("reading {}", from.display()))? {
        let entry = entry?;
        let path = entry.path();
        let target = to.join(entry.file_name());
        if path.is_dir() {
            if is_save_container(&path) {
                // A crash can leave the newest version half written. Never let
                // it replace a good copy: keep the destination's version.
                if !save_container_complete(&path) {
                    continue;
                }
                let _ = std::fs::remove_dir_all(&target);
                copy_tree(&path, &target)?;
            } else {
                merge_tree(&path, &target)?;
            }
        } else if path.is_file() {
            std::fs::copy(&path, &target)
                .with_context(|| format!("copying {}", path.display()))?;
        }
    }
    Ok(())
}

/// Whether the newest version of a container was committed. The runtime
/// writes `manifest` last, so a version without it is a crash leftover.
fn save_container_complete(dir: &Path) -> bool {
    let mut newest: Option<(u64, PathBuf)> = None;
    let Ok(entries) = std::fs::read_dir(dir) else {
        return false;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        let Some(version) = name.strip_prefix('v').and_then(|value| value.parse().ok()) else {
            continue;
        };
        let path = entry.path();
        if path.is_dir() && newest.as_ref().is_none_or(|(newest, _)| version > *newest) {
            newest = Some((version, path));
        }
    }
    newest.is_some_and(|(_, version)| version.join("manifest").is_file())
}

/// A save container is a folder whose children are `v<number>` save versions.
fn is_save_container(dir: &Path) -> bool {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return false;
    };
    entries.flatten().any(|entry| {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        entry.path().is_dir()
            && name.strip_prefix('v').is_some_and(|version| {
                !version.is_empty() && version.bytes().all(|byte| byte.is_ascii_digit())
            })
    })
}

/// How recently a profile was played: the newest file under its `saves` tree,
/// with the highest container version as a tie-break. `temp` and crash dumps
/// are deliberately excluded, so a stale profile cannot look newest.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct SaveProgress {
    newest: SystemTime,
    version: u64,
}

fn save_progress(profile: &Path) -> SaveProgress {
    fn walk(dir: &Path, newest: &mut SystemTime, version: &mut u64) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if path.is_dir() {
                if let Some(found) = name.strip_prefix('v').and_then(|v| v.parse::<u64>().ok()) {
                    *version = (*version).max(found);
                }
                walk(&path, newest, version);
            } else if let Ok(modified) = entry.metadata().and_then(|meta| meta.modified()) {
                *newest = (*newest).max(modified);
            }
        }
    }
    let mut newest = SystemTime::UNIX_EPOCH;
    let mut version = 0;
    walk(&profile.join("saves"), &mut newest, &mut version);
    SaveProgress { newest, version }
}

/// Whether two save folders are the same, following the `victory` junction.
fn same_path(a: &Path, b: &Path) -> bool {
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    }
}

fn save_fingerprint(label: &str, progress: SaveProgress) -> String {
    let seconds = progress
        .newest
        .duration_since(SystemTime::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .unwrap_or(0);
    format!("{label}|{seconds}|{}", progress.version)
}

pub(crate) fn unix_seconds() -> u64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .unwrap_or(0)
}

/// Whether `dir` is a complete Larp package, not a bare exe or a half-written
/// extraction. The launcher and the installer both use this one definition.
pub(crate) fn larp_package_complete_at(dir: &Path) -> bool {
    let bin = dir.join("bin");
    is_pe_file(&bin.join("larp.exe"))
        && dir.join("options.ini").is_file()
        && bin.join("shader-replace").is_dir()
        && bin.join("dlss").is_dir()
        && bin.join("fsr").is_dir()
        && bin.join("D3D12").join(D3D12_DLL).is_file()
}

fn is_pe_file(path: &Path) -> bool {
    use std::io::Read as _;
    let Ok(mut file) = std::fs::File::open(path) else {
        return false;
    };
    let mut magic = [0u8; 2];
    file.read_exact(&mut magic).is_ok() && &magic == b"MZ"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_round_trips_without_extra_fields() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::at(dir.path());
        paths.save_game_dir(Path::new(r"D:\Games\My Dump")).unwrap();
        paths.set_installed_version(Build::Hydra, "v0.1.0").unwrap();
        let parsed = paths.load_config();
        assert_eq!(
            parsed.game_dir.as_deref(),
            Some(Path::new(r"D:\Games\My Dump"))
        );
        assert_eq!(parsed.installed_version.as_deref(), Some("v0.1.0"));
        assert_eq!(
            paths.installed_version_for(Build::Hydra).as_deref(),
            Some("v0.1.0")
        );
        assert!(!parsed.keyboard_pad_migrated);
    }

    #[test]
    fn hotkeys_default_and_round_trip_through_the_config() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::at(dir.path());
        assert_eq!(paths.hotkeys(), Hotkeys::default());

        let keys = Hotkeys {
            god: "G".to_owned(),
            noclip: String::new(),
            waypoint: "PageUp".to_owned(),
            ..Hotkeys::default()
        };
        paths.save_hotkeys(&keys).unwrap();
        assert_eq!(paths.hotkeys(), keys);
        assert_eq!(
            paths.load_config().hotkeys.env_pairs(),
            [
                ("VICTORY_KEY_GOD", "71".to_owned()),
                ("VICTORY_KEY_NOCLIP", "0".to_owned()),
                ("VICTORY_KEY_NOCLIP_UP", "32".to_owned()),
                ("VICTORY_KEY_NOCLIP_DOWN", "16".to_owned()),
                ("VICTORY_KEY_WAYPOINT", "33".to_owned()),
                ("VICTORY_KEY_VEHICLE", "115".to_owned()),
                ("VICTORY_KEY_BOOST", "0".to_owned()),
                ("VICTORY_KEY_FLIP", "0".to_owned()),
                ("VICTORY_KEY_HEAL", "0".to_owned()),
                ("VICTORY_KEY_WANTED", "0".to_owned()),
                ("VICTORY_KEY_FPS", "118".to_owned()),
            ]
        );
    }

    #[test]
    fn an_old_config_gets_the_new_keys_as_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::at(dir.path());
        std::fs::write(
            paths.config_path(),
            "[hotkeys]\ngod = \"G\"\nnoclip = \"F6\"\nwaypoint = \"F12\"\n",
        )
        .unwrap();
        let keys = paths.hotkeys();
        assert_eq!(keys.god, "G");
        assert_eq!(keys.vehicle, "F4");
        assert_eq!(keys.fps, "F7");
        assert_eq!(keys.boost, "");
    }

    #[test]
    fn key_names_map_to_windows_virtual_keys() {
        assert_eq!(windows_key_code("F6"), 0x75);
        assert_eq!(windows_key_code("f6"), 0x75);
        assert_eq!(windows_key_code("PageUp"), 0x21);
        assert_eq!(windows_key_code("Shift"), 0x10);
        assert_eq!(windows_key_code(""), 0);
        assert_eq!(windows_key_code("F13"), 0);
    }

    #[test]
    fn builds_keep_their_own_installed_version() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::at(dir.path());
        paths
            .set_installed_version(Build::Hydra, "v0.4.8.5")
            .unwrap();
        paths
            .set_installed_version(Build::Drumroll, "v0.4.8.7")
            .unwrap();
        assert_eq!(
            paths.installed_version_for(Build::Hydra).as_deref(),
            Some("v0.4.8.5")
        );
        assert_eq!(paths.installed_version_for(Build::Nvidia), None);
    }

    #[test]
    fn an_old_darner_date_tag_is_replaced_by_the_release() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::at(dir.path());
        paths
            .set_installed_version(Build::Darner, "v2026.12.03.02")
            .unwrap();
        assert_eq!(paths.installed_version_for(Build::Darner), None);
        paths
            .set_installed_version(Build::Darner, "v0.5.0")
            .unwrap();
        assert_eq!(
            paths.installed_version_for(Build::Darner).as_deref(),
            Some("v0.5.0")
        );
    }

    #[test]
    fn stale_keyboard_pad_is_repaired_once() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::at(dir.path());
        paths.ensure_runtime_dir().unwrap();
        std::fs::write(
            paths.hydra_settings_path(),
            "# saved\r\nVICTORY_KBM_GTA=0\r\nVICTORY_MOUSE_SENS=0.5\r\n",
        )
        .unwrap();

        paths.migrate_keyboard_pad().unwrap();
        let text = std::fs::read_to_string(paths.hydra_settings_path()).unwrap();
        assert!(text.contains("VICTORY_KBM_GTA=1"));
        assert!(text.contains("VICTORY_MOUSE_SENS=0.5"));
        assert!(paths.load_config().keyboard_pad_migrated);

        // A later explicit OFF choice must survive a second launch.
        std::fs::write(paths.hydra_settings_path(), "VICTORY_KBM_GTA=0\r\n").unwrap();
        paths.migrate_keyboard_pad().unwrap();
        let text = std::fs::read_to_string(paths.hydra_settings_path()).unwrap();
        assert!(text.contains("VICTORY_KBM_GTA=0"));
    }

    #[test]
    fn every_build_keeps_its_own_settings_file() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::at(dir.path());
        let profile = [("VICTORY_MENU_OUTPUT", "3840x2160")];
        paths
            .seed_build_settings(Build::Drumroll, &profile)
            .unwrap();
        paths.seed_build_settings(Build::Nvidia, &profile).unwrap();
        paths.seed_build_settings(Build::Darner, &profile).unwrap();
        paths.seed_build_settings(Build::Larp, &profile).unwrap();

        let drumroll = paths.build_settings_path(Build::Drumroll);
        let nvidia = paths.build_settings_path(Build::Nvidia);
        assert_ne!(drumroll, nvidia);
        assert!(drumroll.is_file());
        assert!(nvidia.is_file());
        assert!(
            std::fs::read_to_string(&drumroll)
                .unwrap()
                .contains("VICTORY_MENU_OUTPUT=3840x2160")
        );
        // Darner owns its %LOCALAPPDATA%\darner settings; the launcher must
        // not write a Victory settings file for it.
        assert!(!paths.build_settings_path(Build::Darner).is_file());
        assert!(!paths.build_settings_path(Build::Larp).is_file());
    }

    #[test]
    fn larp_uses_its_package_binary() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::at(dir.path());
        assert_eq!(
            paths.build_exe(Build::Larp),
            dir.path().join("runtime/builds/larp/bin/larp.exe")
        );
        assert!(!paths.build_ready(Build::Larp));
    }

    #[test]
    fn runtime_config_has_the_shape_victory_reads() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::at(dir.path());
        paths
            .write_victory_toml(Path::new(r"D:\Games\My Dump"))
            .unwrap();
        let text = std::fs::read_to_string(paths.runtime_dir().join("victory.toml")).unwrap();
        let value: toml::Value = toml::from_str(&text).unwrap();
        assert_eq!(
            value["paths"]["game_dir"].as_str(),
            Some(r"D:\Games\My Dump")
        );
        assert!(!text.as_bytes().starts_with(&[0xEF, 0xBB, 0xBF]));
    }

    #[test]
    fn game_folder_requires_the_executable() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::at(dir.path());
        assert!(!Paths::is_game_dir(dir.path()));
        std::fs::write(dir.path().join(GAME_EXE), b"fixture").unwrap();
        assert!(Paths::is_game_dir(dir.path()));
        paths.save_game_dir(dir.path()).unwrap();
        assert_eq!(paths.configured_game_dir().as_deref(), Some(dir.path()));
        assert!(Paths::is_game_dir(dir.path()));
    }

    fn write_file(root: &Path, relative: &str, body: &[u8]) {
        let path = root.join(relative);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, body).unwrap();
    }

    /// Writes one committed save version; the runtime writes `manifest` last.
    fn write_save(profile: &Path, container: &str, version: u32, body: &[u8]) {
        let dir = profile.join(format!("saves/acct/{container}"));
        write_file(&dir, &format!("v{version}/0"), body);
        write_file(&dir, &format!("v{version}/manifest"), b"manifest");
    }

    fn larp_source(root: &Path) -> PathBuf {
        root.join("larp/data")
    }

    #[test]
    fn the_newer_larp_profile_becomes_the_shared_save() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::at_with_saves(
            dir.path().join("home"),
            [("Larp".to_owned(), larp_source(dir.path()))],
        );
        let shared = paths.save_root();
        write_save(&shared, "SARC0000~x", 8, b"darner story");
        // A save object Larp does not have must survive the merge.
        write_save(&shared, "SARC0001~keep", 2, b"second object");
        write_file(&shared, "storage/settings/settings.xml", b"<darner/>");

        let source = dir.path().join("larp/data/7952987A");
        write_save(&source, "SARC0000~x", 9, b"larp story");
        write_save(&source, "Player~p", 241, b"player");
        write_file(&source, "storage/settings/settings.xml", b"<larp/>");
        write_file(&source, "settings.ini", b"larp settings");

        assert_eq!(
            paths.adopt_shared_saves().unwrap().as_deref(),
            Some("Larp")
        );
        assert_eq!(
            std::fs::read(shared.join("saves/acct/SARC0000~x/v9/0")).unwrap(),
            b"larp story",
            "Larp's newer progress is now the shared save"
        );
        assert!(
            !shared.join("saves/acct/SARC0000~x/v8").exists(),
            "one container keeps one version, not both builds' versions"
        );
        assert_eq!(
            std::fs::read(shared.join("saves/acct/SARC0001~keep/v2/0")).unwrap(),
            b"second object",
            "a container only the shared save has is kept"
        );
        assert_eq!(
            std::fs::read(shared.join("storage/settings/settings.xml")).unwrap(),
            b"<larp/>"
        );
        assert_eq!(
            std::fs::read(shared.join("settings.ini")).unwrap(),
            b"larp settings"
        );

        // The replaced profile is kept beside the shared one.
        let backup = std::fs::read_dir(shared.parent().unwrap())
            .unwrap()
            .filter_map(|entry| entry.ok())
            .find(|entry| {
                entry
                    .file_name()
                    .to_string_lossy()
                    .starts_with("7952987A.before-merge-")
            })
            .expect("a backup of the replaced save");
        assert!(backup.path().join("saves/acct/SARC0000~x/v8/0").is_file());

        assert_eq!(paths.adopt_shared_saves().unwrap(), None, "only once");
    }

    #[test]
    fn a_newer_shared_save_is_not_replaced_by_an_old_larp_copy() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("larp/data/7952987A");
        write_save(&source, "SARC0000~x", 3, b"old larp story");
        write_file(&source, "storage/settings/settings.xml", b"<larp/>");

        let paths = Paths::at_with_saves(
            dir.path().join("home"),
            [("Larp".to_owned(), larp_source(dir.path()))],
        );
        let shared = paths.save_root();
        write_save(&shared, "SARC0000~x", 10, b"darner story");
        write_file(&shared, "storage/settings/settings.xml", b"<darner/>");

        assert_eq!(paths.adopt_shared_saves().unwrap(), None);
        assert_eq!(
            std::fs::read(shared.join("saves/acct/SARC0000~x/v10/0")).unwrap(),
            b"darner story",
            "the save the player used last is never replaced by an old copy"
        );
        assert!(
            std::fs::read_dir(shared.parent().unwrap())
                .unwrap()
                .filter_map(|entry| entry.ok())
                .all(|entry| !entry.file_name().to_string_lossy().contains("before-merge")),
            "nothing was merged, so no backup was made"
        );
    }

    #[test]
    fn an_empty_shared_story_container_is_repaired() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("larp/data/7952987A");
        write_save(&source, "SARC0000~x", 8, b"larp story");
        write_file(&source, "storage/settings/settings.xml", b"<larp/>");

        let paths = Paths::at_with_saves(
            dir.path().join("home"),
            [("Larp".to_owned(), larp_source(dir.path()))],
        );
        let shared = paths.save_root();
        // A container directory with no committed version is not a story save;
        // the title would still read it as an empty profile.
        std::fs::create_dir_all(shared.join("saves/acct/SARC0000~x/v1")).unwrap();
        write_file(&shared, "storage/settings/settings.xml", b"<shared/>");

        assert_eq!(paths.adopt_shared_saves().unwrap().as_deref(), Some("Larp"));
        assert_eq!(
            std::fs::read(shared.join("saves/acct/SARC0000~x/v8/0")).unwrap(),
            b"larp story"
        );
        assert_eq!(
            std::fs::read(shared.join("storage/settings/settings.xml")).unwrap(),
            b"<larp/>",
            "the complete source storage replaces the empty shared one"
        );
    }

    #[test]
    fn a_source_without_storage_is_not_adopted() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("larp/data/7952987A");
        // The exact broken state Larp's docs warn about: saves without
        // storage. It must not be treated as a played profile.
        write_save(&source, "SARC0000~x", 1, b"half copy");

        let paths = Paths::at_with_saves(
            dir.path().join("home"),
            [("Larp".to_owned(), larp_source(dir.path()))],
        );
        assert_eq!(paths.adopt_shared_saves().unwrap(), None);
        assert!(!paths.save_root().exists());
    }

    #[test]
    fn a_half_written_newest_version_cannot_replace_a_good_save() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("larp/data/7952987A");
        write_save(&source, "SARC0000~x", 9, b"committed");
        // A crash before the manifest was written leaves a version the runtime
        // cannot read; it must not make the whole container look newest.
        write_file(
            &source,
            "saves/acct/SARC0000~x/v10/0",
            b"half written",
        );
        write_file(&source, "storage/settings/settings.xml", b"<larp/>");

        let paths = Paths::at_with_saves(
            dir.path().join("home"),
            [("Larp".to_owned(), larp_source(dir.path()))],
        );
        let shared = paths.save_root();
        write_save(&shared, "SARC0000~x", 8, b"good shared");
        write_file(&shared, "storage/settings/settings.xml", b"<shared/>");

        assert_eq!(paths.adopt_shared_saves().unwrap(), None);
        assert_eq!(
            std::fs::read(shared.join("saves/acct/SARC0000~x/v8/0")).unwrap(),
            b"good shared",
            "a half-written version never hides the good save"
        );
        assert!(!shared.join("saves/acct/SARC0000~x/v10").exists());
    }

    #[test]
    fn a_deleted_shared_save_is_not_refilled_by_the_same_copy() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::at_with_saves(
            dir.path().join("home"),
            [("Larp".to_owned(), larp_source(dir.path()))],
        );
        let source = dir.path().join("larp/data/7952987A");
        write_save(&source, "SARC0000~x", 9, b"larp story");
        write_file(&source, "storage/settings/settings.xml", b"<larp/>");

        assert_eq!(paths.adopt_shared_saves().unwrap().as_deref(), Some("Larp"));
        std::fs::remove_dir_all(paths.save_root()).unwrap();
        assert_eq!(
            paths.adopt_shared_saves().unwrap(),
            None,
            "deleting the shared save does not resurrect the copy already merged"
        );
        assert!(!paths.save_root().exists());
    }

    #[test]
    fn an_advanced_source_is_adopted_again() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::at_with_saves(
            dir.path().join("home"),
            [("Larp".to_owned(), larp_source(dir.path()))],
        );
        let source = dir.path().join("larp/data/7952987A");
        write_save(&source, "SARC0000~x", 9, b"larp story");
        write_file(&source, "storage/settings/settings.xml", b"<larp/>");
        assert_eq!(paths.adopt_shared_saves().unwrap().as_deref(), Some("Larp"));

        std::fs::remove_dir_all(paths.save_root()).unwrap();
        write_save(&source, "SARC0000~x", 10, b"newer larp story");
        assert_eq!(paths.adopt_shared_saves().unwrap().as_deref(), Some("Larp"));
        assert_eq!(
            std::fs::read(paths.save_root().join("saves/acct/SARC0000~x/v10/0")).unwrap(),
            b"newer larp story"
        );
    }

    #[test]
    fn a_legacy_victory_folder_is_adopted_too() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("victory/data/7952987A");
        write_save(&source, "SARC0001~x", 4, b"hydra story");
        write_file(&source, "storage/GA411_1", b"blob");

        let paths = Paths::at_with_saves(
            dir.path().join("home"),
            [("VIctory".to_owned(), dir.path().join("victory/data"))],
        );
        assert_eq!(
            paths.adopt_shared_saves().unwrap().as_deref(),
            Some("VIctory")
        );
        assert_eq!(
            std::fs::read(paths.save_root().join("saves/acct/SARC0001~x/v4/0")).unwrap(),
            b"hydra story"
        );
        assert!(paths.save_root().join("storage/GA411_1").is_file());
    }

    #[test]
    fn an_explicit_library_load_beats_an_older_legacy_profile() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::at_with_saves(
            dir.path().join("home"),
            [("Larp".to_owned(), larp_source(dir.path()))],
        );
        let source = dir.path().join("larp/data/7952987A");
        write_save(&source, "SARC0000~x", 9, b"legacy story");
        write_file(&source, "storage/settings/settings.xml", b"<larp/>");
        let past = std::time::SystemTime::now() - std::time::Duration::from_secs(120);
        for relative in ["v9/0", "v9/manifest"] {
            let file = std::fs::File::options()
                .write(true)
                .open(source.join("saves/acct/SARC0000~x").join(relative))
                .unwrap();
            file.set_modified(past).unwrap();
        }

        // A save the player chose in the library, with its copied old mtimes.
        let shared = paths.save_root();
        write_save(&shared, "SARC0000~x", 40, b"chosen story");
        write_file(&shared, "storage/settings/settings.xml", b"<chosen/>");
        paths.note_library_load();

        assert_eq!(paths.adopt_shared_saves().unwrap(), None);
        assert_eq!(
            std::fs::read(shared.join("saves/acct/SARC0000~x/v40/0")).unwrap(),
            b"chosen story",
            "the save the player explicitly loaded is not replaced"
        );
        assert!(!shared.join("saves/acct/SARC0000~x/v9").exists());

        // Playing that build again makes its copy newer than the load, so it
        // is merged as usual.
        std::fs::File::options()
            .write(true)
            .open(source.join("saves/acct/SARC0000~x/v9/0"))
            .unwrap()
            .set_modified(std::time::SystemTime::now())
            .unwrap();
        assert_eq!(paths.adopt_shared_saves().unwrap().as_deref(), Some("Larp"));
        assert_eq!(
            std::fs::read(shared.join("saves/acct/SARC0000~x/v9/0")).unwrap(),
            b"legacy story"
        );
    }

    #[test]
    fn two_loads_in_a_row_keep_two_backups() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::at(dir.path());
        let first = dir.path().join("first");
        write_save(&first, "SARC0000~x", 4, b"first");
        write_file(&first, "storage/settings/settings.xml", b"<first/>");
        let second = dir.path().join("second");
        write_save(&second, "SARC0000~x", 8, b"second");
        write_file(&second, "storage/settings/settings.xml", b"<second/>");

        paths.merge_into_shared(&first, "load").unwrap();
        let a = paths.merge_into_shared(&second, "load").unwrap().unwrap();
        let b = paths.merge_into_shared(&first, "load").unwrap().unwrap();
        assert_ne!(a, b, "each load keeps its own backup folder");
        assert!(a.join("saves/acct/SARC0000~x/v4/0").is_file());
        assert!(b.join("saves/acct/SARC0000~x/v8/0").is_file());
    }

    #[test]
    fn the_shared_save_folder_is_the_one_every_build_uses() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::at(dir.path());
        assert_eq!(paths.save_data_root(), paths.root.join("data").as_path());
        assert_eq!(paths.save_root(), paths.root.join("data/7952987A"));
        assert_eq!(
            paths.larp_package_data(),
            paths.build_dir(Build::Larp).join("data")
        );
    }
}
