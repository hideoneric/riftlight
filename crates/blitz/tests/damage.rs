//! `BlitzClient::champion_damage` against a local mock of the data API.

mod common;

use common::{BUILD_EMPTY, MockApi};
use rl_blitz::{BlitzClient, Queue, Role};

const DAMAGE_RANKED: &str = include_str!("fixtures/damage_ranked.json");

#[tokio::test]
async fn reads_damage_split_and_previous_win_rate() {
    let api = MockApi::start(("200 OK", BUILD_EMPTY), ("200 OK", DAMAGE_RANKED), 0).await;
    let client = BlitzClient::with_base_url(&api.base_url).expect("client");
    let rows = client.champion_damage(Queue::RankedSolo).await.expect("ok");
    assert_eq!(rows.len(), 3);

    let ahri = &rows[0];
    assert_eq!((ahri.champion_id, ahri.role, ahri.games), (103, None, 4000));
    assert_eq!(ahri.previous_win_rate, Some(0.505));
    let damage = ahri.damage.expect("damage");
    assert!((damage.magic - 0.8).abs() < 1e-9);
    assert!((damage.physical - 0.1).abs() < 1e-9);
    assert!((damage.true_damage - 0.1).abs() < 1e-9);

    // Zero totals and a patch without games give no values.
    assert_eq!(rows[1].role, Some(Role::Bottom));
    assert_eq!(rows[1].damage, None);
    assert_eq!(rows[1].previous_win_rate, None);
    // Values of the wrong type are skipped, not fatal.
    assert_eq!(rows[2].damage, None);

    // Cached: a second call makes no request.
    let _ = client.champion_damage(Queue::RankedSolo).await.expect("ok");
    let lines = api.lines("champion_postmatch_stats");
    assert_eq!(lines.len(), 1);
    assert!(lines[0].contains("columns=champion_id%2Cindividual_position%2Cgames%2Cwin_rate%2Cpostmatch_damage%2Cprevious_patch_stats"));
}
