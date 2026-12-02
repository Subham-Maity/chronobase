//! Domain models and semantic version comparison for ChronoBase releases.

use serde::{Deserialize, Serialize};

/// Parsed `MAJOR.MINOR.PATCH` semantic version.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct SemVer {
    /// Major version.
    pub major: u64,
    /// Minor version.
    pub minor: u64,
    /// Patch version.
    pub patch: u64,
}

/// Parses a version or tag string like `"v0.5.0"` or `"0.5.0-rc1"` into [`SemVer`].
pub fn parse_semver(raw: &str) -> Option<SemVer> {
    let clean = raw
        .trim()
        .strip_prefix('v')
        .or_else(|| raw.trim().strip_prefix('V'))
        .unwrap_or(raw.trim());
    let core = clean.split(['-', '+']).next()?.trim();
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next()?.parse::<u64>().ok()?;
    let patch = parts.next()?.parse::<u64>().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some(SemVer {
        major,
        minor,
        patch,
    })
}

/// A downloadable asset attached to a GitHub release.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReleaseAsset {
    /// Filename (e.g., `"ChronoBase-windows-x64-setup.exe"`).
    pub name: String,
    /// HTTPS download URL.
    pub download_url: String,
    /// Asset size in bytes.
    pub size: u64,
}

/// Metadata for a single GitHub release compared against the running version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseInfo {
    /// Git tag (e.g., `"v0.5.0"`).
    pub tag_name: String,
    /// Normalized version string (e.g., `"0.5.0"`).
    pub version: String,
    /// Release title.
    pub name: String,
    /// Release notes body (Markdown).
    pub body: String,
    /// Published date (`YYYY-MM-DD`).
    pub published_at: String,
    /// Web URL on GitHub.
    pub html_url: String,
    /// Whether this release is marked as a prerelease.
    pub is_prerelease: bool,
    /// All assets attached to this release.
    pub assets: Vec<ReleaseAsset>,
    /// Asset matching the current OS and CPU architecture, if present.
    pub matched_asset: Option<ReleaseAsset>,
    /// Download URL for `SHA256SUMS.txt`, if present.
    pub sha256sums_url: Option<String>,
    /// True if this release is strictly newer than the running binary.
    pub is_newer: bool,
    /// True if this release matches the running binary's version.
    pub is_current: bool,
}

/// Aggregated result of checking GitHub releases against the running binary.
#[derive(Debug, Clone)]
pub struct UpdateCheckResult {
    /// Running application version (e.g., `"0.5.0"`).
    pub current_version: String,
    /// Latest non-prerelease version tag if available.
    pub latest_tag: Option<String>,
    /// Latest non-prerelease version string if available.
    pub latest_version: Option<String>,
    /// True when `latest_version > current_version`.
    pub update_available: bool,
    /// Concise note summarizing the version comparison for the Releases header.
    pub status_note: String,
    /// All fetched releases (newest first).
    pub releases: Vec<ReleaseInfo>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_orders_semver_tags() {
        let v4 = parse_semver("v0.4.0").expect("v0.4.0");
        let v5 = parse_semver("0.5.0").expect("0.5.0");
        let v10 = parse_semver("v0.10.0-beta.1").expect("v0.10.0");
        assert!(v4 < v5);
        assert!(v5 < v10);
        assert_eq!(parse_semver("not-a-ver"), None);
    }
}
