//! Turns a raw build variant into a [`BlitzBuild`] with a valid rune page.
//!
//! The API returns per-option statistics (games and wins for each keystone,
//! rune, shard, spell pair, item set and skill order), not finished pages,
//! so the decoder picks one option per slot:
//!
//! - Keystone: among keystones with at least 1% of keystone games whose tree
//!   has a kept rune (see below) in each of rows 1 to 3, the best by
//!   [`Ranking`]. When no keystone above 1% has such a tree, any keystone
//!   with one. Its tree is the primary style.
//! - Runes: games and wins are summed per rune id over all `index` values,
//!   runes under 0.3% of all rune games are dropped, and rows come from
//!   [`RuneRows`]. Primary rows 1 to 3 take the best rune of the primary
//!   tree in that row.
//! - Secondary tree: games and wins are summed per tree over the remaining
//!   runes of other trees; trees under 5% of that total are dropped and the
//!   best tree wins. Its best rune is taken, then the best rune from a
//!   different row. The two are ordered by row.
//! - Shards: the most played offense, flex and defense shard among the ids
//!   [`STAT_SHARDS`] allows in that row. Other ids are ignored.
//! - Summoner spells: best pair among pairs with at least 1% of games.
//! - Starting items: the most played set, ordered by
//!   [`StaticRefs::item_gold`], cheapest first, as on the website.
//! - Skill order: the most played entry.
//! - Core items: best path among paths with more than 5% of build games, else
//!   the most played path. Ids stay in the API's order, which is buy order
//!   (the API lists `3009,3190,3109` and `3190,3009,3109` as separate paths).
//! - Late items: from `itemsAfterCore` for the core (exact key, else the
//!   smallest key containing it), the most played follow-up set ordered by
//!   average buy position; then filled to three from situational items with
//!   at least 2.5% of games, most played first.
//! - Situational items: up to seven other items with at least 0.2% of games,
//!   most played first.
//! - Late and situational items skip boots and every item that shares a
//!   group in [`StaticRefs::exclusive_groups`] with a core item or an item
//!   picked before it, so a build never lists two Last Whisper items or two
//!   support quest upgrades.
//!
//! With [`Ranking::Smoothed`] and the champion's role stats as prior, these
//! rules reproduced the rune pages, core items and summoner spells the
//! website showed for Ahri mid, Lee Sin jungle, Thresh support and Jinx bot
//! on patch 16.23.

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

use crate::error::{Error, Result};
use crate::model::{BlitzBuild, Queue, Role, RunePage, SampleSizes};
use crate::raw::{RawBuild, RawItemSet};

const MIN_KEYSTONE_SHARE: f64 = 0.01;
const MIN_RUNE_SHARE: f64 = 0.003;
const MIN_SECONDARY_TREE_SHARE: f64 = 0.05;
const MIN_SPELL_SHARE: f64 = 0.01;
const MIN_CORE_SHARE: f64 = 0.05;
const MIN_LATE_SHARE: f64 = 0.025;
const MIN_SITUATIONAL_SHARE: f64 = 0.002;
const MIN_BOOTS_SHARE: f64 = 0.10;
const LATE_ITEMS: usize = 3;
const SITUATIONAL_ITEMS: usize = 7;

/// Stat shard ids the client accepts in each shard row: offense, flex,
/// defense. Data Dragon's `runesReforged.json` does not list shards, so they
/// are kept here; the layout last changed in patch 14.1.
pub const STAT_SHARDS: [[i64; 3]; 3] = [
    // Adaptive force, attack speed, ability haste.
    [5008, 5005, 5007],
    // Adaptive force, move speed, health scaling.
    [5008, 5010, 5001],
    // Health, tenacity and slow resist, health scaling.
    [5011, 5013, 5001],
];

const SHARD_ROW_NAMES: [&str; 3] = ["offense", "flex", "defense"];

/// Where a rune sits in Data Dragon's `runesReforged.json`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct RuneSlot {
    /// The rune tree (style) id, e.g. 8100 for Domination.
    pub tree_id: i64,
    /// 0 for keystones, 1 to 3 for the other rows.
    pub row: u8,
}

/// Perk id to tree and row, built by the caller from Data Dragon
/// (`tree.id`, index of `tree.slots`, `slot.runes[].id`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RuneRows {
    slots: HashMap<i64, RuneSlot>,
}

impl RuneRows {
    pub fn new() -> Self {
        Self::default()
    }

    /// Records that `perk_id` is in `row` of `tree_id`.
    pub fn insert(&mut self, perk_id: i64, tree_id: i64, row: u8) {
        self.slots.insert(perk_id, RuneSlot { tree_id, row });
    }

    pub fn get(&self, perk_id: i64) -> Option<RuneSlot> {
        self.slots.get(&perk_id).copied()
    }

    pub fn len(&self) -> usize {
        self.slots.len()
    }

    pub fn is_empty(&self) -> bool {
        self.slots.is_empty()
    }
}

impl FromIterator<(i64, RuneSlot)> for RuneRows {
    fn from_iter<I: IntoIterator<Item = (i64, RuneSlot)>>(iter: I) -> Self {
        Self {
            slots: iter.into_iter().collect(),
        }
    }
}

/// Game data the decoder needs but this crate does not load itself.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StaticRefs {
    /// Required: without rows no rune page can be built.
    pub rune_rows: RuneRows,
    /// Item ids tagged `Boots` in Data Dragon. When empty, boots are not
    /// split out and may appear in late and situational items.
    pub boot_ids: HashSet<i64>,
    /// Item id to total cost (`gold.total` in Data Dragon). Orders the
    /// starting items, cheapest first; items without a cost go last. When
    /// empty, the API's order is kept.
    pub item_gold: HashMap<i64, i64>,
    /// Item id to the groups it belongs to, of which a player may own one
    /// item each. Build it with [`crate::exclusive_item_groups`]. When empty,
    /// late and situational items may contain items that exclude each other.
    pub exclusive_groups: HashMap<i64, Vec<String>>,
}

/// How the decoder ranks options that compete for one slot.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Ranking {
    /// Most games wins.
    MostPlayed,
    /// Win rate pulled toward a prior: `(wins + k * p) / (games + k)`, ties
    /// broken by games. Options with few games stay close to `p`, so a rare
    /// option needs a clearly higher win rate to beat a common one.
    Smoothed {
        /// `k`: how many games the prior counts as.
        prior_games: f64,
        /// `p`: the win rate options are pulled toward.
        prior_win_rate: f64,
    },
}

impl Ranking {
    /// The ranking the website's default "Best" view matches: `k` is 1% of
    /// all games in the queue and rank filter, `p` the champion's win rate
    /// in the role. Falls back to `k = 500`, `p = 0.5` for missing values.
    pub fn smoothed_from_stats(total_games: u64, win_rate: f64) -> Self {
        let prior_games = if total_games > 0 {
            total_games as f64 * 0.01
        } else {
            500.0
        };
        let prior_win_rate = if win_rate.is_finite() && win_rate > 0.0 && win_rate < 1.0 {
            win_rate
        } else {
            0.5
        };
        Ranking::Smoothed {
            prior_games,
            prior_win_rate,
        }
    }

    /// The fallback when no champion stats are available.
    pub fn default_smoothed() -> Self {
        Self::smoothed_from_stats(0, f64::NAN)
    }

    fn score(&self, games: f64, wins: f64) -> f64 {
        match *self {
            Ranking::MostPlayed => games,
            Ranking::Smoothed {
                prior_games,
                prior_win_rate,
            } => {
                if games <= 0.0 {
                    return f64::NEG_INFINITY;
                }
                (wins + prior_games * prior_win_rate) / (games + prior_games)
            }
        }
    }

    /// `Less` when `a` ranks before `b`; arguments are `(games, wins)`.
    pub(crate) fn compare(&self, a: (f64, f64), b: (f64, f64)) -> Ordering {
        self.score(b.0, b.1)
            .total_cmp(&self.score(a.0, a.1))
            .then(b.0.total_cmp(&a.0))
    }

    fn best<T>(
        &self,
        items: impl IntoIterator<Item = T>,
        stats: impl Fn(&T) -> (f64, f64),
    ) -> Option<T> {
        items
            .into_iter()
            .min_by(|a, b| self.compare(stats(a), stats(b)))
    }
}

fn most_played<T>(items: impl IntoIterator<Item = T>, games: impl Fn(&T) -> f64) -> Option<T> {
    // `min_by` keeps the first of equal elements, so ties go to API order.
    items
        .into_iter()
        .min_by(|a, b| games(b).total_cmp(&games(a)))
}

/// Keeps items whose share of `total` passes `min`, or all of them when
/// none does (tiny samples).
fn filter_share<T: Clone>(items: &[T], games: impl Fn(&T) -> f64, min: f64) -> Vec<T> {
    let total: f64 = items.iter().map(&games).sum();
    let kept: Vec<T> = items
        .iter()
        .filter(|i| total > 0.0 && games(i) / total >= min)
        .cloned()
        .collect();
    if kept.is_empty() {
        items.to_vec()
    } else {
        kept
    }
}

#[derive(Debug, Clone, Copy)]
struct Agg {
    id: i64,
    slot: RuneSlot,
    games: f64,
    wins: f64,
}

/// Builds the rune page. Fails rather than returning a page the client
/// would reject.
pub fn decode_rune_page(
    raw: &RawBuild,
    rows: &RuneRows,
    ranking: Ranking,
) -> Result<(RunePage, u64)> {
    if rows.is_empty() {
        return Err(Error::Incomplete(
            "no Data Dragon rune rows were supplied".into(),
        ));
    }

    // Per-rune totals over every index.
    let mut by_id: HashMap<i64, Agg> = HashMap::new();
    let mut order = Vec::new();
    let mut total = 0.0;
    for r in &raw.runes {
        let Some(slot) = rows.get(r.rune_id) else {
            continue;
        };
        if !(1..=3).contains(&slot.row) || r.games <= 0.0 {
            continue;
        }
        total += r.games;
        let agg = by_id.entry(r.rune_id).or_insert_with(|| {
            order.push(r.rune_id);
            Agg {
                id: r.rune_id,
                slot,
                games: 0.0,
                wins: 0.0,
            }
        });
        agg.games += r.games;
        agg.wins += r.wins;
    }
    let runes: Vec<Agg> = order
        .iter()
        .map(|id| by_id[id])
        .filter(|a| a.games / total > MIN_RUNE_SHARE)
        .collect();
    // A keystone is usable only if its tree can fill primary rows 1 to 3.
    let full_tree = |tree: i64| {
        (1u8..=3).all(|row| {
            runes
                .iter()
                .any(|a| a.slot.tree_id == tree && a.slot.row == row)
        })
    };

    // Keystone and primary tree.
    let keystones: Vec<_> = raw
        .keystone
        .iter()
        .filter(|k| k.games > 0.0)
        .filter(|k| {
            rows.get(k.keystone_id)
                .is_some_and(|s| s.row == 0 && (k.tree_id == 0 || k.tree_id == s.tree_id))
        })
        .collect();
    let usable = |k: &&crate::raw::RawKeystone| {
        rows.get(k.keystone_id)
            .is_some_and(|s| full_tree(s.tree_id))
    };
    let mut candidates: Vec<_> = filter_share(&keystones, |k| k.games, MIN_KEYSTONE_SHARE)
        .into_iter()
        .filter(usable)
        .collect();
    if candidates.is_empty() {
        candidates = keystones.into_iter().filter(usable).collect();
    }
    let keystone = ranking
        .best(candidates, |k| (k.games, k.wins))
        .ok_or_else(|| {
            Error::Incomplete("no known keystone with runes in all three primary rows".into())
        })?;
    let primary = rows
        .get(keystone.keystone_id)
        .map(|s| s.tree_id)
        .ok_or_else(|| Error::Incomplete("keystone tree unknown".into()))?;

    let mut primary_runes = [0i64; 3];
    for (i, row) in (1u8..=3).enumerate() {
        let candidates = runes
            .iter()
            .filter(|a| a.slot.tree_id == primary && a.slot.row == row);
        primary_runes[i] = ranking
            .best(candidates, |a| (a.games, a.wins))
            .map(|a| a.id)
            .ok_or_else(|| {
                Error::Incomplete(format!("no rune for primary tree {primary} row {row}"))
            })?;
    }

    // Secondary tree.
    let mut trees: Vec<(i64, f64, f64)> = Vec::new();
    for a in runes.iter().filter(|a| a.slot.tree_id != primary) {
        match trees.iter_mut().find(|t| t.0 == a.slot.tree_id) {
            Some(t) => {
                t.1 += a.games;
                t.2 += a.wins;
            }
            None => trees.push((a.slot.tree_id, a.games, a.wins)),
        }
    }
    let trees = filter_share(&trees, |t| t.1, MIN_SECONDARY_TREE_SHARE);
    let secondary = ranking
        .best(trees, |t| (t.1, t.2))
        .map(|t| t.0)
        .ok_or_else(|| Error::Incomplete("no secondary tree".into()))?;

    let mut candidates: Vec<&Agg> = runes
        .iter()
        .filter(|a| a.slot.tree_id == secondary)
        .collect();
    candidates.sort_by(|a, b| ranking.compare((a.games, a.wins), (b.games, b.wins)));
    let first = candidates
        .first()
        .ok_or_else(|| Error::Incomplete(format!("no runes in secondary tree {secondary}")))?;
    let second = candidates
        .iter()
        .find(|a| a.slot.row != first.slot.row)
        .ok_or_else(|| {
            Error::Incomplete(format!(
                "secondary tree {secondary} has runes in one row only"
            ))
        })?;
    let (s1, s2) = if first.slot.row < second.slot.row {
        (first.id, second.id)
    } else {
        (second.id, first.id)
    };

    // Shards.
    let shard = |list: &[crate::raw::RawShard], row: usize| -> Result<i64> {
        let allowed = STAT_SHARDS[row];
        most_played(list.iter().filter(|s| allowed.contains(&s.shard_id)), |s| {
            s.games
        })
        .map(|s| s.shard_id)
        .ok_or_else(|| Error::Incomplete(format!("no {} shard", SHARD_ROW_NAMES[row])))
    };
    let offense = shard(&raw.shards.offense, 0)?;
    let flex = shard(&raw.shards.flex, 1)?;
    let defense = shard(&raw.shards.defense, 2)?;

    let page = RunePage {
        primary_style: primary,
        sub_style: secondary,
        perk_ids: [
            keystone.keystone_id,
            primary_runes[0],
            primary_runes[1],
            primary_runes[2],
            s1,
            s2,
            offense,
            flex,
            defense,
        ],
    };
    validate_rune_page(&page, rows)?;
    Ok((page, keystone.games as u64))
}

/// Checks the rules the LCU enforces: keystone in row 0 of the primary
/// tree, one rune per primary row 1 to 3, two runes from different rows of
/// another tree, and one shard per row from [`STAT_SHARDS`].
pub fn validate_rune_page(page: &RunePage, rows: &RuneRows) -> Result<()> {
    let bad = |msg: String| Err(Error::InvalidRunePage(msg));
    if page.primary_style == page.sub_style {
        return bad(format!(
            "primary and secondary tree are both {}",
            page.primary_style
        ));
    }
    let slot = |id: i64| {
        rows.get(id)
            .ok_or_else(|| Error::InvalidRunePage(format!("unknown perk {id}")))
    };
    let [keystone, p1, p2, p3, s1, s2, o, f, d] = page.perk_ids;
    if slot(keystone)?
        != (RuneSlot {
            tree_id: page.primary_style,
            row: 0,
        })
    {
        return bad(format!(
            "{keystone} is not a keystone of tree {}",
            page.primary_style
        ));
    }
    for (row, id) in [(1u8, p1), (2, p2), (3, p3)] {
        if slot(id)?
            != (RuneSlot {
                tree_id: page.primary_style,
                row,
            })
        {
            return bad(format!(
                "{id} is not in row {row} of tree {}",
                page.primary_style
            ));
        }
    }
    let (a, b) = (slot(s1)?, slot(s2)?);
    if a.tree_id != page.sub_style || b.tree_id != page.sub_style {
        return bad(format!(
            "secondary runes {s1}, {s2} are not both in tree {}",
            page.sub_style
        ));
    }
    if a.row == 0 || b.row == 0 || a.row == b.row {
        return bad(format!(
            "secondary runes {s1}, {s2} must be in different rows 1 to 3"
        ));
    }
    for (row, id) in [o, f, d].into_iter().enumerate() {
        if !STAT_SHARDS[row].contains(&id) {
            return bad(format!("{id} is not a {} stat shard", SHARD_ROW_NAMES[row]));
        }
    }
    Ok(())
}

/// Order in which Q, W and E (1, 2, 3) are maxed. A skill ranks earlier
/// when it reaches its fifth point earlier; skills that never reach it rank
/// by points, then by first level taken. `None` without any basic skill.
pub fn skill_max_order(order: &[u8]) -> Option<[u8; 3]> {
    if !order.iter().any(|s| (1..=3).contains(s)) {
        return None;
    }
    let key = |skill: u8| {
        let mut points = 0;
        let mut fifth = usize::MAX;
        let mut first = usize::MAX;
        for (level, &s) in order.iter().enumerate() {
            if s == skill {
                points += 1;
                first = first.min(level);
                if points == 5 {
                    fifth = level;
                }
            }
        }
        (fifth, std::cmp::Reverse(points), first)
    };
    let mut skills = [1u8, 2, 3];
    skills.sort_by_key(|&s| key(s));
    Some(skills)
}

fn share_of(games: f64, total: f64) -> f64 {
    if total > 0.0 { games / total } else { 0.0 }
}

/// Decodes one build variant.
pub fn decode_build(
    raw: &RawBuild,
    queue: Queue,
    refs: &StaticRefs,
    ranking: Ranking,
) -> Result<BlitzBuild> {
    let (rune_page, keystone_games) = decode_rune_page(raw, &refs.rune_rows, ranking)?;

    // Summoner spells.
    let spells: Vec<&RawItemSet> = raw
        .summoner_spells
        .iter()
        .filter(|s| s.ids.len() == 2 && s.games > 0.0)
        .collect();
    let spells = filter_share(&spells, |s| s.games, MIN_SPELL_SHARE);
    let spells = ranking
        .best(spells, |s| (s.games, s.wins))
        .ok_or_else(|| Error::Incomplete("no summoner spell pair".into()))?;
    let summoner_spells = [spells.ids[0], spells.ids[1]];

    // Starting items.
    let starting = most_played(
        raw.starting_items.iter().filter(|s| !s.ids.is_empty()),
        |s| s.games,
    );
    let mut starting_items = starting.map(|s| s.ids.clone()).unwrap_or_default();
    starting_items.sort_by_key(|id| refs.item_gold.get(id).copied().unwrap_or(i64::MAX));

    // Core path.
    let paths: Vec<&RawItemSet> = raw
        .core_items
        .iter()
        .filter(|c| !c.ids.is_empty())
        .collect();
    let build_games = if raw.games > 0.0 {
        raw.games
    } else {
        paths.iter().map(|c| c.games).sum()
    };
    let common_paths: Vec<&RawItemSet> = paths
        .iter()
        .copied()
        .filter(|c| share_of(c.games, build_games) > MIN_CORE_SHARE)
        .collect();
    let core = if common_paths.is_empty() {
        most_played(paths, |c| c.games)
    } else {
        ranking.best(common_paths, |c| (c.games, c.wins))
    };
    let core_items = core.map(|c| c.ids.clone()).unwrap_or_default();

    // Boots.
    let is_boots = |id: &i64| refs.boot_ids.contains(id);
    let boots = core_items.iter().copied().find(is_boots).or_else(|| {
        most_played(
            raw.situational_items.iter().filter(|i| {
                is_boots(&i.item_id) && share_of(i.games, build_games) > MIN_BOOTS_SHARE
            }),
            |i| i.games,
        )
        .map(|i| i.item_id)
    });

    // Late items.
    let average_index: HashMap<i64, f64> = raw
        .situational_items
        .iter()
        .map(|i| (i.item_id, i.average_index.unwrap_or(99.0)))
        .collect();
    // Starting items are only skipped, not checked for groups: a starting
    // Sheen does not rule out a Spellblade item later.
    let mut picked = Picked {
        taken: starting_items.iter().copied().collect(),
        groups: &refs.exclusive_groups,
        used_groups: HashSet::new(),
    };
    for &id in &core_items {
        picked.taken.insert(id);
        picked.mark_groups(id);
    }
    let mut late_items: Vec<i64> = Vec::new();
    if let Some(follow) = after_core(raw, &core_items) {
        let mut ids: Vec<i64> = follow
            .ids
            .iter()
            .copied()
            .filter(|id| !is_boots(id))
            .collect();
        ids.sort_by(|a, b| {
            let ai = average_index.get(a).copied().unwrap_or(99.0);
            let bi = average_index.get(b).copied().unwrap_or(99.0);
            ai.total_cmp(&bi)
        });
        for id in ids {
            if late_items.len() < LATE_ITEMS && picked.take(id) {
                late_items.push(id);
            }
        }
    }
    let mut situational: Vec<_> = raw
        .situational_items
        .iter()
        .filter(|i| i.item_id > 0)
        .collect();
    situational.sort_by(|a, b| b.games.total_cmp(&a.games));
    for item in &situational {
        if late_items.len() >= LATE_ITEMS {
            break;
        }
        if share_of(item.games, build_games) >= MIN_LATE_SHARE
            && !is_boots(&item.item_id)
            && picked.take(item.item_id)
        {
            late_items.push(item.item_id);
        }
    }

    let mut situational_items = Vec::new();
    for item in &situational {
        if situational_items.len() >= SITUATIONAL_ITEMS {
            break;
        }
        if share_of(item.games, build_games) >= MIN_SITUATIONAL_SHARE
            && !is_boots(&item.item_id)
            && picked.take(item.item_id)
        {
            situational_items.push(item.item_id);
        }
    }

    // Skills.
    let skill = most_played(
        raw.skill_orders
            .iter()
            .filter(|s| !s.skill_order.is_empty()),
        |s| s.games,
    );
    let skill_order = skill.map(|s| s.skill_order.clone()).unwrap_or_default();

    let role = if queue.has_roles() {
        Role::from_name(&raw.individual_position)
    } else {
        None
    };

    Ok(BlitzBuild {
        champion_id: raw.champion_id,
        role,
        queue,
        patch: raw.patch.clone(),
        rank_floor: raw.rank_plus.clone(),
        name_tags: raw.name_tags.clone(),
        games: raw.games as u64,
        win_rate: raw.win_rate,
        pick_rate: raw.pick_rate,
        rune_page,
        summoner_spells,
        starting_items,
        core_items,
        boots,
        late_items,
        situational_items,
        skill_max_order: skill_max_order(&skill_order),
        skill_order,
        samples: SampleSizes {
            build: raw.games as u64,
            keystone: keystone_games,
            summoner_spells: spells.games as u64,
            starting_items: starting.map_or(0, |s| s.games as u64),
            core_items: core.map_or(0, |c| c.games as u64),
            skill_order: skill.map_or(0, |s| s.games as u64),
        },
    })
}

/// Items already in the build and the exclusive groups they use.
struct Picked<'a> {
    taken: HashSet<i64>,
    groups: &'a HashMap<i64, Vec<String>>,
    used_groups: HashSet<&'a str>,
}

impl<'a> Picked<'a> {
    fn mark_groups(&mut self, id: i64) {
        if let Some(names) = self.groups.get(&id) {
            self.used_groups.extend(names.iter().map(String::as_str));
        }
    }

    /// Adds `id` unless it is already in the build or shares an exclusive
    /// group with an item that is. Returns whether it was added.
    fn take(&mut self, id: i64) -> bool {
        let blocked = self
            .groups
            .get(&id)
            .is_some_and(|names| names.iter().any(|n| self.used_groups.contains(n.as_str())));
        if blocked || !self.taken.insert(id) {
            return false;
        }
        self.mark_groups(id);
        true
    }
}

/// The most played follow-up set after `core`: from the entry keyed by the
/// core's sorted ids, else from the smallest key that contains them.
fn after_core<'a>(raw: &'a RawBuild, core: &[i64]) -> Option<&'a RawItemSet> {
    if core.is_empty() {
        return None;
    }
    let core_set: HashSet<i64> = core.iter().copied().collect();
    let parse = |key: &str| -> HashSet<i64> {
        key.split(',')
            .filter_map(|p| p.trim().parse().ok())
            .collect()
    };
    let best_in = |slots: &'a HashMap<String, Vec<RawItemSet>>| {
        most_played(slots.values().flatten(), |s| s.games)
    };
    let mut keys: Vec<(&String, HashSet<i64>)> = raw
        .items_after_core
        .keys()
        .map(|k| (k, parse(k)))
        .filter(|(_, set)| core_set.is_subset(set))
        .collect();
    // Exact matches first, then smaller supersets; stable over key text.
    keys.sort_by(|a, b| a.1.len().cmp(&b.1.len()).then(a.0.cmp(b.0)));
    let smallest = keys.first()?.1.len();
    keys.iter()
        .take_while(|(_, set)| set.len() == smallest)
        .filter_map(|(k, _)| best_in(&raw.items_after_core[*k]))
        .min_by(|a, b| b.games.total_cmp(&a.games))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn smoothing_prefers_volume_for_small_edges() {
        let r = Ranking::Smoothed {
            prior_games: 1000.0,
            prior_win_rate: 0.5,
        };
        // 51% over 10k games beats 60% over 50 games.
        assert_eq!(r.compare((10_000.0, 5_100.0), (50.0, 30.0)), Ordering::Less);
        // A large, clear edge wins.
        assert_eq!(
            r.compare((10_000.0, 5_100.0), (8_000.0, 4_400.0)),
            Ordering::Greater
        );
        assert_eq!(
            Ranking::MostPlayed.compare((2.0, 0.0), (1.0, 1.0)),
            Ordering::Less
        );
    }

    #[test]
    fn smoothed_from_stats_falls_back() {
        assert_eq!(
            Ranking::smoothed_from_stats(0, 2.0),
            Ranking::Smoothed {
                prior_games: 500.0,
                prior_win_rate: 0.5
            }
        );
        assert_eq!(
            Ranking::smoothed_from_stats(100_000, 0.52),
            Ranking::Smoothed {
                prior_games: 1000.0,
                prior_win_rate: 0.52
            }
        );
    }
}
