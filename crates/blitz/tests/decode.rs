//! Decoding the synthetic fixtures. All numbers in the fixtures are made up.

mod common;

use common::{BUILD_EDGE, BUILD_RANKED, refs, rune_rows};
use rl_blitz::raw::{Envelope, RawBuild, RawItem, RawItemSet, RawKeystone};
use rl_blitz::{
    BuildKey, BuildTier, Error, ItemInfo, Queue, Ranking, Role, RunePage, build_options,
    decode_build, decode_rune_page, exclusive_item_groups, skill_max_order, validate_rune_page,
};

fn variants(json: &str) -> Vec<RawBuild> {
    let envelope: Envelope<RawBuild> = serde_json::from_str(json).expect("parse");
    envelope.data.expect("data")
}

/// The fixture's large "AP" variant.
fn ap() -> RawBuild {
    variants(BUILD_RANKED)
        .into_iter()
        .find(|v| v.name_tags == ["AP"])
        .expect("AP variant")
}

/// The prior `BlitzClient` derives from `stats_ranked.json` for 103 MIDDLE.
fn smoothed() -> Ranking {
    Ranking::smoothed_from_stats(100_000, 0.52)
}

fn assert_valid(page: &RunePage) {
    validate_rune_page(page, &rune_rows()).expect("valid page");
    let rows = rune_rows();
    let p = page.perk_ids;
    assert_eq!(p.len(), 9);
    assert_ne!(page.primary_style, page.sub_style);
    let (a, b) = (rows.get(p[4]).unwrap(), rows.get(p[5]).unwrap());
    assert!(
        a.row < b.row,
        "secondary runes are in distinct rows, ordered"
    );
    for (i, row) in [(0usize, 0u8), (1, 1), (2, 2), (3, 3)] {
        let slot = rows.get(p[i]).unwrap();
        assert_eq!((slot.tree_id, slot.row), (page.primary_style, row));
    }
}

#[test]
fn parses_mixed_id_types_and_unknown_fields() {
    let raw = ap();
    assert_eq!(raw.champion_id, 103);
    assert_eq!(raw.games, 20_000.0);
    assert_eq!(raw.keystone.len(), 3);
    assert_eq!(raw.keystone[2].tree_id, 8100, "string treeId");
    assert_eq!(raw.shards.defense[0].shard_id, 5011, "numeric shard id");
    assert_eq!(raw.shards.defense[1].shard_id, 5001, "string shard id");
    assert_eq!(raw.starting_items[2].ids, vec![1082, 2003], "mixed array");
    assert_eq!(
        raw.core_items[0].ids,
        vec![3118, 3020, 4645],
        "comma string keeps order"
    );
    assert_eq!(raw.summoner_spells[0].ids, vec![4, 12]);
    assert_eq!(
        raw.items_after_core["3020,3118,4645"]["2"][0].ids,
        vec![3089, 3157]
    );
}

#[test]
fn item_orders_keep_the_most_played_component_order() {
    let mut raw = ap();
    let json = r#"{"itemOrders": {
        "3020": [
            {"items_order": [1001, 1052], "games": 40},
            {"items_order": "1052,1001", "games": 90},
            {"items_order": [], "games": 500}
        ],
        "bad": [{"items_order": [1026], "games": 9}],
        "4645": [{"items_order": [1026], "games": 0}]
    }}"#;
    let extra: RawBuild = serde_json::from_str(json).expect("parse");
    raw.item_orders.extend(extra.item_orders);
    let options = build_options(&raw, &refs(), Ranking::MostPlayed);
    assert_eq!(
        options.item_orders[&3118],
        vec![3802, 1026],
        "fixture entry"
    );
    assert_eq!(
        options.item_orders[&3020],
        vec![1052, 1001],
        "most played wins"
    );
    assert!(!options.item_orders.contains_key(&4645), "no games");
    assert_eq!(
        options.item_orders.len(),
        2,
        "bad keys and empty orders skipped"
    );
}

#[test]
fn most_played_build() {
    let build =
        decode_build(&ap(), Queue::RankedSolo, &refs(), Ranking::MostPlayed).expect("decode");
    assert_eq!(build.champion_id, 103);
    assert_eq!(build.role, Some(Role::Middle));
    assert_eq!(build.patch, "99.1");
    assert_eq!(build.rank_floor, "PLATINUM");
    assert_eq!(build.games, 20_000);
    assert_eq!(
        build.rune_page,
        RunePage {
            primary_style: 8100,
            sub_style: 8200,
            perk_ids: [8112, 8139, 8140, 8106, 8226, 8210, 5005, 5008, 5001],
        }
    );
    assert_valid(&build.rune_page);
    assert_eq!(build.summoner_spells, [4, 14]);
    assert_eq!(build.starting_items, vec![1056, 2003]);
    assert_eq!(build.core_items, vec![3118, 3020, 4645]);
    assert_eq!(build.boots, Some(3020));
    // [3157] follows the core most often, then fill by games; 3158 is boots.
    assert_eq!(build.late_items, vec![3157, 3089, 6655]);
    // 3165 is under 0.2% of games.
    assert_eq!(build.situational_items, vec![3135, 3102, 2503]);
    assert_eq!(
        build.skill_order,
        vec![1, 2, 3, 1, 1, 4, 1, 2, 1, 2, 4, 2, 2, 3, 3, 4, 3, 3]
    );
    assert_eq!(build.skill_max_order, Some([1, 2, 3]));
    assert_eq!(build.samples.keystone, 18_000);
    assert_eq!(build.samples.summoner_spells, 13_000);
    assert_eq!(build.samples.starting_items, 15_000);
    assert_eq!(build.samples.core_items, 5_000);
    assert_eq!(build.samples.skill_order, 9_000);
}

#[test]
fn smoothed_build_prefers_clear_win_rate_edges() {
    let build = decode_build(&ap(), Queue::RankedSolo, &refs(), smoothed()).expect("decode");
    // Same keystone and primary runes; Inspiration's higher win rate beats
    // Sorcery's volume for the secondary tree.
    assert_eq!(
        build.rune_page,
        RunePage {
            primary_style: 8100,
            sub_style: 8300,
            perk_ids: [8112, 8139, 8140, 8106, 8345, 8347, 5005, 5008, 5001],
        }
    );
    assert_valid(&build.rune_page);
    assert_eq!(build.summoner_spells, [4, 12]);
    assert_eq!(build.core_items, vec![6655, 3020, 4645]);
    assert_eq!(build.late_items, vec![3135, 3118, 3157]);
    assert_eq!(build.situational_items, vec![3089, 3102, 2503]);
    // Shards, starting items and skills always use the most played entry.
    assert_eq!(build.starting_items, vec![1056, 2003]);
    assert_eq!(build.skill_max_order, Some([1, 2, 3]));
}

#[test]
fn secondary_runes_come_from_different_rows() {
    let burst = variants(BUILD_RANKED).remove(0);
    for ranking in [Ranking::MostPlayed, smoothed()] {
        let (page, _) = decode_rune_page(&burst, &rune_rows(), ranking).expect("page");
        // 8009 has more games than 8017 but shares row 1 with 9111.
        assert_eq!(
            page.perk_ids,
            [9923, 8143, 8137, 8135, 9111, 8017, 5008, 5008, 5011]
        );
        assert_eq!((page.primary_style, page.sub_style), (8100, 8000));
        assert_valid(&page);
    }
}

#[test]
fn shard_order_is_offense_flex_defense() {
    let (page, _) = decode_rune_page(&ap(), &rune_rows(), Ranking::MostPlayed).expect("page");
    assert_eq!(&page.perk_ids[6..], &[5005, 5008, 5001]);
}

#[test]
fn letter_skill_orders_and_max_order() {
    let burst = variants(BUILD_RANKED).remove(0);
    let build =
        decode_build(&burst, Queue::RankedSolo, &refs(), Ranking::MostPlayed).expect("decode");
    assert_eq!(
        build.skill_order,
        vec![1, 3, 2, 1, 1, 4, 1, 3, 1, 3, 4, 3, 3, 2, 2, 4, 2, 2]
    );
    assert_eq!(build.skill_max_order, Some([1, 3, 2]));
    assert!(build.late_items.is_empty());
}

#[test]
fn skill_max_derivation() {
    // W max: W reaches five points first.
    assert_eq!(
        skill_max_order(&[2, 1, 3, 2, 2, 4, 2, 1, 2, 1, 4, 1, 1, 3, 3, 4, 3, 3]),
        Some([2, 1, 3])
    );
    // Partial order (level 9): Q has 5 points, E 2, W 1.
    assert_eq!(
        skill_max_order(&[1, 2, 3, 1, 1, 4, 1, 3, 1]),
        Some([1, 3, 2])
    );
    // Neither W nor E maxed, equal points: the one taken first ranks first.
    assert_eq!(skill_max_order(&[1, 3, 2, 1, 1, 4, 1, 1]), Some([1, 3, 2]));
    assert_eq!(skill_max_order(&[]), None);
    assert_eq!(skill_max_order(&[4]), None);
}

#[test]
fn missing_offense_shard_is_an_error() {
    let edge = variants(BUILD_EDGE);
    let err = decode_build(&edge[0], Queue::RankedSolo, &refs(), Ranking::MostPlayed).unwrap_err();
    assert!(
        matches!(&err, Error::Incomplete(m) if m.contains("offense")),
        "{err}"
    );
}

#[test]
fn tolerates_missing_and_malformed_fields() {
    let edge = variants(BUILD_EDGE);
    assert_eq!(edge[0].champion_id, 222, "string champion id");
    assert_eq!(edge[0].games, 1500.0, "string games");
    assert!(edge[0].patch.is_empty(), "null patch");
    let build =
        decode_build(&edge[1], Queue::RankedSolo, &refs(), Ranking::MostPlayed).expect("decode");
    assert_eq!(build.role, Some(Role::Bottom));
    assert!(build.name_tags.is_empty(), "wrong type becomes default");
    assert_eq!(build.win_rate, 0.5);
    assert_eq!(
        build.rune_page.perk_ids,
        [8008, 8009, 9103, 8014, 8233, 8236, 5005, 5008, 5011]
    );
    assert_eq!(build.summoner_spells, [4, 7]);
    assert!(build.starting_items.is_empty());
    assert!(build.core_items.is_empty());
    assert!(build.skill_order.is_empty(), "skill 9 is invalid");
    assert_eq!(build.skill_max_order, None);
}

#[test]
fn secondary_tree_with_one_row_is_an_error() {
    let mut raw = variants(BUILD_EDGE).remove(1);
    raw.runes.retain(|r| r.rune_id != 8236);
    raw.runes.push(rl_blitz::raw::RawRune {
        index: 4,
        rune_id: 8234,
        tree_id: 8200,
        games: 900.0,
        wins: 450.0,
    });
    // 8233 and 8234 are both row 2 of Sorcery.
    let err = decode_rune_page(&raw, &rune_rows(), Ranking::MostPlayed).unwrap_err();
    assert!(
        matches!(&err, Error::Incomplete(m) if m.contains("one row")),
        "{err}"
    );
}

#[test]
fn missing_rune_rows_is_an_error() {
    let err = decode_rune_page(&ap(), &Default::default(), Ranking::MostPlayed).unwrap_err();
    assert!(matches!(err, Error::Incomplete(_)));
}

#[test]
fn validation_rejects_bad_pages() {
    let rows = rune_rows();
    let good = RunePage {
        primary_style: 8100,
        sub_style: 8200,
        perk_ids: [8112, 8139, 8140, 8106, 8226, 8210, 5005, 5008, 5001],
    };
    validate_rune_page(&good, &rows).expect("valid");
    let mut same_row = good;
    same_row.perk_ids[5] = 8224; // row 1, like 8226
    assert!(validate_rune_page(&same_row, &rows).is_err());
    let mut same_tree = good;
    same_tree.sub_style = 8100;
    assert!(validate_rune_page(&same_tree, &rows).is_err());
    let mut swapped = good;
    swapped.perk_ids.swap(1, 2);
    assert!(validate_rune_page(&swapped, &rows).is_err());
    let mut no_shard = good;
    no_shard.perk_ids[8] = 0;
    assert!(validate_rune_page(&no_shard, &rows).is_err());
}

#[test]
fn validation_rejects_shards_outside_their_row() {
    let rows = rune_rows();
    let page = |shards: [i64; 3]| RunePage {
        primary_style: 8100,
        sub_style: 8200,
        perk_ids: [
            8112, 8139, 8140, 8106, 8226, 8210, shards[0], shards[1], shards[2],
        ],
    };
    for shards in [[5007, 5010, 5013], [5008, 5001, 5011], [5005, 5008, 5001]] {
        validate_rune_page(&page(shards), &rows).expect("valid shards");
    }
    for shards in [
        [5002, 5003, 5007], // retired armor and magic resist
        [1, 2, 3],
        [5011, 5005, 5002], // defense, offense, retired
        [5008, 5008, 5008], // adaptive force is not a defense shard
        [5001, 5008, 5001], // health scaling is not an offense shard
    ] {
        let err = validate_rune_page(&page(shards), &rows).unwrap_err();
        assert!(
            matches!(err, Error::InvalidRunePage(_)),
            "{shards:?}: {err}"
        );
    }
}

#[test]
fn shard_picker_ignores_ids_outside_the_row() {
    use rl_blitz::raw::RawShard;
    let shard = |id, games| RawShard {
        shard_id: id,
        games,
        wins: games / 2.0,
    };
    let mut raw = ap();
    raw.shards.offense = vec![shard(5011, 9000.0), shard(5007, 100.0)];
    raw.shards.flex = vec![shard(5005, 9000.0), shard(5010, 100.0)];
    raw.shards.defense = vec![shard(5002, 9000.0), shard(5013, 100.0)];
    let (page, _) = decode_rune_page(&raw, &rune_rows(), Ranking::MostPlayed).expect("page");
    assert_eq!(&page.perk_ids[6..], &[5007, 5010, 5013]);

    // No allowed id left in a row: an error, not a page the client rejects.
    raw.shards.flex = vec![shard(5005, 9000.0), shard(5002, 100.0)];
    let err = decode_rune_page(&raw, &rune_rows(), Ranking::MostPlayed).unwrap_err();
    assert!(
        matches!(&err, Error::Incomplete(m) if m.contains("flex")),
        "{err}"
    );
}

#[test]
fn role_and_queue_mapping() {
    let names = ["TOP", "JUNGLE", "MID", "BOT", "SUPPORT"];
    for (role, name) in Role::ALL.iter().zip(names) {
        assert_eq!(role.api_value(), name);
        assert_eq!(Role::from_name(name), Some(*role));
    }
    assert_eq!(Role::from_name("MIDDLE"), Some(Role::Middle));
    assert_eq!(Role::from_name("utility"), Some(Role::Utility));
    assert_eq!(Role::from_name("bottom"), Some(Role::Bottom));
    assert_eq!(Role::from_name("adc"), Some(Role::Bottom));
    assert_eq!(Role::from_name("ALL"), None);
    assert_eq!(Role::from_name(""), None);

    assert_eq!(Queue::RankedSolo.api_value(), "RANKED_SOLO_5X5");
    assert_eq!(Queue::Aram.api_value(), "HOWLING_ABYSS_ARAM");
    assert_eq!(Queue::Urf.api_value(), "SUMMONERS_RIFT_URF");
    assert_eq!(Queue::from_riot_queue_id(420), Some(Queue::RankedSolo));
    assert_eq!(Queue::from_riot_queue_id(450), Some(Queue::Aram));
    assert_eq!(Queue::from_riot_queue_id(1900), Some(Queue::Urf));
    assert_eq!(Queue::from_riot_queue_id(1700), None);
    assert!(Queue::RankedSolo.has_roles() && !Queue::Aram.has_roles());
    assert_eq!(BuildTier::default().api_value(), "Standard");
    assert_eq!(BuildTier::Pro.api_value(), "Pro");

    let aram = BuildKey::new(103, Some(Role::Middle), Queue::Aram, BuildTier::Pro);
    assert_eq!(
        aram,
        BuildKey::new(103, None, Queue::Aram, BuildTier::Standard)
    );
}

fn groups(entries: &[(i64, &[&str])]) -> std::collections::HashMap<i64, Vec<String>> {
    entries
        .iter()
        .map(|(id, names)| (*id, names.iter().map(|n| n.to_string()).collect()))
        .collect()
}

fn situational(item_id: i64, games: f64) -> RawItem {
    RawItem {
        item_id,
        games,
        wins: games / 2.0,
        average_index: Some(4.0),
    }
}

#[test]
fn exclusive_items_are_not_listed_together() {
    let mut raw = ap();
    // 1.5%, 1.25% and 1% of games: situational, not late.
    raw.situational_items.push(situational(9876, 300.0));
    raw.situational_items.push(situational(9877, 250.0));
    raw.situational_items.push(situational(9869, 200.0));
    let mut refs = refs();
    refs.exclusive_groups = groups(&[
        (3157, &["Whisper"]),
        (3089, &["Whisper"]),
        (4645, &["Blade"]),
        (3135, &["Blade"]),
        (9876, &["Quest"]),
        (9877, &["Blade", "Quest"]),
        (9869, &["Quest"]),
    ]);
    let build = decode_build(&raw, Queue::RankedSolo, &refs, Ranking::MostPlayed).expect("decode");
    assert_eq!(build.core_items, vec![3118, 3020, 4645]);
    // 3157 follows the core; 3089 shares its group, 3135 shares the group
    // of core item 4645.
    assert_eq!(build.late_items, vec![3157, 6655, 3102]);
    // 9877 is blocked by the core, 9869 by 9876 picked just before.
    assert_eq!(build.situational_items, vec![2503, 9876]);

    // Without groups all of them are listed.
    let build = decode_build(
        &raw,
        Queue::RankedSolo,
        &common::refs(),
        Ranking::MostPlayed,
    )
    .expect("decode");
    assert_eq!(build.late_items, vec![3157, 3089, 6655]);
    assert_eq!(
        build.situational_items,
        vec![3135, 3102, 2503, 9876, 9877, 9869]
    );
}

#[test]
fn exclusive_groups_from_data_dragon_fields() {
    let spellblade = "<mainText><stats>x</stats><br><passive>Spellblade</passive><br>y</mainText>";
    let quest_spellblade = "<passive>Spellblade</passive> <active>Active</active>";
    let grievous = "<passive>Grievous Wounds</passive>";
    let items = [
        (1, spellblade, &[10][..]),
        (2, spellblade, &[]),
        (3, "<passive>Giant Slayer</passive>", &[3035, 20]),
        (4, "", &[3035]),
        (5, quest_spellblade, &[3867]),
        (6, grievous, &[]),
        (7, grievous, &[3035]),
        (8, "", &[3070, 3070]),
        (
            9,
            "<passive>Spellblade</passive><passive>Spellblade</passive>",
            &[],
        ),
    ];
    let map = exclusive_item_groups(items.iter().map(|&(id, description, from)| ItemInfo {
        id,
        description,
        from,
    }));
    assert_eq!(
        map,
        groups(&[
            (1, &["Spellblade"]),
            (2, &["Spellblade"]),
            (3, &["Last Whisper"]),
            (4, &["Last Whisper"]),
            (5, &["Spellblade", "Bounty of Worlds"]),
            (7, &["Last Whisper"]),
            (8, &["Tear of the Goddess"]),
            (9, &["Spellblade"]),
        ])
    );
}

#[test]
fn starting_items_are_ordered_by_cost() {
    let mut refs = refs();
    refs.item_gold = [(1056, 450), (2003, 50), (2055, 50)].into_iter().collect();
    let build = decode_build(&ap(), Queue::RankedSolo, &refs, Ranking::MostPlayed).expect("decode");
    assert_eq!(build.starting_items, vec![2003, 1056]);

    // Equal costs keep the API's order; unknown costs go last.
    let mut raw = ap();
    raw.starting_items = vec![RawItemSet {
        ids: vec![1082, 1056, 2055, 2003],
        games: 100.0,
        wins: 50.0,
    }];
    let build = decode_build(&raw, Queue::RankedSolo, &refs, Ranking::MostPlayed).expect("decode");
    assert_eq!(build.starting_items, vec![2055, 2003, 1056, 1082]);
}

/// A keystone of Inspiration (8300), whose tree has kept runes in rows 2
/// and 3 only.
fn incomplete_tree_keystone(games: f64, wins: f64) -> RawKeystone {
    RawKeystone {
        keystone_id: 8369,
        tree_id: 8300,
        games,
        wins,
    }
}

#[test]
fn keystone_needs_runes_in_every_primary_row() {
    let mut raw = ap();
    // Most played, and the best smoothed win rate.
    raw.keystone
        .push(incomplete_tree_keystone(30_000.0, 20_000.0));
    for ranking in [Ranking::MostPlayed, smoothed()] {
        let (page, games) = decode_rune_page(&raw, &rune_rows(), ranking).expect("page");
        assert_eq!(page.perk_ids[0], 8112, "{ranking:?}");
        assert_eq!(page.primary_style, 8100);
        assert_eq!(games, 18_000);
        assert_valid(&page);
    }

    // Without row 3 runes of Precision, Domination's keystone is skipped too.
    raw.runes.retain(|r| ![8106, 8135].contains(&r.rune_id));
    let (page, _) = decode_rune_page(&raw, &rune_rows(), Ranking::MostPlayed).expect("page");
    assert_eq!((page.perk_ids[0], page.primary_style), (8229, 8200));
    assert_valid(&page);
}

#[test]
fn keystone_below_share_is_used_when_no_common_one_fits() {
    let mut raw = ap();
    // Only 8229 (Sorcery, a full tree) is left as a usable keystone, at 0.3%
    // of keystone games.
    raw.keystone = vec![
        incomplete_tree_keystone(30_000.0, 15_000.0),
        RawKeystone {
            keystone_id: 8229,
            tree_id: 8200,
            games: 100.0,
            wins: 50.0,
        },
    ];
    let (page, _) = decode_rune_page(&raw, &rune_rows(), Ranking::MostPlayed).expect("page");
    assert_eq!((page.perk_ids[0], page.primary_style), (8229, 8200));
    assert_valid(&page);

    // No keystone with a full tree: an error, not an invalid page.
    raw.keystone.truncate(1);
    let err = decode_rune_page(&raw, &rune_rows(), Ranking::MostPlayed).unwrap_err();
    assert!(
        matches!(&err, Error::Incomplete(m) if m.contains("all three primary rows")),
        "{err}"
    );
}
