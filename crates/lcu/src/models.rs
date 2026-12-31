//! Serde models for LCU payloads.
//!
//! Field names and types follow the LCU OpenAPI schema (checked against the
//! community dump for client 16.21). Every struct ignores unknown fields and
//! defaults missing ones, because the client adds and drops fields between
//! patches. Signed 32/64-bit schema integers are `i64`; unsigned ones are
//! `u64`. Champion, item, perk and summoner spell ids are `i64` except where
//! the schema says unsigned (summoner spells in champ select).

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// Implements `From<String>` / `Into<String>` for a string enum with an
/// `Unknown(String)` fallback, so serde can use `#[serde(from, into)]`.
macro_rules! string_enum {
    ($ty:ident { $($variant:ident => $text:literal),+ $(,)? }) => {
        impl From<String> for $ty {
            fn from(s: String) -> Self {
                match s.as_str() {
                    $($text => Self::$variant,)+
                    _ => Self::Unknown(s),
                }
            }
        }

        impl From<$ty> for String {
            fn from(v: $ty) -> Self {
                v.as_str().to_owned()
            }
        }

        impl $ty {
            /// The string the client uses for this value.
            pub fn as_str(&self) -> &str {
                match self {
                    $(Self::$variant => $text,)+
                    Self::Unknown(s) => s,
                }
            }
        }
    };
}

// ---------------------------------------------------------------- summoner

/// `/lol-summoner/v1/current-summoner`, `/lol-summoner/v2/summoners/puuid/{puuid}`
/// and `/lol-summoner/v1/summoners/{id}`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Summoner {
    pub summoner_id: u64,
    pub account_id: u64,
    pub puuid: String,
    /// Riot ID name part.
    pub game_name: String,
    /// Riot ID tag part (without `#`).
    pub tag_line: String,
    /// Legacy summoner name. Often empty since Riot IDs replaced it.
    pub display_name: String,
    pub internal_name: String,
    pub profile_icon_id: i64,
    pub summoner_level: u64,
    pub percent_complete_for_next_level: u64,
    pub xp_since_last_level: u64,
    pub xp_until_next_level: u64,
}

// ---------------------------------------------------------------- gameflow

/// `/lol-gameflow/v1/gameflow-phase`, also the `phase` of a gameflow session.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(from = "String", into = "String")]
pub enum GameflowPhase {
    #[default]
    None,
    Lobby,
    Matchmaking,
    CheckedIntoTournament,
    ReadyCheck,
    ChampSelect,
    GameStart,
    FailedToLaunch,
    InProgress,
    Reconnect,
    WaitingForStats,
    PreEndOfGame,
    EndOfGame,
    TerminatedInError,
    /// A phase this version does not know about.
    Unknown(String),
}

string_enum!(GameflowPhase {
    None => "None",
    Lobby => "Lobby",
    Matchmaking => "Matchmaking",
    CheckedIntoTournament => "CheckedIntoTournament",
    ReadyCheck => "ReadyCheck",
    ChampSelect => "ChampSelect",
    GameStart => "GameStart",
    FailedToLaunch => "FailedToLaunch",
    InProgress => "InProgress",
    Reconnect => "Reconnect",
    WaitingForStats => "WaitingForStats",
    PreEndOfGame => "PreEndOfGame",
    EndOfGame => "EndOfGame",
    TerminatedInError => "TerminatedInError",
});

/// `/lol-gameflow/v1/session`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct GameflowSession {
    pub phase: GameflowPhase,
    pub game_data: GameflowGameData,
    pub map: GameflowMap,
}

/// `GET /riotclient/region-locale`: the language of the client and the game.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RegionLocale {
    /// For example `en_US`.
    pub locale: String,
}

/// `gameData` of a gameflow session.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct GameflowGameData {
    pub game_id: u64,
    pub queue: GameflowQueue,
    pub is_custom_game: bool,
    /// Players on team 100. Shape varies by phase, so kept raw.
    pub team_one: Vec<Value>,
    /// Players on team 200. Shape varies by phase, so kept raw.
    pub team_two: Vec<Value>,
    pub player_champion_selections: Vec<Value>,
}

/// `gameData.queue` of a gameflow session.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct GameflowQueue {
    /// Queue id, e.g. 420 for ranked solo/duo. `-1` outside a queue.
    pub id: i64,
    pub map_id: i64,
    pub name: String,
    pub description: String,
    pub game_mode: String,
    /// Queue type, e.g. `RANKED_SOLO_5x5`.
    #[serde(rename = "type")]
    pub kind: String,
    pub is_ranked: bool,
}

/// `map` of a gameflow session.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct GameflowMap {
    pub id: i64,
    pub name: String,
    pub game_mode: String,
}

// ---------------------------------------------------------------- champ select

/// `/lol-champ-select/v1/session`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ChampSelectSession {
    pub game_id: u64,
    pub queue_id: Option<i64>,
    pub timer: ChampSelectTimer,
    pub my_team: Vec<ChampSelectPlayer>,
    pub their_team: Vec<ChampSelectPlayer>,
    /// Action groups in turn order. Each inner list runs at the same time
    /// (e.g. all bans of a phase).
    pub actions: Vec<Vec<ChampSelectAction>>,
    pub bans: ChampSelectBans,
    pub local_player_cell_id: i64,
    pub is_spectating: bool,
    pub is_custom_game: bool,
    pub allow_rerolling: bool,
    pub rerolls_remaining: u64,
    pub bench_enabled: bool,
    /// True when each player first picks one of a few offered champions
    /// (ARAM Mayhem's champion cards). The cards are the resource at
    /// `/lol-lobby-team-builder/champ-select/v1/subset-champion-list`.
    pub allow_subset_champion_picks: bool,
    /// ARAM bench (older clients).
    pub bench_champions: Vec<BenchChampion>,
    /// ARAM bench champion ids (current clients).
    pub bench_champion_ids: Vec<i64>,
    /// Champion trades the local player can request or answer.
    pub trades: Vec<ChampSelectTrade>,
}

impl ChampSelectSession {
    /// The local player's cell, if they are in `myTeam`.
    pub fn local_player(&self) -> Option<&ChampSelectPlayer> {
        self.my_team
            .iter()
            .find(|p| p.cell_id == self.local_player_cell_id)
    }

    /// All actions, flattened in turn order.
    pub fn all_actions(&self) -> impl Iterator<Item = &ChampSelectAction> {
        self.actions.iter().flatten()
    }
}

/// A player cell in `myTeam` or `theirTeam`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ChampSelectPlayer {
    pub cell_id: i64,
    /// Locked or hovered champion. 0 when none.
    pub champion_id: i64,
    /// Hovered champion before it is this player's turn. 0 when none.
    pub champion_pick_intent: i64,
    /// `top`, `jungle`, `middle`, `bottom`, `utility`, or empty in blind
    /// pick and for the enemy team.
    pub assigned_position: String,
    /// 0 for hidden enemy players.
    pub summoner_id: u64,
    /// Empty for hidden enemy players.
    pub puuid: String,
    pub game_name: String,
    pub tag_line: String,
    pub spell1_id: u64,
    pub spell2_id: u64,
    pub selected_skin_id: i64,
    /// 1 (blue) or 2 (red).
    pub team: i64,
    pub is_autofilled: bool,
}

/// One champ select action.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ChampSelectAction {
    pub id: i64,
    pub actor_cell_id: i64,
    pub champion_id: i64,
    #[serde(rename = "type")]
    pub kind: ActionType,
    pub completed: bool,
    pub is_ally_action: bool,
    pub is_in_progress: bool,
    pub pick_turn: i64,
}

/// `type` of a champ select action.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(from = "String", into = "String")]
pub enum ActionType {
    #[default]
    Pick,
    Ban,
    /// Reveals the ban phase result in ten-ban drafts.
    TenBansReveal,
    Unknown(String),
}

string_enum!(ActionType {
    Pick => "pick",
    Ban => "ban",
    TenBansReveal => "ten_bans_reveal",
});

/// `bans` of a champ select session.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ChampSelectBans {
    pub my_team_bans: Vec<i64>,
    pub their_team_bans: Vec<i64>,
    pub num_bans: i64,
}

/// `timer` of a champ select session.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ChampSelectTimer {
    /// `PLANNING`, `BAN_PICK`, `FINALIZATION` or `GAME_STARTING`.
    pub phase: String,
    /// Milliseconds left when the session was produced.
    pub adjusted_time_left_in_phase: i64,
    pub total_time_in_phase: i64,
    pub is_infinite: bool,
    /// Client clock in epoch milliseconds when the timer was produced.
    pub internal_now_in_epoch_ms: u64,
}

/// A trade contract in `trades` of a champ select session.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ChampSelectTrade {
    /// Trade id for `/lol-champ-select/v1/session/trades/{id}/...`.
    pub id: i64,
    /// The teammate's cell.
    pub cell_id: i64,
    /// `AVAILABLE`, `BUSY`, `INVALID`, `RECEIVED`, `SENT`, ...
    pub state: String,
}

/// A chat conversation from `/lol-chat/v1/conversations`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ChatConversation {
    /// Conversation id (a chat room address).
    pub id: String,
    /// `chat`, `championSelect`, `customGame`, `postGame`, ...
    #[serde(rename = "type")]
    pub kind: String,
}

impl ChatConversation {
    /// `type` of the champ select (lobby) chat room.
    pub const CHAMP_SELECT: &'static str = "championSelect";
}

/// Body of `POST /lol-chat/v1/conversations/{id}/messages`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ChatMessage {
    /// Text to send.
    pub body: String,
    /// Always `chat`.
    #[serde(rename = "type")]
    pub kind: &'static str,
}

/// Body of `PATCH /lol-champ-select/v1/session/actions/{id}`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ActionPatch {
    /// Champion to hover in the action.
    pub champion_id: i64,
    /// `true` locks the champion in (or bans it). Left out of the body when
    /// `false`, which only hovers.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub completed: bool,
}

/// An ARAM bench champion.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct BenchChampion {
    pub champion_id: i64,
    pub is_priority: bool,
}

/// Body of `PATCH /lol-champ-select/v1/session/my-selection`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MySelection {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spell1_id: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spell2_id: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub selected_skin_id: Option<i64>,
}

// ---------------------------------------------------------------- ready check

/// `/lol-matchmaking/v1/ready-check`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ReadyCheck {
    /// `InProgress`, `EveryoneReady`, `StrangerNotReady`, `PartyNotReady`,
    /// `Error` or `Invalid`.
    pub state: String,
    /// `None`, `Accepted` or `Declined`.
    pub player_response: String,
    /// Seconds elapsed since the ready check started.
    pub timer: f64,
    pub decliner_ids: Vec<u64>,
    pub suppress_ux: bool,
}

impl ReadyCheck {
    /// True while the local player still has to answer.
    pub fn awaiting_response(&self) -> bool {
        self.state == "InProgress" && self.player_response == "None"
    }
}

// ---------------------------------------------------------------- perks

/// A rune page from `/lol-perks/v1/pages` or `/lol-perks/v1/currentpage`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PerkPage {
    pub id: i64,
    pub name: String,
    pub primary_style_id: i64,
    pub sub_style_id: i64,
    /// Nine ids: keystone, three primary runes, two secondary runes, three
    /// stat shards.
    pub selected_perk_ids: Vec<i64>,
    pub current: bool,
    pub is_active: bool,
    pub is_deletable: bool,
    pub is_editable: bool,
    pub is_valid: bool,
    pub is_temporary: bool,
    /// Epoch milliseconds.
    pub last_modified: u64,
    pub order: i64,
}

/// Body of `POST /lol-perks/v1/pages`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewPerkPage {
    pub name: String,
    pub primary_style_id: i64,
    pub sub_style_id: i64,
    pub selected_perk_ids: Vec<i64>,
    /// Make the new page the current page.
    pub current: bool,
}

/// `/lol-perks/v1/inventory`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PerkInventory {
    /// Total editable pages the account may own.
    pub owned_page_count: u64,
    pub custom_page_count: Option<u64>,
    pub can_add_custom_page: Option<bool>,
    pub is_custom_page_creation_unlocked: Option<bool>,
}

// ---------------------------------------------------------------- item sets

/// `/lol-item-sets/v1/item-sets/{summonerId}/sets`, read and written whole.
///
/// Unknown fields are kept in `extra` so a read-modify-write does not drop
/// data the client added.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ItemSets {
    pub account_id: u64,
    pub item_sets: Vec<ItemSet>,
    pub timestamp: u64,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// One item set.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ItemSet {
    /// Client-chosen unique id. Any unique string works.
    pub uid: String,
    pub title: String,
    pub associated_champions: Vec<i64>,
    /// Map ids, e.g. 11 for Summoner's Rift, 12 for Howling Abyss.
    pub associated_maps: Vec<i64>,
    pub blocks: Vec<ItemSetBlock>,
    /// `any`, `SR`, `HA`, ...
    pub map: String,
    /// `any`, `CLASSIC`, `ARAM`, ...
    pub mode: String,
    /// `custom` for user sets.
    #[serde(rename = "type")]
    pub kind: String,
    pub sortrank: i64,
    pub started_from: String,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Default for ItemSet {
    fn default() -> Self {
        Self {
            uid: String::new(),
            title: String::new(),
            associated_champions: Vec::new(),
            associated_maps: Vec::new(),
            blocks: Vec::new(),
            map: "any".into(),
            mode: "any".into(),
            kind: "custom".into(),
            sortrank: 0,
            started_from: "blank".into(),
            extra: Map::new(),
        }
    }
}

/// A titled row of items inside an item set.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ItemSetBlock {
    /// Block title shown in the shop.
    #[serde(rename = "type")]
    pub kind: String,
    pub items: Vec<ItemSetItem>,
    pub hide_if_summoner_spell: String,
    pub show_if_summoner_spell: String,
}

/// An item entry. The client stores the id as a string.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ItemSetItem {
    pub id: String,
    pub count: i64,
}

/// One player in `gameData.teamOne` / `teamTwo` of a gameflow session
/// while a game runs. Parse the raw values with
/// [`GameflowGameData::players`].
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct GameflowPlayer {
    pub puuid: String,
    pub summoner_id: u64,
    pub champion_id: i64,
    /// Summoner name; older clients only. Empty or a Riot ID on newer ones.
    pub summoner_name: String,
    /// Riot ID game name, when the client sends it.
    pub game_name: String,
    /// Riot ID tag line, when the client sends it.
    pub tag_line: String,
    /// `TOP`, `JUNGLE`, `MIDDLE`, `BOTTOM`, `UTILITY`; empty in blind modes.
    pub selected_position: String,
    /// Party id: players who queued together share it.
    pub team_participant_id: Option<u64>,
    pub profile_icon_id: i64,
}

impl GameflowGameData {
    /// Typed players of team 100 (`teamOne`) and team 200 (`teamTwo`).
    /// Entries that do not parse are skipped.
    pub fn players(&self) -> (Vec<GameflowPlayer>, Vec<GameflowPlayer>) {
        let parse = |team: &[Value]| {
            team.iter()
                .filter_map(|v| serde_json::from_value(v.clone()).ok())
                .collect()
        };
        (parse(&self.team_one), parse(&self.team_two))
    }

    /// The picks of both teams (`playerChampionSelections`), team 100
    /// first. Only the PUUID and the champion are set. In games without
    /// assigned positions this is the order of the game's own player list,
    /// which `teamOne` and `teamTwo` do not keep.
    pub fn selections(&self) -> Vec<GameflowPlayer> {
        self.player_champion_selections
            .iter()
            .filter_map(|v| serde_json::from_value(v.clone()).ok())
            .collect()
    }
}

// ---------------------------------------------------------------- mastery

/// One entry of `/lol-collections/v1/inventories/{summonerId}/champion-mastery`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ChampionMastery {
    pub champion_id: i64,
    pub champion_level: i64,
    pub champion_points: i64,
}

// ---------------------------------------------------------------- challenges

/// Progress in one challenge, from
/// `/lol-challenges/v1/challenges/local-player` (a map by challenge id).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Challenge {
    pub id: i64,
    pub current_value: f64,
    /// Value each level (`IRON` … `MASTER`) starts at.
    pub thresholds: HashMap<String, ChallengeThreshold>,
    /// What the player has done so far: champion ids when the challenge
    /// counts champions.
    pub completed_ids: Vec<i64>,
}

/// One level of a [`Challenge`].
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ChallengeThreshold {
    pub value: f64,
}

// ---------------------------------------------------------------- ranked

/// `/lol-ranked/v1/current-ranked-stats` and `/lol-ranked/v1/ranked-stats/{puuid}`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RankedStats {
    pub queues: Vec<RankedQueueStats>,
    #[serde(rename = "highestCurrentSeasonReachedTierSR")]
    pub highest_current_season_reached_tier_sr: String,
    pub highest_previous_season_end_tier: String,
}

impl RankedStats {
    /// Stats for one queue type, e.g. `RANKED_SOLO_5x5`.
    pub fn queue(&self, queue_type: &str) -> Option<&RankedQueueStats> {
        self.queues.iter().find(|q| q.queue_type == queue_type)
    }
}

/// Ranked stats for one queue.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RankedQueueStats {
    /// `RANKED_SOLO_5x5`, `RANKED_FLEX_SR`, `RANKED_TFT`, ...
    pub queue_type: String,
    /// `IRON` … `CHALLENGER`, or empty / `NONE` when unranked.
    pub tier: String,
    /// `I`–`IV`, or `NA` for unranked and apex tiers.
    pub division: String,
    pub league_points: i64,
    pub wins: i64,
    pub losses: i64,
    pub is_provisional: bool,
    pub provisional_games_remaining: i64,
    pub mini_series_progress: String,
    pub highest_tier: String,
    pub highest_division: String,
    pub previous_season_end_tier: String,
    pub previous_season_end_division: String,
}

impl RankedQueueStats {
    /// True when the queue has a placed tier.
    pub fn is_ranked(&self) -> bool {
        !self.tier.is_empty() && self.tier != "NONE"
    }
}

// ---------------------------------------------------------------- match history

/// `/lol-match-history/v1/products/lol/{puuid}/matches`.
///
/// Each game lists only the requested player in `participants` and
/// `participantIdentities`; the full game needs another endpoint.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct MatchHistory {
    pub platform_id: String,
    pub account_id: u64,
    pub games: MatchHistoryGames,
}

/// `games` of a match history response.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct MatchHistoryGames {
    pub game_index_begin: u64,
    pub game_index_end: u64,
    pub game_count: u64,
    pub game_begin_date: String,
    pub game_end_date: String,
    pub games: Vec<MatchHistoryGame>,
}

/// One game in match history.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct MatchHistoryGame {
    pub game_id: u64,
    pub platform_id: String,
    /// Epoch milliseconds.
    pub game_creation: u64,
    pub game_creation_date: String,
    /// Seconds.
    pub game_duration: u64,
    pub queue_id: i64,
    pub map_id: i64,
    pub season_id: i64,
    pub game_version: String,
    pub game_mode: String,
    pub game_type: String,
    pub participants: Vec<MatchParticipant>,
    pub participant_identities: Vec<ParticipantIdentity>,
    /// Both teams. Only `/lol-match-history/v1/games/{gameId}` fills it.
    pub teams: Vec<GameTeam>,
}

impl MatchHistoryGame {
    /// The participant whose identity has `puuid`.
    pub fn participant_by_puuid(&self, puuid: &str) -> Option<&MatchParticipant> {
        let id = self
            .participant_identities
            .iter()
            .find(|i| i.player.puuid == puuid)?
            .participant_id;
        self.participants.iter().find(|p| p.participant_id == id)
    }
}

/// A participant in a match history game.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct MatchParticipant {
    pub participant_id: i64,
    pub team_id: i64,
    pub champion_id: i64,
    pub spell1_id: i64,
    pub spell2_id: i64,
    pub stats: ParticipantStats,
    pub timeline: ParticipantTimeline,
}

/// Selected end of game stats for a match history participant.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ParticipantStats {
    pub win: bool,
    pub kills: i64,
    pub deaths: i64,
    pub assists: i64,
    pub champ_level: i64,
    pub gold_earned: i64,
    pub total_minions_killed: i64,
    pub neutral_minions_killed: i64,
    pub vision_score: i64,
    pub total_damage_dealt_to_champions: i64,
    pub item0: i64,
    pub item1: i64,
    pub item2: i64,
    pub item3: i64,
    pub item4: i64,
    pub item5: i64,
    /// Trinket slot.
    pub item6: i64,
    /// The role quest's item slot.
    pub role_bound_item: i64,
    pub perk_primary_style: i64,
    pub perk_sub_style: i64,
    pub perk0: i64,
    pub perk1: i64,
    pub perk2: i64,
    pub perk3: i64,
    pub perk4: i64,
    pub perk5: i64,
    // The fields below are only filled by `/lol-match-history/v1/games/{gameId}`.
    pub gold_spent: i64,
    pub physical_damage_dealt_to_champions: i64,
    pub magic_damage_dealt_to_champions: i64,
    pub true_damage_dealt_to_champions: i64,
    pub total_damage_dealt: i64,
    pub physical_damage_dealt: i64,
    pub magic_damage_dealt: i64,
    pub true_damage_dealt: i64,
    pub largest_critical_strike: i64,
    pub damage_dealt_to_objectives: i64,
    pub damage_dealt_to_turrets: i64,
    pub total_heal: i64,
    pub total_damage_taken: i64,
    pub physical_damage_taken: i64,
    /// The LCU spells this field `magicalDamageTaken`.
    #[serde(rename = "magicalDamageTaken")]
    pub magic_damage_taken: i64,
    pub true_damage_taken: i64,
    pub damage_self_mitigated: i64,
    pub wards_placed: i64,
    pub wards_killed: i64,
    pub vision_wards_bought_in_game: i64,
    pub largest_killing_spree: i64,
    pub largest_multi_kill: i64,
    #[serde(rename = "timeCCingOthers")]
    pub time_ccing_others: i64,
    pub turret_kills: i64,
    pub inhibitor_kills: i64,
    pub double_kills: i64,
    pub triple_kills: i64,
    pub quadra_kills: i64,
    pub penta_kills: i64,
    pub first_blood_kill: bool,
    /// Arena and ARAM Mayhem augments, 0 for empty slots.
    pub player_augment1: i64,
    pub player_augment2: i64,
    pub player_augment3: i64,
    pub player_augment4: i64,
    pub player_augment5: i64,
    pub player_augment6: i64,
    /// Arena team (1 to 8), 0 outside Arena.
    pub player_subteam_id: i64,
    /// Arena placement (1 to 8), 0 outside Arena.
    pub subteam_placement: i64,
}

impl ParticipantStats {
    /// `item0..item6`, 0 for empty slots.
    pub fn items(&self) -> [i64; 7] {
        [
            self.item0, self.item1, self.item2, self.item3, self.item4, self.item5, self.item6,
        ]
    }

    /// Lane minions plus jungle monsters.
    pub fn cs(&self) -> i64 {
        self.total_minions_killed + self.neutral_minions_killed
    }

    /// Chosen augments in slot order, empty slots left out.
    pub fn augments(&self) -> Vec<i64> {
        [
            self.player_augment1,
            self.player_augment2,
            self.player_augment3,
            self.player_augment4,
            self.player_augment5,
            self.player_augment6,
        ]
        .into_iter()
        .filter(|&a| a > 0)
        .collect()
    }
}

/// A team of a full game.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct GameTeam {
    /// 100 (blue) or 200 (red).
    pub team_id: i64,
    /// `"Win"` or `"Fail"`.
    pub win: String,
    pub bans: Vec<GameBan>,
    pub tower_kills: i64,
    pub inhibitor_kills: i64,
    pub baron_kills: i64,
    pub dragon_kills: i64,
    pub rift_herald_kills: i64,
    pub horde_kills: i64,
}

impl GameTeam {
    /// True when the team won.
    pub fn won(&self) -> bool {
        self.win.eq_ignore_ascii_case("win")
    }
}

/// A ban of a full game.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct GameBan {
    pub champion_id: i64,
    pub pick_turn: i64,
}

/// `/lol-match-history/v1/game-timelines/{gameId}`: one frame per minute.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct GameTimeline {
    pub frames: Vec<TimelineFrame>,
}

/// One frame of a game timeline.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TimelineFrame {
    /// Milliseconds since the game started.
    pub timestamp: i64,
    /// Snapshot per participant, keyed by participant id (`"1"` to `"10"`).
    pub participant_frames: std::collections::HashMap<String, TimelineParticipantFrame>,
    /// Events since the previous frame.
    pub events: Vec<TimelineEvent>,
}

/// A participant's state at a frame.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TimelineParticipantFrame {
    pub participant_id: i64,
    pub current_gold: i64,
    pub total_gold: i64,
    pub level: i64,
    pub xp: i64,
    pub minions_killed: i64,
    pub jungle_minions_killed: i64,
    pub position: Option<TimelinePosition>,
}

/// A map position.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TimelinePosition {
    pub x: i64,
    pub y: i64,
}

/// A timeline event. `type` is `CHAMPION_KILL`, `BUILDING_KILL`,
/// `ELITE_MONSTER_KILL`, `WARD_PLACED`, `WARD_KILL`, `ITEM_PURCHASED`, ...
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TimelineEvent {
    #[serde(rename = "type")]
    pub kind: String,
    pub timestamp: i64,
    pub participant_id: i64,
    pub killer_id: i64,
    pub victim_id: i64,
    pub assisting_participant_ids: Vec<i64>,
    pub position: Option<TimelinePosition>,
    pub team_id: i64,
    pub item_id: i64,
    pub monster_type: String,
    pub building_type: String,
    pub ward_type: String,
    pub creator_id: i64,
}

/// `timeline` of a match history participant (lane and role only).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ParticipantTimeline {
    pub lane: String,
    pub role: String,
}

/// Maps a participant id to a player.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ParticipantIdentity {
    pub participant_id: i64,
    pub player: ParticipantPlayer,
}

/// Player details of a participant identity.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ParticipantPlayer {
    pub puuid: String,
    pub summoner_id: u64,
    pub account_id: u64,
    pub summoner_name: String,
    pub game_name: String,
    pub tag_line: String,
    pub platform_id: String,
    pub profile_icon: i64,
}

// ---------------------------------------------------------------- end of game

/// `/lol-end-of-game/v1/eog-stats-block`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct EogStatsBlock {
    pub game_id: u64,
    /// Seconds.
    pub game_length: i64,
    pub game_mode: String,
    pub game_type: String,
    pub queue_type: String,
    pub ranked: bool,
    /// Epoch milliseconds.
    pub end_of_game_timestamp: i64,
    pub local_player: Option<EogPlayer>,
    pub teams: Vec<EogTeam>,
}

/// A team in the end of game stats.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct EogTeam {
    pub team_id: i64,
    pub is_winning_team: bool,
    pub is_player_team: bool,
    pub players: Vec<EogPlayer>,
    /// Team totals keyed like player stats.
    pub stats: Map<String, Value>,
}

/// A player in the end of game stats.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct EogPlayer {
    pub puuid: String,
    pub summoner_id: u64,
    pub riot_id_game_name: String,
    pub riot_id_tag_line: String,
    pub summoner_name: String,
    pub champion_id: i64,
    pub champion_name: String,
    pub team_id: i64,
    pub level: i64,
    pub items: Vec<i64>,
    pub spell1_id: i64,
    pub spell2_id: i64,
    pub profile_icon_id: i64,
    pub selected_position: String,
    pub detected_team_position: String,
    pub bot_player: bool,
    pub leaver: bool,
    pub is_local_player: bool,
    /// Stat values keyed by upper-case names such as `CHAMPIONS_KILLED`,
    /// `NUM_DEATHS`, `ASSISTS`, `MINIONS_KILLED`, `GOLD_EARNED`.
    pub stats: Map<String, Value>,
}

impl EogPlayer {
    /// An integer stat by key, e.g. `CHAMPIONS_KILLED`.
    pub fn stat(&self, key: &str) -> Option<i64> {
        let v = self.stats.get(key)?;
        v.as_i64().or_else(|| v.as_f64().map(|f| f as i64))
    }
}

// ---------------------------------------------------------------- lobby

/// `/lol-lobby/v2/lobby`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Lobby {
    pub party_id: String,
    pub party_type: String,
    pub can_start_activity: bool,
    pub game_config: LobbyGameConfig,
    pub local_member: Option<LobbyMember>,
    pub members: Vec<LobbyMember>,
}

/// `gameConfig` of a lobby.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct LobbyGameConfig {
    pub queue_id: i64,
    pub map_id: i64,
    pub game_mode: String,
    pub pick_type: String,
    pub is_custom: bool,
    pub max_lobby_size: i64,
    pub show_position_selector: bool,
}

/// A lobby member.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct LobbyMember {
    pub summoner_id: u64,
    pub puuid: String,
    pub summoner_name: String,
    pub summoner_icon_id: i64,
    pub summoner_level: u64,
    pub is_leader: bool,
    pub is_bot: bool,
    pub team_id: i64,
    /// `TOP`, `JUNGLE`, `MIDDLE`, `BOTTOM`, `UTILITY`, `FILL` or `UNSELECTED`.
    pub first_position_preference: String,
    pub second_position_preference: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phase_roundtrip_and_unknown() {
        let p: GameflowPhase = serde_json::from_str("\"ChampSelect\"").unwrap();
        assert_eq!(p, GameflowPhase::ChampSelect);
        let p: GameflowPhase = serde_json::from_str("\"Spectating\"").unwrap();
        assert_eq!(p, GameflowPhase::Unknown("Spectating".into()));
        assert_eq!(serde_json::to_string(&p).unwrap(), "\"Spectating\"");
        assert_eq!(
            serde_json::to_string(&GameflowPhase::None).unwrap(),
            "\"None\""
        );
    }

    #[test]
    fn action_type_strings() {
        let a: ActionType = serde_json::from_str("\"ten_bans_reveal\"").unwrap();
        assert_eq!(a, ActionType::TenBansReveal);
        assert_eq!(ActionType::Ban.as_str(), "ban");
        let a: ActionType = serde_json::from_str("\"vote\"").unwrap();
        assert_eq!(a, ActionType::Unknown("vote".into()));
    }

    #[test]
    fn my_selection_skips_none() {
        let body = MySelection {
            spell1_id: Some(4),
            spell2_id: Some(14),
            selected_skin_id: None,
        };
        assert_eq!(
            serde_json::to_string(&body).unwrap(),
            r#"{"spell1Id":4,"spell2Id":14}"#
        );
    }
}
