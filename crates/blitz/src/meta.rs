//! Champion stats tables and tier lists for every game mode: the data
//! behind the website's "Champions" and "Tier List" pages.
//!
//! One [`MetaQuery`] names a table and its filters. The website loads these
//! endpoints (checked on 2026-11-23):
//!
//! | Table | Endpoint | Filters |
//! | --- | --- | --- |
//! | Ranked, ARAM, URF | `champion_postmatch_stats` | `queue_id`, `region`, `tier` (ranked only) |
//! | Mastery | `champion_postmatch_stats` with `mastery_stats` | `tier`, `region` |
//! | Synergies | `champion_synergies_stats` | `tier`, `region`, both roles |
//! | Arena | `arena_champions` | none |
//! | Arena 3v3 | `arena_trios` | none |
//! | ARAM Mayhem | `aram_mayhem_champions` | none (tiers only) |
//! | League Classic | `champion_cms_tierlist?queue_id=CLASSIC_5x5` | none (tiers only) |
//!
//! The endpoints without filters reject `region` with
//! `invalid_filter_combination`, so [`MetaQuery::new`] drops filters a
//! table does not take. Equal queries then share one cache entry.

use serde::Deserialize;

use crate::model::Role;
use crate::raw::flex;

/// Role rows with a smaller share of the champion's games are left out of
/// the ranked and mastery tables, as on the website.
pub const MIN_TABLE_ROLE_SHARE: f64 = 0.10;

/// Mastery levels of [`MasteryMeta::win_rates`], in order.
pub const MASTERY_LEVELS: [u32; 5] = [1, 5, 20, 50, 100];

/// Rank filter of the ranked tables (`tier=` in the API).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum RankFilter {
    /// Challenger only.
    Challenger,
    /// Grandmaster only.
    Grandmaster,
    /// Master and above.
    MasterPlus,
    /// Master only.
    Master,
    /// Diamond and above.
    DiamondPlus,
    /// Diamond only.
    Diamond,
    /// Emerald and above. The website's default.
    #[default]
    EmeraldPlus,
    /// Emerald only.
    Emerald,
    /// Platinum and above.
    PlatinumPlus,
    /// Platinum only.
    Platinum,
    /// Gold only.
    Gold,
    /// Silver only.
    Silver,
    /// Bronze only.
    Bronze,
    /// Iron only.
    Iron,
}

impl RankFilter {
    /// Every filter, in the order of the rank menu.
    pub const ALL: [RankFilter; 14] = [
        RankFilter::Challenger,
        RankFilter::Grandmaster,
        RankFilter::MasterPlus,
        RankFilter::Master,
        RankFilter::DiamondPlus,
        RankFilter::Diamond,
        RankFilter::EmeraldPlus,
        RankFilter::Emerald,
        RankFilter::PlatinumPlus,
        RankFilter::Platinum,
        RankFilter::Gold,
        RankFilter::Silver,
        RankFilter::Bronze,
        RankFilter::Iron,
    ];

    /// The `tier` value of the data API.
    pub fn api_value(self) -> &'static str {
        match self {
            RankFilter::Challenger => "CHALLENGER",
            RankFilter::Grandmaster => "GRANDMASTER",
            RankFilter::MasterPlus => "MASTER+",
            RankFilter::Master => "MASTER",
            RankFilter::DiamondPlus => "DIAMOND+",
            RankFilter::Diamond => "DIAMOND",
            RankFilter::EmeraldPlus => "EMERALD+",
            RankFilter::Emerald => "EMERALD",
            RankFilter::PlatinumPlus => "PLATINUM+",
            RankFilter::Platinum => "PLATINUM",
            RankFilter::Gold => "GOLD",
            RankFilter::Silver => "SILVER",
            RankFilter::Bronze => "BRONZE",
            RankFilter::Iron => "IRON",
        }
    }

    /// Display name ("Emerald+").
    pub fn label(self) -> &'static str {
        match self {
            RankFilter::Challenger => "Challenger",
            RankFilter::Grandmaster => "Grandmaster",
            RankFilter::MasterPlus => "Master+",
            RankFilter::Master => "Master",
            RankFilter::DiamondPlus => "Diamond+",
            RankFilter::Diamond => "Diamond",
            RankFilter::EmeraldPlus => "Emerald+",
            RankFilter::Emerald => "Emerald",
            RankFilter::PlatinumPlus => "Platinum+",
            RankFilter::Platinum => "Platinum",
            RankFilter::Gold => "Gold",
            RankFilter::Silver => "Silver",
            RankFilter::Bronze => "Bronze",
            RankFilter::Iron => "Iron",
        }
    }

    /// The ranked tier whose emblem stands for the filter (`"EMERALD"`).
    pub fn emblem(self) -> &'static str {
        self.api_value().trim_end_matches('+')
    }
}

/// Region filter (`region=` in the API).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum StatsRegion {
    /// All regions.
    #[default]
    World,
    /// North America.
    Na,
    /// Europe West.
    Euw,
    /// Europe Nordic and East.
    Eune,
    /// Korea.
    Kr,
    /// Brazil.
    Br,
    /// Latin America North.
    Lan,
    /// Latin America South.
    Las,
    /// Oceania.
    Oce,
    /// Russia.
    Ru,
    /// Turkey.
    Tr,
    /// Japan.
    Jp,
    /// Vietnam.
    Vn,
    /// Taiwan.
    Tw,
    /// Southeast Asia (the SG2 shard).
    Sg,
}

impl StatsRegion {
    /// Every region, in the order of the region menu.
    pub const ALL: [StatsRegion; 15] = [
        StatsRegion::World,
        StatsRegion::Na,
        StatsRegion::Euw,
        StatsRegion::Eune,
        StatsRegion::Kr,
        StatsRegion::Br,
        StatsRegion::Lan,
        StatsRegion::Las,
        StatsRegion::Oce,
        StatsRegion::Ru,
        StatsRegion::Tr,
        StatsRegion::Jp,
        StatsRegion::Vn,
        StatsRegion::Tw,
        StatsRegion::Sg,
    ];

    /// The `region` value of the data API.
    pub fn api_value(self) -> &'static str {
        match self {
            StatsRegion::World => "WORLD",
            StatsRegion::Na => "NA",
            StatsRegion::Euw => "EUW",
            StatsRegion::Eune => "EUNE",
            StatsRegion::Kr => "KR",
            StatsRegion::Br => "BR",
            StatsRegion::Lan => "LAN",
            StatsRegion::Las => "LAS",
            StatsRegion::Oce => "OCE",
            StatsRegion::Ru => "RU",
            StatsRegion::Tr => "TR",
            StatsRegion::Jp => "JP",
            StatsRegion::Vn => "VN",
            StatsRegion::Tw => "TW",
            StatsRegion::Sg => "SG",
        }
    }

    /// Display name ("World", "EUW").
    pub fn label(self) -> &'static str {
        match self {
            StatsRegion::World => "World",
            other => other.api_value(),
        }
    }
}

/// A stats table or tier list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MetaTable {
    /// Ranked Solo/Duo, one row per champion and role.
    Ranked,
    /// ARAM, one row per champion.
    Aram,
    /// URF, one row per champion.
    Urf,
    /// Ranked win rates by champion mastery.
    Mastery,
    /// Ranked duos: a champion in `role` with an ally in `ally`.
    Synergies {
        /// The first champion's role.
        role: Role,
        /// The ally's role.
        ally: Role,
    },
    /// Arena champions.
    Arena,
    /// Arena 3v3 trios.
    ArenaTrios,
    /// ARAM Mayhem tiers.
    AramMayhem,
    /// League Classic tiers per role.
    Classic,
}

impl MetaTable {
    /// Whether the table takes the rank filter.
    pub fn has_rank(self) -> bool {
        matches!(
            self,
            MetaTable::Ranked | MetaTable::Mastery | MetaTable::Synergies { .. }
        )
    }

    /// Whether the table takes the region filter.
    pub fn has_region(self) -> bool {
        self.has_rank() || matches!(self, MetaTable::Aram | MetaTable::Urf)
    }
}

/// A table with its filters. Build it with [`MetaQuery::new`], which drops
/// filters the table does not take.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct MetaQuery {
    /// The table.
    pub table: MetaTable,
    /// Rank filter; the default for tables without one.
    pub rank: RankFilter,
    /// Region filter; World for tables without one.
    pub region: StatsRegion,
}

impl MetaQuery {
    /// A query with the filters `table` takes; the others are reset.
    pub fn new(table: MetaTable, rank: RankFilter, region: StatsRegion) -> Self {
        MetaQuery {
            table,
            rank: if table.has_rank() {
                rank
            } else {
                RankFilter::default()
            },
            region: if table.has_region() {
                region
            } else {
                StatsRegion::World
            },
        }
    }

    /// Endpoint and query parameters of the data API.
    pub(crate) fn request(&self) -> (&'static str, Vec<(&'static str, String)>) {
        const STATS_COLUMNS: &str = "champion_id,champion_role_tier_filtered,\
individual_position,patch,champion_role_pickrate,win_rate,champion_ban_rate,lane_win_rate,\
previous_patch_stats,is_most_popular_role,role_pct_games,games";
        const MASTERY_COLUMNS: &str =
            "champion_id,individual_position,patch,win_rate,role_pct_games,mastery_stats";
        let rank = ("tier", self.rank.api_value().to_owned());
        let region = ("region", self.region.api_value().to_owned());
        match self.table {
            MetaTable::Ranked => (
                "champion_postmatch_stats",
                vec![
                    ("queue_id", "RANKED_SOLO_5X5".to_owned()),
                    region,
                    ("columns", STATS_COLUMNS.to_owned()),
                    rank,
                ],
            ),
            MetaTable::Aram | MetaTable::Urf => {
                let queue = if self.table == MetaTable::Aram {
                    "HOWLING_ABYSS_ARAM"
                } else {
                    "SUMMONERS_RIFT_URF"
                };
                (
                    "champion_postmatch_stats",
                    vec![
                        ("queue_id", queue.to_owned()),
                        region,
                        ("columns", STATS_COLUMNS.to_owned()),
                    ],
                )
            }
            MetaTable::Mastery => (
                "champion_postmatch_stats",
                vec![
                    ("queue_id", "RANKED_SOLO_5X5".to_owned()),
                    rank,
                    region,
                    ("columns", MASTERY_COLUMNS.to_owned()),
                ],
            ),
            MetaTable::Synergies { role, ally } => (
                "champion_synergies_stats",
                vec![
                    ("queue_id", "RANKED_SOLO_5X5".to_owned()),
                    rank,
                    region,
                    ("individual_position", role.api_value().to_owned()),
                    ("ally_individual_position", ally.api_value().to_owned()),
                ],
            ),
            MetaTable::Arena => ("arena_champions", Vec::new()),
            MetaTable::ArenaTrios => ("arena_trios", Vec::new()),
            MetaTable::AramMayhem => ("aram_mayhem_champions", Vec::new()),
            MetaTable::Classic => (
                "champion_cms_tierlist",
                vec![("queue_id", "CLASSIC_5x5".to_owned())],
            ),
        }
    }
}

/// One table's data.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MetaStats {
    /// Patch of the data as the API names it (`"16.23"`), if it says.
    pub patch: Option<String>,
    /// The rows; the variant matches the query's table.
    pub rows: MetaRows,
}

/// Rows of a [`MetaStats`], in the API's order.
#[derive(Debug, Clone, PartialEq)]
pub enum MetaRows {
    /// Ranked, ARAM and URF.
    Champions(Vec<ChampionMeta>),
    /// Mastery.
    Mastery(Vec<MasteryMeta>),
    /// Synergies.
    Synergies(Vec<SynergyMeta>),
    /// Arena (one champion per row) and Arena 3v3 (three per row).
    Arena(Vec<ArenaMeta>),
    /// ARAM Mayhem and League Classic: tiers only.
    Tiers(Vec<TierMeta>),
}

impl Default for MetaRows {
    fn default() -> Self {
        MetaRows::Champions(Vec::new())
    }
}

impl MetaRows {
    /// Number of rows.
    pub fn len(&self) -> usize {
        match self {
            MetaRows::Champions(r) => r.len(),
            MetaRows::Mastery(r) => r.len(),
            MetaRows::Synergies(r) => r.len(),
            MetaRows::Arena(r) => r.len(),
            MetaRows::Tiers(r) => r.len(),
        }
    }

    /// True when there are no rows.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// A champion (in a role, for ranked) in the ranked, ARAM or URF table.
#[derive(Debug, Clone, PartialEq)]
pub struct ChampionMeta {
    /// Champion key.
    pub champion_id: i64,
    /// Role; `None` in queues without roles.
    pub role: Option<Role>,
    /// Tier from 1 (S) to 5 (D).
    pub tier: Option<u8>,
    /// Win rate, 0..1.
    pub win_rate: f64,
    /// Win rate on the previous patch, when the API has it.
    pub previous_win_rate: Option<f64>,
    /// Ban rate, 0..1.
    pub ban_rate: f64,
    /// Pick rate of the champion in this role, 0..1.
    pub pick_rate: f64,
    /// Win rate of the lane phase, when the API has it.
    pub lane_win_rate: Option<f64>,
    /// Games.
    pub games: u64,
}

/// A champion in a role in the mastery table.
#[derive(Debug, Clone, PartialEq)]
pub struct MasteryMeta {
    /// Champion key.
    pub champion_id: i64,
    /// Role.
    pub role: Option<Role>,
    /// Win rate of players with at least each of [`MASTERY_LEVELS`].
    pub win_rates: [Option<f64>; 5],
}

impl MasteryMeta {
    /// Win rate at mastery 100+ minus win rate at mastery 5+.
    pub fn improvement(&self) -> Option<f64> {
        Some(self.win_rates[4]? - self.win_rates[1]?)
    }
}

/// A duo in the synergies table.
#[derive(Debug, Clone, PartialEq)]
pub struct SynergyMeta {
    /// First champion.
    pub champion_id: i64,
    /// First champion's role.
    pub role: Option<Role>,
    /// Ally.
    pub ally_id: i64,
    /// Ally's role.
    pub ally_role: Option<Role>,
    /// Tier from 1 (S) to 5 (D).
    pub tier: Option<u8>,
    /// Win rate of the duo, 0..1.
    pub win_rate: f64,
    /// Games of the duo.
    pub games: u64,
}

/// An Arena champion or an Arena 3v3 trio.
#[derive(Debug, Clone, PartialEq)]
pub struct ArenaMeta {
    /// One champion, or three for a trio.
    pub champion_ids: Vec<i64>,
    /// Tier from 1 (S) to 5 (D).
    pub tier: Option<u8>,
    /// Average placement (1 is best).
    pub avg_placement: f64,
    /// Share of games placed first, 0..1.
    pub top1: f64,
    /// Share of games placed first or second.
    pub top2: f64,
    /// Share of games placed in the top four.
    pub top4: f64,
    /// Pick rate, 0..1.
    pub pick_rate: f64,
    /// Games.
    pub games: u64,
}

/// A tier without stats (ARAM Mayhem, League Classic).
#[derive(Debug, Clone, PartialEq)]
pub struct TierMeta {
    /// Champion key. League Classic ids (60000 + key) are mapped to the
    /// champion's key.
    pub champion_id: i64,
    /// Role, for League Classic.
    pub role: Option<Role>,
    /// Tier from 1 (S) to 5 (D).
    pub tier: Option<u8>,
}

// ---------------------------------------------------------------- raw rows

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub(crate) struct RawMetaStats {
    #[serde(deserialize_with = "flex::id")]
    champion_id: i64,
    #[serde(deserialize_with = "flex::string")]
    individual_position: String,
    #[serde(deserialize_with = "flex::string")]
    patch: String,
    #[serde(deserialize_with = "flex::num")]
    games: f64,
    #[serde(deserialize_with = "flex::num")]
    win_rate: f64,
    #[serde(deserialize_with = "flex::num")]
    champion_role_pickrate: f64,
    #[serde(deserialize_with = "flex::num")]
    champion_ban_rate: f64,
    #[serde(deserialize_with = "flex::opt_num")]
    champion_role_tier_filtered: Option<f64>,
    #[serde(deserialize_with = "flex::opt_num")]
    lane_win_rate: Option<f64>,
    #[serde(deserialize_with = "flex::opt_num")]
    role_pct_games: Option<f64>,
    #[serde(deserialize_with = "flex::lenient")]
    previous_patch_stats: Option<RawPrevious>,
    #[serde(deserialize_with = "flex::lenient")]
    mastery_stats: Option<std::collections::HashMap<String, RawMastery>>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct RawPrevious {
    #[serde(deserialize_with = "flex::opt_num")]
    win_rate: Option<f64>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct RawMastery {
    #[serde(deserialize_with = "flex::opt_num")]
    win_rate: Option<f64>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub(crate) struct RawSynergy {
    #[serde(deserialize_with = "flex::id")]
    champion_id: i64,
    #[serde(deserialize_with = "flex::id")]
    ally_champion_id: i64,
    #[serde(deserialize_with = "flex::string")]
    individual_position: String,
    #[serde(deserialize_with = "flex::string")]
    ally_individual_position: String,
    #[serde(deserialize_with = "flex::string")]
    patch: String,
    #[serde(deserialize_with = "flex::opt_num")]
    synergy_tier: Option<f64>,
    #[serde(deserialize_with = "flex::num")]
    win_rate: f64,
    #[serde(deserialize_with = "flex::num")]
    games: f64,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub(crate) struct RawArena {
    #[serde(deserialize_with = "flex::string")]
    champion_id: String,
    #[serde(deserialize_with = "flex::string")]
    champion_ids: String,
    #[serde(deserialize_with = "flex::string")]
    patch: String,
    #[serde(deserialize_with = "flex::lenient")]
    stats: RawArenaStats,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct RawArenaStats {
    #[serde(deserialize_with = "flex::opt_num")]
    tier: Option<f64>,
    #[serde(deserialize_with = "flex::num")]
    avg_placement: f64,
    #[serde(deserialize_with = "flex::num")]
    top_1_percent: f64,
    #[serde(deserialize_with = "flex::num")]
    top_2_percent: f64,
    #[serde(deserialize_with = "flex::num")]
    top_4_percent: f64,
    #[serde(deserialize_with = "flex::num")]
    pick_rate: f64,
    #[serde(deserialize_with = "flex::num")]
    num_games: f64,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub(crate) struct RawClassic {
    #[serde(deserialize_with = "flex::id")]
    champion_id: i64,
    #[serde(deserialize_with = "flex::lenient")]
    roles: Vec<RawClassicRole>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct RawClassicRole {
    #[serde(deserialize_with = "flex::string")]
    role: String,
    #[serde(deserialize_with = "flex::opt_num")]
    tier: Option<f64>,
}

// ---------------------------------------------------------------- conversion

fn tier_of(value: Option<f64>) -> Option<u8> {
    value.filter(|t| (1.0..=5.0).contains(t)).map(|t| t as u8)
}

fn count(value: f64) -> u64 {
    value.max(0.0) as u64
}

/// The most common non-empty patch of `patches`.
fn common_patch<'a>(patches: impl Iterator<Item = &'a str>) -> Option<String> {
    let mut counts: Vec<(&str, usize)> = Vec::new();
    for patch in patches.filter(|p| !p.is_empty()) {
        match counts.iter_mut().find(|(p, _)| *p == patch) {
            Some((_, n)) => *n += 1,
            None => counts.push((patch, 1)),
        }
    }
    counts
        .into_iter()
        .max_by_key(|(_, n)| *n)
        .map(|(p, _)| p.to_owned())
}

/// Ranked, ARAM and URF rows. Ranked keeps role rows with at least
/// [`MIN_TABLE_ROLE_SHARE`] of the champion's games; the other queues keep
/// the combined `ALL` rows.
pub(crate) fn convert_champions(table: MetaTable, rows: Vec<RawMetaStats>) -> MetaStats {
    let patch = common_patch(rows.iter().map(|r| r.patch.as_str()));
    let ranked = table == MetaTable::Ranked;
    let rows = rows
        .into_iter()
        .filter(|r| r.champion_id > 0)
        .filter_map(|r| {
            let role = Role::from_name(&r.individual_position);
            if ranked {
                role?;
                if r.role_pct_games.unwrap_or(1.0) < MIN_TABLE_ROLE_SHARE {
                    return None;
                }
            } else if role.is_some() {
                return None;
            }
            Some(ChampionMeta {
                champion_id: r.champion_id,
                role,
                tier: tier_of(r.champion_role_tier_filtered),
                win_rate: r.win_rate,
                previous_win_rate: r.previous_patch_stats.and_then(|p| p.win_rate),
                ban_rate: r.champion_ban_rate,
                pick_rate: r.champion_role_pickrate,
                lane_win_rate: r.lane_win_rate,
                games: count(r.games),
            })
        })
        .collect();
    MetaStats {
        patch,
        rows: MetaRows::Champions(rows),
    }
}

/// Mastery rows that have win rates at mastery 5+ and 100+, for roles with
/// at least [`MIN_TABLE_ROLE_SHARE`] of the champion's games.
pub(crate) fn convert_mastery(rows: Vec<RawMetaStats>) -> MetaStats {
    let patch = common_patch(rows.iter().map(|r| r.patch.as_str()));
    let rows = rows
        .into_iter()
        .filter(|r| r.champion_id > 0)
        .filter(|r| r.role_pct_games.unwrap_or(1.0) >= MIN_TABLE_ROLE_SHARE)
        .filter_map(|r| {
            let levels = r.mastery_stats?;
            let win_rates =
                MASTERY_LEVELS.map(|level| levels.get(&level.to_string()).and_then(|m| m.win_rate));
            let row = MasteryMeta {
                champion_id: r.champion_id,
                role: Role::from_name(&r.individual_position),
                win_rates,
            };
            row.improvement().is_some().then_some(row)
        })
        .collect();
    MetaStats {
        patch,
        rows: MetaRows::Mastery(rows),
    }
}

pub(crate) fn convert_synergies(rows: Vec<RawSynergy>) -> MetaStats {
    let patch = common_patch(rows.iter().map(|r| r.patch.as_str()));
    let rows = rows
        .into_iter()
        .filter(|r| r.champion_id > 0 && r.ally_champion_id > 0)
        .map(|r| SynergyMeta {
            champion_id: r.champion_id,
            role: Role::from_name(&r.individual_position),
            ally_id: r.ally_champion_id,
            ally_role: Role::from_name(&r.ally_individual_position),
            tier: tier_of(r.synergy_tier),
            win_rate: r.win_rate,
            games: count(r.games),
        })
        .collect();
    MetaStats {
        patch,
        rows: MetaRows::Synergies(rows),
    }
}

/// Champion ids from `"35"` or a trio's `"1:83:427"`.
fn arena_ids(single: &str, many: &str) -> Vec<i64> {
    let text = if many.is_empty() { single } else { many };
    text.split([':', ','])
        .filter_map(|p| p.trim().parse().ok())
        .filter(|&id| id > 0)
        .collect()
}

pub(crate) fn convert_arena(rows: Vec<RawArena>) -> MetaStats {
    let patch = common_patch(rows.iter().map(|r| r.patch.as_str()));
    let rows = rows
        .into_iter()
        .filter_map(|r| {
            let champion_ids = arena_ids(&r.champion_id, &r.champion_ids);
            (!champion_ids.is_empty()).then(|| ArenaMeta {
                champion_ids,
                tier: tier_of(r.stats.tier),
                avg_placement: r.stats.avg_placement,
                top1: r.stats.top_1_percent,
                top2: r.stats.top_2_percent,
                top4: r.stats.top_4_percent,
                pick_rate: r.stats.pick_rate,
                games: count(r.stats.num_games),
            })
        })
        .collect();
    MetaStats {
        patch,
        rows: MetaRows::Arena(rows),
    }
}

pub(crate) fn convert_mayhem(rows: Vec<RawArena>) -> MetaStats {
    let patch = common_patch(rows.iter().map(|r| r.patch.as_str()));
    let rows = rows
        .into_iter()
        .filter_map(|r| {
            let champion_id = r
                .champion_id
                .trim()
                .parse()
                .ok()
                .filter(|&id: &i64| id > 0)?;
            Some(TierMeta {
                champion_id,
                role: None,
                tier: tier_of(r.stats.tier),
            })
        })
        .collect();
    MetaStats {
        patch,
        rows: MetaRows::Tiers(rows),
    }
}

/// League Classic uses its own champion ids, 60000 plus the champion's
/// key (60001 is Annie). One row per champion and role.
pub(crate) fn convert_classic(rows: Vec<RawClassic>) -> MetaStats {
    let rows = rows
        .into_iter()
        .filter(|r| r.champion_id > 0)
        .flat_map(|r| {
            let champion_id = if r.champion_id > 60_000 {
                r.champion_id - 60_000
            } else {
                r.champion_id
            };
            r.roles.into_iter().map(move |role| TierMeta {
                champion_id,
                role: Role::from_name(&role.role),
                tier: tier_of(role.tier),
            })
        })
        .collect();
    MetaStats {
        patch: None,
        rows: MetaRows::Tiers(rows),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn queries_drop_filters_the_table_does_not_take() {
        let q = MetaQuery::new(MetaTable::Arena, RankFilter::Iron, StatsRegion::Kr);
        assert_eq!(q.rank, RankFilter::EmeraldPlus);
        assert_eq!(q.region, StatsRegion::World);
        let q = MetaQuery::new(MetaTable::Aram, RankFilter::Iron, StatsRegion::Kr);
        assert_eq!(q.rank, RankFilter::EmeraldPlus);
        assert_eq!(q.region, StatsRegion::Kr);
        let q = MetaQuery::new(MetaTable::Ranked, RankFilter::Iron, StatsRegion::Kr);
        assert_eq!((q.rank, q.region), (RankFilter::Iron, StatsRegion::Kr));
        assert_eq!(q.request().1.len(), 4);
        assert!(
            MetaQuery::new(MetaTable::Arena, RankFilter::Iron, StatsRegion::Kr)
                .request()
                .1
                .is_empty()
        );
    }

    #[test]
    fn arena_ids_read_singles_and_trios() {
        assert_eq!(arena_ids("35", ""), vec![35]);
        assert_eq!(arena_ids("", "1:83:427"), vec![1, 83, 427]);
        assert!(arena_ids("x", "").is_empty());
    }

    #[test]
    fn rank_emblems_drop_the_plus() {
        assert_eq!(RankFilter::EmeraldPlus.emblem(), "EMERALD");
        assert_eq!(RankFilter::Grandmaster.emblem(), "GRANDMASTER");
    }

    #[test]
    fn common_patch_ignores_empty_values() {
        assert_eq!(
            common_patch(["16.22", "", "16.23", "16.23"].into_iter()),
            Some("16.23".to_owned())
        );
        assert_eq!(common_patch(["", ""].into_iter()), None);
    }
}
