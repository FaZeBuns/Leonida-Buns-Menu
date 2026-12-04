//! The public release feed the launcher installs from.
//!
//! Only the GitHub REST API is read. No account, token or PAT is required.

use std::collections::BTreeMap;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use serde::Deserialize;

/// The source repository is public when the launcher ships.
pub const REPO: &str = "FaZeBuns/Leonida-Buns-Menu";
pub const D3D12_ASSET: &str = "D3D12Core.dll";

/// Darner is a separate project with its own release channel. The launcher
/// pins the build it was tested against: Darner's own updater keeps working
/// inside that install, and a new pin is a launcher release.
pub const DARNER_REPO: &str = "tyr0nsur/Darner";
pub const DARNER_TAG: &str = "v2026.12.03.02";
pub const DARNER_URL: &str =
    "https://github.com/tyr0nsur/Darner/releases/download/v2026.12.03.02/darner.exe";

const LATEST_API: &str = "https://api.github.com/repos/FaZeBuns/Leonida-Buns-Menu/releases/latest";

#[derive(Debug, Clone)]
pub struct Release {
    pub tag: String,
    pub assets: BTreeMap<String, String>,
}

#[derive(Debug, Deserialize)]
struct RawRelease {
    tag_name: String,
    #[serde(default)]
    assets: Vec<RawAsset>,
}

#[derive(Debug, Deserialize)]
struct RawAsset {
    name: String,
    browser_download_url: String,
}

/// A blocking agent with a short connect timeout: an offline player should
/// still reach the Play button quickly.
pub fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(6))
        .timeout_read(Duration::from_secs(45))
        .user_agent(concat!("BunsMod/", env!("CARGO_PKG_VERSION")))
        .build()
}

/// Used when the API is rate-limited or blocked but a direct download may
/// still work. `asset_url` points at GitHub's `releases/latest/download` route.
pub fn fallback() -> Release {
    Release {
        tag: "latest".to_owned(),
        assets: BTreeMap::new(),
    }
}

pub fn latest(agent: &ureq::Agent) -> Result<Release> {
    let response = agent
        .get(LATEST_API)
        .set("Accept", "application/vnd.github+json")
        .set("X-GitHub-Api-Version", "2022-11-28")
        .call()
        .context("contacting GitHub releases")?;
    let body = response
        .into_string()
        .context("reading the GitHub release response")?;
    parse_release(&body)
}

fn parse_release(body: &str) -> Result<Release> {
    let raw: RawRelease = serde_json::from_str(body).context("decoding the GitHub release")?;
    if raw.tag_name.trim().is_empty() {
        bail!("GitHub returned a release without a tag");
    }
    let assets = raw
        .assets
        .into_iter()
        .map(|asset| (asset.name, asset.browser_download_url))
        .collect();
    Ok(Release {
        tag: raw.tag_name,
        assets,
    })
}

/// A public download URL for a named release asset. The fallback works even
/// if the REST API rate limit has been hit.
pub fn asset_url(release: &Release, name: &str) -> String {
    release
        .assets
        .get(name)
        .cloned()
        .unwrap_or_else(|| format!("https://github.com/{REPO}/releases/latest/download/{name}"))
}

/// True when `remote` is a later semantic version than `current`.
pub fn is_newer(remote: &str, current: Option<&str>) -> bool {
    let Some(remote) = version_numbers(remote) else {
        return false;
    };
    match current.and_then(version_numbers) {
        Some(current) => remote > current,
        None => true,
    }
}

fn version_numbers(tag: &str) -> Option<Vec<u64>> {
    let core = tag.trim().trim_start_matches('v').split('-').next()?;
    let parts: Vec<u64> = core
        .split('.')
        .map(str::parse)
        .collect::<std::result::Result<_, _>>()
        .ok()?;
    (!parts.is_empty()).then_some(parts)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn release_tags_compare_numerically() {
        assert!(is_newer("v0.2.0", Some("v0.1.0")));
        assert!(is_newer("v0.1.10", Some("v0.1.9")));
        assert!(!is_newer("v0.1.0", Some("v0.1.0")));
        assert!(!is_newer("v0.1.0", Some("v0.2.0")));
        assert!(is_newer("v0.1.0", None));
        assert!(!is_newer("nightly", Some("v0.1.0")));
    }

    #[test]
    fn assets_use_api_urls_or_the_latest_download_fallback() {
        let release = Release {
            tag: "v0.1.0".to_owned(),
            assets: [(
                "Victory-Hydra.exe".to_owned(),
                "https://example.invalid/Victory-Hydra.exe".to_owned(),
            )]
            .into_iter()
            .collect(),
        };
        assert_eq!(
            asset_url(&release, "Victory-Hydra.exe"),
            "https://example.invalid/Victory-Hydra.exe"
        );
        assert!(asset_url(&release, "D3D12Core.dll").ends_with("/D3D12Core.dll"));
        assert_eq!(
            DARNER_URL,
            format!(
                "https://github.com/{DARNER_REPO}/releases/download/{DARNER_TAG}/darner.exe"
            )
        );
    }

    #[test]
    fn fallback_uses_the_latest_download_route() {
        let release = fallback();
        assert_eq!(release.tag, "latest");
        assert_eq!(
            asset_url(&release, "BunsMod.exe"),
            "https://github.com/FaZeBuns/Leonida-Buns-Menu/releases/latest/download/BunsMod.exe"
        );
    }

    #[test]
    fn parses_a_github_release_response() {
        let body = r#"{
            "tag_name": "v0.1.0",
            "html_url": "https://github.com/FaZeBuns/Leonida-Buns-Menu/releases/tag/v0.1.0",
            "assets": [
                {"name": "Victory-Hydra.exe", "browser_download_url": "https://example.invalid/Victory-Hydra.exe"},
                {"name": "D3D12Core.dll", "browser_download_url": "https://example.invalid/D3D12Core.dll"}
            ]
        }"#;
        let release = parse_release(body).unwrap();
        assert_eq!(release.tag, "v0.1.0");
        assert_eq!(release.assets.len(), 2);
        assert_eq!(
            asset_url(&release, "D3D12Core.dll"),
            "https://example.invalid/D3D12Core.dll"
        );
    }
}
