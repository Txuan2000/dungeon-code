//! update module
//! Auto-update mechanism for dng-code.
//! Checks GitHub releases for updates, downloads, and applies them.

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Write;
use std::path::PathBuf;

/// Repository owner/name for update checks.
const REPO_OWNER: &str = "Txuan2000";
const REPO_NAME: &str = "dungeon-code";

/// Release information for an available update.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReleaseInfo {
    /// Version string (semver).
    pub version: String,
    /// Download URL for the release.
    pub url: String,
    /// Whether this is a forced update.
    pub forced: bool,
    /// Release notes.
    pub notes: String,
}

/// Check for available updates by querying GitHub API.
/// Returns Some(ReleaseInfo) if an update is available, None if up to date.
pub async fn check_for_update() -> Option<ReleaseInfo> {
    let client = reqwest::Client::new();
    let api_url =
        format!("https://api.github.com/repos/{}/{}/releases/latest", REPO_OWNER, REPO_NAME);

    match client.get(&api_url).send().await {
        Ok(response) => {
            if response.status().is_success() {
                match response.json::<GitHubRelease>().await {
                    Ok(release) => {
                        let current = current_version();
                        if semver_compare(&release.tag_name, &current) == std::cmp::Ordering::Greater {
                            return Some(ReleaseInfo {
                                version: release.tag_name,
                                url: release.html_url,
                                forced: release.prerelease,
                                notes: release.body,
                            });
                        }
                        None
                    }
                    Err(_) => None,
                }
            } else {
                None
            }
        }
        Err(_) => None,
    }
}

/// Download an update file to a temporary location.
/// Returns the path to the downloaded file.
pub async fn download_update(url: &str) -> Result<PathBuf> {
    let client = reqwest::Client::new();
    let response = client
        .get(url)
        .send()
        .await
        .context("Failed to send download request")?;

    let temp_dir = std::env::temp_dir();
    let temp_path = temp_dir.join(format!("dng-update-{}", REPO_NAME));

    let mut file = fs::File::create(&temp_path).context(format!(
        "Failed to create temp file {:?}",
        temp_path
    ))?;

    let bytes = response.bytes().await.context("Failed to read download response")?;
    file.write_all(&bytes)
        .context("Failed to write download data")?;

    file.flush()?;
    drop(file);

    Ok(temp_path)
}

/// Apply an update by replacing the current executable with the downloaded file.
pub async fn apply_update(release: &ReleaseInfo) -> Result<()> {
    let temp_path = download_update(&release.url).await?;

    let current_exe = std::env::current_exe()
        .context("Failed to get current executable path")?;

    fs::copy(&temp_path, &current_exe).with_context(|| {
        format!(
            "Failed to copy update from {:?} to {:?}",
            temp_path, current_exe
        )
    })?;

    let _ = fs::remove_file(&temp_path);

    Ok(())
}

/// Get the current application version from CARGO_PKG_VERSION.
pub fn current_version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

/// Compare two semver version strings.
/// Returns Ordering indicating relationship.
fn semver_compare(a: &str, b: &str) -> std::cmp::Ordering {
    let a_parts: Vec<u32> = a
        .split('.')
        .filter_map(|s| s.trim().parse::<u32>().ok())
        .collect();
    let b_parts: Vec<u32> = b
        .split('.')
        .filter_map(|s| s.trim().parse::<u32>().ok())
        .collect();

    let max_len = a_parts.len().max(b_parts.len());
    for i in 0..max_len {
        let av = a_parts.get(i).copied().unwrap_or(0);
        let bv = b_parts.get(i).copied().unwrap_or(0);
        match av.cmp(&bv) {
            std::cmp::Ordering::Equal => continue,
            other => return other,
        }
    }
    std::cmp::Ordering::Equal
}

/// GitHub API release response structure.
#[derive(Debug, Deserialize)]
struct GitHubRelease {
    tag_name: String,
    html_url: String,
    prerelease: bool,
    body: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_semver_compare() {
        assert_eq!(semver_compare("1.0.0", "1.0.0"), std::cmp::Ordering::Equal);
        assert_eq!(semver_compare("1.1.0", "1.0.0"), std::cmp::Ordering::Greater);
        assert_eq!(semver_compare("1.0.0", "1.1.0"), std::cmp::Ordering::Less);
        assert_eq!(semver_compare("2.0.0", "1.9.9"), std::cmp::Ordering::Greater);
        assert_eq!(semver_compare("1.0.0", "2.0.0"), std::cmp::Ordering::Less);
    }

    #[test]
    fn test_current_version() {
        let version = current_version();
        assert!(!version.is_empty());
        assert!(version.contains('.'));
    }
}