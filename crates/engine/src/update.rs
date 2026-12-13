//! Update check: asks GitHub for the newest Riftlight release and compares
//! its version with this build's.
//!
//! The runtime calls [`check`] once at startup (and again when the user
//! turns [`crate::Settings::check_for_updates`] back on) and sends
//! [`crate::EngineEvent::UpdateAvailable`] when the answer is newer. The
//! decision is [`newer_release`], a pure function. The app only shows a
//! link to the release page; it never downloads or runs an installer.

use std::time::Duration;

use serde::Deserialize;

/// GitHub's API for the newest published release. GitHub leaves out drafts
/// and pre-releases.
pub const LATEST_RELEASE_URL: &str =
    "https://api.github.com/repos/hideoneric/blitzgg-rust/releases/latest";

/// The release list, for answers whose release URL is not on GitHub.
pub const RELEASES_PAGE: &str = "https://github.com/hideoneric/blitzgg-rust/releases";

/// The version of this build, from Cargo.toml.
pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");

/// A release newer than this build.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    /// Version without the leading `v`, e.g. `0.3.0`.
    pub version: String,
    /// The release page, always on `https://github.com/`.
    pub url: String,
}

/// The fields of GitHub's release object that the check reads.
#[derive(Debug, Deserialize)]
struct LatestRelease {
    #[serde(default)]
    tag_name: String,
    #[serde(default)]
    html_url: String,
}

/// Parses `1.2.3` or `v1.2.3`. Anything else, including pre-release
/// suffixes such as `1.2.3-beta`, gives `None`.
pub fn parse_version(text: &str) -> Option<[u64; 3]> {
    let text = text.trim();
    let text = text.strip_prefix('v').unwrap_or(text);
    let mut parts = text.split('.');
    let mut version = [0; 3];
    for slot in &mut version {
        *slot = parts.next()?.parse().ok()?;
    }
    parts.next().is_none().then_some(version)
}

/// The release in GitHub's `releases/latest` answer `body`, if its tag is
/// a newer version than `current`. A body that does not parse, or a tag
/// that is not a plain version, gives `None`.
pub fn newer_release(body: &str, current: &str) -> Option<Release> {
    let latest: LatestRelease = serde_json::from_str(body).ok()?;
    let [major, minor, patch] = parse_version(&latest.tag_name)?;
    if [major, minor, patch] <= parse_version(current)? {
        return None;
    }
    let url = if latest.html_url.starts_with("https://github.com/") {
        latest.html_url
    } else {
        RELEASES_PAGE.to_owned()
    };
    Some(Release {
        version: format!("{major}.{minor}.{patch}"),
        url,
    })
}

/// Fetches `url` (normally [`LATEST_RELEASE_URL`]) and returns the release
/// if it is newer than this build. Network errors and error statuses (404
/// while no release exists, 403 when rate limited) give `None`; they are
/// logged at debug level, since the check is not something the user asked
/// for.
pub async fn check(url: &str) -> Option<Release> {
    let http = reqwest::Client::builder()
        // GitHub's API refuses requests without a user agent.
        .user_agent(concat!("Riftlight/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(20))
        .build()
        .ok()?;
    let response = match http
        .get(url)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
    {
        Ok(response) => response,
        Err(e) => {
            tracing::debug!(error = %e, "update check failed");
            return None;
        }
    };
    if !response.status().is_success() {
        tracing::debug!(status = %response.status(), "update check got no release");
        return None;
    }
    let body = response.text().await.ok()?;
    let release = newer_release(&body, CURRENT_VERSION);
    tracing::debug!(?release, "update check finished");
    release
}
