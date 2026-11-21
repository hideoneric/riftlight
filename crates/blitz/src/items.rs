//! Which items a build may not hold together.
//!
//! The game lets a player own one item of some groups: one Spellblade item,
//! one Last Whisper upgrade, one upgrade of the support quest item, and so
//! on. Data Dragon's `item.json` names each item's passives in its
//! description and lists its components in `from`, but it never says which
//! passives or components are limited. Its top-level `groups` table has a
//! `MaxGroupOwnable` per group id, without listing the items in a group.
//!
//! [`exclusive_item_groups`] therefore reads membership from Data Dragon and
//! takes the limited passives and components from two short tables,
//! [`EXCLUSIVE_PASSIVES`] and [`EXCLUSIVE_COMPONENTS`], checked against the
//! `MaxGroupOwnable: 1` groups of patch 16.23.

use std::collections::HashMap;

/// Item passives the game allows on one item at a time. An item belongs to
/// the group when its description contains `<passive>NAME</passive>`.
/// Patch 16.23 groups: `SpellbladeItems`, `LifelineItems`, `CleaveItems`,
/// `ImmolateItems` and `EternityItems`.
pub const EXCLUSIVE_PASSIVES: &[&str] =
    &["Spellblade", "Lifeline", "Cleave", "Immolate", "Eternity"];

/// Components whose upgrades the game allows one of, with the group name.
/// An item belongs to the group when the component is in its `from` list.
/// Patch 16.23 groups: `LastWhisper` and `TearItems`. Bounty of Worlds
/// (3867) is the support quest item; Data Dragon has no group for its
/// upgrades (3869, 3870, 3871, 3876, 3877), but the quest grants only one.
pub const EXCLUSIVE_COMPONENTS: &[(i64, &str)] = &[
    (3035, "Last Whisper"),
    (3070, "Tear of the Goddess"),
    (3867, "Bounty of Worlds"),
];

/// The Data Dragon fields [`exclusive_item_groups`] reads from one entry of
/// `item.json`'s `data` map.
#[derive(Debug, Clone, Copy)]
pub struct ItemInfo<'a> {
    pub id: i64,
    /// The `description` field, with its `<passive>` tags.
    pub description: &'a str,
    /// The `from` field: component ids.
    pub from: &'a [i64],
}

/// Item id to the names of the exclusive groups it belongs to, for
/// [`crate::StaticRefs::exclusive_groups`]. Items in no group are left out.
pub fn exclusive_item_groups<'a>(
    items: impl IntoIterator<Item = ItemInfo<'a>>,
) -> HashMap<i64, Vec<String>> {
    let mut groups: HashMap<i64, Vec<String>> = HashMap::new();
    for item in items {
        let mut names: Vec<String> = Vec::new();
        for passive in passives(item.description) {
            if EXCLUSIVE_PASSIVES.contains(&passive) && !names.iter().any(|n| n == passive) {
                names.push(passive.to_owned());
            }
        }
        for (component, name) in EXCLUSIVE_COMPONENTS {
            if item.from.contains(component) && !names.iter().any(|n| n == name) {
                names.push((*name).to_owned());
            }
        }
        if !names.is_empty() {
            groups.insert(item.id, names);
        }
    }
    groups
}

/// The text of every `<passive>...</passive>` tag, trimmed.
fn passives(description: &str) -> impl Iterator<Item = &str> {
    description
        .split("<passive>")
        .skip(1)
        .filter_map(|rest| rest.split_once("</passive>"))
        .map(|(name, _)| name.trim())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn passives_are_read_from_tags() {
        let text = "<mainText><stats>x</stats><passive> Spellblade </passive><br>\
                    <passive>Quicken</passive><passive>broken";
        assert_eq!(
            passives(text).collect::<Vec<_>>(),
            ["Spellblade", "Quicken"]
        );
        assert_eq!(passives("no tags").count(), 0);
    }
}
