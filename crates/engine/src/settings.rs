//! User settings, stored as TOML at `<config>/settings.toml`.
//!
//! Every field has a default, so an old or partial file still loads and
//! unknown keys are ignored. [`Settings::save`] writes a temporary file and
//! renames it over the old one, so a crash never leaves a half-written file.
//! On Unix the file is created with mode `0600` because it may hold the Riot
//! API key.
//!
//! When [`Settings::api_key_in_keychain`] is set, the key is kept in the
//! system keychain instead (the app stores and reads it) and never written
//! to the file.
//!
//! The `RIOT_API_KEY` environment variable overrides the key from the file
//! (see [`Settings::api_key`]). The environment value is never copied into
//! [`Settings`], so saving never writes it to disk.

use std::fmt;
use std::io::Write;
use std::path::Path;

use rl_blitz::{BuildTier, DEFAULT_BASE_URL, RankFilter};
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

    /// The rank filter of champion page requests that use this build pool
    /// ([`BuildTier::for_rank`] maps it back).
    pub fn rank_filter(self) -> RankFilter {
        match self {
            BlitzBuildTier::Standard => RankFilter::PlatinumPlus,
            BlitzBuildTier::Pro => RankFilter::MasterPlus,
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
    /// Show the in-game overlay windows during games.
    pub enabled: bool,
    /// Objective respawn timers on the minimap.
    pub objective_timers: bool,
    /// Manual camp timers in the timer panel.
    pub camp_timers: bool,
    /// Ultimate rank of allies, from their levels (cooldowns are not
    /// available without reading game memory).
    pub ultimate_timers: bool,
    /// Arena item tier list.
    pub arena_items: bool,
    /// Overlay size in percent (50 to 200).
    pub ui_scale_pct: u16,
    /// Background transparency of overlay panels in percent.
    pub bg_transparency_pct: u8,
    /// Background transparency of the panel under the pointer in percent.
    pub hover_transparency_pct: u8,
    /// Show the lock and gear of the benchmark box only under the pointer.
    pub hide_controls: bool,
}

impl Default for OverlaySettings {
    fn default() -> Self {
        OverlaySettings {
            enabled: false,
            objective_timers: true,
            camp_timers: true,
            ultimate_timers: true,
            arena_items: true,
            ui_scale_pct: 100,
            bg_transparency_pct: 30,
            hover_transparency_pct: 0,
            hide_controls: true,
        }
    }
}

/// Champion select options and the favorites Riftlight remembers.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ChampSelectSettings {
    /// Bring Riftlight's window to the front when champ select starts.
    pub focus_window: bool,
    /// Champions the player banned, newest first.
    pub favorite_bans: Vec<i64>,
    /// Champions the player picked on Summoner's Rift, newest first.
    pub favorite_picks: Vec<i64>,
    /// Champions the player picked in Arena, newest first.
    pub favorite_arena: Vec<i64>,
}

impl OverlaySettings {
    /// [`Self::ui_scale_pct`] as a factor, clamped to 0.5 to 2.0.
    pub fn ui_scale(&self) -> f32 {
        f32::from(self.ui_scale_pct.clamp(50, 200)) / 100.0
    }

    /// Opacity of panel backgrounds from 0 to 1 (100% transparency is 0).
    pub fn bg_opacity(&self) -> f32 {
        1.0 - f32::from(self.bg_transparency_pct.min(100)) / 100.0
    }

    /// [`Self::bg_opacity`] of the panel under the pointer.
    pub fn hover_opacity(&self) -> f32 {
        1.0 - f32::from(self.hover_transparency_pct.min(100)) / 100.0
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
    /// Riot API key from the file, or from the system keychain when
    /// [`Settings::api_key_in_keychain`] is set. Use [`Settings::api_key`]
    /// to also honor the environment variable.
    pub riot_api_key: Option<ApiKey>,
    /// The API key lives in the system keychain. The app reads it from
    /// there at startup and [`Settings::save`] leaves it out of the file.
    pub api_key_in_keychain: bool,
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
    /// Per-overlay switches and options from the Overlays list.
    pub overlays: OverlayOptions,
    /// League accounts that logged in on this computer, newest first.
    /// The engine adds the logged-in account; the Account page can remove
    /// one.
    pub seen_accounts: Vec<SeenAccount>,
    /// Champion select options and favorites.
    pub champ_select: ChampSelectSettings,
    /// The first-run setup dialog was finished or skipped. A new install
    /// starts with `false`. A settings file from before the dialog existed
    /// lacks the key and loads as `true`, so people who already use
    /// Riftlight do not see it.
    #[serde(default = "old_files_finished_setup")]
    pub onboarding_done: bool,
    /// Ask GitHub for a newer Riftlight release at startup.
    pub check_for_updates: bool,
    /// Riftlight version whose changelog was opened last. The title bar
    /// marks the changelog button until it is the running version.
    pub changelog_seen: String,
}

/// `onboarding_done` for a settings file that does not have the key.
fn old_files_finished_setup() -> bool {
    true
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
            api_key_in_keychain: false,
            locale: "en_US".to_owned(),
            overlay: OverlaySettings::default(),
            crawler_enabled: false,
            build_source: BuildSource::default(),
            blitz_base_url: DEFAULT_BASE_URL.to_owned(),
            blitz_build_tier: BlitzBuildTier::default(),
            overlays: OverlayOptions::default(),
            seen_accounts: Vec::new(),
            champ_select: ChampSelectSettings::default(),
            onboarding_done: false,
            check_for_updates: true,
            changelog_seen: String::new(),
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
    /// The API key is left out when it lives in the system keychain.
    pub fn save(&self, path: &Path) -> Result<()> {
        let text = if self.api_key_in_keychain && self.riot_api_key.is_some() {
            let without_key = Settings {
                riot_api_key: None,
                ..self.clone()
            };
            toml::to_string_pretty(&without_key)?
        } else {
            toml::to_string_pretty(self)?
        };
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

    /// Puts `account` first in [`Settings::seen_accounts`], replacing the
    /// entry with the same PUUID, and keeps at most [`MAX_SEEN_ACCOUNTS`].
    /// Returns false, and changes nothing, when the account is already
    /// first and only `last_seen` differs, so repeated summoner updates do
    /// not rewrite the settings file.
    pub fn remember_account(&mut self, account: SeenAccount) -> bool {
        if account.puuid.is_empty() {
            return false;
        }
        if let Some(first) = self.seen_accounts.first()
            && *first
                == (SeenAccount {
                    last_seen: first.last_seen,
                    ..account.clone()
                })
        {
            return false;
        }
        let old = self.seen_accounts.clone();
        self.seen_accounts.retain(|a| a.puuid != account.puuid);
        self.seen_accounts.insert(0, account);
        self.seen_accounts.truncate(MAX_SEEN_ACCOUNTS);
        self.seen_accounts != old
    }
}

/// Most accounts kept in [`Settings::seen_accounts`].
pub const MAX_SEEN_ACCOUNTS: usize = 12;

/// A League account that logged in on this computer.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SeenAccount {
    /// Riot PUUID.
    pub puuid: String,
    /// Riot ID name part.
    pub game_name: String,
    /// Riot ID tag part, without `#`.
    pub tag_line: String,
    /// Profile icon id at the last login.
    pub profile_icon_id: i64,
    /// Summoner level at the last login.
    pub summoner_level: u64,
    /// Last login, Unix seconds.
    pub last_seen: u64,
}

impl SeenAccount {
    /// `Name#TAG`, or the name alone when the tag is empty.
    pub fn riot_id(&self) -> String {
        if self.tag_line.is_empty() {
            self.game_name.clone()
        } else {
            format!("{}#{}", self.game_name, self.tag_line)
        }
    }
}

/// Size of the objective notification.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum OverlaySize {
    /// Small.
    Small,
    /// Medium.
    #[default]
    Medium,
    /// Large.
    Large,
}

impl OverlaySize {
    /// Factor on the size at [`OverlaySize::Medium`].
    pub fn scale(self) -> f32 {
        match self {
            OverlaySize::Small => 0.8,
            OverlaySize::Medium => 1.0,
            OverlaySize::Large => 1.25,
        }
    }
}

/// How much an overlay shows.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DisplayMode {
    /// Every detail.
    #[default]
    Full,
    /// A smaller panel with the main value only.
    Compact,
}

/// When the skill order overlay shows.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SkillOrderMode {
    /// Always on screen.
    #[default]
    Static,
    /// Only while a skill point is unspent.
    OnLevelUp,
}

/// Rank whose averages the benchmarking overlay compares against.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum BenchmarkDivision {
    /// Iron.
    Iron,
    /// Bronze.
    Bronze,
    /// Silver.
    Silver,
    /// Gold.
    Gold,
    /// Platinum.
    #[default]
    Platinum,
    /// Emerald.
    Emerald,
    /// Diamond.
    Diamond,
    /// Master.
    Master,
    /// Grandmaster.
    Grandmaster,
    /// Challenger.
    Challenger,
}

impl BenchmarkDivision {
    /// The Blitz.gg `tier` filter for this division's averages.
    pub fn blitz_tier(self) -> &'static str {
        match self {
            BenchmarkDivision::Iron => "IRON",
            BenchmarkDivision::Bronze => "BRONZE",
            BenchmarkDivision::Silver => "SILVER",
            BenchmarkDivision::Gold => "GOLD",
            BenchmarkDivision::Platinum => "PLATINUM",
            BenchmarkDivision::Emerald => "EMERALD",
            BenchmarkDivision::Diamond => "DIAMOND",
            BenchmarkDivision::Master => "MASTER",
            BenchmarkDivision::Grandmaster => "GRANDMASTER",
            BenchmarkDivision::Challenger => "CHALLENGER",
        }
    }

    /// Every division, lowest first.
    pub const ALL: [BenchmarkDivision; 10] = [
        BenchmarkDivision::Iron,
        BenchmarkDivision::Bronze,
        BenchmarkDivision::Silver,
        BenchmarkDivision::Gold,
        BenchmarkDivision::Platinum,
        BenchmarkDivision::Emerald,
        BenchmarkDivision::Diamond,
        BenchmarkDivision::Master,
        BenchmarkDivision::Grandmaster,
        BenchmarkDivision::Challenger,
    ];

    /// Display name ("Platinum").
    pub fn label(self) -> &'static str {
        match self {
            BenchmarkDivision::Iron => "Iron",
            BenchmarkDivision::Bronze => "Bronze",
            BenchmarkDivision::Silver => "Silver",
            BenchmarkDivision::Gold => "Gold",
            BenchmarkDivision::Platinum => "Platinum",
            BenchmarkDivision::Emerald => "Emerald",
            BenchmarkDivision::Diamond => "Diamond",
            BenchmarkDivision::Master => "Master",
            BenchmarkDivision::Grandmaster => "Grandmaster",
            BenchmarkDivision::Challenger => "Challenger",
        }
    }
}

/// Objective spawn reminders. The switch is
/// [`OverlaySettings::objective_timers`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ObjectiveNotifications {
    /// Size of the notification.
    pub size: OverlaySize,
    /// How long a notification stays, in seconds. Files from before 0.1.14
    /// have a `duration_secs` instead. It had no effect and its default was
    /// 10, so it is not read.
    pub show_secs: u32,
    /// Remind this many seconds before an objective spawns, one entry per
    /// reminder.
    pub reminders_secs: Vec<u32>,
}

impl Default for ObjectiveNotifications {
    fn default() -> Self {
        ObjectiveNotifications {
            size: OverlaySize::Medium,
            show_secs: 5,
            reminders_secs: vec![60],
        }
    }
}

/// CS, gold and KDA compared with a rank's averages.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct BenchmarkingOverlay {
    /// Show the overlay.
    pub enabled: bool,
    /// Full or compact panel.
    pub display_mode: DisplayMode,
    /// Rank to compare against.
    pub division: BenchmarkDivision,
    /// Stay on screen, not only while the scoreboard is open.
    pub always_visible: bool,
    /// Show KDA.
    pub kda: bool,
    /// Show CS per minute.
    pub cs_per_minute: bool,
    /// Show gold per minute.
    pub gold_per_minute: bool,
    /// Show kill participation.
    pub kill_participation: bool,
    /// Show champion level.
    pub champion_level: bool,
}

impl Default for BenchmarkingOverlay {
    fn default() -> Self {
        BenchmarkingOverlay {
            enabled: true,
            display_mode: DisplayMode::Full,
            division: BenchmarkDivision::Platinum,
            always_visible: true,
            kda: true,
            cs_per_minute: true,
            gold_per_minute: false,
            kill_participation: false,
            champion_level: false,
        }
    }
}

/// Switches and options of each overlay in the Overlays list. Objective
/// notifications and minimap timers use the switches in
/// [`OverlaySettings`] (`objective_timers`, `camp_timers`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct OverlayOptions {
    /// Objective notification options.
    pub objective_notifications: ObjectiveNotifications,
    /// ARAM health relic respawn timers.
    pub aram_health_timers: bool,
    /// Augment tiers while picking augments.
    pub augment_stats: bool,
    /// Benchmarking overlay.
    pub benchmarking: BenchmarkingOverlay,
    /// Jungle clear route.
    pub jungle_pathing: bool,
    /// Full or compact jungle route.
    pub jungle_pathing_mode: DisplayMode,
    /// Gold value of both teams' items.
    pub item_value_difference: bool,
    /// Player cards on the loading screen.
    pub loading_screen: bool,
    /// Keep minimap timers on screen, not only while a camp is down.
    pub minimap_timers_always_visible: bool,
    /// Skill order reminder.
    pub skill_order: bool,
    /// When the skill order shows.
    pub skill_order_mode: SkillOrderMode,
    /// Remind to use the trinket when it is ready.
    pub trinket_reminder: bool,
}

impl Default for OverlayOptions {
    fn default() -> Self {
        OverlayOptions {
            objective_notifications: ObjectiveNotifications::default(),
            aram_health_timers: true,
            augment_stats: true,
            benchmarking: BenchmarkingOverlay::default(),
            jungle_pathing: true,
            jungle_pathing_mode: DisplayMode::Full,
            item_value_difference: true,
            loading_screen: true,
            minimap_timers_always_visible: true,
            skill_order: true,
            skill_order_mode: SkillOrderMode::Static,
            trinket_reminder: true,
        }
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
pub(crate) fn write_private_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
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
