//! Serde models for `GET /liveclientdata/allgamedata`.
//!
//! Field names follow Riot's published sample
//! (<https://static.developer.riotgames.com/docs/lol/liveclientdata_sample.json>)
//! and event sample
//! (<https://static.developer.riotgames.com/docs/lol/liveclientdata_events.json>).
//! Every struct uses `#[serde(default)]`, so a field the game omits (for
//! example `activePlayer` while spectating) never fails the whole payload.
//! Object and list fields also read `null` as empty (`null_default`).
//! Unknown fields are ignored, except on [`GameEvent`], which keeps them in
//! [`GameEvent::extra`].

use std::collections::BTreeMap;
use std::fmt;

use serde::{Deserialize, Deserializer, Serialize};

/// Full snapshot returned by `/liveclientdata/allgamedata`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AllGameData {
    /// The local player. `None` when the game omits it.
    pub active_player: Option<ActivePlayer>,
    /// All ten (or fewer) players in the game.
    #[serde(deserialize_with = "null_default")]
    pub all_players: Vec<Player>,
    /// Game events since the game started.
    #[serde(deserialize_with = "null_default")]
    pub events: Events,
    /// Mode, map and clock.
    #[serde(deserialize_with = "null_default")]
    pub game_data: GameData,
}

/// Side of the map. `ORDER` is team 100 (blue side), `CHAOS` is team 200 (red side).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Team {
    /// Team 100, blue side, bottom left base.
    #[serde(rename = "ORDER")]
    Order,
    /// Team 200, red side, top right base.
    #[serde(rename = "CHAOS")]
    Chaos,
    /// Missing or unrecognized team value (for example `NEUTRAL`).
    #[default]
    #[serde(other)]
    Unknown,
}

impl Team {
    /// The opposing team. `Unknown` maps to itself.
    pub fn opposite(self) -> Team {
        match self {
            Team::Order => Team::Chaos,
            Team::Chaos => Team::Order,
            Team::Unknown => Team::Unknown,
        }
    }

    /// Display name of the side: "Blue" for ORDER, "Red" for CHAOS.
    pub fn side_name(self) -> &'static str {
        match self {
            Team::Order => "Blue",
            Team::Chaos => "Red",
            Team::Unknown => "Unknown",
        }
    }
}

/// The local player (`activePlayer`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ActivePlayer {
    /// Legacy summoner name. Newer clients may send the Riot ID here.
    pub summoner_name: String,
    /// `GameName#TAG`.
    pub riot_id: String,
    pub riot_id_game_name: String,
    pub riot_id_tag_line: String,
    pub level: u32,
    pub current_gold: f64,
    #[serde(deserialize_with = "null_default")]
    pub champion_stats: ChampionStats,
    #[serde(deserialize_with = "null_default")]
    pub abilities: Abilities,
    #[serde(deserialize_with = "null_default")]
    pub full_runes: FullRunes,
    /// Set by the game instead of the fields above in some modes, for
    /// example "Spectator mode doesn't currently support this feature".
    pub error: Option<String>,
}

/// Current stats of the local player's champion.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ChampionStats {
    pub ability_haste: f64,
    pub ability_power: f64,
    pub armor: f64,
    pub armor_penetration_flat: f64,
    pub armor_penetration_percent: f64,
    pub attack_damage: f64,
    pub attack_range: f64,
    pub attack_speed: f64,
    pub bonus_armor_penetration_percent: f64,
    pub bonus_magic_penetration_percent: f64,
    pub crit_chance: f64,
    pub crit_damage: f64,
    pub current_health: f64,
    pub heal_shield_power: f64,
    pub health_regen_rate: f64,
    pub life_steal: f64,
    pub magic_lethality: f64,
    pub magic_penetration_flat: f64,
    pub magic_penetration_percent: f64,
    pub magic_resist: f64,
    pub max_health: f64,
    pub move_speed: f64,
    pub omnivamp: f64,
    pub physical_lethality: f64,
    pub physical_vamp: f64,
    pub resource_max: f64,
    pub resource_regen_rate: f64,
    /// For example `MANA`, `ENERGY`, `NONE`.
    pub resource_type: String,
    pub resource_value: f64,
    pub spell_vamp: f64,
    pub tenacity: f64,
}

/// The local player's abilities, keyed the way the game sends them.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Abilities {
    #[serde(rename = "Passive", deserialize_with = "null_default")]
    pub passive: Ability,
    #[serde(rename = "Q", deserialize_with = "null_default")]
    pub q: Ability,
    #[serde(rename = "W", deserialize_with = "null_default")]
    pub w: Ability,
    #[serde(rename = "E", deserialize_with = "null_default")]
    pub e: Ability,
    #[serde(rename = "R", deserialize_with = "null_default")]
    pub r: Ability,
}

/// One ability. The passive has no `abilityLevel`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Ability {
    pub ability_level: Option<u32>,
    pub display_name: String,
    pub id: String,
    pub raw_description: String,
    pub raw_display_name: String,
}

/// The local player's full rune page.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct FullRunes {
    #[serde(deserialize_with = "null_default")]
    pub general_runes: Vec<Rune>,
    #[serde(deserialize_with = "null_default")]
    pub keystone: Rune,
    #[serde(deserialize_with = "null_default")]
    pub primary_rune_tree: Rune,
    #[serde(deserialize_with = "null_default")]
    pub secondary_rune_tree: Rune,
    #[serde(deserialize_with = "null_default")]
    pub stat_runes: Vec<Rune>,
}

/// A rune, rune tree or stat shard.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Rune {
    pub display_name: String,
    pub id: i64,
    pub raw_description: String,
    pub raw_display_name: String,
}

/// One entry of `allPlayers`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Player {
    /// Localized champion name.
    pub champion_name: String,
    /// For example `game_character_displayname_Annie`.
    pub raw_champion_name: String,
    /// `GameName#TAG`.
    pub riot_id: String,
    pub riot_id_game_name: String,
    pub riot_id_tag_line: String,
    /// Legacy summoner name. Newer clients may send the Riot ID here.
    pub summoner_name: String,
    pub team: Team,
    /// `TOP`, `JUNGLE`, `MIDDLE`, `BOTTOM`, `UTILITY`, or empty.
    pub position: String,
    pub level: u32,
    pub is_dead: bool,
    pub respawn_timer: f64,
    pub is_bot: bool,
    #[serde(rename = "skinID")]
    pub skin_id: i64,
    #[serde(deserialize_with = "null_default")]
    pub items: Vec<Item>,
    #[serde(deserialize_with = "null_default")]
    pub scores: Scores,
    #[serde(deserialize_with = "null_default")]
    pub summoner_spells: SummonerSpells,
    #[serde(deserialize_with = "null_default")]
    pub runes: PlayerRunes,
}

impl Player {
    /// True when `name` refers to this player as a full Riot ID, a Riot ID
    /// game name, or a legacy summoner name. Empty names never match.
    pub fn is_named(&self, name: &str) -> bool {
        !name.is_empty()
            && (self.riot_id == name
                || self.riot_id_game_name == name
                || self.summoner_name == name)
    }
}

/// An item in a player's inventory.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Item {
    #[serde(rename = "itemID")]
    pub item_id: i64,
    pub display_name: String,
    pub raw_display_name: String,
    pub raw_description: String,
    pub count: u32,
    /// Inventory slot, 0 to 6 (6 is the trinket).
    pub slot: u32,
    pub price: i64,
    pub can_use: bool,
    pub consumable: bool,
}

/// Scoreboard numbers.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Scores {
    pub kills: u32,
    pub deaths: u32,
    pub assists: u32,
    pub creep_score: u32,
    pub ward_score: f64,
}

/// A player's two summoner spells.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SummonerSpells {
    #[serde(deserialize_with = "null_default")]
    pub summoner_spell_one: SummonerSpell,
    #[serde(deserialize_with = "null_default")]
    pub summoner_spell_two: SummonerSpell,
}

/// One summoner spell. `raw_display_name` holds the spell key, for example
/// `GeneratedTip_SummonerSpell_SummonerFlash_DisplayName`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SummonerSpell {
    pub display_name: String,
    pub raw_display_name: String,
    pub raw_description: String,
}

/// Keystone and trees of another player.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PlayerRunes {
    #[serde(deserialize_with = "null_default")]
    pub keystone: Rune,
    #[serde(deserialize_with = "null_default")]
    pub primary_rune_tree: Rune,
    #[serde(deserialize_with = "null_default")]
    pub secondary_rune_tree: Rune,
}

/// Wrapper object around the event list (`{"Events": [...]}`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Events {
    #[serde(rename = "Events", deserialize_with = "null_default")]
    pub events: Vec<GameEvent>,
}

/// One game event. Riot sends these in PascalCase. Fields that only some
/// events carry are `Option` or empty. Fields this model does not know are
/// kept in [`GameEvent::extra`].
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GameEvent {
    #[serde(rename = "EventID")]
    pub event_id: u64,
    /// Raw event name. Use [`GameEvent::kind`] for a typed view.
    #[serde(rename = "EventName")]
    pub event_name: String,
    /// Game time in seconds.
    #[serde(rename = "EventTime")]
    pub event_time: f64,
    #[serde(rename = "KillerName")]
    pub killer_name: Option<String>,
    #[serde(rename = "VictimName")]
    pub victim_name: Option<String>,
    #[serde(rename = "Assisters", deserialize_with = "null_default")]
    pub assisters: Vec<String>,
    /// `Fire`, `Earth`, `Water`, `Air`, `Hextech`, `Chemtech` or `Elder`.
    #[serde(rename = "DragonType")]
    pub dragon_type: Option<String>,
    /// Riot sends this as the string `"True"`/`"False"`; a JSON bool is
    /// accepted too.
    #[serde(rename = "Stolen", deserialize_with = "de_loose_bool")]
    pub stolen: bool,
    /// Inhibitor id, for example `Barracks_T2_R1`.
    #[serde(rename = "InhibKilled")]
    pub inhib_killed: Option<String>,
    /// Turret id, for example `Turret_T2_L_03_A`.
    #[serde(rename = "TurretKilled")]
    pub turret_killed: Option<String>,
    /// Player who got the first blood.
    #[serde(rename = "Recipient")]
    pub recipient: Option<String>,
    /// Multikill size, 2 to 5.
    #[serde(rename = "KillStreak")]
    pub kill_streak: Option<u32>,
    #[serde(rename = "Acer")]
    pub acer: Option<String>,
    #[serde(rename = "AcingTeam")]
    pub acing_team: Option<Team>,
    /// `Win` or `Lose` on `GameEnd`.
    #[serde(rename = "Result")]
    pub result: Option<String>,
    /// Fields not modeled above, kept as raw JSON.
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_json::Value>,
}

impl GameEvent {
    /// Typed event name.
    pub fn kind(&self) -> EventKind {
        EventKind::from_name(&self.event_name)
    }

    /// Parsed dragon type for `DragonKill` events.
    pub fn dragon(&self) -> Option<DragonType> {
        self.dragon_type.as_deref().map(DragonType::from_name)
    }
}

/// Known event names. Anything else is kept as `Unknown(raw_name)`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum EventKind {
    GameStart,
    MinionsSpawning,
    /// First turret of the game.
    FirstBrick,
    FirstBlood,
    TurretKilled,
    InhibKilled,
    InhibRespawningSoon,
    InhibRespawned,
    /// Elemental drake or Elder Dragon (see `DragonType`).
    DragonKill,
    HeraldKill,
    /// One Voidgrub killed.
    HordeKill,
    BaronKill,
    /// Atakhan kill. Atakhan was removed in patch 26.1, so current games no
    /// longer send it.
    AtakhanKill,
    ChampionKill,
    Multikill,
    Ace,
    GameEnd,
    /// An event name this crate does not know.
    Unknown(String),
}

impl EventKind {
    /// Maps a raw `EventName`.
    pub fn from_name(name: &str) -> EventKind {
        match name {
            "GameStart" => EventKind::GameStart,
            "MinionsSpawning" => EventKind::MinionsSpawning,
            "FirstBrick" => EventKind::FirstBrick,
            "FirstBlood" => EventKind::FirstBlood,
            "TurretKilled" => EventKind::TurretKilled,
            "InhibKilled" => EventKind::InhibKilled,
            "InhibRespawningSoon" => EventKind::InhibRespawningSoon,
            "InhibRespawned" => EventKind::InhibRespawned,
            "DragonKill" => EventKind::DragonKill,
            "HeraldKill" => EventKind::HeraldKill,
            "HordeKill" => EventKind::HordeKill,
            "BaronKill" => EventKind::BaronKill,
            "AtakhanKill" => EventKind::AtakhanKill,
            "ChampionKill" => EventKind::ChampionKill,
            "Multikill" => EventKind::Multikill,
            "Ace" => EventKind::Ace,
            "GameEnd" => EventKind::GameEnd,
            other => EventKind::Unknown(other.to_owned()),
        }
    }
}

/// Dragon type from a `DragonKill` event.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum DragonType {
    /// Infernal drake.
    Fire,
    /// Mountain drake.
    Earth,
    /// Ocean drake.
    Water,
    /// Cloud drake.
    Air,
    Hextech,
    Chemtech,
    Elder,
    Unknown(String),
}

impl DragonType {
    /// Maps a raw `DragonType` value.
    pub fn from_name(name: &str) -> DragonType {
        match name {
            "Fire" => DragonType::Fire,
            "Earth" => DragonType::Earth,
            "Water" => DragonType::Water,
            "Air" => DragonType::Air,
            "Hextech" => DragonType::Hextech,
            "Chemtech" => DragonType::Chemtech,
            "Elder" => DragonType::Elder,
            other => DragonType::Unknown(other.to_owned()),
        }
    }
}

impl fmt::Display for DragonType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            DragonType::Fire => "Infernal",
            DragonType::Earth => "Mountain",
            DragonType::Water => "Ocean",
            DragonType::Air => "Cloud",
            DragonType::Hextech => "Hextech",
            DragonType::Chemtech => "Chemtech",
            DragonType::Elder => "Elder",
            DragonType::Unknown(raw) => raw,
        };
        f.write_str(name)
    }
}

/// `gameData` block.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct GameData {
    /// For example `CLASSIC`, `ARAM`.
    pub game_mode: String,
    /// Game clock in seconds.
    pub game_time: f64,
    /// For example `Map11`.
    pub map_name: String,
    /// 11 is Summoner's Rift, 12 is Howling Abyss.
    pub map_number: u32,
    pub map_terrain: String,
}

/// Reads `null` as the default value. `#[serde(default)]` only covers a
/// missing field, and some modes send `null` instead (ARAM Mayhem sends
/// `"runes": null` for every player), which would fail the whole snapshot.
fn null_default<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: Default + Deserialize<'de>,
{
    Ok(Option::<T>::deserialize(deserializer)?.unwrap_or_default())
}

/// Accepts `true`/`false`, `"True"`/`"False"` (any case) and `null`.
fn de_loose_bool<'de, D: Deserializer<'de>>(deserializer: D) -> Result<bool, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Loose {
        Bool(bool),
        Text(String),
    }
    Ok(match Option::<Loose>::deserialize(deserializer)? {
        Some(Loose::Bool(b)) => b,
        Some(Loose::Text(s)) => s.eq_ignore_ascii_case("true"),
        None => false,
    })
}
