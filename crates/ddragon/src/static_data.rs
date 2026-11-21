//! Lookup tables built from one version of Data Dragon.

use std::collections::HashMap;

use crate::error::{Error, Result};
use crate::model::{Champion, DataFile, Item, Rune, RuneTree, SummonerSpell};
use crate::shards::STAT_SHARDS;

/// Static game data for one Data Dragon version and locale.
#[derive(Debug, Clone, Default)]
pub struct StaticData {
    /// Version the data came from, e.g. `"16.23.1"`. After a network failure
    /// [`crate::DataDragon::load`] may return an older cached version, so
    /// check this field rather than assuming the requested one.
    pub version: String,
    /// Champions by numeric key (`103` for Ahri).
    pub champions: HashMap<i64, Champion>,
    /// Numeric champion key by string id (`"MonkeyKing"` to `62`).
    pub champion_keys: HashMap<String, i64>,
    /// Items by id.
    pub items: HashMap<i64, Item>,
    /// Rune trees in Data Dragon order.
    pub rune_trees: Vec<RuneTree>,
    /// Every rune by perk id, including the stat shards 5001–5013.
    pub runes: HashMap<i64, Rune>,
    /// Summoner spells by numeric key (`4` for Flash).
    pub summoner_spells: HashMap<i64, SummonerSpell>,
}

impl StaticData {
    /// Builds static data from the raw contents of `champion.json`,
    /// `item.json`, `runesReforged.json` and `summoner.json`.
    pub fn from_json(
        version: &str,
        champion_json: &[u8],
        item_json: &[u8],
        runes_json: &[u8],
        summoner_json: &[u8],
    ) -> Result<Self> {
        Ok(Self::from_parts(
            version.to_owned(),
            parse(champion_json, "champion.json")?,
            parse(item_json, "item.json")?,
            parse(runes_json, "runesReforged.json")?,
            parse(summoner_json, "summoner.json")?,
        ))
    }

    pub(crate) fn from_parts(
        version: String,
        champions: DataFile<Champion>,
        items: DataFile<Item>,
        mut rune_trees: Vec<RuneTree>,
        spells: DataFile<SummonerSpell>,
    ) -> Self {
        let champion_keys = champions
            .data
            .values()
            .map(|c| (c.id.clone(), c.key))
            .collect();
        let champions = champions.data.into_values().map(|c| (c.key, c)).collect();

        let items = items
            .data
            .into_iter()
            .filter_map(|(id, mut item)| match id.parse::<i64>() {
                Ok(id) => {
                    item.id = id;
                    Some((id, item))
                }
                Err(_) => {
                    tracing::warn!(%id, "ignoring item with non-numeric id");
                    None
                }
            })
            .collect();

        let mut runes = HashMap::new();
        for tree in &mut rune_trees {
            for (slot_index, slot) in tree.slots.iter_mut().enumerate() {
                for rune in &mut slot.runes {
                    rune.tree_id = Some(tree.id);
                    rune.slot = Some(slot_index);
                    runes.insert(rune.id, rune.clone());
                }
            }
        }
        for shard in STAT_SHARDS {
            runes.insert(shard.id, shard.to_rune());
        }

        let summoner_spells = spells.data.into_values().map(|s| (s.key, s)).collect();

        Self {
            version,
            champions,
            champion_keys,
            items,
            rune_trees,
            runes,
            summoner_spells,
        }
    }

    /// Looks up a champion by numeric key.
    pub fn champion(&self, key: i64) -> Option<&Champion> {
        self.champions.get(&key)
    }

    /// Looks up a champion by string id such as `MonkeyKing` (exact match).
    pub fn champion_by_id(&self, id: &str) -> Option<&Champion> {
        self.champion_keys
            .get(id)
            .and_then(|k| self.champions.get(k))
    }

    /// Finds a champion by id or display name, ignoring case, spaces and
    /// punctuation. `"wukong"`, `"MonkeyKing"`, `"kai'sa"` and
    /// `"Dr. Mundo"` all match.
    pub fn champion_by_name_fuzzy(&self, query: &str) -> Option<&Champion> {
        let wanted = normalize(query);
        if wanted.is_empty() {
            return None;
        }
        self.champions
            .values()
            .find(|c| normalize(&c.id) == wanted || normalize(&c.name) == wanted)
    }

    /// Looks up an item by id.
    pub fn item(&self, id: i64) -> Option<&Item> {
        self.items.get(&id)
    }

    /// Looks up a rune or stat shard by perk id.
    pub fn rune(&self, id: i64) -> Option<&Rune> {
        self.runes.get(&id)
    }

    /// Looks up a rune tree by style id.
    pub fn rune_tree(&self, id: i64) -> Option<&RuneTree> {
        self.rune_trees.iter().find(|t| t.id == id)
    }

    /// Looks up a summoner spell by numeric key.
    pub fn summoner_spell(&self, key: i64) -> Option<&SummonerSpell> {
        self.summoner_spells.get(&key)
    }

    /// True when the item is boots: it has the `Boots` tag, or it is built
    /// from boots (covers upgraded boots that lack the tag, such as
    /// Gunmetal Greaves 3172 in 16.23.1). Unknown ids return `false`.
    pub fn item_is_boots(&self, id: i64) -> bool {
        self.item_is_boots_inner(id, 0)
    }

    fn item_is_boots_inner(&self, id: i64, depth: u8) -> bool {
        // Recipes are at most a few levels deep; the limit guards against
        // cycles in malformed data.
        const MAX_DEPTH: u8 = 6;
        let Some(item) = self.items.get(&id) else {
            return false;
        };
        item.is_boots()
            || (depth < MAX_DEPTH
                && item
                    .from
                    .iter()
                    .any(|&c| self.item_is_boots_inner(c, depth + 1)))
    }
}

/// Lowercases and keeps only letters and digits.
fn normalize(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

pub(crate) fn parse<T: serde::de::DeserializeOwned>(bytes: &[u8], what: &str) -> Result<T> {
    serde_json::from_slice(bytes).map_err(|source| Error::Parse {
        what: what.to_owned(),
        source,
    })
}
