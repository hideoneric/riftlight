#![allow(dead_code)]

use std::sync::{Arc, Mutex};

use rl_blitz::{RuneRows, StaticRefs};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

pub const BUILD_RANKED: &str = include_str!("../fixtures/build_ranked.json");
pub const BUILD_EDGE: &str = include_str!("../fixtures/build_edge.json");
pub const BUILD_EMPTY: &str = include_str!("../fixtures/build_empty.json");
pub const BUILD_VARIANTS_ORDER: &str = include_str!("../fixtures/build_variants_order.json");
pub const STATS_RANKED: &str = include_str!("../fixtures/stats_ranked.json");
pub const ERROR_FILTERS: &str = include_str!("../fixtures/error_filters.json");

/// Rune rows as Data Dragon's `runesReforged.json` lists them (patch 16.23):
/// tree id, then the perk ids of rows 0 to 3.
const TREES: &[(i64, [&[i64]; 4])] = &[
    (
        8000,
        [
            &[8005, 8008, 8021, 8010],
            &[9101, 9111, 8009],
            &[9104, 9105, 9103],
            &[8014, 8017, 8299],
        ],
    ),
    (
        8100,
        [
            &[8112, 8128, 9923],
            &[8126, 8139, 8143],
            &[8137, 8140, 8141],
            &[8135, 8105, 8106],
        ],
    ),
    (
        8200,
        [
            &[8214, 8229, 8230, 8992],
            &[8224, 8226, 8275],
            &[8210, 8234, 8233],
            &[8237, 8232, 8236],
        ],
    ),
    (
        8300,
        [
            &[8351, 8360, 8369],
            &[8306, 8304, 8321],
            &[8313, 8352, 8345],
            &[8347, 8410, 8316],
        ],
    ),
    (
        8400,
        [
            &[8437, 8439, 8465],
            &[8446, 8463, 8401],
            &[8429, 8444, 8473],
            &[8451, 8453, 8242],
        ],
    ),
];

pub fn rune_rows() -> RuneRows {
    let mut rows = RuneRows::new();
    for (tree, slots) in TREES {
        for (row, perks) in slots.iter().enumerate() {
            for &perk in *perks {
                rows.insert(perk, *tree, row as u8);
            }
        }
    }
    rows
}

pub fn refs() -> StaticRefs {
    StaticRefs {
        rune_rows: rune_rows(),
        boot_ids: [3006, 3009, 3020, 3047, 3111, 3158].into_iter().collect(),
        ..StaticRefs::default()
    }
}

/// A fake data API. Answers `champion_builds_tags` with `builds` and
/// `champion_postmatch_stats` with `stats`, waiting `delay_ms` first, and
/// records every request line and user agent.
pub struct MockApi {
    pub base_url: String,
    pub requests: Arc<Mutex<Vec<(String, String)>>>,
}

impl MockApi {
    pub async fn start(
        builds: (&'static str, &'static str),
        stats: (&'static str, &'static str),
        delay_ms: u64,
    ) -> MockApi {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let addr = listener.local_addr().expect("addr");
        let requests = Arc::new(Mutex::new(Vec::new()));
        let log = requests.clone();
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
                    let request = String::from_utf8_lossy(&buf).to_string();
                    let line = request.lines().next().unwrap_or_default().to_owned();
                    let agent = request
                        .lines()
                        .find_map(|l| {
                            l.split_once(':')
                                .filter(|(k, _)| k.eq_ignore_ascii_case("user-agent"))
                                .map(|(_, v)| v.trim().to_owned())
                        })
                        .unwrap_or_default();
                    log.lock().unwrap().push((line.clone(), agent));
                    let (status, body) = if line.contains("/champion_builds_tags") {
                        builds
                    } else if line.contains("/champion_postmatch_stats") {
                        stats
                    } else {
                        ("404 Not Found", "{}")
                    };
                    tokio::time::sleep(std::time::Duration::from_millis(delay_ms)).await;
                    let response = format!(
                        "HTTP/1.1 {status}\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    socket.write_all(response.as_bytes()).await.ok();
                    socket.shutdown().await.ok();
                });
            }
        });
        MockApi {
            base_url: format!("http://{addr}/api/v1/query_objects/prod/lol"),
            requests,
        }
    }

    pub fn lines(&self, endpoint: &str) -> Vec<String> {
        self.requests
            .lock()
            .unwrap()
            .iter()
            .filter(|(l, _)| l.contains(endpoint))
            .map(|(l, _)| l.clone())
            .collect()
    }
}
