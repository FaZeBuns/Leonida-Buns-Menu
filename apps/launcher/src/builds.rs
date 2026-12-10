//! The runtimes the launcher can install.

use serde::{Deserialize, Serialize};

/// A build with the Buns menu compiled in. Hydra is this project's own
/// runtime; the Victory forks are rebuilt with `victory-mods` and the Buns
/// overlay in place of their own in-game panel. Darner is tyr0nsur's
/// translator runtime with the same Buns overlay (F8; its own F1 menu and
/// `%LOCALAPPDATA%\darner` settings stay where they are). Larp is the
/// `larpcity/larp` fork of the same Victory layer; it ships as a
/// complete package (its own shader replacements, DLSS and FSR), so its
/// release asset is a zip rather than a single executable.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Build {
    /// `foxhound` is accepted as an alias so a config written before the
    /// runtime was removed still loads; the launcher then shows Hydra.
    #[default]
    #[serde(alias = "foxhound")]
    Hydra,
    Nvidia,
    Drumroll,
    Darner,
    Larp,
}

impl Build {
    pub const ALL: [Build; 5] = [
        Build::Hydra,
        Build::Nvidia,
        Build::Drumroll,
        Build::Darner,
        Build::Larp,
    ];

    /// Folder and config name.
    pub const fn id(self) -> &'static str {
        match self {
            Build::Hydra => "hydra",
            Build::Nvidia => "nvidia",
            Build::Drumroll => "drumroll",
            Build::Darner => "darner",
            Build::Larp => "larp",
        }
    }

    /// Name shown in the launcher.
    pub const fn label(self) -> &'static str {
        match self {
            Build::Hydra => "Victory-Hydra",
            Build::Nvidia => "VIctory-NVIDIA",
            Build::Drumroll => "VIctory-Drumroll",
            Build::Darner => "Darner",
            Build::Larp => "LARP",
        }
    }

    /// The release asset that holds this build's executable.
    pub const fn asset(self) -> &'static str {
        match self {
            Build::Hydra => "Victory-Hydra.exe",
            Build::Nvidia => "Victory-NVIDIA.exe",
            Build::Drumroll => "Victory-Drumroll.exe",
            Build::Darner => "Victory-Darner.exe",
            Build::Larp => "Victory-Larp.zip",
        }
    }

    /// The file name inside the build's own folder.
    pub const fn exe_name(self) -> &'static str {
        match self {
            Build::Darner => "darner.exe",
            Build::Larp => "bin/larp.exe",
            _ => "victory.exe",
        }
    }

    /// The repository this build comes from, as shown while it downloads.
    pub const fn repo(self) -> &'static str {
        match self {
            Build::Darner => "tyr0nsur/Darner",
            Build::Larp => "git.larpcity.xyz/larpcity/larp",
            _ => "FaZeBuns/Leonida-Buns-Menu",
        }
    }

    /// A short note for the selector.
    pub const fn description(self) -> &'static str {
        match self {
            Build::Hydra => "The main Leonida runtime.",
            Build::Nvidia => "VIctory-NVIDIA with the Buns menu.",
            Build::Drumroll => "Drumroll (shared memory) with the Buns menu.",
            Build::Darner => "tyr0nsur's translator runtime, with its own F1 settings.",
            Build::Larp => "LarpCity v1.3 with the Buns menu and native F10 settings.",
        }
    }

    /// Whether this build is a Victory runtime (and so uses the Agility SDK,
    /// the Buns menu and the shared launch profile).
    pub const fn is_victory(self) -> bool {
        matches!(self, Build::Hydra | Build::Nvidia | Build::Drumroll)
    }

    /// Whether the build needs `D3D12Core.dll` beside it. Darner carries its
    /// own translation layer and ships only one file.
    pub const fn needs_d3d12(self) -> bool {
        self.is_victory()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_build_has_its_own_asset_and_folder() {
        let mut assets = std::collections::BTreeSet::new();
        let mut ids = std::collections::BTreeSet::new();
        for build in Build::ALL {
            assert!(assets.insert(build.asset()));
            assert!(ids.insert(build.id()));
        }
        assert_eq!(assets.len(), Build::ALL.len());
    }

    #[test]
    fn config_names_are_stable() {
        #[derive(serde::Serialize, serde::Deserialize)]
        struct Config {
            build: Build,
        }
        let text = toml::to_string(&Config {
            build: Build::Nvidia,
        })
        .unwrap();
        assert_eq!(text.trim(), "build = \"nvidia\"");
        let parsed: Config = toml::from_str("build = \"drumroll\"").unwrap();
        assert_eq!(parsed.build, Build::Drumroll);
        let parsed: Config = toml::from_str("build = \"darner\"").unwrap();
        assert_eq!(parsed.build, Build::Darner);
        // A pre-0.5.5.3 config that selected the removed Foxhound build still
        // opens on a build this launcher can install.
        let parsed: Config = toml::from_str("build = \"foxhound\"").unwrap();
        assert_eq!(parsed.build, Build::Hydra);
    }

    #[test]
    fn the_selector_lists_every_build_once() {
        assert_eq!(Build::ALL.len(), 5);
        assert_eq!(Build::ALL.last().copied(), Some(Build::Larp));
        assert!(Build::ALL.contains(&Build::Darner));
        assert_eq!(Build::Darner.label(), "Darner");
        assert_eq!(Build::Darner.asset(), "Victory-Darner.exe");
        assert_eq!(Build::Larp.label(), "LARP");
        assert_eq!(Build::Larp.asset(), "Victory-Larp.zip");
        let labels: std::collections::BTreeSet<_> =
            Build::ALL.iter().map(|build| build.label()).collect();
        assert_eq!(labels.len(), Build::ALL.len());
    }

    #[test]
    fn darner_is_its_own_runtime_and_needs_no_agility_dll() {
        assert!(!Build::Darner.is_victory());
        assert!(!Build::Darner.needs_d3d12());
        assert_eq!(Build::Darner.repo(), "tyr0nsur/Darner");
        assert_eq!(Build::Darner.exe_name(), "darner.exe");
        assert!(Build::Hydra.needs_d3d12());
    }

    #[test]
    fn larp_installs_its_own_complete_package() {
        assert!(!Build::Larp.is_victory());
        assert!(!Build::Larp.needs_d3d12());
        assert_eq!(Build::Larp.repo(), "git.larpcity.xyz/larpcity/larp");
        assert_eq!(Build::Larp.exe_name(), "bin/larp.exe");
        assert_eq!(Build::Larp.asset(), "Victory-Larp.zip");
    }
}
