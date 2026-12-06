//! Where the launcher keeps itself and the runtime it installs.
//!
//! Everything lives under `%LOCALAPPDATA%\LeonidaBuns`, so a normal user never
//! needs administrator rights. `LEONIDA_BUNS_HOME` is a test/portable override.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};

use crate::builds::Build;

pub const GAME_EXE: &str = "game_scarlett_master.exe";
pub const D3D12_DLL: &str = "D3D12Core.dll";
/// The title folder Larp uses for its saves and storage.
pub const LARP_SAVE_TITLE: &str = "7952987A";

#[derive(Debug, Clone)]
pub struct Paths {
    pub root: PathBuf,
    /// Darner and VIctory profiles Larp may import on its first run. Empty for
    /// tests and explicit roots, so a test never reads the real %LOCALAPPDATA%.
    larp_save_sources: Vec<(String, PathBuf)>,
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
    /// Set after Larp has received the player's Darner/VIctory profile, or
    /// after it was found to have played one of its own. A failed import
    /// leaves this false so the next launch tries again.
    #[serde(default)]
    pub larp_saves_imported: bool,
}

impl Paths {
    /// Uses `LEONIDA_BUNS_HOME` when set (tests and portable installs), else
    /// `%LOCALAPPDATA%\LeonidaBuns`.
    pub fn discover() -> Self {
        if let Some(root) = std::env::var_os("LEONIDA_BUNS_HOME").filter(|v| !v.is_empty()) {
            return Self {
                root: PathBuf::from(root),
                larp_save_sources: Vec::new(),
            };
        }
        let base = std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        // Darner's folder is also what Hydra/VIctory use (the `victory` name
        // links to it on the installed launcher). Both are offered so a player
        // who kept the old folder still gets their profile. The import
        // de-duplicates a symlinked pair.
        let larp_save_sources = [("Darner", "darner"), ("VIctory", "victory")]
            .into_iter()
            .map(|(label, folder)| {
                (
                    label.to_owned(),
                    base.join(folder).join("data").join(LARP_SAVE_TITLE),
                )
            })
            .filter(|(_, path)| path.is_dir())
            .collect();
        Self {
            root: base.join("LeonidaBuns"),
            larp_save_sources,
        }
    }

    #[cfg(test)]
    pub fn at(root: impl Into<PathBuf>) -> Self {
        Self {
            root: root.into(),
            larp_save_sources: Vec::new(),
        }
    }

    #[cfg(test)]
    pub fn at_with_saves(
        root: impl Into<PathBuf>,
        sources: impl IntoIterator<Item = (String, PathBuf)>,
    ) -> Self {
        Self {
            root: root.into(),
            larp_save_sources: sources.into_iter().collect(),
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

    /// Larp keeps its profile inside its own package, unlike Darner and
    /// VIctory, which share `%LOCALAPPDATA%`. This is the folder it reads.
    pub fn larp_save_root(&self) -> PathBuf {
        self.build_dir(Build::Larp)
            .join("data")
            .join(LARP_SAVE_TITLE)
    }

    /// Gives Larp the player's existing Darner/VIctory profile the first time
    /// it runs. Larp starts a new game unless both `saves` and `storage` are
    /// present, so the import copies both. A Larp profile that already has a
    /// story save is never replaced; a fresh one is kept beside the imported
    /// files as `7952987A.before-import-<time>`.
    ///
    /// Returns the source name when something was imported.
    pub fn import_larp_saves(&self) -> Result<Option<String>> {
        if self.larp_save_sources.is_empty() {
            return Ok(None);
        }
        let mut config = self.load_config();
        if config.larp_saves_imported {
            return Ok(None);
        }
        let dest = self.larp_save_root();
        if complete_profile(&dest) {
            // Larp has a played profile of its own: leave it alone for good.
            config.larp_saves_imported = true;
            self.save_config(&config)?;
            self.note_larp_saves(
                "Larp already has its own played profile; the Darner/VIctory save was left alone.",
            );
            return Ok(None);
        }
        let Some((label, source)) = self.pick_larp_save_source() else {
            self.note_larp_saves(
                "No Darner/VIctory profile with both a story save and storage was found.",
            );
            return Ok(None);
        };
        let backup = dest.with_file_name(format!(
            "{LARP_SAVE_TITLE}.before-import-{}",
            unix_seconds()
        ));
        let had_larp_profile = dest.exists();
        if had_larp_profile {
            if let Err(error) = std::fs::rename(&dest, &backup) {
                self.note_larp_saves(&format!(
                    "Could not move the current Larp profile aside: {error:#}"
                ));
                return Err(error).with_context(|| {
                    format!("keeping the current Larp profile at {}", backup.display())
                });
            }
        }
        let newest_before = newest_file(&source.join("saves"));
        let imported = (|| -> Result<()> {
            std::fs::create_dir_all(&dest)
                .with_context(|| format!("creating {}", dest.display()))?;
            // Larp's own settings live beside the profile and are not part of
            // the Darner/VIctory save; keep the ones this install already had.
            let settings = backup.join("settings.ini");
            if had_larp_profile && settings.is_file() {
                std::fs::copy(&settings, dest.join("settings.ini"))
                    .with_context(|| format!("preserving {}", settings.display()))?;
            }
            for name in ["saves", "storage"] {
                copy_tree(&source.join(name), &dest.join(name))
                    .with_context(|| format!("importing {name} from {label}"))?;
            }
            // A save-only folder (or one the game was still writing) must not
            // be marked as a successful import: Larp would show a new game.
            if !complete_profile(&dest) {
                bail!("the imported {label} profile is incomplete");
            }
            if newest_file(&source.join("saves")) != newest_before {
                bail!("the {label} save changed during the import; close the game and try again");
            }
            Ok(())
        })();
        if let Err(error) = imported {
            // Put Larp's own folder back rather than leave a half copy.
            let _ = std::fs::remove_dir_all(&dest);
            if had_larp_profile {
                let _ = std::fs::rename(&backup, &dest);
            }
            self.note_larp_saves(&format!(
                "Could not import the {label} save: {error:#}"
            ));
            return Err(error);
        }
        config.larp_saves_imported = true;
        self.save_config(&config)?;
        self.note_larp_saves(&format!(
            "Imported the {label} profile from {}.\n",
            source.display()
        ));
        Ok(Some(label))
    }

    /// Writes the last import result beside the launcher config, so a failed
    /// import is not silent. Read by support and by the release notes.
    fn note_larp_saves(&self, message: &str) {
        let _ = std::fs::create_dir_all(&self.root);
        let _ = std::fs::write(self.root.join("larp-saves.txt"), message);
    }

    /// The newest Darner/VIctory profile that has a story save and storage.
    /// A `victory` link to `darner` is counted once.
    fn pick_larp_save_source(&self) -> Option<(String, PathBuf)> {
        let mut seen: Vec<PathBuf> = Vec::new();
        let mut best: Option<(SystemTime, String, PathBuf)> = None;
        for (label, source) in &self.larp_save_sources {
            if !complete_profile(source) {
                continue;
            }
            let key = std::fs::canonicalize(source).unwrap_or_else(|_| source.clone());
            if seen.contains(&key) {
                continue;
            }
            seen.push(key);
            // Only the save containers: a newer crash dump in `temp` must not
            // make a stale profile look like the one last played.
            let newest = newest_file(&source.join("saves"));
            if best.as_ref().is_none_or(|(time, _, _)| newest > *time) {
                best = Some((newest, label.clone(), source.clone()));
            }
        }
        best.map(|(_, label, source)| (label, source))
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

/// Whether a profile is complete enough for Larp to see it: a story save and
/// a non-empty `storage`. Copying only `saves` is the exact failure Larp's
/// docs warn about, so it must stay repairable rather than count as played.
fn complete_profile(root: &Path) -> bool {
    has_story_save(root) && has_files(&root.join("storage"))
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
                && has_files(&path)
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

/// The newest modification time under a profile, so the source the player
/// used most recently wins when Darner and VIctory are separate folders.
fn newest_file(root: &Path) -> SystemTime {
    fn walk(dir: &Path, newest: &mut SystemTime) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(&path, newest);
            } else if let Ok(modified) = entry.metadata().and_then(|meta| meta.modified()) {
                if modified > *newest {
                    *newest = modified;
                }
            }
        }
    }
    let mut newest = SystemTime::UNIX_EPOCH;
    walk(root, &mut newest);
    newest
}

fn unix_seconds() -> u64 {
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
    fn builds_keep_their_own_installed_version() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::at(dir.path());
        paths
            .set_installed_version(Build::Hydra, "v0.4.8.5")
            .unwrap();
        paths
            .set_installed_version(Build::Foxhound, "v0.4.8.7")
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
            .seed_build_settings(Build::Foxhound, &profile)
            .unwrap();
        paths.seed_build_settings(Build::Nvidia, &profile).unwrap();
        paths.seed_build_settings(Build::Darner, &profile).unwrap();
        paths.seed_build_settings(Build::Larp, &profile).unwrap();

        let foxhound = paths.build_settings_path(Build::Foxhound);
        let nvidia = paths.build_settings_path(Build::Nvidia);
        assert_ne!(foxhound, nvidia);
        assert!(foxhound.is_file());
        assert!(nvidia.is_file());
        assert!(
            std::fs::read_to_string(&foxhound)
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

    #[test]
    fn larp_imports_the_darner_profile_once_and_keeps_the_new_game() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("darner/data/7952987A");
        write_file(
            &source,
            "saves/0009000000000001/acct/SARC0000~x/v8/0",
            b"story",
        );
        write_file(
            &source,
            "saves/0009000000000001/acct/SARC0015~y/v2/0",
            b"profile",
        );
        write_file(&source, "storage/settings/settings.xml", b"<settings/>");

        let paths = Paths::at_with_saves(
            dir.path().join("home"),
            [("Darner".to_owned(), source.clone())],
        );
        let dest = paths.larp_save_root();
        write_file(&dest, "settings.ini", b"larp settings");
        write_file(
            &dest,
            "saves/0009000000000001/acct/SARC0015~y/v1/0",
            b"new game",
        );

        assert_eq!(
            paths.import_larp_saves().unwrap().as_deref(),
            Some("Darner")
        );
        assert_eq!(
            std::fs::read(dest.join("settings.ini")).unwrap(),
            b"larp settings",
            "Larp's own settings are kept beside the imported profile"
        );
        assert_eq!(
            std::fs::read(dest.join("saves/0009000000000001/acct/SARC0000~x/v8/0")).unwrap(),
            b"story"
        );
        assert!(dest.join("storage/settings/settings.xml").is_file());

        // The fresh Larp profile is kept beside the imported one.
        let backup = std::fs::read_dir(dest.parent().unwrap())
            .unwrap()
            .filter_map(|entry| entry.ok())
            .find(|entry| {
                entry
                    .file_name()
                    .to_string_lossy()
                    .starts_with("7952987A.before-import-")
            })
            .expect("a backup of the new-game profile");
        assert!(
            backup
                .path()
                .join("saves/0009000000000001/acct/SARC0015~y/v1/0")
                .is_file()
        );

        assert_eq!(paths.import_larp_saves().unwrap(), None, "only once");
        assert!(paths.load_config().larp_saves_imported);
    }

    #[test]
    fn larp_keeps_a_profile_it_has_played() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("darner/data/7952987A");
        write_file(
            &source,
            "saves/0009000000000001/acct/SARC0000~x/v8/0",
            b"darner story",
        );
        write_file(&source, "storage/settings/settings.xml", b"<darner/>");

        let paths = Paths::at_with_saves(dir.path().join("home"), [("Darner".to_owned(), source)]);
        let dest = paths.larp_save_root();
        write_file(
            &dest,
            "saves/0009000000000001/acct/SARC0000~x/v3/0",
            b"larp story",
        );
        write_file(&dest, "storage/settings/settings.xml", b"<larp/>");

        assert_eq!(paths.import_larp_saves().unwrap(), None);
        assert_eq!(
            std::fs::read(dest.join("saves/0009000000000001/acct/SARC0000~x/v3/0")).unwrap(),
            b"larp story",
            "a played Larp profile is never replaced"
        );
        assert_eq!(
            std::fs::read(dest.join("storage/settings/settings.xml")).unwrap(),
            b"<larp/>"
        );
        assert!(paths.load_config().larp_saves_imported);
    }

    #[test]
    fn larp_repairs_an_empty_story_container() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("darner/data/7952987A");
        write_file(
            &source,
            "saves/0009000000000001/acct/SARC0000~x/v8/0",
            b"darner story",
        );
        write_file(&source, "storage/settings/settings.xml", b"<darner/>");

        let paths = Paths::at_with_saves(
            dir.path().join("home"),
            [("Darner".to_owned(), source)],
        );
        let dest = paths.larp_save_root();
        // A container directory with no file is not a story save; Larp would
        // still read it as an empty profile.
        std::fs::create_dir_all(
            dest.join("saves/0009000000000001/acct/SARC0000~x/v1"),
        )
        .unwrap();
        write_file(&dest, "storage/settings/settings.xml", b"<larp/>");

        assert_eq!(paths.import_larp_saves().unwrap().as_deref(), Some("Darner"));
        assert_eq!(
            std::fs::read(dest.join("saves/0009000000000001/acct/SARC0000~x/v8/0"))
                .unwrap(),
            b"darner story"
        );
        assert_eq!(
            std::fs::read(dest.join("storage/settings/settings.xml")).unwrap(),
            b"<darner/>",
            "the complete source storage replaces the empty Larp one"
        );
    }

    #[test]
    fn larp_repairs_a_profile_that_only_has_saves() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("darner/data/7952987A");
        write_file(
            &source,
            "saves/0009000000000001/acct/SARC0000~x/v8/0",
            b"darner story",
        );
        write_file(&source, "storage/settings/settings.xml", b"<darner/>");

        let paths = Paths::at_with_saves(
            dir.path().join("home"),
            [("Darner".to_owned(), source)],
        );
        let dest = paths.larp_save_root();
        // The exact broken state Larp's docs warn about: saves without
        // storage. It must not be treated as a played profile.
        write_file(
            &dest,
            "saves/0009000000000001/acct/SARC0000~x/v1/0",
            b"half copy",
        );

        assert_eq!(paths.import_larp_saves().unwrap().as_deref(), Some("Darner"));
        assert_eq!(
            std::fs::read(dest.join("saves/0009000000000001/acct/SARC0000~x/v8/0"))
                .unwrap(),
            b"darner story"
        );
        assert!(dest.join("storage/settings/settings.xml").is_file());
        assert!(paths.load_config().larp_saves_imported);
    }

    #[test]
    fn larp_import_waits_for_a_source_profile() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::at_with_saves(
            dir.path().join("home"),
            [("Darner".to_owned(), dir.path().join("missing"))],
        );
        assert_eq!(paths.import_larp_saves().unwrap(), None);
        assert!(!paths.load_config().larp_saves_imported);
        assert!(!paths.larp_save_root().exists());
    }
}
