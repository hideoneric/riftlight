//! Demo champion select. `RIFTLIGHT_DEMO_STATE` picks the moment shown, so
//! hover popups and menus can be screenshot without clicks:
//!
//! | state | shows |
//! |---|---|
//! | `bans` | ban turn: bans tier list, favorite bans, ban suggestions |
//! | `bans-tooltip` | the champion popup of a tier list row |
//! | `bans-hover` | a hovered ban suggestion |
//! | `picks` | pick turn: picks tier list, synergies, pick suggestions |
//! | `picks-tooltip` | the champion popup in the pick turn |
//! | `picks-weights` | the suggestion weights popover |
//! | `builds` (default) | the locked pick's build variants |
//! | `lock-in` | a hovered pick with the Lock in button |
//! | `player-stats` | builds, with every player's champion record |
//! | `enemy-menu` | the menu of an enemy card |
//! | `player-champions` | the most played champions popup of a card |
//! | `aram-pick`, `aram-builds` | ARAM choice and build |
//! | `mayhem-pick`, `mayhem-builds` | ARAM Mayhem choice and build |
//! | `arena`, `arena-hover`, `arena-builds` | Arena suggestions and build |
//!
//! Everything is invented. Champion and item ids are the game's public ids
//! so icons resolve.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use rl_engine::blitz::DamageShare;
use rl_engine::champ_select::{
    ArenaBuild, ArenaChampion, ArenaData, ArenaItem, ArenaTrio, ChampionRecord, MyAction,
    PlayerInsight, SelectMeta, SelectMode, SynergyEntry, SynergyList, TurnKind,
};
use rl_engine::lcu::models::ChampSelectTrade;
use rl_engine::planner::MyPick;
use rl_engine::stats::{Role, TierGrade};
use rl_engine::{ChampSelectMember, ChampSelectView, MemberRank, Settings};

use super::{CHAMPIONS, ME_TAG, MY_TEAM, NAMES, THEIR_TEAM, rank, role_build, sourced};
use crate::views::champ_select::{BuildSort, Hover, Menu, PresetState, Tab};

/// The state named by `RIFTLIGHT_DEMO_STATE`, `builds` when unset.
pub fn state() -> String {
    std::env::var("RIFTLIGHT_DEMO_STATE")
        .ok()
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "builds".to_owned())
}

/// True when `RIFTLIGHT_DEMO_STATE` is set. The page then ignores the real
/// mouse for hover states, so a cursor over the window cannot change a
/// screenshot.
pub fn hover_frozen() -> bool {
    std::env::var("RIFTLIGHT_DEMO_STATE").is_ok_and(|s| !s.trim().is_empty())
}

/// Page state for the current demo state.
pub fn page_state() -> PresetState {
    preset_for(&state())
}

fn preset_for(state: &str) -> PresetState {
    let mut p = PresetState::default();
    match state {
        "picks" | "arena" => p.tab = Some(Tab::Suggestions),
        "bans" => {
            // The reference shows the mouse on the first favorite ban.
            p.tab = Some(Tab::Suggestions);
            // The scrolled screenshot (bans-2) has the mouse elsewhere.
            if crate::demo::profile::scroll_margin() == gpui::px(0.) {
                p.hover = Some(Hover::Favorite(238));
            }
        }
        "bans-tooltip" | "picks-tooltip" => {
            p.tab = Some(Tab::Suggestions);
            p.hover = Some(Hover::TierRow(if state == "bans-tooltip" {
                103
            } else {
                134
            }));
        }
        "bans-hover" => {
            p.tab = Some(Tab::Suggestions);
            p.hover = Some(Hover::Suggestion(0));
        }
        "picks-weights" => {
            p.tab = Some(Tab::Suggestions);
            p.menu = Some(Menu::Weights);
        }
        "enemy-menu" => {
            p.tab = Some(Tab::Suggestions);
            p.enemy_menu = Some(0);
        }
        "player-champions" => {
            p.tab = Some(Tab::Suggestions);
            p.hover = Some(Hover::PlayerChampions(0, 2));
        }
        "arena-hover" => {
            p.tab = Some(Tab::Suggestions);
            p.hover = Some(Hover::ArenaRow(0, 50));
        }
        "builds" | "player-stats" | "aram-builds" | "mayhem-builds" | "arena-builds" => {
            p.tab = Some(Tab::Builds);
            p.sort = Some(BuildSort::Common);
        }
        "lock-in" => p.tab = Some(Tab::Builds),
        _ => {}
    }
    p
}

/// Favorites and the focus switch as a player who used the page before.
pub fn adjust_settings(settings: &mut Settings) {
    let cs = &mut settings.champ_select;
    cs.focus_window = true;
    cs.favorite_bans = vec![238, 157, 875, 64, 122, 254];
    cs.favorite_picks = vec![103, 134, 61, 99, 1, 238];
    cs.favorite_arena = vec![122, 25, 89, 54];
}

/// The champ select of the current demo state.
pub fn view() -> ChampSelectView {
    view_for(&state())
}

/// Applies a ban or pick click to the demo draft the way the client would:
/// it hovers the champion in the action that runs and, with `complete`,
/// bans or locks it in. Returns what happened ("Hovered", "Banned",
/// "Locked in"), or `None` when no ban or pick turn runs.
pub fn apply_action(
    view: &mut ChampSelectView,
    champion_id: i64,
    complete: bool,
) -> Option<&'static str> {
    let action = view.my_action.as_mut().filter(|a| a.in_progress)?;
    action.champion_id = champion_id;
    let kind = action.kind;
    if kind == TurnKind::Pick {
        if let Some(me) = view.my_team.iter_mut().find(|m| m.is_local) {
            me.champion_id = champion_id;
            me.locked = complete;
        }
        let assigned_role = view.my_role;
        let cell_id = view.my_pick.map_or(0, |p| p.cell_id);
        view.my_pick = Some(MyPick {
            cell_id,
            champion_id,
            locked: complete,
            assigned_role,
        });
    }
    if !complete {
        return Some("Hovered");
    }
    view.my_action = None;
    Some(match kind {
        TurnKind::Ban => {
            view.my_bans.push(champion_id);
            "Banned"
        }
        TurnKind::Pick => "Locked in",
    })
}

/// The champ select of a demo state.
pub fn view_for(state: &str) -> ChampSelectView {
    match state {
        "bans" | "bans-tooltip" | "bans-hover" => classic(Stage::Bans),
        "picks" | "picks-tooltip" | "picks-weights" => classic(Stage::Picks),
        "enemy-menu" | "player-champions" => classic(Stage::LatePicks),
        "lock-in" => classic(Stage::LockIn),
        "player-stats" => classic(Stage::Stats),
        "aram-pick" => aram(SelectMode::Aram, false),
        "aram-builds" => aram(SelectMode::Aram, true),
        "mayhem-pick" => aram(SelectMode::AramMayhem, false),
        "mayhem-builds" => aram(SelectMode::AramMayhem, true),
        "arena" | "arena-hover" => arena(false),
        "arena-builds" => arena(true),
        _ => classic(Stage::Builds),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stage {
    Bans,
    /// The pick turn after one ally picked.
    Picks,
    /// Later in the pick turn: two allies and one enemy picked.
    LatePicks,
    LockIn,
    Builds,
    Stats,
}

/// Damage split per champion: (physical, magic, true).
fn damage_of(champion_id: i64) -> DamageShare {
    let (p, m, t) = match champion_id {
        103 | 134 | 61 | 99 | 1 | 25 | 117 => (0.06, 0.9, 0.04),
        89 | 111 | 412 => (0.3, 0.55, 0.15),
        122 | 86 | 24 => (0.72, 0.03, 0.25),
        516 | 54 | 113 => (0.35, 0.55, 0.1),
        254 | 64 | 104 | 234 | 875 | 157 | 238 => (0.85, 0.05, 0.1),
        145 => (0.55, 0.4, 0.05),
        _ => (0.88, 0.07, 0.05),
    };
    DamageShare {
        physical: p,
        magic: m,
        true_damage: t,
    }
}

fn meta() -> Arc<SelectMeta> {
    let mut meta = SelectMeta::default();
    for (i, &(id, _, _)) in CHAMPIONS.iter().enumerate() {
        meta.damage.insert(id, damage_of(id));
        meta.win_rate.insert(id, 0.44 + (i * 7 % 13) as f64 / 100.);
        for role in Role::ALL {
            let delta = ((i * 5 % 9) as f64 - 4.0) / 1000.;
            meta.win_rate_change.insert((id, Some(role)), delta);
        }
    }
    Arc::new(meta)
}

fn record(champion_id: i64, games: u32, wins: u32, seed: i64) -> ChampionRecord {
    ChampionRecord {
        champion_id,
        games,
        wins,
        kills: i64::from(games) * (4 + seed % 4),
        deaths: i64::from(games) * (3 + seed % 3),
        assists: i64::from(games) * (6 + seed % 5),
        role: Some(match champion_id {
            122 | 86 | 24 | 516 => Role::Top,
            64 | 254 | 234 | 104 => Role::Jungle,
            222 | 145 | 81 | 51 => Role::Bottom,
            412 | 89 | 111 | 117 => Role::Utility,
            _ => Role::Middle,
        }),
    }
}

fn top_champions(seed: usize) -> Vec<ChampionRecord> {
    let pools: [[i64; 4]; 5] = [
        [122, 86, 24, 516],
        [64, 254, 234, 104],
        [134, 61, 99, 103],
        [222, 145, 81, 51],
        [412, 89, 111, 117],
    ];
    pools[seed % 5]
        .iter()
        .enumerate()
        .map(|(i, &c)| {
            let games = [83, 10, 4, 2][i];
            record(c, games, games * [66, 50, 50, 50][i] / 100, i as i64)
        })
        .collect()
}

fn insight() -> Arc<PlayerInsight> {
    Arc::new(PlayerInsight {
        recent: vec![
            record(103, 9, 6, 1),
            record(134, 5, 3, 2),
            record(61, 3, 1, 3),
        ],
        masteries: HashMap::from([(103, 12), (134, 7), (61, 4), (99, 2), (1, 9)]),
    })
}

fn spells(role: Role) -> (u64, u64) {
    match role {
        Role::Top => (4, 12),
        Role::Jungle => (11, 4),
        Role::Middle => (4, 14),
        Role::Bottom => (7, 4),
        Role::Utility => (4, 3),
    }
}

fn base(mode: SelectMode, queue: i64) -> ChampSelectView {
    ChampSelectView {
        phase: "BAN_PICK".to_owned(),
        time_left: Duration::from_secs(27),
        received_at: Instant::now(),
        queue_id: Some(queue),
        my_team: Vec::new(),
        their_team: Vec::new(),
        my_bans: Vec::new(),
        their_bans: Vec::new(),
        my_pick: None,
        my_role: Some(Role::Middle),
        my_build: None,
        my_variants: Vec::new(),
        mode,
        my_action: None,
        bench: Vec::new(),
        pickable: Vec::new(),
        rerolls_remaining: 0,
        trades: Vec::new(),
        meta: meta(),
        local_insight: Some(insight()),
        synergies: Vec::new(),
        arena: None,
    }
}

fn variants(role: Role) -> Vec<rl_engine::SourcedBuild> {
    vec![
        sourced(role, &["AP"], 7_688, 0.493),
        sourced(role, &["Burst"], 5_832, 0.512),
        sourced(role, &["Poke"], 1_068, 0.531),
    ]
}

/// A ranked draft at one stage.
fn classic(stage: Stage) -> ChampSelectView {
    let mut view = base(SelectMode::Classic, 420);
    let ranks = [
        rank("PLATINUM", "II", 42),
        rank("GOLD", "III", 17),
        rank("DIAMOND", "IV", 63),
    ];
    // Which allies picked, and how many enemies (in order).
    let (ally_picked, enemy_picks): (&[usize], usize) = match stage {
        Stage::Bans => (&[], 0),
        Stage::Picks => (&[3], 0),
        Stage::LatePicks => (&[3, 4], 1),
        Stage::LockIn => (&[0, 1, 3, 4], 4),
        Stage::Builds | Stage::Stats => (&[0, 1, 2, 3, 4], 5),
    };
    let with_stats = stage == Stage::Stats;
    view.my_team = MY_TEAM
        .iter()
        .enumerate()
        .map(|(i, &(champion_id, role, name))| {
            let local = i == 2;
            let picked = ally_picked.contains(&i) || (local && stage == Stage::LockIn);
            let champion = if picked { champion_id } else { 0 };
            ChampSelectMember {
                cell_id: i as i64,
                champion_id: champion,
                locked: picked && !(local && stage == Stage::LockIn),
                assigned_position: Some(role),
                display_name: Some(format!(
                    "{}#{}",
                    NAMES[name],
                    if local { ME_TAG } else { "EUW" }
                )),
                puuid: format!("demo-puuid-{i}"),
                // Three ranked players, one unranked, one still loading.
                rank: match i {
                    0..3 => MemberRank::Ranked(ranks[i].clone()),
                    3 => MemberRank::Unranked,
                    _ => MemberRank::Loading,
                },
                spells: spells(role),
                is_local: local,
                mastery: Some(if champion > 0 {
                    [3, 8, 12, 56, 5][i]
                } else {
                    0
                }),
                record: (champion > 0 && (with_stats || local))
                    .then(|| record(champion, [6, 11, 9, 4, 7][i], [3, 7, 6, 2, 4][i], i as i64)),
                top_champions: if i < 3 { top_champions(i) } else { Vec::new() },
            }
        })
        .collect();
    view.their_team = THEIR_TEAM
        .iter()
        .enumerate()
        .map(|(i, &(champion_id, role, name))| {
            let champion = if i < enemy_picks { champion_id } else { 0 };
            ChampSelectMember {
                cell_id: 5 + i as i64,
                champion_id: champion,
                locked: champion > 0,
                // The client hides enemy positions; the demo shows a matchup
                // once the draft is done.
                assigned_position: matches!(stage, Stage::Builds | Stage::Stats).then_some(role),
                // Enemies stay hidden, with no stats, until the stats stage.
                display_name: with_stats.then(|| NAMES[name].to_owned()),
                puuid: String::new(),
                rank: MemberRank::Unknown,
                spells: (0, 0),
                is_local: false,
                mastery: (champion > 0 && with_stats).then_some([17, 3, 9, 21, 6][i]),
                record: (champion > 0 && with_stats)
                    .then(|| record(champion, [3, 8, 5, 2, 6][i], [2, 4, 3, 1, 3][i], i as i64)),
                top_champions: Vec::new(),
            }
        })
        .collect();
    match stage {
        Stage::Bans => {
            view.my_action = Some(MyAction {
                action_id: 3,
                kind: TurnKind::Ban,
                champion_id: 0,
                in_progress: true,
            });
        }
        Stage::Picks | Stage::LatePicks => {
            view.my_bans = vec![24, 516, 113];
            view.their_bans = vec![51, 21, 117];
            view.my_action = Some(MyAction {
                action_id: 12,
                kind: TurnKind::Pick,
                champion_id: 0,
                in_progress: true,
            });
            view.synergies = vec![
                SynergyList {
                    with_champion: 222,
                    entries: vec![
                        synergy(64, 256, 0.643),
                        synergy(254, 105, 0.619),
                        synergy(134, 58, 0.569),
                        synergy(61, 44, 0.551),
                        synergy(1, 31, 0.534),
                    ],
                },
                SynergyList {
                    with_champion: 412,
                    entries: vec![
                        synergy(61, 249, 0.598),
                        synergy(134, 243, 0.588),
                        synergy(99, 468, 0.583),
                    ],
                },
            ];
            if stage == Stage::Picks {
                view.synergies.truncate(1);
            }
        }
        Stage::LockIn => {
            view.my_bans = vec![238, 157, 875];
            view.their_bans = vec![81, 99, 516];
            view.my_action = Some(MyAction {
                action_id: 12,
                kind: TurnKind::Pick,
                champion_id: 103,
                in_progress: true,
            });
            view.my_pick = Some(MyPick {
                cell_id: 2,
                champion_id: 103,
                locked: false,
                assigned_role: Some(Role::Middle),
            });
            view.my_variants = variants(Role::Middle);
            view.my_build = view.my_variants.first().cloned();
        }
        Stage::Builds | Stage::Stats => {
            view.phase = "FINALIZATION".to_owned();
            view.my_bans = vec![238, 157, 875];
            view.their_bans = vec![81, 99, 516];
            view.my_pick = Some(MyPick {
                cell_id: 2,
                champion_id: 103,
                locked: true,
                assigned_role: Some(Role::Middle),
            });
            view.my_variants = variants(Role::Middle);
            view.my_build = view.my_variants.first().cloned();
        }
    }
    view
}

fn synergy(champion_id: i64, games: u64, win_rate: f64) -> SynergyEntry {
    SynergyEntry {
        champion_id,
        games,
        win_rate,
    }
}

/// ARAM or ARAM Mayhem: a choice of two champions, or the build after it.
fn aram(mode: SelectMode, builds: bool) -> ChampSelectView {
    let queue = if mode == SelectMode::AramMayhem {
        2400
    } else {
        450
    };
    let mut view = base(mode, queue);
    view.my_role = None;
    let mine = if builds { 238 } else { 0 };
    let teammates = [(54, 0), (0, 1), (21, 2), (86, 3), (mine, 4)];
    view.my_team = teammates
        .iter()
        .enumerate()
        .map(|(i, &(champion_id, name))| ChampSelectMember {
            cell_id: i as i64,
            champion_id,
            locked: false,
            assigned_position: None,
            display_name: Some(format!(
                "{}#{}",
                NAMES[10 + name],
                if i == 4 { ME_TAG } else { "EUW" }
            )),
            puuid: format!("demo-puuid-aram-{i}"),
            rank: if i % 2 == 1 {
                MemberRank::Ranked(rank("GOLD", ["IV", "III"][i / 3], 22))
            } else {
                MemberRank::Unranked
            },
            spells: (4, 32),
            is_local: i == 4,
            mastery: Some([4, 0, 7, 3, 0][i]),
            record: None,
            top_champions: Vec::new(),
        })
        .collect();
    view.their_team = (0..5)
        .map(|i| ChampSelectMember {
            cell_id: 5 + i,
            champion_id: 0,
            locked: false,
            assigned_position: None,
            display_name: None,
            puuid: String::new(),
            rank: MemberRank::Unknown,
            spells: (0, 0),
            is_local: false,
            mastery: None,
            record: None,
            top_champions: Vec::new(),
        })
        .collect();
    view.bench = vec![25, 111, 117, 104, 89];
    view.rerolls_remaining = 1;
    view.trades = vec![
        trade(1, 0, "AVAILABLE"),
        trade(2, 2, "AVAILABLE"),
        trade(3, 3, "BUSY"),
    ];
    if builds {
        view.my_pick = Some(MyPick {
            cell_id: 4,
            champion_id: 238,
            locked: true,
            assigned_role: None,
        });
        let mut list = variants(Role::Middle);
        for (b, tags) in list.iter_mut().zip(["Lethality", "Crit", "AD"]) {
            b.name_tags = vec![tags.to_owned()];
        }
        view.my_variants = list;
        view.my_build = view.my_variants.first().cloned();
        view.phase = "FINALIZATION".to_owned();
    } else {
        view.pickable = vec![157, 238];
    }
    view
}

fn trade(id: i64, cell_id: i64, state: &str) -> ChampSelectTrade {
    ChampSelectTrade {
        id,
        cell_id,
        state: state.to_owned(),
    }
}

fn arena_champion(
    champion_id: i64,
    tier: TierGrade,
    games: u64,
    first: f64,
    avg: f64,
) -> ArenaChampion {
    ArenaChampion {
        champion_id,
        tier,
        games,
        first_rate: first,
        avg_place: avg,
    }
}

fn arena_item(item_id: i64, pick_rate: f64, tier: TierGrade) -> ArenaItem {
    ArenaItem {
        item_id,
        pick_rate,
        tier,
    }
}

/// Arena: suggestions, or the build of the hovered champion.
fn arena(builds: bool) -> ChampSelectView {
    use TierGrade::*;
    let mut view = base(SelectMode::Arena, 1700);
    view.my_role = None;
    view.my_team = (0..2)
        .map(|i| ChampSelectMember {
            cell_id: i,
            // The teammate has picked Leona.
            champion_id: match i {
                0 if builds => 50,
                1 => 89,
                _ => 0,
            },
            locked: false,
            assigned_position: None,
            display_name: None,
            puuid: String::new(),
            rank: MemberRank::Unknown,
            spells: (0, 0),
            is_local: i == 0,
            mastery: None,
            record: None,
            top_champions: Vec::new(),
        })
        .collect();
    view.their_team = (2..12)
        .map(|i| ChampSelectMember {
            cell_id: i,
            champion_id: 0,
            locked: false,
            assigned_position: None,
            display_name: None,
            puuid: String::new(),
            rank: MemberRank::Unknown,
            spells: (0, 0),
            is_local: false,
            mastery: None,
            record: None,
            top_champions: Vec::new(),
        })
        .collect();
    if builds {
        view.my_pick = Some(MyPick {
            cell_id: 0,
            champion_id: 50,
            locked: false,
            assigned_role: None,
        });
        view.my_action = Some(MyAction {
            action_id: 1,
            kind: TurnKind::Pick,
            champion_id: 50,
            in_progress: true,
        });
    }
    let build = role_build(Role::Utility);
    view.arena = Some(Arc::new(ArenaData {
        crowd_favorites: vec![
            arena_champion(50, S, 22_729, 0.16, 3.3),
            arena_champion(8, A, 19_226, 0.18, 3.5),
            arena_champion(54, A, 18_610, 0.17, 3.5),
            arena_champion(77, B, 14_390, 0.16, 3.5),
            arena_champion(268, B, 12_431, 0.15, 3.6),
        ],
        best_champions: vec![
            arena_champion(526, S, 15_726, 0.23, 3.2),
            arena_champion(102, S, 18_091, 0.23, 3.2),
            arena_champion(14, A, 22_604, 0.22, 3.2),
            arena_champion(888, A, 11_291, 0.21, 3.3),
            arena_champion(44, A, 10_267, 0.21, 3.3),
            arena_champion(32, B, 17_581, 0.21, 3.3),
        ],
        teammate: Some(89),
        synergies: vec![
            arena_champion(50, S, 1_204, 0.25, 2.9),
            arena_champion(25, A, 2_318, 0.21, 3.1),
            arena_champion(12, A, 986, 0.20, 3.2),
            arena_champion(117, B, 1_755, 0.17, 3.4),
            arena_champion(86, B, 1_102, 0.16, 3.5),
        ],
        trios: [
            ([86, 25, 99], S, 0.33, 2.8),
            ([122, 1, 89], A, 0.27, 3.3),
            ([24, 117, 54], A, 0.24, 3.3),
            ([64, 61, 412], B, 0.21, 3.4),
            ([875, 134, 111], B, 0.14, 3.4),
            ([516, 222, 25], C, 0.12, 3.5),
            ([157, 103, 89], C, 0.11, 3.5),
            ([254, 99, 117], C, 0.10, 3.5),
        ]
        .into_iter()
        .map(|(champions, tier, first_rate, avg_place)| ArenaTrio {
            champions,
            tier,
            first_rate,
            avg_place,
        })
        .collect(),
        build: builds.then(|| ArenaBuild {
            prismatics: vec![
                arena_item(4005, 0.034, S),
                arena_item(3190, 0.141, A),
                arena_item(6617, 0.096, A),
                arena_item(3107, 0.080, B),
                arena_item(2065, 0.064, A),
                arena_item(3504, 0.270, B),
                arena_item(6620, 0.246, B),
            ],
            common: vec![
                arena_item(3109, 0.144, A),
                arena_item(3050, 0.109, B),
                arena_item(3222, 0.091, B),
                arena_item(3001, 0.062, A),
                arena_item(3065, 0.061, B),
                arena_item(3075, 0.041, B),
                arena_item(3143, 0.037, B),
            ],
            starting: vec![
                arena_item(3009, 0.303, B),
                arena_item(3047, 0.167, B),
                arena_item(3111, 0.062, B),
            ],
            skill_order: build.skill_order,
        }),
        ..ArenaData::default()
    }));
    view
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_state_builds_a_view() {
        for state in [
            "bans",
            "bans-tooltip",
            "bans-hover",
            "picks",
            "picks-tooltip",
            "picks-weights",
            "builds",
            "lock-in",
            "player-stats",
            "enemy-menu",
            "player-champions",
            "aram-pick",
            "aram-builds",
            "mayhem-pick",
            "mayhem-builds",
            "arena",
            "arena-hover",
            "arena-builds",
        ] {
            let view = view_for(state);
            assert!(!view.my_team.is_empty(), "{state}");
            let preset = preset_for(state);
            assert!(preset.tab.is_some() || state.ends_with("-pick"), "{state}");
        }
        assert_eq!(
            view_for("bans").my_action.map(|a| a.kind),
            Some(TurnKind::Ban)
        );
        assert_eq!(view_for("aram-pick").pickable.len(), 2);
    }

    #[test]
    fn a_ban_click_hovers_and_the_button_bans() {
        let mut view = view_for("bans");
        // The click on a suggestion hovers the ban; nothing is banned yet.
        assert_eq!(apply_action(&mut view, 238, false), Some("Hovered"));
        let action = view.my_action.expect("the ban turn still runs");
        assert_eq!((action.kind, action.champion_id), (TurnKind::Ban, 238));
        assert!(view.my_bans.is_empty());
        assert!(view.my_pick.is_none(), "a ban hover is not a pick");
        // The header's Ban button completes it.
        assert_eq!(apply_action(&mut view, 238, true), Some("Banned"));
        assert_eq!(view.my_bans, [238]);
        assert!(view.my_action.is_none());
        assert_eq!(apply_action(&mut view, 157, false), None);
    }
}
