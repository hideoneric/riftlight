//! Damage shares and benchmarks from synthetic `champion_postmatch_stats` rows.

mod common;

use common::MockApi;
use rl_blitz::{BlitzClient, DamageShare, Queue, damage_by_champion};

const DAMAGE: &str = r#"{"data": [
  {"champion_id": 1, "individual_position": "MIDDLE", "games": 1, "postmatch_damage": {"physical_damage_dealt_to_champions": 100, "magic_damage_dealt_to_champions": 300, "true_damage_dealt_to_champions": 0}},
  {"champion_id": 1, "individual_position": "UTILITY", "games": 3, "postmatch_damage": {"physical_damage_dealt_to_champions": 100, "magic_damage_dealt_to_champions": 100, "true_damage_dealt_to_champions": 0}},
  {"champion_id": 2, "individual_position": "TOP", "postmatch_damage": {"physical_damage_dealt_to_champions": 900, "magic_damage_dealt_to_champions": 0, "true_damage_dealt_to_champions": 100}},
  {"champion_id": 2, "individual_position": "ALL", "postmatch_damage": {"physical_damage_dealt_to_champions": "600", "magic_damage_dealt_to_champions": 200, "true_damage_dealt_to_champions": 200}},
  {"champion_id": 3, "individual_position": "ALL", "postmatch_damage": null},
  {"champion_id": 4, "individual_position": "ALL", "postmatch_damage": {"physical_damage_dealt_to_champions": 0, "magic_damage_dealt_to_champions": 0, "true_damage_dealt_to_champions": 0}}
]}"#;

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

#[tokio::test]
async fn damage_share_prefers_all_row_and_weights_roles() {
    let api = MockApi::start(("200 OK", "{}"), ("200 OK", DAMAGE), 0).await;
    let client = BlitzClient::with_base_url(&api.base_url).unwrap();
    let rows = client.champion_damage(Queue::RankedSolo).await.unwrap();
    let damage = damage_by_champion(&rows);

    // Champion 1 has no ALL row: its role shares (25% and 50% physical)
    // are weighted by games (1 and 3).
    let one = damage[&1];
    assert!(close(one.physical, 0.4375) && close(one.magic, 0.5625) && close(one.true_damage, 0.0));
    // Champion 2's ALL row wins over its role row.
    let two = damage[&2];
    assert!(close(two.physical, 0.6) && close(two.magic, 0.2) && close(two.true_damage, 0.2));
    // Missing or empty damage gives no entry.
    assert!(!damage.contains_key(&3));
    assert!(!damage.contains_key(&4));

    let line = &api.lines("/champion_postmatch_stats")[0];
    assert!(line.contains("postmatch_damage"));
    assert!(line.contains("queue_id=RANKED_SOLO_5X5"));
}

#[test]
fn average_of_splits() {
    let a = DamageShare::from_totals(1.0, 0.0, 0.0).unwrap();
    let b = DamageShare::from_totals(0.0, 1.0, 0.0).unwrap();
    let avg = DamageShare::average(&[a, b]).unwrap();
    assert!(close(avg.physical, 0.5) && close(avg.magic, 0.5));
    assert_eq!(DamageShare::average(&[]), None);
    assert_eq!(DamageShare::from_totals(0.0, 0.0, 0.0), None);
}

const BENCHMARKS: &str = r#"{"data": [
  {"champion_id": 7, "individual_position": "MIDDLE", "games": 10, "postmatch_stats": {"total_minions_killed": 2000, "gold_earned": 120000, "champ_experience": 150000, "time_played": 12000, "kills": 60, "deaths": 40, "assists": 60, "kill_participation": 5.5}},
  {"champion_id": 7, "individual_position": "ALL", "games": 0, "postmatch_stats": {"time_played": 100}},
  {"champion_id": 8, "individual_position": "TOP", "games": 3, "postmatch_stats": null}
]}"#;

#[tokio::test]
async fn benchmarks_are_per_minute_averages() {
    let api = MockApi::start(("200 OK", "{}"), ("200 OK", BENCHMARKS), 0).await;
    let client = BlitzClient::with_base_url(&api.base_url).unwrap();
    let rows = client
        .champion_benchmarks(Queue::RankedSolo, "DIAMOND+")
        .await
        .unwrap();
    assert_eq!(rows.len(), 1, "rows without games or stats are dropped");
    let b = rows[0];
    assert_eq!(b.champion_id, 7);
    assert_eq!(b.role, Some(rl_blitz::Role::Middle));
    // 200 minutes of play.
    assert!(close(b.cs_per_min, 10.0));
    assert!(close(b.gold_per_min, 600.0));
    assert!(close(b.xp_per_min, 750.0));
    assert!(close(b.kda, 3.0));
    assert!(close(b.kill_participation.unwrap(), 0.55));
    assert!(api.lines("/champion_postmatch_stats")[0].contains("tier=DIAMOND%2B"));
}
