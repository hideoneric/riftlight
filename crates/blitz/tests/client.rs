//! `BlitzClient` against a local mock of the data API serving synthetic
//! fixtures.

mod common;

use std::sync::Arc;
use std::time::Duration;

use common::{
    BUILD_EDGE, BUILD_EMPTY, BUILD_RANKED, BUILD_VARIANTS_ORDER, ERROR_FILTERS, MockApi,
    STATS_RANKED, refs,
};
use rl_blitz::{BlitzClient, BuildKey, BuildTier, Error, Queue, Role};

const OK: &str = "200 OK";

#[tokio::test]
async fn fetches_and_decodes_a_ranked_build() {
    let api = MockApi::start((OK, BUILD_RANKED), (OK, STATS_RANKED), 0).await;
    let client = BlitzClient::with_base_url(&api.base_url).expect("client");
    let build = client
        .build(103, Role::Middle, Queue::RankedSolo, &refs())
        .await
        .expect("ok")
        .expect("some");

    // The most played variant, ranked with the 103 MIDDLE prior
    // (1% of 100000 games, 52% win rate).
    assert_eq!(build.name_tags, ["AP"]);
    assert_eq!(build.rune_page.primary_style, 8100);
    assert_eq!(build.rune_page.sub_style, 8300);
    assert_eq!(build.summoner_spells, [4, 12]);
    assert_eq!(build.core_items, vec![6655, 3020, 4645]);

    let builds = api.lines("champion_builds_tags");
    assert_eq!(
        builds,
        [
            "GET /api/v1/query_objects/prod/lol/champion_builds_tags?champion_id=103&queue_id=RANKED_SOLO_5X5&build_tier=Standard&individual_position=MID HTTP/1.1"
        ]
    );
    let stats = api.lines("champion_postmatch_stats");
    assert_eq!(stats.len(), 1);
    assert!(
        stats[0].contains(
            "queue_id=RANKED_SOLO_5X5&tier=EMERALD%2B&region=WORLD&columns=champion_id%2C"
        )
    );
    for (_, agent) in api.requests.lock().unwrap().iter() {
        assert_eq!(
            agent,
            &format!(
                "Riftlight/{} (+League companion)",
                env!("CARGO_PKG_VERSION")
            )
        );
    }
}

#[tokio::test]
async fn returns_all_variants_in_best_order() {
    let api = MockApi::start((OK, BUILD_RANKED), (OK, STATS_RANKED), 0).await;
    let client = BlitzClient::with_base_url(&api.base_url).expect("client");
    let key = BuildKey::new(103, Some(Role::Middle), Queue::RankedSolo, BuildTier::Pro);
    let builds = client.build_variants(key, &refs()).await.expect("ok");
    let tags: Vec<_> = builds.iter().map(|b| b.name_tags.join(" / ")).collect();
    assert_eq!(tags, ["AP", "AP / Burst"]);
    assert!(api.lines("champion_builds_tags")[0].contains("build_tier=Pro"));
}

/// The game and win counts of Ezreal's ARAM variants on blitz.gg (patch
/// 16.23): Bruiser 6060/3105, AD 3807/1959. The site lists AD first.
#[tokio::test]
async fn variants_follow_the_smoothed_ranking_not_games() {
    let api = MockApi::start((OK, BUILD_VARIANTS_ORDER), (OK, STATS_RANKED), 0).await;
    let client = BlitzClient::with_base_url(&api.base_url).expect("client");
    // Prior from the 103 ALL row: k = 1000, p = 0.515. AD scores 0.5147,
    // Bruiser 0.5127.
    let key = BuildKey::new(103, None, Queue::Aram, BuildTier::Standard);
    let builds = client.build_variants(key, &refs()).await.expect("ok");
    let tags: Vec<_> = builds.iter().map(|b| b.name_tags.join(" / ")).collect();
    assert_eq!(tags, ["AD", "Bruiser"]);

    let build = client
        .aram_build(103, &refs())
        .await
        .expect("ok")
        .expect("some");
    assert_eq!(build.name_tags, ["AD"]);
    assert_eq!(build.summoner_spells, [4, 7]);
    assert_eq!(build.rune_page.perk_ids[..4], [8008, 9111, 9105, 8017]);
}

#[tokio::test]
async fn aram_query_has_no_role_or_tier() {
    let api = MockApi::start((OK, BUILD_RANKED), (OK, STATS_RANKED), 0).await;
    let client = BlitzClient::with_base_url(&api.base_url).expect("client");
    let build = client
        .aram_build(103, &refs())
        .await
        .expect("ok")
        .expect("some");
    assert_eq!(build.role, None);
    assert_eq!(build.queue, Queue::Aram);
    assert_eq!(
        api.lines("champion_builds_tags"),
        [
            "GET /api/v1/query_objects/prod/lol/champion_builds_tags?champion_id=103&queue_id=HOWLING_ABYSS_ARAM HTTP/1.1"
        ]
    );
    let stats = api.lines("champion_postmatch_stats");
    assert!(
        stats[0].contains("queue_id=HOWLING_ABYSS_ARAM&region=WORLD"),
        "no rank filter: {stats:?}"
    );
}

#[tokio::test]
async fn caches_for_the_ttl() {
    let api = MockApi::start((OK, BUILD_RANKED), (OK, STATS_RANKED), 0).await;
    let client = BlitzClient::with_base_url(&api.base_url).expect("client");
    for _ in 0..3 {
        client
            .build(103, Role::Middle, Queue::RankedSolo, &refs())
            .await
            .expect("ok");
    }
    client.most_popular_role(103).await.expect("ok");
    assert_eq!(api.lines("champion_builds_tags").len(), 1);
    assert_eq!(api.lines("champion_postmatch_stats").len(), 1);

    // Another role is another key.
    client
        .build(103, Role::Top, Queue::RankedSolo, &refs())
        .await
        .expect("ok");
    assert_eq!(api.lines("champion_builds_tags").len(), 2);

    // With a zero TTL every call goes to the network.
    let uncached = BlitzClient::with_options(&api.base_url, Duration::ZERO).expect("client");
    for _ in 0..2 {
        uncached
            .build(103, Role::Middle, Queue::RankedSolo, &refs())
            .await
            .expect("ok");
    }
    assert_eq!(api.lines("champion_builds_tags").len(), 4);
}

#[tokio::test]
async fn concurrent_requests_share_one_fetch() {
    let api = MockApi::start((OK, BUILD_RANKED), (OK, STATS_RANKED), 150).await;
    let client = BlitzClient::with_base_url(&api.base_url).expect("client");
    let refs = Arc::new(refs());
    let tasks: Vec<_> = (0..5)
        .map(|_| {
            let (client, refs) = (client.clone(), refs.clone());
            tokio::spawn(async move {
                client
                    .build(103, Role::Middle, Queue::RankedSolo, &refs)
                    .await
            })
        })
        .collect();
    for task in tasks {
        assert!(matches!(task.await.expect("join"), Ok(Some(_))));
    }
    assert_eq!(api.lines("champion_builds_tags").len(), 1);
    assert_eq!(api.lines("champion_postmatch_stats").len(), 1);
}

#[tokio::test]
async fn empty_data_is_none() {
    let api = MockApi::start((OK, BUILD_EMPTY), (OK, STATS_RANKED), 0).await;
    let client = BlitzClient::with_base_url(&api.base_url).expect("client");
    let build = client
        .build(103, Role::Bottom, Queue::RankedSolo, &refs())
        .await
        .expect("ok");
    assert!(build.is_none());
    // No stats request is needed when there is nothing to rank.
    assert!(api.lines("champion_postmatch_stats").is_empty());
}

#[tokio::test]
async fn missing_data_field_is_an_error() {
    let api = MockApi::start((OK, "{\"meta\":{}}"), (OK, STATS_RANKED), 0).await;
    let client = BlitzClient::with_base_url(&api.base_url).expect("client");
    let err = client
        .build(103, Role::Middle, Queue::RankedSolo, &refs())
        .await
        .unwrap_err();
    assert!(matches!(err, Error::Api { .. }), "{err}");
}

#[tokio::test]
async fn http_error_carries_the_api_message() {
    let api = MockApi::start(("400 Bad Request", ERROR_FILTERS), (OK, STATS_RANKED), 0).await;
    let client = BlitzClient::with_base_url(&api.base_url).expect("client");
    let err = client
        .build(103, Role::Middle, Queue::RankedSolo, &refs())
        .await
        .unwrap_err();
    match err {
        Error::Status {
            status, message, ..
        } => {
            assert_eq!(status, 400);
            assert!(
                message.starts_with("invalid_filter_combination"),
                "{message}"
            );
        }
        other => panic!("unexpected {other}"),
    }
    // Errors are not cached.
    let _ = client
        .build(103, Role::Middle, Queue::RankedSolo, &refs())
        .await;
    assert_eq!(api.lines("champion_builds_tags").len(), 2);
}

#[tokio::test]
async fn invalid_json_is_a_parse_error() {
    let api = MockApi::start((OK, "<html>"), (OK, STATS_RANKED), 0).await;
    let client = BlitzClient::with_base_url(&api.base_url).expect("client");
    let err = client
        .build(103, Role::Middle, Queue::RankedSolo, &refs())
        .await
        .unwrap_err();
    assert!(matches!(err, Error::Parse { .. }), "{err}");
}

#[tokio::test]
async fn ranked_key_without_role_is_rejected_locally() {
    let api = MockApi::start((OK, BUILD_RANKED), (OK, STATS_RANKED), 0).await;
    let client = BlitzClient::with_base_url(&api.base_url).expect("client");
    let key = BuildKey::new(103, None, Queue::RankedSolo, BuildTier::Standard);
    let err = client.build_variants(key, &refs()).await.unwrap_err();
    assert!(matches!(err, Error::MissingRole(Queue::RankedSolo)));
    assert!(api.requests.lock().unwrap().is_empty());
}

#[tokio::test]
async fn skips_variants_that_fail_to_decode() {
    let api = MockApi::start((OK, BUILD_EDGE), (OK, STATS_RANKED), 0).await;
    let client = BlitzClient::with_base_url(&api.base_url).expect("client");
    let key = BuildKey::new(
        222,
        Some(Role::Bottom),
        Queue::RankedSolo,
        BuildTier::Standard,
    );
    let builds = client.build_variants(key, &refs()).await.expect("ok");
    assert_eq!(builds.len(), 1);
    assert_eq!(builds[0].games, 900);
}

#[tokio::test]
async fn build_works_without_stats() {
    let api = MockApi::start((OK, BUILD_RANKED), ("500 Internal Server Error", "{}"), 0).await;
    let client = BlitzClient::with_base_url(&api.base_url).expect("client");
    let build = client
        .build(103, Role::Middle, Queue::RankedSolo, &refs())
        .await
        .expect("ok")
        .expect("some");
    // Default prior (500 games at 50%).
    assert_eq!(build.rune_page.perk_ids[0], 8112);
}

#[tokio::test]
async fn failed_stats_are_not_refetched_on_every_build() {
    let api = MockApi::start((OK, BUILD_RANKED), ("503 Service Unavailable", "{}"), 0).await;
    let client = BlitzClient::with_base_url(&api.base_url).expect("client");
    for _ in 0..3 {
        let build = client
            .build(103, Role::Middle, Queue::RankedSolo, &refs())
            .await
            .expect("ok")
            .expect("some");
        // Default prior (500 games at 50%).
        assert_eq!(build.rune_page.perk_ids[0], 8112);
    }
    let err = client.most_popular_role(103).await.unwrap_err();
    assert!(matches!(err, Error::Status { status: 503, .. }), "{err}");
    assert_eq!(api.lines("champion_builds_tags").len(), 1);
    assert_eq!(api.lines("champion_postmatch_stats").len(), 1);

    // Another queue is another key.
    client.aram_build(103, &refs()).await.expect("ok");
    assert_eq!(api.lines("champion_postmatch_stats").len(), 2);

    // With a zero TTL the backoff is zero too.
    let uncached = BlitzClient::with_options(&api.base_url, Duration::ZERO).expect("client");
    for _ in 0..2 {
        let _ = uncached.champion_stats(Queue::RankedSolo).await;
    }
    assert_eq!(api.lines("champion_postmatch_stats").len(), 4);
}

#[tokio::test]
async fn concurrent_requests_share_one_failed_fetch() {
    let api = MockApi::start(
        ("500 Internal Server Error", "{}"),
        ("500 Internal Server Error", "{}"),
        150,
    )
    .await;
    let client = BlitzClient::with_base_url(&api.base_url).expect("client");
    let refs = Arc::new(refs());
    let builds: Vec<_> = (0..5)
        .map(|_| {
            let (client, refs) = (client.clone(), refs.clone());
            tokio::spawn(async move {
                client
                    .build(103, Role::Middle, Queue::RankedSolo, &refs)
                    .await
            })
        })
        .collect();
    let stats: Vec<_> = (0..5)
        .map(|_| {
            let client = client.clone();
            tokio::spawn(async move { client.champion_stats(Queue::Aram).await })
        })
        .collect();
    for task in builds {
        let err = task.await.expect("join").unwrap_err();
        assert!(matches!(err, Error::Status { status: 500, .. }), "{err}");
    }
    for task in stats {
        let err = task.await.expect("join").unwrap_err();
        assert!(matches!(err, Error::Status { status: 500, .. }), "{err}");
    }
    assert_eq!(api.lines("champion_builds_tags").len(), 1);
    assert_eq!(api.lines("champion_postmatch_stats").len(), 1);

    // A failed build is retried by the next call.
    let _ = client
        .build(103, Role::Middle, Queue::RankedSolo, &refs)
        .await;
    assert_eq!(api.lines("champion_builds_tags").len(), 2);
}

#[tokio::test]
async fn stats_most_popular_role_and_tier_list() {
    let api = MockApi::start((OK, BUILD_RANKED), (OK, STATS_RANKED), 0).await;
    let client = BlitzClient::with_base_url(&api.base_url).expect("client");
    assert_eq!(
        client.most_popular_role(103).await.expect("ok"),
        Some(Role::Middle)
    );
    // No flag in the data: falls back to most games.
    assert_eq!(
        client.most_popular_role(64).await.expect("ok"),
        Some(Role::Jungle)
    );
    assert_eq!(client.most_popular_role(1).await.expect("ok"), None);

    let ahri = client
        .champion_role_stats(103, Queue::RankedSolo)
        .await
        .expect("ok");
    assert_eq!(ahri.len(), 3);
    let mid = ahri.iter().find(|s| s.role == Some(Role::Middle)).unwrap();
    assert_eq!(mid.tier, Some(1));
    assert_eq!(mid.games, 22_000);
    assert_eq!(mid.total_games, 100_000);
    assert_eq!(mid.strong_against, vec![1, 2, 3]);
    assert_eq!(mid.weak_against, vec![4, 5]);
    assert!(ahri.iter().any(|s| s.role.is_none()), "ALL row");

    let all = client.champion_stats(Queue::RankedSolo).await.expect("ok");
    let lee = all
        .iter()
        .find(|s| s.champion_id == 64 && s.role == Some(Role::Jungle))
        .unwrap();
    assert_eq!(lee.tier, Some(2), "string tier");
    assert!(!lee.is_most_popular_role);
    assert_eq!(api.lines("champion_postmatch_stats").len(), 1);
}
