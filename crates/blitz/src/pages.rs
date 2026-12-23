//! Champion page data beyond builds: full stats rows, matchups, synergies,
//! one-trick players, item stats, pro matches, Arena, ARAM Mayhem and
//! League Classic data, augment names and champion insights.
//!
//! These are the queries the blitz.gg champion pages make (found in the
//! website's own requests). Every response is cached by URL for
//! [`crate::CACHE_TTL`]; a failure is reused for
//! [`crate::STATS_ERROR_BACKOFF`]. As with builds, the API is undocumented
//! and callers must treat every error as "no data".

use std::collections::HashMap;
use std::sync::Arc;

use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::client::BlitzClient;
use crate::decode::{Ranking, StaticRefs, decode_build, decode_rune_page};
use crate::error::{Error, Result};
use crate::meta::RankFilter;
use crate::model::{BlitzBuild, BuildKey, ChampionRoleStats, Queue, Role, RunePage};
use crate::raw::{RawBuild, RawKeystone, RawRoleStats, flex};

/// Columns of the full stats query the champion pages send.
const PAGE_STATS_COLUMNS: &str = "champion_id,individual_position,patch,games,win_rate,pick_rate,\
champion_ban_rate,champion_role_tier,role_pct_games,is_most_popular_role,total_num_games,\
strong_against,weak_against,lane_win_rate,postmatch_damage,previous_patch_stats";

// ---------------------------------------------------------------- public types

/// A champion's stats in one role with the extra columns of the page
/// header: lane win rate, the previous patch and damage dealt.
#[derive(Debug, Clone, PartialEq)]
pub struct PageStats {
    /// The columns the tier list uses too.
    pub stats: ChampionRoleStats,
    /// Share of lanes won at 14 minutes, `None` for the combined row.
    pub lane_win_rate: Option<f64>,
    /// The same row on the previous patch.
    pub previous: Option<PreviousPatch>,
    /// Damage dealt to champions, summed over all games.
    pub damage: Option<DamageSplit>,
}

/// Stats of the previous patch, for the "Win Rate Change" cell.
#[derive(Debug, Clone, PartialEq)]
pub struct PreviousPatch {
    pub patch: String,
    pub games: u64,
    pub win_rate: f64,
    pub ban_rate: f64,
}

/// Damage dealt to champions by type.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DamageSplit {
    pub physical: f64,
    pub magic: f64,
    pub true_damage: f64,
}

impl DamageSplit {
    /// Shares of physical, magic and true damage, summing to 1. `None`
    /// when no damage was recorded.
    pub fn shares(&self) -> Option<[f64; 3]> {
        let total = self.physical + self.magic + self.true_damage;
        (total > 0.0).then(|| {
            [
                self.physical / total,
                self.magic / total,
                self.true_damage / total,
            ]
        })
    }
}

/// How a champion does against one lane opponent.
#[derive(Debug, Clone, PartialEq)]
pub struct MatchupStats {
    pub opponent_id: i64,
    pub games: u64,
    pub win_rate: f64,
    /// Share of lanes won, when the API has it.
    pub lane_win_rate: Option<f64>,
    /// The champion's own win rate in the role, the baseline for "pp".
    pub champion_win_rate: f64,
    /// Matchup tier from 1 (best) to 5.
    pub tier: Option<u8>,
    pub patch: String,
}

impl MatchupStats {
    /// Win rate in this matchup minus the champion's own (0.045 = 4.5 pp).
    pub fn pp(&self) -> f64 {
        self.win_rate - self.champion_win_rate
    }
}

/// How a champion does with one ally in another role.
#[derive(Debug, Clone, PartialEq)]
pub struct SynergyStats {
    pub ally_id: i64,
    pub ally_role: Option<Role>,
    pub games: u64,
    pub win_rate: f64,
    /// Win rate together minus the champion's own.
    pub win_rate_delta: f64,
    /// Synergy tier from 1 (best) to 5.
    pub tier: Option<u8>,
    pub patch: String,
}

/// A player who mostly plays one champion.
#[derive(Debug, Clone, PartialEq)]
pub struct OtpPlayer {
    pub game_name: String,
    pub tag_line: String,
    /// Platform such as `EUW1` or `KR`.
    pub region: String,
    /// `CHALLENGER`, `MASTER`, ...
    pub rank_tier: String,
    /// `I` to `IV`; ignored for apex tiers.
    pub rank_division: String,
    pub league_points: i64,
    pub games: u64,
    /// Share of the player's games on the champion.
    pub champion_share: f64,
    pub win_rate: f64,
    /// The website's one-trick score from 0 to 1.
    pub otp_score: f64,
    pub keystone_id: i64,
}

/// One item's results on a champion in a role.
#[derive(Debug, Clone, PartialEq)]
pub struct ItemStat {
    pub item_id: i64,
    pub games: u64,
    pub win_rate: f64,
    /// Share of the champion's games that bought it.
    pub pick_rate: f64,
    /// Win rate of the same games before the item was bought.
    pub pre_buy_win_rate: f64,
}

impl ItemStat {
    /// Win rate after buying minus win rate before (0.009 = +0.9).
    pub fn impact(&self) -> f64 {
        self.win_rate - self.pre_buy_win_rate
    }
}

/// A professional player's ranked game on the champion.
#[derive(Debug, Clone, PartialEq)]
pub struct ProMatch {
    pub player: String,
    pub team: String,
    /// Platform of the game, e.g. `EUW1`.
    pub region: String,
    /// Game start, Unix milliseconds.
    pub timestamp_ms: i64,
    pub duration_secs: i64,
    pub win: bool,
    pub kills: i64,
    pub deaths: i64,
    pub assists: i64,
    pub champion_id: i64,
    pub opponent_id: i64,
    /// Lane such as `MIDDLE`.
    pub lane: String,
    /// Final items, trinket included.
    pub items: Vec<i64>,
    /// Keystone, three primary runes and two secondary runes.
    pub runes: Vec<i64>,
    pub primary_tree: i64,
    pub secondary_tree: i64,
    pub spells: Vec<i64>,
    /// Items in purchase order.
    pub build_path: Vec<i64>,
    /// Skill slot per level, 1 = Q to 4 = R.
    pub skill_order: Vec<u8>,
}

/// Arena results of one augment, item or skill order.
#[derive(Debug, Clone, PartialEq)]
pub struct ArenaPick {
    pub id: i64,
    pub games: u64,
    pub pick_rate: f64,
    pub avg_place: f64,
    pub top1: f64,
    pub top4: f64,
    /// Tier from 1 (best) to 5.
    pub tier: Option<u8>,
}

/// A champion's Arena page.
#[derive(Debug, Clone, PartialEq)]
pub struct ArenaChampion {
    pub patch: String,
    pub games: u64,
    pub pick_rate: f64,
    pub avg_place: f64,
    pub top1: f64,
    pub top4: f64,
    pub tier: Option<u8>,
    /// Most picked first.
    pub augments: Vec<ArenaPick>,
    /// Most picked first.
    pub items: Vec<ArenaPick>,
    /// Duo partners by champion key, most picked first.
    pub teammates: Vec<ArenaPick>,
    /// The most played skill order.
    pub skill_order: Vec<u8>,
}

/// A champion's ARAM Mayhem augment tiers.
#[derive(Debug, Clone, PartialEq)]
pub struct MayhemChampion {
    pub patch: String,
    pub tier: Option<u8>,
    /// Augment id and tier (1 best), best first.
    pub augments: Vec<(i64, u8)>,
}

/// Which mode an augment list is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AugmentMode {
    Arena,
    AramMayhem,
}

/// Augment name, text and icon.
#[derive(Debug, Clone, PartialEq)]
pub struct Augment {
    pub id: i64,
    pub name: String,
    /// Description with the game's markup tags.
    pub description: String,
    /// 0 silver, 1 gold, 2 prismatic.
    pub rarity: u8,
    /// Large icon file name, e.g. `acceleratingsorcery_large.png`.
    pub icon: String,
}

impl Augment {
    /// The icon's path under CommunityDragon's `game/` folder.
    pub fn icon_path(&self, mode: AugmentMode) -> String {
        let folder = match mode {
            AugmentMode::Arena => "cherry",
            AugmentMode::AramMayhem => "kiwi",
        };
        format!(
            "assets/ux/{folder}/augments/icons/{}",
            self.icon.to_ascii_lowercase()
        )
    }
}

/// Tips for a champion. Ability names appear as `@spell_Q@` (and `P`, `W`,
/// `E`, `R`) tokens.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ChampionInsights {
    pub insights: Vec<String>,
    pub strengths: Vec<String>,
    pub weaknesses: Vec<String>,
}

/// A League Classic build (the classic-rules mode with masteries and the
/// old rune pages).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ClassicBuild {
    pub name_tags: Vec<String>,
    pub role: Option<Role>,
    pub starting_items: Vec<i64>,
    pub core_items: Vec<i64>,
    pub optional_items: Vec<i64>,
    pub spells: Vec<i64>,
    pub skill_order: Vec<u8>,
    /// Mastery id and points.
    pub masteries: Vec<(i64, u8)>,
    /// Rune kind (`quintessence`, `mark`, `seal`, `glyph`) to rune ids,
    /// one per slot.
    pub runes: Vec<(String, Vec<i64>)>,
}

/// One League Classic mastery tree.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MasteryTree {
    pub name: String,
    /// Rows top to bottom; `None` is an empty cell.
    pub rows: Vec<Vec<Option<Mastery>>>,
}

/// A League Classic mastery.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Mastery {
    pub id: i64,
    pub name: String,
    pub description: String,
    pub max_rank: u8,
    /// The mastery that must have its highest rank first. It is higher up
    /// in the same column.
    pub requires: Option<i64>,
}

/// A League Classic rune.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ClassicRune {
    pub id: i64,
    /// `kMark`, `kSeal`, `kGlyph` or `kQuintessence`.
    pub kind: String,
    pub title: String,
    pub stat_name: String,
    pub amount: f64,
}

/// What a build query is narrowed to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct BuildFilter {
    /// Only games of one-trick players (`is_otp=true`).
    pub otp: bool,
    /// Only games against this lane opponent.
    pub vs: Option<i64>,
}

/// A count of games and wins.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Sample {
    pub games: u64,
    pub wins: u64,
}

impl Sample {
    fn new(games: f64, wins: f64) -> Self {
        Sample {
            games: games.max(0.0) as u64,
            wins: wins.max(0.0) as u64,
        }
    }

    /// Wins over games, 0 without games.
    pub fn win_rate(&self) -> f64 {
        if self.games == 0 {
            0.0
        } else {
            self.wins as f64 / self.games as f64
        }
    }
}

/// A keystone the variant was played with and its rune page.
#[derive(Debug, Clone, PartialEq)]
pub struct KeystoneOption {
    pub keystone_id: i64,
    pub sample: Sample,
    /// The page built around this keystone, `None` when it cannot be built.
    pub page: Option<RunePage>,
}

/// A set of item or spell ids with its sample.
#[derive(Debug, Clone, PartialEq)]
pub struct IdSet {
    pub ids: Vec<i64>,
    pub sample: Sample,
}

/// What a build variant offers beyond its decoded best choice.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BuildOptions {
    /// Up to three keystones, most played first.
    pub keystones: Vec<KeystoneOption>,
    /// Up to two spell pairs, most played first.
    pub spells: Vec<IdSet>,
    /// The sample of the decoded skill order.
    pub skill_order: Sample,
    /// Every three-item core path.
    pub core_paths: Vec<IdSet>,
    /// Items bought after a core: (core ids sorted, slot 4.., item set).
    pub after_core: Vec<(Vec<i64>, u8, IdSet)>,
    /// Samples of single runes and stat shards, for their tooltips.
    pub runes: RuneStats,
    /// Completed item id -> the components most often bought for it, in
    /// buy order. The website's "Build Order" lists them before each core
    /// item.
    pub item_orders: HashMap<i64, Vec<i64>>,
    /// Win rate of the build minus its win rate on the previous patch.
    /// `None` when the build has no games there.
    pub win_rate_change: Option<f64>,
}

/// Samples of single runes and stat shards in a build variant: the games
/// and wins of every game that took the rune, whatever the rest of the
/// page was.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct RuneStats {
    /// Keystones and runes taken in their primary tree, by perk id.
    pub primary: HashMap<i64, Sample>,
    /// Runes taken from the secondary tree, by perk id.
    pub secondary: HashMap<i64, Sample>,
    /// Stat shards by row (0 offense, 1 flex, 2 defense) and shard id.
    pub shards: HashMap<(usize, i64), Sample>,
    /// Games of the variant. Every game has one keystone, so this is the
    /// sum of the keystone samples. Pick rates divide by it.
    pub total_games: u64,
}

impl RuneStats {
    /// The samples of a variant. Rows 0 to 2 of `runes` are the primary
    /// tree and rows 3 and 4 the secondary picks; a rune in both secondary
    /// rows counts once per game in each, so their samples add up.
    pub(crate) fn from_raw(raw: &RawBuild) -> Self {
        let mut stats = RuneStats::default();
        let add = |map: &mut HashMap<i64, Sample>, id: i64, games: f64, wins: f64| {
            if id <= 0 || games <= 0.0 {
                return;
            }
            let sample = map.entry(id).or_default();
            sample.games += games.max(0.0) as u64;
            sample.wins += wins.max(0.0) as u64;
        };
        for k in &raw.keystone {
            add(&mut stats.primary, k.keystone_id, k.games, k.wins);
            stats.total_games += k.games.max(0.0) as u64;
        }
        for r in &raw.runes {
            let map = if r.index >= 3 {
                &mut stats.secondary
            } else {
                &mut stats.primary
            };
            add(map, r.rune_id, r.games, r.wins);
        }
        let rows = [&raw.shards.offense, &raw.shards.flex, &raw.shards.defense];
        for (row, shards) in rows.into_iter().enumerate() {
            for shard in shards.iter().filter(|s| s.shard_id > 0 && s.games > 0.0) {
                stats
                    .shards
                    .insert((row, shard.shard_id), Sample::new(shard.games, shard.wins));
            }
        }
        stats
    }
}

/// A top player of a one-trick build variant.
#[derive(Debug, Clone, PartialEq)]
pub struct OtpBuildPlayer {
    pub game_name: String,
    pub tag_line: String,
    pub region: String,
    pub rank_tier: String,
    pub rank_division: String,
    pub league_points: i64,
    pub games: u64,
}

/// A decoded build variant with its options and, for one-trick builds,
/// its best players.
#[derive(Debug, Clone, PartialEq)]
pub struct PageBuild {
    pub build: BlitzBuild,
    pub options: BuildOptions,
    pub players: Vec<OtpBuildPlayer>,
}

// ---------------------------------------------------------------- raw types

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct RawPageStats {
    #[serde(flatten)]
    base: RawRoleStats,
    #[serde(deserialize_with = "flex::opt_num")]
    lane_win_rate: Option<f64>,
    #[serde(deserialize_with = "flex::lenient")]
    postmatch_damage: Option<RawDamage>,
    #[serde(deserialize_with = "flex::lenient")]
    previous_patch_stats: Option<RawPrevious>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct RawDamage {
    #[serde(deserialize_with = "flex::num")]
    magic_damage_dealt_to_champions: f64,
    #[serde(deserialize_with = "flex::num")]
    physical_damage_dealt_to_champions: f64,
    #[serde(deserialize_with = "flex::num")]
    true_damage_dealt_to_champions: f64,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct RawPrevious {
    #[serde(deserialize_with = "flex::string")]
    patch: String,
    #[serde(deserialize_with = "flex::num")]
    games: f64,
    #[serde(deserialize_with = "flex::num")]
    win_rate: f64,
    #[serde(deserialize_with = "flex::num")]
    ban_rate: f64,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct RawMatchup {
    #[serde(deserialize_with = "flex::id")]
    matchup_champion_id: i64,
    #[serde(deserialize_with = "flex::num")]
    games: f64,
    #[serde(deserialize_with = "flex::num")]
    win_rate: f64,
    #[serde(deserialize_with = "flex::opt_num")]
    lane_win_rate: Option<f64>,
    #[serde(deserialize_with = "flex::num")]
    champion_win_rate: f64,
    #[serde(deserialize_with = "flex::opt_num")]
    matchup_tier: Option<f64>,
    #[serde(deserialize_with = "flex::string")]
    patch: String,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct RawSynergy {
    #[serde(deserialize_with = "flex::id")]
    ally_champion_id: i64,
    #[serde(deserialize_with = "flex::string")]
    ally_individual_position: String,
    #[serde(deserialize_with = "flex::num")]
    games: f64,
    #[serde(deserialize_with = "flex::num")]
    win_rate: f64,
    #[serde(deserialize_with = "flex::num")]
    win_rate_delta: f64,
    #[serde(deserialize_with = "flex::opt_num")]
    synergy_tier: Option<f64>,
    #[serde(deserialize_with = "flex::string")]
    patch: String,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct RawOtpPlayer {
    #[serde(deserialize_with = "flex::string")]
    riot_id_game_name: String,
    #[serde(deserialize_with = "flex::string")]
    riot_id_tagline: String,
    #[serde(deserialize_with = "flex::string")]
    profile_region: String,
    #[serde(deserialize_with = "flex::string")]
    rank_tier: String,
    #[serde(deserialize_with = "flex::string")]
    rank_division: String,
    #[serde(deserialize_with = "flex::num")]
    league_points: f64,
    #[serde(deserialize_with = "flex::num")]
    games_on_champion: f64,
    #[serde(deserialize_with = "flex::num")]
    champion_share: f64,
    #[serde(deserialize_with = "flex::num")]
    winrate_on_champion: f64,
    #[serde(deserialize_with = "flex::num")]
    otp_score: f64,
    #[serde(deserialize_with = "flex::id")]
    keystone_id: i64,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct RawItemStat {
    #[serde(deserialize_with = "flex::id")]
    item_id: i64,
    #[serde(deserialize_with = "flex::num")]
    num_games: f64,
    #[serde(deserialize_with = "flex::num")]
    win_rate: f64,
    #[serde(deserialize_with = "flex::num")]
    pick_rate: f64,
    #[serde(deserialize_with = "flex::num")]
    pre_buy_wr: f64,
    #[serde(deserialize_with = "flex::string")]
    items: String,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct RawProMatch {
    #[serde(deserialize_with = "flex::lenient")]
    player: RawProPlayer,
    #[serde(deserialize_with = "flex::lenient")]
    team: RawProTeam,
    #[serde(deserialize_with = "flex::string")]
    region: String,
    #[serde(deserialize_with = "flex::num")]
    timestamp: f64,
    #[serde(rename = "gameDuration", deserialize_with = "flex::num")]
    game_duration: f64,
    #[serde(deserialize_with = "flex::lenient")]
    win: bool,
    #[serde(deserialize_with = "flex::num")]
    kills: f64,
    #[serde(deserialize_with = "flex::num")]
    deaths: f64,
    #[serde(deserialize_with = "flex::num")]
    assists: f64,
    #[serde(rename = "championId", deserialize_with = "flex::id")]
    champion_id: i64,
    #[serde(rename = "opponentChampion", deserialize_with = "flex::id")]
    opponent_champion: i64,
    #[serde(deserialize_with = "flex::string")]
    lane: String,
    #[serde(deserialize_with = "flex::ids")]
    items: Vec<i64>,
    #[serde(deserialize_with = "flex::ids")]
    runes: Vec<i64>,
    #[serde(rename = "runePrimaryTree", deserialize_with = "flex::id")]
    rune_primary_tree: i64,
    #[serde(rename = "runeSecondaryTree", deserialize_with = "flex::id")]
    rune_secondary_tree: i64,
    #[serde(deserialize_with = "flex::ids")]
    spells: Vec<i64>,
    #[serde(rename = "buildPaths", deserialize_with = "flex::lenient")]
    build_paths: Vec<RawBuildPath>,
    #[serde(rename = "skillOrder", deserialize_with = "flex::lenient")]
    skill_order: Vec<RawSkillUp>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct RawProPlayer {
    #[serde(deserialize_with = "flex::string")]
    name: String,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct RawProTeam {
    #[serde(deserialize_with = "flex::string")]
    name: String,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct RawBuildPath {
    #[serde(rename = "itemId", deserialize_with = "flex::id")]
    item_id: i64,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct RawSkillUp {
    #[serde(rename = "skillSlot", deserialize_with = "flex::id")]
    skill_slot: i64,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct RawArenaRow {
    #[serde(deserialize_with = "flex::string")]
    patch: String,
    #[serde(deserialize_with = "flex::lenient")]
    data: RawArenaData,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct RawArenaData {
    #[serde(flatten)]
    totals: RawArenaStat,
    #[serde(deserialize_with = "flex::lenient")]
    augments: HashMap<String, RawArenaStat>,
    #[serde(deserialize_with = "flex::lenient")]
    items: HashMap<String, RawArenaStat>,
    #[serde(deserialize_with = "flex::lenient")]
    teammates: HashMap<String, RawArenaStat>,
    #[serde(deserialize_with = "flex::lenient")]
    skill_orders: Vec<RawArenaSkillOrder>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct RawArenaStat {
    #[serde(deserialize_with = "flex::num")]
    num_games: f64,
    #[serde(deserialize_with = "flex::num")]
    pick_rate: f64,
    #[serde(deserialize_with = "flex::num")]
    avg_placement: f64,
    #[serde(deserialize_with = "flex::num")]
    top_1_percent: f64,
    #[serde(deserialize_with = "flex::num")]
    top_4_percent: f64,
    #[serde(deserialize_with = "flex::opt_num")]
    tier: Option<f64>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct RawArenaSkillOrder {
    #[serde(deserialize_with = "flex::skills")]
    skill_order: Vec<u8>,
    #[serde(deserialize_with = "flex::num")]
    num_games: f64,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct RawMayhemRow {
    #[serde(deserialize_with = "flex::string")]
    patch: String,
    #[serde(deserialize_with = "flex::lenient")]
    data: RawMayhemData,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct RawMayhemData {
    #[serde(deserialize_with = "flex::opt_num")]
    tier: Option<f64>,
    #[serde(deserialize_with = "flex::lenient")]
    augments: HashMap<String, RawTierOnly>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct RawTierOnly {
    #[serde(deserialize_with = "flex::opt_num")]
    tier: Option<f64>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct RawAugment {
    #[serde(deserialize_with = "flex::id")]
    id: i64,
    #[serde(rename = "displayName", deserialize_with = "flex::string")]
    display_name: String,
    #[serde(deserialize_with = "flex::string")]
    description: String,
    #[serde(deserialize_with = "flex::num")]
    rarity: f64,
    #[serde(rename = "iconLarge", deserialize_with = "flex::string")]
    icon_large: String,
    #[serde(deserialize_with = "flex::lenient")]
    enabled: Option<bool>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct RawInsightsEntry {
    #[serde(rename = "championId", deserialize_with = "flex::id")]
    champion_id: i64,
    #[serde(deserialize_with = "flex::lenient")]
    tips: RawTips,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct RawTips {
    #[serde(deserialize_with = "flex::lenient")]
    insights: Vec<String>,
    #[serde(deserialize_with = "flex::lenient")]
    strengths: Vec<String>,
    #[serde(deserialize_with = "flex::lenient")]
    weaknesses: Vec<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct RawClassicBuild {
    #[serde(deserialize_with = "flex::lenient")]
    name_tags: Vec<String>,
    #[serde(deserialize_with = "flex::string")]
    individual_position: String,
    #[serde(rename = "startingItems", deserialize_with = "flex::ids")]
    starting_items: Vec<i64>,
    #[serde(rename = "coreItems", deserialize_with = "flex::ids")]
    core_items: Vec<i64>,
    #[serde(rename = "optionalItems", deserialize_with = "flex::ids")]
    optional_items: Vec<i64>,
    #[serde(rename = "summonerSpells", deserialize_with = "flex::ids")]
    summoner_spells: Vec<i64>,
    #[serde(rename = "skillOrder", deserialize_with = "flex::skills")]
    skill_order: Vec<u8>,
    /// A JSON document in a string: `{"511": {"ct": 1, "id": 511}, ...}`.
    #[serde(deserialize_with = "flex::string")]
    masteries: String,
    /// A JSON document in a string: `{"glyph": [ids], "mark": [...], ...}`.
    #[serde(deserialize_with = "flex::string")]
    runes: String,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct RawMasteryPick {
    #[serde(deserialize_with = "flex::id")]
    id: i64,
    #[serde(deserialize_with = "flex::num")]
    ct: f64,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct RawMasteryFile {
    #[serde(deserialize_with = "flex::lenient")]
    trees: Vec<RawMasteryTree>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct RawMasteryTree {
    #[serde(deserialize_with = "flex::string")]
    name: String,
    #[serde(deserialize_with = "flex::lenient")]
    rows: Vec<RawMasteryRow>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct RawMasteryRow {
    #[serde(deserialize_with = "flex::lenient")]
    masteries: Vec<Option<RawMastery>>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct RawMastery {
    #[serde(deserialize_with = "flex::id")]
    id: i64,
    #[serde(deserialize_with = "flex::string")]
    name: String,
    #[serde(deserialize_with = "flex::string")]
    description: String,
    #[serde(rename = "maxRank", deserialize_with = "flex::num")]
    max_rank: f64,
    #[serde(rename = "requiresMastery", deserialize_with = "flex::id")]
    requires: i64,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct RawClassicRune {
    #[serde(deserialize_with = "flex::id")]
    id: i64,
    #[serde(rename = "type", deserialize_with = "flex::string")]
    kind: String,
    #[serde(deserialize_with = "flex::string")]
    title: String,
    #[serde(rename = "statName", deserialize_with = "flex::string")]
    stat_name: String,
    #[serde(deserialize_with = "flex::num")]
    amount: f64,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct RawOtpBuildPlayer {
    #[serde(deserialize_with = "flex::string")]
    name: String,
    #[serde(deserialize_with = "flex::string")]
    tag: String,
    #[serde(deserialize_with = "flex::string")]
    region: String,
    #[serde(deserialize_with = "flex::string")]
    rank_tier: String,
    #[serde(deserialize_with = "flex::string")]
    rank_division: String,
    #[serde(deserialize_with = "flex::num")]
    lp: f64,
    #[serde(deserialize_with = "flex::num")]
    games: f64,
    #[serde(deserialize_with = "flex::num")]
    score: f64,
}

// ---------------------------------------------------------------- conversions

fn tier_of(value: Option<f64>) -> Option<u8> {
    value.filter(|t| (1.0..=255.0).contains(t)).map(|t| t as u8)
}

fn count(value: f64) -> u64 {
    value.max(0.0) as u64
}

/// Rows of an array, each parsed on its own; rows that fail are skipped.
fn rows<T: DeserializeOwned>(values: &[Value]) -> Vec<T> {
    values
        .iter()
        .filter_map(|v| T::deserialize(v).ok())
        .collect()
}

fn page_stats(raw: RawPageStats, convert: impl Fn(RawRoleStats) -> ChampionRoleStats) -> PageStats {
    let damage = raw.postmatch_damage.map(|d| DamageSplit {
        physical: d.physical_damage_dealt_to_champions,
        magic: d.magic_damage_dealt_to_champions,
        true_damage: d.true_damage_dealt_to_champions,
    });
    let previous = raw
        .previous_patch_stats
        .filter(|p| p.games > 0.0)
        .map(|p| PreviousPatch {
            patch: p.patch,
            games: count(p.games),
            win_rate: p.win_rate,
            ban_rate: p.ban_rate,
        });
    PageStats {
        stats: convert(raw.base),
        lane_win_rate: raw.lane_win_rate,
        previous,
        damage,
    }
}

fn arena_pick(id: &str, s: &RawArenaStat) -> Option<ArenaPick> {
    Some(ArenaPick {
        id: id.trim().parse().ok()?,
        games: count(s.num_games),
        pick_rate: s.pick_rate,
        avg_place: s.avg_placement,
        top1: s.top_1_percent,
        top4: s.top_4_percent,
        tier: tier_of(s.tier),
    })
}

/// Sorts picks by pick rate, highest first.
fn by_pick_rate(mut picks: Vec<ArenaPick>) -> Vec<ArenaPick> {
    picks.sort_by(|a, b| b.pick_rate.total_cmp(&a.pick_rate).then(a.id.cmp(&b.id)));
    picks
}

/// The options of one raw variant: keystone pages, spell pairs, the skill
/// order sample and the item tree for the item builder.
pub fn build_options(raw: &RawBuild, refs: &StaticRefs, ranking: Ranking) -> BuildOptions {
    let mut keystones: Vec<&RawKeystone> = raw.keystone.iter().filter(|k| k.games > 0.0).collect();
    keystones.sort_by(|a, b| b.games.total_cmp(&a.games));
    let keystones = keystones
        .into_iter()
        .take(3)
        .map(|k| {
            let mut only = raw.clone();
            only.keystone = vec![k.clone()];
            KeystoneOption {
                keystone_id: k.keystone_id,
                sample: Sample::new(k.games, k.wins),
                page: decode_rune_page(&only, &refs.rune_rows, ranking)
                    .ok()
                    .map(|(page, _)| page),
            }
        })
        .collect();
    let mut spells: Vec<IdSet> = raw
        .summoner_spells
        .iter()
        .filter(|s| s.ids.len() == 2 && s.games > 0.0)
        .map(|s| IdSet {
            ids: s.ids.clone(),
            sample: Sample::new(s.games, s.wins),
        })
        .collect();
    spells.sort_by_key(|s| std::cmp::Reverse(s.sample.games));
    spells.truncate(2);
    let skill_order = raw
        .skill_orders
        .iter()
        .filter(|s| !s.skill_order.is_empty())
        .max_by(|a, b| a.games.total_cmp(&b.games))
        .map(|s| Sample::new(s.games, s.wins))
        .unwrap_or_default();
    let core_paths = raw
        .core_items
        .iter()
        .filter(|c| !c.ids.is_empty() && c.games > 0.0)
        .map(|c| IdSet {
            ids: c.ids.clone(),
            sample: Sample::new(c.games, c.wins),
        })
        .collect();
    let mut after_core = Vec::new();
    for (core, slots) in &raw.items_after_core {
        let mut core_ids: Vec<i64> = core
            .split(',')
            .filter_map(|p| p.trim().parse().ok())
            .collect();
        core_ids.sort_unstable();
        for (slot, sets) in slots {
            let Ok(slot) = slot.trim().parse::<u8>() else {
                continue;
            };
            for set in sets.iter().filter(|s| !s.ids.is_empty() && s.games > 0.0) {
                after_core.push((
                    core_ids.clone(),
                    slot,
                    IdSet {
                        ids: set.ids.clone(),
                        sample: Sample::new(set.games, set.wins),
                    },
                ));
            }
        }
    }
    let item_orders = raw
        .item_orders
        .iter()
        .filter_map(|(item, orders)| {
            let item = item.trim().parse::<i64>().ok().filter(|&id| id > 0)?;
            let best = orders
                .iter()
                .filter(|o| !o.items_order.is_empty() && o.games > 0.0)
                .max_by(|a, b| a.games.total_cmp(&b.games))?;
            Some((item, best.items_order.clone()))
        })
        .collect();
    BuildOptions {
        keystones,
        spells,
        skill_order,
        core_paths,
        after_core,
        runes: RuneStats::from_raw(raw),
        item_orders,
        win_rate_change: (raw.games > 0.0 && raw.previous_patch_stats.games > 0.0)
            .then(|| raw.wins / raw.games - raw.previous_patch_stats.win_rate),
    }
}

fn classic_build(raw: RawClassicBuild) -> ClassicBuild {
    let mut masteries: Vec<(i64, u8)> =
        serde_json::from_str::<HashMap<String, RawMasteryPick>>(&raw.masteries)
            .map(|m| {
                m.into_values()
                    .filter(|p| p.id > 0 && p.ct > 0.0)
                    .map(|p| (p.id, p.ct.min(255.0) as u8))
                    .collect()
            })
            .unwrap_or_default();
    masteries.sort_unstable();
    let rune_map: HashMap<String, Vec<i64>> = serde_json::from_str(&raw.runes).unwrap_or_default();
    let runes = ["quintessence", "mark", "seal", "glyph"]
        .into_iter()
        .filter_map(|kind| {
            let ids = rune_map.get(kind)?.clone();
            Some((kind.to_owned(), ids))
        })
        .collect();
    ClassicBuild {
        name_tags: raw.name_tags,
        role: Role::from_name(&raw.individual_position),
        starting_items: raw.starting_items,
        core_items: raw.core_items,
        optional_items: raw.optional_items,
        spells: raw.summoner_spells,
        skill_order: raw.skill_order,
        masteries,
        runes,
    }
}

fn otp_build_player(p: RawOtpBuildPlayer) -> OtpBuildPlayer {
    OtpBuildPlayer {
        game_name: p.name,
        tag_line: p.tag,
        region: p.region,
        rank_tier: p.rank_tier,
        rank_division: p.rank_division,
        league_points: p.lp as i64,
        games: count(p.games),
    }
}

// ---------------------------------------------------------------- requests

impl BlitzClient {
    /// `data` rows of a query object, cached by URL.
    async fn page_rows(&self, endpoint: &str, params: &[(&str, String)]) -> Result<Arc<Value>> {
        let url = page_url(&self.inner().base_url, endpoint, params)?;
        let client = self.clone();
        let endpoint = endpoint.to_owned();
        let params: Vec<(String, String)> = params
            .iter()
            .map(|(k, v)| ((*k).to_owned(), v.clone()))
            .collect();
        self.inner()
            .pages
            .get_or_fetch(url, || async move {
                let params: Vec<(&str, String)> = params
                    .iter()
                    .map(|(k, v)| (k.as_str(), v.clone()))
                    .collect();
                let rows = client.query::<Value>(&endpoint, &params).await?;
                Ok(Arc::new(Value::Array(rows)))
            })
            .await
    }

    /// A plain JSON document from `url`, cached.
    async fn page_json(&self, url: String) -> Result<Arc<Value>> {
        let http = self.inner().http.clone();
        self.inner()
            .pages
            .get_or_fetch(url.clone(), || async move {
                tracing::debug!(url = %url, "blitz data request");
                let http_err = |source| Error::Http {
                    url: url.clone(),
                    source: Arc::new(source),
                };
                let response = http.get(&url).send().await.map_err(http_err)?;
                let status = response.status();
                let body = response.bytes().await.map_err(http_err)?;
                if !status.is_success() {
                    return Err(Error::Status {
                        url: url.clone(),
                        status: status.as_u16(),
                        message: String::from_utf8_lossy(&body).chars().take(200).collect(),
                    });
                }
                serde_json::from_slice::<Value>(&body)
                    .map(Arc::new)
                    .map_err(|source| Error::Parse {
                        what: url.clone(),
                        source: Arc::new(source),
                    })
            })
            .await
    }

    /// A champion's stats in every role of `queue`, with lane win rate,
    /// previous patch and damage. Ranked rows are Emerald+, region World.
    pub async fn page_stats(
        &self,
        champion_id: i64,
        queue: Queue,
        rank: RankFilter,
    ) -> Result<Vec<PageStats>> {
        let mut params = vec![
            ("queue_id", queue.api_value().to_owned()),
            ("region", "WORLD".to_owned()),
            ("columns", PAGE_STATS_COLUMNS.to_owned()),
        ];
        if queue == Queue::RankedSolo {
            params.push(("tier", rank.api_value().to_owned()));
        }
        params.push(("champion_id", champion_id.to_string()));
        let value = self.page_rows("champion_postmatch_stats", &params).await?;
        let raw: Vec<RawPageStats> = rows(value.as_array().map_or(&[][..], Vec::as_slice));
        Ok(raw
            .into_iter()
            .map(|r| page_stats(r, crate::client::convert_stats))
            .collect())
    }

    /// Lane opponents of a champion in a ranked role (World).
    pub async fn matchups(
        &self,
        champion_id: i64,
        role: Role,
        rank: RankFilter,
    ) -> Result<Vec<MatchupStats>> {
        let params = [
            ("champion_id", champion_id.to_string()),
            ("queue_id", Queue::RankedSolo.api_value().to_owned()),
            ("tier", rank.api_value().to_owned()),
            ("region", "WORLD".to_owned()),
            ("individual_position", role.api_value().to_owned()),
        ];
        let value = self.page_rows("champion_matchups_stats", &params).await?;
        let raw: Vec<RawMatchup> = rows(value.as_array().map_or(&[][..], Vec::as_slice));
        Ok(raw
            .into_iter()
            .filter(|m| m.matchup_champion_id > 0 && m.games > 0.0)
            .map(|m| MatchupStats {
                opponent_id: m.matchup_champion_id,
                games: count(m.games),
                win_rate: m.win_rate,
                lane_win_rate: m.lane_win_rate,
                champion_win_rate: m.champion_win_rate,
                tier: tier_of(m.matchup_tier),
                patch: m.patch,
            })
            .collect())
    }

    /// Allies in `ally_role` with a champion in `role` (World).
    pub async fn synergies(
        &self,
        champion_id: i64,
        role: Role,
        ally_role: Role,
        rank: RankFilter,
    ) -> Result<Vec<SynergyStats>> {
        if role == ally_role {
            return Ok(Vec::new());
        }
        let params = [
            ("champion_id", champion_id.to_string()),
            ("queue_id", Queue::RankedSolo.api_value().to_owned()),
            ("tier", rank.api_value().to_owned()),
            ("region", "WORLD".to_owned()),
            ("individual_position", role.api_value().to_owned()),
            ("ally_individual_position", ally_role.api_value().to_owned()),
        ];
        let value = self
            .page_rows("champion_synergies_stats_unlimited", &params)
            .await?;
        let raw: Vec<RawSynergy> = rows(value.as_array().map_or(&[][..], Vec::as_slice));
        Ok(raw
            .into_iter()
            .filter(|s| s.ally_champion_id > 0 && s.games > 0.0)
            .map(|s| SynergyStats {
                ally_id: s.ally_champion_id,
                ally_role: Role::from_name(&s.ally_individual_position),
                games: count(s.games),
                win_rate: s.win_rate,
                win_rate_delta: s.win_rate_delta,
                tier: tier_of(s.synergy_tier),
                patch: s.patch,
            })
            .collect())
    }

    /// One-trick players of a champion in a role, best score first.
    pub async fn otp_players(&self, champion_id: i64, role: Role) -> Result<Vec<OtpPlayer>> {
        let params = [
            ("champion_id", champion_id.to_string()),
            ("individual_position", role.api_value().to_owned()),
        ];
        let value = self.page_rows("otp_players", &params).await?;
        let raw: Vec<RawOtpPlayer> = rows(value.as_array().map_or(&[][..], Vec::as_slice));
        let mut players: Vec<OtpPlayer> = raw
            .into_iter()
            .filter(|p| !p.riot_id_game_name.is_empty())
            .map(|p| OtpPlayer {
                game_name: p.riot_id_game_name,
                tag_line: p.riot_id_tagline,
                region: p.profile_region,
                rank_tier: p.rank_tier,
                rank_division: p.rank_division,
                league_points: p.league_points as i64,
                games: count(p.games_on_champion),
                champion_share: p.champion_share,
                win_rate: p.winrate_on_champion,
                otp_score: p.otp_score,
                keystone_id: p.keystone_id,
            })
            .collect();
        players.sort_by(|a, b| b.otp_score.total_cmp(&a.otp_score));
        Ok(players)
    }

    /// Item results of a champion in a ranked role, most picked first.
    /// Only the rows over all games (`items=ALL`) are kept.
    pub async fn item_stats(
        &self,
        champion_id: i64,
        role: Role,
        rank: RankFilter,
    ) -> Result<Vec<ItemStat>> {
        let params = [
            ("champion_id", champion_id.to_string()),
            ("individual_position", role.api_value().to_owned()),
            ("queue_id", Queue::RankedSolo.api_value().to_owned()),
            ("tier", rank.api_value().to_owned()),
        ];
        let value = self.page_rows("champion_item_stats", &params).await?;
        let raw: Vec<RawItemStat> = rows(value.as_array().map_or(&[][..], Vec::as_slice));
        let mut stats: Vec<ItemStat> = raw
            .into_iter()
            .filter(|i| i.item_id > 0 && (i.items.is_empty() || i.items == "ALL"))
            .map(|i| ItemStat {
                item_id: i.item_id,
                games: count(i.num_games),
                win_rate: i.win_rate,
                pick_rate: i.pick_rate,
                pre_buy_win_rate: i.pre_buy_wr,
            })
            .collect();
        stats.sort_by(|a, b| b.pick_rate.total_cmp(&a.pick_rate));
        Ok(stats)
    }

    /// Recent ranked games of professional players on a champion, newest
    /// first. Games shorter than 20 minutes are left out, as on the website.
    pub async fn pro_matches(&self, champion_id: i64, role: Option<Role>) -> Result<Vec<ProMatch>> {
        let url = {
            let mut query = url::form_urlencoded::Serializer::new(String::new());
            if let Some(role) = role {
                let role = match role {
                    Role::Bottom => "BOTTOM",
                    other => other.api_value(),
                };
                query.append_pair("role", role);
            }
            query.append_pair("champion_id", &champion_id.to_string());
            format!(
                "{}/lol/pro_match_ids?{}",
                self.inner().pro_url,
                query.finish()
            )
        };
        let value = self.page_json(url).await?;
        let raw: Vec<RawProMatch> = rows(value.as_array().map_or(&[][..], Vec::as_slice));
        let mut matches: Vec<ProMatch> = raw
            .into_iter()
            .filter(|m| m.game_duration > 1200.0)
            .map(|m| ProMatch {
                player: m.player.name,
                team: m.team.name,
                region: m.region,
                timestamp_ms: m.timestamp as i64,
                duration_secs: m.game_duration as i64,
                win: m.win,
                kills: m.kills as i64,
                deaths: m.deaths as i64,
                assists: m.assists as i64,
                champion_id: m.champion_id,
                opponent_id: m.opponent_champion,
                lane: m.lane,
                items: m.items,
                runes: m.runes,
                primary_tree: m.rune_primary_tree,
                secondary_tree: m.rune_secondary_tree,
                spells: m.spells,
                build_path: m.build_paths.into_iter().map(|b| b.item_id).collect(),
                skill_order: m
                    .skill_order
                    .into_iter()
                    .filter_map(|s| {
                        u8::try_from(s.skill_slot)
                            .ok()
                            .filter(|s| (1..=4).contains(s))
                    })
                    .collect(),
            })
            .collect();
        matches.sort_by_key(|m| std::cmp::Reverse(m.timestamp_ms));
        Ok(matches)
    }

    /// A champion's Arena stats, augments and items. `Ok(None)` without data.
    pub async fn arena_champion(&self, champion_id: i64) -> Result<Option<ArenaChampion>> {
        let params = [("champion_id", champion_id.to_string())];
        let value = self.page_rows("arena_champion", &params).await?;
        let Some(row) = value
            .as_array()
            .and_then(|a| a.first())
            .and_then(|v| RawArenaRow::deserialize(v).ok())
        else {
            return Ok(None);
        };
        let d = row.data;
        let augments = by_pick_rate(
            d.augments
                .iter()
                .filter_map(|(id, s)| arena_pick(id, s))
                .collect(),
        );
        let items = by_pick_rate(
            d.items
                .iter()
                .filter_map(|(id, s)| arena_pick(id, s))
                .collect(),
        );
        let teammates = by_pick_rate(
            d.teammates
                .iter()
                .filter_map(|(id, s)| arena_pick(id, s))
                .collect(),
        );
        let skill_order = d
            .skill_orders
            .iter()
            .max_by(|a, b| a.num_games.total_cmp(&b.num_games))
            .map(|s| s.skill_order.clone())
            .unwrap_or_default();
        Ok(Some(ArenaChampion {
            patch: row.patch,
            games: count(d.totals.num_games),
            pick_rate: d.totals.pick_rate,
            avg_place: d.totals.avg_placement,
            top1: d.totals.top_1_percent,
            top4: d.totals.top_4_percent,
            tier: tier_of(d.totals.tier),
            augments,
            items,
            teammates,
            skill_order,
        }))
    }

    /// A champion's ARAM Mayhem augment tiers. `Ok(None)` without data.
    pub async fn mayhem_champion(&self, champion_id: i64) -> Result<Option<MayhemChampion>> {
        let params = [("champion_id", champion_id.to_string())];
        let value = self.page_rows("aram_mayhem_champion", &params).await?;
        let Some(row) = value
            .as_array()
            .and_then(|a| a.first())
            .and_then(|v| RawMayhemRow::deserialize(v).ok())
        else {
            return Ok(None);
        };
        let mut augments: Vec<(i64, u8)> = row
            .data
            .augments
            .iter()
            .filter_map(|(id, t)| Some((id.trim().parse().ok()?, tier_of(t.tier)?)))
            .collect();
        augments.sort_by_key(|&(id, tier)| (tier, id));
        Ok(Some(MayhemChampion {
            patch: row.patch,
            tier: tier_of(row.data.tier),
            augments,
        }))
    }

    /// Augment names, texts and icons of a mode for `patch` (`16.23`),
    /// English.
    pub async fn augments(&self, mode: AugmentMode, patch: &str) -> Result<Vec<Augment>> {
        let folder = match mode {
            AugmentMode::Arena => "arena",
            AugmentMode::AramMayhem => "mayham",
        };
        let url = format!(
            "{}/lol/{folder}/{patch}/augments_en_us",
            self.inner().static_url
        );
        let value = self.page_json(url).await?;
        let Some(map) = value.as_object() else {
            return Ok(Vec::new());
        };
        let mut augments: Vec<Augment> = map
            .values()
            .filter_map(|v| RawAugment::deserialize(v).ok())
            .filter(|a| a.id > 0 && a.enabled != Some(false))
            .map(|a| Augment {
                id: a.id,
                name: a.display_name,
                description: a.description,
                rarity: a.rarity.clamp(0.0, 2.0) as u8,
                icon: a.icon_large,
            })
            .collect();
        augments.sort_by_key(|a| a.id);
        Ok(augments)
    }

    /// Tips, strengths and weaknesses of a champion. `Ok(None)` when the
    /// file has no entry for it.
    pub async fn champion_insights(&self, champion_id: i64) -> Result<Option<ChampionInsights>> {
        let url = format!("{}/nexus/lol/champion-insights", self.inner().static_url);
        let value = self.page_json(url).await?;
        let entries: Vec<RawInsightsEntry> = rows(value.as_array().map_or(&[][..], Vec::as_slice));
        Ok(entries
            .into_iter()
            .find(|e| e.champion_id == champion_id)
            .map(|e| ChampionInsights {
                insights: e.tips.insights,
                strengths: e.tips.strengths,
                weaknesses: e.tips.weaknesses,
            }))
    }

    /// League Classic builds of a champion, one per role.
    pub async fn classic_builds(&self, champion_id: i64) -> Result<Vec<ClassicBuild>> {
        // League Classic champions use the normal key plus 60000.
        let params = [
            ("champion_id", (60_000 + champion_id).to_string()),
            ("queue_id", "CLASSIC_5x5".to_owned()),
        ];
        let value = self.page_rows("champion_cms_builds", &params).await?;
        let raw: Vec<RawClassicBuild> = rows(value.as_array().map_or(&[][..], Vec::as_slice));
        Ok(raw.into_iter().map(classic_build).collect())
    }

    /// League Classic mastery trees from `masteries_url` (the website's
    /// `league-classic/masteries.json`).
    pub async fn classic_masteries(&self, masteries_url: &str) -> Result<Vec<MasteryTree>> {
        let value = self.page_json(masteries_url.to_owned()).await?;
        let file = RawMasteryFile::deserialize(&*value).unwrap_or_default();
        Ok(file
            .trees
            .into_iter()
            .map(|t| MasteryTree {
                name: t.name,
                rows: t
                    .rows
                    .into_iter()
                    .map(|r| {
                        r.masteries
                            .into_iter()
                            .map(|m| {
                                m.filter(|m| m.id > 0).map(|m| Mastery {
                                    id: m.id,
                                    name: m.name,
                                    description: m.description,
                                    max_rank: m.max_rank.clamp(0.0, 255.0) as u8,
                                    requires: (m.requires > 0).then_some(m.requires),
                                })
                            })
                            .collect()
                    })
                    .collect(),
            })
            .collect())
    }

    /// League Classic runes from `runes_url` (the website's
    /// `league-classic/runes.json`).
    pub async fn classic_runes(&self, runes_url: &str) -> Result<Vec<ClassicRune>> {
        let value = self.page_json(runes_url.to_owned()).await?;
        let raw: Vec<RawClassicRune> = rows(value.as_array().map_or(&[][..], Vec::as_slice));
        Ok(raw
            .into_iter()
            .filter(|r| r.id > 0)
            .map(|r| ClassicRune {
                id: r.id,
                kind: r.kind,
                title: r.title,
                stat_name: r.stat_name,
                amount: r.amount,
            })
            .collect())
    }

    /// Build variants with their options. `filter` narrows ranked builds to
    /// one-trick players or one lane opponent; other queues ignore it.
    /// Variants that fail to decode are skipped.
    pub async fn page_builds(
        &self,
        key: BuildKey,
        filter: BuildFilter,
        refs: &StaticRefs,
    ) -> Result<Vec<PageBuild>> {
        let ranked = key.queue.has_roles();
        let (raw, players): (Vec<RawBuild>, Vec<Vec<OtpBuildPlayer>>) =
            if ranked && filter != BuildFilter::default() {
                let role = key.role.ok_or(Error::MissingRole(key.queue))?;
                let mut params = vec![
                    ("champion_id", key.champion_id.to_string()),
                    ("queue_id", key.queue.api_value().to_owned()),
                    ("individual_position", role.api_value().to_owned()),
                ];
                if filter.otp {
                    params.push(("is_otp", "true".to_owned()));
                } else {
                    params.push(("build_tier", key.tier.api_value().to_owned()));
                }
                if let Some(vs) = filter.vs {
                    params.push(("match_up_champion_id", vs.to_string()));
                }
                let value = self.page_rows("champion_builds_tags", &params).await?;
                let values = value.as_array().map_or(&[][..], Vec::as_slice);
                let raw: Vec<RawBuild> = rows(values);
                let players = values
                    .iter()
                    .filter(|v| RawBuild::deserialize(*v).is_ok())
                    .map(|v| {
                        let mut list: Vec<RawOtpBuildPlayer> = v
                            .get("otp_players")
                            .and_then(Value::as_array)
                            .map(|a| rows(a))
                            .unwrap_or_default();
                        list.sort_by(|a, b| b.score.total_cmp(&a.score));
                        list.into_iter().map(otp_build_player).collect()
                    })
                    .collect();
                (raw, players)
            } else {
                let raw = self.raw_builds(key).await?;
                let len = raw.len();
                (raw.as_ref().clone(), vec![Vec::new(); len])
            };
        if raw.is_empty() {
            return Ok(Vec::new());
        }
        let ranking = self.ranking_for(key).await;
        let mut entries: Vec<(RawBuild, Vec<OtpBuildPlayer>)> =
            raw.into_iter().zip(players).collect();
        entries.sort_by(|a, b| ranking.compare((a.0.games, a.0.wins), (b.0.games, b.0.wins)));
        let mut builds = Vec::new();
        let mut first_error = None;
        for (variant, players) in entries {
            match decode_build(&variant, key.queue, refs, ranking) {
                Ok(build) => builds.push(PageBuild {
                    options: build_options(&variant, refs, ranking),
                    build,
                    players,
                }),
                Err(e) => {
                    first_error.get_or_insert(e);
                }
            }
        }
        match (builds.is_empty(), first_error) {
            (true, Some(e)) => Err(e),
            _ => Ok(builds),
        }
    }
}

/// The full URL of a query object, used as the cache key.
fn page_url(base: &str, endpoint: &str, params: &[(&str, String)]) -> Result<String> {
    url::Url::parse_with_params(
        &format!("{base}/{endpoint}"),
        params.iter().map(|(k, v)| (*k, v.as_str())),
    )
    .map(|u| u.to_string())
    .map_err(|e| Error::Api {
        url: format!("{base}/{endpoint}"),
        message: format!("invalid URL: {e}"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rune_stats_split_primary_secondary_and_shards() {
        let raw: RawBuild = serde_json::from_str(
            r#"{
                "keystone": [{"keystone_id": 8112, "treeId": 8100, "games": 100, "wins": 55}],
                "runes": [
                    {"index": 0, "runeId": 8139, "treeId": 8100, "games": 90, "wins": 50},
                    {"index": 3, "runeId": 8226, "treeId": 8200, "games": 40, "wins": 22},
                    {"index": 4, "runeId": 8226, "treeId": 8200, "games": 10, "wins": 4},
                    {"index": 4, "runeId": 8210, "treeId": 8200, "games": 0, "wins": 0}
                ],
                "shards": {"flexShard": [{"shard_id": "5008", "games": 70, "wins": 35}]}
            }"#,
        )
        .unwrap();
        let stats = RuneStats::from_raw(&raw);
        let sample = |games, wins| Sample { games, wins };
        assert_eq!(stats.primary.get(&8112), Some(&sample(100, 55)));
        assert_eq!(stats.primary.get(&8139), Some(&sample(90, 50)));
        assert_eq!(stats.secondary.get(&8226), Some(&sample(50, 26)));
        assert_eq!(stats.secondary.get(&8210), None);
        assert_eq!(stats.shards.get(&(1, 5008)), Some(&sample(70, 35)));
        assert_eq!(stats.total_games, 100);
    }

    #[test]
    fn builds_know_their_change_since_the_last_patch() {
        let refs = StaticRefs::default();
        let change = |json: &str| {
            let raw: RawBuild = serde_json::from_str(json).unwrap();
            build_options(&raw, &refs, Ranking::MostPlayed).win_rate_change
        };
        let up = change(
            r#"{"games": 100, "wins": 55,
                "previous_patch_stats": {"games": 80, "win_rate": 0.52}}"#,
        );
        assert!((up.unwrap() - 0.03).abs() < 1e-9);
        assert_eq!(change(r#"{"games": 100, "wins": 55}"#), None);
        assert_eq!(
            change(r#"{"games": 100, "wins": 55, "previous_patch_stats": null}"#),
            None
        );
    }

    #[test]
    fn damage_shares_sum_to_one() {
        let split = DamageSplit {
            physical: 30.0,
            magic: 60.0,
            true_damage: 10.0,
        };
        let shares = split.shares().unwrap_or_default();
        assert!((shares[0] - 0.3).abs() < 1e-9);
        assert!((shares[1] - 0.6).abs() < 1e-9);
        let none = DamageSplit {
            physical: 0.0,
            magic: 0.0,
            true_damage: 0.0,
        };
        assert!(none.shares().is_none());
    }

    #[test]
    fn classic_build_parses_embedded_json() {
        let raw = RawClassicBuild {
            individual_position: "MIDDLE".to_owned(),
            masteries: r#"{"513":{"ct":3,"id":513},"511":{"ct":1,"id":511}}"#.to_owned(),
            runes: r#"{"mark":[1,1],"quintessence":[2]}"#.to_owned(),
            ..RawClassicBuild::default()
        };
        let build = classic_build(raw);
        assert_eq!(build.role, Some(Role::Middle));
        assert_eq!(build.masteries, vec![(511, 1), (513, 3)]);
        assert_eq!(
            build.runes,
            vec![
                ("quintessence".to_owned(), vec![2]),
                ("mark".to_owned(), vec![1, 1])
            ]
        );
    }

    #[test]
    fn bad_embedded_json_gives_empty_lists() {
        let raw = RawClassicBuild {
            masteries: "not json".to_owned(),
            runes: String::new(),
            ..RawClassicBuild::default()
        };
        let build = classic_build(raw);
        assert!(build.masteries.is_empty());
        assert!(build.runes.is_empty());
    }

    #[test]
    fn matchup_pp_is_relative_to_the_champion() {
        let m = MatchupStats {
            opponent_id: 1,
            games: 10,
            win_rate: 0.56,
            lane_win_rate: None,
            champion_win_rate: 0.515,
            tier: None,
            patch: String::new(),
        };
        assert!((m.pp() - 0.045).abs() < 1e-9);
    }
}
