//! Per-game averages of a champion, for the match details analysis.
//!
//! `champion_postmatch_stats` also returns `postmatch_stats`: totals over
//! every game of the champion in a role and rank group (deaths, damage,
//! minions, ability casts, seconds played, ...). Dividing by the games
//! gives the averages the analysis compares a player with. The website's
//! match page uses the same rows. Only averages exist; there are no
//! percentiles.

use serde::Deserialize;

use crate::client::BlitzClient;
use crate::error::Result;
use crate::model::{Queue, Role};
use crate::raw::flex;

const COLUMNS: &str = "champion_id,individual_position,games,postmatch_stats";

/// Totals of a champion's games in one role and rank group.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ChampionBenchmark {
    /// Games behind the totals.
    pub games: u64,
    /// Seconds played.
    pub seconds: f64,
    /// Deaths.
    pub deaths: f64,
    /// Kills.
    pub kills: f64,
    /// Assists.
    pub assists: f64,
    /// Damage to champions.
    pub damage_to_champions: f64,
    /// Lane minions killed.
    pub minions: f64,
    /// Ability casts.
    pub ability_uses: f64,
    /// Gold earned.
    pub gold_earned: f64,
    /// Vision score.
    pub vision_score: f64,
}

#[derive(Debug, Deserialize)]
struct RawRow {
    #[serde(deserialize_with = "flex::string", default)]
    individual_position: String,
    #[serde(deserialize_with = "flex::num", default)]
    games: f64,
    #[serde(default)]
    postmatch_stats: RawTotals,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct RawTotals {
    #[serde(deserialize_with = "flex::num")]
    time_played: f64,
    #[serde(deserialize_with = "flex::num")]
    deaths: f64,
    #[serde(deserialize_with = "flex::num")]
    kills: f64,
    #[serde(deserialize_with = "flex::num")]
    assists: f64,
    #[serde(deserialize_with = "flex::num")]
    total_damage_dealt_to_champions: f64,
    #[serde(deserialize_with = "flex::num")]
    total_minions_killed: f64,
    #[serde(deserialize_with = "flex::num")]
    ability_uses: f64,
    #[serde(deserialize_with = "flex::num")]
    gold_earned: f64,
    #[serde(deserialize_with = "flex::num")]
    vision_score: f64,
}

impl BlitzClient {
    /// Totals of `champion_id` in `queue` for the rank group `tier`
    /// (`EMERALD+`, `GOLD`, ...; ignored outside ranked). With a role the
    /// row of that role is used, else the row with the most games.
    /// `Ok(None)` when the API has no games for it. Not cached: the match
    /// details page asks once per match and rank group.
    pub async fn champion_benchmark(
        &self,
        champion_id: i64,
        queue: Queue,
        role: Option<Role>,
        tier: &str,
    ) -> Result<Option<ChampionBenchmark>> {
        let mut params = vec![
            ("champion_id", champion_id.to_string()),
            ("queue_id", queue.api_value().to_owned()),
        ];
        if queue == Queue::RankedSolo {
            params.push(("tier", tier.to_owned()));
        }
        params.push(("region", "WORLD".to_owned()));
        params.push(("columns", COLUMNS.to_owned()));
        let rows = self
            .query::<RawRow>("champion_postmatch_stats", &params)
            .await?;
        Ok(pick(&rows, role).map(convert))
    }
}

fn pick(rows: &[RawRow], role: Option<Role>) -> Option<&RawRow> {
    let with_games = || rows.iter().filter(|r| r.games >= 1.0);
    role.and_then(|role| {
        with_games().find(|r| Role::from_name(&r.individual_position) == Some(role))
    })
    .or_else(|| with_games().max_by(|a, b| a.games.total_cmp(&b.games)))
}

fn convert(r: &RawRow) -> ChampionBenchmark {
    let t = &r.postmatch_stats;
    ChampionBenchmark {
        games: r.games.max(0.0) as u64,
        seconds: t.time_played,
        deaths: t.deaths,
        kills: t.kills,
        assists: t.assists,
        damage_to_champions: t.total_damage_dealt_to_champions,
        minions: t.total_minions_killed,
        ability_uses: t.ability_uses,
        gold_earned: t.gold_earned,
        vision_score: t.vision_score,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(position: &str, games: f64) -> RawRow {
        RawRow {
            individual_position: position.to_owned(),
            games,
            postmatch_stats: RawTotals {
                deaths: games * 5.0,
                ..RawTotals::default()
            },
        }
    }

    #[test]
    fn picks_the_role_row_else_the_largest() {
        let rows = vec![row("MIDDLE", 50.0), row("TOP", 300.0)];
        assert_eq!(pick(&rows, Some(Role::Middle)).map(|r| r.games), Some(50.0));
        assert_eq!(
            pick(&rows, Some(Role::Utility)).map(|r| r.games),
            Some(300.0)
        );
        assert_eq!(pick(&rows, None).map(|r| r.games), Some(300.0));
        assert!(pick(&[], None).is_none());
        assert_eq!(convert(&rows[0]).deaths, 250.0);
    }
}
