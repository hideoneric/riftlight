//! HTTP layer tests against a local mock server.

use std::sync::Arc;
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use reqwest::Url;
use rl_riot_api::{ApexTier, Division, Error, MatchQuery, Platform, RankedQueue, RiotApi, Tier};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

/// A canned response.
struct Reply {
    status: u16,
    headers: Vec<(&'static str, &'static str)>,
    body: String,
}

impl Reply {
    fn ok(body: impl Into<String>) -> Self {
        Reply {
            status: 200,
            headers: vec![
                ("X-App-Rate-Limit", "20:1,100:120"),
                ("X-App-Rate-Limit-Count", "1:1,1:120"),
                ("X-Method-Rate-Limit", "2000:10"),
                ("X-Method-Rate-Limit-Count", "1:10"),
            ],
            body: body.into(),
        }
    }

    fn status(status: u16) -> Self {
        Reply {
            status,
            headers: Vec::new(),
            body: format!(r#"{{"status":{{"message":"mock","status_code":{status}}}}}"#),
        }
    }

    fn header(mut self, name: &'static str, value: &'static str) -> Self {
        self.headers.push((name, value));
        self
    }
}

/// A request the mock received.
#[derive(Debug, Clone)]
struct Seen {
    target: String,
    token: Option<String>,
}

/// Serves `replies` in order, one per connection, and records each request.
async fn serve(replies: Vec<Reply>) -> (Url, Arc<Mutex<Vec<Seen>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("addr");
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = seen.clone();
    tokio::spawn(async move {
        for reply in replies {
            let Ok((mut socket, _)) = listener.accept().await else {
                return;
            };
            let mut buf = Vec::new();
            let mut chunk = [0u8; 4096];
            while !buf.windows(4).any(|w| w == b"\r\n\r\n") {
                match socket.read(&mut chunk).await {
                    Ok(0) | Err(_) => break,
                    Ok(n) => buf.extend_from_slice(&chunk[..n]),
                }
            }
            let head = String::from_utf8_lossy(&buf).into_owned();
            let mut lines = head.lines();
            let target = lines
                .next()
                .and_then(|l| l.split_whitespace().nth(1))
                .unwrap_or_default()
                .to_owned();
            let token = lines
                .filter_map(|l| l.split_once(':'))
                .find(|(k, _)| k.eq_ignore_ascii_case("x-riot-token"))
                .map(|(_, v)| v.trim().to_owned());
            log.lock().push(Seen { target, token });

            let mut response = format!(
                "HTTP/1.1 {} Mock\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n",
                reply.status,
                reply.body.len()
            );
            for (k, v) in &reply.headers {
                response.push_str(&format!("{k}: {v}\r\n"));
            }
            response.push_str("\r\n");
            response.push_str(&reply.body);
            let _ = socket.write_all(response.as_bytes()).await;
            let _ = socket.shutdown().await;
        }
    });
    let url = Url::parse(&format!("http://{addr}/")).expect("url");
    (url, seen)
}

fn client(base: Url) -> RiotApi {
    RiotApi::new("RGAPI-test-key", Platform::Euw1)
        .expect("client")
        .with_base_url(base)
        .with_backoff(Duration::from_millis(5))
}

fn fixture(name: &str) -> String {
    let path = format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read_to_string(path).expect("read fixture")
}

#[tokio::test]
async fn sends_key_and_encodes_riot_id() {
    let (base, seen) = serve(vec![Reply::ok(fixture("account.json"))]).await;
    let account = client(base)
        .account_by_riot_id("Ünï Name/?#%", "EUW")
        .await
        .expect("account");
    assert_eq!(account.game_name.as_deref(), Some("Player1"));
    let seen = seen.lock();
    assert_eq!(
        seen[0].target,
        "/riot/account/v1/accounts/by-riot-id/%C3%9Cn%C3%AF%20Name%2F%3F%23%25/EUW"
    );
    assert_eq!(seen[0].token.as_deref(), Some("RGAPI-test-key"));
}

#[tokio::test]
async fn endpoint_paths() {
    let (base, seen) = serve(vec![
        Reply::ok(fixture("summoner.json")),
        Reply::ok(fixture("league_entries.json")),
        Reply::ok(fixture("challenger.json")),
        Reply::ok("[]"),
        Reply::ok(fixture("match_ids.json")),
        Reply::ok(fixture("match.json")),
        Reply::ok(fixture("timeline.json")),
        Reply::ok(fixture("active_game.json")),
        Reply::ok(fixture("masteries.json")),
        Reply::ok(fixture("account.json")),
    ])
    .await;
    let api = client(base);
    api.summoner_by_puuid("p1").await.expect("summoner");
    api.league_entries_by_puuid("p1").await.expect("entries");
    api.apex_league(RankedQueue::Solo, ApexTier::Grandmaster)
        .await
        .expect("apex");
    let page = api
        .league_entries(RankedQueue::Flex, Tier::Diamond, Division::II, 3)
        .await
        .expect("page");
    assert!(page.is_empty());
    let ids = api
        .match_ids_by_puuid(
            "p1",
            MatchQuery {
                queue: Some(420),
                count: Some(100),
                ..MatchQuery::default()
            },
        )
        .await
        .expect("ids");
    assert_eq!(ids.len(), 2);
    api.match_by_id("EUW1_7000000001").await.expect("match");
    api.timeline_by_id("EUW1_7000000001")
        .await
        .expect("timeline");
    let game = api.active_game_by_puuid("p1").await.expect("game");
    assert!(game.is_some());
    let top = api
        .top_masteries_by_puuid("p1", 3)
        .await
        .expect("masteries");
    assert_eq!(top.len(), 2);
    api.account_by_puuid("p1").await.expect("account");

    let targets: Vec<String> = seen.lock().iter().map(|s| s.target.clone()).collect();
    assert_eq!(
        targets,
        [
            "/lol/summoner/v4/summoners/by-puuid/p1",
            "/lol/league/v4/entries/by-puuid/p1",
            "/lol/league/v4/grandmasterleagues/by-queue/RANKED_SOLO_5x5",
            "/lol/league/v4/entries/RANKED_FLEX_SR/DIAMOND/II?page=3",
            "/lol/match/v5/matches/by-puuid/p1/ids?queue=420&count=100",
            "/lol/match/v5/matches/EUW1_7000000001",
            "/lol/match/v5/matches/EUW1_7000000001/timeline",
            "/lol/spectator/v5/active-games/by-summoner/p1",
            "/lol/champion-mastery/v4/champion-masteries/by-puuid/p1/top?count=3",
            "/riot/account/v1/accounts/by-puuid/p1",
        ]
    );
}

#[tokio::test]
async fn status_codes_map_to_errors() {
    let (base, _) = serve(vec![
        Reply::status(401),
        Reply::status(403),
        Reply::status(404),
        Reply::status(404),
        Reply::status(400),
        Reply::ok("{not json"),
    ])
    .await;
    let api = client(base);
    let err = api.summoner_by_puuid("p").await.expect_err("401");
    assert!(matches!(err, Error::Unauthorized));
    assert!(err.to_string().contains("24 hours"));
    let err = api.summoner_by_puuid("p").await.expect_err("403");
    assert!(matches!(
        err,
        Error::Forbidden {
            endpoint: "summoner-v4.getByPUUID"
        }
    ));
    assert!(err.to_string().contains("24 hours"));
    assert!(matches!(
        api.match_by_id("EUW1_1").await,
        Err(Error::NotFound)
    ));
    // spectator-v5 reports "not in game" as 404.
    assert!(matches!(api.active_game_by_puuid("p").await, Ok(None)));
    match api.summoner_by_puuid("p").await {
        Err(Error::Http { status: 400, body }) => assert!(body.contains("mock")),
        other => panic!("expected Http 400, got {other:?}"),
    }
    assert!(matches!(
        api.match_by_id("EUW1_1").await,
        Err(Error::Decode {
            endpoint: "match-v5.getMatch",
            ..
        })
    ));
}

#[tokio::test]
async fn retries_429_after_retry_after() {
    let (base, seen) = serve(vec![
        Reply::status(429)
            .header("Retry-After", "0")
            .header("X-Rate-Limit-Type", "method"),
        Reply::status(429)
            .header("Retry-After", "0")
            .header("X-Rate-Limit-Type", "application"),
        Reply::ok(fixture("summoner.json")),
    ])
    .await;
    let summoner = client(base).summoner_by_puuid("p").await.expect("summoner");
    assert_eq!(summoner.summoner_level, 312);
    assert_eq!(seen.lock().len(), 3);
}

#[tokio::test]
async fn application_429_blocks_other_methods_only_on_the_same_platform() {
    for platform in [Platform::Euw1, Platform::Na1] {
        let (base, _) = serve(vec![
            Reply::status(429)
                .header("Retry-After", "60")
                .header("X-Rate-Limit-Type", "application"),
        ])
        .await;
        let api = RiotApi::new("RGAPI-test", platform)
            .expect("client")
            .with_base_url(base)
            .with_max_retries(0);
        let sent = tokio::time::Instant::now();
        assert!(matches!(
            api.summoner_by_puuid("p").await,
            Err(Error::RateLimited { .. })
        ));

        // Freeze time after the HTTP exchange. A regional account lookup can
        // still run, but a rank lookup on the same platform has to wait.
        tokio::time::pause();
        let start = tokio::time::Instant::now();
        let region = platform.account_region().host();
        api.limiter()
            .acquire(region, &format!("{region}/account-v1.getByRiotId"))
            .await;
        assert_eq!(start.elapsed(), Duration::ZERO);
        let host = platform.host();
        api.limiter()
            .acquire(host, &format!("{host}/league-v4.getLeagueEntriesByPUUID"))
            .await;
        assert!(sent.elapsed() >= Duration::from_secs(60));
        tokio::time::resume();
    }
}

#[tokio::test]
async fn missing_retry_after_waits_one_second() {
    let (base, seen) = serve(vec![
        Reply::status(429),
        Reply::ok(fixture("summoner.json")),
    ])
    .await;
    let start = Instant::now();
    client(base).summoner_by_puuid("p").await.expect("summoner");
    assert!(start.elapsed() >= Duration::from_secs(1));
    assert_eq!(seen.lock().len(), 2);
}

#[tokio::test]
async fn gives_up_after_max_retries_on_429() {
    let (base, seen) = serve(vec![
        Reply::status(429).header("Retry-After", "0"),
        Reply::status(429).header("Retry-After", "0"),
        Reply::status(429).header("Retry-After", "0"),
    ])
    .await;
    let err = client(base)
        .with_max_retries(1)
        .summoner_by_puuid("p")
        .await
        .expect_err("429");
    assert!(matches!(err, Error::RateLimited { retry_after } if retry_after == Duration::ZERO));
    assert_eq!(seen.lock().len(), 2);
}

#[tokio::test]
async fn retries_server_errors_with_backoff() {
    let (base, seen) = serve(vec![
        Reply::status(503),
        Reply::status(500),
        Reply::ok(fixture("match_ids.json")),
    ])
    .await;
    let ids = client(base)
        .match_ids_by_puuid("p", MatchQuery::default())
        .await
        .expect("ids");
    assert_eq!(ids.len(), 2);
    assert_eq!(seen.lock().len(), 3);

    let (base, seen) = serve(vec![Reply::status(502), Reply::status(502)]).await;
    let err = client(base)
        .with_max_retries(1)
        .match_by_id("EUW1_1")
        .await
        .expect_err("502");
    assert!(matches!(err, Error::Http { status: 502, .. }));
    assert_eq!(seen.lock().len(), 2);
}

#[tokio::test]
async fn connection_refused_is_transport_error() {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("addr");
    drop(listener);
    let base = Url::parse(&format!("http://{addr}/")).expect("url");
    let err = client(base)
        .summoner_by_puuid("p")
        .await
        .expect_err("refused");
    assert!(matches!(err, Error::Transport(_)));
}

#[tokio::test]
async fn empty_riot_id_is_not_found_without_request() {
    let (base, seen) = serve(Vec::new()).await;
    let api = client(base);
    assert!(matches!(
        api.account_by_riot_id(" ", "EUW").await,
        Err(Error::NotFound)
    ));
    assert!(matches!(
        api.account_by_riot_id("Name", "..").await,
        Err(Error::NotFound)
    ));
    assert!(seen.lock().is_empty());
}
