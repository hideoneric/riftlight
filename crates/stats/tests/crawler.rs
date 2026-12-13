//! Crawler tests against a local mock of the Riot API, plus an opt-in live check.

use std::path::PathBuf;
use std::sync::Arc;

use parking_lot::Mutex;
use reqwest::Url;
use rl_riot_api::{ApexTier, Platform, RiotApi};
use rl_stats::{CancellationToken, CrawlProgress, CrawlState, Crawler, CrawlerConfig, StatsDb};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::watch;

fn fixture(name: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// Answers a request path the way the Riot API would for the fixtures.
fn route(path: &str) -> (u16, String) {
    let path = path.split('?').next().unwrap_or_default();
    let body = match path {
        "/lol/league/v4/challengerleagues/by-queue/RANKED_SOLO_5x5" => {
            r#"{"tier":"CHALLENGER","entries":[
                {"puuid":"seed-b","leaguePoints":900},
                {"puuid":"seed-a","leaguePoints":1500}]}"#
                .to_owned()
        }
        "/lol/league/v4/grandmasterleagues/by-queue/RANKED_SOLO_5x5" => {
            r#"{"tier":"GRANDMASTER","entries":[{"puuid":"seed-a","leaguePoints":1500}]}"#
                .to_owned()
        }
        "/lol/league/v4/masterleagues/by-queue/RANKED_SOLO_5x5" => return (500, "{}".into()),
        "/lol/match/v5/matches/by-puuid/seed-a/ids" => r#"["EUW1_1001","EUW1_1002"]"#.to_owned(),
        "/lol/match/v5/matches/by-puuid/seed-b/ids" => {
            r#"["EUW1_1002","EUW1_1003","EUW1_404"]"#.to_owned()
        }
        "/lol/match/v5/matches/EUW1_1001" => fixture("match_1.json"),
        "/lol/match/v5/matches/EUW1_1002" => fixture("match_2.json"),
        "/lol/match/v5/matches/EUW1_1003" => fixture("match_3.json"),
        "/lol/match/v5/matches/EUW1_1001/timeline" => fixture("timeline_1.json"),
        "/lol/match/v5/matches/EUW1_1002/timeline" => fixture("timeline_2.json"),
        "/lol/match/v5/matches/EUW1_1003/timeline" => fixture("timeline_3.json"),
        _ => return (404, r#"{"status":{"status_code":404}}"#.into()),
    };
    (200, body)
}

/// Serves [`route`] on a local port and records every request target.
async fn mock_riot() -> (Url, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("addr");
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = seen.clone();
    tokio::spawn(async move {
        loop {
            let Ok((mut socket, _)) = listener.accept().await else {
                return;
            };
            let log = log.clone();
            tokio::spawn(async move {
                let mut buf = Vec::new();
                let mut chunk = [0u8; 4096];
                while !buf.windows(4).any(|w| w == b"\r\n\r\n") {
                    match socket.read(&mut chunk).await {
                        Ok(0) | Err(_) => return,
                        Ok(n) => buf.extend_from_slice(&chunk[..n]),
                    }
                }
                let head = String::from_utf8_lossy(&buf).into_owned();
                let target = head
                    .lines()
                    .next()
                    .and_then(|l| l.split_whitespace().nth(1))
                    .unwrap_or_default()
                    .to_owned();
                let (status, body) = route(&target);
                log.lock().push(target);
                let response = format!(
                    "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\n\
                     Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = socket.write_all(response.as_bytes()).await;
                let _ = socket.shutdown().await;
            });
        }
    });
    let url = Url::parse(&format!("http://{addr}/")).expect("url");
    (url, seen)
}

fn api(base: Url) -> RiotApi {
    RiotApi::new("RGAPI-test", Platform::Euw1)
        .expect("api")
        .with_base_url(base)
        .with_max_retries(0)
}

/// Keep the live check small and separate from the user's match history.
async fn short_crawl(api: RiotApi) {
    let db = Arc::new(StatsDb::open_in_memory().expect("db"));
    let config = CrawlerConfig {
        tiers: vec![ApexTier::Challenger],
        max_players: Some(1),
        ids_per_player: 2,
        ..CrawlerConfig::default()
    };
    let (tx, _rx) = watch::channel(CrawlProgress::default());
    let p = Crawler::new(api, db.clone(), config)
        .run(&CancellationToken::new(), &tx)
        .await
        .expect("crawl");
    assert_eq!(p.state, CrawlState::Finished);
    assert_eq!(p.errors, 0);
    assert_eq!(p.players_done, 1);
    assert!(
        (1..=2).contains(&p.matches_found),
        "expected recent ranked games"
    );
    assert_eq!(p.matches_ingested, p.matches_found);
    assert_eq!(
        db.match_count(None).expect("count") as usize,
        p.matches_ingested
    );
}

#[tokio::test]
async fn short_crawl_requests_two_ids_for_one_player() {
    let (base, seen) = mock_riot().await;
    short_crawl(api(base)).await;
    let requests = seen.lock();
    let mut lists = requests.iter().filter(|r| r.contains("/by-puuid/"));
    let list = lists.next().expect("match list");
    assert!(list.split(['?', '&']).any(|param| param == "count=2"));
    assert!(lists.next().is_none());
}

#[tokio::test]
#[ignore = "network: queries Riot's EUW ladder and match history with RIOT_API_KEY"]
async fn live_short_crawl() {
    let Some(key) = std::env::var("RIOT_API_KEY")
        .ok()
        .filter(|s| !s.trim().is_empty())
    else {
        panic!("set RIOT_API_KEY");
    };
    short_crawl(RiotApi::new(&key, Platform::Euw1).expect("client")).await;
}

#[tokio::test]
async fn crawl_ingests_new_matches_and_resumes() {
    let (base, seen) = mock_riot().await;
    let db = Arc::new(StatsDb::open_in_memory().expect("db"));
    let config = CrawlerConfig {
        patch: Some("14.23".into()),
        ..CrawlerConfig::default()
    };
    let crawler = Crawler::new(api(base), db.clone(), config);
    let cancel = CancellationToken::new();
    let (tx, rx) = watch::channel(CrawlProgress::default());

    let p = crawler.run(&cancel, &tx).await.expect("crawl");
    assert_eq!(p.state, CrawlState::Finished);
    assert_eq!(*rx.borrow(), p);
    assert_eq!(p.players_total, 2, "seed-a appears in two ladders");
    assert_eq!(p.players_done, 2);
    assert_eq!(p.matches_found, 5);
    assert_eq!(p.matches_ingested, 3);
    assert_eq!(p.matches_skipped, 1, "EUW1_1002 is listed twice");
    // The master ladder (500) and EUW1_404 (404) fail without stopping the crawl.
    assert_eq!(p.errors, 2);
    for id in ["EUW1_1001", "EUW1_1002", "EUW1_1003"] {
        assert!(db.has_match(id).expect("has"), "{id}");
    }
    assert_eq!(db.match_count(Some("14.23")).expect("count"), 3);

    let requests = seen.lock().clone();
    // Highest LP first.
    let first_ids = requests
        .iter()
        .position(|r| r.contains("/by-puuid/"))
        .expect("ids request");
    assert!(requests[first_ids].contains("/by-puuid/seed-a/ids"));
    let ids_query = &requests[first_ids];
    assert!(ids_query.contains("queue=420"), "{ids_query}");
    assert!(ids_query.contains("startTime="), "{ids_query}");
    assert!(ids_query.contains("count=20"), "{ids_query}");
    assert!(requests.iter().any(|r| r.ends_with("EUW1_1003/timeline")));

    // A second run skips players crawled recently and fetches no matches.
    let before = seen.lock().len();
    let p = crawler.run(&cancel, &tx).await.expect("crawl");
    assert_eq!(p.players_skipped, 2);
    assert_eq!(p.matches_ingested, 0);
    let new_requests: Vec<_> = seen.lock()[before..].to_vec();
    assert!(
        new_requests.iter().all(|r| r.contains("leagues/by-queue")),
        "{new_requests:?}"
    );
}

#[tokio::test]
async fn start_time_follows_the_stored_patch() {
    let (base, seen) = mock_riot().await;
    let db = Arc::new(StatsDb::open_in_memory().expect("db"));
    let m = serde_json::from_str(&fixture("match_1.json")).expect("match");
    db.ingest_match(&m, None).expect("ingest");
    let config = CrawlerConfig {
        tiers: vec![ApexTier::Challenger],
        patch: Some("14.23".into()),
        max_players: Some(1),
        ..CrawlerConfig::default()
    };
    let crawler = Crawler::new(api(base), db, config);
    let (tx, _rx) = watch::channel(CrawlProgress::default());
    let p = crawler
        .run(&CancellationToken::new(), &tx)
        .await
        .expect("crawl");
    assert_eq!(p.players_done, 1, "max_players caps the run");
    let requests = seen.lock().clone();
    let ids = requests
        .iter()
        .find(|r| r.contains("/ids"))
        .expect("ids request");
    // Earliest stored 14.23 game started at 1732000000000 ms.
    assert!(ids.contains("startTime=1732000000"), "{ids}");
}

#[tokio::test]
async fn other_patches_are_stored_without_timelines() {
    let (base, seen) = mock_riot().await;
    let db = Arc::new(StatsDb::open_in_memory().expect("db"));
    let config = CrawlerConfig {
        tiers: vec![ApexTier::Challenger],
        patch: Some("14.24".into()),
        ..CrawlerConfig::default()
    };
    let crawler = Crawler::new(api(base), db.clone(), config);
    let (tx, _rx) = watch::channel(CrawlProgress::default());
    let p = crawler
        .run(&CancellationToken::new(), &tx)
        .await
        .expect("crawl");
    assert_eq!(p.matches_ingested, 3);
    assert!(!seen.lock().iter().any(|r| r.ends_with("/timeline")));
    assert!(db.has_match("EUW1_1001").expect("has"));
}

#[tokio::test]
async fn timelines_are_added_once_the_patch_is_current() {
    let (base, seen) = mock_riot().await;
    let db = Arc::new(StatsDb::open_in_memory().expect("db"));
    let (tx, _rx) = watch::channel(CrawlProgress::default());
    let run = |patch: &str| {
        let config = CrawlerConfig {
            tiers: vec![ApexTier::Challenger],
            patch: Some(patch.into()),
            recrawl_after_secs: 0,
            ..CrawlerConfig::default()
        };
        Crawler::new(api(base.clone()), db.clone(), config)
    };
    let cancel = CancellationToken::new();

    // A stale Data Dragon patch stores the 14.23 matches without timelines.
    run("14.22").run(&cancel, &tx).await.expect("crawl");
    assert_eq!(
        db.match_state("EUW1_1001").expect("state"),
        Some(("14.23".to_owned(), false))
    );

    // Another run on the stale patch does not fetch them again.
    let before = seen.lock().len();
    let p = run("14.22").run(&cancel, &tx).await.expect("crawl");
    assert_eq!(p.matches_ingested, 0);
    assert!(
        !seen.lock()[before..]
            .iter()
            .any(|r| r.contains("/matches/EUW1_10")),
        "stored matches of other patches are skipped"
    );

    // Once the patch is current, the next run adds their timelines.
    let p = run("14.23").run(&cancel, &tx).await.expect("crawl");
    assert_eq!(p.matches_ingested, 3);
    for id in ["EUW1_1001", "EUW1_1002", "EUW1_1003"] {
        assert_eq!(
            db.match_state(id).expect("state"),
            Some(("14.23".to_owned(), true)),
            "{id}"
        );
    }
    assert_eq!(db.match_count(Some("14.23")).expect("count"), 3);

    // Matches with timelines are not fetched again.
    let before = seen.lock().len();
    let p = run("14.23").run(&cancel, &tx).await.expect("crawl");
    assert_eq!(p.matches_ingested, 0);
    assert!(
        !seen.lock()[before..]
            .iter()
            .any(|r| r.contains("/matches/EUW1_10")),
        "matches with timelines are skipped"
    );
}

#[tokio::test]
async fn cancelled_crawl_stops_early() {
    let (base, seen) = mock_riot().await;
    let db = Arc::new(StatsDb::open_in_memory().expect("db"));
    let crawler = Crawler::new(api(base), db.clone(), CrawlerConfig::default());
    let cancel = CancellationToken::new();
    cancel.cancel();
    let (tx, rx) = watch::channel(CrawlProgress::default());
    let p = crawler.run(&cancel, &tx).await.expect("crawl");
    assert_eq!(p.state, CrawlState::Cancelled);
    assert_eq!(rx.borrow().state, CrawlState::Cancelled);
    assert!(seen.lock().is_empty());
    assert_eq!(db.match_count(None).expect("count"), 0);
}

#[tokio::test]
async fn no_reachable_ladder_is_an_error() {
    let (base, _) = mock_riot().await;
    let db = Arc::new(StatsDb::open_in_memory().expect("db"));
    let config = CrawlerConfig {
        tiers: vec![ApexTier::Master],
        ..CrawlerConfig::default()
    };
    let crawler = Crawler::new(api(base), db, config);
    let (tx, rx) = watch::channel(CrawlProgress::default());
    let result = crawler.run(&CancellationToken::new(), &tx).await;
    assert!(matches!(result, Err(rl_stats::Error::NoSeeds)));
    assert_eq!(rx.borrow().state, CrawlState::Failed);
}
