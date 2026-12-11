//! Champion builds and runes as Blitz.gg shows them on its website.
//!
//! This crate reads Blitz.gg's public, undocumented website data API: the
//! same unauthenticated JSON endpoints (`champion_builds_tags`,
//! `champion_postmatch_stats` under `data.v2.iesdev.com`) that the
//! blitz.gg champion pages fetch. It is not an official API and it may
//! change or break without notice; callers must treat every error as "no
//! build available" and fall back to other sources.
//!
//! Requests are kept small. Responses are cached in memory for two hours
//! (the website's own cache lifetime). Concurrent requests for the same key
//! share one fetch and its result, error included. A successful fetch
//! means at most one request per champion/role/queue and one stats request
//! per queue every two hours. A failed stats request is reused for
//! [`STATS_ERROR_BACKOFF`] (two minutes), so a stats outage adds at most one
//! request per queue in that window. A failed build request is retried by
//! the next call.
//! The client sends an honest `Riftlight/<version>` user agent.
//!
//! The data belongs to Blitz. Riftlight only uses it locally to show and
//! import a build for the player and does not store or redistribute it.
//! Test fixtures in this crate are synthetic.
//!
//! Entry points: [`BlitzClient::build`], [`BlitzClient::aram_build`],
//! [`BlitzClient::build_variants`], [`BlitzClient::most_popular_role`],
//! [`BlitzClient::champion_stats`], [`BlitzClient::champion_damage`] (damage
//! split and last patch's win rate, see [`damage`]),
//! [`BlitzClient::meta_stats`] (stats tables and tier lists of every mode,
//! see [`meta`]) and [`BlitzClient::champion_benchmarks`] (per-minute
//! averages, see [`postmatch`]). Decoding needs Data Dragon data passed in as
//! [`StaticRefs`]: rune rows, boots, item costs and the item groups from
//! [`exclusive_item_groups`]; see [`decode`] for the selection rules.

mod benchmarks;
mod cache;
mod client;
pub mod damage;
pub mod decode;
mod error;
mod items;
pub mod meta;
mod model;
mod pages;
pub mod postmatch;
pub mod raw;

pub use benchmarks::ChampionBenchmark;
pub use client::{
    BlitzClient, CACHE_TTL, DEFAULT_BASE_URL, DEFAULT_PRO_URL, DEFAULT_STATIC_URL,
    STATS_ERROR_BACKOFF, most_popular_role,
};
pub use damage::{ChampionDamage, DamageShare, damage_by_champion};
pub use decode::{
    Ranking, RuneRows, RuneSlot, STAT_SHARDS, StaticRefs, decode_build, decode_rune_page,
    skill_max_order, validate_rune_page,
};
pub use error::{Error, Result};
pub use items::{EXCLUSIVE_COMPONENTS, EXCLUSIVE_PASSIVES, ItemInfo, exclusive_item_groups};
pub use meta::{
    ArenaMeta, ChampionMeta, MasteryMeta, MetaQuery, MetaRows, MetaStats, MetaTable, RankFilter,
    StatsRegion, SynergyMeta, TierMeta,
};
pub use model::{
    BlitzBuild, BuildKey, BuildTier, ChampionRoleStats, Queue, Role, RunePage, SampleSizes,
};
pub use pages::{
    ArenaChampion, ArenaPick, Augment, AugmentMode, BuildFilter, BuildOptions, ChampionInsights,
    ClassicBuild, ClassicRune, DamageSplit, IdSet, ItemStat, KeystoneOption, Mastery, MasteryTree,
    MatchupStats, MayhemChampion, OtpBuildPlayer, OtpPlayer, PageBuild, PageStats, PreviousPatch,
    ProMatch, RuneStats, Sample, SynergyStats, build_options,
};
pub use postmatch::{Benchmark, benchmarks};
