//! User settings, stored as TOML at `<config>/settings.toml`.
//!
//! Every field has a default, so an old or partial file still loads and
//! unknown keys are ignored. [`Settings::save`] writes a temporary file and
//! renames it over the old one, so a crash never leaves a half-written file.
//! On Unix the file is created with mode `0600` because it may hold the Riot
//! API key.
//!
//! The `RIOT_API_KEY` environment variable overrides the key from the file
//! (see [`Settings::api_key`]). The environment value is never copied into
//! [`Settings`], so saving never writes it to disk.

use std::fmt;
use std::io::Write;
use std::path::Path;

use rl_blitz::{BuildTier, DEFAULT_BASE_URL};
use rl_riot_api::Platform;
use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};

/// Environment variable that overrides the API key from the settings file.
pub const API_KEY_ENV: &str = "RIOT_API_KEY";

/// Rune page and item set name prefix used when the setting is empty.
pub const DEFAULT_PAGE_PREFIX: &str = "Riftlight";

/// Upper bound for [`Settings::accept_delay_ms`]. A ready check lasts about
/// 10 seconds, so a longer delay would miss it.
pub const MAX_ACCEPT_DELAY_MS: u64 = 8_000;

/// Which key Flash goes on.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FlashKey {
    /// First summoner spell slot.
    D,
    /// Second summoner spell slot.
    #[default]
    F,
}

/// Where champ select imports and the Champions page get builds. A user
/// override in `<config>/builds/` always wins over every source.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum BuildSource {
    /// Blitz.gg's public website data, with local statistics as fallback.
    #[default]
    Blitz,
    /// Statistics computed from crawled matches.
    LocalStats,
    /// Only the user's build overrides.
    OverridesOnly,
}

/// The player pool of Blitz.gg ranked builds.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum BlitzBuildTier {
    /// Platinum and above, the website's default.
    #[default]
    Standard,
    /// Master and above.
    Pro,
}

impl BlitzBuildTier {
    /// The rl-blitz query value.
    pub fn build_tier(self) -> BuildTier {
        match self {
            BlitzBuildTier::Standard => BuildTier::Standard,
            BlitzBuildTier::Pro => BuildTier::Pro,
        }
    }

    /// Short label: "Platinum+" or "Master+".
    pub fn label(self) -> &'static str {
        match self {
            BlitzBuildTier::Standard => "Platinum+",
            BlitzBuildTier::Pro => "Master+",
        }
    }
}

/// A Riot API key. `Debug` hides the value so it does not end up in logs.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ApiKey(pub String);

impl ApiKey {
    /// The key text.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for ApiKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ApiKey(<redacted>)")
    }
}

/// Overlay window options.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct OverlaySettings {
    /// Show the always-on-top overlay window during games.
    pub enabled: bool,
    /// Show objective timers in the overlay.
    pub objective_timers: bool,
    /// Show manual camp timers in the overlay.
    pub camp_timers: bool,
}

impl Default for OverlaySettings {
    fn default() -> Self {
        OverlaySettings {
            enabled: false,
            objective_timers: true,
            camp_timers: true,
        }
    }
}

/// All user settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Accept ready checks automatically.
    pub auto_accept: bool,
    /// Wait this long before accepting, in milliseconds. Capped at
    /// [`MAX_ACCEPT_DELAY_MS`].
    pub accept_delay_ms: u64,
    /// Import the rune page when the champion is locked in.
    pub auto_import_runes: bool,
    /// Import the item set when the champion is locked in.
    pub auto_import_items: bool,
    /// Set summoner spells when the champion is locked in.
    pub auto_import_spells: bool,
    /// Key Flash goes on when a build includes it.
    pub flash_key: FlashKey,
    /// Name prefix of rune pages and item sets Riftlight creates. Pages
    /// whose name starts with it are treated as Riftlight's and replaced.
    pub rune_page_prefix: String,
    /// When every rune page slot is used and none is a Riftlight page,
    /// overwrite the currently selected editable page. When `false` the
    /// rune import is skipped instead.
    pub replace_selected_page_when_full: bool,
    /// Riot platform for summoner search and the crawler.
    pub platform: Platform,
    /// Riot API key from the file. Use [`Settings::api_key`] to also honor
    /// the environment variable.
    pub riot_api_key: Option<ApiKey>,
    /// Data Dragon locale, e.g. `en_US`.
    pub locale: String,
    /// Overlay options.
    pub overlay: OverlaySettings,
    /// Crawl ranked matches for local build statistics (needs an API key).
    pub crawler_enabled: bool,
    /// Where builds come from. Overrides always win.
    pub build_source: BuildSource,
    /// Base URL of Blitz.gg's data API. Blank means
    /// [`DEFAULT_BASE_URL`]; use [`Settings::blitz_url`].
    pub blitz_base_url: String,
    /// Player pool of Blitz.gg ranked builds.
    pub blitz_build_tier: BlitzBuildTier,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            auto_accept: false,
            accept_delay_ms: 2_000,
            auto_import_runes: true,
            auto_import_items: true,
            auto_import_spells: true,
            flash_key: FlashKey::default(),
            rune_page_prefix: DEFAULT_PAGE_PREFIX.to_owned(),
            replace_selected_page_when_full: false,
            platform: Platform::Na1,
            riot_api_key: None,
            locale: "en_US".to_owned(),
            overlay: OverlaySettings::default(),
            crawler_enabled: false,
            build_source: BuildSource::default(),
            blitz_base_url: DEFAULT_BASE_URL.to_owned(),
            blitz_build_tier: BlitzBuildTier::default(),
        }
    }
}

impl Settings {
    /// Reads settings from `path`. A missing file gives the defaults.
    pub fn load(path: &Path) -> Result<Settings> {
        let text = match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Settings::default()),
            Err(source) => {
                return Err(Error::Io {
                    path: path.to_owned(),
                    source,
                });
            }
        };
        toml::from_str(&text).map_err(|source| Error::ParseSettings {
            path: path.to_owned(),
            source,
        })
    }

    /// Writes settings to `path` atomically, creating the parent directory.
    pub fn save(&self, path: &Path) -> Result<()> {
        let text = toml::to_string_pretty(self)?;
        write_private_atomic(path, text.as_bytes())
    }

    /// The API key to use: `RIOT_API_KEY` when it is set and not blank,
    /// else the key from the file. Blank keys count as no key.
    pub fn api_key(&self) -> Option<String> {
        let env = std::env::var(API_KEY_ENV).ok();
        resolve_api_key(env.as_deref(), self.riot_api_key.as_ref())
    }

    /// True when the key in use comes from `RIOT_API_KEY`.
    pub fn api_key_from_env() -> bool {
        std::env::var(API_KEY_ENV).is_ok_and(|v| !v.trim().is_empty())
    }

    /// The rune page and item set prefix, or [`DEFAULT_PAGE_PREFIX`] when the
    /// setting is blank. A blank prefix would match every page.
    pub fn page_prefix(&self) -> &str {
        let p = self.rune_page_prefix.trim();
        if p.is_empty() { DEFAULT_PAGE_PREFIX } else { p }
    }

    /// The Blitz.gg base URL, or [`DEFAULT_BASE_URL`] when the setting is
    /// blank.
    pub fn blitz_url(&self) -> &str {
        let url = self.blitz_base_url.trim();
        if url.is_empty() {
            DEFAULT_BASE_URL
        } else {
            url
        }
    }

    /// The ready check accept delay, capped at [`MAX_ACCEPT_DELAY_MS`].
    pub fn accept_delay(&self) -> std::time::Duration {
        std::time::Duration::from_millis(self.accept_delay_ms.min(MAX_ACCEPT_DELAY_MS))
    }
}

/// Picks the API key: a non-blank `env` value wins over a non-blank file key.
pub fn resolve_api_key(env: Option<&str>, file: Option<&ApiKey>) -> Option<String> {
    env.map(str::trim)
        .filter(|k| !k.is_empty())
        .or_else(|| file.map(|k| k.as_str().trim()).filter(|k| !k.is_empty()))
        .map(str::to_owned)
}

/// Writes `bytes` to a temporary file next to `path` (mode `0600` on Unix),
/// syncs it and renames it over `path`.
fn write_private_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    let io_err = |p: &Path| {
        let p = p.to_owned();
        move |source| Error::Io { path: p, source }
    };
    let dir = path.parent().unwrap_or_else(|| Path::new("."));
    std::fs::create_dir_all(dir).map_err(io_err(dir))?;

    let file_name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "settings.toml".to_owned());
    let tmp = dir.join(format!(".{file_name}.tmp"));
    // A stale temp file may have other permissions; `mode` only applies when
    // the file is created.
    let _ = std::fs::remove_file(&tmp);

    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let result = (|| {
        let mut file = options.open(&tmp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        std::fs::rename(&tmp, path)
    })();
    if let Err(source) = result {
        let _ = std::fs::remove_file(&tmp);
        return Err(Error::Io {
            path: path.to_owned(),
            source,
        });
    }
    // Make the rename durable. Failure here only weakens crash safety.
    #[cfg(unix)]
    if let Ok(d) = std::fs::File::open(dir) {
        let _ = d.sync_all();
    }
    Ok(())
}
