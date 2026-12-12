//! A champion's Arena page against a local fake API with a synthetic
//! fixture.

mod common;

use common::*;
use rl_blitz::BlitzClient;

#[tokio::test]
async fn arena_champion_reads_items_augments_and_teammates() {
    let api = MockApi::start_routes(vec![("/arena_champion", ("200 OK", ARENA_CHAMPION))], 0).await;
    let client = BlitzClient::with_base_url(&api.base_url).expect("client");
    let page = client
        .arena_champion(50)
        .await
        .expect("ok")
        .expect("champion row");
    assert_eq!(page.patch, "16.24");
    assert_eq!((page.games, page.tier), (5000, Some(2)));
    // Most picked first; the entry with a bad id is dropped.
    let ids = |picks: &[rl_blitz::ArenaPick]| picks.iter().map(|p| p.id).collect::<Vec<_>>();
    assert_eq!(ids(&page.augments), [1001, 1002]);
    assert_eq!(ids(&page.items), [3006, 3089, 443054]);
    assert_eq!(ids(&page.teammates), [89, 25]);
    let partner = &page.teammates[0];
    assert_eq!((partner.games, partner.tier), (120, Some(1)));
    assert!((partner.top1 - 0.25).abs() < 1e-9);
    assert!((partner.avg_place - 2.9).abs() < 1e-9);
    // The skill order with the most games.
    assert_eq!(page.skill_order, [3, 1, 2, 3, 3, 4]);
    assert!(api.lines("arena_champion")[0].contains("champion_id=50"));
}

#[tokio::test]
async fn arena_champion_without_rows_is_none() {
    let api =
        MockApi::start_routes(vec![("/arena_champion", ("200 OK", r#"{"data":[]}"#))], 0).await;
    let client = BlitzClient::with_base_url(&api.base_url).expect("client");
    assert_eq!(client.arena_champion(50).await.expect("ok"), None);
}
