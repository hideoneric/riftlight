//! Blitz.gg builds in the engine: conversion into the import plan, the
//! order of build sources, and labels. Uses synthetic builds and the
//! trimmed Data Dragon 16.23.1 fixtures.

use std::cell::RefCell;

use futures::executor::block_on;
use rl_engine::blitz::{BlitzBuild, ProMatch, Queue, Role as BlitzRole, RunePage, SampleSizes};
use rl_engine::builds::{
    BuildOrigin, SourcedBuild, first_build, pro_items, source_order, static_refs,
};
use rl_engine::ddragon::StaticData;
use rl_engine::lcu::models::ItemSetBlock;
use rl_engine::planner::{ImportParts, PlanInput, plan_import};
use rl_engine::settings::{BuildSource, FlashKey, Settings};
use rl_engine::stats::{Role, Skill};

fn fixture(name: &str) -> String {
    let path = format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {path}: {e}"))
}

fn static_data() -> StaticData {
    StaticData::from_json(
        "16.23.1",
        fixture("champion.json").as_bytes(),
        fixture("item.json").as_bytes(),
        fixture("runesReforged.json").as_bytes(),
        fixture("summoner.json").as_bytes(),
    )
    .expect("static data")
}

/// Ahri mid as rl-blitz decodes it: Electrocute page, Flash first, boots in
/// the core path.
fn blitz_build() -> BlitzBuild {
    BlitzBuild {
        champion_id: 103,
        role: Some(BlitzRole::Middle),
        queue: Queue::RankedSolo,
        patch: "16.23".into(),
        rank_floor: "PLATINUM".into(),
        name_tags: vec!["Burst".into()],
        games: 47_363,
        win_rate: 0.52,
        pick_rate: 0.1,
        rune_page: RunePage {
            primary_style: 8100,
            sub_style: 8000,
            perk_ids: [8112, 8126, 8137, 8135, 9111, 9104, 5008, 5008, 5001],
        },
        summoner_spells: [4, 14],
        starting_items: vec![1055, 2003, 2003],
        core_items: vec![3089, 3006, 3157],
        boots: Some(3006),
        late_items: vec![2526, 3157],
        situational_items: vec![1058, 2526],
        skill_order: vec![1, 2, 3, 1, 1, 4, 1, 3, 1, 3, 4, 3, 3, 2, 2, 4, 2, 2],
        skill_max_order: Some([1, 3, 2]),
        samples: SampleSizes::default(),
    }
}

fn plan(build: &SourcedBuild, settings: &Settings, data: &StaticData) -> rl_engine::ImportPlan {
    plan_on(build, settings, data, 11, "CLASSIC")
}

fn plan_on(
    build: &SourcedBuild,
    settings: &Settings,
    data: &StaticData,
    map_id: i64,
    game_mode: &str,
) -> rl_engine::ImportPlan {
    plan_import(&PlanInput {
        champion_id: 103,
        champion_name: "Ahri",
        role: Some(Role::Middle),
        map_id,
        game_mode,
        build: &build.build,
        late_items: &build.late_items,
        settings,
        parts: ImportParts::ALL,
        static_data: Some(data),
        perk_pages: &[],
        perk_inventory: None,
    })
}

fn block_items(block: &ItemSetBlock) -> Vec<(&str, i64)> {
    block
        .items
        .iter()
        .map(|i| (i.id.as_str(), i.count))
        .collect()
}

#[test]
fn blitz_build_becomes_an_import_plan() {
    let data = static_data();
    let build = SourcedBuild::from_blitz(&blitz_build());
    assert_eq!(build.origin, BuildOrigin::Blitz);
    assert_eq!(
        build.label,
        "Blitz.gg · Platinum+ · 47,363 games · patch 16.23"
    );
    assert_eq!(build.variant_name().as_deref(), Some("Burst"));
    // Boots in the core path are not repeated as separate boots.
    assert_eq!(build.build.boots, None);

    let plan = plan(&build, &Settings::default(), &data);
    assert!(plan.warnings.is_empty(), "{:?}", plan.warnings);

    // The rune page keeps the LCU perk order: keystone, primary rows 1 to 3,
    // secondary runes, then offense, flex and defense shards.
    let page = plan.rune_page.expect("rune page");
    assert_eq!(page.primary_style_id, 8100);
    assert_eq!(page.sub_style_id, 8000);
    assert_eq!(
        page.selected_perk_ids,
        [8112, 8126, 8137, 8135, 9111, 9104, 5008, 5008, 5001]
    );
    assert!(page.current);

    // Flash goes on F by default.
    assert_eq!(plan.spells, Some((14, 4)));

    let set = plan.item_set.expect("item set");
    let names: Vec<&str> = set.blocks.iter().map(|b| b.kind.as_str()).collect();
    assert_eq!(
        names,
        [
            "Starting items | Start Q W E, max Q > E > W",
            "Core build",
            "Late items",
            "Situational",
            "Consumables"
        ]
    );
    assert_eq!(block_items(&set.blocks[0]), [("1055", 1), ("2003", 2)]);
    assert_eq!(
        block_items(&set.blocks[1]),
        [("3089", 1), ("3006", 1), ("3157", 1)]
    );
    // Core items are not repeated later, and situational items skip late ones.
    assert_eq!(block_items(&set.blocks[2]), [("2526", 1)]);
    assert_eq!(block_items(&set.blocks[3]), [("1058", 1)]);
}

#[test]
fn flash_on_d_swaps_the_spells() {
    let data = static_data();
    let mut b = blitz_build();
    b.summoner_spells = [14, 4];
    let build = SourcedBuild::from_blitz(&b);
    let settings = Settings {
        flash_key: FlashKey::D,
        ..Settings::default()
    };
    assert_eq!(plan(&build, &settings, &data).spells, Some((4, 14)));
    assert_eq!(
        plan(&build, &Settings::default(), &data).spells,
        Some((14, 4))
    );
}

#[test]
fn separate_boots_get_their_own_block() {
    let data = static_data();
    let mut b = blitz_build();
    b.core_items = vec![3089, 3157];
    let build = SourcedBuild::from_blitz(&b);
    assert_eq!(build.build.boots, Some(3006));
    let set = plan(&build, &Settings::default(), &data)
        .item_set
        .expect("item set");
    let names: Vec<&str> = set.blocks.iter().map(|b| b.kind.as_str()).collect();
    assert_eq!(
        names,
        [
            "Starting items | Start Q W E, max Q > E > W",
            "Core build",
            "Boots",
            "Late items",
            "Situational",
            "Consumables"
        ]
    );
    assert_eq!(block_items(&set.blocks[2]), [("3006", 1)]);
}

#[test]
fn skills_and_aram_labels_convert() {
    let build = SourcedBuild::from_blitz(&blitz_build());
    assert_eq!(build.build.skill_max, [Skill::Q, Skill::E, Skill::W]);
    assert_eq!(build.build.skill_order.len(), 18);
    assert_eq!(
        &build.build.skill_order[..6],
        [Skill::Q, Skill::W, Skill::E, Skill::Q, Skill::Q, Skill::R]
    );
    assert_eq!(build.build.games, 47_363);

    let mut aram = blitz_build();
    aram.queue = Queue::Aram;
    aram.role = None;
    aram.rank_floor = "ALL".into();
    aram.games = 1_200;
    assert_eq!(
        SourcedBuild::from_blitz(&aram).label,
        "Blitz.gg · ARAM · 1,200 games · patch 16.23"
    );
}

#[test]
fn invalid_blitz_rune_page_is_not_imported() {
    let data = static_data();
    let mut b = blitz_build();
    // A Precision rune in a Domination primary row.
    b.rune_page.perk_ids[1] = 9111;
    let plan = plan(&SourcedBuild::from_blitz(&b), &Settings::default(), &data);
    assert_eq!(plan.rune_page, None);
    assert!(plan.warnings.iter().any(|w| w.starts_with("Runes skipped")));
}

#[test]
fn static_refs_come_from_data_dragon() {
    let refs = static_refs(&static_data());
    let electrocute = refs.rune_rows.get(8112).expect("keystone");
    assert_eq!((electrocute.tree_id, electrocute.row), (8100, 0));
    let row1 = refs.rune_rows.get(8126).expect("row 1 rune");
    assert_eq!((row1.tree_id, row1.row), (8100, 1));
    assert!(refs.boot_ids.contains(&1001));
    assert!(refs.boot_ids.contains(&3006));
    assert!(!refs.boot_ids.contains(&3089));
    assert_eq!(refs.item_gold.get(&1055), Some(&450));
}

// ------------------------------------------------------------ source order

type Attempt = Result<Option<&'static str>, String>;

/// Runs `first_build` for `source` with scripted answers per origin and
/// returns the result, the notes and the origins tried.
fn run(
    source: BuildSource,
    answer: impl Fn(BuildOrigin) -> Attempt,
) -> (Option<&'static str>, Vec<String>, Vec<BuildOrigin>) {
    let tried = RefCell::new(Vec::new());
    let (found, notes) = block_on(first_build(source_order(source), |origin| {
        tried.borrow_mut().push(origin);
        let result = answer(origin);
        async move { result }
    }));
    (found, notes, tried.into_inner())
}

#[test]
fn overrides_always_come_first() {
    for source in [
        BuildSource::Blitz,
        BuildSource::LocalStats,
        BuildSource::OverridesOnly,
    ] {
        assert_eq!(source_order(source)[0], BuildOrigin::Override);
        let (found, notes, tried) = run(source, |origin| match origin {
            BuildOrigin::Override => Ok(Some("override")),
            _ => Ok(Some("other")),
        });
        assert_eq!(found, Some("override"));
        assert!(notes.is_empty());
        assert_eq!(tried, [BuildOrigin::Override]);
    }
}

#[test]
fn blitz_errors_fall_back_to_local_stats() {
    let (found, notes, tried) = run(BuildSource::Blitz, |origin| match origin {
        BuildOrigin::Override => Ok(None),
        BuildOrigin::Blitz => Err("HTTP 503".into()),
        BuildOrigin::LocalStats => Ok(Some("local")),
    });
    assert_eq!(found, Some("local"));
    assert_eq!(notes, ["Blitz.gg is unavailable: HTTP 503."]);
    assert_eq!(
        tried,
        [
            BuildOrigin::Override,
            BuildOrigin::Blitz,
            BuildOrigin::LocalStats
        ]
    );

    // Empty Blitz.gg data falls back too.
    let (found, notes, _) = run(BuildSource::Blitz, |origin| match origin {
        BuildOrigin::LocalStats => Ok(Some("local")),
        _ => Ok(None),
    });
    assert_eq!(found, Some("local"));
    assert_eq!(notes, ["Blitz.gg: no build for this pick."]);
}

#[test]
fn blitz_hit_skips_local_stats() {
    let (found, notes, tried) = run(BuildSource::Blitz, |origin| match origin {
        BuildOrigin::Blitz => Ok(Some("blitz")),
        BuildOrigin::LocalStats => panic!("local stats must not be read"),
        BuildOrigin::Override => Ok(None),
    });
    assert_eq!(found, Some("blitz"));
    assert!(notes.is_empty());
    assert_eq!(tried, [BuildOrigin::Override, BuildOrigin::Blitz]);
}

#[test]
fn other_sources_never_ask_blitz() {
    let (found, _, tried) = run(BuildSource::LocalStats, |origin| match origin {
        BuildOrigin::Blitz => panic!("Blitz.gg must not be asked"),
        BuildOrigin::LocalStats => Ok(Some("local")),
        BuildOrigin::Override => Ok(None),
    });
    assert_eq!(found, Some("local"));
    assert_eq!(tried, [BuildOrigin::Override, BuildOrigin::LocalStats]);

    let (found, notes, tried) = run(BuildSource::OverridesOnly, |_| Ok(None));
    assert_eq!(found, None);
    assert!(notes.is_empty());
    assert_eq!(tried, [BuildOrigin::Override]);
}

// ------------------------------------------------------------ live

/// Live check against Data Dragon and Blitz.gg. Run by hand only:
/// `cargo test -p rl-engine --test blitz -- --ignored --nocapture`.
/// Makes a few Data Dragon requests and up to four Blitz.gg requests.
#[tokio::test]
#[ignore = "needs network"]
async fn live_blitz_builds_plan_cleanly() {
    let dir = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("rl-engine-live-ddragon");
    let dd = rl_engine::ddragon::DataDragon::new(dir, "en_US".into()).expect("data dragon");
    let version = dd.latest_version().await.expect("version");
    let data = dd.load(&version).await.expect("static data");
    let refs = static_refs(&data);
    let client = rl_engine::blitz::BlitzClient::new().expect("client");

    let ranked = rl_engine::blitz::BuildKey::new(
        103,
        Some(BlitzRole::Middle),
        Queue::RankedSolo,
        rl_engine::blitz::BuildTier::Standard,
    );
    let aram = rl_engine::blitz::BuildKey::new(
        81,
        None,
        Queue::Aram,
        rl_engine::blitz::BuildTier::Standard,
    );
    for key in [ranked, aram] {
        let variants = client.build_variants(key, &refs).await.expect("variants");
        assert!(!variants.is_empty(), "{key:?} has variants");
        for variant in &variants {
            let build = SourcedBuild::from_blitz(variant);
            println!("{key:?}: {} [{:?}]", build.label, build.name_tags);
            let (map_id, mode) = match key.queue {
                Queue::Aram => (12, "ARAM"),
                _ => (11, "CLASSIC"),
            };
            let plan = plan_on(&build, &Settings::default(), &data, map_id, mode);
            assert!(plan.warnings.is_empty(), "{:?}", plan.warnings);
            assert!(plan.rune_page.is_some());
            assert!(plan.spells.is_some());
            let set = plan.item_set.expect("item set");
            let names: Vec<&str> = set.blocks.iter().map(|b| b.kind.as_str()).collect();
            println!("  blocks {names:?}");
        }
    }
}

/// A pro game's purchase path opens with a starter, Health Potions and a
/// ward. The row and the import must show the completed items and boots,
/// not the potions (seen on Rell support, where both row icons were
/// potions).
#[test]
fn pro_build_splits_starting_and_core_items() {
    let data = static_data();
    let path = [1055, 2003, 3340, 1001, 1058, 3089, 3006, 2003, 1058, 3157];
    let (starting, core) = pro_items(&path, Some(&data));
    assert_eq!(starting, [1055, 2003]);
    assert_eq!(core, [3089, 3006, 3157]);
    // Doran's Blade and one potion use the 500 starting gold; a second
    // potion was bought on a back.
    let (starting, _) = pro_items(&[1055, 2003, 2003, 1058, 3089], Some(&data));
    assert_eq!(starting, [1055, 2003]);
    // Final items are not a purchase order: no starting items from them.
    let m = ProMatch {
        player: "Player One".into(),
        team: String::new(),
        region: "EUW1".into(),
        timestamp_ms: 0,
        duration_secs: 1800,
        win: true,
        kills: 1,
        deaths: 1,
        assists: 1,
        champion_id: 103,
        opponent_id: 7,
        lane: "MIDDLE".into(),
        items: vec![1055, 3089, 3157, 3340],
        runes: Vec::new(),
        primary_tree: 0,
        secondary_tree: 0,
        spells: Vec::new(),
        build_path: Vec::new(),
        skill_order: Vec::new(),
    };
    let b = SourcedBuild::from_pro(&m, [0; 3], Some(&data)).build;
    assert!(b.starting_items.is_empty());
    assert_eq!(b.core_items, [3089, 3157]);
    // Without static data the purchases are listed once each.
    let (starting, core) = pro_items(&[2003, 2003, 3089], None);
    assert!(starting.is_empty());
    assert_eq!(core, [2003, 3089]);
    // A path with no completed item keeps its purchases.
    let (_, core) = pro_items(&[1055, 2003, 1058, 1058], Some(&data));
    assert_eq!(core, [1055, 2003, 1058]);
}
