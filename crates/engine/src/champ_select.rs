//! Champ select helpers beyond the import planner: the game mode, the local
//! player's turn, what recent games say about each player, team damage,
//! favorite champions, synergies with allied picks and the ban and pick
//! suggestion scores.
//!
//! Everything here is pure and tested in `tests/champ_select.rs`. The
//! runtime fills [`crate::ChampSelectView`] with it; the app only renders.

use std::collections::{HashMap, HashSet};

use rl_blitz::{ChampionDamage, DamageShare, SynergyStats};
use rl_lcu::models::{ActionType, ChampSelectSession, MatchHistory};
use rl_stats::{Role, Skill, TierGrade};

use crate::builds::stats_role;
use crate::planner::{champion_choice, position_role};
use crate::profile::lane_role;

// ---------------------------------------------------------------- mode

/// Which champ select layout a queue uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SelectMode {
    /// Summoner's Rift draft, blind or ranked: bans, picks, roles.
    #[default]
    Classic,
    /// ARAM: a rolled champion, a bench and trades.
    Aram,
    /// ARAM: Mayhem. Like ARAM, with augments in game.
    AramMayhem,
    /// Arena: teams of two, no roles.
    Arena,
}

impl SelectMode {
    /// The mode of a queue. Unknown queues with a bench count as ARAM.
    pub fn from_queue(queue_id: Option<i64>, bench_enabled: bool) -> SelectMode {
        match queue_id {
            Some(450 | 100 | 720) => SelectMode::Aram,
            Some(2400) => SelectMode::AramMayhem,
            Some(1700..=1799) => SelectMode::Arena,
            _ if bench_enabled => SelectMode::Aram,
            _ => SelectMode::Classic,
        }
    }

    /// True for ARAM and ARAM: Mayhem.
    pub fn is_aram(self) -> bool {
        matches!(self, SelectMode::Aram | SelectMode::AramMayhem)
    }
}

// ---------------------------------------------------------------- turn

/// Kind of a champ select action of the local player.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TurnKind {
    /// Ban a champion.
    Ban,
    /// Pick a champion.
    Pick,
}

/// The local player's next ban or pick action.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MyAction {
    /// Action id for the LCU action endpoints.
    pub action_id: i64,
    /// Ban or pick.
    pub kind: TurnKind,
    /// Hovered champion, 0 for none.
    pub champion_id: i64,
    /// True while it is the player's turn for this action.
    pub in_progress: bool,
}

/// The local player's action that is in progress, else their next
/// uncompleted one. `None` when spectating or when every action is done.
pub fn my_action(session: &ChampSelectSession) -> Option<MyAction> {
    if session.is_spectating {
        return None;
    }
    let mine = || {
        session.all_actions().filter(|a| {
            a.actor_cell_id == session.local_player_cell_id
                && !a.completed
                && matches!(a.kind, ActionType::Ban | ActionType::Pick)
        })
    };
    let action = mine()
        .find(|a| a.is_in_progress)
        .or_else(|| mine().next())?;
    Some(MyAction {
        action_id: action.id,
        kind: if action.kind == ActionType::Ban {
            TurnKind::Ban
        } else {
            TurnKind::Pick
        },
        champion_id: action.champion_id,
        in_progress: action.is_in_progress,
    })
}

/// Bans and picks the local player completed, as `(action id, kind,
/// champion)`, leaving out the actions in `seen`.
pub fn completed_actions(
    session: &ChampSelectSession,
    seen: &HashSet<i64>,
) -> Vec<(i64, TurnKind, i64)> {
    session
        .all_actions()
        .filter(|a| {
            a.actor_cell_id == session.local_player_cell_id
                && a.completed
                && a.champion_id > 0
                && !seen.contains(&a.id)
        })
        .filter_map(|a| match a.kind {
            ActionType::Ban => Some((a.id, TurnKind::Ban, a.champion_id)),
            ActionType::Pick => Some((a.id, TurnKind::Pick, a.champion_id)),
            _ => None,
        })
        .collect()
}

/// Most favorites kept per list.
pub const MAX_FAVORITES: usize = 12;

/// Puts `champion_id` first in `list` unless it is already there. Keeps at
/// most [`MAX_FAVORITES`]. Returns true when the list changed.
pub fn add_favorite(list: &mut Vec<i64>, champion_id: i64) -> bool {
    if champion_id <= 0 || list.contains(&champion_id) {
        return false;
    }
    list.insert(0, champion_id);
    list.truncate(MAX_FAVORITES);
    true
}

// ---------------------------------------------------------------- players

/// A player's games on one champion in their recent match history.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ChampionRecord {
    /// Champion key.
    pub champion_id: i64,
    /// Games.
    pub games: u32,
    /// Wins.
    pub wins: u32,
    /// Kills, summed.
    pub kills: i64,
    /// Deaths, summed.
    pub deaths: i64,
    /// Assists, summed.
    pub assists: i64,
    /// Role played most on the champion, `None` when the history has none.
    pub role: Option<Role>,
}

impl ChampionRecord {
    /// Losses.
    pub fn losses(&self) -> u32 {
        self.games - self.wins
    }

    /// Wins over games, 0 without games.
    pub fn win_rate(&self) -> f64 {
        if self.games == 0 {
            0.0
        } else {
            f64::from(self.wins) / f64::from(self.games)
        }
    }

    /// (kills + assists) / deaths, with deaths counted as at least 1.
    pub fn kda(&self) -> f64 {
        (self.kills + self.assists) as f64 / self.deaths.max(1) as f64
    }

    /// Average kills, deaths and assists per game.
    pub fn averages(&self) -> (f64, f64, f64) {
        let games = f64::from(self.games.max(1));
        (
            self.kills as f64 / games,
            self.deaths as f64 / games,
            self.assists as f64 / games,
        )
    }
}

/// What Riftlight knows about a champ select player beyond the session:
/// their recent games per champion and their champion mastery levels.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PlayerInsight {
    /// Recent games per champion, most played first.
    pub recent: Vec<ChampionRecord>,
    /// Mastery level by champion key. Empty when unknown (no Riot API key).
    pub masteries: HashMap<i64, i64>,
}

impl PlayerInsight {
    /// The record of one champion, if the player played it recently.
    pub fn record(&self, champion_id: i64) -> Option<ChampionRecord> {
        self.recent
            .iter()
            .find(|r| r.champion_id == champion_id)
            .copied()
    }

    /// How comfortable the player is on a champion, 0 to 1: mastery level
    /// (10 or more counts fully) and recent games (5 or more counts fully),
    /// whichever is higher.
    pub fn comfort(&self, champion_id: i64) -> f64 {
        let mastery = self
            .masteries
            .get(&champion_id)
            .map_or(0.0, |&level| (level as f64 / 10.0).min(1.0));
        let games = self
            .record(champion_id)
            .map_or(0.0, |r| (f64::from(r.games) / 5.0).min(1.0));
        mastery.max(games)
    }
}

/// Per champion records of `puuid` in a match history, most played first
/// (ties: more wins first, then champion key).
pub fn records_from_history(history: &MatchHistory, puuid: &str) -> Vec<ChampionRecord> {
    let mut by_champion: HashMap<i64, ChampionRecord> = HashMap::new();
    let mut roles: HashMap<(i64, Role), u32> = HashMap::new();
    for game in &history.games.games {
        let Some(p) = game.participant_by_puuid(puuid) else {
            continue;
        };
        if p.champion_id <= 0 {
            continue;
        }
        let record = by_champion.entry(p.champion_id).or_insert(ChampionRecord {
            champion_id: p.champion_id,
            ..ChampionRecord::default()
        });
        record.games += 1;
        record.wins += u32::from(p.stats.win);
        record.kills += p.stats.kills;
        record.deaths += p.stats.deaths;
        record.assists += p.stats.assists;
        if let Some(role) = lane_role(&p.timeline.lane, &p.timeline.role) {
            *roles.entry((p.champion_id, role)).or_default() += 1;
        }
    }
    for record in by_champion.values_mut() {
        let games = |role: &Role| roles.get(&(record.champion_id, *role)).copied();
        record.role = Role::ALL
            .into_iter()
            .filter(|role| games(role).is_some())
            .max_by_key(games);
    }
    let mut records: Vec<ChampionRecord> = by_champion.into_values().collect();
    records.sort_by(|a, b| {
        b.games
            .cmp(&a.games)
            .then(b.wins.cmp(&a.wins))
            .then(a.champion_id.cmp(&b.champion_id))
    });
    records
}

// ---------------------------------------------------------------- champion meta

/// Damage split and win rate change per champion for the session's queue
/// (Blitz.gg `champion_postmatch_stats`). Empty when unavailable.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SelectMeta {
    /// Damage to champions by type, from the all-roles row (or the role
    /// with the most games).
    pub damage: HashMap<i64, DamageShare>,
    /// Win rate this patch minus last patch, by champion and role (`None`
    /// for all roles).
    pub win_rate_change: HashMap<(i64, Option<Role>), f64>,
    /// Win rate this patch, from the same row as `damage`.
    pub win_rate: HashMap<i64, f64>,
}

impl SelectMeta {
    /// Builds the maps from Blitz.gg rows.
    pub fn from_rows(rows: &[ChampionDamage]) -> SelectMeta {
        let mut meta = SelectMeta::default();
        // Damage: the ALL row wins, else the row with the most games.
        let mut damage_games: HashMap<i64, (bool, u64)> = HashMap::new();
        for row in rows {
            if let Some(previous) = row.previous_win_rate {
                meta.win_rate_change.insert(
                    (row.champion_id, row.role.map(stats_role)),
                    row.win_rate - previous,
                );
            }
            let Some(damage) = row.damage else { continue };
            let rank = (row.role.is_none(), row.games);
            let better = damage_games
                .get(&row.champion_id)
                .is_none_or(|&best| rank > best);
            if better {
                damage_games.insert(row.champion_id, rank);
                meta.damage.insert(row.champion_id, damage);
                meta.win_rate.insert(row.champion_id, row.win_rate);
            }
        }
        meta
    }

    /// Win rate change of a champion in a role, falling back to all roles.
    pub fn win_rate_change(&self, champion_id: i64, role: Option<Role>) -> Option<f64> {
        self.win_rate_change
            .get(&(champion_id, role))
            .or_else(|| self.win_rate_change.get(&(champion_id, None)))
            .copied()
    }
}

/// The average damage split of the champions that have one. `None` when
/// none of them does.
pub fn team_damage(champions: &[i64], damage: &HashMap<i64, DamageShare>) -> Option<DamageShare> {
    let known: Vec<&DamageShare> = champions
        .iter()
        .filter(|&&c| c > 0)
        .filter_map(|c| damage.get(c))
        .collect();
    if known.is_empty() {
        return None;
    }
    let n = known.len() as f64;
    Some(DamageShare {
        physical: known.iter().map(|d| d.physical).sum::<f64>() / n,
        magic: known.iter().map(|d| d.magic).sum::<f64>() / n,
        true_damage: known.iter().map(|d| d.true_damage).sum::<f64>() / n,
    })
}

/// Whole percentages of a damage split that add up to 100.
pub fn damage_percents(share: &DamageShare) -> (u32, u32, u32) {
    let ad = (share.physical * 100.0).round().clamp(0.0, 100.0) as u32;
    let ap = (share.magic * 100.0).round().clamp(0.0, 100.0) as u32;
    let ap = ap.min(100 - ad);
    (ad, ap, 100 - ad - ap)
}

/// The lobby chat line for a team's damage split.
pub fn damage_message(team: &str, share: &DamageShare) -> String {
    let (ad, ap, true_damage) = damage_percents(share);
    format!("{team} damage: {ad}% AD, {ap}% AP, {true_damage}% true")
}

// ---------------------------------------------------------------- suggestions

/// The four parts of a suggestion score.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WeightKind {
    /// Tier list standing.
    Meta,
    /// Matchups against the enemy team.
    Counter,
    /// How the champion fills the team's damage gap.
    TeamFit,
    /// The player's mastery and recent games.
    Comfort,
}

impl WeightKind {
    /// All parts in display order.
    pub const ALL: [WeightKind; 4] = [
        WeightKind::Meta,
        WeightKind::Counter,
        WeightKind::TeamFit,
        WeightKind::Comfort,
    ];
}

/// Named weight sets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WeightPreset {
    /// Even mix, counters and comfort first.
    Balanced,
    /// Mostly comfort.
    OneTrick,
    /// Mostly the tier list.
    MetaFollower,
    /// Mostly counters.
    HardCounter,
    /// Counters, judged by the lane matchup.
    LaneBully,
    /// Mostly team fit.
    TeamPlayer,
    /// Meta and comfort.
    Climber,
}

impl WeightPreset {
    /// All presets in display order.
    pub const ALL: [WeightPreset; 7] = [
        WeightPreset::Balanced,
        WeightPreset::OneTrick,
        WeightPreset::MetaFollower,
        WeightPreset::HardCounter,
        WeightPreset::LaneBully,
        WeightPreset::TeamPlayer,
        WeightPreset::Climber,
    ];

    /// Display name.
    pub fn label(self) -> &'static str {
        match self {
            WeightPreset::Balanced => "Balanced",
            WeightPreset::OneTrick => "One Trick",
            WeightPreset::MetaFollower => "Meta Follower",
            WeightPreset::HardCounter => "Hard Counter",
            WeightPreset::LaneBully => "Lane Bully",
            WeightPreset::TeamPlayer => "Team Player",
            WeightPreset::Climber => "Climber",
        }
    }

    /// The weights of the preset.
    pub fn weights(self) -> SuggestionWeights {
        let (meta, counter, team_fit, comfort, game) = match self {
            WeightPreset::Balanced => (22, 36, 12, 30, 50),
            WeightPreset::OneTrick => (10, 10, 10, 70, 50),
            WeightPreset::MetaFollower => (60, 15, 10, 15, 50),
            WeightPreset::HardCounter => (15, 65, 10, 10, 50),
            WeightPreset::LaneBully => (20, 50, 10, 20, 0),
            WeightPreset::TeamPlayer => (15, 20, 50, 15, 100),
            WeightPreset::Climber => (35, 25, 10, 30, 50),
        };
        SuggestionWeights {
            meta,
            counter,
            team_fit,
            comfort,
            game_share: game,
            locked: [false; 4],
        }
    }
}

/// Weights of the suggestion score, in percent. The four parts always add
/// up to 100. `game_share` splits the counter part between the whole enemy
/// team (game win rate) and the lane opponent (lane win rate).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SuggestionWeights {
    /// Meta weight.
    pub meta: u32,
    /// Counter weight.
    pub counter: u32,
    /// Team fit weight.
    pub team_fit: u32,
    /// Comfort weight.
    pub comfort: u32,
    /// Percent of the counter part judged against the whole enemy team;
    /// the rest is the lane opponent.
    pub game_share: u32,
    /// Parts the user locked, in [`WeightKind::ALL`] order. Locked parts
    /// keep their value when another part changes.
    pub locked: [bool; 4],
}

impl Default for SuggestionWeights {
    fn default() -> Self {
        WeightPreset::Balanced.weights()
    }
}

impl SuggestionWeights {
    /// The weight of one part.
    pub fn get(&self, kind: WeightKind) -> u32 {
        match kind {
            WeightKind::Meta => self.meta,
            WeightKind::Counter => self.counter,
            WeightKind::TeamFit => self.team_fit,
            WeightKind::Comfort => self.comfort,
        }
    }

    fn slot(&mut self, kind: WeightKind) -> &mut u32 {
        match kind {
            WeightKind::Meta => &mut self.meta,
            WeightKind::Counter => &mut self.counter,
            WeightKind::TeamFit => &mut self.team_fit,
            WeightKind::Comfort => &mut self.comfort,
        }
    }

    fn index(kind: WeightKind) -> usize {
        WeightKind::ALL
            .iter()
            .position(|&k| k == kind)
            .unwrap_or_default()
    }

    /// True when the part is locked.
    pub fn is_locked(&self, kind: WeightKind) -> bool {
        self.locked[Self::index(kind)]
    }

    /// Locks or unlocks a part.
    pub fn toggle_lock(&mut self, kind: WeightKind) {
        let i = Self::index(kind);
        self.locked[i] = !self.locked[i];
    }

    /// Sets one part and spreads the difference over the other unlocked
    /// parts, in proportion to their values, so the total stays 100. The
    /// value is capped at what the locked parts leave.
    pub fn set(&mut self, kind: WeightKind, value: u32) {
        let others: Vec<WeightKind> = WeightKind::ALL
            .into_iter()
            .filter(|&k| k != kind && !self.is_locked(k))
            .collect();
        let locked_total: u32 = WeightKind::ALL
            .into_iter()
            .filter(|&k| k != kind && self.is_locked(k))
            .map(|k| self.get(k))
            .sum();
        let room = 100 - locked_total.min(100);
        if others.is_empty() {
            return;
        }
        let value = value.min(room);
        *self.slot(kind) = value;
        let rest = room - value;
        let current: u32 = others.iter().map(|&k| self.get(k)).sum();
        let mut given = 0;
        for (i, &k) in others.iter().enumerate() {
            let share = if i + 1 == others.len() {
                rest - given
            } else if current == 0 {
                rest / others.len() as u32
            } else {
                (u64::from(rest) * u64::from(self.get(k)) / u64::from(current)) as u32
            };
            *self.slot(k) = share;
            given += share;
        }
    }

    /// The preset these weights equal, if any.
    pub fn preset(&self) -> Option<WeightPreset> {
        WeightPreset::ALL.into_iter().find(|p| {
            let w = p.weights();
            (w.meta, w.counter, w.team_fit, w.comfort, w.game_share)
                == (
                    self.meta,
                    self.counter,
                    self.team_fit,
                    self.comfort,
                    self.game_share,
                )
        })
    }
}

/// A champion to score.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Candidate {
    /// Champion key.
    pub champion_id: i64,
    /// Tier list standing, 1 for the best and 0 for the worst.
    pub meta: f64,
    /// Champions it does well against.
    pub strong_against: Vec<i64>,
    /// Champions it does poorly against.
    pub weak_against: Vec<i64>,
}

/// What the score is judged against.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SuggestionContext {
    /// Enemy champions known so far.
    pub enemies: Vec<i64>,
    /// The lane opponent, when known.
    pub lane_opponent: Option<i64>,
    /// Allied champions picked or declared so far (not the local player).
    pub allies: Vec<i64>,
    /// Damage split per champion.
    pub damage: HashMap<i64, DamageShare>,
    /// Comfort per champion, 0 to 1.
    pub comfort: HashMap<i64, f64>,
}

/// 0 to 1: 0.5 plus half the net share of `opponents` the candidate is
/// strong against.
fn counter_value(c: &Candidate, opponents: &[i64]) -> f64 {
    if opponents.is_empty() {
        return 0.5;
    }
    let strong = opponents
        .iter()
        .filter(|o| c.strong_against.contains(o))
        .count() as f64;
    let weak = opponents
        .iter()
        .filter(|o| c.weak_against.contains(o))
        .count() as f64;
    (0.5 + 0.5 * (strong - weak) / opponents.len() as f64).clamp(0.0, 1.0)
}

/// 0 to 1: how close the team gets to an even AD and AP split with the
/// candidate added. 0.5 when damage data is missing.
fn team_fit_value(c: &Candidate, ctx: &SuggestionContext) -> f64 {
    if !ctx.damage.contains_key(&c.champion_id) {
        return 0.5;
    }
    let mut team: Vec<i64> = ctx.allies.clone();
    team.push(c.champion_id);
    let Some(split) = team_damage(&team, &ctx.damage) else {
        return 0.5;
    };
    let magic_side = split.magic + split.true_damage / 2.0;
    1.0 - ((magic_side - 0.5).abs() * 2.0).min(1.0)
}

/// The pick score of a candidate, 0 to 100.
pub fn pick_score(c: &Candidate, ctx: &SuggestionContext, w: &SuggestionWeights) -> f64 {
    let game = f64::from(w.game_share.min(100)) / 100.0;
    let lane = ctx.lane_opponent.map_or_else(
        || counter_value(c, &ctx.enemies),
        |o| counter_value(c, &[o]),
    );
    let counter = game * counter_value(c, &ctx.enemies) + (1.0 - game) * lane;
    let parts = [
        (w.meta, c.meta.clamp(0.0, 1.0)),
        (w.counter, counter),
        (w.team_fit, team_fit_value(c, ctx)),
        (
            w.comfort,
            ctx.comfort
                .get(&c.champion_id)
                .copied()
                .unwrap_or(0.0)
                .clamp(0.0, 1.0),
        ),
    ];
    weighted(&parts)
}

/// The ban score of a candidate, 0 to 100: how threatening it is by the
/// meta and by its matchups against the allies declared so far.
pub fn ban_score(c: &Candidate, ctx: &SuggestionContext, w: &SuggestionWeights) -> f64 {
    let threat = if ctx.allies.is_empty() {
        0.5
    } else {
        let beats = ctx
            .allies
            .iter()
            .filter(|a| c.strong_against.contains(a))
            .count() as f64;
        let loses = ctx
            .allies
            .iter()
            .filter(|a| c.weak_against.contains(a))
            .count() as f64;
        (0.5 + 0.5 * (beats - loses) / ctx.allies.len() as f64).clamp(0.0, 1.0)
    };
    let parts = [
        (w.meta + w.comfort + w.team_fit, c.meta.clamp(0.0, 1.0)),
        (w.counter, threat),
    ];
    weighted(&parts)
}

fn weighted(parts: &[(u32, f64)]) -> f64 {
    let total: u32 = parts.iter().map(|(w, _)| w).sum();
    if total == 0 {
        return 0.0;
    }
    100.0 * parts.iter().map(|&(w, v)| f64::from(w) * v).sum::<f64>() / f64::from(total)
}

/// Candidates sorted by score, best first, with their scores. Ties keep the
/// input order.
pub fn rank_candidates(
    candidates: &[Candidate],
    mut score: impl FnMut(&Candidate) -> f64,
) -> Vec<(Candidate, f64)> {
    let mut scored: Vec<(Candidate, f64)> =
        candidates.iter().map(|c| (c.clone(), score(c))).collect();
    scored.sort_by(|a, b| b.1.total_cmp(&a.1));
    scored
}

// ---------------------------------------------------------------- synergies

/// The allies whose synergies the local player needs: `(champion, role)`
/// of each teammate with a champion and an assigned role other than
/// `my_role`, in team order. Empty without a role (blind pick).
pub fn synergy_allies(session: &ChampSelectSession, my_role: Option<Role>) -> Vec<(i64, Role)> {
    let Some(my_role) = my_role else {
        return Vec::new();
    };
    session
        .my_team
        .iter()
        .filter(|p| p.cell_id != session.local_player_cell_id)
        .filter_map(|p| {
            let champion = champion_choice(session, p).champion_id;
            let role = position_role(&p.assigned_position)?;
            (champion > 0 && role != my_role).then_some((champion, role))
        })
        .collect()
}

/// Blitz.gg synergy rows as list entries: best synergy tier first, then
/// the higher win rate. Rows without games are dropped.
pub fn synergy_entries(rows: &[SynergyStats]) -> Vec<SynergyEntry> {
    let mut rows: Vec<&SynergyStats> = rows.iter().filter(|r| r.games > 0).collect();
    rows.sort_by(|a, b| {
        a.tier
            .unwrap_or(u8::MAX)
            .cmp(&b.tier.unwrap_or(u8::MAX))
            .then(b.win_rate.total_cmp(&a.win_rate))
    });
    rows.into_iter()
        .map(|r| SynergyEntry {
            champion_id: r.ally_id,
            games: r.games,
            win_rate: r.win_rate,
        })
        .collect()
}

/// A champion that does well with an ally's champion.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SynergyEntry {
    /// Champion key.
    pub champion_id: i64,
    /// Games played together.
    pub games: u64,
    /// Win rate of those games.
    pub win_rate: f64,
}

/// Synergies of one allied champion, best first.
#[derive(Debug, Clone, PartialEq)]
pub struct SynergyList {
    /// The ally's champion.
    pub with_champion: i64,
    /// Champions that pair well with it.
    pub entries: Vec<SynergyEntry>,
}

// ---------------------------------------------------------------- arena
//
// Filled from Blitz.gg by `crate::arena`.

/// An Arena champion row.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ArenaChampion {
    /// Champion key.
    pub champion_id: i64,
    /// Tier grade.
    pub tier: TierGrade,
    /// Games.
    pub games: u64,
    /// Share of games finished first.
    pub first_rate: f64,
    /// Average placement, 1 to 8.
    pub avg_place: f64,
}

/// An Arena 3v3 team.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ArenaTrio {
    /// The three champions.
    pub champions: [i64; 3],
    /// Tier grade.
    pub tier: TierGrade,
    /// Share of games finished first.
    pub first_rate: f64,
    /// Average placement.
    pub avg_place: f64,
}

/// An item in an Arena build with its pick rate and tier.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ArenaItem {
    /// Item id.
    pub item_id: i64,
    /// Pick rate.
    pub pick_rate: f64,
    /// Tier grade.
    pub tier: TierGrade,
}

/// An Arena build: prismatic items, common items, starting items and boots,
/// and the skill order.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ArenaBuild {
    /// Prismatic items.
    pub prismatics: Vec<ArenaItem>,
    /// Common items.
    pub common: Vec<ArenaItem>,
    /// Starting items and boots.
    pub starting: Vec<ArenaItem>,
    /// Ability per level.
    pub skill_order: Vec<Skill>,
}

/// Arena suggestions and the build for the pick: general Blitz.gg
/// statistics, not the augments or items the game offers.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ArenaData {
    /// Champions the community picks most.
    pub crowd_favorites: Vec<ArenaChampion>,
    /// Best champions by placement.
    pub best_champions: Vec<ArenaChampion>,
    /// The teammate's champion, when picked.
    pub teammate: Option<i64>,
    /// Best partners for the teammate's champion.
    pub synergies: Vec<ArenaChampion>,
    /// Best Arena 3v3 teams.
    pub trios: Vec<ArenaTrio>,
    /// Build for the local pick.
    pub build: Option<ArenaBuild>,
    /// True while the teammate's synergies are loading.
    pub synergies_loading: bool,
    /// True while the local pick's build is loading.
    pub build_loading: bool,
}
