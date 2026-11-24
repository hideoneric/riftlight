//! Stats tables and tier lists against a local fake API with synthetic
//! fixtures.

mod common;

use common::*;
use rl_blitz::{
    BlitzClient, MetaQuery, MetaRows, MetaTable, RankFilter, Role, StatsRegion,
    meta::MASTERY_LEVELS,
};

const OK: &str = "200 OK";

async fn api() -> MockApi {
    MockApi::start_routes(
        vec![
            ("queue_id=HOWLING_ABYSS_ARAM", (OK, META_ARAM)),
            ("mastery_stats", (OK, META_MASTERY)),
            ("/champion_postmatch_stats", (OK, META_RANKED)),
            ("/champion_synergies_stats", (OK, META_SYNERGIES)),
            ("/arena_champions", (OK, META_ARENA)),
            ("/arena_trios", (OK, META_TRIOS)),
            ("/aram_mayhem_champions", (OK, META_MAYHEM)),
            ("/champion_cms_tierlist", (OK, META_CLASSIC)),
        ],
        0,
    )
    .await
}

fn query(table: MetaTable) -> MetaQuery {
    MetaQuery::new(table, RankFilter::DiamondPlus, StatsRegion::Kr)
}

#[tokio::test]
async fn ranked_keeps_main_roles_and_sends_the_filters() {
    let api = api().await;
    let client = BlitzClient::with_base_url(&api.base_url).expect("client");
    let stats = client
        .meta_stats(query(MetaTable::Ranked))
        .await
        .expect("ok");
    assert_eq!(stats.patch.as_deref(), Some("16.23"));
    let MetaRows::Champions(rows) = &stats.rows else {
        panic!("champion rows");
    };
    // The ALL row and the 2% top lane row are left out.
    assert_eq!(rows.len(), 2);
    let ahri = &rows[0];
    assert_eq!((ahri.champion_id, ahri.role), (103, Some(Role::Middle)));
    assert_eq!(ahri.tier, Some(1));
    assert_eq!(ahri.previous_win_rate, Some(0.515));
    assert_eq!(ahri.lane_win_rate, Some(0.51));
    assert_eq!(ahri.games, 20_000);
    let lee = &rows[1];
    assert_eq!((lee.tier, lee.games), (Some(4), 9000));
    assert_eq!((lee.previous_win_rate, lee.lane_win_rate), (None, None));

    let line = &api.lines("champion_postmatch_stats")[0];
    assert!(line.contains("queue_id=RANKED_SOLO_5X5"), "{line}");
    assert!(line.contains("tier=DIAMOND%2B"), "{line}");
    assert!(line.contains("region=KR"), "{line}");
    assert!(line.contains("previous_patch_stats"), "{line}");

    // Cached per query.
    client
        .meta_stats(query(MetaTable::Ranked))
        .await
        .expect("ok");
    assert_eq!(api.lines("champion_postmatch_stats").len(), 1);
}

#[tokio::test]
async fn aram_keeps_combined_rows_without_a_rank() {
    let api = api().await;
    let client = BlitzClient::with_base_url(&api.base_url).expect("client");
    let stats = client.meta_stats(query(MetaTable::Aram)).await.expect("ok");
    let MetaRows::Champions(rows) = &stats.rows else {
        panic!("champion rows");
    };
    assert_eq!(rows.len(), 2);
    assert!(rows.iter().all(|r| r.role.is_none()));
    let line = &api.lines("champion_postmatch_stats")[0];
    assert!(!line.contains("tier="), "{line}");
    assert!(line.contains("region=KR"), "{line}");
}

#[tokio::test]
async fn mastery_needs_both_ends_of_the_scale() {
    let api = api().await;
    let client = BlitzClient::with_base_url(&api.base_url).expect("client");
    let stats = client
        .meta_stats(query(MetaTable::Mastery))
        .await
        .expect("ok");
    let MetaRows::Mastery(rows) = &stats.rows else {
        panic!("mastery rows");
    };
    assert_eq!(
        rows.len(),
        1,
        "small role, no stats and no 100+ are left out"
    );
    let row = &rows[0];
    assert_eq!(row.champion_id, 246);
    assert_eq!(row.win_rates.len(), MASTERY_LEVELS.len());
    assert_eq!(row.win_rates[0], Some(0.47));
    let improvement = row.improvement().expect("improvement");
    assert!((improvement - 0.069).abs() < 1e-9);
}

#[tokio::test]
async fn synergies_send_both_roles() {
    let api = api().await;
    let client = BlitzClient::with_base_url(&api.base_url).expect("client");
    let table = MetaTable::Synergies {
        role: Role::Bottom,
        ally: Role::Utility,
    };
    let stats = client.meta_stats(query(table)).await.expect("ok");
    let MetaRows::Synergies(rows) = &stats.rows else {
        panic!("synergy rows");
    };
    assert_eq!(rows.len(), 2);
    assert_eq!((rows[0].champion_id, rows[0].ally_id), (498, 53));
    assert_eq!(rows[0].ally_role, Some(Role::Utility));
    assert_eq!((rows[1].tier, rows[1].games), (Some(3), 2600));
    let line = &api.lines("champion_synergies_stats")[0];
    assert!(line.contains("individual_position=BOT"), "{line}");
    assert!(line.contains("ally_individual_position=SUPPORT"), "{line}");
}

#[tokio::test]
async fn arena_tables_read_singles_and_trios_without_filters() {
    let api = api().await;
    let client = BlitzClient::with_base_url(&api.base_url).expect("client");
    let stats = client
        .meta_stats(query(MetaTable::Arena))
        .await
        .expect("ok");
    let MetaRows::Arena(rows) = &stats.rows else {
        panic!("arena rows");
    };
    assert_eq!(rows.len(), 1, "a row without a champion is skipped");
    assert_eq!(rows[0].champion_ids, vec![35]);
    assert_eq!((rows[0].tier, rows[0].games), (Some(2), 19_897));
    assert!(!api.lines("arena_champions")[0].contains('?'));

    let stats = client
        .meta_stats(query(MetaTable::ArenaTrios))
        .await
        .expect("ok");
    let MetaRows::Arena(rows) = &stats.rows else {
        panic!("arena rows");
    };
    assert_eq!(rows[0].champion_ids, vec![11, 44, 350]);
    assert_eq!(rows[0].top2, 0.52);
}

#[tokio::test]
async fn tier_only_tables() {
    let api = api().await;
    let client = BlitzClient::with_base_url(&api.base_url).expect("client");
    let stats = client
        .meta_stats(query(MetaTable::AramMayhem))
        .await
        .expect("ok");
    let MetaRows::Tiers(rows) = &stats.rows else {
        panic!("tier rows");
    };
    assert_eq!(rows.len(), 2);
    assert_eq!((rows[0].champion_id, rows[0].tier), (24, Some(3)));
    assert_eq!(rows[1].tier, None);

    let stats = client
        .meta_stats(query(MetaTable::Classic))
        .await
        .expect("ok");
    let MetaRows::Tiers(rows) = &stats.rows else {
        panic!("tier rows");
    };
    assert_eq!(rows.len(), 2, "one row per role");
    assert!(rows.iter().all(|r| r.champion_id == 50), "classic ids map");
    assert_eq!(rows[1].role, Some(Role::Utility));
    assert!(api.lines("champion_cms_tierlist")[0].contains("queue_id=CLASSIC_5x5"));
}

#[tokio::test]
async fn api_errors_are_errors() {
    let api = MockApi::start_routes(
        vec![("/arena_trios", ("400 Bad Request", ERROR_FILTERS))],
        0,
    )
    .await;
    let client = BlitzClient::with_base_url(&api.base_url).expect("client");
    assert!(
        client
            .meta_stats(query(MetaTable::ArenaTrios))
            .await
            .is_err()
    );
}
