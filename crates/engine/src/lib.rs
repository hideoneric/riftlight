//! Riftlight's engine: settings, the champ select import planner, and the
//! background runtime that connects the League Client, the game, Data
//! Dragon, the Riot API and the stats database to the UI.
//!
//! The UI starts the engine with [`Engine::start`] and talks to it only
//! through the two channels in [`EngineHandle`]: it sends [`Command`]s and
//! receives [`EngineEvent`]s. `async_channel` works from any executor, so
//! the UI never touches tokio.
//!
//! The library crates are re-exported ([`blitz`], [`lcu`], [`ddragon`],
//! [`riot_api`], [`live_client`], [`stats`]) so the app only needs this crate as a
//! dependency.

pub mod arena;
pub mod builds;
pub mod champ_select;
pub mod champion_page;
pub mod content;
mod error;
pub mod events;
mod game_load;
pub mod hud;
pub mod keybinds;
pub mod last_profile;
pub mod live_game;
pub mod lp_history;
pub mod match_analysis;
pub mod paths;
pub mod planner;
pub mod profile;
mod runtime;
pub mod settings;
pub mod update;

pub use rl_blitz as blitz;
pub use rl_ddragon as ddragon;
pub use rl_lcu as lcu;
pub use rl_live_client as live_client;
pub use rl_riot_api as riot_api;
pub use rl_stats as stats;

pub use builds::{BuildOrigin, Counters, SourcedBuild};
pub use champion_page::{ChampionPart, PartKey, PartRequest};
pub use error::{Error, Result};
pub use events::{
    ChampSelectMember, ChampSelectView, ChampionBuildView, Command, ConnectionState, EngineEvent,
    ImportReport, LiveGameSnapshot, MemberRank, Notification, NotificationLevel, RankView,
};
pub use hud::HudSettings;
pub use keybinds::{KeyChord, ScoreboardKeys};
pub use live_game::{
    ArenaBuild, AugmentTier, ChampionRecord, LiveMode, LiveRoster, RosterPlayer, TieredItem,
};
pub use paths::Paths;
pub use planner::{ImportParts, ImportPlan, PlanInput, plan_import};
pub use runtime::{
    Engine, EngineHandle, LIVE_POLL_INTERVAL, LIVE_PROBE_INTERVAL, RETRY_INTERVAL, uri,
};
pub use settings::{
    BlitzBuildTier, BuildSource, ChampSelectSettings, FlashKey, OverlaySettings, Settings,
};
