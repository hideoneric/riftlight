//! Ingest and aggregation tests on synthetic match-v5 fixtures.
//!
//! The fixtures hold three ranked solo games on patch 14.23:
//!
//! | match | TOP blue        | TOP red         | winner | bans          |
//! |-------|-----------------|-----------------|--------|---------------|
//! | 1001  | Aatrox (266)    | Darius (122)    | blue   | 157, 777      |
//! | 1002  | Aatrox (266)    | Darius (122)    | red    | 157, 55       |
//! | 1003  | Darius (122)    | Garen (86)      | blue   | 266           |

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;

use rl_riot_api::dto::{MatchDto, TimelineDto};
use rl_stats::{
    Build, IngestOutcome, ItemSets, Overrides, Role, RunePage, Skill, StatsConfig, StatsDb,
    TierGrade, timeline_facts,
};

use Skill::{E, Q, R, W};

const PATCH: &str = "14.23";
const AATROX: i64 = 266;
const DARIUS: i64 = 122;
const GAREN: i64 = 86;

fn fixture(name: &str) -> Vec<u8> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name);
    std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn game(n: usize) -> (MatchDto, TimelineDto) {
    let m = serde_json::from_slice(&fixture(&format!("match_{n}.json"))).expect("match");
    let t = serde_json::from_slice(&fixture(&format!("timeline_{n}.json"))).expect("timeline");
    (m, t)
}

fn classifier() -> ItemSets {
    ItemSets {
        completed: HashSet::from([6692, 3071, 6333, 3026, 3065, 3053, 3078]),
        boots: HashSet::from([3047, 3006, 3111, 3158]),
    }
}

fn loaded_db() -> StatsDb {
    let db = StatsDb::open_in_memory().expect("db");
    db.set_item_classifier(Arc::new(classifier()));
    db.set_config(StatsConfig {
        min_build_games: 1,
        min_tier_games: 1,
    });
    for n in 1..=3 {
        let (m, t) = game(n);
        assert_eq!(
            db.ingest_match(&m, Some(&t)).expect("ingest"),
            IngestOutcome::Inserted
        );
    }
    db
}

const PAGE_A: RunePage = RunePage {
    primary_style: 8000,
    sub_style: 8400,
    perks: [8010, 9111, 9104, 8299, 8473, 8242, 5005, 5008, 5011],
};
const PAGE_B: RunePage = RunePage {
    primary_style: 8100,
    sub_style: 8300,
    perks: [8112, 8139, 8138, 8135, 8345, 8347, 5008, 5008, 5001],
};

#[test]
fn timeline_handles_undo_and_sell() {
    let (_, t) = game(1);
    let facts = timeline_facts(&t);

    let aatrox = &facts[&1];
    // Second potion undone; the Doran's Blade sold at 18:20 stays a starter.
    assert_eq!(aatrox.starting_items, vec![1055, 2003]);
    assert_eq!(
        aatrox.items,
        vec![1055, 2003, 1001, 6692, 3047, 3071, 6333, 3026, 3065],
        "undone purchases are dropped, sold items are kept"
    );
    // 18 normal level-ups; the EVOLVE event is ignored.
    assert_eq!(
        aatrox.skills,
        vec![Q, E, W, Q, Q, R, Q, E, Q, E, R, E, E, W, W, R, W, W]
    );

    let darius = &facts[&6];
    // Long Sword sold and the sale undone before 1:00; potion sold before 1:00.
    assert_eq!(darius.starting_items, vec![1054, 1036]);
}

#[test]
fn ingest_is_idempotent() {
    let db = loaded_db();
    for n in 1..=3 {
        let (m, t) = game(n);
        assert_eq!(
            db.ingest_match(&m, Some(&t)).expect("ingest"),
            IngestOutcome::AlreadyStored
        );
        assert_eq!(
            db.ingest_match(&m, None).expect("ingest"),
            IngestOutcome::AlreadyStored
        );
    }
    assert_eq!(db.match_count(Some(PATCH)).expect("count"), 3);
    let stats = db
        .champion_stats(AATROX, Role::Top, PATCH)
        .expect("stats")
        .expect("aatrox");
    assert_eq!((stats.games, stats.wins), (2, 1));
}

#[test]
fn timeline_upgrades_a_match_stored_without_one() {
    let db = StatsDb::open_in_memory().expect("db");
    db.set_item_classifier(Arc::new(classifier()));
    let (m, t) = game(1);
    assert_eq!(
        db.ingest_match(&m, None).expect("ingest"),
        IngestOutcome::Inserted
    );
    let agg = db
        .aggregate(AATROX, Role::Top, PATCH)
        .expect("agg")
        .expect("some");
    assert!(agg.core_items.is_empty());
    assert_eq!(
        db.ingest_match(&m, Some(&t)).expect("ingest"),
        IngestOutcome::TimelineAdded
    );
    let agg = db
        .aggregate(AATROX, Role::Top, PATCH)
        .expect("agg")
        .expect("some");
    assert_eq!(agg.stats.games, 1);
    assert_eq!(agg.core_items[0].value, vec![6692, 3071, 6333]);
}

#[test]
fn mismatched_timeline_is_rejected() {
    let db = StatsDb::open_in_memory().expect("db");
    let (m, _) = game(1);
    let (_, other) = game(2);
    assert!(matches!(
        db.ingest_match(&m, Some(&other)),
        Err(rl_stats::Error::TimelineMismatch { .. })
    ));
    assert!(!db.has_match("EUW1_1001").expect("has"));
}

#[test]
fn remakes_and_roleless_players_are_not_counted() {
    let db = StatsDb::open_in_memory().expect("db");
    let (mut remake, _) = game(1);
    remake.info.game_duration = 200;
    db.ingest_match(&remake, None).expect("ingest");
    assert!(db.has_match("EUW1_1001").expect("has"));
    assert_eq!(db.match_count(Some(PATCH)).expect("count"), 0);
    assert!(
        db.champion_stats(AATROX, Role::Top, PATCH)
            .expect("stats")
            .is_none()
    );

    let (mut m, _) = game(2);
    m.info.participants[0].team_position = String::new();
    db.ingest_match(&m, None).expect("ingest");
    assert!(
        db.champion_stats(AATROX, Role::Top, PATCH)
            .expect("stats")
            .is_none()
    );
    assert!(
        db.champion_stats(DARIUS, Role::Top, PATCH)
            .expect("stats")
            .is_some()
    );
}

#[test]
fn patch_helpers() {
    let db = loaded_db();
    assert_eq!(db.latest_patch().expect("patch").as_deref(), Some(PATCH));
    assert_eq!(
        db.patch_start(PATCH).expect("start"),
        Some(1_732_000_000_000)
    );
    assert_eq!(db.patch_start("1.1").expect("start"), None);
}

#[test]
fn champion_rates() {
    let db = loaded_db();
    let aatrox = db
        .champion_stats(AATROX, Role::Top, PATCH)
        .expect("stats")
        .expect("aatrox");
    assert_eq!((aatrox.games, aatrox.wins), (2, 1));
    assert!((aatrox.win_rate - 0.5).abs() < 1e-9);
    // 2 games / (2 teams * 3 matches with a top laner).
    assert!((aatrox.pick_rate - 2.0 / 6.0).abs() < 1e-9);
    // Banned in 1 of 3 matches.
    assert!((aatrox.ban_rate - 1.0 / 3.0).abs() < 1e-9);

    let darius = db
        .champion_stats(DARIUS, Role::Top, PATCH)
        .expect("stats")
        .expect("darius");
    assert_eq!((darius.games, darius.wins), (3, 2));
    assert!((darius.pick_rate - 0.5).abs() < 1e-9);
    assert_eq!(darius.ban_rate, 0.0);

    assert!(
        db.champion_stats(AATROX, Role::Middle, PATCH)
            .expect("stats")
            .is_none()
    );
    assert!(
        db.champion_stats(AATROX, Role::Top, "14.22")
            .expect("stats")
            .is_none()
    );
}

#[test]
fn aggregation_of_one_champion() {
    let db = loaded_db();
    let agg = db
        .aggregate(DARIUS, Role::Top, PATCH)
        .expect("agg")
        .expect("darius");
    assert_eq!(agg.rune_pages[0].value, PAGE_B);
    assert_eq!((agg.rune_pages[0].games, agg.rune_pages[0].wins), (2, 1));
    assert_eq!(agg.rune_pages[1].value, PAGE_A);
    assert_eq!(agg.spells[0].value, [4, 12]);
    assert_eq!(agg.spells[0].games, 2);
    assert_eq!(agg.spells[1].value, [4, 14]);
    assert_eq!(agg.starting_items[0].value, vec![1054, 2003]);
    assert_eq!(agg.starting_items[1].value, vec![1036, 1054]);
    assert_eq!(agg.core_items[0].value, vec![3078, 6333, 3053]);
    assert_eq!(agg.core_items[0].games, 3);
    assert_eq!(agg.boots[0].value, Some(3047));
    assert_eq!(agg.skill_max[0].value, [Q, E, W]);
    // Darius games stop at level 13, so the order falls back to 11 levels.
    assert_eq!(
        agg.skill_orders[0].value,
        vec![Q, E, W, Q, Q, R, Q, E, Q, E, R]
    );
    assert_eq!(agg.skill_orders[0].games, 3);
}

#[test]
fn best_build_picks_the_top_options() {
    let db = loaded_db();
    let build = db
        .best_build(AATROX, Role::Top, PATCH)
        .expect("build")
        .expect("aatrox");
    assert_eq!(build.runes, PAGE_A);
    assert_eq!(build.spells, [4, 12], "D/F order does not split the pair");
    assert_eq!(build.starting_items, vec![1055, 2003]);
    assert_eq!(build.core_items, vec![6692, 3071, 6333]);
    assert_eq!(build.boots, Some(3047));
    // 3065 was bought after the core in both games, 3026 in one.
    assert_eq!(build.situational_items, vec![3065, 3026]);
    assert_eq!(build.skill_max, [Q, E, W]);
    assert_eq!(build.skill_order.len(), 18);
    assert_eq!(build.games, 2);
    assert!((build.win_rate - 0.5).abs() < 1e-9);
}

#[test]
fn best_build_respects_min_games() {
    let db = loaded_db();
    db.set_config(StatsConfig {
        min_build_games: 3,
        min_tier_games: 1,
    });
    assert!(
        db.best_build(AATROX, Role::Top, PATCH)
            .expect("build")
            .is_none()
    );
    assert!(
        db.best_build(DARIUS, Role::Top, PATCH)
            .expect("build")
            .is_some()
    );
}

#[test]
fn no_classifier_means_no_item_paths() {
    let db = StatsDb::open_in_memory().expect("db");
    let (m, t) = game(1);
    db.ingest_match(&m, Some(&t)).expect("ingest");
    db.set_config(StatsConfig {
        min_build_games: 1,
        min_tier_games: 1,
    });
    let build = db
        .best_build(AATROX, Role::Top, PATCH)
        .expect("build")
        .expect("aatrox");
    assert!(build.core_items.is_empty());
    assert_eq!(build.boots, None);
    assert_eq!(build.starting_items, vec![1055, 2003]);
    assert_eq!(build.runes, PAGE_A);
}

#[test]
fn tier_list_orders_and_grades() {
    let db = loaded_db();
    let list = db.tier_list(Role::Top, PATCH).expect("tiers");
    let order: Vec<_> = list.iter().map(|e| e.stats.champion_id).collect();
    // Darius 2/3 with the highest pick rate beats Aatrox 1/2; Garen 0/1 last.
    assert_eq!(order, vec![DARIUS, AATROX, GAREN]);
    assert_eq!(list[0].rank, 1);
    assert_eq!(list[0].tier, TierGrade::SPlus);
    // Positions 1/3 and 2/3 of the way down fall in A and C.
    assert_eq!(list[1].tier, TierGrade::A);
    assert_eq!(list[2].tier, TierGrade::C);
    assert!(list.windows(2).all(|w| w[0].score >= w[1].score));
    let expected = rl_stats::tier_score(2, 3, 0.5, 0.5);
    assert!((list[0].score - expected).abs() < 1e-12);

    db.set_config(StatsConfig {
        min_build_games: 1,
        min_tier_games: 2,
    });
    let list = db.tier_list(Role::Top, PATCH).expect("tiers");
    assert_eq!(list.len(), 2, "Garen is below the sample minimum");
}

#[test]
fn matchups_in_the_same_role() {
    let db = loaded_db();
    let darius = db.matchups(DARIUS, Role::Top, PATCH).expect("matchups");
    assert_eq!(darius.len(), 2);
    assert_eq!(darius[0].opponent_champion_id, AATROX);
    assert_eq!((darius[0].games, darius[0].wins), (2, 1));
    assert_eq!(darius[1].opponent_champion_id, GAREN);
    assert_eq!((darius[1].games, darius[1].wins), (1, 1));
    assert!((darius[1].win_rate - 1.0).abs() < 1e-9);

    let aatrox = db.matchups(AATROX, Role::Top, PATCH).expect("matchups");
    assert_eq!(aatrox.len(), 1);
    assert_eq!(aatrox[0].opponent_champion_id, DARIUS);
}

#[test]
fn database_file_reopens() {
    let dir = std::env::temp_dir().join(format!("rl-stats-test-{}", std::process::id()));
    let path = dir.join("nested/stats.sqlite");
    {
        let db = StatsDb::open(&path).expect("open");
        let (m, t) = game(1);
        db.ingest_match(&m, Some(&t)).expect("ingest");
    }
    let db = StatsDb::open(&path).expect("reopen");
    assert!(db.has_match("EUW1_1001").expect("has"));
    drop(db);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn overrides_win_over_computed_builds() {
    let dir = std::env::temp_dir().join(format!("rl-stats-overrides-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("dir");
    std::fs::write(
        dir.join("Aatrox.json"),
        r#"{
            "runes": {"primaryStyle": 8100, "subStyle": 8300,
                      "perks": [8112, 8139, 8138, 8135, 8345, 8347, 5008, 5008, 5001]},
            "spells": [4, 14],
            "coreItems": [3071, 6333, 3053],
            "skillMax": ["Q", "E", "W"]
        }"#,
    )
    .expect("write");
    std::fs::write(dir.join("Broken.json"), "{ not json").expect("write");
    std::fs::write(dir.join("notes.txt"), "ignored").expect("write");

    let overrides = Overrides::load(&dir).expect("load");
    assert_eq!(overrides.len(), 1, "invalid and non-JSON files are skipped");

    let db = loaded_db();
    let computed = db.best_build(AATROX, Role::Top, PATCH).expect("build");
    let resolved = overrides
        .resolve("aatrox", computed.clone())
        .expect("override");
    assert_eq!(resolved.runes, PAGE_B);
    assert_eq!(resolved.spells, [4, 14]);
    assert_eq!(resolved.core_items, vec![3071, 6333, 3053]);
    assert_eq!(resolved.games, 0, "unset fields take defaults");
    assert_ne!(Some(resolved), computed);

    // No override: the computed build is used.
    let darius = db.best_build(DARIUS, Role::Top, PATCH).expect("build");
    assert_eq!(overrides.resolve("Darius", darius.clone()), darius);

    assert!(
        Overrides::load(&dir.join("missing"))
            .expect("load")
            .is_empty()
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn build_round_trips_through_json() {
    let db = loaded_db();
    let build = db
        .best_build(AATROX, Role::Top, PATCH)
        .expect("build")
        .expect("aatrox");
    let json = serde_json::to_string(&build).expect("json");
    let back: Build = serde_json::from_str(&json).expect("parse");
    assert_eq!(back, build);
}
