//! GitHub release fetcher, SHA-256 verified downloader, and detached self-updater.

use std::fs::{self, File};
use std::future::Future;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::process::{Command as StdCommand, Stdio};
use std::time::Duration;

use serde::Deserialize;
use sha2::{Digest, Sha256};
use tokio::process::Command;

use crate::bridge::crypto::hex_encode;
use crate::updater::error::UpdaterError;
use crate::updater::model::{ReleaseAsset, ReleaseInfo, UpdateCheckResult, parse_semver};

const GITHUB_RELEASES_API: &str =
    "https://api.github.com/repos/Subham-Maity/chronobase/releases?per_page=15";
const TRUSTED_URL_PREFIXES: [&str; 3] = [
    "https://api.github.com/repos/Subham-Maity/chronobase/",
    "https://github.com/Subham-Maity/chronobase/",
    "https://objects.githubusercontent.com/",
];
const HTTP_TIMEOUT: Duration = Duration::from_secs(60);

/// Service interface for checking GitHub releases and performing verified self-updates.
pub trait UpdaterService: Send + Sync {
    /// Fetches recent GitHub releases and compares them against the running version.
    fn check_releases(
        &self,
    ) -> Pin<Box<dyn Future<Output = Result<UpdateCheckResult, UpdaterError>> + Send + '_>>;

    /// Downloads the platform installer/archive for `release` into `updates/` and verifies
    /// its SHA-256 digest against `SHA256SUMS.txt`.
    fn download_and_verify(
        &self,
        release: &ReleaseInfo,
    ) -> Pin<Box<dyn Future<Output = Result<PathBuf, UpdaterError>> + Send + '_>>;

    /// Spawns a detached OS-specific updater that waits for ChronoBase to exit, installs
    /// the verified package at `staged_path`, and re-launches the updated application.
    fn launch_installer_and_reopen(&self, staged_path: &Path) -> Result<(), UpdaterError>;
}

/// Default [`UpdaterService`] using OS `curl` (zero extra TLS crate bloat) + pure-Rust SHA-256.
pub struct DefaultUpdaterService {
    data_dir: PathBuf,
    current_version: String,
}

impl DefaultUpdaterService {
    /// Creates a new [`DefaultUpdaterService`] staging downloads under `data_dir/updates`.
    pub fn new(data_dir: PathBuf, current_version: impl Into<String>) -> Self {
        Self {
            data_dir,
            current_version: current_version.into(),
        }
    }
}

#[derive(Debug, Deserialize)]
struct GhRelease {
    tag_name: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    body: String,
    #[serde(default)]
    published_at: String,
    #[serde(default)]
    html_url: String,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    assets: Vec<GhAsset>,
}

#[derive(Debug, Deserialize)]
struct GhAsset {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    size: u64,
}

fn validate_trusted_url(url: &str) -> Result<(), UpdaterError> {
    if TRUSTED_URL_PREFIXES
        .iter()
        .any(|prefix| url.starts_with(prefix))
    {
        Ok(())
    } else {
        Err(UpdaterError::UntrustedUrl(url.to_string()))
    }
}

/// Returns the expected release asset filename for the current OS and architecture.
pub fn preferred_platform_asset_name() -> Option<&'static str> {
    #[cfg(all(target_os = "windows", target_arch = "x86_64"))]
    {
        Some("ChronoBase-windows-x64-setup.exe")
    }
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    {
        Some("ChronoBase-macos-arm64.app.tar.gz")
    }
    #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
    {
        Some("ChronoBase-macos-x64.app.tar.gz")
    }
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    {
        Some("ChronoBase-linux-x86_64.tar.gz")
    }
    #[cfg(not(any(
        all(target_os = "windows", target_arch = "x86_64"),
        all(target_os = "macos", target_arch = "aarch64"),
        all(target_os = "macos", target_arch = "x86_64"),
        all(target_os = "linux", target_arch = "x86_64"),
    )))]
    {
        None
    }
}

fn curl_program() -> &'static str {
    #[cfg(windows)]
    {
        "curl.exe"
    }
    #[cfg(not(windows))]
    {
        "curl"
    }
}

async fn curl_get_text(url: &str, accept_github_json: bool) -> Result<String, UpdaterError> {
    validate_trusted_url(url)?;
    let mut cmd = Command::new(curl_program());
    cmd.kill_on_drop(true);
    cmd.args(["-fsSL", "--max-time", "30", "-A", "ChronoBase-Updater/1.0"]);
    if accept_github_json {
        cmd.args(["-H", "Accept: application/vnd.github+json"]);
    }
    cmd.arg(url);

    let out = tokio::time::timeout(HTTP_TIMEOUT, cmd.output())
        .await
        .map_err(|_| UpdaterError::Http("Request timed out".to_string()))?
        .map_err(|e| UpdaterError::Http(format!("Failed to launch curl: {e}")))?;

    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(UpdaterError::Http(if stderr.is_empty() {
            format!("HTTP request failed with status {}", out.status)
        } else {
            stderr
        }));
    }

    String::from_utf8(out.stdout).map_err(|e| UpdaterError::Parse(e.to_string()))
}

async fn curl_download_file(url: &str, dest: &Path) -> Result<(), UpdaterError> {
    validate_trusted_url(url)?;
    let mut cmd = Command::new(curl_program());
    cmd.kill_on_drop(true);
    cmd.args([
        "-fsSL",
        "--max-time",
        "300",
        "-A",
        "ChronoBase-Updater/1.0",
        "-o",
    ]);
    cmd.arg(dest);
    cmd.arg(url);

    let out = tokio::time::timeout(Duration::from_secs(320), cmd.output())
        .await
        .map_err(|_| UpdaterError::Http("Download timed out".to_string()))?
        .map_err(|e| UpdaterError::Http(format!("Failed to launch curl: {e}")))?;

    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(UpdaterError::Http(if stderr.is_empty() {
            format!("Download failed with status {}", out.status)
        } else {
            stderr
        }));
    }

    Ok(())
}

/// Parses `SHA256SUMS.txt` lines (`<hex>  <filename>`) for the matching artifact digest.
pub fn parse_sha256sums_for_file(manifest: &str, filename: &str) -> Option<String> {
    for line in manifest.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let mut parts = trimmed.split_whitespace();
        let hash = parts.next()?;
        let name = parts.next()?.trim_start_matches('*');
        if (name == filename || name.ends_with(&format!("/{filename}")))
            && hash.len() == 64
            && hash.bytes().all(|b| b.is_ascii_hexdigit())
        {
            return Some(hash.to_ascii_lowercase());
        }
    }
    None
}

fn sha256_file_hex(path: &Path) -> Result<String, UpdaterError> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hex_encode(&hasher.finalize()))
}

impl UpdaterService for DefaultUpdaterService {
    fn check_releases(
        &self,
    ) -> Pin<Box<dyn Future<Output = Result<UpdateCheckResult, UpdaterError>> + Send + '_>> {
        Box::pin(async move {
            let raw = curl_get_text(GITHUB_RELEASES_API, true).await?;
            let gh_releases: Vec<GhRelease> =
                serde_json::from_str(&raw).map_err(|e| UpdaterError::Parse(e.to_string()))?;

            let cur_sem = parse_semver(&self.current_version);
            let preferred_name = preferred_platform_asset_name();

            let mut releases: Vec<ReleaseInfo> = Vec::new();
            for gh in gh_releases.into_iter().filter(|r| !r.draft) {
                let ver_str = gh
                    .tag_name
                    .strip_prefix('v')
                    .or_else(|| gh.tag_name.strip_prefix('V'))
                    .unwrap_or(&gh.tag_name)
                    .to_string();
                let rel_sem = parse_semver(&gh.tag_name);
                let is_newer = match (cur_sem, rel_sem) {
                    (Some(c), Some(r)) => r > c,
                    _ => false,
                };
                let is_current = match (cur_sem, rel_sem) {
                    (Some(c), Some(r)) => r == c,
                    _ => ver_str == self.current_version,
                };

                let assets: Vec<ReleaseAsset> = gh
                    .assets
                    .into_iter()
                    .map(|a| ReleaseAsset {
                        name: a.name,
                        download_url: a.browser_download_url,
                        size: a.size,
                    })
                    .collect();

                let matched_asset = preferred_name
                    .and_then(|target| assets.iter().find(|a| a.name == target).cloned());
                let sha256sums_url = assets
                    .iter()
                    .find(|a| a.name == "SHA256SUMS.txt")
                    .map(|a| a.download_url.clone());

                let date_only = gh
                    .published_at
                    .split('T')
                    .next()
                    .unwrap_or(&gh.published_at)
                    .to_string();

                releases.push(ReleaseInfo {
                    tag_name: gh.tag_name.clone(),
                    version: ver_str,
                    name: if gh.name.trim().is_empty() {
                        gh.tag_name
                    } else {
                        gh.name
                    },
                    body: gh.body,
                    published_at: date_only,
                    html_url: gh.html_url,
                    is_prerelease: gh.prerelease,
                    assets,
                    matched_asset,
                    sha256sums_url,
                    is_newer,
                    is_current,
                });
            }

            let latest_stable = releases.iter().find(|r| !r.is_prerelease);
            let latest_tag = latest_stable.map(|r| r.tag_name.clone());
            let latest_version = latest_stable.map(|r| r.version.clone());
            let update_available = latest_stable.is_some_and(|r| r.is_newer);

            let status_note = match latest_version.as_deref() {
                Some(lat) if update_available => format!(
                    "Update available: v{lat} is out (installed: v{}). Click Download & Install to update automatically.",
                    self.current_version
                ),
                Some(lat) => format!(
                    "Up to date — running v{} (latest published: v{lat}).",
                    self.current_version
                ),
                None => format!(
                    "Running v{} — no published releases found yet.",
                    self.current_version
                ),
            };

            Ok(UpdateCheckResult {
                current_version: self.current_version.clone(),
                latest_tag,
                latest_version,
                update_available,
                status_note,
                releases,
            })
        })
    }

    fn download_and_verify(
        &self,
        release: &ReleaseInfo,
    ) -> Pin<Box<dyn Future<Output = Result<PathBuf, UpdaterError>> + Send + '_>> {
        let release = release.clone();
        Box::pin(async move {
            let asset = release
                .matched_asset
                .ok_or(UpdaterError::UnsupportedPlatform)?;
            let sums_url = release.sha256sums_url.ok_or_else(|| {
                UpdaterError::ChecksumMissing(format!(
                    "SHA256SUMS.txt not found on release {}",
                    release.tag_name
                ))
            })?;

            let sums_text = curl_get_text(&sums_url, false).await?;
            let expected_hash =
                parse_sha256sums_for_file(&sums_text, &asset.name).ok_or_else(|| {
                    UpdaterError::ChecksumMissing(format!(
                        "{} missing from SHA256SUMS.txt",
                        asset.name
                    ))
                })?;

            let stage_dir = self.data_dir.join("updates").join(&release.tag_name);
            fs::create_dir_all(&stage_dir)?;
            let final_path = stage_dir.join(&asset.name);
            let part_path = stage_dir.join(format!("{}.part", asset.name));

            if part_path.exists() {
                let _ = fs::remove_file(&part_path);
            }

            if let Err(err) = curl_download_file(&asset.download_url, &part_path).await {
                let _ = fs::remove_file(&part_path);
                return Err(err);
            }

            let actual_hash = sha256_file_hex(&part_path)?;
            if actual_hash != expected_hash {
                let _ = fs::remove_file(&part_path);
                return Err(UpdaterError::ChecksumMismatch {
                    file: asset.name,
                    expected: expected_hash,
                    actual: actual_hash,
                });
            }

            if let Ok(mut f) = File::open(&part_path) {
                let _ = f.flush();
                let _ = f.sync_all();
            }
            if final_path.exists() {
                let _ = fs::remove_file(&final_path);
            }
            fs::rename(&part_path, &final_path)?;

            tracing::info!(
                tag = %release.tag_name,
                file = %final_path.display(),
                sha256 = %actual_hash,
                "release package downloaded and verified"
            );
            Ok(final_path)
        })
    }

    fn launch_installer_and_reopen(&self, staged_path: &Path) -> Result<(), UpdaterError> {
        if !staged_path.exists() {
            return Err(UpdaterError::Io(std::io::Error::new(
                std::io::ErrorKind::NotFound,
                "Staged installer file not found",
            )));
        }

        #[cfg(windows)]
        {
            let escaped = staged_path.to_string_lossy().replace('\'', "''");
            let script = format!(
                "Start-Sleep -Milliseconds 900; \
                 $p = Start-Process -FilePath '{escaped}' -ArgumentList '/S' -Verb RunAs -PassThru -Wait; \
                 if ($p.ExitCode -eq 0) {{ \
                   $dir = (Get-ItemProperty -Path 'HKLM:\\Software\\ChronoBase' -Name InstallDir -ErrorAction SilentlyContinue).InstallDir; \
                   if (-not $dir) {{ $dir = Join-Path $env:ProgramFiles 'ChronoBase' }}; \
                   $exe = Join-Path $dir 'chronobase.exe'; \
                   if (Test-Path $exe) {{ Start-Process -FilePath $exe }} \
                 }}"
            );
            StdCommand::new("powershell.exe")
                .args([
                    "-NoProfile",
                    "-NonInteractive",
                    "-WindowStyle",
                    "Hidden",
                    "-Command",
                    &script,
                ])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()?;
            Ok(())
        }

        #[cfg(target_os = "macos")]
        {
            let script = r#"sleep 1; tmp=$(mktemp -d); tar -xzf "$1" -C "$tmp" && rm -rf /Applications/ChronoBase.app && mv "$tmp/ChronoBase.app" /Applications/ChronoBase.app && rm -rf "$tmp" && open /Applications/ChronoBase.app"#;
            StdCommand::new("sh")
                .arg("-c")
                .arg(script)
                .arg("chronobase-updater")
                .arg(staged_path)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()?;
            Ok(())
        }

        #[cfg(target_os = "linux")]
        {
            let current_exe = std::env::current_exe()
                .unwrap_or_else(|_| PathBuf::from("/usr/local/bin/chronobase"));
            let script = r#"sleep 1; tmp=$(mktemp -d); tar -xzf "$1" -C "$tmp" || exit 1; bin=$(find "$tmp" -name chronobase -type f | head -n1); [ -n "$bin" ] || exit 1; dest="$2"; if [ -w "$(dirname "$dest")" ]; then cp "$bin" "$dest.new" && chmod +x "$dest.new" && mv "$dest.new" "$dest"; else mkdir -p "$HOME/.local/bin"; dest="$HOME/.local/bin/chronobase"; cp "$bin" "$dest.new" && chmod +x "$dest.new" && mv "$dest.new" "$dest"; fi; rm -rf "$tmp"; nohup "$dest" >/dev/null 2>&1 &"#;
            StdCommand::new("sh")
                .arg("-c")
                .arg(script)
                .arg("chronobase-updater")
                .arg(staged_path)
                .arg(&current_exe)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()?;
            Ok(())
        }

        #[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
        {
            let _ = staged_path;
            Err(UpdaterError::UnsupportedPlatform)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_sha256sums_manifest_and_blocks_untrusted_urls() {
        let manifest = "\
e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855  ChronoBase-windows-x64-setup.exe
0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef  ./ChronoBase-linux-x86_64.tar.gz
";
        assert_eq!(
            parse_sha256sums_for_file(manifest, "ChronoBase-windows-x64-setup.exe").as_deref(),
            Some("e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855")
        );
        assert_eq!(
            parse_sha256sums_for_file(manifest, "ChronoBase-linux-x86_64.tar.gz").as_deref(),
            Some("0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef")
        );
        assert!(
            validate_trusted_url(
                "https://github.com/Subham-Maity/chronobase/releases/download/v0.5.0/SHA256SUMS.txt"
            )
            .is_ok()
        );
        assert!(matches!(
            validate_trusted_url("https://evil.example.com/payload.exe"),
            Err(UpdaterError::UntrustedUrl(_))
        ));
    }
}
