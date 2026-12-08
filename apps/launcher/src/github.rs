//! The public release feed the launcher installs from.
//!
//! Only the GitHub REST API is read. No account, token or PAT is required.

use std::collections::BTreeMap;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, bail};
use serde::Deserialize;

/// The source repository is public when the launcher ships.
pub const REPO: &str = "FaZeBuns/Leonida-Buns-Menu";
pub const D3D12_ASSET: &str = "D3D12Core.dll";

const LATEST_API: &str = "https://api.github.com/repos/FaZeBuns/Leonida-Buns-Menu/releases/latest";

#[derive(Debug, Clone)]
pub struct Release {
    pub tag: String,
    pub assets: BTreeMap<String, String>,
    /// GitHub's RFC 3339 `updated_at` for each asset. The build menu uses it
    /// to show how many days ago each build was last published.
    pub asset_updated: BTreeMap<String, String>,
}

impl Release {
    /// Whole UTC days since GitHub last updated this asset.
    pub fn asset_age_days(&self, name: &str) -> Option<u64> {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_secs() as i64;
        self.asset_age_days_at(name, now)
    }

    /// The clock-injected form, so the age calculation is testable.
    fn asset_age_days_at(&self, name: &str, now: i64) -> Option<u64> {
        let updated = parse_rfc3339(self.asset_updated.get(name)?)?;
        u64::try_from(now.saturating_sub(updated) / 86_400).ok()
    }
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
    #[serde(default)]
    updated_at: Option<String>,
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
        asset_updated: BTreeMap::new(),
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
    let mut assets = BTreeMap::new();
    let mut asset_updated = BTreeMap::new();
    for asset in raw.assets {
        if let Some(updated) = asset.updated_at {
            asset_updated.insert(asset.name.clone(), updated);
        }
        assets.insert(asset.name, asset.browser_download_url);
    }
    Ok(Release {
        tag: raw.tag_name,
        assets,
        asset_updated,
    })
}

/// A public download URL for a named release asset. The fallback works even
/// if the REST API rate limit has been hit.
/// Whether this release actually carries the named asset. A missing asset is
/// not an update: downloading a nonexistent URL only produced
/// `Install failed: downloading ...`.
pub fn has_asset(release: &Release, name: &str) -> bool {
    release.assets.contains_key(name)
}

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

/// Parses the `updated_at` timestamps GitHub uses (`2026-12-08T14:04:53Z`).
fn parse_rfc3339(value: &str) -> Option<i64> {
    let bytes = value.as_bytes();
    if bytes.len() < 19
        || bytes.get(4) != Some(&b'-')
        || bytes.get(7) != Some(&b'-')
        || bytes.get(10) != Some(&b'T')
        || bytes.get(13) != Some(&b':')
        || bytes.get(16) != Some(&b':')
    {
        return None;
    }
    let year: i32 = value.get(0..4)?.parse().ok()?;
    let month: u32 = value.get(5..7)?.parse().ok()?;
    let day: u32 = value.get(8..10)?.parse().ok()?;
    let hour: i64 = value.get(11..13)?.parse().ok()?;
    let minute: i64 = value.get(14..16)?.parse().ok()?;
    let second: i64 = value.get(17..19)?.parse().ok()?;
    if !(1..=12).contains(&month)
        || !(1..=31).contains(&day)
        || hour > 23
        || minute > 59
        || second > 59
    {
        return None;
    }
    Some(days_from_civil(year, month, day) * 86_400 + hour * 3_600 + minute * 60 + second)
}

/// Days since 1970-01-01 for a civil date (Howard Hinnant's algorithm).
fn days_from_civil(year: i32, month: u32, day: u32) -> i64 {
    let year = if month <= 2 { year - 1 } else { year } as i64;
    let era = if year >= 0 { year } else { year - 399 } / 400;
    let year_of_era = year - era * 400;
    let shifted_month = i64::from((month + 9) % 12);
    let day_of_year = (153 * shifted_month + 2) / 5 + i64::from(day) - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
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
            asset_updated: BTreeMap::new(),
        };
        assert_eq!(
            asset_url(&release, "Victory-Hydra.exe"),
            "https://example.invalid/Victory-Hydra.exe"
        );
        assert!(asset_url(&release, "D3D12Core.dll").ends_with("/D3D12Core.dll"));
        assert!(has_asset(&release, "Victory-Hydra.exe"));
        assert!(
            !has_asset(&release, "Victory-Darner.exe"),
            "a missing build asset must not look like an update"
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
                {"name": "Victory-Hydra.exe", "browser_download_url": "https://example.invalid/Victory-Hydra.exe", "updated_at": "2026-12-08T14:04:53Z"},
                {"name": "D3D12Core.dll", "browser_download_url": "https://example.invalid/D3D12Core.dll", "updated_at": "2026-12-01T00:00:00Z"}
            ]
        }"#;
        let release = parse_release(body).unwrap();
        assert_eq!(release.tag, "v0.1.0");
        assert_eq!(release.assets.len(), 2);
        assert_eq!(
            asset_url(&release, "D3D12Core.dll"),
            "https://example.invalid/D3D12Core.dll"
        );
        let now = parse_rfc3339("2026-12-13T14:04:53Z").unwrap();
        assert_eq!(release.asset_age_days_at("Victory-Hydra.exe", now), Some(5));
        assert_eq!(release.asset_age_days_at("Victory-Larp.zip", now), None);
    }
}
