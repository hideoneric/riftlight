//! Item classification used to turn purchase lists into core items and boots.
//!
//! The store keeps every purchase and classifies at query time, so matches
//! ingested before static data loaded still count, and tests can inject a
//! fixed classification.

use std::collections::HashSet;

use rl_ddragon::StaticData;

/// Decides which item ids count as completed items and as boots.
pub trait ItemClassifier: Send + Sync {
    /// True for a finished, non-boots item that belongs in a core build.
    fn is_completed(&self, item_id: i64) -> bool;

    /// True for boots past the basic Boots (tier 2 and up).
    fn is_boots(&self, item_id: i64) -> bool;
}

/// Data Dragon classification. Completed means [`rl_ddragon::Item::is_completed`]
/// and not boots; boots means [`StaticData::item_is_boots`] for an item that
/// is built from something, which leaves out the basic Boots (1001).
impl ItemClassifier for StaticData {
    fn is_completed(&self, item_id: i64) -> bool {
        self.item(item_id).is_some_and(|i| i.is_completed()) && !self.item_is_boots(item_id)
    }

    fn is_boots(&self, item_id: i64) -> bool {
        self.item_is_boots(item_id) && self.item(item_id).is_some_and(|i| !i.from.is_empty())
    }
}

/// A fixed classification from two id sets. Useful for tests and for
/// callers that classify items themselves.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ItemSets {
    /// Completed non-boots items.
    pub completed: HashSet<i64>,
    /// Tier 2+ boots.
    pub boots: HashSet<i64>,
}

impl ItemClassifier for ItemSets {
    fn is_completed(&self, item_id: i64) -> bool {
        self.completed.contains(&item_id)
    }

    fn is_boots(&self, item_id: i64) -> bool {
        self.boots.contains(&item_id)
    }
}

/// Completed non-boots items in first-purchase order, each listed once.
pub(crate) fn completed_items(items: &[i64], classifier: &dyn ItemClassifier) -> Vec<i64> {
    let mut seen = HashSet::new();
    items
        .iter()
        .copied()
        .filter(|&id| classifier.is_completed(id) && !classifier.is_boots(id))
        .filter(|id| seen.insert(*id))
        .collect()
}

/// The first boots bought.
pub(crate) fn first_boots(items: &[i64], classifier: &dyn ItemClassifier) -> Option<i64> {
    items.iter().copied().find(|&id| classifier.is_boots(id))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A trimmed `item.json` in the Data Dragon 16.23 shape.
    const ITEMS: &str = r#"{"data": {
        "1001": {"name": "Boots", "into": ["3006"], "tags": ["Boots"],
                 "gold": {"base": 300, "total": 300, "sell": 210, "purchasable": true},
                 "maps": {"11": true}},
        "3006": {"name": "Berserker's Greaves", "from": ["1001", "1042", "1042"],
                 "into": ["3172"], "depth": 2, "tags": ["AttackSpeed", "Boots"],
                 "gold": {"base": 500, "total": 1100, "sell": 770, "purchasable": true},
                 "maps": {"11": true}},
        "3172": {"name": "Gunmetal Greaves", "from": ["3006"], "depth": 3,
                 "tags": ["AttackSpeed", "NonbootsMovement"],
                 "gold": {"base": 400, "total": 1500, "sell": 1050, "purchasable": true},
                 "maps": {"11": true}},
        "1036": {"name": "Long Sword", "into": ["3071"], "tags": ["Damage"],
                 "gold": {"base": 350, "total": 350, "sell": 245, "purchasable": true},
                 "maps": {"11": true}},
        "3071": {"name": "Black Cleaver", "from": ["3044", "1036"], "depth": 3,
                 "tags": ["Damage"],
                 "gold": {"base": 900, "total": 3000, "sell": 2100, "purchasable": true},
                 "maps": {"11": true}},
        "2003": {"name": "Health Potion", "tags": ["Consumable"],
                 "gold": {"base": 50, "total": 50, "sell": 20, "purchasable": true},
                 "maps": {"11": true}}
    }}"#;

    fn static_data() -> StaticData {
        let empty = br#"{"data": {}}"#;
        StaticData::from_json("16.23.1", empty, ITEMS.as_bytes(), b"[]", empty)
            .expect("static data")
    }

    #[test]
    fn data_dragon_classification() {
        let data = static_data();
        assert!(data.is_completed(3071));
        assert!(!data.is_completed(1036));
        assert!(!data.is_completed(2003));
        assert!(
            !data.is_completed(3172),
            "upgraded boots are not core items"
        );
        assert!(data.is_boots(3006));
        assert!(data.is_boots(3172));
        assert!(!data.is_boots(1001), "basic boots do not count");
        assert!(!data.is_boots(9999));
    }

    #[test]
    fn completed_and_boots_from_purchases() {
        let data = static_data();
        let items = [1001, 1036, 3006, 3071, 3071, 3172];
        assert_eq!(completed_items(&items, &data), vec![3071]);
        assert_eq!(first_boots(&items, &data), Some(3006));
    }
}
