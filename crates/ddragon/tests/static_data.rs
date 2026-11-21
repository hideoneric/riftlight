//! Parsing and lookup tests against trimmed Data Dragon 16.23.1 fixtures.

mod common;

use common::fixture;
use rl_ddragon::{STAT_SHARD_ROWS, StaticData};

fn data() -> StaticData {
    StaticData::from_json(
        "16.23.1",
        &fixture("champion.json"),
        &fixture("item.json"),
        &fixture("runesReforged.json"),
        &fixture("summoner.json"),
    )
    .expect("fixtures parse")
}

#[test]
fn champions_are_indexed_by_key_and_id() {
    let d = data();
    assert_eq!(d.champions.len(), 5);
    let ahri = d.champion(103).expect("Ahri by key");
    assert_eq!(ahri.id, "Ahri");
    assert_eq!(ahri.title, "the Nine-Tailed Fox");
    assert_eq!(ahri.tags, ["Mage", "Assassin"]);
    assert_eq!(ahri.partype, "Mana");
    assert_eq!(ahri.image.full, "Ahri.png");
    assert_eq!(ahri.info.magic, 8);
    assert_eq!(ahri.stats.hp, 590.0);
    assert_eq!(ahri.stats.attackspeed, 0.668);
    assert!(ahri.blurb.starts_with("Innately connected"));

    let wukong = d.champion_by_id("MonkeyKing").expect("Wukong by id");
    assert_eq!(wukong.key, 62);
    assert_eq!(wukong.name, "Wukong");
    assert!(
        d.champion_by_id("monkeyking").is_none(),
        "exact lookup is case sensitive"
    );
}

#[test]
fn fuzzy_champion_lookup() {
    let d = data();
    let id_of = |q: &str| d.champion_by_name_fuzzy(q).map(|c| c.id.as_str());
    assert_eq!(id_of("wukong"), Some("MonkeyKing"));
    assert_eq!(id_of("MONKEY KING"), Some("MonkeyKing"));
    assert_eq!(id_of("Dr. Mundo"), Some("DrMundo"));
    assert_eq!(id_of("drmundo"), Some("DrMundo"));
    assert_eq!(id_of("kai'sa"), Some("Kaisa"));
    assert_eq!(id_of("Nunu & Willump"), Some("Nunu"));
    assert_eq!(id_of("nunu"), Some("Nunu"));
    assert_eq!(id_of("  ahri "), Some("Ahri"));
    assert_eq!(id_of("ahr"), None);
    assert_eq!(id_of("..."), None);
}

#[test]
fn items_parse_with_ids_from_map_keys() {
    let d = data();
    let boots = d.item(1001).expect("Boots");
    assert_eq!(boots.id, 1001);
    assert_eq!(boots.name, "Boots");
    assert_eq!(boots.gold.total, 300);
    assert_eq!(boots.gold.sell, 210);
    assert!(boots.gold.purchasable);
    assert!(boots.into.contains(&3006));
    assert!(boots.from.is_empty());
    assert_eq!(boots.depth, None);
    assert!(boots.on_map(11));
    assert!(!boots.on_map(22));
    assert!(boots.in_store);
    assert_eq!(boots.image.full, "1001.png");

    let deathcap = d.item(3089).expect("Deathcap");
    assert_eq!(deathcap.from, [1058, 1058]);
    assert_eq!(deathcap.gold.base, 1100);
    assert_eq!(deathcap.depth, Some(2));
    assert_eq!(deathcap.plaintext, "Massively increases Ability Power");
    assert!(deathcap.description.contains("Magical Opus"));
    assert_eq!(deathcap.required_champion, None);

    let spear = d.item(3599).expect("Kalista's spear");
    assert_eq!(spear.required_champion.as_deref(), Some("Kalista"));
}

#[test]
fn item_classification() {
    let d = data();
    let item = |id| d.item(id).unwrap_or_else(|| panic!("item {id}"));

    assert!(item(1001).is_boots());
    assert!(item(3006).is_boots());
    // Gunmetal Greaves has no Boots tag in 16.23.1, but is built from boots.
    assert!(!item(3172).is_boots());
    assert!(d.item_is_boots(3172));
    assert!(!d.item_is_boots(3089));
    assert!(!d.item_is_boots(999_999));

    assert!(item(3089).is_completed(), "no into");
    assert!(item(3157).is_completed(), "depth 3");
    assert!(item(2526).is_completed(), "depth 3 even with into");
    assert!(!item(1058).is_completed(), "component");
    assert!(!item(3006).is_completed(), "tier 2 boots build into tier 3");
    assert!(!item(1055).is_completed(), "starter");
    assert!(!item(2003).is_completed(), "consumable");
    assert!(!item(3340).is_completed(), "trinket");

    assert!(item(1055).is_starter());
    assert!(item(2003).is_starter());
    assert!(!item(1001).is_starter());
    assert!(!item(3089).is_starter());
}

#[test]
fn runes_include_trees_and_stat_shards() {
    let d = data();
    assert_eq!(d.rune_trees.len(), 2);
    let domination = d.rune_tree(8100).expect("Domination");
    assert_eq!(domination.key, "Domination");
    assert_eq!(domination.icon, "perk-images/Styles/7200_Domination.png");
    assert_eq!(domination.slots.len(), 4);

    let electrocute = d.rune(8112).expect("Electrocute");
    assert_eq!(electrocute.name, "Electrocute");
    assert_eq!(electrocute.tree_id, Some(8100));
    assert_eq!(electrocute.slot, Some(0));
    assert!(electrocute.short_desc.contains("adaptive damage"));
    assert!(!electrocute.long_desc.is_empty());
    assert_eq!(
        electrocute.icon,
        "perk-images/Styles/Domination/Electrocute/Electrocute.png"
    );

    let conqueror = d.rune(8010).expect("Conqueror");
    assert_eq!(conqueror.tree_id, Some(8000));

    let minor = d.rune(8126).expect("Cheap Shot");
    assert_eq!(minor.slot, Some(1));

    for id in [5001, 5002, 5003, 5005, 5007, 5008, 5010, 5011, 5013] {
        let shard = d.rune(id).unwrap_or_else(|| panic!("shard {id}"));
        assert!(shard.icon.starts_with("perk-images/StatMods/"));
        assert_eq!(shard.tree_id, None);
    }
    assert_eq!(
        d.rune(5008).map(|r| r.icon.as_str()),
        Some("perk-images/StatMods/StatModsAdaptiveForceIcon.png")
    );
    for row in STAT_SHARD_ROWS {
        assert!(row.iter().all(|id| d.rune(*id).is_some()));
    }
}

#[test]
fn summoner_spells_are_indexed_by_numeric_key() {
    let d = data();
    assert_eq!(d.summoner_spells.len(), 5);
    let flash = d.summoner_spell(4).expect("Flash");
    assert_eq!(flash.id, "SummonerFlash");
    assert_eq!(flash.name, "Flash");
    assert_eq!(flash.cooldown, [300.0]);
    assert_eq!(flash.summoner_level, 7);
    assert!(flash.modes.iter().any(|m| m == "CLASSIC"));
    assert_eq!(flash.image.full, "SummonerFlash.png");
    assert_eq!(
        d.summoner_spell(11).map(|s| s.id.as_str()),
        Some("SummonerSmite")
    );
    assert_eq!(
        d.summoner_spell(14).map(|s| s.name.as_str()),
        Some("Ignite")
    );
}

#[test]
fn bad_json_is_a_parse_error() {
    let err = StaticData::from_json(
        "1.0.0",
        b"{}",
        &fixture("item.json"),
        &fixture("runesReforged.json"),
        &fixture("summoner.json"),
    )
    .unwrap_err();
    assert!(err.to_string().contains("champion.json"), "{err}");
}
