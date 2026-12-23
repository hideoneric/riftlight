//! match-v5 match and timeline types.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

/// match-v5 `MatchDto`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MatchDto {
    /// Match id and participant PUUIDs.
    pub metadata: MetadataDto,
    /// Game data.
    pub info: InfoDto,
}

/// match-v5 `MetadataDto`, also used by the timeline.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MetadataDto {
    /// Match id such as `EUW1_7123456789`.
    pub match_id: String,
    /// Data format version.
    #[serde(default)]
    pub data_version: Option<String>,
    /// Participant PUUIDs in participant order.
    #[serde(default)]
    pub participants: Vec<String>,
}

/// match-v5 `InfoDto`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct InfoDto {
    /// Game id (the numeric part of the match id).
    pub game_id: i64,
    /// Epoch milliseconds when the game was created on the server.
    pub game_creation: i64,
    /// Game length in seconds (in milliseconds for games before patch 11.20).
    pub game_duration: i64,
    /// Epoch milliseconds when the game started.
    pub game_start_timestamp: i64,
    /// Epoch milliseconds when the game ended. Absent for old games.
    pub game_end_timestamp: Option<i64>,
    /// Client version such as `"14.23.636.1234"`. The first two parts are the patch.
    pub game_version: String,
    /// Game mode such as `CLASSIC`.
    pub game_mode: String,
    /// Game type such as `MATCHED_GAME`.
    pub game_type: String,
    /// Queue id (420 = ranked solo, 440 = ranked flex, 450 = ARAM).
    pub queue_id: i32,
    /// Map id (11 = Summoner's Rift).
    pub map_id: i32,
    /// Platform id such as `EUW1`.
    pub platform_id: String,
    /// `GameComplete`, `Abort_Unexpected`, etc. Absent for old games.
    pub end_of_game_result: Option<String>,
    /// The players.
    pub participants: Vec<ParticipantDto>,
    /// Both teams.
    pub teams: Vec<TeamDto>,
}

/// match-v5 `ParticipantDto`. Only the fields Riftlight uses are decoded.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ParticipantDto {
    /// 1-based participant id, matching the timeline.
    pub participant_id: i32,
    /// Encrypted PUUID.
    pub puuid: String,
    /// Riot ID name.
    pub riot_id_game_name: Option<String>,
    /// Riot ID tag. Riot spells this field `riotIdTagline`.
    #[serde(rename = "riotIdTagline")]
    pub riot_id_tagline: Option<String>,
    /// Champion key.
    pub champion_id: i64,
    /// Champion id string such as `"MonkeyKing"`.
    pub champion_name: String,
    /// 100 (blue) or 200 (red).
    pub team_id: i32,
    /// Normalized role: `TOP`, `JUNGLE`, `MIDDLE`, `BOTTOM`, `UTILITY`, or
    /// empty when Riot could not assign one (e.g. ARAM).
    pub team_position: String,
    /// Riot's per-player role guess, same values as `team_position` plus `Invalid`.
    pub individual_position: String,
    /// Whether this player's team won.
    pub win: bool,
    /// Kills.
    pub kills: i32,
    /// Deaths.
    pub deaths: i32,
    /// Assists.
    pub assists: i32,
    /// Lane minions killed.
    pub total_minions_killed: i32,
    /// Jungle monsters killed.
    pub neutral_minions_killed: i32,
    /// Gold earned.
    pub gold_earned: i32,
    /// Damage dealt to champions.
    pub total_damage_dealt_to_champions: i32,
    /// Vision score.
    pub vision_score: i32,
    /// Final champion level.
    pub champ_level: i32,
    /// Item slot 0 (0 = empty).
    pub item0: i64,
    /// Item slot 1.
    pub item1: i64,
    /// Item slot 2.
    pub item2: i64,
    /// Item slot 3.
    pub item3: i64,
    /// Item slot 4.
    pub item4: i64,
    /// Item slot 5.
    pub item5: i64,
    /// Trinket slot.
    pub item6: i64,
    /// The role quest's item slot; 0 when empty or not reported.
    pub role_bound_item: i64,
    /// First summoner spell key (the D key by default).
    pub summoner1_id: i64,
    /// Second summoner spell key (the F key by default).
    pub summoner2_id: i64,
    /// Rune page.
    pub perks: PerksDto,
    /// Account level at the end of the game.
    pub summoner_level: i64,
    /// Profile icon id.
    pub profile_icon: i64,
    /// Gold spent.
    pub gold_spent: i32,
    /// Physical damage dealt to champions.
    pub physical_damage_dealt_to_champions: i64,
    /// Magic damage dealt to champions.
    pub magic_damage_dealt_to_champions: i64,
    /// True damage dealt to champions.
    pub true_damage_dealt_to_champions: i64,
    /// Damage dealt to everything.
    pub total_damage_dealt: i64,
    /// Physical damage dealt to everything.
    pub physical_damage_dealt: i64,
    /// Magic damage dealt to everything.
    pub magic_damage_dealt: i64,
    /// True damage dealt to everything.
    pub true_damage_dealt: i64,
    /// Largest critical strike.
    pub largest_critical_strike: i64,
    /// Damage dealt to epic monsters and buildings.
    pub damage_dealt_to_objectives: i64,
    /// Damage dealt to turrets.
    pub damage_dealt_to_turrets: i64,
    /// Healing done, self included.
    pub total_heal: i64,
    /// Healing done on teammates.
    pub total_heals_on_teammates: i64,
    /// Shields put on teammates.
    pub total_damage_shielded_on_teammates: i64,
    /// Damage taken.
    pub total_damage_taken: i64,
    /// Physical damage taken.
    pub physical_damage_taken: i64,
    /// Magic damage taken.
    pub magic_damage_taken: i64,
    /// True damage taken.
    pub true_damage_taken: i64,
    /// Damage blocked by armor, magic resist and shields.
    pub damage_self_mitigated: i64,
    /// Wards placed.
    pub wards_placed: i32,
    /// Wards destroyed.
    pub wards_killed: i32,
    /// Control wards bought.
    pub vision_wards_bought_in_game: i32,
    /// Largest killing spree.
    pub largest_killing_spree: i32,
    /// Largest multi kill (2 for a double kill).
    pub largest_multi_kill: i32,
    /// Crowd control score.
    #[serde(rename = "timeCCingOthers")]
    pub time_ccing_others: i64,
    /// Turrets destroyed.
    pub turret_kills: i32,
    /// Inhibitors destroyed.
    pub inhibitor_kills: i32,
    /// Double kills.
    pub double_kills: i32,
    /// Triple kills.
    pub triple_kills: i32,
    /// Quadra kills.
    pub quadra_kills: i32,
    /// Penta kills.
    pub penta_kills: i32,
    /// Took first blood.
    pub first_blood_kill: bool,
    /// Q casts.
    pub spell1_casts: i64,
    /// W casts.
    pub spell2_casts: i64,
    /// E casts.
    pub spell3_casts: i64,
    /// R casts.
    pub spell4_casts: i64,
    /// Augment slot 1 (Arena and ARAM Mayhem, 0 = empty).
    pub player_augment1: i64,
    /// Augment slot 2.
    pub player_augment2: i64,
    /// Augment slot 3.
    pub player_augment3: i64,
    /// Augment slot 4.
    pub player_augment4: i64,
    /// Augment slot 5.
    pub player_augment5: i64,
    /// Augment slot 6.
    pub player_augment6: i64,
    /// Arena team (1 to 8), 0 outside Arena.
    pub player_subteam_id: i32,
    /// Arena team placement (1 to 8), 0 outside Arena.
    pub subteam_placement: i32,
    /// Arena placement of the player, 0 outside Arena.
    pub placement: i32,
}

impl ParticipantDto {
    /// The seven item slots in order, trinket last.
    pub fn items(&self) -> [i64; 7] {
        [
            self.item0, self.item1, self.item2, self.item3, self.item4, self.item5, self.item6,
        ]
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

/// match-v5 `PerksDto`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PerksDto {
    /// Stat shards.
    pub stat_perks: PerkStatsDto,
    /// Primary (`description == "primaryStyle"`) and secondary
    /// (`"subStyle"`) trees.
    pub styles: Vec<PerkStyleDto>,
}

impl PerksDto {
    /// The primary tree.
    pub fn primary(&self) -> Option<&PerkStyleDto> {
        self.styles.iter().find(|s| s.description == "primaryStyle")
    }

    /// The secondary tree.
    pub fn secondary(&self) -> Option<&PerkStyleDto> {
        self.styles.iter().find(|s| s.description == "subStyle")
    }
}

/// match-v5 `PerkStatsDto`: the three stat shard perk ids.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PerkStatsDto {
    /// Bottom row shard (health).
    pub defense: i64,
    /// Middle row shard.
    pub flex: i64,
    /// Top row shard.
    pub offense: i64,
}

/// match-v5 `PerkStyleDto`: one rune tree.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PerkStyleDto {
    /// `"primaryStyle"` or `"subStyle"`.
    pub description: String,
    /// Tree id such as 8100 (Domination).
    pub style: i64,
    /// Chosen runes in row order: 4 for primary, 2 for secondary.
    pub selections: Vec<PerkStyleSelectionDto>,
}

/// match-v5 `PerkStyleSelectionDto`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PerkStyleSelectionDto {
    /// Rune id.
    pub perk: i64,
    /// End-of-game rune stat 1.
    pub var1: i64,
    /// End-of-game rune stat 2.
    pub var2: i64,
    /// End-of-game rune stat 3.
    pub var3: i64,
}

/// match-v5 `TeamDto`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TeamDto {
    /// 100 (blue) or 200 (red).
    pub team_id: i32,
    /// Whether the team won.
    pub win: bool,
    /// Bans by this team.
    pub bans: Vec<BanDto>,
    /// Objective counts.
    pub objectives: ObjectivesDto,
}

/// match-v5 `BanDto`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct BanDto {
    /// Banned champion key, -1 for no ban.
    pub champion_id: i64,
    /// Ban turn (1-based).
    pub pick_turn: i32,
}

/// match-v5 `ObjectivesDto`. Objectives that did not exist when the game was
/// played (voidgrubs as `horde`, `atakhan`) are `None`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ObjectivesDto {
    /// Baron Nashor.
    pub baron: Option<ObjectiveDto>,
    /// Champion kills.
    pub champion: Option<ObjectiveDto>,
    /// Dragons, including the Elder Dragon.
    pub dragon: Option<ObjectiveDto>,
    /// Voidgrubs.
    pub horde: Option<ObjectiveDto>,
    /// Inhibitors.
    pub inhibitor: Option<ObjectiveDto>,
    /// Rift Herald.
    pub rift_herald: Option<ObjectiveDto>,
    /// Towers.
    pub tower: Option<ObjectiveDto>,
    /// Atakhan.
    pub atakhan: Option<ObjectiveDto>,
}

/// match-v5 `ObjectiveDto`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ObjectiveDto {
    /// Whether this team took the first one.
    pub first: bool,
    /// How many this team took.
    pub kills: i32,
}

/// match-v5 `TimelineDto`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TimelineDto {
    /// Match id and participant PUUIDs.
    pub metadata: MetadataDto,
    /// Frames and the participant id mapping.
    pub info: TimelineInfoDto,
}

impl TimelineDto {
    /// All events of all frames in order.
    pub fn events(&self) -> impl Iterator<Item = &TimelineEventDto> {
        self.info.frames.iter().flat_map(|f| f.events.iter())
    }

    /// The PUUID of a 1-based participant id.
    pub fn puuid_of(&self, participant_id: i32) -> Option<&str> {
        self.info
            .participants
            .iter()
            .find(|p| p.participant_id == participant_id)
            .map(|p| p.puuid.as_str())
    }
}

/// match-v5 `InfoTimeLineDto`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TimelineInfoDto {
    /// Milliseconds between frames (60000).
    pub frame_interval: i64,
    /// Game id.
    pub game_id: Option<i64>,
    /// Participant id to PUUID mapping.
    pub participants: Vec<TimelineParticipantDto>,
    /// One frame per `frame_interval`, plus the final frame.
    pub frames: Vec<TimelineFrameDto>,
}

/// match-v5 `ParticipantTimeLineDto`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TimelineParticipantDto {
    /// 1-based participant id.
    pub participant_id: i32,
    /// Encrypted PUUID.
    pub puuid: String,
}

/// match-v5 `FramesTimeLineDto`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TimelineFrameDto {
    /// Milliseconds since game start.
    pub timestamp: i64,
    /// Events since the previous frame.
    pub events: Vec<TimelineEventDto>,
    /// Snapshot per participant, keyed by participant id as a string (`"1"`..`"10"`).
    pub participant_frames: HashMap<String, ParticipantFrameDto>,
}

/// match-v5 `ParticipantFrameDto`. Only some champion and damage stats are decoded.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ParticipantFrameDto {
    /// 1-based participant id.
    pub participant_id: i32,
    /// Unspent gold.
    pub current_gold: i32,
    /// Total gold earned.
    pub total_gold: i32,
    /// Champion level.
    pub level: i32,
    /// Experience.
    pub xp: i32,
    /// Lane minions killed.
    pub minions_killed: i32,
    /// Jungle monsters killed.
    pub jungle_minions_killed: i32,
    /// Map position.
    pub position: Option<PositionDto>,
    /// Champion stats at the frame.
    pub champion_stats: ChampionStatsDto,
    /// Damage totals at the frame.
    pub damage_stats: DamageStatsDto,
}

/// match-v5 `ChampionStatsDto`: a few of the champion's stats at a frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ChampionStatsDto {
    /// Maximum health.
    pub health_max: i32,
    /// Armor.
    pub armor: i32,
    /// Magic resist.
    pub magic_resist: i32,
    /// Attack damage.
    pub attack_damage: i32,
    /// Ability power.
    pub ability_power: i32,
}

/// match-v5 `DamageStatsDto`: damage totals up to a frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct DamageStatsDto {
    /// Damage dealt to champions so far.
    pub total_damage_done_to_champions: i64,
    /// Damage taken so far.
    pub total_damage_taken: i64,
}

/// match-v5 `PositionDto`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PositionDto {
    /// Map x coordinate.
    pub x: i32,
    /// Map y coordinate.
    pub y: i32,
}

/// match-v5 `EventsTimeLineDto`. Only fields used for builds, skill orders
/// and the match details timeline are decoded; other fields are ignored.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TimelineEventDto {
    /// Event type.
    #[serde(rename = "type")]
    pub kind: EventType,
    /// Milliseconds since game start.
    pub timestamp: i64,
    /// Acting participant (1-based).
    pub participant_id: Option<i32>,
    /// Item for `ITEM_PURCHASED`, `ITEM_SOLD` and `ITEM_DESTROYED`.
    pub item_id: Option<i64>,
    /// Ability slot 1..4 (Q, W, E, R) for `SKILL_LEVEL_UP`.
    pub skill_slot: Option<i32>,
    /// `NORMAL` or `EVOLVE` for `SKILL_LEVEL_UP`.
    pub level_up_type: Option<String>,
    /// For `ITEM_UNDO`: the item the slot holds after the undo (0 for none).
    pub after_id: Option<i64>,
    /// For `ITEM_UNDO`: the item that was undone.
    pub before_id: Option<i64>,
    /// For `ITEM_UNDO`: gold refunded.
    pub gold_gain: Option<i32>,
    /// For `CHAMPION_KILL`, `BUILDING_KILL` and `ELITE_MONSTER_KILL`: the
    /// killer (0 for minions, turrets and monsters).
    pub killer_id: Option<i32>,
    /// For `CHAMPION_KILL`: the champion that died.
    pub victim_id: Option<i32>,
    /// For kills: the assisting participants.
    pub assisting_participant_ids: Vec<i32>,
    /// For kills: where it happened.
    pub position: Option<PositionDto>,
    /// For `ELITE_MONSTER_KILL`: `DRAGON`, `BARON_NASHOR`, `RIFTHERALD`,
    /// `HORDE` or `ATAKHAN`.
    pub monster_type: Option<String>,
    /// For `BUILDING_KILL`: `TOWER_BUILDING` or `INHIBITOR_BUILDING`.
    pub building_type: Option<String>,
    /// For `WARD_PLACED` and `WARD_KILL`: the ward type.
    pub ward_type: Option<String>,
    /// For `WARD_PLACED`: who placed it.
    pub creator_id: Option<i32>,
    /// For buildings: the team that owned it. For monsters: the killer's team.
    pub team_id: Option<i32>,
    /// For `CHAMPION_KILL`: gold the kill gave, bounty included.
    pub bounty: Option<i32>,
    /// For `CHAMPION_KILL`: bounty gold on top of the base reward.
    pub shutdown_bounty: Option<i32>,
}

/// Timeline event type. The variants cover the events Riftlight reads;
/// everything else is kept as [`EventType::Other`].
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(from = "String", into = "String")]
pub enum EventType {
    /// `ITEM_PURCHASED`
    ItemPurchased,
    /// `ITEM_UNDO`
    ItemUndo,
    /// `ITEM_SOLD`
    ItemSold,
    /// `ITEM_DESTROYED` (consumed or transformed items)
    ItemDestroyed,
    /// `SKILL_LEVEL_UP`
    SkillLevelUp,
    /// `LEVEL_UP`
    LevelUp,
    /// Any other type, such as `CHAMPION_KILL` or `WARD_PLACED`.
    Other(String),
    /// The `type` field was missing.
    #[default]
    Unknown,
}

impl EventType {
    /// The wire name, e.g. `"ITEM_PURCHASED"`.
    pub fn as_str(&self) -> &str {
        match self {
            EventType::ItemPurchased => "ITEM_PURCHASED",
            EventType::ItemUndo => "ITEM_UNDO",
            EventType::ItemSold => "ITEM_SOLD",
            EventType::ItemDestroyed => "ITEM_DESTROYED",
            EventType::SkillLevelUp => "SKILL_LEVEL_UP",
            EventType::LevelUp => "LEVEL_UP",
            EventType::Other(s) => s,
            EventType::Unknown => "",
        }
    }
}

impl From<String> for EventType {
    fn from(value: String) -> Self {
        match value.as_str() {
            "ITEM_PURCHASED" => EventType::ItemPurchased,
            "ITEM_UNDO" => EventType::ItemUndo,
            "ITEM_SOLD" => EventType::ItemSold,
            "ITEM_DESTROYED" => EventType::ItemDestroyed,
            "SKILL_LEVEL_UP" => EventType::SkillLevelUp,
            "LEVEL_UP" => EventType::LevelUp,
            "" => EventType::Unknown,
            _ => EventType::Other(value),
        }
    }
}

impl From<EventType> for String {
    fn from(value: EventType) -> Self {
        match value {
            EventType::Other(s) => s,
            other => other.as_str().to_owned(),
        }
    }
}
