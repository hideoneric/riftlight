//! Serde models for the data API's JSON, as loose as the data allows.
//!
//! Every field has a default and unknown fields are ignored. Ids and counts
//! go through [`flex`], which accepts numbers, numeric strings and null,
//! because the API mixes them (`shard_id` is a string, `itemId` a number,
//! starting `itemIds` an array of strings, core `itemIds` a comma string).

use std::collections::HashMap;

use serde::Deserialize;

/// `{"data": [...], "meta": {...}}`, or `{"error": ..., "message": ...}`.
#[derive(Debug, Deserialize)]
#[serde(bound = "T: Deserialize<'de>")]
pub struct Envelope<T> {
    #[serde(default)]
    pub data: Option<Vec<T>>,
    #[serde(default)]
    pub error: Option<String>,
    #[serde(default)]
    pub message: Option<String>,
}

/// One build variant from `champion_builds_tags`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct RawBuild {
    #[serde(deserialize_with = "flex::id")]
    pub champion_id: i64,
    #[serde(deserialize_with = "flex::string")]
    pub patch: String,
    #[serde(deserialize_with = "flex::string")]
    pub individual_position: String,
    #[serde(deserialize_with = "flex::string")]
    pub rank_plus: String,
    #[serde(deserialize_with = "flex::string")]
    pub build_tier: String,
    #[serde(deserialize_with = "flex::lenient")]
    pub name_tags: Vec<String>,
    #[serde(deserialize_with = "flex::num")]
    pub games: f64,
    #[serde(deserialize_with = "flex::num")]
    pub wins: f64,
    #[serde(deserialize_with = "flex::num")]
    pub win_rate: f64,
    #[serde(deserialize_with = "flex::num")]
    pub pick_rate: f64,
    #[serde(deserialize_with = "flex::lenient")]
    pub keystone: Vec<RawKeystone>,
    #[serde(deserialize_with = "flex::lenient")]
    pub runes: Vec<RawRune>,
    #[serde(deserialize_with = "flex::lenient")]
    pub shards: RawShards,
    #[serde(rename = "summonerSpells", deserialize_with = "flex::lenient")]
    pub summoner_spells: Vec<RawItemSet>,
    #[serde(rename = "startingItems", deserialize_with = "flex::lenient")]
    pub starting_items: Vec<RawItemSet>,
    #[serde(rename = "coreItems", deserialize_with = "flex::lenient")]
    pub core_items: Vec<RawItemSet>,
    /// Sorted core ids joined by commas -> slot ("1", "2", ...) -> item sets.
    #[serde(rename = "itemsAfterCore", deserialize_with = "flex::lenient")]
    pub items_after_core: HashMap<String, HashMap<String, Vec<RawItemSet>>>,
    #[serde(rename = "situationalItems", deserialize_with = "flex::lenient")]
    pub situational_items: Vec<RawItem>,
    #[serde(rename = "skillOrders", deserialize_with = "flex::lenient")]
    pub skill_orders: Vec<RawSkillOrder>,
    /// Completed item id -> the orders its components were bought in.
    #[serde(rename = "itemOrders", deserialize_with = "flex::lenient")]
    pub item_orders: HashMap<String, Vec<RawItemOrder>>,
    #[serde(deserialize_with = "flex::lenient")]
    pub previous_patch_stats: RawPreviousBuild,
}

/// The same build on the previous patch.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct RawPreviousBuild {
    #[serde(deserialize_with = "flex::num")]
    pub games: f64,
    #[serde(deserialize_with = "flex::num")]
    pub win_rate: f64,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct RawKeystone {
    #[serde(deserialize_with = "flex::id")]
    pub keystone_id: i64,
    #[serde(rename = "treeId", deserialize_with = "flex::id")]
    pub tree_id: i64,
    #[serde(deserialize_with = "flex::num")]
    pub games: f64,
    #[serde(deserialize_with = "flex::num")]
    pub wins: f64,
}

/// A non-keystone rune. `index` 0..=2 are the primary rows and 3..=4 the
/// secondary picks, but the decoder uses Data Dragon rows instead.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct RawRune {
    #[serde(deserialize_with = "flex::id")]
    pub index: i64,
    #[serde(rename = "runeId", deserialize_with = "flex::id")]
    pub rune_id: i64,
    #[serde(rename = "treeId", deserialize_with = "flex::id")]
    pub tree_id: i64,
    #[serde(deserialize_with = "flex::num")]
    pub games: f64,
    #[serde(deserialize_with = "flex::num")]
    pub wins: f64,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct RawShards {
    #[serde(rename = "offenseShard", deserialize_with = "flex::lenient")]
    pub offense: Vec<RawShard>,
    #[serde(rename = "flexShard", deserialize_with = "flex::lenient")]
    pub flex: Vec<RawShard>,
    #[serde(rename = "defenseShard", deserialize_with = "flex::lenient")]
    pub defense: Vec<RawShard>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct RawShard {
    #[serde(deserialize_with = "flex::id")]
    pub shard_id: i64,
    #[serde(deserialize_with = "flex::num")]
    pub games: f64,
    #[serde(deserialize_with = "flex::num")]
    pub wins: f64,
}

/// Summoner spell pairs, starting item sets, core paths and after-core sets
/// share this shape; only the id field name differs.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct RawItemSet {
    #[serde(
        rename = "itemIds",
        alias = "summonerSpellIds",
        deserialize_with = "flex::ids"
    )]
    pub ids: Vec<i64>,
    #[serde(deserialize_with = "flex::num")]
    pub games: f64,
    #[serde(deserialize_with = "flex::num")]
    pub wins: f64,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct RawItem {
    #[serde(rename = "itemId", deserialize_with = "flex::id")]
    pub item_id: i64,
    #[serde(deserialize_with = "flex::num")]
    pub games: f64,
    #[serde(deserialize_with = "flex::num")]
    pub wins: f64,
    /// Average position in the buy order, 0-based.
    #[serde(rename = "averageIndex", deserialize_with = "flex::opt_num")]
    pub average_index: Option<f64>,
}

/// The components of one completed item, in the order they were bought.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct RawItemOrder {
    #[serde(deserialize_with = "flex::ids")]
    pub items_order: Vec<i64>,
    #[serde(deserialize_with = "flex::num")]
    pub games: f64,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct RawSkillOrder {
    #[serde(rename = "skillOrder", deserialize_with = "flex::skills")]
    pub skill_order: Vec<u8>,
    #[serde(deserialize_with = "flex::num")]
    pub games: f64,
    #[serde(deserialize_with = "flex::num")]
    pub wins: f64,
}

/// One row of `champion_postmatch_stats`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct RawRoleStats {
    #[serde(deserialize_with = "flex::id")]
    pub champion_id: i64,
    #[serde(deserialize_with = "flex::string")]
    pub individual_position: String,
    #[serde(deserialize_with = "flex::string")]
    pub patch: String,
    #[serde(deserialize_with = "flex::num")]
    pub games: f64,
    #[serde(deserialize_with = "flex::num")]
    pub win_rate: f64,
    #[serde(deserialize_with = "flex::num")]
    pub pick_rate: f64,
    #[serde(deserialize_with = "flex::num")]
    pub champion_ban_rate: f64,
    #[serde(deserialize_with = "flex::opt_num")]
    pub champion_role_tier: Option<f64>,
    #[serde(deserialize_with = "flex::num")]
    pub role_pct_games: f64,
    #[serde(deserialize_with = "flex::lenient")]
    pub is_most_popular_role: Option<bool>,
    #[serde(deserialize_with = "flex::num")]
    pub total_num_games: f64,
    #[serde(deserialize_with = "flex::ids")]
    pub strong_against: Vec<i64>,
    #[serde(deserialize_with = "flex::ids")]
    pub weak_against: Vec<i64>,
}

/// Lenient deserializers. Values of the wrong type become the default
/// instead of failing the whole document.
pub mod flex {
    use serde::{Deserialize, Deserializer};
    use serde_json::Value;

    fn value_to_f64(v: &Value) -> Option<f64> {
        match v {
            Value::Number(n) => n.as_f64(),
            Value::String(s) => s.trim().parse().ok(),
            _ => None,
        }
    }

    fn value_to_id(v: &Value) -> Option<i64> {
        match v {
            Value::Number(n) => n
                .as_i64()
                .or_else(|| n.as_f64().filter(|f| f.fract() == 0.0).map(|f| f as i64)),
            Value::String(s) => s.trim().parse().ok(),
            _ => None,
        }
    }

    /// Any field type; null or a value of the wrong shape becomes the
    /// default, so one odd field does not fail the whole document.
    pub fn lenient<'de, D, T>(d: D) -> Result<T, D::Error>
    where
        D: Deserializer<'de>,
        T: serde::de::DeserializeOwned + Default,
    {
        Ok(T::deserialize(Value::deserialize(d)?).unwrap_or_default())
    }

    /// A number or numeric string; anything else is 0.
    pub fn num<'de, D: Deserializer<'de>>(d: D) -> Result<f64, D::Error> {
        Ok(value_to_f64(&Value::deserialize(d)?).unwrap_or(0.0))
    }

    /// Like [`num`], but missing or malformed values are `None`.
    pub fn opt_num<'de, D: Deserializer<'de>>(d: D) -> Result<Option<f64>, D::Error> {
        Ok(value_to_f64(&Value::deserialize(d)?))
    }

    /// An integer id as a number or string; anything else is 0.
    pub fn id<'de, D: Deserializer<'de>>(d: D) -> Result<i64, D::Error> {
        Ok(value_to_id(&Value::deserialize(d)?).unwrap_or(0))
    }

    /// A string; numbers are formatted, anything else is empty.
    pub fn string<'de, D: Deserializer<'de>>(d: D) -> Result<String, D::Error> {
        Ok(match Value::deserialize(d)? {
            Value::String(s) => s,
            Value::Number(n) => n.to_string(),
            _ => String::new(),
        })
    }

    /// Ids from an array of numbers or strings, a comma-separated string, or
    /// a single number. Entries that are not ids are skipped.
    pub fn ids<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<i64>, D::Error> {
        Ok(match Value::deserialize(d)? {
            Value::Array(items) => items.iter().filter_map(value_to_id).collect(),
            Value::String(s) => s.split(',').filter_map(|p| p.trim().parse().ok()).collect(),
            v @ Value::Number(_) => value_to_id(&v).into_iter().collect(),
            _ => Vec::new(),
        })
    }

    /// Skill slots as numbers 1..=4 or letters Q/W/E/R. Any invalid entry
    /// empties the list, since a shifted order would be wrong.
    pub fn skills<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<u8>, D::Error> {
        let Value::Array(items) = Value::deserialize(d)? else {
            return Ok(Vec::new());
        };
        let parsed: Option<Vec<u8>> = items
            .iter()
            .map(|v| match v {
                Value::String(s) => match s.trim().to_ascii_uppercase().as_str() {
                    "Q" => Some(1),
                    "W" => Some(2),
                    "E" => Some(3),
                    "R" => Some(4),
                    other => other.parse().ok().filter(|n| (1..=4).contains(n)),
                },
                other => value_to_id(other)
                    .filter(|n| (1..=4).contains(n))
                    .map(|n| n as u8),
            })
            .collect();
        Ok(parsed.unwrap_or_default())
    }
}
