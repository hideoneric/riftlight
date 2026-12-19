//! Update check: asks GitHub for the newest Riftlight release and compares
//! its version with this build's.
//!
//! The runtime calls [`check`] once at startup (and again when the user
//! turns [`crate::Settings::check_for_updates`] back on) and sends
//! [`crate::EngineEvent::UpdateAvailable`] when the answer is newer. The
//! decision is [`newer_release`], a pure function.
//!
//! When the release has a file for this platform ([`Release::download`]),
//! the app's Update button sends [`crate::Command::InstallUpdate`]: the
//! runtime calls [`download`], which checks the file's size and SHA-256
//! against GitHub's answer, then [`install`], which starts the installer
//! and lets the app quit. On Windows that is the Inno Setup installer, run
//! silently, which replaces the installed copy and starts it again. On
//! macOS a shell script waits for the app to quit, swaps the `.app` bundle
//! for the one in the zip and opens it. Elsewhere, or for a release without
//! a matching file, the button opens the release page instead.

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::Deserialize;
use sha2::{Digest, Sha256};

/// GitHub's API for the newest published release. GitHub leaves out drafts
/// and pre-releases.
pub const LATEST_RELEASE_URL: &str =
    "https://api.github.com/repos/hideoneric/riftlight/releases/latest";

/// The release list, for answers whose release URL is not on GitHub.
pub const RELEASES_PAGE: &str = "https://github.com/hideoneric/riftlight/releases";

/// The version of this build, from Cargo.toml.
pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");

/// A release newer than this build.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    /// Version without the leading `v`, e.g. `0.3.0`.
    pub version: String,
    /// The release page, always on `https://github.com/`.
    pub url: String,
    /// The file that installs the release on this platform, if the release
    /// has one with a checksum.
    pub download: Option<Download>,
}

/// A release file the app can download and install.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Download {
    /// File name, e.g. `Riftlight-0.3.0-setup.exe`.
    pub name: String,
    /// Download URL, always on `https://github.com/`.
    pub url: String,
    /// Size in bytes.
    pub size: u64,
    /// SHA-256 of the file, from the asset's `digest`.
    pub sha256: [u8; 32],
}

/// How far an update download got, sent as
/// [`crate::EngineEvent::UpdateProgress`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateProgress {
    /// Downloading; percent of the file received.
    Downloading(u8),
    /// The installer is running. The app quits now.
    Installing,
    /// The download or the installer start failed, with a message for the
    /// user.
    Failed(String),
}

/// The platforms [`newer_release`] can pick a release file for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    /// `Riftlight-<version>-setup.exe`.
    Windows,
    /// `Riftlight-macos-intel.zip` (or `-arm.zip` on Apple Silicon builds)
    /// with `Riftlight.app`.
    MacOs,
    /// No release file; the app opens the release page.
    Other,
}

impl Platform {
    /// The platform this build runs on. A Windows copy that the installer
    /// did not put in place (no `unins000.exe` next to it, e.g. a
    /// `cargo build` binary) counts as [`Platform::Other`], since the
    /// installer would update and start a different copy.
    pub fn current() -> Platform {
        if cfg!(windows) {
            let installed = std::env::current_exe()
                .ok()
                .and_then(|exe| Some(exe.parent()?.join("unins000.exe")))
                .is_some_and(|uninstaller| uninstaller.is_file());
            if installed {
                Platform::Windows
            } else {
                Platform::Other
            }
        } else if cfg!(target_os = "macos") {
            Platform::MacOs
        } else {
            Platform::Other
        }
    }
}

/// The fields of GitHub's release object that the check reads.
#[derive(Debug, Deserialize)]
struct LatestRelease {
    #[serde(default)]
    tag_name: String,
    #[serde(default)]
    html_url: String,
    #[serde(default)]
    assets: Vec<Asset>,
}

/// The fields of a release asset that the check reads.
#[derive(Debug, Deserialize)]
struct Asset {
    #[serde(default)]
    name: String,
    #[serde(default)]
    browser_download_url: String,
    #[serde(default)]
    size: u64,
    /// `sha256:<hex>`. GitHub fills it for files uploaded since mid 2025.
    #[serde(default)]
    digest: Option<String>,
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

/// Parses an asset `digest` of the form `sha256:<64 hex digits>`.
pub fn parse_digest(text: &str) -> Option<[u8; 32]> {
    let hex = text.trim().strip_prefix("sha256:")?;
    if hex.len() != 64 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let mut out = [0; 32];
    for (i, byte) in out.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).ok()?;
    }
    Some(out)
}

/// The release file for `platform` among `assets`: the Windows setup or
/// the macOS zip, on `https://github.com/`, with a size and a SHA-256
/// digest. A file without a checksum is never offered.
fn pick_download(assets: Vec<Asset>, platform: Platform) -> Option<Download> {
    // The zip must match this build's CPU, since the app swaps itself for
    // what is inside.
    let mac_zip = if cfg!(target_arch = "aarch64") {
        "riftlight-macos-arm.zip"
    } else {
        "riftlight-macos-intel.zip"
    };
    assets.into_iter().find_map(|asset| {
        let name = asset.name.to_ascii_lowercase();
        let fits = match platform {
            Platform::Windows => name.starts_with("riftlight-") && name.ends_with("-setup.exe"),
            Platform::MacOs => name == mac_zip,
            Platform::Other => false,
        };
        if !fits
            || asset.size == 0
            || !asset
                .browser_download_url
                .starts_with("https://github.com/")
        {
            return None;
        }
        Some(Download {
            sha256: parse_digest(asset.digest.as_deref()?)?,
            name: asset.name,
            url: asset.browser_download_url,
            size: asset.size,
        })
    })
}

/// The release in GitHub's `releases/latest` answer `body`, if its tag is
/// a newer version than `current`, with its file for `platform`. A body
/// that does not parse, or a tag that is not a plain version, gives `None`.
pub fn newer_release(body: &str, current: &str, platform: Platform) -> Option<Release> {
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
        download: pick_download(latest.assets, platform),
    })
}

/// Fetches `url` (normally [`LATEST_RELEASE_URL`]) and returns the release
/// if it is newer than this build. Network errors and error statuses (404
/// while no release exists, 403 when rate limited) give `None`; they are
/// logged at debug level, since the check is not something the user asked
/// for.
pub async fn check(url: &str) -> Option<Release> {
    let http = http_client(Some(Duration::from_secs(20))).ok()?;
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
    let release = newer_release(&body, CURRENT_VERSION, Platform::current());
    tracing::debug!(?release, "update check finished");
    release
}

/// A client with Riftlight's user agent, which GitHub's API requires.
fn http_client(timeout: Option<Duration>) -> reqwest::Result<reqwest::Client> {
    let builder = reqwest::Client::builder()
        .user_agent(concat!("Riftlight/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(10));
    match timeout {
        Some(timeout) => builder.timeout(timeout),
        // A download may take minutes; only a stalled one fails.
        None => builder.read_timeout(Duration::from_secs(30)),
    }
    .build()
}

/// Downloads `file` into `dir` (emptied first, so old installers do not
/// pile up) and returns its path. `progress` gets the percent received
/// each time it grows. The file must have the size and SHA-256 that
/// GitHub reported; otherwise it is deleted and the error says so.
pub async fn download(
    file: &Download,
    dir: &Path,
    mut progress: impl FnMut(u8),
) -> Result<PathBuf, String> {
    let _ = tokio::fs::remove_dir_all(dir).await;
    tokio::fs::create_dir_all(dir)
        .await
        .map_err(|e| format!("Could not create {}: {e}", dir.display()))?;
    // Only the file name, never a path, comes from GitHub's answer.
    let name = Path::new(&file.name)
        .file_name()
        .ok_or_else(|| "The update has no file name.".to_owned())?;
    let path = dir.join(name);
    let http = http_client(None).map_err(|e| format!("Could not download the update: {e}"))?;
    let mut response = http
        .get(&file.url)
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
        .map_err(|e| format!("Could not download the update: {e}"))?;
    let mut out = tokio::fs::File::create(&path)
        .await
        .map_err(|e| format!("Could not save the update: {e}"))?;
    let result = receive(&mut response, &mut out, file, &mut progress).await;
    drop(out);
    if let Err(e) = result {
        let _ = tokio::fs::remove_file(&path).await;
        return Err(e);
    }
    Ok(path)
}

/// Writes the body to `out` while hashing it, then checks size and hash.
async fn receive(
    response: &mut reqwest::Response,
    out: &mut tokio::fs::File,
    file: &Download,
    progress: &mut impl FnMut(u8),
) -> Result<(), String> {
    use tokio::io::AsyncWriteExt;

    let mut hasher = Sha256::new();
    let mut received = 0u64;
    let mut shown = 0u8;
    progress(0);
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|e| format!("The update download stopped: {e}"))?
    {
        received += chunk.len() as u64;
        if received > file.size {
            return Err("The update file is larger than GitHub says.".to_owned());
        }
        hasher.update(&chunk);
        out.write_all(&chunk)
            .await
            .map_err(|e| format!("Could not save the update: {e}"))?;
        let percent = (received * 100 / file.size) as u8;
        if percent > shown {
            shown = percent;
            progress(percent);
        }
    }
    out.flush()
        .await
        .map_err(|e| format!("Could not save the update: {e}"))?;
    if received != file.size {
        return Err("The update download ended early.".to_owned());
    }
    if hasher.finalize().as_slice() != file.sha256 {
        return Err(
            "The update file does not match its checksum, so it was not installed.".to_owned(),
        );
    }
    Ok(())
}

/// Starts installing the downloaded file at `path` in a separate process.
/// The caller must let the app quit right after, so the installer can
/// replace it. Both installers start Riftlight again when they finish.
pub fn install(path: &Path) -> Result<(), String> {
    install_on(Platform::current(), path).map_err(|e| format!("Could not start the update: {e}"))
}

fn install_on(platform: Platform, path: &Path) -> std::io::Result<()> {
    use std::io::{Error, ErrorKind};
    use std::process::{Command, Stdio};

    match platform {
        // `/SILENT` shows only a progress window. `/RELAUNCH=1` makes the
        // installer start Riftlight when it is done (see riftlight.iss).
        Platform::Windows => Command::new(path)
            .args([
                "/SILENT",
                "/SP-",
                "/SUPPRESSMSGBOXES",
                "/NORESTART",
                "/CLOSEAPPLICATIONS",
                "/RELAUNCH=1",
            ])
            .spawn()
            .map(drop),
        Platform::MacOs => {
            let exe = std::env::current_exe()?;
            // .../Riftlight.app/Contents/MacOS/riftlight
            let bundle = exe
                .ancestors()
                .nth(3)
                .filter(|p| p.extension().is_some_and(|e| e == "app"))
                .ok_or_else(|| Error::other("Riftlight is not running from an .app bundle"))?;
            // Waits for this process to exit, unpacks the zip next to the
            // download, swaps the bundles (putting the old one back if the
            // swap fails) and opens the app at the bundle's path: the new
            // one, or the old one again when any step failed.
            const SCRIPT: &str = r#"
                while kill -0 "$1" 2>/dev/null; do sleep 0.2; done
                dir=$(dirname "$2")/unpacked
                if rm -rf "$dir" && ditto -x -k "$2" "$dir"; then
                    new=$(find "$dir" -maxdepth 2 -name '*.app' -type d | head -n 1)
                    if [ -n "$new" ] && rm -rf "$3.old" && mv "$3" "$3.old"; then
                        if mv "$new" "$3"; then rm -rf "$3.old"; else mv "$3.old" "$3"; fi
                    fi
                fi
                open "$3"
            "#;
            Command::new("/bin/sh")
                .arg("-c")
                .arg(SCRIPT)
                .arg("sh")
                .arg(std::process::id().to_string())
                .arg(path)
                .arg(bundle)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .map(drop)
        }
        Platform::Other => Err(Error::new(
            ErrorKind::Unsupported,
            "updates install only on Windows and macOS",
        )),
    }
}
