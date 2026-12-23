//! Champ select helpers: mode, turn, records, damage, favorites, scores.

use std::collections::{HashMap, HashSet};

use rl_engine::blitz::SynergyStats;
use rl_engine::blitz::{ChampionDamage, DamageShare, Role as BlitzRole};
use rl_engine::champ_select::*;
use rl_engine::lcu::models::{
    ActionType, ChampSelectAction, ChampSelectPlayer, ChampSelectSession, MatchHistory,
    MatchHistoryGame, MatchParticipant, ParticipantIdentity, ParticipantPlayer, ParticipantStats,
};
use rl_engine::stats::Role;

fn action(
    id: i64,
    cell: i64,
    kind: ActionType,
    champion: i64,
    done: bool,
    now: bool,
) -> ChampSelectAction {
    ChampSelectAction {
        id,
        actor_cell_id: cell,
        champion_id: champion,
        kind,
        completed: done,
        is_in_progress: now,
        ..ChampSelectAction::default()
    }
}

fn session(actions: Vec<Vec<ChampSelectAction>>) -> ChampSelectSession {
    ChampSelectSession {
        local_player_cell_id: 2,
        actions,
        ..ChampSelectSession::default()
    }
}

#[test]
fn modes_follow_the_queue() {
    assert_eq!(
        SelectMode::from_queue(Some(420), false),
        SelectMode::Classic
    );
    assert_eq!(SelectMode::from_queue(Some(450), true), SelectMode::Aram);
    assert_eq!(
        SelectMode::from_queue(Some(2400), true),
        SelectMode::AramMayhem
    );
    assert_eq!(SelectMode::from_queue(Some(1700), false), SelectMode::Arena);
    assert_eq!(SelectMode::from_queue(Some(9999), true), SelectMode::Aram);
    assert_eq!(SelectMode::from_queue(None, false), SelectMode::Classic);
    assert!(SelectMode::AramMayhem.is_aram());
}

#[test]
fn my_action_prefers_the_one_in_progress() {
    let s = session(vec![
        vec![
            action(1, 2, ActionType::Ban, 238, true, false),
            action(2, 3, ActionType::Ban, 0, false, true),
        ],
        vec![action(3, 2, ActionType::Pick, 103, false, false)],
    ]);
    let a = my_action(&s).expect("next pick");
    assert_eq!(
        (a.action_id, a.kind, a.champion_id, a.in_progress),
        (3, TurnKind::Pick, 103, false)
    );

    let s = session(vec![vec![
        action(5, 2, ActionType::Pick, 0, false, false),
        action(6, 2, ActionType::Ban, 64, false, true),
    ]]);
    let a = my_action(&s).expect("ban");
    assert_eq!(
        (a.action_id, a.kind, a.in_progress),
        (6, TurnKind::Ban, true)
    );

    let mut spectating = s.clone();
    spectating.is_spectating = true;
    assert_eq!(my_action(&spectating), None);
}

#[test]
fn completed_actions_skip_seen_and_others() {
    let s = session(vec![vec![
        action(1, 2, ActionType::Ban, 238, true, false),
        action(2, 2, ActionType::Pick, 103, true, false),
        action(3, 4, ActionType::Pick, 64, true, false),
        action(4, 2, ActionType::TenBansReveal, 0, true, false),
    ]]);
    let done = completed_actions(&s, &HashSet::from([2]));
    assert_eq!(done, vec![(1, TurnKind::Ban, 238)]);
}

#[test]
fn favorites_go_first_once() {
    let mut list = vec![1, 2];
    assert!(add_favorite(&mut list, 3));
    assert_eq!(list, vec![3, 1, 2]);
    assert!(!add_favorite(&mut list, 1));
    assert!(!add_favorite(&mut list, 0));
    for c in 10..30 {
        add_favorite(&mut list, c);
    }
    assert_eq!(list.len(), MAX_FAVORITES);
    assert_eq!(list[0], 29);
}

fn game(puuid: &str, champion: i64, win: bool, k: i64, d: i64, a: i64) -> MatchHistoryGame {
    MatchHistoryGame {
        participants: vec![MatchParticipant {
            participant_id: 1,
            champion_id: champion,
            stats: ParticipantStats {
                win,
                kills: k,
                deaths: d,
                assists: a,
                ..ParticipantStats::default()
            },
            ..MatchParticipant::default()
        }],
        participant_identities: vec![ParticipantIdentity {
            participant_id: 1,
            player: ParticipantPlayer {
                puuid: puuid.to_owned(),
                ..ParticipantPlayer::default()
            },
        }],
        ..MatchHistoryGame::default()
    }
}

#[test]
fn records_group_recent_games_by_champion() {
    let mut history = MatchHistory::default();
    history.games.games = vec![
        game("me", 103, true, 5, 2, 7),
        game("me", 103, false, 1, 4, 3),
        game("me", 64, true, 8, 1, 4),
        game("someone-else", 99, true, 1, 1, 1),
    ];
    let records = records_from_history(&history, "me");
    assert_eq!(records.len(), 2);
    let ahri = records[0];
    assert_eq!(
        (ahri.champion_id, ahri.games, ahri.wins, ahri.losses()),
        (103, 2, 1, 1)
    );
    assert!((ahri.win_rate() - 0.5).abs() < 1e-9);
    assert!((ahri.kda() - 16.0 / 6.0).abs() < 1e-9);
    assert_eq!(ahri.averages(), (3.0, 3.0, 5.0));
    assert_eq!(ahri.role, None);

    // The role played most, for the champion it was played on.
    for (index, lane) in ["TOP", "JUNGLE"].into_iter().enumerate() {
        history.games.games[index].participants[0].timeline.lane = lane.to_owned();
    }
    let mut again = game("me", 103, true, 0, 0, 0);
    again.participants[0].timeline.lane = "JUNGLE".to_owned();
    history.games.games.push(again);
    let with_roles = records_from_history(&history, "me");
    assert_eq!(with_roles[0].role, Some(Role::Jungle));
    assert_eq!(with_roles[1].role, None);

    let insight = PlayerInsight {
        recent: records,
        masteries: HashMap::from([(64, 5)]),
    };
    assert!((insight.comfort(103) - 0.4).abs() < 1e-9);
    assert!((insight.comfort(64) - 0.5).abs() < 1e-9);
    assert_eq!(insight.comfort(1), 0.0);
}

fn meta(
    champion: i64,
    role: Option<BlitzRole>,
    games: u64,
    prev: Option<f64>,
    dmg: Option<(f64, f64, f64)>,
) -> ChampionDamage {
    ChampionDamage {
        champion_id: champion,
        role,
        games,
        win_rate: 0.52,
        previous_win_rate: prev,
        damage: dmg.and_then(|(p, m, t)| DamageShare::from_totals(p, m, t)),
    }
}

#[test]
fn meta_prefers_the_all_row_for_damage() {
    let rows = vec![
        meta(
            103,
            Some(BlitzRole::Middle),
            9000,
            Some(0.50),
            Some((0.0, 1.0, 0.0)),
        ),
        meta(103, None, 100, Some(0.51), Some((1.0, 1.0, 0.0))),
        meta(67, Some(BlitzRole::Bottom), 10, None, Some((3.0, 0.0, 1.0))),
        meta(67, Some(BlitzRole::Top), 50, None, Some((1.0, 0.0, 0.0))),
    ];
    let m = SelectMeta::from_rows(&rows);
    assert!((m.damage[&103].physical - 0.5).abs() < 1e-9);
    assert!((m.damage[&67].physical - 1.0).abs() < 1e-9);
    assert!((m.win_rate_change(103, Some(Role::Middle)).unwrap() - 0.02).abs() < 1e-9);
    assert!((m.win_rate_change(103, Some(Role::Top)).unwrap() - 0.01).abs() < 1e-9);
    assert_eq!(m.win_rate_change(67, Some(Role::Bottom)), None);
}

#[test]
fn team_damage_averages_known_champions() {
    let damage = HashMap::from([
        (
            1,
            DamageShare {
                physical: 1.0,
                magic: 0.0,
                true_damage: 0.0,
            },
        ),
        (
            2,
            DamageShare {
                physical: 0.0,
                magic: 0.8,
                true_damage: 0.2,
            },
        ),
    ]);
    let team = team_damage(&[1, 2, 3, 0], &damage).expect("known");
    assert!((team.physical - 0.5).abs() < 1e-9);
    assert!((team.magic - 0.4).abs() < 1e-9);
    assert_eq!(team_damage(&[3], &damage), None);
    assert_eq!(damage_percents(&team), (50, 40, 10));
    let odd = DamageShare {
        physical: 0.335,
        magic: 0.335,
        true_damage: 0.33,
    };
    let (ad, ap, tr) = damage_percents(&odd);
    assert_eq!(ad + ap + tr, 100);
    assert_eq!(
        damage_message("Our team", &team),
        "Our team damage: 50% AD, 40% AP, 10% true"
    );
}

#[test]
fn weights_stay_at_one_hundred() {
    let mut w = SuggestionWeights::default();
    assert_eq!(w.preset(), Some(WeightPreset::Balanced));
    w.set(WeightKind::Meta, 40);
    let total: u32 = WeightKind::ALL.iter().map(|&k| w.get(k)).sum();
    assert_eq!(total, 100);
    assert_eq!(w.meta, 40);
    assert_eq!(w.preset(), None);

    // Locked parts keep their value; the rest is capped by what they leave.
    let mut w = SuggestionWeights::default();
    w.toggle_lock(WeightKind::Comfort);
    w.set(WeightKind::Counter, 90);
    assert_eq!(w.comfort, 30);
    assert_eq!(w.counter, 70);
    assert_eq!(w.meta + w.team_fit, 0);
    for preset in WeightPreset::ALL {
        let p = preset.weights();
        assert_eq!(
            p.meta + p.counter + p.team_fit + p.comfort,
            100,
            "{preset:?}"
        );
        assert_eq!(p.preset(), Some(preset));
    }
}

#[test]
fn scores_reward_counters_and_comfort() {
    let strong = Candidate {
        champion_id: 10,
        meta: 0.5,
        strong_against: vec![20],
        weak_against: vec![],
    };
    let weak = Candidate {
        champion_id: 11,
        meta: 0.5,
        strong_against: vec![],
        weak_against: vec![20],
    };
    let ctx = SuggestionContext {
        enemies: vec![20],
        lane_opponent: Some(20),
        comfort: HashMap::from([(11, 1.0)]),
        ..SuggestionContext::default()
    };
    let hard = WeightPreset::HardCounter.weights();
    assert!(pick_score(&strong, &ctx, &hard) > pick_score(&weak, &ctx, &hard));
    let one_trick = WeightPreset::OneTrick.weights();
    assert!(pick_score(&weak, &ctx, &one_trick) > pick_score(&strong, &ctx, &one_trick));
    let s = pick_score(&strong, &ctx, &hard);
    assert!((0.0..=100.0).contains(&s));

    let ranked = rank_candidates(&[weak.clone(), strong.clone()], |c| {
        pick_score(c, &ctx, &hard)
    });
    assert_eq!(ranked[0].0.champion_id, 10);

    // Bans: a champion strong against our declared allies is a bigger threat.
    let ban_ctx = SuggestionContext {
        allies: vec![20],
        ..SuggestionContext::default()
    };
    let w = SuggestionWeights::default();
    assert!(ban_score(&strong, &ban_ctx, &w) > ban_score(&weak, &ban_ctx, &w));
}

// ---------------------------------------------------------------- synergies

fn ally(cell: i64, champion: i64, position: &str) -> ChampSelectPlayer {
    ChampSelectPlayer {
        cell_id: cell,
        champion_id: champion,
        assigned_position: position.into(),
        ..ChampSelectPlayer::default()
    }
}

#[test]
fn synergy_allies_skip_me_empty_picks_and_my_role() {
    let mut s = session(Vec::new());
    s.my_team = vec![
        ally(0, 62, "top"),
        ally(1, 0, "jungle"),
        ally(2, 103, "middle"),
        ally(3, 22, "bottom"),
        ally(4, 412, "middle"),
        ally(5, 99, ""),
    ];
    assert_eq!(
        synergy_allies(&s, Some(Role::Middle)),
        vec![(62, Role::Top), (22, Role::Bottom)]
    );
    assert!(synergy_allies(&s, None).is_empty());
}

#[test]
fn synergy_entries_sort_by_tier_then_win_rate() {
    let row = |ally_id, games, win_rate, tier| SynergyStats {
        ally_id,
        ally_role: None,
        games,
        win_rate,
        win_rate_delta: 0.0,
        tier,
        patch: String::new(),
    };
    let entries = synergy_entries(&[
        row(1, 500, 0.55, Some(2)),
        row(2, 300, 0.60, None),
        row(3, 800, 0.52, Some(1)),
        row(4, 900, 0.58, Some(2)),
        row(5, 0, 0.90, Some(1)),
    ]);
    let ids: Vec<i64> = entries.iter().map(|e| e.champion_id).collect();
    assert_eq!(ids, vec![3, 4, 1, 2]);
    assert_eq!(entries[0].games, 800);
    assert!((entries[0].win_rate - 0.52).abs() < 1e-9);
}
