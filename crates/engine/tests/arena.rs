//! Arena data from Blitz.gg into the champ select view and the live roster:
//! the conversions in `rl_engine::arena` and `load_roster` against a local
//! fake Blitz.gg API. Fixtures are synthetic; items come from the trimmed
//! Data Dragon 16.23.1 fixture.

use std::sync::{Arc, Mutex};

use rl_engine::arena::{
    self, ItemGroup, best_champions, best_trios, crowd_favorites, item_group, select_build,
};
use rl_engine::blitz::{ArenaChampion as ArenaPage, ArenaMeta, BlitzClient, MetaRows, MetaStats};
use rl_engine::ddragon::StaticData;
use rl_engine::lcu::models::{ChampSelectPlayer, ChampSelectSession, GameflowPlayer};
use rl_engine::live_game::{LiveMode, RosterRequest, load_roster};
use rl_engine::stats::{Skill, TierGrade};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpSocket};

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

/// A fake Blitz.gg API: `/arena_champion` answers with the fixture, every
/// other path with 404. Returns the base URL and the request lines.
async fn fake_blitz() -> (String, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("addr");
    let lines = Arc::new(Mutex::new(Vec::new()));
    let log = lines.clone();
    let page = fixture("arena_champion.json");
    tokio::spawn(async move {
        while let Ok((mut socket, _)) = listener.accept().await {
            let log = log.clone();
            let page = page.clone();
            tokio::spawn(async move {
                let mut buf = Vec::new();
                let mut chunk = [0u8; 4096];
                while !buf.windows(4).any(|w| w == b"\r\n\r\n") {
                    match socket.read(&mut chunk).await {
                        Ok(0) | Err(_) => return,
                        Ok(n) => buf.extend_from_slice(&chunk[..n]),
                    }
                }
                let line = String::from_utf8_lossy(&buf)
                    .lines()
                    .next()
                    .unwrap_or_default()
                    .to_owned();
                let (status, body) = if line.contains("/arena_champion?") {
                    ("200 OK", page.as_str())
                } else {
                    ("404 Not Found", "{}")
                };
                log.lock().expect("lock").push(line);
                let response = format!(
                    "HTTP/1.1 {status}\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                    body.len()
                );
                socket.write_all(response.as_bytes()).await.ok();
                socket.shutdown().await.ok();
            });
        }
    });
    (
        format!("http://{addr}/api/v1/query_objects/prod/lol"),
        lines,
    )
}

async fn page() -> ArenaPage {
    let (url, _) = fake_blitz().await;
    BlitzClient::with_base_url(&url)
        .expect("client")
        .arena_champion(103)
        .await
        .expect("ok")
        .expect("page")
}

#[test]
fn items_group_by_id_boots_and_price() {
    let data = static_data();
    assert_eq!(item_group(443054, Some(&data)), ItemGroup::Prismatic);
    assert_eq!(item_group(3006, Some(&data)), ItemGroup::Starting, "boots");
    assert_eq!(
        item_group(1055, Some(&data)),
        ItemGroup::Starting,
        "450 gold"
    );
    assert_eq!(item_group(3089, Some(&data)), ItemGroup::Common);
    // Without Data Dragon only prismatic ids are known.
    assert_eq!(item_group(3006, None), ItemGroup::Common);
    assert_eq!(item_group(443054, None), ItemGroup::Prismatic);
}

#[tokio::test]
async fn champ_select_build_sorts_tiered_items_into_groups() {
    let page = page().await;
    let data = static_data();
    let build = select_build(&page, Some(&data));
    let ids = |items: &[rl_engine::champ_select::ArenaItem]| {
        items
            .iter()
            .map(|i| (i.item_id, i.tier))
            .collect::<Vec<_>>()
    };
    assert_eq!(ids(&build.prismatics), [(443054, TierGrade::S)]);
    // Same tier: the more picked item first.
    assert_eq!(
        ids(&build.common),
        [(3157, TierGrade::A), (3089, TierGrade::A)]
    );
    // Id 0 and the untiered 3340 are left out.
    assert_eq!(
        ids(&build.starting),
        [(3006, TierGrade::B), (1055, TierGrade::C)]
    );
    assert_eq!(
        build.skill_order,
        [Skill::Q, Skill::E, Skill::W, Skill::Q, Skill::Q, Skill::R]
    );
}

#[tokio::test]
async fn synergies_rank_partners_by_tier_then_placement() {
    let page = page().await;
    let partners: Vec<(i64, TierGrade)> = arena::teammate_synergies(&page)
        .iter()
        .map(|c| (c.champion_id, c.tier))
        .collect();
    assert_eq!(
        partners,
        [(89, TierGrade::S), (12, TierGrade::S), (25, TierGrade::D)]
    );
    let first = &arena::teammate_synergies(&page)[0];
    assert_eq!(first.games, 120);
    assert!((first.first_rate - 0.25).abs() < 1e-9);
}

fn row(ids: &[i64], tier: Option<u8>, place: f64, pick_rate: f64) -> ArenaMeta {
    ArenaMeta {
        champion_ids: ids.to_vec(),
        tier,
        avg_placement: place,
        top1: 0.2,
        top2: 0.35,
        top4: 0.7,
        pick_rate,
        games: 1000,
    }
}

#[test]
fn tables_give_favorites_best_champions_and_trios() {
    let champions = MetaStats {
        patch: Some("16.24".into()),
        rows: MetaRows::Arena(vec![
            row(&[1], Some(3), 3.6, 0.09),
            row(&[2], Some(1), 3.3, 0.02),
            row(&[3], Some(1), 3.1, 0.05),
            row(&[4], None, 2.0, 0.20),
            row(&[0], Some(1), 1.0, 0.90),
        ]),
    };
    let ids = |list: Vec<rl_engine::champ_select::ArenaChampion>| {
        list.iter().map(|c| c.champion_id).collect::<Vec<_>>()
    };
    // Most picked first; rows without a champion or a tier are dropped.
    assert_eq!(ids(crowd_favorites(&champions)), [1, 3, 2]);
    // Best tier, then lowest placement.
    assert_eq!(ids(best_champions(&champions)), [3, 2, 1]);
    // A champions table has no trios.
    assert!(best_trios(&champions).is_empty());

    let trios = MetaStats {
        patch: None,
        rows: MetaRows::Arena(vec![
            row(&[1, 2, 3], Some(2), 3.0, 0.01),
            row(&[4, 5, 6], Some(1), 3.4, 0.01),
            row(&[7, 8], Some(1), 2.0, 0.01),
        ]),
    };
    let teams: Vec<[i64; 3]> = best_trios(&trios).iter().map(|t| t.champions).collect();
    assert_eq!(teams, [[4, 5, 6], [1, 2, 3]]);
    // Other row kinds give nothing.
    assert!(crowd_favorites(&MetaStats::default()).is_empty());
}

#[tokio::test]
async fn select_view_marks_loading_and_missing_parts() {
    use arena::PageState;
    let page = page().await;
    let data = static_data();
    let champions = MetaStats {
        patch: None,
        rows: MetaRows::Arena(vec![row(&[103], Some(1), 3.0, 0.1)]),
    };
    let trios = MetaStats::default();

    // Teammate picked, both pages loading.
    let view = arena::select_data(
        &champions,
        &trios,
        Some(89),
        PageState::Loading,
        PageState::Loading,
        Some(&data),
    );
    assert!(view.synergies_loading && view.build_loading);
    assert!(view.synergies.is_empty() && view.build.is_none());
    assert_eq!(view.teammate, Some(89));
    assert_eq!(view.crowd_favorites.len(), 1);
    assert!(view.trios.is_empty(), "a failed trio table stays empty");

    // Both answered: the pick's build and the teammate's partners.
    let view = arena::select_data(
        &champions,
        &trios,
        Some(89),
        PageState::Loaded(Some(&page)),
        PageState::Loaded(Some(&page)),
        Some(&data),
    );
    assert!(!view.synergies_loading && !view.build_loading);
    assert_eq!(view.synergies.len(), 3);
    assert_eq!(view.build.as_ref().map(|b| b.prismatics.len()), Some(1));

    // No page from Blitz.gg, and no pick or teammate yet.
    let view = arena::select_data(
        &champions,
        &trios,
        None,
        PageState::Missing,
        PageState::Loaded(None),
        Some(&data),
    );
    assert!(!view.synergies_loading && !view.build_loading);
    assert!(view.synergies.is_empty() && view.build.is_none());
}

#[test]
fn teammate_is_the_other_picked_ally() {
    let cell = |cell_id: i64, champion_id: i64| ChampSelectPlayer {
        cell_id,
        champion_id,
        ..ChampSelectPlayer::default()
    };
    let mut session = ChampSelectSession {
        local_player_cell_id: 0,
        my_team: vec![cell(0, 103), cell(1, 0)],
        ..ChampSelectSession::default()
    };
    assert_eq!(arena::teammate(&session), None, "not picked yet");
    session.my_team[1].champion_id = 89;
    assert_eq!(arena::teammate(&session), Some(89));
}

fn player(puuid: &str, champion: i64) -> GameflowPlayer {
    GameflowPlayer {
        puuid: puuid.into(),
        champion_id: champion,
        game_name: puuid.into(),
        ..GameflowPlayer::default()
    }
}

fn request(mode: LiveMode, url: &str) -> RosterRequest {
    RosterRequest {
        game_id: 77,
        queue_id: if mode == LiveMode::Arena { 1700 } else { 420 },
        mode,
        my_puuid: "me".into(),
        team_one: vec![player("me", 103), player("mate", 89)],
        team_two: vec![player("other", 25)],
        selections: Vec::new(),
        lcu: None,
        riot: None,
        blitz: Some(BlitzClient::with_base_url(url).expect("client")),
        benchmark_tier: "EMERALD+".into(),
        static_data: Some(Arc::new(static_data())),
    }
}

#[tokio::test]
async fn arena_roster_carries_item_and_augment_tiers() {
    let (url, lines) = fake_blitz().await;
    let roster = load_roster(request(LiveMode::Arena, &url))
        .await
        .expect("roster");

    let build = roster.arena.as_ref().expect("Arena build");
    let items = |list: &[rl_engine::TieredItem]| {
        list.iter().map(|i| (i.item_id, i.tier)).collect::<Vec<_>>()
    };
    assert_eq!(items(&build.prismatic), [(443054, 1)]);
    assert_eq!(items(&build.common), [(3157, 2), (3089, 2)]);
    assert_eq!(items(&build.starting), [(3006, 3), (1055, 4)]);
    assert_eq!(build.skill_order.len(), 6);

    // Tiered augments, best tier then pick rate; the untiered one is left
    // out.
    let augments: Vec<(i64, u8)> = roster
        .augments
        .iter()
        .map(|a| (a.augment_id, a.tier))
        .collect();
    assert_eq!(augments, [(301, 1), (302, 1), (303, 3)]);

    let asked = lines.lock().expect("lock").clone();
    let pages: Vec<&String> = asked
        .iter()
        .filter(|l| l.contains("/arena_champion?"))
        .collect();
    assert_eq!(pages.len(), 1, "{asked:?}");
    assert!(pages[0].contains("champion_id=103"), "the local champion");
}

#[tokio::test]
async fn other_modes_do_not_ask_for_arena_data() {
    let (url, lines) = fake_blitz().await;
    let roster = load_roster(request(LiveMode::Classic, &url))
        .await
        .expect("roster");
    assert_eq!(roster.arena, None);
    assert!(roster.augments.is_empty());
    assert!(
        !lines
            .lock()
            .expect("lock")
            .iter()
            .any(|l| l.contains("/arena_champion"))
    );
}

#[tokio::test]
async fn a_failed_arena_page_leaves_a_note() {
    // Nothing listens on this port, so every request fails. The socket stays
    // bound, or the server of another test could get the port.
    let socket = TcpSocket::new_v4().expect("socket");
    socket
        .bind("127.0.0.1:0".parse().expect("address"))
        .expect("bind");
    let addr = socket.local_addr().expect("addr");
    let url = format!("http://{addr}/api/v1/query_objects/prod/lol");
    let roster = load_roster(request(LiveMode::Arena, &url))
        .await
        .expect("roster");
    assert_eq!(roster.arena, None);
    assert!(roster.augments.is_empty());
    assert!(
        roster.notes.iter().any(|n| n.contains("Arena")),
        "{:?}",
        roster.notes
    );
}
