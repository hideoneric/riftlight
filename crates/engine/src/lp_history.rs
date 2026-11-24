//! Recorded ranked standings over time.
//!
//! No API reports LP history, so the engine records a snapshot of a
//! player's ranked standing whenever it sees one that differs from the last
//! (the LCU's ranked stats for the logged-in player, league entries for a
//! looked-up player). The snapshots are saved in `lp_history.json` next to
//! the settings file. From two snapshots that are one game apart the engine
//! can tell how much LP the game in between won or lost
//! ([`assign_lp_changes`]).

use std::collections::HashMap;
use std::io;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::profile::{MatchView, QueueRank, is_apex, queue};

/// Most snapshots kept per player and queue. Older ones are dropped.
pub const MAX_SNAPSHOTS: usize = 500;

/// A ranked standing at a moment.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct LpSnapshot {
    /// Epoch milliseconds when it was seen.
    pub at_ms: i64,
    /// `RANKED_SOLO_5x5` or `RANKED_FLEX_SR`.
    pub queue: String,
    /// `IRON` to `CHALLENGER`.
    pub tier: String,
    /// `I` to `IV`; empty for apex tiers.
    pub division: String,
    /// League points.
    pub league_points: i64,
    /// Wins this season.
    pub wins: i64,
    /// Losses this season.
    pub losses: i64,
}

impl LpSnapshot {
    /// A snapshot of `rank` at `at_ms`.
    pub fn of(rank: &QueueRank, at_ms: i64) -> LpSnapshot {
        LpSnapshot {
            at_ms,
            queue: rank.queue.clone(),
            tier: rank.tier.clone(),
            division: rank.division.clone(),
            league_points: rank.league_points,
            wins: rank.wins,
            losses: rank.losses,
        }
    }

    /// Games played this season.
    pub fn games(&self) -> i64 {
        self.wins + self.losses
    }

    /// The standing on one scale: 100 per division, 400 per tier, so
    /// Iron IV 0 LP is 0 and Master 0 LP is 2800. `None` for unknown tiers.
    pub fn absolute_lp(&self) -> Option<i64> {
        absolute_lp(&self.tier, &self.division, self.league_points)
    }

    fn same_standing(&self, other: &LpSnapshot) -> bool {
        self.tier == other.tier
            && self.division == other.division
            && self.league_points == other.league_points
            && self.wins == other.wins
            && self.losses == other.losses
    }
}

/// Tier index from Iron (0) to Challenger (9).
pub fn tier_index(tier: &str) -> Option<i64> {
    Some(match tier.to_ascii_uppercase().as_str() {
        "IRON" => 0,
        "BRONZE" => 1,
        "SILVER" => 2,
        "GOLD" => 3,
        "PLATINUM" => 4,
        "EMERALD" => 5,
        "DIAMOND" => 6,
        "MASTER" => 7,
        "GRANDMASTER" => 8,
        "CHALLENGER" => 9,
        _ => return None,
    })
}

/// See [`LpSnapshot::absolute_lp`]. Apex tiers share one ladder from 2800.
pub fn absolute_lp(tier: &str, division: &str, lp: i64) -> Option<i64> {
    let index = tier_index(tier)?;
    if is_apex(tier) {
        return Some(7 * 400 + lp);
    }
    let division = match division {
        "IV" => 0,
        "III" => 1,
        "II" => 2,
        "I" => 3,
        _ => 0,
    };
    Some(index * 400 + division * 100 + lp)
}

/// Snapshots of every player seen, by PUUID.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LpHistory {
    /// Snapshots per PUUID, oldest first.
    pub players: HashMap<String, Vec<LpSnapshot>>,
}

impl LpHistory {
    /// Reads the file. A missing file is an empty history; a broken one is
    /// an error.
    pub fn load(path: &Path) -> io::Result<LpHistory> {
        match std::fs::read(path) {
            Ok(bytes) => serde_json::from_slice(&bytes)
                .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(LpHistory::default()),
            Err(e) => Err(e),
        }
    }

    /// Writes the file (through a temporary file, so a crash cannot leave
    /// half a file).
    pub fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let bytes = serde_json::to_vec(self).map_err(io::Error::other)?;
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, bytes)?;
        std::fs::rename(&tmp, path)
    }

    /// Adds a snapshot for each ranked queue in `ranks` whose standing
    /// differs from the last one recorded. Returns true when anything was
    /// added.
    pub fn record(&mut self, puuid: &str, ranks: &[QueueRank], at_ms: i64) -> bool {
        if puuid.is_empty() {
            return false;
        }
        let list = self.players.entry(puuid.to_owned()).or_default();
        let mut changed = false;
        for rank in ranks.iter().filter(|r| r.is_ranked()) {
            let snapshot = LpSnapshot::of(rank, at_ms);
            let last = list.iter().rev().find(|s| s.queue == rank.queue);
            if last.is_some_and(|l| l.same_standing(&snapshot)) {
                continue;
            }
            list.push(snapshot);
            changed = true;
        }
        if changed {
            list.sort_by_key(|s| s.at_ms);
            for queue in ranks.iter().map(|r| r.queue.as_str()) {
                let count = list.iter().filter(|s| s.queue == queue).count();
                let mut extra = count.saturating_sub(MAX_SNAPSHOTS);
                list.retain(|s| {
                    if extra > 0 && s.queue == queue {
                        extra -= 1;
                        false
                    } else {
                        true
                    }
                });
            }
        }
        changed
    }

    /// Snapshots of a player, oldest first.
    pub fn of(&self, puuid: &str) -> Vec<LpSnapshot> {
        self.players.get(puuid).cloned().unwrap_or_default()
    }
}

/// The LCU queue type of a ranked queue id.
pub fn queue_type(queue_id: i64) -> Option<&'static str> {
    match queue_id {
        queue::RANKED_SOLO => Some("RANKED_SOLO_5x5"),
        queue::RANKED_FLEX => Some("RANKED_FLEX_SR"),
        _ => None,
    }
}

/// Sets `lp_change` on ranked games that fall between two snapshots of the
/// same queue that are exactly one game apart: the game is the only one
/// of that queue that ended between them, and its LP change is the
/// difference of the two standings. Other games keep `None`.
pub fn assign_lp_changes(matches: &mut [MatchView], snapshots: &[LpSnapshot]) {
    for m in matches.iter_mut() {
        m.lp_change = None;
    }
    for queue_name in ["RANKED_SOLO_5x5", "RANKED_FLEX_SR"] {
        let mut list: Vec<&LpSnapshot> =
            snapshots.iter().filter(|s| s.queue == queue_name).collect();
        list.sort_by_key(|s| s.at_ms);
        for pair in list.windows(2) {
            let (before, after) = (pair[0], pair[1]);
            if after.games() != before.games() + 1 {
                continue;
            }
            let (Some(a), Some(b)) = (before.absolute_lp(), after.absolute_lp()) else {
                continue;
            };
            let mut in_window = matches.iter_mut().filter(|m| {
                queue_type(m.queue_id) == Some(queue_name)
                    && !m.is_remake()
                    && m.ended_ms() > before.at_ms
                    && m.ended_ms() <= after.at_ms
            });
            if let (Some(game), None) = (in_window.next(), in_window.next()) {
                game.lp_change = Some(b - a);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rank(lp: i64, wins: i64, losses: i64) -> QueueRank {
        QueueRank {
            queue: "RANKED_SOLO_5x5".to_owned(),
            tier: "GOLD".to_owned(),
            division: "II".to_owned(),
            league_points: lp,
            wins,
            losses,
        }
    }

    fn game(game_id: u64, queue_id: i64, ended_ms: i64) -> MatchView {
        MatchView {
            platform: "EUW1".to_owned(),
            game_id,
            queue_id,
            game_mode: "CLASSIC".to_owned(),
            started_ms: ended_ms - 1_800_000,
            duration_secs: 1800,
            players: Vec::new(),
            teams: Vec::new(),
            lp_change: None,
        }
    }

    #[test]
    fn absolute_scale() {
        assert_eq!(absolute_lp("IRON", "IV", 0), Some(0));
        assert_eq!(absolute_lp("GOLD", "II", 50), Some(3 * 400 + 200 + 50));
        assert_eq!(absolute_lp("MASTER", "", 120), Some(2920));
        assert_eq!(absolute_lp("CHALLENGER", "", 900), Some(3700));
        assert_eq!(absolute_lp("UNRANKED", "", 0), None);
    }

    #[test]
    fn record_skips_unchanged_standings() {
        let mut h = LpHistory::default();
        assert!(h.record("p", &[rank(10, 5, 5)], 1));
        assert!(!h.record("p", &[rank(10, 5, 5)], 2));
        assert!(h.record("p", &[rank(30, 6, 5)], 3));
        assert_eq!(h.of("p").len(), 2);
        assert!(!h.record("", &[rank(30, 6, 5)], 4));
    }

    #[test]
    fn unranked_queues_are_not_recorded() {
        let mut h = LpHistory::default();
        let unranked = QueueRank {
            queue: "RANKED_FLEX_SR".to_owned(),
            ..QueueRank::default()
        };
        assert!(!h.record("p", &[unranked], 1));
    }

    #[test]
    fn lp_change_needs_exactly_one_game_between_snapshots() {
        let snaps = vec![
            LpSnapshot::of(&rank(10, 5, 5), 1_000_000),
            LpSnapshot::of(&rank(30, 6, 5), 5_000_000),
            // Two games later: no change can be assigned.
            LpSnapshot::of(&rank(20, 7, 6), 20_000_000),
        ];
        let mut games = vec![
            game(1, 420, 4_000_000),
            game(2, 420, 10_000_000),
            game(3, 420, 15_000_000),
            game(4, 450, 4_500_000),
        ];
        assign_lp_changes(&mut games, &snaps);
        assert_eq!(games[0].lp_change, Some(20));
        assert_eq!(games[1].lp_change, None);
        assert_eq!(games[2].lp_change, None);
        assert_eq!(games[3].lp_change, None);
    }

    #[test]
    fn lp_change_across_divisions() {
        let before = LpSnapshot::of(&rank(90, 5, 5), 0);
        let mut after = LpSnapshot::of(&rank(12, 6, 5), 10_000_000);
        after.division = "I".to_owned();
        let mut games = vec![game(1, 420, 5_000_000)];
        assign_lp_changes(&mut games, &[before, after]);
        assert_eq!(games[0].lp_change, Some(22));
    }

    #[test]
    fn save_and_load() {
        let dir = std::env::temp_dir().join(format!("rl-lp-{}", std::process::id()));
        let path = dir.join("lp_history.json");
        let mut h = LpHistory::default();
        h.record("p", &[rank(10, 5, 5)], 1);
        h.save(&path).unwrap();
        assert_eq!(LpHistory::load(&path).unwrap(), h);
        assert_eq!(
            LpHistory::load(&dir.join("missing.json")).unwrap(),
            LpHistory::default()
        );
        let _ = std::fs::remove_dir_all(dir);
    }
}
