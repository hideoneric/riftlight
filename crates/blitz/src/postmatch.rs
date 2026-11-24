//! Post-game averages from `champion_postmatch_stats`:
//! [`BlitzClient::champion_benchmarks`] gives, per champion and role, CS,
//! gold and experience per minute, KDA and kill participation
//! (`postmatch_stats`, for the in-game benchmarking overlay). Damage shares
//! are in [`crate::damage`].

use serde::Deserialize;

use crate::client::BlitzClient;
use crate::error::Result;
use crate::model::{Queue, Role};
use crate::raw::flex;

/// Average per-minute and per-game numbers of a champion in a role.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Benchmark {
    pub champion_id: i64,
    /// `None` for the `ALL` row.
    pub role: Option<Role>,
    pub games: u64,
    /// Minions killed per minute.
    pub cs_per_min: f64,
    /// Gold earned per minute.
    pub gold_per_min: f64,
    /// Champion experience per minute.
    pub xp_per_min: f64,
    /// (kills + assists) / deaths, 0 deaths counted as 1.
    pub kda: f64,
    /// Kill participation from 0 to 1, `None` when the API has none.
    pub kill_participation: Option<f64>,
}

/// One row of the benchmark query.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct RawBenchmarkRow {
    #[serde(deserialize_with = "flex::id")]
    pub champion_id: i64,
    #[serde(deserialize_with = "flex::string")]
    pub individual_position: String,
    #[serde(deserialize_with = "flex::num")]
    pub games: f64,
    #[serde(deserialize_with = "flex::lenient")]
    pub postmatch_stats: Option<RawPostmatchStats>,
}

/// The `postmatch_stats` sums used for benchmarks.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct RawPostmatchStats {
    #[serde(deserialize_with = "flex::num")]
    pub total_minions_killed: f64,
    #[serde(deserialize_with = "flex::num")]
    pub gold_earned: f64,
    #[serde(deserialize_with = "flex::num")]
    pub champ_experience: f64,
    #[serde(deserialize_with = "flex::num")]
    pub time_played: f64,
    #[serde(deserialize_with = "flex::num")]
    pub kills: f64,
    #[serde(deserialize_with = "flex::num")]
    pub deaths: f64,
    #[serde(deserialize_with = "flex::num")]
    pub assists: f64,
    /// Sum over games of the kill participation (0 to 1 per game).
    #[serde(deserialize_with = "flex::num")]
    pub kill_participation: f64,
}

/// Benchmarks from raw rows. Rows without games or play time are dropped.
pub fn benchmarks(rows: &[RawBenchmarkRow]) -> Vec<Benchmark> {
    rows.iter()
        .filter_map(|row| {
            let s = row.postmatch_stats.as_ref()?;
            let minutes = s.time_played / 60.0;
            if row.games <= 0.0 || minutes <= 0.0 {
                return None;
            }
            let kp = s.kill_participation / row.games;
            Some(Benchmark {
                champion_id: row.champion_id,
                role: Role::from_name(&row.individual_position),
                games: row.games as u64,
                cs_per_min: s.total_minions_killed / minutes,
                gold_per_min: s.gold_earned / minutes,
                xp_per_min: s.champ_experience / minutes,
                kda: (s.kills + s.assists) / s.deaths.max(1.0),
                kill_participation: (kp > 0.0 && kp <= 1.0).then_some(kp),
            })
        })
        .collect()
}

const BENCHMARK_COLUMNS: &str = "champion_id,individual_position,games,postmatch_stats";

impl BlitzClient {
    /// Benchmarks of every champion and role in `queue`. `tier` is the
    /// website's rank filter (`EMERALD+`, `DIAMOND+`, ...) and only applies
    /// to ranked. One request; the caller caches the result.
    pub async fn champion_benchmarks(&self, queue: Queue, tier: &str) -> Result<Vec<Benchmark>> {
        let mut params = vec![("queue_id", queue.api_value().to_owned())];
        if queue == Queue::RankedSolo {
            let tier = tier.trim();
            let tier = if tier.is_empty() {
                crate::client::STATS_RANK
            } else {
                tier
            };
            params.push(("tier", tier.to_owned()));
        }
        params.push(("region", "WORLD".to_owned()));
        params.push(("columns", BENCHMARK_COLUMNS.to_owned()));
        let rows = self
            .query::<RawBenchmarkRow>("champion_postmatch_stats", &params)
            .await?;
        Ok(benchmarks(&rows))
    }
}
