//! Stat shards. `runesReforged.json` does not list them, so they are
//! hard-coded here.
//!
//! Ids, names and icon files match the client's `perks.json` (as mirrored by
//! CommunityDragon) and were checked against the Data Dragon CDN with
//! `curl -I https://ddragon.leagueoflegends.com/cdn/img/<icon>` on patch
//! 16.23. The client swaps the two health icons: 5001 (scaling) uses
//! `StatModsHealthPlusIcon.png` and 5011 (flat) uses
//! `StatModsHealthScalingIcon.png`.

use crate::model::Rune;

/// A stat shard (perk ids 5001–5013).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StatShard {
    pub id: i64,
    pub name: &'static str,
    /// Icon path relative to `/cdn/img/`.
    pub icon: &'static str,
    /// Effect at the time of writing (patch 16.23).
    pub short_desc: &'static str,
}

/// Every stat shard id the client may report, including the two legacy ones.
pub const STAT_SHARDS: &[StatShard] = &[
    StatShard {
        id: 5001,
        name: "Health Scaling",
        icon: "perk-images/StatMods/StatModsHealthPlusIcon.png",
        short_desc: "+10-180 Health (based on level)",
    },
    StatShard {
        id: 5002,
        name: "Armor",
        icon: "perk-images/StatMods/StatModsArmorIcon.png",
        short_desc: "+6 Armor (no longer offered)",
    },
    StatShard {
        id: 5003,
        name: "Magic Resist",
        icon: "perk-images/StatMods/StatModsMagicResIcon.png",
        short_desc: "+8 Magic Resist (no longer offered)",
    },
    StatShard {
        id: 5005,
        name: "Attack Speed",
        icon: "perk-images/StatMods/StatModsAttackSpeedIcon.png",
        short_desc: "+10% Attack Speed",
    },
    StatShard {
        id: 5007,
        name: "Ability Haste",
        icon: "perk-images/StatMods/StatModsCDRScalingIcon.png",
        short_desc: "+8 Ability Haste",
    },
    StatShard {
        id: 5008,
        name: "Adaptive Force",
        icon: "perk-images/StatMods/StatModsAdaptiveForceIcon.png",
        short_desc: "+9 Adaptive Force",
    },
    StatShard {
        id: 5010,
        name: "Move Speed",
        icon: "perk-images/StatMods/StatModsMovementSpeedIcon.png",
        short_desc: "+2.5% Move Speed",
    },
    StatShard {
        id: 5011,
        name: "Health",
        icon: "perk-images/StatMods/StatModsHealthScalingIcon.png",
        short_desc: "+65 Health",
    },
    StatShard {
        id: 5013,
        name: "Tenacity and Slow Resist",
        icon: "perk-images/StatMods/StatModsTenacityIcon.png",
        short_desc: "+15% Tenacity and Slow Resist",
    },
];

/// The three shard rows of a rune page, valid since patch 14.1 and still
/// current in 16.23. A page picks one id per row, in this order.
///
/// - Offense: Adaptive Force, Attack Speed, Ability Haste.
/// - Flex: Adaptive Force, Move Speed, Health Scaling.
/// - Defense: Health, Tenacity and Slow Resist, Health Scaling.
///
/// 5002 (Armor) and 5003 (Magic Resist) belong to the pre-14.1 layout and
/// are not valid in any row.
pub const STAT_SHARD_ROWS: [[i64; 3]; 3] =
    [[5008, 5005, 5007], [5008, 5010, 5001], [5011, 5013, 5001]];

impl StatShard {
    /// Converts the shard into a [`Rune`] with no tree or slot.
    pub fn to_rune(&self) -> Rune {
        Rune {
            id: self.id,
            key: self.name.replace(' ', ""),
            icon: self.icon.to_owned(),
            name: self.name.to_owned(),
            short_desc: self.short_desc.to_owned(),
            long_desc: self.short_desc.to_owned(),
            tree_id: None,
            slot: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_row_entry_is_a_known_shard() {
        for row in STAT_SHARD_ROWS {
            for id in row {
                assert!(STAT_SHARDS.iter().any(|s| s.id == id), "{id}");
            }
        }
        for legacy in [5002, 5003] {
            assert!(!STAT_SHARD_ROWS.iter().flatten().any(|&id| id == legacy));
        }
    }
}
