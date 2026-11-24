//! Demo data for the champion stats tables and tier lists.
//!
//! Every number is invented from a small hash of the champion, role and
//! filters, so changing the rank or region filter visibly changes the
//! table. Champion ids are the game's public ids, so portraits resolve.

use std::sync::Arc;

use rl_engine::EngineEvent;
use rl_engine::blitz::{
    ArenaMeta, ChampionMeta, MasteryMeta, MetaQuery, MetaRows, MetaStats, MetaTable, Role,
    SynergyMeta, TierMeta,
};

use super::PATCH;

/// Champions by main role.
const POOL: [(Role, [i64; 20]); 5] = [
    (
        Role::Top,
        [
            266, 24, 86, 122, 92, 58, 54, 14, 98, 516, 897, 875, 39, 240, 68, 6, 83, 36, 420, 10,
        ],
    ),
    (
        Role::Jungle,
        [
            64, 120, 121, 141, 427, 19, 154, 76, 59, 104, 28, 113, 33, 32, 876, 5, 11, 421, 107,
            254,
        ],
    ),
    (
        Role::Middle,
        [
            103, 238, 157, 777, 7, 4, 61, 134, 112, 55, 84, 69, 99, 1, 8, 127, 245, 136, 101, 45,
        ],
    ),
    (
        Role::Bottom,
        [
            222, 51, 145, 81, 236, 498, 21, 119, 202, 67, 22, 523, 360, 18, 15, 96, 29, 901, 429,
            110,
        ],
    ),
    (
        Role::Utility,
        [
            412, 89, 53, 117, 40, 267, 111, 432, 497, 350, 16, 37, 12, 555, 25, 43, 201, 235, 526,
            147,
        ],
    ),
];

/// A stable number in 0..1 from a few inputs.
fn noise(parts: &[i64]) -> f64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &p in parts {
        h ^= p as u64;
        h = h.wrapping_mul(0x0100_0000_01b3);
        h ^= h >> 29;
    }
    (h % 10_000) as f64 / 10_000.0
}

/// A seed from the query's filters, so filters change the numbers.
fn seed(query: &MetaQuery) -> i64 {
    query.rank as i64 * 31 + query.region as i64 * 7
}

/// Tier 1..5 from a win rate.
fn tier_for(win_rate: f64) -> u8 {
    match win_rate {
        r if r >= 0.525 => 1,
        r if r >= 0.51 => 2,
        r if r >= 0.495 => 3,
        r if r >= 0.48 => 4,
        _ => 5,
    }
}

fn all_champions() -> impl Iterator<Item = (Role, i64)> {
    POOL.iter()
        .flat_map(|(role, ids)| ids.iter().map(move |&id| (*role, id)))
}

fn champion_rows(query: &MetaQuery, with_roles: bool) -> Vec<ChampionMeta> {
    let s = seed(query);
    let table =
        i64::from(query.table == MetaTable::Ranked) + 2 * i64::from(query.table == MetaTable::Urf);
    all_champions()
        .map(|(role, id)| {
            let n = |k: i64| noise(&[id, k, s, table]);
            let win_rate = 0.455 + n(1) * 0.085;
            ChampionMeta {
                champion_id: id,
                role: with_roles.then_some(role),
                tier: Some(tier_for(win_rate)),
                win_rate,
                previous_win_rate: Some(win_rate - 0.025 + n(2) * 0.05),
                ban_rate: n(3).powi(3) * 0.2,
                pick_rate: 0.002 + n(4).powi(2) * 0.12,
                lane_win_rate: with_roles.then(|| 0.3 + n(5) * 0.3),
                games: 800 + (n(6).powi(2) * 30_000.0) as u64,
            }
        })
        .collect()
}

fn mastery_rows(query: &MetaQuery) -> Vec<MasteryMeta> {
    let s = seed(query);
    all_champions()
        .map(|(role, id)| {
            let n = |k: i64| noise(&[id, k, s, 77]);
            let base = 0.47 + n(1) * 0.04;
            let gain = n(2) * 0.07;
            let steps = [0.0, 0.08, 0.5, 0.75, 1.0];
            let win_rates = steps.map(|t| Some(base + gain * t + (n(3) - 0.5) * 0.004));
            MasteryMeta {
                champion_id: id,
                role: Some(role),
                win_rates,
            }
        })
        .collect()
}

fn synergy_rows(query: &MetaQuery) -> Vec<SynergyMeta> {
    let MetaTable::Synergies { role, ally } = query.table else {
        return Vec::new();
    };
    let s = seed(query);
    let pick = |r: Role| {
        POOL.iter()
            .find(|(p, _)| *p == r)
            .map(|(_, ids)| *ids)
            .unwrap_or_default()
    };
    let (firsts, allies) = (pick(role), pick(ally));
    let mut rows = Vec::new();
    for (i, &a) in firsts.iter().enumerate().take(8) {
        for &b in allies.iter().skip(i % 3).step_by(3).take(5) {
            let n = |k: i64| noise(&[a, b, k, s]);
            let win_rate = 0.47 + n(1) * 0.1;
            rows.push(SynergyMeta {
                champion_id: a,
                role: Some(role),
                ally_id: b,
                ally_role: Some(ally),
                tier: Some(tier_for(win_rate - 0.01)),
                win_rate,
                games: 900 + (n(2) * 9000.0) as u64,
            });
        }
    }
    rows
}

fn arena_rows(trios: bool) -> Vec<ArenaMeta> {
    let ids: Vec<i64> = all_champions().map(|(_, id)| id).collect();
    let count = if trios { 16 } else { ids.len() };
    (0..count)
        .map(|i| {
            let champion_ids = if trios {
                vec![
                    ids[i * 5 % ids.len()],
                    ids[(i * 7 + 3) % ids.len()],
                    ids[(i * 11 + 9) % ids.len()],
                ]
            } else {
                vec![ids[i]]
            };
            let key = champion_ids.iter().sum::<i64>() + i as i64;
            let n = |k: i64| noise(&[key, k, 99]);
            let avg_placement = if trios {
                2.5 + n(1) * 2.0
            } else {
                3.1 + n(1) * 1.6
            };
            let (best, span) = if trios { (2.5, 2.0) } else { (3.1, 1.6) };
            let quality = (1.0 - (avg_placement - best) / span).clamp(0.0, 1.0);
            let tier = 5 - (quality * 4.99) as u8;
            ArenaMeta {
                champion_ids,
                tier: Some(tier.max(1)),
                avg_placement,
                top1: 0.08 + quality * 0.16 + n(2) * 0.03,
                top2: 0.15 + quality * 0.35 + n(3) * 0.04,
                top4: 0.45 + quality * 0.28 + n(4) * 0.04,
                pick_rate: 0.002 + n(5) * 0.01,
                games: if trios {
                    40 + (n(6) * 500.0) as u64
                } else {
                    4000 + (n(6) * 16_000.0) as u64
                },
            }
        })
        .collect()
}

fn tier_rows(classic: bool) -> Vec<TierMeta> {
    all_champions()
        .enumerate()
        .filter(|(i, _)| !classic || i % 3 != 2)
        .map(|(i, (role, id))| TierMeta {
            champion_id: id,
            role: classic.then_some(role),
            tier: Some(1 + (noise(&[id, i as i64, 5]) * 4.99) as u8),
        })
        .collect()
}

/// The answer to `Command::LoadMetaStats` in demo mode.
pub fn meta_stats(query: MetaQuery) -> EngineEvent {
    let query = MetaQuery::new(query.table, query.rank, query.region);
    let rows = match query.table {
        MetaTable::Ranked => MetaRows::Champions(champion_rows(&query, true)),
        MetaTable::Aram | MetaTable::Urf => MetaRows::Champions(champion_rows(&query, false)),
        MetaTable::Mastery => MetaRows::Mastery(mastery_rows(&query)),
        MetaTable::Synergies { .. } => MetaRows::Synergies(synergy_rows(&query)),
        MetaTable::Arena => MetaRows::Arena(arena_rows(false)),
        MetaTable::ArenaTrios => MetaRows::Arena(arena_rows(true)),
        MetaTable::AramMayhem => MetaRows::Tiers(tier_rows(false)),
        MetaTable::Classic => MetaRows::Tiers(tier_rows(true)),
    };
    let patch = (query.table != MetaTable::Classic).then(|| PATCH.to_owned());
    EngineEvent::MetaStats {
        query,
        result: Ok(Arc::new(MetaStats { patch, rows })),
    }
}
