//! Live check against the real API. Run by hand only:
//! `cargo test -p rl-blitz -- --ignored --nocapture`.
//! Makes two data API requests and three Data Dragon requests.

use std::collections::HashSet;

use rl_blitz::{BlitzClient, Queue, Role, RuneRows, StaticRefs, validate_rune_page};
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

/// Rune rows and boots from the latest Data Dragon version.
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
    let boot_ids: HashSet<i64> = items["data"]
        .as_object()
        .expect("items")
        .iter()
        .filter(|(_, item)| {
            item["tags"]
                .as_array()
                .is_some_and(|tags| tags.iter().any(|t| t == "Boots"))
        })
        .filter_map(|(id, _)| id.parse().ok())
        .collect();
    StaticRefs {
        rune_rows,
        boot_ids,
    }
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
    println!("{build:#?}");
    validate_rune_page(&build.rune_page, &refs.rune_rows).expect("valid page");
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
    println!(
        "{:?} {:?} spells {:?} core {:?} late {:?}",
        build.name_tags, build.rune_page, build.summoner_spells, build.core_items, build.late_items
    );
    validate_rune_page(&build.rune_page, &refs.rune_rows).expect("valid page");
}
