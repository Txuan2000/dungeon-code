//! update module
//! Auto-update mechanism for dng-app.

use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::path::Path;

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
    let api_url = format!("https://api.github.com/repos/{}/{}/releases/latest", REPO_OWNER, REPO_NAME);

    match client.get(&api_url).send().await {
        Ok(response) => {
            if response.status().is_success() {
                match response.json::<Vec<ReleaseInfo>>().await {
                    Ok(releases) => {
                        if let Some(release) = releases.first() {
                            // Compare versions - simple string comparison
                            let current = current_version();
                            if release.version > current {
                                return Some(release.clone());
                            }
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

/// Download and apply an update.
/// Returns result indicating success/failure.
pub async fn apply_update(_release: &ReleaseInfo) -> Result<()> {
    // TODO: Implement actual update downloading and applying
    Ok(())
}

/// Get the current application version.
pub fn current_version() -> String {
    // TODO: Read from cargo pkginfo or embedded version
    env!("CARGO_PKG_VERSION").to_string()
}