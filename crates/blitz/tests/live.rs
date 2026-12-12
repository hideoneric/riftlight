//! Live check against the real API. Run by hand only:
//! `cargo test -p rl-blitz -- --ignored --nocapture`.
//! Each test makes up to six data API requests and three Data Dragon
//! requests.

use std::collections::{HashMap, HashSet};

use rl_blitz::{
    BlitzBuild, BlitzClient, BuildKey, BuildTier, ItemInfo, Queue, RankFilter, Role, RuneRows,
    StaticRefs, exclusive_item_groups, validate_rune_page,
};
use serde_json::Value;

const AHRI: i64 = 103;

async fn get_json(http: &reqwest::Client, url: &str) -> Value {
    http.get(url)
        .send()
        .await
        .expect("request")
        .error_for_status()
        .expect("status")
        .json()
        .await
        .expect("json")
}

/// Rune rows, boots, item costs and exclusive item groups from the latest
/// Data Dragon version.
async fn static_refs() -> StaticRefs {
    let http = reqwest::Client::new();
    let base = "https://ddragon.leagueoflegends.com";
    let versions = get_json(&http, &format!("{base}/api/versions.json")).await;
    let version = versions[0].as_str().expect("version");
    let runes = get_json(
        &http,
        &format!("{base}/cdn/{version}/data/en_US/runesReforged.json"),
    )
    .await;
    let mut rune_rows = RuneRows::new();
    for tree in runes.as_array().expect("trees") {
        let tree_id = tree["id"].as_i64().expect("tree id");
        for (row, slot) in tree["slots"].as_array().expect("slots").iter().enumerate() {
            for rune in slot["runes"].as_array().expect("runes") {
                rune_rows.insert(rune["id"].as_i64().expect("rune id"), tree_id, row as u8);
            }
        }
    }
    let items = get_json(&http, &format!("{base}/cdn/{version}/data/en_US/item.json")).await;
    let items: Vec<(i64, &Value)> = items["data"]
        .as_object()
        .expect("items")
        .iter()
        .filter_map(|(id, item)| Some((id.parse().ok()?, item)))
        .collect();
    let boot_ids: HashSet<i64> = items
        .iter()
        .filter(|(_, item)| {
            item["tags"]
                .as_array()
                .is_some_and(|tags| tags.iter().any(|t| t == "Boots"))
        })
        .map(|(id, _)| *id)
        .collect();
    let item_gold: HashMap<i64, i64> = items
        .iter()
        .filter_map(|(id, item)| Some((*id, item["gold"]["total"].as_i64()?)))
        .collect();
    let from: Vec<(i64, &str, Vec<i64>)> = items
        .iter()
        .map(|(id, item)| {
            let from = item["from"]
                .as_array()
                .map(|ids| {
                    ids.iter()
                        .filter_map(|c| c.as_str()?.parse().ok())
                        .collect()
                })
                .unwrap_or_default();
            (*id, item["description"].as_str().unwrap_or_default(), from)
        })
        .collect();
    let exclusive_groups =
        exclusive_item_groups(from.iter().map(|(id, description, from)| ItemInfo {
            id: *id,
            description,
            from,
        }));
    StaticRefs {
        rune_rows,
        boot_ids,
        item_gold,
        exclusive_groups,
    }
}

/// Fails when two items of one build share an exclusive group.
fn assert_no_exclusive_pairs(build: &BlitzBuild, refs: &StaticRefs) {
    let items: Vec<i64> = build
        .core_items
        .iter()
        .chain(&build.late_items)
        .chain(&build.situational_items)
        .copied()
        .collect();
    let mut seen: HashMap<&str, i64> = HashMap::new();
    for id in items {
        for group in refs.exclusive_groups.get(&id).into_iter().flatten() {
            if let Some(other) = seen.insert(group, id) {
                // Core paths come from real games and are not filtered.
                let both_core = build.core_items.contains(&other) && build.core_items.contains(&id);
                assert!(both_core, "{other} and {id} are both {group} items");
            }
        }
    }
}

fn assert_cheapest_first(build: &BlitzBuild, refs: &StaticRefs) {
    let gold: Vec<i64> = build
        .starting_items
        .iter()
        .map(|id| refs.item_gold.get(id).copied().unwrap_or(i64::MAX))
        .collect();
    assert!(
        gold.is_sorted(),
        "starting items {:?}",
        build.starting_items
    );
}

/// Print the same fields for each variant so they can be checked against
/// the website without saving a response.
fn check_build(name: &str, build: &BlitzBuild, refs: &StaticRefs) {
    println!(
        "{name} {} {} {:?} ({} games): runes {:?} spells {:?} start {:?} core {:?} late {:?} situational {:?}",
        build.patch,
        build.rank_floor,
        build.name_tags,
        build.games,
        build.rune_page.perk_ids,
        build.summoner_spells,
        build.starting_items,
        build.core_items,
        build.late_items,
        build.situational_items
    );
    validate_rune_page(&build.rune_page, &refs.rune_rows).expect("valid page");
    assert_no_exclusive_pairs(build, refs);
    assert_cheapest_first(build, refs);
}

#[tokio::test]
#[ignore = "network: hits blitz.gg's data API and Data Dragon"]
async fn live_ahri_mid() {
    let refs = static_refs().await;
    let client = BlitzClient::new().expect("client");
    let role = client.most_popular_role(AHRI).await.expect("stats");
    println!("most popular role: {role:?}");
    let build = client
        .build(AHRI, Role::Middle, Queue::RankedSolo, &refs)
        .await
        .expect("request")
        .expect("Ahri mid has a build");
    check_build("Ahri mid", &build, &refs);
    assert_eq!(build.role, Some(Role::Middle));
    assert_eq!(build.core_items.len(), 3);
    assert_eq!(build.skill_order.len(), 18);
    assert!(build.skill_max_order.is_some());
}

#[tokio::test]
#[ignore = "network: hits blitz.gg's data API and Data Dragon"]
async fn live_jinx_bot() {
    let refs = static_refs().await;
    let client = BlitzClient::new().expect("client");
    let build = client
        .build(222, Role::Bottom, Queue::RankedSolo, &refs)
        .await
        .expect("request")
        .expect("Jinx bot has a build");
    check_build("Jinx bot", &build, &refs);
}

/// The pages the known gaps came from: Kha'Zix jungle and Nautilus support
/// listed exclusive items together, Ezreal's ARAM "AP" variant had a
/// keystone without runes in one primary row. Prints every variant for a
/// comparison with the website.
#[tokio::test]
#[ignore = "network: hits blitz.gg's data API and Data Dragon"]
async fn live_exclusive_items_and_keystones() {
    let refs = static_refs().await;
    let client = BlitzClient::new().expect("client");
    let ranked = |champion, role| {
        BuildKey::new(champion, Some(role), Queue::RankedSolo, BuildTier::Standard)
    };
    for (name, key) in [
        ("Kha'Zix jungle", ranked(121, Role::Jungle)),
        ("Nautilus support", ranked(111, Role::Utility)),
        ("Kai'Sa bot", ranked(145, Role::Bottom)),
        (
            "Ezreal ARAM",
            BuildKey::new(81, None, Queue::Aram, BuildTier::Standard),
        ),
    ] {
        let raw = client.raw_builds(key).await.expect("raw builds");
        assert!(!raw.is_empty(), "{name}: no variants to check");
        let builds = client.build_variants(key, &refs).await.expect("builds");
        assert_eq!(builds.len(), raw.len(), "{name}: every variant decodes");
        for build in &builds {
            check_build(name, build, &refs);
        }
    }
}

/// Every stats table and tier list parses and, except URF (only on while
/// the mode is in rotation), has rows. Nine data API requests.
#[tokio::test]
#[ignore = "network: hits blitz.gg's data API"]
async fn live_meta_tables() {
    use rl_blitz::{MetaQuery, MetaTable, RankFilter, StatsRegion};
    let client = BlitzClient::new().expect("client");
    let tables = [
        MetaTable::Ranked,
        MetaTable::Aram,
        MetaTable::Urf,
        MetaTable::Mastery,
        MetaTable::Synergies {
            role: Role::Bottom,
            ally: Role::Utility,
        },
        MetaTable::Arena,
        MetaTable::ArenaTrios,
        MetaTable::AramMayhem,
        MetaTable::Classic,
    ];
    for table in tables {
        let query = MetaQuery::new(table, RankFilter::EmeraldPlus, StatsRegion::World);
        let stats = client.meta_stats(query).await.expect("table");
        println!(
            "{table:?}: {} rows, patch {:?}",
            stats.rows.len(),
            stats.patch
        );
        if table != MetaTable::Urf {
            assert!(!stats.rows.is_empty(), "{table:?} is empty");
        }
    }
}

#[tokio::test]
#[ignore = "network: hits blitz.gg's data API, its static JSON, the pro match list and Data Dragon"]
async fn live_champion_page_queries() {
    use rl_blitz::{AugmentMode, BuildFilter};
    let client = BlitzClient::new().expect("client");
    let refs = static_refs().await;
    let kat = 55;
    let stats = client
        .page_stats(kat, Queue::RankedSolo, RankFilter::EmeraldPlus)
        .await
        .expect("stats");
    let mid = stats
        .iter()
        .find(|s| s.stats.role == Some(Role::Middle))
        .expect("mid row");
    println!(
        "stats mid: wr {:.3} lane {:?} prev {:?} damage {:?}",
        mid.stats.win_rate,
        mid.lane_win_rate,
        mid.previous,
        mid.damage.and_then(|d| d.shares())
    );
    assert!(mid.damage.is_some());
    let matchups = client
        .matchups(kat, Role::Middle, RankFilter::EmeraldPlus)
        .await
        .expect("matchups");
    println!("matchups: {} first {:?}", matchups.len(), matchups.first());
    assert!(!matchups.is_empty());
    let synergies = client
        .synergies(kat, Role::Middle, Role::Jungle, RankFilter::EmeraldPlus)
        .await
        .expect("synergies");
    println!(
        "synergies: {} first {:?}",
        synergies.len(),
        synergies.first()
    );
    assert!(!synergies.is_empty());
    let otps = client.otp_players(kat, Role::Middle).await.expect("otp");
    println!("otp players: {} first {:?}", otps.len(), otps.first());
    assert!(!otps.is_empty());
    let items = client
        .item_stats(kat, Role::Middle, RankFilter::EmeraldPlus)
        .await
        .expect("items");
    println!("item stats: {} first {:?}", items.len(), items.first());
    assert!(!items.is_empty());
    let pros = client
        .pro_matches(kat, Some(Role::Middle))
        .await
        .expect("pro");
    println!(
        "pro matches: {} first {:?}",
        pros.len(),
        pros.first()
            .map(|p| (&p.player, &p.team, p.kills, p.opponent_id))
    );
    let arena = client
        .arena_champion(kat)
        .await
        .expect("arena")
        .expect("arena row");
    println!(
        "arena: games {} place {:.2} augments {} items {} skills {:?}",
        arena.games,
        arena.avg_place,
        arena.augments.len(),
        arena.items.len(),
        arena.skill_order
    );
    let mayhem = client
        .mayhem_champion(kat)
        .await
        .expect("mayhem")
        .expect("mayhem row");
    println!(
        "mayhem: {} augments, best {:?}",
        mayhem.augments.len(),
        mayhem.augments.first()
    );
    let augments = client
        .augments(AugmentMode::AramMayhem, &mayhem.patch)
        .await
        .expect("augments");
    println!(
        "mayhem augments: {} first {:?}",
        augments.len(),
        augments
            .first()
            .map(|a| (&a.name, a.rarity, a.icon_path(AugmentMode::AramMayhem)))
    );
    assert!(!augments.is_empty());
    let insights = client
        .champion_insights(kat)
        .await
        .expect("insights")
        .expect("kat");
    println!("insights: {:?}", insights.insights.first());
    let classic = client.classic_builds(kat).await.expect("classic");
    println!("classic: {} first {:?}", classic.len(), classic.first());
    let key = BuildKey::new(
        kat,
        Some(Role::Middle),
        Queue::RankedSolo,
        BuildTier::Standard,
    );
    let otp_builds = client
        .page_builds(
            key,
            BuildFilter {
                otp: true,
                vs: None,
            },
            &refs,
        )
        .await
        .expect("otp builds");
    println!(
        "otp builds: {} first players {:?}",
        otp_builds.len(),
        otp_builds
            .first()
            .map(|b| b.players.iter().take(2).collect::<Vec<_>>())
    );
    let builds = client
        .page_builds(key, BuildFilter::default(), &refs)
        .await
        .expect("builds");
    let first = builds.first().expect("a build");
    println!(
        "builds: {} keystones {:?} spells {:?} skill {:?} paths {} after {}",
        builds.len(),
        first
            .options
            .keystones
            .iter()
            .map(|k| (k.keystone_id, k.sample.games, k.page.is_some()))
            .collect::<Vec<_>>(),
        first.options.spells,
        first.options.skill_order,
        first.options.core_paths.len(),
        first.options.after_core.len()
    );
    let vs = client
        .page_builds(
            key,
            BuildFilter {
                otp: false,
                vs: Some(matchups[0].opponent_id),
            },
            &refs,
        )
        .await
        .expect("matchup builds");
    println!("matchup builds: {}", vs.len());
}
