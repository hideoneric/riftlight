//! Pure aggregation over stored player rows: option ranking, Wilson bounds,
//! skill max derivation, build selection and tier scoring.

use std::collections::{HashMap, HashSet};
use std::hash::Hash;

use crate::classify::{ItemClassifier, completed_items, first_boots};
use crate::model::{
    Build, ChampionAggregate, ChampionStats, Choice, RunePage, Skill, TierEntry, TierGrade,
};

/// z-score for the Wilson lower bound (95% two-sided confidence).
pub const WILSON_Z: f64 = 1.96;

/// How many options each [`ChampionAggregate`] list keeps.
pub const MAX_CHOICES: usize = 10;

/// How many situational items a [`Build`] lists.
pub const SITUATIONAL_ITEMS: usize = 6;

/// Weight of the normalized pick rate in [`tier_score`].
pub const PICK_RATE_WEIGHT: f64 = 0.05;

/// Upper edges of the score percentile for each grade, best first.
/// Top 5% S+, next 15% S, next 20% A, next 25% B, next 20% C, rest D.
pub const TIER_PERCENTILES: [(f64, TierGrade); 5] = [
    (0.05, TierGrade::SPlus),
    (0.20, TierGrade::S),
    (0.40, TierGrade::A),
    (0.65, TierGrade::B),
    (0.85, TierGrade::C),
];

/// Skill order lengths tried in turn; the first length that any game reached
/// is used, so short games still yield an order.
const SKILL_ORDER_LENGTHS: [usize; 3] = [18, 15, 11];

/// Lower bound of the Wilson score interval for `wins` out of `games`.
///
/// Returns 0 for no games. With few games the bound sits well below the raw
/// win rate, so a 2/2 option does not beat a 60/100 one.
pub fn wilson_lower_bound(wins: u32, games: u32, z: f64) -> f64 {
    if games == 0 {
        return 0.0;
    }
    let n = f64::from(games);
    let p = f64::from(wins.min(games)) / n;
    let z2 = z * z;
    let center = p + z2 / (2.0 * n);
    let margin = z * (p * (1.0 - p) / n + z2 / (4.0 * n * n)).sqrt();
    ((center - margin) / (1.0 + z2 / n)).max(0.0)
}

/// Sorts options best first: the most played option wins, equal game counts
/// are broken by the higher Wilson lower bound of the win rate (so a tie
/// goes to the option that is more reliably good, not to a lucky 1-0), and
/// remaining ties by the value for a stable order.
///
/// The minimum sample is applied per champion instead
/// ([`crate::StatsConfig::min_build_games`]): within one champion, a filter
/// on option game counts would never change which option is most played.
pub fn rank_choices<T: Ord + Clone + Hash>(counts: HashMap<T, (u32, u32)>) -> Vec<Choice<T>> {
    let mut choices: Vec<Choice<T>> = counts
        .into_iter()
        .map(|(value, (games, wins))| Choice { value, games, wins })
        .collect();
    choices.sort_by(|a, b| {
        b.games
            .cmp(&a.games)
            .then(
                wilson_lower_bound(b.wins, b.games, WILSON_Z)
                    .total_cmp(&wilson_lower_bound(a.wins, a.games, WILSON_Z)),
            )
            .then_with(|| a.value.cmp(&b.value))
    });
    choices
}

/// Derives the order in which Q, W and E are maxed from a level-up order.
///
/// Abilities that reached rank 5 come first, in the order they got there.
/// Abilities that did not (short games) follow, by rank, then by which
/// reached that rank first. Returns `None` until one ability reaches rank 5,
/// because before that the order is a guess. R is ignored.
pub fn skill_max_order(levels: &[Skill]) -> Option<[Skill; 3]> {
    const BASIC: [Skill; 3] = [Skill::Q, Skill::W, Skill::E];
    const MAX_RANK: u32 = 5;
    let mut rank = [0u32; 3];
    let mut reached_at = [usize::MAX; 3];
    let mut maxed_at = [None; 3];
    for (level, skill) in levels.iter().enumerate() {
        let Some(k) = BASIC.iter().position(|b| b == skill) else {
            continue;
        };
        rank[k] += 1;
        reached_at[k] = level;
        if rank[k] == MAX_RANK {
            maxed_at[k] = Some(level);
        }
    }
    if maxed_at.iter().all(Option::is_none) {
        return None;
    }
    let mut order = [0usize, 1, 2];
    order.sort_by_key(|&k| match maxed_at[k] {
        Some(level) => (0, level, 0),
        None => (1, usize::MAX - rank[k] as usize, reached_at[k]),
    });
    Some(order.map(|k| BASIC[k]))
}

/// One stored player row, as aggregation reads it.
#[derive(Debug, Clone, Default)]
pub(crate) struct PlayerRow {
    pub win: bool,
    pub spells: [i64; 2],
    pub runes: Option<RunePage>,
    pub starting_items: Option<Vec<i64>>,
    pub items: Option<Vec<i64>>,
    pub skills: Option<Vec<Skill>>,
}

fn add<T: Eq + Hash>(map: &mut HashMap<T, (u32, u32)>, key: T, win: bool) {
    let entry = map.entry(key).or_default();
    entry.0 += 1;
    entry.1 += u32::from(win);
}

fn top<T: Ord + Clone + Hash>(counts: HashMap<T, (u32, u32)>) -> Vec<Choice<T>> {
    let mut ranked = rank_choices(counts);
    ranked.truncate(MAX_CHOICES);
    ranked
}

/// Aggregates the rows of one champion, role and patch. Item lists stay
/// empty without a classifier.
pub(crate) fn aggregate_rows(
    patch: &str,
    stats: ChampionStats,
    rows: &[PlayerRow],
    classifier: Option<&dyn ItemClassifier>,
) -> ChampionAggregate {
    let mut pages = HashMap::new();
    let mut spells = HashMap::new();
    let mut starting = HashMap::new();
    let mut core = HashMap::new();
    let mut boots = HashMap::new();
    let mut situational = HashMap::new();
    let mut maxes = HashMap::new();
    let mut orders: [HashMap<Vec<Skill>, (u32, u32)>; 3] = Default::default();

    for row in rows {
        if let Some(page) = row.runes {
            add(&mut pages, page, row.win);
        }
        if row.spells.iter().all(|&s| s > 0) {
            let mut pair = row.spells;
            pair.sort_unstable();
            add(&mut spells, pair, row.win);
        }
        if let Some(items) = row.starting_items.as_ref().filter(|i| !i.is_empty()) {
            let mut set = items.clone();
            set.sort_unstable();
            add(&mut starting, set, row.win);
        }
        if let (Some(items), Some(classifier)) = (&row.items, classifier) {
            let completed = completed_items(items, classifier);
            if completed.len() >= 3 {
                add(&mut core, completed[..3].to_vec(), row.win);
            }
            // Count boots only once the player had time to buy them.
            if completed.len() >= 2 {
                add(&mut boots, first_boots(items, classifier), row.win);
            }
            for &item in completed.iter().skip(3) {
                add(&mut situational, item, row.win);
            }
        }
        if let Some(skills) = &row.skills {
            if let Some(max) = skill_max_order(skills) {
                add(&mut maxes, max, row.win);
            }
            for (map, len) in orders.iter_mut().zip(SKILL_ORDER_LENGTHS) {
                if skills.len() >= len {
                    add(map, skills[..len].to_vec(), row.win);
                }
            }
        }
    }

    let skill_orders = orders
        .into_iter()
        .find(|m| !m.is_empty())
        .map(top)
        .unwrap_or_default();

    ChampionAggregate {
        patch: patch.to_owned(),
        stats,
        rune_pages: top(pages),
        spells: top(spells),
        starting_items: top(starting),
        core_items: top(core),
        boots: top(boots),
        situational_items: top(situational),
        skill_max: top(maxes),
        skill_orders,
    }
}

/// Picks the best option of every aggregate list.
pub(crate) fn build_from(agg: &ChampionAggregate) -> Build {
    let core_items = agg
        .core_items
        .first()
        .map(|c| c.value.clone())
        .unwrap_or_default();
    let core: HashSet<i64> = core_items.iter().copied().collect();
    let skill_order = agg
        .skill_orders
        .first()
        .map(|c| c.value.clone())
        .unwrap_or_default();
    let skill_max = agg
        .skill_max
        .first()
        .map(|c| c.value)
        .or_else(|| skill_max_order(&skill_order))
        .unwrap_or([Skill::Q, Skill::W, Skill::E]);
    Build {
        runes: agg.rune_pages.first().map(|c| c.value).unwrap_or_default(),
        spells: agg.spells.first().map(|c| c.value).unwrap_or_default(),
        starting_items: agg
            .starting_items
            .first()
            .map(|c| c.value.clone())
            .unwrap_or_default(),
        core_items,
        boots: agg.boots.first().and_then(|c| c.value),
        situational_items: agg
            .situational_items
            .iter()
            .map(|c| c.value)
            .filter(|id| !core.contains(id))
            .take(SITUATIONAL_ITEMS)
            .collect(),
        skill_order,
        skill_max,
        games: agg.stats.games,
        win_rate: agg.stats.win_rate,
    }
}

/// The tier list score of a champion in a role:
///
/// `score = wilson_lower_bound(wins, games, 1.96) + 0.05 * pick_rate / max_pick_rate`
///
/// where `max_pick_rate` is the highest pick rate in the role. The Wilson
/// bound rewards a high win rate only as far as the sample supports it; the
/// pick term adds at most 5 percentage points for the most played champion,
/// so popular picks that win as often as niche ones rank higher.
pub fn tier_score(wins: u32, games: u32, pick_rate: f64, max_pick_rate: f64) -> f64 {
    let pick = if max_pick_rate > 0.0 {
        pick_rate / max_pick_rate
    } else {
        0.0
    };
    wilson_lower_bound(wins, games, WILSON_Z) + PICK_RATE_WEIGHT * pick
}

/// Grade for the champion at 0-based `index` of `count` champions sorted
/// by score, best first.
pub fn tier_for_position(index: usize, count: usize) -> TierGrade {
    if count == 0 {
        return TierGrade::D;
    }
    let fraction = index as f64 / count as f64;
    TIER_PERCENTILES
        .iter()
        .find(|(edge, _)| fraction < *edge)
        .map_or(TierGrade::D, |&(_, grade)| grade)
}

/// Scores, sorts and grades champions. Champions below `min_games` are left out.
pub(crate) fn tier_entries(stats: Vec<ChampionStats>, min_games: u32) -> Vec<TierEntry> {
    let eligible: Vec<_> = stats
        .into_iter()
        .filter(|s| s.games >= min_games.max(1))
        .collect();
    let max_pick = eligible.iter().map(|s| s.pick_rate).fold(0.0, f64::max);
    let mut scored: Vec<(f64, ChampionStats)> = eligible
        .into_iter()
        .map(|s| (tier_score(s.wins, s.games, s.pick_rate, max_pick), s))
        .collect();
    scored.sort_by(|a, b| {
        b.0.total_cmp(&a.0)
            .then(b.1.games.cmp(&a.1.games))
            .then(a.1.champion_id.cmp(&b.1.champion_id))
    });
    let count = scored.len();
    scored
        .into_iter()
        .enumerate()
        .map(|(i, (score, stats))| TierEntry {
            rank: u32::try_from(i + 1).unwrap_or(u32::MAX),
            tier: tier_for_position(i, count),
            score,
            stats,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use Skill::{E, Q, R, W};

    #[test]
    fn wilson_matches_reference_values() {
        assert_eq!(wilson_lower_bound(0, 0, WILSON_Z), 0.0);
        // Reference: 50/100 at 95% -> 0.4038.
        assert!((wilson_lower_bound(50, 100, WILSON_Z) - 0.4038).abs() < 1e-3);
        // 1/1 is far from certain.
        assert!((wilson_lower_bound(1, 1, WILSON_Z) - 0.2065).abs() < 1e-3);
        assert!(wilson_lower_bound(60, 100, WILSON_Z) > wilson_lower_bound(2, 2, WILSON_Z));
        // Wins above games are clamped rather than producing NaN.
        assert!(wilson_lower_bound(5, 3, WILSON_Z).is_finite());
    }

    #[test]
    fn ranking_prefers_games_then_wilson() {
        let mut counts = HashMap::new();
        counts.insert("tiny-perfect", (2, 2));
        counts.insert("popular", (10, 4));
        counts.insert("popular-better", (10, 7));
        counts.insert("mid", (6, 6));
        let ranked = rank_choices(counts);
        let order: Vec<_> = ranked.iter().map(|c| c.value).collect();
        assert_eq!(order, ["popular-better", "popular", "mid", "tiny-perfect"]);
    }

    #[test]
    fn equal_games_and_wins_order_by_value() {
        let mut counts = HashMap::new();
        counts.insert(2, (3, 1));
        counts.insert(1, (3, 1));
        counts.insert(3, (3, 2));
        let order: Vec<_> = rank_choices(counts).iter().map(|c| c.value).collect();
        assert_eq!(order, [3, 1, 2]);
    }

    #[test]
    fn skill_max_from_full_order() {
        let order = [Q, E, W, Q, Q, R, Q, E, Q, E, R, E, E, W, W, R, W, W];
        assert_eq!(skill_max_order(&order), Some([Q, E, W]));
    }

    #[test]
    fn skill_max_from_short_game() {
        // Level 11: Q maxed, W 3, E 2.
        let order = [Q, W, E, Q, Q, R, Q, W, Q, W, R];
        assert_eq!(skill_max_order(&order), Some([Q, W, E]));
        // Equal ranks: the one that got there first is ahead.
        let order = [E, Q, W, E, E, R, E, Q, E, W, R];
        assert_eq!(skill_max_order(&order), Some([E, Q, W]));
    }

    #[test]
    fn skill_max_needs_a_maxed_ability() {
        assert_eq!(skill_max_order(&[Q, W, E, Q, Q, R]), None);
        assert_eq!(skill_max_order(&[]), None);
    }

    #[test]
    fn tier_grades_follow_percentiles() {
        let grades: Vec<_> = (0..20).map(|i| tier_for_position(i, 20)).collect();
        assert_eq!(grades[0], TierGrade::SPlus);
        assert_eq!(grades[1], TierGrade::S);
        assert_eq!(grades[4], TierGrade::A);
        assert_eq!(grades[8], TierGrade::B);
        assert_eq!(grades[13], TierGrade::C);
        assert_eq!(grades[17], TierGrade::D);
        assert_eq!(tier_for_position(0, 1), TierGrade::SPlus);
    }

    #[test]
    fn tier_score_adds_pick_rate_bonus() {
        let base = wilson_lower_bound(55, 100, WILSON_Z);
        assert!((tier_score(55, 100, 0.2, 0.2) - (base + PICK_RATE_WEIGHT)).abs() < 1e-12);
        assert!((tier_score(55, 100, 0.1, 0.2) - (base + PICK_RATE_WEIGHT / 2.0)).abs() < 1e-12);
        assert_eq!(tier_score(0, 0, 0.0, 0.0), 0.0);
    }
}
