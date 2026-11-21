//! Local match statistics for Riftlight.
//!
//! [`StatsDb`] stores a few facts per player of each ranked match (champion,
//! role, result, spells, rune page, starting items, purchases and skill
//! order) in SQLite, and aggregates them per patch, champion and role into
//! builds, tier lists and matchups. [`Crawler`] fills it from the apex ladder
//! with the user's Riot API key. [`Overrides`] holds hand-written builds that
//! win over computed ones.
//!
//! # Ranking
//!
//! - Build options (rune pages, spell pairs, item paths, skill orders) are
//!   ranked by games, with ties broken by the Wilson lower bound of the win
//!   rate ([`rank_choices`]).
//! - Tier lists sort by [`tier_score`] and grade by percentile
//!   ([`TIER_PERCENTILES`]).
//! - Pick rate is `games / (2 * matches with that role)`, ban rate is
//!   `matches with the champion banned / matches in the patch`.

mod aggregate;
mod classify;
mod crawler;
mod db;
mod error;
mod ingest;
mod model;
mod overrides;

pub use aggregate::{
    MAX_CHOICES, PICK_RATE_WEIGHT, SITUATIONAL_ITEMS, TIER_PERCENTILES, WILSON_Z, rank_choices,
    skill_max_order, tier_for_position, tier_score, wilson_lower_bound,
};
pub use classify::{ItemClassifier, ItemSets};
pub use crawler::{CrawlProgress, CrawlState, Crawler, CrawlerConfig, RANKED_SOLO_QUEUE};
pub use db::{IngestOutcome, StatsConfig, StatsDb};
pub use error::{Error, Result};
pub use ingest::{
    REMAKE_MAX_SECS, STARTING_ITEMS_WINDOW_MS, SUMMONERS_RIFT, TimelineFacts, timeline_facts,
};
pub use model::{
    Build, ChampionAggregate, ChampionStats, Choice, Matchup, ParseError, Role, RunePage, Skill,
    TierEntry, TierGrade,
};
pub use overrides::Overrides;
pub use tokio_util::sync::CancellationToken;
