//! The runtimes the launcher can install.

use serde::{Deserialize, Serialize};

/// A Victory build with the Buns menu compiled in. Hydra is this project's
/// own runtime; the others are forks rebuilt with `victory-mods` and the
/// Buns overlay in place of their own in-game panel.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Build {
    #[default]
    Hydra,
    Foxhound,
    Nvidia,
    Drumroll,
}

impl Build {
    pub const ALL: [Build; 4] = [Build::Hydra, Build::Foxhound, Build::Nvidia, Build::Drumroll];

    /// Folder and config name.
    pub const fn id(self) -> &'static str {
        match self {
            Build::Hydra => "hydra",
            Build::Foxhound => "foxhound",
            Build::Nvidia => "nvidia",
            Build::Drumroll => "drumroll",
        }
    }

    /// Name shown in the launcher.
    pub const fn label(self) -> &'static str {
        match self {
            Build::Hydra => "Victory-Hydra",
            Build::Foxhound => "Foxhound",
            Build::Nvidia => "VIctory-NVIDIA",
            Build::Drumroll => "VIctory-Drumroll",
        }
    }

    /// The release asset that holds this build's `victory.exe`.
    pub const fn asset(self) -> &'static str {
        match self {
            Build::Hydra => "Victory-Hydra.exe",
            Build::Foxhound => "Victory-Foxhound.exe",
            Build::Nvidia => "Victory-NVIDIA.exe",
            Build::Drumroll => "Victory-Drumroll.exe",
        }
    }

    /// A short note for the selector.
    pub const fn description(self) -> &'static str {
        match self {
            Build::Hydra => "The main Leonida runtime.",
            Build::Foxhound => "Foxhound's runtime with the Buns menu.",
            Build::Nvidia => "VIctory-NVIDIA with the Buns menu.",
            Build::Drumroll => "Drumroll (shared memory) with the Buns menu.",
        }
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
        let text = toml::to_string(&Config { build: Build::Nvidia }).unwrap();
        assert_eq!(text.trim(), "build = \"nvidia\"");
        let parsed: Config = toml::from_str("build = \"drumroll\"").unwrap();
        assert_eq!(parsed.build, Build::Drumroll);
    }
}
