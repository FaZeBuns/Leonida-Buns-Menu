//! Where the launcher keeps itself and the runtime it installs.
//!
//! Everything lives under `%LOCALAPPDATA%\LeonidaBuns`, so a normal user never
//! needs administrator rights. `LEONIDA_BUNS_HOME` is a test/portable override.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::builds::Build;

pub const GAME_EXE: &str = "game_scarlett_master.exe";
pub const D3D12_DLL: &str = "D3D12Core.dll";

#[derive(Debug, Clone)]
pub struct Paths {
    pub root: PathBuf,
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
}

impl Paths {
    /// Uses `LEONIDA_BUNS_HOME` when set (tests and portable installs), else
    /// `%LOCALAPPDATA%\LeonidaBuns`.
    pub fn discover() -> Self {
        if let Some(root) = std::env::var_os("LEONIDA_BUNS_HOME").filter(|v| !v.is_empty()) {
            return Self {
                root: PathBuf::from(root),
            };
        }
        let base = std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        Self {
            root: base.join("LeonidaBuns"),
        }
    }

    #[cfg(test)]
    pub fn at(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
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
}
