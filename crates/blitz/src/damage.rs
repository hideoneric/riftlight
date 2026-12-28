//! Damage split and patch-over-patch win rate per champion, from the same
//! `champion_postmatch_stats` endpoint as the tier list but with other
//! columns (`postmatch_damage`, `previous_patch_stats`). Champ select uses
//! them for the team damage bars and the tier list tooltips.

use std::collections::HashMap;

use serde::Deserialize;

use crate::model::Role;
use crate::raw::flex;

/// Columns of the damage query.
pub(crate) const DAMAGE_COLUMNS: &str =
    "champion_id,individual_position,games,win_rate,postmatch_damage,previous_patch_stats";

/// Share of damage to champions by type. The three shares add up to 1.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct DamageShare {
    /// Physical damage.
    pub physical: f64,
    /// Magic damage.
    pub magic: f64,
    /// True damage.
    pub true_damage: f64,
}

impl DamageShare {
    /// Shares from damage totals. `None` when the totals are all zero.
    pub fn from_totals(physical: f64, magic: f64, true_damage: f64) -> Option<DamageShare> {
        let (physical, magic, true_damage) =
            (physical.max(0.0), magic.max(0.0), true_damage.max(0.0));
        let total = physical + magic + true_damage;
        (total > 0.0).then_some(DamageShare {
            physical: physical / total,
            magic: magic / total,
            true_damage: true_damage / total,
        })
    }

    /// The average of several shares, `None` for an empty list.
    pub fn average(shares: &[DamageShare]) -> Option<DamageShare> {
        let n = shares.len() as f64;
        (n > 0.0).then(|| DamageShare {
            physical: shares.iter().map(|s| s.physical).sum::<f64>() / n,
            magic: shares.iter().map(|s| s.magic).sum::<f64>() / n,
            true_damage: shares.iter().map(|s| s.true_damage).sum::<f64>() / n,
        })
    }
}

/// Damage share by champion key. A champion's `ALL` row wins; without one,
/// its role rows are averaged, weighted by games.
pub fn damage_by_champion(rows: &[ChampionDamage]) -> HashMap<i64, DamageShare> {
    let mut out = HashMap::new();
    let mut roles: HashMap<i64, (f64, [f64; 3])> = HashMap::new();
    for row in rows {
        let Some(d) = row.damage else {
            continue;
        };
        if row.role.is_none() {
            out.insert(row.champion_id, d);
            continue;
        }
        let w = row.games.max(1) as f64;
        let e = roles.entry(row.champion_id).or_default();
        e.0 += w;
        e.1[0] += d.physical * w;
        e.1[1] += d.magic * w;
        e.1[2] += d.true_damage * w;
    }
    for (id, (w, [p, m, t])) in roles {
        out.entry(id).or_insert(DamageShare {
            physical: p / w,
            magic: m / w,
            true_damage: t / w,
        });
    }
    out
}

/// One champion and role: games, win rate, last patch's win rate and the
/// damage split.
#[derive(Debug, Clone, PartialEq)]
pub struct ChampionDamage {
    /// Champion key.
    pub champion_id: i64,
    /// `None` for the API's `ALL` row (every role combined).
    pub role: Option<Role>,
    /// Games this patch.
    pub games: u64,
    /// Win rate this patch.
    pub win_rate: f64,
    /// Win rate on the previous patch, when it had games.
    pub previous_win_rate: Option<f64>,
    /// Damage to champions by type.
    pub damage: Option<DamageShare>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub(crate) struct RawDamageRow {
    #[serde(deserialize_with = "flex::id")]
    champion_id: i64,
    #[serde(deserialize_with = "flex::string")]
    individual_position: String,
    #[serde(deserialize_with = "flex::num")]
    games: f64,
    #[serde(deserialize_with = "flex::num")]
    win_rate: f64,
    #[serde(deserialize_with = "flex::lenient")]
    postmatch_damage: Option<RawDamage>,
    #[serde(deserialize_with = "flex::lenient")]
    previous_patch_stats: Option<RawPrevious>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
struct RawDamage {
    #[serde(deserialize_with = "flex::num")]
    physical_damage_dealt_to_champions: f64,
    #[serde(deserialize_with = "flex::num")]
    magic_damage_dealt_to_champions: f64,
    #[serde(deserialize_with = "flex::num")]
    true_damage_dealt_to_champions: f64,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
struct RawPrevious {
    #[serde(deserialize_with = "flex::num")]
    games: f64,
    #[serde(deserialize_with = "flex::num")]
    win_rate: f64,
}

pub(crate) fn convert_damage(r: RawDamageRow) -> ChampionDamage {
    ChampionDamage {
        champion_id: r.champion_id,
        role: Role::from_name(&r.individual_position),
        games: r.games.max(0.0) as u64,
        win_rate: r.win_rate,
        previous_win_rate: r
            .previous_patch_stats
            .filter(|p| p.games > 0.0)
            .map(|p| p.win_rate),
        damage: r.postmatch_damage.and_then(|d| {
            DamageShare::from_totals(
                d.physical_damage_dealt_to_champions,
                d.magic_damage_dealt_to_champions,
                d.true_damage_dealt_to_champions,
            )
        }),
    }
}
