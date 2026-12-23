//! Demo fixtures for the profile and match details pages: invented
//! players, games, timelines, LP history and benchmarks. Everything is
//! generated from fixed seeds, so the same game id always gives the same
//! game.
//!
//! `RIFTLIGHT_DEMO_MATCH` picks the game a `match_detail*` start page
//! opens: `victory` (default), `defeat`, `arena` or `aram_mayhem`.
//! `RIFTLIGHT_DEMO_STATE` (comma separated) sets view states that need a
//! click: `farming`, `combat`, `rank-menu`, `breakdown`, `lp-menu`,
//! `pool-menu`, `graph-cs`, `graph-gold`, `graph-level`,
//! `graph-damage-taken`, `graph-team-gold-lead`, `augments` (the augment
//! tooltip of the summary card). `RIFTLIGHT_DEMO_SCROLL=<px>` shows the
//! pages scrolled down. On Search, `rank-error`, `match-list-error` and
//! `match-error` simulate partial lookup failures.

use std::collections::HashMap;

use rl_engine::lp_history::LpSnapshot;
use rl_engine::profile::{
    ArenaGod, Benchmark, BenchmarkKey, DamageSplit, EventKind, Frame, FramePlayer, GameEvent,
    MatchDetailView, MatchTimeline, MatchView, PlayerStats, ProfileSource, ProfileView, QueueRank,
    TeamStats, queue,
};
use rl_engine::stats::Role;

use super::{
    CHAMPIONS, ME_NAME, ME_PUUID, ME_TAG, NAMES, finished_items, now_ms, pick, role_build,
    role_pool,
};

/// Platform of the demo games.
const PLATFORM: &str = "EUW1";
/// PUUID of the demo looked-up player.
pub const SEARCHED_PUUID: &str = "demo-puuid-searched";
/// Game ids of the demo player's games start here.
const OWN_BASE: u64 = 7_100_000_000;
/// Game ids of the looked-up player's games start here.
const SEARCHED_BASE: u64 = 7_200_000_000;

/// The view states of `RIFTLIGHT_DEMO_STATE` in demo mode, else empty.
pub fn ui_state() -> String {
    if super::enabled() {
        std::env::var("RIFTLIGHT_DEMO_STATE").unwrap_or_default()
    } else {
        String::new()
    }
}

/// True when `RIFTLIGHT_DEMO_STATE` lists `name`.
pub fn has_state(name: &str) -> bool {
    ui_state().split(',').any(|s| s.trim() == name)
}

/// Top margin that shows the profile and match pages as if scrolled down
/// by `RIFTLIGHT_DEMO_SCROLL` pixels, so their lower parts fit in a
/// screenshot. Zero outside demo mode.
pub fn scroll_margin() -> gpui::Pixels {
    let scroll = if super::enabled() {
        std::env::var("RIFTLIGHT_DEMO_SCROLL")
            .ok()
            .and_then(|v| v.trim().parse::<f32>().ok())
            .unwrap_or(0.)
    } else {
        0.
    };
    gpui::px(-scroll.max(0.))
}

// ---------------------------------------------------------------- games

/// Items of a finished demo game: [`finished_items`], topped up from other
/// seeds of the same role so most builds show five or six items.
fn game_items(role: Role, seed: usize) -> [i64; 7] {
    let mut items = finished_items(role, seed);
    let want = 5 + pick(seed / 3, 2);
    for extra in 1..6 {
        for id in finished_items(role, seed + extra * 7)[..6].iter().copied() {
            let have = items[..6].iter().filter(|&&i| i != 0).count();
            if have >= want {
                return items;
            }
            if id != 0
                && !items.contains(&id)
                && let Some(slot) = items[..6].iter_mut().find(|i| **i == 0)
            {
                *slot = id;
            }
        }
    }
    items
}

/// Queue of game `i` of a player.
fn queue_of(i: usize, base: u64) -> i64 {
    if base == SEARCHED_BASE {
        return [420, 420, 400, 420, 450, 420, 420, 440, 420, 420][i % 10];
    }
    match i {
        3 => queue::ARAM_MAYHEM,
        6 => queue::ARENA,
        9 | 13 => queue::RANKED_FLEX,
        11 => 400,
        16 => queue::ARAM_MAYHEM,
        18 => queue::ARAM,
        _ => queue::RANKED_SOLO,
    }
}

/// Minutes ago game `i` ended: four sessions of five games.
fn ended_minutes_ago(i: usize) -> i64 {
    let session = (i / 5) as i64;
    let within = (i % 5) as i64;
    [600, 1_500, 2_900, 5_800][session as usize % 4] + within * 38
}

/// Champion of the subject in game `i`.
fn my_champion(i: usize, base: u64) -> (i64, Option<Role>) {
    if base == SEARCHED_BASE {
        let c = [157, 238, 157, 103, 157, 238, 134, 157, 103, 157][i % 10];
        return (c, Some(Role::Middle));
    }
    let mid = [103, 61, 134, 99, 238];
    match i % 7 {
        5 => (64, Some(Role::Jungle)),
        6 => (254, Some(Role::Jungle)),
        _ => (mid[pick(i + 3, mid.len())], Some(Role::Middle)),
    }
}

/// Champions of the others, never the subject's.
fn other_champion(seed: usize, role: Option<Role>, taken: &[i64]) -> i64 {
    let pool: Vec<i64> = match role {
        Some(r) => role_pool(r).to_vec(),
        None => CHAMPIONS.iter().map(|c| c.0).collect(),
    };
    (0..pool.len())
        .map(|k| pool[(seed + k) % pool.len()])
        .find(|c| !taken.contains(c))
        .unwrap_or(pool[0])
}

/// Kill events of a game: (ms, killer, victim, assists).
type Kill = (i64, usize, usize, Vec<usize>);

fn kills_of(seed: usize, teams: &[i64], winner: i64, duration: i64) -> Vec<Kill> {
    let total = 18 + pick(seed, 24);
    let mut out = Vec::new();
    for k in 0..total {
        let s = seed * 31 + k * 7;
        let mut sides: Vec<i64> = teams.to_vec();
        sides.sort_unstable();
        sides.dedup();
        let losers: Vec<i64> = sides.iter().copied().filter(|&t| t != winner).collect();
        let killer_team = if pick(s, 100) < 64 || losers.is_empty() {
            winner
        } else {
            losers[pick(s + 5, losers.len())]
        };
        let killers: Vec<usize> = (0..teams.len())
            .filter(|&i| teams[i] == killer_team)
            .collect();
        let victims: Vec<usize> = (0..teams.len())
            .filter(|&i| teams[i] != killer_team)
            .collect();
        if killers.is_empty() || victims.is_empty() {
            continue;
        }
        let killer = killers[pick(s + 1, killers.len())];
        let victim = victims[pick(s + 2, victims.len())];
        let helpers: Vec<usize> = killers
            .iter()
            .copied()
            .filter(|&i| i != killer && pick(s + i * 3, 100) < 45)
            .collect();
        // Fewer kills early: spread by the square root.
        let t = ((k as f64 + 0.5) / total as f64).powf(0.8);
        let ms = (90_000.0 + t * (duration as f64 * 1000.0 - 120_000.0)) as i64;
        out.push((ms, killer, victim, helpers));
    }
    out.sort_by_key(|k| k.0);
    out
}

/// Arena subteam of player `i` (2 players per subteam, 8 subteams).
fn arena_team(i: usize) -> i64 {
    (i / 2) as i64 + 1
}

/// One game of `puuid` (the demo player or the looked-up one).
fn game(i: usize, base: u64, puuid: &str, name: &str, tag: &str) -> MatchView {
    let queue_id = queue_of(i, base);
    let arena = queue_id == queue::ARENA;
    let aram = queue_id == queue::ARAM || queue_id == queue::ARAM_MAYHEM;
    let seed = game_seed(base + i as u64);
    let remake = base == OWN_BASE && i == 8;
    let duration = if remake {
        212
    } else if arena {
        1_100 + pick(seed, 400) as i64
    } else if aram {
        1_000 + pick(seed, 500) as i64
    } else {
        1_380 + pick(seed, 900) as i64
    };
    let count = if arena { 16 } else { 10 };
    let me = if arena { 4 } else { 3 };
    let my_win = pick(seed + 5, 100) < 62 || (base == OWN_BASE && i < 5);
    let teams: Vec<i64> = (0..count)
        .map(|p| {
            if arena {
                arena_team(p)
            } else if p < 5 {
                100
            } else {
                200
            }
        })
        .collect();
    let my_team = teams[me];
    let placement_of = |team: i64| -> i64 {
        // The subject's team places 5th in game 6, else 1st to 3rd.
        let mine = if i == 6 { 5 } else { 1 + pick(seed, 3) as i64 };
        if team == my_team {
            return mine;
        }
        // The other seven teams take the other places in a rotated order.
        let others: Vec<i64> = (1..=8).filter(|&x| x != mine).collect();
        let rank = (1..=8)
            .filter(|&t| t != my_team)
            .position(|t| t == team)
            .unwrap_or(0);
        others[(rank + seed) % others.len()]
    };
    let winner = if arena {
        (1..=8).find(|&t| placement_of(t) == 1).unwrap_or(my_team)
    } else if my_win {
        my_team
    } else if my_team == 100 {
        200
    } else {
        100
    };
    let kills = kills_of(seed, &teams, winner, duration);
    let roles = [
        Role::Top,
        Role::Jungle,
        Role::Middle,
        Role::Bottom,
        Role::Utility,
    ];
    let (my_champ, my_role) = my_champion(i, base);
    let mut taken = vec![my_champ];
    let minutes = duration as f64 / 60.0;
    let mut players = Vec::new();
    for p in 0..count {
        let role = if arena || aram {
            None
        } else if p == me {
            my_role
        } else {
            Some(roles[p % 5])
        };
        let champion_id = if p == me {
            my_champ
        } else {
            let c = other_champion(seed * 13 + p * 5, role, &taken);
            taken.push(c);
            c
        };
        let s = seed * 17 + p * 11;
        let k = kills.iter().filter(|x| x.1 == p).count() as i64;
        let d = kills.iter().filter(|x| x.2 == p).count() as i64;
        let a = kills.iter().filter(|x| x.3.contains(&p)).count() as i64;
        let support = role == Some(Role::Utility);
        let jungle = role == Some(Role::Jungle);
        let cs_rate = if arena {
            0.0
        } else if aram {
            2.4
        } else if support {
            1.1
        } else if jungle {
            1.0
        } else {
            5.6 + pick(s, 25) as f64 / 10.0
        };
        let minions = (cs_rate * minutes) as i64;
        let neutral = if jungle {
            (5.2 * minutes) as i64
        } else {
            pick(s, 8) as i64
        };
        let dmg_scale = if aram {
            1.9
        } else if arena {
            1.4
        } else {
            1.0
        };
        let damage = ((420.0 + pick(s + 1, 520) as f64) * minutes * dmg_scale) as i64 + k * 900;
        let physical = damage * (30 + pick(s + 2, 50) as i64) / 100;
        let true_damage = damage / 12;
        let taken_total = ((520.0 + pick(s + 3, 600) as f64) * minutes) as i64 + d * 1100;
        let gold = (300.0 * minutes) as i64 + minions * 21 + k * 300 + a * 120;
        let index_name = pick(seed * 7, NAMES.len());
        let (pname, ptag, ppuuid) = if p == me {
            (name.to_owned(), tag.to_owned(), puuid.to_owned())
        } else {
            (
                NAMES[(index_name + p) % NAMES.len()].to_owned(),
                "EUW".to_owned(),
                format!("demo-puuid-p{}", (index_name + p) % NAMES.len()),
            )
        };
        // Keep the subject's name unique in the game.
        let pname = if p != me && pname == name {
            "Lone Heron".to_owned()
        } else {
            pname
        };
        let build = role_build(role.unwrap_or(Role::Middle));
        let team = teams[p];
        let placement = if arena { placement_of(team) } else { 0 };
        // Arena games have four augments, ARAM Mayhem games up to six.
        // Ids come from the demo augment list (`demo/content.rs`: eight
        // per rarity from 9000, 9100 and 9200), so names and icons resolve.
        let augments: Vec<i64> = if arena || queue_id == queue::ARAM_MAYHEM {
            let count = if arena { 4 } else { 6 };
            (0..count)
                .map(|j| [9000, 9100, 9200][j % 3] + pick(s + j * 9, 8) as i64)
                .collect()
        } else {
            Vec::new()
        };
        players.push(PlayerStats {
            puuid: ppuuid,
            game_name: pname,
            tag_line: ptag,
            profile_icon_id: 1 + pick(s, 28) as i64,
            champion_id,
            team_id: if arena { 0 } else { team },
            subteam_id: if arena { team } else { 0 },
            placement,
            role,
            win: if arena {
                placement <= 4
            } else {
                team == winner
            },
            champion_level: ((minutes * 0.45) as i64 + pick(s, 4) as i64).clamp(6, 18),
            kills: k,
            deaths: d,
            assists: a,
            minions,
            neutral_minions: neutral,
            gold_earned: gold,
            gold_spent: gold * 9 / 10,
            items: game_items(role.unwrap_or(Role::Middle), s),
            // The bot lane quest gives its boots their own slot.
            quest_item: if role == Some(Role::Bottom) { 3006 } else { 0 },
            spells: build.spells,
            keystone: build.runes.perks[0],
            secondary_style: build.runes.sub_style,
            augments,
            damage_to_champions: DamageSplit {
                total: damage,
                physical,
                magic: damage - physical - true_damage,
                true_damage,
            },
            damage_total: DamageSplit {
                total: damage * 6,
                physical: physical * 6,
                magic: (damage - physical - true_damage) * 6,
                true_damage: true_damage * 6,
            },
            damage_taken: DamageSplit {
                total: taken_total,
                physical: taken_total / 2,
                magic: taken_total * 2 / 5,
                true_damage: taken_total / 10,
            },
            largest_crit: if pick(s, 3) == 0 {
                300 + pick(s, 700) as i64
            } else {
                0
            },
            damage_to_objectives: (pick(s + 4, 20_000)) as i64,
            damage_to_turrets: (pick(s + 5, 9_000)) as i64,
            healed: (pick(s + 6, 12_000)) as i64,
            ally_healing: if support {
                2_000 + pick(s, 4_000) as i64
            } else {
                0
            },
            ally_shielding: if support {
                1_000 + pick(s, 3_000) as i64
            } else {
                0
            },
            self_mitigated: taken_total * 4 / 5,
            vision_score: if support { 55 } else { 12 } + pick(s + 7, 20) as i64,
            wards_placed: if support { 30 } else { 7 } + pick(s + 8, 8) as i64,
            wards_killed: pick(s + 9, 6) as i64,
            control_wards: pick(s + 10, 5) as i64,
            largest_spree: k.min(1 + pick(s, 6) as i64),
            largest_multi_kill: if k > 0 { 1 + pick(s, 3) as i64 } else { 0 },
            cc_score: 10 + pick(s + 11, 60) as i64,
            turrets: pick(s + 12, 3) as i64,
            inhibitors: pick(s + 13, 2) as i64,
            multi_kills: [if k > 2 { 2 } else { 0 }, if k > 5 { 1 } else { 0 }, 0, 0],
            first_blood: kills.first().is_some_and(|x| x.1 == p),
            ability_uses: Some(120 + (minutes * 6.0) as i64 + pick(s + 14, 80) as i64),
        });
    }
    let team_stats = if arena {
        Vec::new()
    } else {
        [100, 200]
            .into_iter()
            .map(|t| {
                let won = t == winner;
                TeamStats {
                    team_id: t,
                    win: won,
                    bans: (0..5)
                        .map(|b| CHAMPIONS[pick(seed * 5 + b + t as usize, CHAMPIONS.len())].0)
                        .collect(),
                    towers: if won {
                        6 + pick(seed, 4) as i64
                    } else {
                        pick(seed, 4) as i64
                    },
                    inhibitors: if won { 1 + pick(seed, 2) as i64 } else { 0 },
                    barons: if won { 1 } else { 0 },
                    dragons: if won { 3 } else { 1 },
                    heralds: if won { 1 } else { 0 },
                    grubs: if won { 4 } else { 2 },
                }
            })
            .collect()
    };
    let lp_change = (queue_id == queue::RANKED_SOLO || queue_id == queue::RANKED_FLEX).then(|| {
        if remake {
            0
        } else if my_win {
            18 + pick(seed, 10) as i64
        } else {
            -(14 + pick(seed, 9) as i64)
        }
    });
    let ended = now_ms() - ended_minutes_ago(i) * 60_000;
    MatchView {
        platform: PLATFORM.to_owned(),
        game_id: base + i as u64,
        queue_id,
        game_mode: if arena {
            "CHERRY"
        } else if aram {
            "ARAM"
        } else {
            "CLASSIC"
        }
        .to_owned(),
        started_ms: ended - duration * 1000,
        duration_secs: duration,
        players,
        teams: team_stats,
        lp_change,
    }
}

/// LP snapshots: a slow climb from Silver 3 to Gold 2, one per game.
fn lp_history(games: usize, end_lp: i64) -> Vec<LpSnapshot> {
    let now = now_ms();
    let mut out = Vec::new();
    let mut absolute = end_lp;
    let mut steps = Vec::new();
    for g in 0..games {
        let up = pick(g + 101, 100) < 58;
        let delta = if up {
            17 + pick(g, 9) as i64
        } else {
            -(13 + pick(g, 8) as i64)
        };
        steps.push(delta);
    }
    let mut points = vec![absolute];
    for d in steps.iter().rev() {
        absolute -= d;
        points.push(absolute);
    }
    points.reverse();
    let tiers = ["IRON", "BRONZE", "SILVER", "GOLD", "PLATINUM"];
    let divisions = ["IV", "III", "II", "I"];
    let span_days = 300i64;
    for (g, abs) in points.iter().enumerate() {
        let abs = (*abs).max(0);
        let tier = tiers[(abs / 400).min(4) as usize];
        let division = divisions[((abs % 400) / 100) as usize];
        // Recorded from the season's first game on, which marks its start.
        let games = g as i64 + 1;
        let wins = games * 58 / 100;
        out.push(LpSnapshot {
            at_ms: now - (span_days - span_days * g as i64 / points.len() as i64) * 86_400_000,
            queue: "RANKED_SOLO_5x5".to_owned(),
            tier: tier.to_owned(),
            division: division.to_owned(),
            league_points: abs % 100,
            wins,
            losses: games - wins,
        });
    }
    out
}

fn rank(queue: &str, tier: &str, division: &str, lp: i64, wins: i64, losses: i64) -> QueueRank {
    QueueRank {
        queue: queue.to_owned(),
        tier: tier.to_owned(),
        division: division.to_owned(),
        league_points: lp,
        wins,
        losses,
    }
}

/// The demo player's profile.
pub fn own_profile() -> ProfileView {
    ProfileView {
        puuid: ME_PUUID.to_owned(),
        game_name: ME_NAME.to_owned(),
        tag_line: ME_TAG.to_owned(),
        profile_icon_id: 4568,
        level: 287,
        platform: PLATFORM.to_owned(),
        ranks: vec![
            rank("RANKED_SOLO_5x5", "GOLD", "II", 63, 84, 71),
            rank("RANKED_FLEX_SR", "SILVER", "I", 12, 14, 11),
        ],
        matches: (0..20)
            .map(|i| game(i, OWN_BASE, ME_PUUID, ME_NAME, ME_TAG))
            .collect(),
        lp_history: if has_state("lp-empty") {
            Vec::new()
        } else {
            lp_history(90, 3 * 400 + 200 + 63)
        },
        arena_god: Some(ArenaGod {
            done: 6,
            goal: 60,
            champions: vec![22, 145, 99, 53, 235, 86],
        }),
        lookup_errors: Default::default(),
        source: ProfileSource::Client,
    }
}

/// The looked-up player's profile (`riot_id` gives the name).
pub fn searched_profile(riot_id: &str) -> ProfileView {
    let (name, tag) = riot_id.split_once('#').unwrap_or((riot_id, "EUW"));
    let mut profile = ProfileView {
        puuid: SEARCHED_PUUID.to_owned(),
        game_name: name.to_owned(),
        tag_line: tag.to_owned(),
        profile_icon_id: 12,
        level: 412,
        platform: PLATFORM.to_owned(),
        ranks: vec![rank("RANKED_SOLO_5x5", "EMERALD", "III", 41, 120, 104)],
        matches: (0..10)
            .map(|i| game(i, SEARCHED_BASE, SEARCHED_PUUID, name, tag))
            .collect(),
        lp_history: Vec::new(),
        arena_god: None,
        lookup_errors: Default::default(),
        source: ProfileSource::RiotApi,
    };
    if has_state("rank-error") {
        profile.ranks.clear();
        profile.lookup_errors.ranks = Some("Rank request failed.".into());
    }
    if has_state("match-list-error") {
        profile.matches.clear();
        profile.lookup_errors.match_list = Some("Match list request failed.".into());
    } else if has_state("match-error") {
        let missing = profile.matches.remove(1);
        profile.lookup_errors.matches.push((
            format!("{PLATFORM}_{}", missing.game_id),
            "Match request failed.".into(),
        ));
    }
    profile
}

/// The game the `match_detail*` start pages open, by `RIFTLIGHT_DEMO_MATCH`.
pub fn start_match() -> MatchView {
    let which = std::env::var("RIFTLIGHT_DEMO_MATCH").unwrap_or_default();
    let profile = own_profile();
    let pick_game = |want: &dyn Fn(&MatchView) -> bool| {
        profile
            .matches
            .iter()
            .find(|m| want(m))
            .cloned()
            .unwrap_or_else(|| profile.matches[0].clone())
    };
    let mine = |m: &MatchView| m.player(ME_PUUID).is_some_and(|p| p.win);
    match which.trim() {
        "defeat" => pick_game(&|m| m.queue_id == queue::RANKED_SOLO && !mine(m) && !m.is_remake()),
        "arena" => pick_game(&|m| m.is_arena()),
        "aram_mayhem" => pick_game(&|m| m.queue_id == queue::ARAM_MAYHEM),
        _ => pick_game(&|m| m.queue_id == queue::RANKED_SOLO && mine(m)),
    }
}

// ---------------------------------------------------------------- details

/// A timeline for `m` that agrees with its numbers.
/// Share of a total reached by `minute` of `minutes`: a `curve` power
/// curve made of uneven steps, since damage comes in fights, not evenly.
fn bursty(seed: usize, minute: i64, minutes: i64, curve: f64) -> f64 {
    let minutes = minutes.max(1);
    let weight = |k: i64| {
        let t0 = k as f64 / minutes as f64;
        let t1 = (k + 1) as f64 / minutes as f64;
        // Quiet minutes get little, fight minutes a lot.
        let burst = [0.1, 0.2, 0.5, 1.0, 2.5][pick(seed + k as usize * 17, 5)];
        (t1.powf(curve) - t0.powf(curve)) * burst
    };
    let total: f64 = (0..minutes).map(weight).sum();
    let done: f64 = (0..minute.min(minutes)).map(weight).sum();
    if total > 0.0 { done / total } else { 0.0 }
}

fn timeline(m: &MatchView) -> MatchTimeline {
    let seed = game_seed(m.game_id);
    let arena = m.is_arena();
    let teams: Vec<i64> = m.players.iter().map(|p| p.team(arena)).collect();
    let winner = m
        .players
        .iter()
        .find(|p| p.win && (!arena || p.placement == 1))
        .map_or(100, |p| p.team(arena));
    let kills = kills_of(seed, &teams, winner, m.duration_secs);
    let minutes = m.duration_secs / 60;
    let frac = |t: f64, total: f64, curve: f64| (total * t.powf(curve)) as i64;
    let size = if m.is_aram() { 12_000 } else { 14_000 };
    let frames = (0..=minutes)
        .map(|minute| {
            let t = minute as f64 / (m.duration_secs as f64 / 60.0);
            Frame {
                timestamp_ms: minute * 60_000,
                players: m
                    .players
                    .iter()
                    .enumerate()
                    .map(|(i, p)| {
                        // A small per-player wobble so the lines differ.
                        let wobble =
                            1.0 + (pick(seed + i * 7 + minute as usize, 9) as f64 - 4.0) / 60.0;
                        // Players level at different speeds early on, like real games.
                        let curve = 0.55 + 0.06 * (i % 5) as f64;
                        let level = 1 + ((p.champion_level - 1) as f64 * t.powf(curve)) as i64;
                        FramePlayer {
                            total_gold: 500 + frac(t, (p.gold_earned - 500) as f64 * wobble, 1.1),
                            cs: if minute == 0 {
                                0
                            } else {
                                frac(t, p.cs() as f64 * wobble, 1.05).min(p.cs())
                            },
                            level: level.max(1),
                            xp: level * 900,
                            damage_to_champions: Some(
                                (p.damage_to_champions.total as f64
                                    * bursty(seed + i * 11, minute, minutes, 1.6))
                                    as i64,
                            ),
                            damage_taken: Some(
                                (p.damage_taken.total as f64
                                    * bursty(seed + i * 13, minute, minutes, 1.4))
                                    as i64,
                            ),
                            health_max: Some(600 + level * 110 + frac(t, 2_400.0, 1.0)),
                            armor: Some(30 + level * 4 + frac(t, 120.0, 1.0)),
                            magic_resist: Some(30 + level * 2 + frac(t, 90.0, 1.0)),
                            attack_damage: Some(60 + level * 3 + frac(t, 170.0, 1.0)),
                            position: Some((
                                pick(seed + i * 3 + minute as usize, size) as i64,
                                pick(seed + i * 5 + minute as usize * 3, size) as i64,
                            )),
                        }
                    })
                    .collect(),
            }
        })
        .collect();
    let mut events: Vec<GameEvent> = kills
        .iter()
        .map(|(ms, killer, victim, assists)| GameEvent {
            timestamp_ms: *ms,
            kind: EventKind::Kill {
                killer: Some(*killer),
                victim: *victim,
                assists: assists.clone(),
                position: Some((
                    1_500 + pick(seed + ms.unsigned_abs() as usize, size - 3_000) as i64,
                    1_500 + pick(seed + *victim * 13 + *ms as usize / 7, size - 3_000) as i64,
                )),
                bounty: Some(300 + 100 * (pick(*ms as usize, 4) as i64 - 1)),
            },
        })
        .collect();
    for (i, p) in m.players.iter().enumerate() {
        for w in 0..p.wards_placed.min(12) {
            let at = 180_000 + (w * (m.duration_secs * 1000 - 240_000) / 12.max(p.wards_placed));
            events.push(GameEvent {
                timestamp_ms: at,
                kind: EventKind::WardPlaced {
                    player: i,
                    ward_type: if w % 4 == 3 {
                        "CONTROL_WARD"
                    } else {
                        "YELLOW_TRINKET"
                    }
                    .to_owned(),
                },
            });
        }
    }
    for t in &m.teams {
        let other = if t.team_id == 100 { 200 } else { 100 };
        let killers: Vec<usize> = (0..m.players.len())
            .filter(|&i| teams[i] == t.team_id)
            .collect();
        let killer = |k: usize| killers.get(pick(seed + k, killers.len().max(1))).copied();
        for d in 0..t.dragons {
            events.push(GameEvent {
                timestamp_ms: (6 + d * 6) * 60_000 + 20_000,
                kind: EventKind::Monster {
                    killer: killer(d as usize),
                    team_id: t.team_id,
                    monster: "DRAGON".to_owned(),
                },
            });
        }
        for b in 0..t.barons {
            events.push(GameEvent {
                timestamp_ms: (21 + b * 6) * 60_000,
                kind: EventKind::Monster {
                    killer: killer(b as usize + 5),
                    team_id: t.team_id,
                    monster: "BARON_NASHOR".to_owned(),
                },
            });
        }
        for k in 0..t.towers {
            events.push(GameEvent {
                timestamp_ms: (12 + k * 2) * 60_000,
                kind: EventKind::Building {
                    killer: killer(k as usize + 9),
                    team_id: other,
                    inhibitor: false,
                },
            });
        }
    }
    events.sort_by_key(|e| e.timestamp_ms);
    MatchTimeline { frames, events }
}

/// The seed of a game's numbers.
fn game_seed(game_id: u64) -> usize {
    (game_id % 1_000) as usize + (game_id / 100_000_000 % 100) as usize * 53
}

/// The match details for `game_id`, or an error for unknown games.
pub fn match_detail(game_id: u64, puuid: &str) -> Result<MatchDetailView, String> {
    let game = [own_profile(), searched_profile(&super::lookup_riot_id())]
        .into_iter()
        .flat_map(|p| p.matches)
        .find(|m| m.game_id == game_id)
        .ok_or_else(|| "This demo game does not exist.".to_owned())?;
    let tiers = [
        "SILVER", "GOLD", "GOLD", "PLATINUM", "EMERALD", "GOLD", "SILVER", "",
    ];
    let divisions = ["I", "II", "III", "IV"];
    let ranks: HashMap<String, QueueRank> = game
        .players
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let tier = tiers[pick(game_id as usize + i * 3, tiers.len())];
            (
                p.puuid.clone(),
                rank(
                    "RANKED_SOLO_5x5",
                    tier,
                    if tier.is_empty() {
                        ""
                    } else {
                        divisions[pick(i + 1, 4)]
                    },
                    pick(i * 7, 100) as i64,
                    30 + pick(i, 90) as i64,
                    30 + pick(i + 2, 90) as i64,
                ),
            )
        })
        .collect();
    let timeline = timeline(&game);
    Ok(MatchDetailView {
        game,
        puuid: puuid.to_owned(),
        timeline: Some(timeline),
        timeline_error: None,
        ranks,
    })
}

/// Invented per-game averages for a champion.
pub fn benchmark(key: BenchmarkKey) -> Option<Benchmark> {
    let tier = rl_engine::profile::BenchmarkTier::ALL
        .iter()
        .position(|t| *t == key.tier)
        .unwrap_or(4) as f64;
    // Better ranks farm and fight a little better.
    let skill = 1.0 + (4.0 - tier) * 0.03;
    let cs = match key.role {
        _ if key.aram => 2.6,
        Some(Role::Utility) => 1.2,
        Some(Role::Jungle) => 1.1,
        _ => 6.9,
    };
    Some(Benchmark {
        games: 18_000 + (key.champion_id as u64 % 7) * 1_000,
        minutes: if key.aram { 20.0 } else { 28.5 },
        deaths: if key.aram { 8.0 } else { 5.4 } / skill,
        damage: if key.aram { 26_000.0 } else { 21_500.0 } * skill,
        cs_per_minute: cs * skill,
        ability_uses: 240.0 * skill,
        gold_per_minute: 410.0 * skill,
        vision_score: 24.0,
        takedowns: 9.0 * skill,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn games_agree_with_their_timelines() {
        let profile = own_profile();
        assert_eq!(profile.matches.len(), 20);
        for m in &profile.matches {
            assert!(m.player(ME_PUUID).is_some());
            let t = timeline(m);
            for (i, p) in m.players.iter().enumerate() {
                let deaths = t
                    .events
                    .iter()
                    .filter(|e| matches!(&e.kind, EventKind::Kill { victim, .. } if *victim == i))
                    .count() as i64;
                assert_eq!(deaths, p.deaths, "game {} player {i}", m.game_id);
            }
        }
        assert!(profile.matches.iter().any(|m| m.is_arena()));
        assert!(profile.matches.iter().any(|m| m.is_remake()));
        assert!(match_detail(profile.matches[0].game_id, ME_PUUID).is_ok());
    }
}
