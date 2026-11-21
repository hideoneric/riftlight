//! Response types for the Riot Web API.
//!
//! Field names follow Riot's JSON (`camelCase`). Fields that Riot documents as
//! optional, or that Riot has been removing (such as `summonerId`), are
//! `Option`. Most structs use `#[serde(default)]` so that a field Riot drops in
//! the future does not break decoding. Unknown fields are ignored.
//!
//! Numeric game ids (champions, items, runes, summoner spells) are `i64`.

mod matches;

pub use matches::*;

use serde::{Deserialize, Serialize};

/// account-v1 `AccountDto`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountDto {
    /// Encrypted PUUID, globally unique and stable.
    pub puuid: String,
    /// The name part of the Riot ID. Absent for accounts that never set one.
    #[serde(default)]
    pub game_name: Option<String>,
    /// The tag part of the Riot ID, without the `#`.
    #[serde(default)]
    pub tag_line: Option<String>,
}

/// summoner-v4 `SummonerDTO`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SummonerDto {
    /// Encrypted PUUID.
    pub puuid: String,
    /// Encrypted summoner id. Riot is removing this field.
    pub id: Option<String>,
    /// Profile icon id, for Data Dragon `profileicon/<id>.png`.
    pub profile_icon_id: i64,
    /// Epoch milliseconds of the last change to the summoner.
    pub revision_date: i64,
    /// Summoner level.
    pub summoner_level: i64,
}

/// league-v4 `LeagueEntryDTO`: one ranked queue entry of one player.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct LeagueEntryDto {
    /// League id. Absent for some entries.
    pub league_id: Option<String>,
    /// Encrypted PUUID.
    pub puuid: Option<String>,
    /// Encrypted summoner id. Riot is removing this field.
    pub summoner_id: Option<String>,
    /// `RANKED_SOLO_5x5`, `RANKED_FLEX_SR` or `RANKED_FLEX_TT`.
    pub queue_type: String,
    /// `IRON` .. `CHALLENGER`.
    pub tier: Option<String>,
    /// Division `I` .. `IV`. Apex tiers always report `I`.
    pub rank: Option<String>,
    /// League points.
    pub league_points: i32,
    /// Wins this season.
    pub wins: i32,
    /// Losses this season.
    pub losses: i32,
    /// On a win streak.
    pub hot_streak: bool,
    /// Has played many games in this league.
    pub veteran: bool,
    /// Recently joined this league.
    pub fresh_blood: bool,
    /// Decaying or inactive.
    pub inactive: bool,
    /// Promotion series, when one is running (legacy).
    pub mini_series: Option<MiniSeriesDto>,
}

/// league-v4 `MiniSeriesDTO`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct MiniSeriesDto {
    /// Losses in the series.
    pub losses: i32,
    /// Progress string such as `"WLN"`.
    pub progress: String,
    /// Wins needed.
    pub target: i32,
    /// Wins in the series.
    pub wins: i32,
}

/// league-v4 `LeagueListDTO`: a Challenger, Grandmaster or Master ladder.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct LeagueListDto {
    /// League id.
    pub league_id: Option<String>,
    /// `CHALLENGER`, `GRANDMASTER` or `MASTER`.
    pub tier: String,
    /// League display name.
    pub name: Option<String>,
    /// Queue type such as `RANKED_SOLO_5x5`.
    pub queue: Option<String>,
    /// Players in the league.
    pub entries: Vec<LeagueItemDto>,
}

/// league-v4 `LeagueItemDTO`: one player in an apex ladder.
///
/// Apex entries now carry `puuid`; `summonerId` is being removed. Both are
/// optional so either shape decodes.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct LeagueItemDto {
    /// Encrypted PUUID.
    pub puuid: Option<String>,
    /// Encrypted summoner id. Riot is removing this field.
    pub summoner_id: Option<String>,
    /// Division, always `I` for apex tiers.
    pub rank: Option<String>,
    /// League points.
    pub league_points: i32,
    /// Wins this season.
    pub wins: i32,
    /// Losses this season.
    pub losses: i32,
    /// On a win streak.
    pub hot_streak: bool,
    /// Has played many games in this league.
    pub veteran: bool,
    /// Recently joined this league.
    pub fresh_blood: bool,
    /// Decaying or inactive.
    pub inactive: bool,
    /// Promotion series (legacy).
    pub mini_series: Option<MiniSeriesDto>,
}

/// champion-mastery-v4 `ChampionMasteryDto`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ChampionMasteryDto {
    /// Encrypted PUUID.
    pub puuid: String,
    /// Champion key (numeric id).
    pub champion_id: i64,
    /// Mastery level.
    pub champion_level: i32,
    /// Total mastery points.
    pub champion_points: i64,
    /// Epoch milliseconds of the last game on this champion.
    pub last_play_time: i64,
    /// Points earned since the current level.
    pub champion_points_since_last_level: i64,
    /// Points needed for the next level (0 at level cap).
    pub champion_points_until_next_level: i64,
    /// Marks of mastery required for the next level.
    pub mark_required_for_next_level: i32,
    /// Tokens earned toward the next level.
    pub tokens_earned: i32,
    /// Season milestone reached.
    pub champion_season_milestone: i32,
    /// Grades earned toward the current milestone, e.g. `["S-", "A+"]`.
    pub milestone_grades: Option<Vec<String>>,
    /// Legacy chest flag.
    pub chest_granted: Option<bool>,
}

/// spectator-v5 `CurrentGameInfo`: a game in progress.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CurrentGameInfo {
    /// Game id (the numeric part of the match id).
    pub game_id: i64,
    /// `MATCHED_GAME`, `CUSTOM_GAME` or `TUTORIAL_GAME`.
    pub game_type: String,
    /// Epoch milliseconds when the game started.
    pub game_start_time: i64,
    /// Map id (11 = Summoner's Rift).
    pub map_id: i64,
    /// Seconds since the game started.
    pub game_length: i64,
    /// Platform id such as `NA1`.
    pub platform_id: String,
    /// Game mode such as `CLASSIC` or `ARAM`.
    pub game_mode: String,
    /// Queue id; absent for custom games.
    pub game_queue_config_id: Option<i64>,
    /// Bans in pick order.
    pub banned_champions: Vec<BannedChampion>,
    /// The ten (or fewer) players.
    pub participants: Vec<CurrentGameParticipant>,
}

/// spectator-v5 `BannedChampion`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct BannedChampion {
    /// Turn in which the ban happened.
    pub pick_turn: i32,
    /// Banned champion key, -1 for no ban.
    pub champion_id: i64,
    /// 100 (blue) or 200 (red).
    pub team_id: i64,
}

/// spectator-v5 `CurrentGameParticipant`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CurrentGameParticipant {
    /// Encrypted PUUID; absent for bots.
    pub puuid: Option<String>,
    /// Riot ID as `name#tag`.
    pub riot_id: Option<String>,
    /// Champion key.
    pub champion_id: i64,
    /// 100 (blue) or 200 (red).
    pub team_id: i64,
    /// First summoner spell key.
    pub spell1_id: i64,
    /// Second summoner spell key.
    pub spell2_id: i64,
    /// Profile icon id.
    pub profile_icon_id: i64,
    /// Whether the participant is a bot.
    pub bot: bool,
    /// Rune page, when visible.
    pub perks: Option<SpectatorPerks>,
}

/// spectator-v5 `Perks`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SpectatorPerks {
    /// Selected perks, including stat shards.
    pub perk_ids: Vec<i64>,
    /// Primary tree id.
    pub perk_style: i64,
    /// Secondary tree id.
    pub perk_sub_style: i64,
}
