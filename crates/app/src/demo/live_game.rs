//! Demo data for the Live Game page and the in-game overlays.
//!
//! The mode follows `RIFTLIGHT_PAGE`: a name containing `aram` shows ARAM
//! Mayhem, one containing `arena` shows Arena, anything else Summoner's
//! Rift. Overlay scenes (`overlay_scene_<name>`) pick their game state
//! with [`scene`].

use std::collections::HashMap;

use rl_engine::blitz::{Benchmark, DamageShare};
use rl_engine::live_client::AllGameData;
use rl_engine::live_client::models::{Abilities, Ability};
use rl_engine::stats::Role;
use rl_engine::{
    ArenaBuild, AugmentTier, ChampionRecord, LiveMode, LiveRoster, RankView, RosterPlayer,
    TieredItem,
};

use super::{ME_PUUID, MY_TEAM, NAMES, THEIR_TEAM};
use crate::offer_reader::{Frame, Offer, Offers};
use crate::ult_reader::UltTimer;

/// The demo game mode from `RIFTLIGHT_PAGE`.
pub fn mode() -> LiveMode {
    let page = std::env::var("RIFTLIGHT_PAGE").unwrap_or_default();
    if page.contains("arena") {
        LiveMode::Arena
    } else if page.contains("aram") {
        LiveMode::Aram
    } else {
        LiveMode::Classic
    }
}

/// The overlay scene from `RIFTLIGHT_PAGE=overlay_scene_<name>`, if any.
pub fn scene() -> Option<String> {
    std::env::var("RIFTLIGHT_PAGE")
        .ok()
        .and_then(|p| p.strip_prefix("overlay_scene_").map(str::to_owned))
}

/// Game clock of a scene, overriding the running demo clock.
pub fn scene_time() -> Option<f64> {
    let scene = scene()?;
    Some(match scene.as_str() {
        s if s.starts_with("loading") => 0.0,
        s if s.starts_with("aram_health") => 10.0,
        s if s.contains("augments") || s.contains("arena") => 20.0,
        "objective_alert" => 243.0,
        "skill_order" => 683.0,
        _ => return None,
    })
}

/// True for the scene that stands for an open scoreboard.
pub fn scoreboard_open() -> bool {
    scene().is_some_and(|scene| scene == "item_difference")
}

/// Ultimates for the overlay scenes: one just cast, two on cooldown and one
/// ready.
pub fn ultimates() -> [Option<UltTimer>; 4] {
    let timer = |seconds, rough| Some(UltTimer { seconds, rough });
    [timer(118, true), timer(42, false), None, timer(7, false)]
}

/// Adjusts the demo game for the mode and scene: the map, whether the
/// player is dead (the respawn screen in the reference picture of the item
/// difference), and the ability levels.
pub fn adapt(data: &mut AllGameData) {
    match mode() {
        LiveMode::Aram => {
            data.game_data.game_mode = "KIWI".to_owned();
            data.game_data.map_number = 12;
            data.game_data.map_name = "Map12".to_owned();
        }
        LiveMode::Arena => {
            data.game_data.game_mode = "CHERRY".to_owned();
            data.game_data.map_number = 30;
            data.game_data.map_name = "Map30".to_owned();
        }
        LiveMode::Classic => {}
    }
    let scene = scene().unwrap_or_default();
    let dead = scene == "item_difference";
    let minutes = data.game_data.game_time / 60.0;
    for (i, p) in data.all_players.iter_mut().enumerate() {
        // Invented item prices, so the item difference has numbers without
        // Data Dragon too.
        for item in &mut p.items {
            item.price = 300 + (item.item_id * 37 + i as i64 * 211) % 2_700;
        }
        if p.riot_id_game_name == NAMES[0] {
            p.is_dead = dead;
            p.respawn_timer = if dead { 30.0 } else { 0.0 };
            // 6.7 CS per minute and 0 / 3 / 2, as in the benchmark reference.
            p.scores.creep_score = (minutes * 6.7).round() as u32;
            p.scores.kills = 0;
            p.scores.deaths = 3;
            p.scores.assists = 2;
            if scene == "skill_order" {
                p.level = 10;
                p.items.push(super::live_item(3340, "Stealth Ward", 6, 0));
            }
        }
    }
    if let Some(active) = &mut data.active_player {
        if scene == "skill_order" {
            active.level = 10;
            active.abilities = Abilities {
                q: ability(3),
                w: ability(3),
                e: ability(2),
                r: ability(1),
                ..Abilities::default()
            };
        } else {
            active.abilities = Abilities {
                q: ability(5),
                w: ability(4),
                e: ability(3),
                r: ability(3),
                ..Abilities::default()
            };
        }
    }
}

fn ability(level: u32) -> Ability {
    Ability {
        ability_level: Some(level),
        ..Ability::default()
    }
}

fn rank(tier: &str, division: &str, wins: i64, losses: i64) -> Option<RankView> {
    Some(RankView {
        tier: tier.to_owned(),
        division: division.to_owned(),
        league_points: 40,
        wins,
        losses,
    })
}

fn record(games: u32, wins: u32, k: u32, d: u32, a: u32) -> Option<ChampionRecord> {
    Some(ChampionRecord {
        games,
        wins,
        kills: k * games,
        deaths: d * games,
        assists: a * games,
    })
}

#[allow(clippy::too_many_arguments)]
fn player(
    name: usize,
    champion_id: i64,
    team: i64,
    position: Option<Role>,
    party_size: u8,
    rank: Option<RankView>,
    mastery: i64,
    top: [i64; 3],
    rec: Option<ChampionRecord>,
) -> RosterPlayer {
    RosterPlayer {
        puuid: if name == 0 {
            ME_PUUID.to_owned()
        } else {
            format!("demo-puuid-{name}")
        },
        game_name: NAMES[name].to_owned(),
        tag_line: if name == 0 { "DEMO" } else { "EUW" }.to_owned(),
        champion_id,
        team,
        position,
        party_size,
        is_me: name == 0,
        rank,
        mastery_level: Some(mastery),
        top_champions: if rank_known(name) {
            top.to_vec()
        } else {
            Vec::new()
        },
        record: rec,
    }
}

/// Players without a rank also hide their top champions, as on the
/// reference cards.
fn rank_known(name: usize) -> bool {
    !matches!(name, 6 | 9 | 13)
}

fn split(physical: f64, magic: f64, true_damage: f64) -> DamageShare {
    DamageShare {
        physical,
        magic,
        true_damage,
    }
}

/// Damage splits of every champion the demo uses (invented numbers).
fn damage() -> HashMap<i64, DamageShare> {
    let rows: [(i64, f64, f64); 46] = [
        (122, 0.77, 0.01),
        (64, 0.80, 0.08),
        (103, 0.03, 0.95),
        (222, 0.92, 0.04),
        (412, 0.09, 0.88),
        (86, 0.78, 0.0),
        (254, 0.83, 0.05),
        (134, 0.06, 0.92),
        (145, 0.61, 0.33),
        (89, 0.12, 0.83),
        (106, 0.45, 0.51),
        (4, 0.67, 0.31),
        (45, 0.03, 0.94),
        (119, 0.97, 0.0),
        (82, 0.08, 0.88),
        (120, 0.19, 0.77),
        (233, 0.87, 0.08),
        (902, 0.89, 0.08),
        (50, 0.08, 0.87),
        (202, 0.97, 0.01),
        (115, 0.05, 0.93),
        (150, 0.76, 0.16),
        (136, 0.06, 0.92),
        (55, 0.17, 0.80),
        (43, 0.64, 0.34),
        (1, 0.04, 0.94),
        (51, 0.95, 0.03),
        (67, 0.66, 0.0),
        (113, 0.18, 0.77),
        (54, 0.13, 0.84),
        (99, 0.03, 0.95),
        (117, 0.10, 0.85),
        (875, 0.80, 0.0),
        (61, 0.04, 0.94),
        (238, 0.91, 0.0),
        (81, 0.76, 0.21),
        (104, 0.95, 0.03),
        (21, 0.86, 0.12),
        (24, 0.55, 0.40),
        (25, 0.08, 0.89),
        (111, 0.25, 0.70),
        (516, 0.40, 0.50),
        (112, 0.04, 0.93),
        (203, 0.86, 0.10),
        (79, 0.20, 0.76),
        (523, 0.90, 0.04),
    ];
    rows.into_iter()
        .map(|(id, p, m)| (id, split(p, m, (1.0 - p - m).max(0.0))))
        .collect()
}

/// The demo roster for [`mode`].
pub fn roster() -> LiveRoster {
    let me_champion = match mode() {
        LiveMode::Classic => 103,
        LiveMode::Aram => 106,
        LiveMode::Arena => 50,
    };
    let players = match mode() {
        LiveMode::Classic => classic_players(),
        LiveMode::Aram => aram_players(),
        LiveMode::Arena => arena_players(),
    };
    LiveRoster {
        game_id: 7_212_345_999,
        queue_id: match mode() {
            LiveMode::Classic => 420,
            LiveMode::Aram => 2400,
            LiveMode::Arena => 1700,
        },
        mode: mode(),
        local_team: 100,
        players,
        damage: damage(),
        benchmark: Some(Benchmark {
            champion_id: me_champion,
            role: Some(rl_engine::blitz::Role::Middle),
            games: 48_213,
            cs_per_min: 7.1,
            gold_per_min: 412.0,
            xp_per_min: 560.0,
            kda: 3.8,
            kill_participation: Some(0.58),
        }),
        arena: (mode() == LiveMode::Arena).then(arena_build),
        augments: if mode() == LiveMode::Arena {
            augments()
        } else {
            Vec::new()
        },
        lane_win_rates: MY_TEAM
            .iter()
            .zip(THEIR_TEAM)
            .zip([0.623, 0.482, 0.362, 0.533, 0.629])
            .map(|((a, e), wr)| ((a.0, e.0), wr))
            .collect(),
        ..LiveRoster::default()
    }
}

fn classic_players() -> Vec<RosterPlayer> {
    let mine = [
        (
            rank("BRONZE", "II", 90, 95),
            4,
            record(1, 1, 10, 9, 12),
            [122, 24, 875],
        ),
        (rank("SILVER", "II", 96, 104), 9, None, [64, 254, 234]),
        (
            rank("GOLD", "III", 43, 38),
            10,
            record(51, 31, 11, 5, 4),
            [103, 134, 61],
        ),
        (None, 3, None, [222, 51, 21]),
        (None, 0, None, [412, 89, 111]),
    ];
    let theirs = [
        (None, 2, None, [86, 54, 516]),
        (rank("BRONZE", "III", 23, 27), 31, None, [254, 104, 64]),
        (
            rank("SILVER", "II", 11, 12),
            18,
            record(1, 0, 2, 5, 4),
            [134, 99, 1],
        ),
        (rank("BRONZE", "IV", 12, 12), 5, None, [145, 22, 67]),
        (rank("BRONZE", "IV", 52, 57), 6, None, [89, 117, 25]),
    ];
    let mut players = Vec::new();
    for (&(c, role, name), (rank, mastery, rec, top)) in MY_TEAM.iter().zip(mine) {
        players.push(player(name, c, 100, Some(role), 1, rank, mastery, top, rec));
    }
    for (i, (&(c, role, name), (rank, mastery, rec, top))) in
        THEIR_TEAM.iter().zip(theirs).enumerate()
    {
        players.push(player(
            name,
            c,
            200,
            Some(role),
            if i < 2 { 2 } else { 1 },
            rank,
            mastery,
            top,
            rec,
        ));
    }
    players
}

fn aram_players() -> Vec<RosterPlayer> {
    let team = |list: [(usize, i64, Option<RankView>, u8); 5], team: i64| {
        list.into_iter()
            .map(|(name, c, rank, party)| {
                // Mastery levels spread from 1 to 37.
                let mastery = (c * 7 + name as i64 * 3) % 37 + 1;
                player(
                    name,
                    c,
                    team,
                    None,
                    party,
                    rank,
                    mastery,
                    [c, 103, 222],
                    None,
                )
            })
            .collect::<Vec<_>>()
    };
    let mut players = team(
        [
            (0, 106, rank("GOLD", "III", 43, 38), 1),
            (1, 4, rank("GOLD", "IV", 22, 14), 1),
            (2, 45, None, 1),
            (3, 119, None, 1),
            (4, 82, None, 1),
        ],
        100,
    );
    players.extend(team(
        [
            (5, 120, rank("BRONZE", "I", 38, 48), 1),
            (7, 233, rank("SILVER", "IV", 42, 47), 2),
            (8, 902, rank("BRONZE", "I", 15, 22), 2),
            (9, 50, None, 1),
            (10, 202, None, 1),
        ],
        200,
    ));
    players
}

fn arena_players() -> Vec<RosterPlayer> {
    let list: [(usize, i64, Option<RankView>, u8); 16] = [
        (1, 115, rank("GOLD", "IV", 374, 374), 1),
        (2, 150, None, 1),
        (3, 136, rank("GOLD", "II", 21, 2), 1),
        (4, 55, rank("GOLD", "IV", 220, 212), 1),
        (5, 43, rank("SILVER", "III", 226, 190), 3),
        (7, 112, rank("SILVER", "I", 113, 100), 1),
        (0, 50, rank("GOLD", "II", 65, 57), 1),
        (8, 238, rank("BRONZE", "II", 27, 31), 1),
        (10, 516, rank("SILVER", "IV", 60, 63), 3),
        (11, 203, None, 1),
        (12, 79, rank("SILVER", "I", 204, 193), 1),
        (14, 523, rank("PLATINUM", "III", 51, 50), 1),
        (15, 99, rank("GOLD", "I", 40, 38), 1),
        (16, 24, rank("SILVER", "II", 31, 30), 1),
        (17, 117, None, 1),
        (18, 81, rank("BRONZE", "I", 12, 19), 1),
    ];
    list.into_iter()
        .enumerate()
        .map(|(i, (name, c, rank, party))| {
            let mut p = player(
                name,
                c,
                100,
                None,
                party,
                rank,
                (i as i64 * 7) % 40,
                [c, 103, 222],
                None,
            );
            p.team = 100 + (i as i64 / 2) * 100;
            p
        })
        .collect()
}

fn tiered(list: &[(i64, u8, f64)]) -> Vec<TieredItem> {
    list.iter()
        .map(|&(item_id, tier, pick_rate)| TieredItem {
            item_id,
            tier,
            pick_rate,
        })
        .collect()
}

fn arena_build() -> ArenaBuild {
    ArenaBuild {
        prismatic: tiered(&[
            (3152, 1, 0.044),
            (4645, 2, 0.189),
            (3165, 2, 0.099),
            (3135, 2, 0.087),
            (4629, 2, 0.058),
            (3102, 2, 0.053),
            (3157, 2, 0.048),
            (6653, 2, 0.038),
            (3089, 2, 0.033),
            (3116, 3, 0.167),
            (4628, 3, 0.107),
            (3285, 3, 0.104),
            (4637, 3, 0.100),
            (3003, 3, 0.095),
            (3071, 3, 0.089),
            (6655, 3, 0.067),
            (3011, 3, 0.048),
            (3118, 3, 0.047),
            (3100, 3, 0.045),
            (4646, 3, 0.043),
            (3504, 4, 0.049),
        ]),
        common: tiered(&[
            (3020, 2, 0.238),
            (3065, 2, 0.169),
            (3068, 2, 0.117),
            (3075, 2, 0.089),
            (3083, 2, 0.083),
            (3143, 2, 0.075),
            (3110, 2, 0.061),
            (3742, 2, 0.040),
            (3193, 3, 0.034),
            (3121, 3, 0.453),
            (3001, 3, 0.439),
            (3156, 3, 0.175),
            (6665, 3, 0.174),
            (3109, 3, 0.109),
            (2504, 3, 0.058),
            (3053, 3, 0.049),
            (3748, 4, 0.186),
        ]),
        starting: tiered(&[
            (1055, 3, 0.081),
            (3047, 3, 0.234),
            (3111, 3, 0.105),
            (3158, 4, 0.063),
            (3006, 4, 0.038),
        ]),
        skill_order: super::role_build(Role::Middle).skill_order,
    }
}

/// The champion's best augments. Ids come from the demo augment list
/// (`demo/content.rs`: eight per rarity from 9000, 9100 and 9200), so names
/// and icons resolve.
fn augments() -> Vec<AugmentTier> {
    let list: [(i64, u8, f64); 8] = [
        (9000, 1, 0.2447),
        (9101, 1, 0.1931),
        (9002, 2, 0.1602),
        (9203, 2, 0.1102),
        (9104, 2, 0.0950),
        (9005, 3, 0.0812),
        (9206, 3, 0.0420),
        (9107, 4, 0.0077),
    ];
    list.into_iter()
        .map(|(augment_id, tier, pick_rate)| AugmentTier {
            augment_id,
            tier,
            pick_rate,
        })
        .collect()
}

/// Tiers of three cards on screen, for the overlay scenes. The last one
/// has no tier for the champion and shows the one over all champions.
pub fn offers() -> Option<Offers> {
    let mayhem = match mode() {
        LiveMode::Classic => return None,
        LiveMode::Aram => true,
        LiveMode::Arena => false,
    };
    let cards = [(1, 0.2447, false), (2, 0.1602, false), (4, 0.0077, true)];
    Some(Offers {
        items: scene().is_some_and(|s| s == "arena_items"),
        cards: cards.map(|(tier, rate, all_champions)| {
            Some(Offer {
                tier,
                pick_rate: (!mayhem && !all_champions).then_some(rate),
                all_champions,
            })
        }),
        frame: Frame::FULL,
    })
}

/// True for `RIFTLIGHT_PAGE=post_game`: the game is over and the Live Game
/// page shows its summary.
pub fn post_game() -> bool {
    std::env::var("RIFTLIGHT_PAGE").is_ok_and(|p| p == "post_game")
}

/// End of game stats of the demo game: the player's team won. With
/// `RIFTLIGHT_DEMO_MATCH`, the game is that match of the demo history, so
/// the page shows its match details; without it, the game is not in the
/// history and the page shows the client's summary.
pub fn end_of_game() -> rl_engine::lcu::models::EogStatsBlock {
    use rl_engine::lcu::models::{EogPlayer, EogStatsBlock, EogTeam};
    let team = |team_id: i64, won: bool, list: &[(i64, rl_engine::stats::Role, usize)]| EogTeam {
        team_id,
        is_winning_team: won,
        is_player_team: won,
        stats: Default::default(),
        players: list
            .iter()
            .enumerate()
            .map(|(i, &(champion_id, _, name))| {
                let seed = (champion_id as usize + i * 7) % 11;
                let stats = [
                    ("CHAMPIONS_KILLED", 2 + seed),
                    ("NUM_DEATHS", 1 + (seed * 3) % 7),
                    ("ASSISTS", 4 + (seed * 5) % 12),
                    ("MINIONS_KILLED", 140 + seed * 9),
                    ("NEUTRAL_MINIONS_KILLED", if i == 1 { 120 } else { seed }),
                    ("GOLD_EARNED", 9_000 + seed * 650),
                    ("TOTAL_DAMAGE_DEALT_TO_CHAMPIONS", 11_000 + seed * 2_300),
                    ("LEVEL", 14 + seed % 5),
                    ("VISION_SCORE", 12 + seed * 3),
                    ("PERK0", 8010),
                    ("PERK_SUB_STYLE", 8400),
                ]
                .into_iter()
                .map(|(k, v)| (k.to_owned(), (v as u64).into()))
                .collect();
                EogPlayer {
                    puuid: if won && i == 2 {
                        ME_PUUID.to_owned()
                    } else {
                        format!("demo-puuid-{team_id}-{i}")
                    },
                    riot_id_game_name: NAMES[name].to_owned(),
                    riot_id_tag_line: "DEMO".to_owned(),
                    champion_id,
                    team_id,
                    // The summoner level; the champion level is a stat.
                    level: 60 + (seed * 37) as i64,
                    spell1_id: 4,
                    spell2_id: if i == 1 { 11 } else { 14 },
                    items: vec![3020, 6655, 3089, 4645, 0, 0, 3340],
                    is_local_player: won && i == 2,
                    stats,
                    ..EogPlayer::default()
                }
            })
            .collect(),
    };
    let eog = EogStatsBlock {
        // Not in the demo history, which starts at 7_100_000_000.
        game_id: 7_190_000_000,
        game_length: 1_847,
        game_mode: "CLASSIC".to_owned(),
        queue_type: "RANKED_SOLO_5x5".to_owned(),
        ranked: true,
        teams: vec![team(100, true, &MY_TEAM), team(200, false, &THEIR_TEAM)],
        ..EogStatsBlock::default()
    };
    if std::env::var("RIFTLIGHT_DEMO_MATCH").is_err() {
        return eog;
    }
    let game = super::profile::start_match();
    EogStatsBlock {
        game_id: game.game_id,
        game_length: game.duration_secs,
        game_mode: game.game_mode.clone(),
        ..eog
    }
}
