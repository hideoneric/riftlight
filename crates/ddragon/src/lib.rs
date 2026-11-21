//! Data Dragon static data and image cache for Riftlight.
//!
//! [`DataDragon`] downloads `champion.json`, `item.json`, `runesReforged.json`
//! and `summoner.json` for a game version, caches them on disk and turns them
//! into a [`StaticData`] lookup. [`ImageCache`] downloads champion, item,
//! spell, passive, profile icon and rune images once and returns local paths.
//!
//! Data Dragon reference: <https://developer.riotgames.com/docs/lol#data-dragon>.

mod client;
mod error;
mod fs_util;
mod images;
mod model;
mod shards;
mod static_data;

pub use client::{DEFAULT_BASE_URL, DataDragon};
pub use error::{Error, Result};
pub use images::{ImageCache, ImageKind};
pub use model::{
    Champion, ChampionDetail, ChampionInfo, ChampionSpell, ChampionStats, Image, Item, ItemGold,
    Passive, Rune, RuneSlot, RuneTree, Skin, SummonerSpell,
};
pub use shards::{STAT_SHARD_ROWS, STAT_SHARDS, StatShard};
pub use static_data::StaticData;

/// Returns the `major.minor` patch of a Data Dragon version.
///
/// `"14.23.1"` becomes `"14.23"`. A version with fewer than two parts is
/// returned unchanged.
pub fn patch_of(version: &str) -> String {
    version.split('.').take(2).collect::<Vec<_>>().join(".")
}

#[cfg(test)]
mod tests {
    use super::patch_of;

    #[test]
    fn patch_of_drops_the_build_number() {
        assert_eq!(patch_of("14.23.1"), "14.23");
        assert_eq!(patch_of("16.1.1"), "16.1");
        assert_eq!(patch_of("14.23"), "14.23");
        assert_eq!(patch_of("14"), "14");
    }
}
