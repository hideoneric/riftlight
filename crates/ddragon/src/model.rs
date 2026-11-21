//! Serde models for the Data Dragon JSON files.
//!
//! Field names follow the files served under
//! `https://ddragon.leagueoflegends.com/cdn/<version>/data/<locale>/`
//! (checked against 16.23.1). Fields that some entries omit carry
//! `#[serde(default)]`, and unknown fields are ignored.

use std::collections::HashMap;

use serde::{Deserialize, Deserializer};

/// Item ids that count as starting items on Summoner's Rift (16.23.1):
/// Doran's items, Cull, Dark Seal, World Atlas, jungle companions,
/// Health Potion and Refillable Potion.
const STARTER_ITEM_IDS: &[i64] = &[
    1054, // Doran's Shield
    1055, // Doran's Blade
    1056, // Doran's Ring
    1082, // Dark Seal
    1083, // Cull
    1086, // Doran's Bow
    1101, // Scorchclaw Pup
    1102, // Gustwalker Hatchling
    1103, // Mosstomper Seedling
    1105, // Mosstomper Seedling (alternate id)
    1106, // Gustwalker Hatchling (alternate id)
    1107, // Scorchclaw Pup (alternate id)
    1120, // Doran's Helm
    2003, // Health Potion
    2031, // Refillable Potion
    3865, // World Atlas
];

/// Summoner's Rift map id in `item.maps`.
pub(crate) const SUMMONERS_RIFT: u32 = 11;

/// Image reference. Only the file name is kept; sprite coordinates are unused.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct Image {
    /// File name such as `Ahri.png`, used with [`crate::ImageCache::ensure`].
    #[serde(default)]
    pub full: String,
}

/// Champion summary from `champion.json`.
#[derive(Debug, Clone, Deserialize)]
pub struct Champion {
    /// String id such as `MonkeyKing`, used in file names and URLs.
    pub id: String,
    /// Numeric champion id (`"62"` in the JSON), as used by the LCU and match-v5.
    #[serde(deserialize_with = "de_i64_lenient")]
    pub key: i64,
    /// Display name such as `Wukong`.
    pub name: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub blurb: String,
    /// Class tags such as `Mage` or `Assassin`.
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub info: ChampionInfo,
    #[serde(default)]
    pub stats: ChampionStats,
    #[serde(default)]
    pub image: Image,
    /// Resource type such as `Mana`, `Energy` or `None`.
    #[serde(default)]
    pub partype: String,
}

/// The 0–10 ratings shown on champion pages.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct ChampionInfo {
    pub attack: i32,
    pub defense: i32,
    pub magic: i32,
    pub difficulty: i32,
}

/// Base stats and per-level growth.
#[derive(Debug, Clone, Copy, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct ChampionStats {
    pub hp: f64,
    pub hpperlevel: f64,
    pub mp: f64,
    pub mpperlevel: f64,
    pub movespeed: f64,
    pub armor: f64,
    pub armorperlevel: f64,
    pub spellblock: f64,
    pub spellblockperlevel: f64,
    pub attackrange: f64,
    pub hpregen: f64,
    pub hpregenperlevel: f64,
    pub mpregen: f64,
    pub mpregenperlevel: f64,
    pub crit: f64,
    pub critperlevel: f64,
    pub attackdamage: f64,
    pub attackdamageperlevel: f64,
    pub attackspeedperlevel: f64,
    pub attackspeed: f64,
}

/// Full champion data from `champion/<Id>.json`.
#[derive(Debug, Clone, Deserialize)]
pub struct ChampionDetail {
    pub id: String,
    #[serde(deserialize_with = "de_i64_lenient")]
    pub key: i64,
    pub name: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub image: Image,
    #[serde(default)]
    pub skins: Vec<Skin>,
    #[serde(default)]
    pub lore: String,
    #[serde(default)]
    pub blurb: String,
    /// Tips for playing this champion.
    #[serde(default)]
    pub allytips: Vec<String>,
    /// Tips for playing against this champion.
    #[serde(default)]
    pub enemytips: Vec<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub partype: String,
    #[serde(default)]
    pub info: ChampionInfo,
    #[serde(default)]
    pub stats: ChampionStats,
    /// Q, W, E, R in that order.
    #[serde(default)]
    pub spells: Vec<ChampionSpell>,
    #[serde(default)]
    pub passive: Passive,
}

/// A champion skin.
#[derive(Debug, Clone, Deserialize)]
pub struct Skin {
    /// Skin id as a string, e.g. `"103001"`.
    pub id: String,
    /// Skin number used in splash art file names.
    #[serde(default)]
    pub num: i64,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub chromas: bool,
}

/// A champion ability (Q, W, E or R).
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChampionSpell {
    /// Spell id such as `AhriQ`.
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    /// Tooltip template; contains `{{ placeholders }}` that Data Dragon does not fill.
    #[serde(default)]
    pub tooltip: String,
    #[serde(default)]
    pub maxrank: u32,
    /// Cooldown per rank in seconds.
    #[serde(default)]
    pub cooldown: Vec<f64>,
    /// Cooldowns joined with `/`, e.g. `"7"` or `"140/120/100"`.
    #[serde(default)]
    pub cooldown_burn: String,
    #[serde(default)]
    pub cost: Vec<f64>,
    #[serde(default)]
    pub cost_burn: String,
    #[serde(default)]
    pub range: Vec<f64>,
    #[serde(default)]
    pub range_burn: String,
    /// Icon file under `img/spell/`.
    #[serde(default)]
    pub image: Image,
}

/// A champion passive.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Passive {
    pub name: String,
    pub description: String,
    /// Icon file under `img/passive/`.
    pub image: Image,
}

/// An item from `item.json`.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    /// Item id, taken from the key of the `data` map.
    #[serde(skip)]
    pub id: i64,
    #[serde(default)]
    pub name: String,
    /// HTML-like description with `<mainText>`, `<stats>` and similar tags.
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub plaintext: String,
    #[serde(default)]
    pub gold: ItemGold,
    /// Items this one builds into.
    #[serde(default, deserialize_with = "de_id_list")]
    pub into: Vec<i64>,
    /// Components of this item; a component used twice appears twice.
    #[serde(default, deserialize_with = "de_id_list")]
    pub from: Vec<i64>,
    #[serde(default)]
    pub tags: Vec<String>,
    /// Availability per map id (`11` is Summoner's Rift, `12` is Howling Abyss).
    #[serde(default)]
    pub maps: HashMap<u32, bool>,
    /// Depth in the build tree: absent for basic items, 2 for components and
    /// most legendaries, 3 or more for items built from those.
    #[serde(default)]
    pub depth: Option<u32>,
    #[serde(default)]
    pub image: Image,
    /// Champion that may buy this item (`FiddleSticks`, `Kalista`, ...).
    #[serde(default, deserialize_with = "de_nonempty_string")]
    pub required_champion: Option<String>,
    /// Champion that must be an ally for this item to be available.
    #[serde(default, deserialize_with = "de_nonempty_string")]
    pub required_ally: Option<String>,
    /// Whether the item shows in the shop. Absent means `true`.
    #[serde(default = "default_true")]
    pub in_store: bool,
}

/// Item cost. `base` is the combine cost on top of the components.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct ItemGold {
    pub base: i64,
    pub total: i64,
    pub sell: i64,
    pub purchasable: bool,
}

impl Item {
    /// True when the item has the `Boots` tag.
    ///
    /// Data Dragon 16.23.1 leaves the tag off Gunmetal Greaves (3172);
    /// [`crate::StaticData::item_is_boots`] also follows the recipe and
    /// catches it.
    pub fn is_boots(&self) -> bool {
        self.has_tag("Boots")
    }

    /// True for a finished item: it builds into nothing (or sits at depth 3
    /// or deeper), can be bought, and is available on Summoner's Rift.
    ///
    /// Starting items, consumables and trinkets are excluded even though they
    /// build into nothing, because they are never part of a core build.
    pub fn is_completed(&self) -> bool {
        let top_of_tree = self.into.is_empty() || self.depth.is_some_and(|d| d >= 3);
        top_of_tree
            && self.gold.purchasable
            && self.on_map(SUMMONERS_RIFT)
            && !self.is_starter()
            && !self.has_tag("Consumable")
            && !self.has_tag("Trinket")
    }

    /// True for a Summoner's Rift starting item (a fixed list of ids, see
    /// the `STARTER_ITEM_IDS` constant in this module).
    pub fn is_starter(&self) -> bool {
        STARTER_ITEM_IDS.contains(&self.id)
    }

    /// True when `maps[map_id]` is `true`.
    pub fn on_map(&self, map_id: u32) -> bool {
        self.maps.get(&map_id).copied().unwrap_or(false)
    }

    /// True when the item carries `tag`.
    pub fn has_tag(&self, tag: &str) -> bool {
        self.tags.iter().any(|t| t == tag)
    }
}

/// A rune tree (style) from `runesReforged.json`.
#[derive(Debug, Clone, Deserialize)]
pub struct RuneTree {
    /// Style id, e.g. 8100 for Domination.
    pub id: i64,
    pub key: String,
    /// Icon path relative to `/cdn/img/`.
    #[serde(default)]
    pub icon: String,
    pub name: String,
    /// Slot 0 holds the keystones; slots 1–3 the minor runes.
    #[serde(default)]
    pub slots: Vec<RuneSlot>,
}

/// One row of runes in a tree.
#[derive(Debug, Clone, Deserialize)]
pub struct RuneSlot {
    #[serde(default)]
    pub runes: Vec<Rune>,
}

/// A rune (perk). Also used for the hard-coded stat shards.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Rune {
    /// Perk id, e.g. 8112 for Electrocute.
    pub id: i64,
    pub key: String,
    /// Icon path relative to `/cdn/img/`.
    #[serde(default)]
    pub icon: String,
    pub name: String,
    #[serde(default)]
    pub short_desc: String,
    #[serde(default)]
    pub long_desc: String,
    /// Tree (style) id this rune belongs to. `None` for stat shards.
    #[serde(skip)]
    pub tree_id: Option<i64>,
    /// Slot index inside the tree (0 = keystone). `None` for stat shards.
    #[serde(skip)]
    pub slot: Option<usize>,
}

/// A summoner spell from `summoner.json`.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SummonerSpell {
    /// String id such as `SummonerFlash`.
    pub id: String,
    /// Numeric id (`"4"` in the JSON), as used by the LCU and match-v5.
    #[serde(deserialize_with = "de_i64_lenient")]
    pub key: i64,
    pub name: String,
    #[serde(default)]
    pub description: String,
    /// Cooldown in seconds (one entry; summoner spells have a single rank).
    #[serde(default)]
    pub cooldown: Vec<f64>,
    /// Game modes that allow the spell, e.g. `CLASSIC`, `ARAM`.
    #[serde(default)]
    pub modes: Vec<String>,
    /// Summoner level required to use the spell.
    #[serde(default)]
    pub summoner_level: i64,
    #[serde(default)]
    pub image: Image,
}

/// Top level of `champion.json` and `champion/<Id>.json`.
#[derive(Debug, Deserialize)]
pub(crate) struct DataFile<T> {
    pub data: HashMap<String, T>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum StrOrInt {
    Int(i64),
    Str(String),
}

/// Accepts `"103"` or `103`.
fn de_i64_lenient<'de, D: Deserializer<'de>>(d: D) -> Result<i64, D::Error> {
    match StrOrInt::deserialize(d)? {
        StrOrInt::Int(n) => Ok(n),
        StrOrInt::Str(s) => s
            .trim()
            .parse()
            .map_err(|_| serde::de::Error::custom(format!("expected a numeric string, got {s:?}"))),
    }
}

/// Parses a list of string ids, dropping entries that are not numbers.
fn de_id_list<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<i64>, D::Error> {
    let raw = Vec::<StrOrInt>::deserialize(d)?;
    Ok(raw
        .into_iter()
        .filter_map(|v| match v {
            StrOrInt::Int(n) => Some(n),
            StrOrInt::Str(s) => match s.trim().parse() {
                Ok(n) => Some(n),
                Err(_) => {
                    tracing::warn!(id = %s, "ignoring non-numeric item id");
                    None
                }
            },
        })
        .collect())
}

/// Maps a missing, null or empty string to `None`.
fn de_nonempty_string<'de, D: Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
    let s = Option::<String>::deserialize(d)?;
    Ok(s.filter(|s| !s.is_empty()))
}

fn default_true() -> bool {
    true
}
