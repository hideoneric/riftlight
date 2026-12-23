//! Numbers the profile and match details pages compute from games:
//! player ranking and badges, a win probability estimate, farming and
//! combat analysis against a benchmark, play sessions and per-champion
//! totals.
//!
//! # The estimates
//!
//! Riot reports no win probability and no performance score, so these are
//! simple, documented models. They are estimates, and the UI says so.
//!
//! - **Performance score** ([`performance_scores`]): per player,
//!   `0.30 * min(KDA, 10) / 10 + 0.25 * kill participation +
//!   0.25 * damage / most damage + 0.10 * gold / most gold +
//!   0.10 * vision / most vision`, plus 0.05 for a win. Players are
//!   ranked by it; first is "MVP".
//! - **Win probability** ([`win_probability`]): at each timeline frame,
//!   `p = 1 / (1 + e^-z)` for the subject's team with
//!   `z = gold lead / (1000 + 100 * minute) + 0.25 * tower lead +
//!   0.3 * dragon lead + 0.6 * baron lead + 0.4 * inhibitor lead`.
//!   A gold lead counts less as the game goes on.
//! - **Gold value of CS**: 21 gold per minion ([`GOLD_PER_CS`]), the
//!   average over melee, caster and cannon minions.
//! - **Analysis scores** (0 to 100): 50 means "equal to the benchmark
//!   average"; every 1% above or below the average moves the score by one
//!   point. Labels: under 25 Poor, under 50 Fair, under 75 Good, else
//!   Excellent.

use std::collections::HashMap;

use rl_stats::Role;

use crate::profile::{Benchmark, EventKind, MatchTimeline, MatchView, PlayerStats};

/// Average gold of one minion.
pub const GOLD_PER_CS: f64 = 21.0;
/// End of the lane phase in minutes.
pub const LANE_PHASE_END: i64 = 14;
/// End of the mid game in minutes.
pub const MID_GAME_END: i64 = 24;
/// Gold of a kill without bounty or assists.
pub const KILL_GOLD: i64 = 300;
/// Most time between two games of one play session.
pub const SESSION_GAP_MS: i64 = 3 * 3_600_000;

// ---------------------------------------------------------------- ranking

/// Performance score of every player (see the module doc), same order as
/// `game.players`.
pub fn performance_scores(game: &MatchView) -> Vec<f64> {
    let max = |f: fn(&PlayerStats) -> i64| game.players.iter().map(f).max().unwrap_or(0).max(1);
    let max_damage = max(|p| p.damage_to_champions.total) as f64;
    let max_gold = max(|p| p.gold_earned) as f64;
    let max_vision = max(|p| p.vision_score) as f64;
    game.players
        .iter()
        .map(|p| {
            let kda = p.kda().unwrap_or((p.kills + p.assists) as f64).min(10.0) / 10.0;
            let kp = game.kill_participation(p).unwrap_or(0.0);
            0.30 * kda
                + 0.25 * kp
                + 0.25 * p.damage_to_champions.total as f64 / max_damage
                + 0.10 * p.gold_earned as f64 / max_gold
                + 0.10 * p.vision_score as f64 / max_vision
                + if p.win { 0.05 } else { 0.0 }
        })
        .collect()
}

/// Rank of every player by performance score, 1 for the best.
pub fn performance_ranks(game: &MatchView) -> Vec<usize> {
    let scores = performance_scores(game);
    let mut order: Vec<usize> = (0..scores.len()).collect();
    order.sort_by(|&a, &b| scores[b].total_cmp(&scores[a]).then(a.cmp(&b)));
    let mut ranks = vec![0; scores.len()];
    for (rank, i) in order.into_iter().enumerate() {
        ranks[i] = rank + 1;
    }
    ranks
}

/// "MVP" for 1, else "2nd", "3rd", "10th".
pub fn rank_label(rank: usize) -> String {
    match rank {
        1 => "MVP".to_owned(),
        n => ordinal(n),
    }
}

/// "1st", "2nd", "3rd", "4th", ... "11th", "12th", "13th", "21st".
pub fn ordinal(n: usize) -> String {
    let suffix = match (n % 10, n % 100) {
        (_, 11..=13) => "th",
        (1, _) => "st",
        (2, _) => "nd",
        (3, _) => "rd",
        _ => "th",
    };
    format!("{n}{suffix}")
}

/// What a badge celebrates. The UI picks the icon from it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BadgeKind {
    /// Performance rank (MVP, 2nd, ...).
    Rank,
    /// Double to penta kill.
    MultiKill,
    /// Most damage to champions in the game.
    TopDamage,
    /// Most gold in the game.
    MostGold,
    /// Most CS in the game.
    TopCs,
    /// Highest vision score in the game.
    MostVision,
    /// No deaths.
    Deathless,
    /// First blood.
    FirstBlood,
    /// Most damage taken in the game.
    MostTanked,
    /// Arena placement.
    Placement,
}

/// A badge on a match card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Badge {
    /// Kind.
    pub kind: BadgeKind,
    /// Text ("MVP", "Quadra Kill", "Top Damage").
    pub label: String,
}

/// Badges the player at `index` earned, most notable first.
pub fn badges(game: &MatchView, index: usize) -> Vec<Badge> {
    let Some(p) = game.players.get(index) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let badge = |kind, label: &str| Badge {
        kind,
        label: label.to_owned(),
    };
    if game.is_arena() {
        if p.placement > 0 {
            out.push(Badge {
                kind: BadgeKind::Placement,
                label: ordinal(p.placement as usize),
            });
        }
    } else if let Some(&rank) = performance_ranks(game).get(index) {
        out.push(Badge {
            kind: BadgeKind::Rank,
            label: rank_label(rank),
        });
    }
    let multi = ["Double Kill", "Triple Kill", "Quadra Kill", "Penta Kill"];
    if let Some(i) = (1..4).rev().find(|&i| p.multi_kills[i] > 0) {
        out.push(badge(BadgeKind::MultiKill, multi[i]));
    }
    let best = |f: fn(&PlayerStats) -> i64| {
        let value = f(p);
        value > 0 && game.players.iter().all(|o| f(o) <= value)
    };
    if best(|p| p.damage_to_champions.total) {
        out.push(badge(BadgeKind::TopDamage, "Top Damage"));
    }
    if best(|p| p.gold_earned) {
        out.push(badge(BadgeKind::MostGold, "Most Gold"));
    }
    if !game.is_aram() && !game.is_arena() && best(|p| p.cs()) {
        out.push(badge(BadgeKind::TopCs, "Top CS"));
    }
    if p.deaths == 0 && p.kills + p.assists >= 5 {
        out.push(badge(BadgeKind::Deathless, "Deathless"));
    }
    if best(|p| p.damage_taken.total) {
        out.push(badge(BadgeKind::MostTanked, "Most Tanked"));
    }
    if !game.is_aram() && best(|p| p.vision_score) {
        out.push(badge(BadgeKind::MostVision, "Most Vision"));
    }
    if p.first_blood {
        out.push(badge(BadgeKind::FirstBlood, "First Blood"));
    }
    if p.multi_kills[0] > 0 && !out.iter().any(|b| b.kind == BadgeKind::MultiKill) {
        out.push(badge(BadgeKind::MultiKill, multi[0]));
    }
    out
}

// ---------------------------------------------------------------- win probability

fn sigmoid(z: f64) -> f64 {
    1.0 / (1.0 + (-z).exp())
}

/// The model's `z` for a gold lead at a minute (other leads 0).
fn gold_term(gold_lead: f64, minute: f64) -> f64 {
    gold_lead / (1000.0 + 100.0 * minute)
}

/// One point of a per-minute series.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SeriesPoint {
    /// Minute of the frame.
    pub minute: i64,
    /// Value.
    pub value: f64,
}

/// Leads of `team_id` over the other side at each frame: gold from the
/// frames, towers, dragons, barons and inhibitors from the events so far.
fn leads(game: &MatchView, timeline: &MatchTimeline, team_id: i64) -> Vec<(i64, [f64; 5])> {
    let arena = game.is_arena();
    let mine: Vec<bool> = game
        .players
        .iter()
        .map(|p| p.team(arena) == team_id)
        .collect();
    let mut objective = [0.0f64; 4];
    let mut events = timeline.events.iter().peekable();
    timeline
        .frames
        .iter()
        .map(|f| {
            while let Some(e) = events.next_if(|e| e.timestamp_ms <= f.timestamp_ms) {
                let sign = |ours: bool| if ours { 1.0 } else { -1.0 };
                match &e.kind {
                    EventKind::Building {
                        team_id: owner,
                        inhibitor,
                        ..
                    } => {
                        let slot = if *inhibitor { 3 } else { 0 };
                        objective[slot] += sign(*owner != team_id);
                    }
                    EventKind::Monster {
                        team_id: killer_team,
                        monster,
                        ..
                    } => {
                        let slot = match monster.as_str() {
                            "DRAGON" => Some(1),
                            "BARON_NASHOR" => Some(2),
                            _ => None,
                        };
                        if let Some(slot) = slot {
                            objective[slot] += sign(*killer_team == team_id);
                        }
                    }
                    _ => {}
                }
            }
            let gold: f64 = f
                .players
                .iter()
                .zip(&mine)
                .map(|(p, &ours)| if ours { 1.0 } else { -1.0 } * p.total_gold as f64)
                .sum();
            (
                f.timestamp_ms / 60_000,
                [gold, objective[0], objective[1], objective[2], objective[3]],
            )
        })
        .collect()
}

/// Estimated chance that `team_id` wins, 0 to 1, at every frame after the
/// first (see the module doc). Empty without frames.
pub fn win_probability(
    game: &MatchView,
    timeline: &MatchTimeline,
    team_id: i64,
) -> Vec<SeriesPoint> {
    leads(game, timeline, team_id)
        .into_iter()
        .filter(|(minute, _)| *minute > 0)
        .map(
            |(minute, [gold, towers, dragons, barons, inhibitors])| SeriesPoint {
                minute,
                value: sigmoid(
                    gold_term(gold, minute as f64)
                        + 0.25 * towers
                        + 0.3 * dragons
                        + 0.6 * barons
                        + 0.4 * inhibitors,
                ),
            },
        )
        .collect()
}

/// Gold lead of `team_id` at every frame after the first.
pub fn team_gold_lead(
    game: &MatchView,
    timeline: &MatchTimeline,
    team_id: i64,
) -> Vec<SeriesPoint> {
    leads(game, timeline, team_id)
        .into_iter()
        .filter(|(minute, _)| *minute > 0)
        .map(|(minute, l)| SeriesPoint {
            minute,
            value: l[0],
        })
        .collect()
}

/// How much `gold` changes the win chance at `minute` from even (in
/// probability points, 0 to 1).
pub fn win_chance_of_gold(gold: f64, minute: f64) -> f64 {
    sigmoid(gold_term(gold, minute)) - 0.5
}

// ---------------------------------------------------------------- analysis

/// Score label for a 0 to 100 analysis score.
pub fn score_label(score: u8) -> &'static str {
    match score {
        0..=24 => "Poor",
        25..=49 => "Fair",
        50..=74 => "Good",
        _ => "Excellent",
    }
}

/// 50 at the benchmark average, one point per percent above or below.
fn ratio_score(ratio: f64) -> u8 {
    (50.0 + (ratio - 1.0) * 100.0).clamp(0.0, 100.0).round() as u8
}

/// The farming part of the analysis.
#[derive(Debug, Clone, PartialEq)]
pub struct FarmingAnalysis {
    /// 0 to 100.
    pub score: u8,
    /// The player's CS at each minute.
    pub cs: Vec<SeriesPoint>,
    /// The benchmark's CS at each minute (average CS per minute times the
    /// minute, starting after the first minion wave at 1:05).
    pub benchmark: Vec<SeriesPoint>,
    /// CS gained in the lane phase, mid game and late game.
    pub phases: [i64; 3],
    /// Expected CS in each phase from the benchmark.
    pub expected: [f64; 3],
    /// The phase with the largest gap to the benchmark: (start minute, end
    /// minute, CS gap). Negative gaps are CS behind.
    pub key_window: (i64, i64, i64),
}

impl FarmingAnalysis {
    /// Gold worth of the key window's CS gap.
    pub fn key_gold(&self) -> i64 {
        (self.key_window.2 as f64 * GOLD_PER_CS).round() as i64
    }

    /// Win chance change of the key window's gold at its end minute.
    pub fn key_win_chance(&self) -> f64 {
        win_chance_of_gold(self.key_gold() as f64, self.key_window.1 as f64)
    }
}

/// Farming of `index` against `bench`. Needs the timeline frames.
pub fn farming(
    game: &MatchView,
    timeline: &MatchTimeline,
    index: usize,
    bench: &Benchmark,
) -> Option<FarmingAnalysis> {
    let cs: Vec<SeriesPoint> = timeline
        .frames
        .iter()
        .filter_map(|f| {
            Some(SeriesPoint {
                minute: f.timestamp_ms / 60_000,
                value: f.players.get(index)?.cs as f64,
            })
        })
        .collect();
    if cs.len() < 2 {
        return None;
    }
    let expected_at = |minute: f64| (bench.cs_per_minute * (minute - 1.08)).max(0.0);
    let benchmark = cs
        .iter()
        .map(|p| SeriesPoint {
            minute: p.minute,
            value: expected_at(p.minute as f64),
        })
        .collect();
    let at = |minute: i64| {
        cs.iter()
            .take_while(|p| p.minute <= minute)
            .last()
            .map_or(0.0, |p| p.value)
    };
    let last_minute = cs.last().map_or(0, |p| p.minute);
    let bounds = [
        (0, LANE_PHASE_END.min(last_minute)),
        (
            LANE_PHASE_END.min(last_minute),
            MID_GAME_END.min(last_minute),
        ),
        (MID_GAME_END.min(last_minute), last_minute),
    ];
    let mut phases = [0i64; 3];
    let mut expected = [0f64; 3];
    for (i, (from, to)) in bounds.iter().enumerate() {
        phases[i] = (at(*to) - at(*from)).round() as i64;
        expected[i] = expected_at(*to as f64) - expected_at(*from as f64);
    }
    let key = (0..3)
        .filter(|&i| bounds[i].1 > bounds[i].0)
        .max_by(|&a, &b| {
            let gap = |i: usize| (phases[i] as f64 - expected[i]).abs();
            gap(a).total_cmp(&gap(b))
        })
        .unwrap_or(0);
    let key_window = (
        bounds[key].0,
        bounds[key].1,
        (phases[key] as f64 - expected[key]).round() as i64,
    );
    let player = game.players.get(index)?;
    let ratio = player.cs() as f64 / game.minutes() / bench.cs_per_minute.max(0.1);
    Some(FarmingAnalysis {
        score: ratio_score(ratio),
        cs,
        benchmark,
        phases,
        expected,
        key_window,
    })
}

/// A death of the analysed player.
#[derive(Debug, Clone, PartialEq)]
pub struct Death {
    /// Milliseconds since the start.
    pub timestamp_ms: i64,
    /// Killer index, `None` for turrets and minions.
    pub killer: Option<usize>,
    /// True when no one assisted the killer.
    pub solo: bool,
    /// Map position.
    pub position: Option<(i64, i64)>,
    /// Gold the enemy team got: bounty (or 300) plus 150 per assist
    /// shared, the usual split.
    pub gold_swing: i64,
    /// The part of it for the kill itself.
    pub kill_gold: i64,
    /// Win chance change of that gold at that minute, 0 to 1 (negative).
    pub win_chance: f64,
}

/// The combat part of the analysis.
#[derive(Debug, Clone, PartialEq)]
pub struct CombatAnalysis {
    /// 0 to 100.
    pub score: u8,
    /// Damage to champions.
    pub damage: i64,
    /// Damage to champions per death (all damage when deathless).
    pub damage_per_death: i64,
    /// Ability casts, when known.
    pub ability_uses: Option<i64>,
    /// Benchmark damage scaled to this game's length.
    pub expected_damage: f64,
    /// Benchmark deaths scaled to this game's length.
    pub expected_deaths: f64,
    /// Benchmark ability casts scaled to this game's length.
    pub expected_ability_uses: f64,
    /// Kill participation, 0 to 1.
    pub kill_participation: f64,
    /// Benchmark kill participation estimate, 0 to 1.
    pub expected_kill_participation: f64,
    /// Deaths in time order.
    pub deaths: Vec<Death>,
}

impl CombatAnalysis {
    /// Index into `deaths` of the death with the largest gold swing.
    pub fn most_impactful(&self) -> Option<usize> {
        (0..self.deaths.len()).max_by_key(|&i| self.deaths[i].gold_swing)
    }
}

/// Combat of `index` against `bench`. Deaths need the timeline.
pub fn combat(
    game: &MatchView,
    timeline: Option<&MatchTimeline>,
    index: usize,
    bench: &Benchmark,
) -> Option<CombatAnalysis> {
    let player = game.players.get(index)?;
    let scale = game.minutes() / bench.minutes.max(1.0);
    let expected_damage = bench.damage * scale;
    let expected_deaths = bench.deaths * scale;
    let expected_ability_uses = bench.ability_uses * scale;
    let damage = player.damage_to_champions.total;
    let kp = game.kill_participation(player).unwrap_or(0.0);
    let team_kills = game.team_kills(player).max(1) as f64;
    let expected_kp = (bench.takedowns * scale / team_kills).clamp(0.0, 1.0);
    let mut ratios = vec![damage as f64 / expected_damage.max(1.0)];
    ratios.push((expected_deaths + 1.0) / (player.deaths as f64 + 1.0));
    if let Some(uses) = player.ability_uses {
        ratios.push(uses as f64 / expected_ability_uses.max(1.0));
    }
    let ratio = ratios.iter().sum::<f64>() / ratios.len() as f64;
    let deaths = timeline.map_or_else(Vec::new, |t| {
        t.events
            .iter()
            .filter_map(|e| match &e.kind {
                EventKind::Kill {
                    killer,
                    victim,
                    assists,
                    position,
                    bounty,
                } if *victim == index => {
                    let gold = bounty.unwrap_or(KILL_GOLD) + 150 * assists.len().min(1) as i64;
                    let minute = e.timestamp_ms as f64 / 60_000.0;
                    Some(Death {
                        kill_gold: bounty.unwrap_or(KILL_GOLD),
                        timestamp_ms: e.timestamp_ms,
                        killer: *killer,
                        solo: assists.is_empty(),
                        position: *position,
                        gold_swing: gold,
                        win_chance: -win_chance_of_gold(gold as f64, minute),
                    })
                }
                _ => None,
            })
            .collect()
    });
    Some(CombatAnalysis {
        score: ratio_score(ratio),
        damage,
        damage_per_death: damage / player.deaths.max(1),
        ability_uses: player.ability_uses,
        expected_damage,
        expected_deaths,
        expected_ability_uses,
        kill_participation: kp,
        expected_kill_participation: expected_kp,
        deaths,
    })
}

// ---------------------------------------------------------------- profile numbers

/// A play session: games with at most [`SESSION_GAP_MS`] between them.
/// Holds indexes into the match list, newest first.
pub fn sessions(matches: &[MatchView]) -> Vec<Vec<usize>> {
    let mut out: Vec<Vec<usize>> = Vec::new();
    let mut previous_start: Option<i64> = None;
    for (i, m) in matches.iter().enumerate() {
        let new_session = previous_start.is_none_or(|start| start - m.ended_ms() > SESSION_GAP_MS);
        if new_session {
            out.push(vec![i]);
        } else if let Some(last) = out.last_mut() {
            last.push(i);
        }
        previous_start = Some(m.started_ms);
    }
    out
}

/// Totals of one champion (or of a set of games).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Totals {
    /// Champion key (0 for mixed totals).
    pub champion_id: i64,
    /// Games won.
    pub wins: i64,
    /// Games lost.
    pub losses: i64,
    /// Kills.
    pub kills: i64,
    /// Deaths.
    pub deaths: i64,
    /// Assists.
    pub assists: i64,
    /// CS.
    pub cs: i64,
    /// Seconds played.
    pub seconds: i64,
    /// Sum of known LP changes.
    pub lp: i64,
    /// True when at least one game had a known LP change.
    pub has_lp: bool,
    /// Games per position, in the order of [`Role::ALL`].
    pub roles: [i64; 5],
}

impl Totals {
    /// Adds a game of `p`.
    pub fn add(&mut self, game: &MatchView, p: &PlayerStats) {
        if p.win {
            self.wins += 1;
        } else {
            self.losses += 1;
        }
        self.kills += p.kills;
        self.deaths += p.deaths;
        self.assists += p.assists;
        self.cs += p.cs();
        self.seconds += game.duration_secs;
        if let Some(role) = p.role {
            self.roles[role as usize] += 1;
        }
        if let Some(lp) = game.lp_change {
            self.lp += lp;
            self.has_lp = true;
        }
    }

    /// Games counted.
    pub fn games(&self) -> i64 {
        self.wins + self.losses
    }

    /// The most played position; `None` without games that have one.
    pub fn role(&self) -> Option<Role> {
        let games = |r: Role| self.roles[r as usize];
        let most = Role::ALL.into_iter().rev().max_by_key(|&r| games(r))?;
        (games(most) > 0).then_some(most)
    }

    /// Win rate, 0 to 1.
    pub fn win_rate(&self) -> f64 {
        if self.games() == 0 {
            0.0
        } else {
            self.wins as f64 / self.games() as f64
        }
    }

    /// (K + A) / D; `None` without deaths.
    pub fn kda(&self) -> Option<f64> {
        (self.deaths > 0).then(|| (self.kills + self.assists) as f64 / self.deaths as f64)
    }
}

/// Totals over the given games of `puuid` (remakes left out).
pub fn totals<'a>(games: impl IntoIterator<Item = &'a MatchView>, puuid: &str) -> Totals {
    let mut t = Totals::default();
    for m in games {
        if let Some(p) = m.player(puuid).filter(|_| !m.is_remake()) {
            t.add(m, p);
        }
    }
    t
}

/// Per-champion totals of `puuid`, most games first.
pub fn champion_totals<'a>(
    games: impl IntoIterator<Item = &'a MatchView>,
    puuid: &str,
) -> Vec<Totals> {
    let mut by_champion: HashMap<i64, Totals> = HashMap::new();
    for m in games {
        if let Some(p) = m.player(puuid).filter(|_| !m.is_remake()) {
            let t = by_champion.entry(p.champion_id).or_default();
            t.champion_id = p.champion_id;
            t.add(m, p);
        }
    }
    let mut out: Vec<Totals> = by_champion.into_values().collect();
    out.sort_by(|a, b| {
        b.games()
            .cmp(&a.games())
            .then(b.wins.cmp(&a.wins))
            .then(a.champion_id.cmp(&b.champion_id))
    });
    out
}

/// A player who was on `puuid`'s team in at least two games.
#[derive(Debug, Clone, PartialEq)]
pub struct Teammate {
    /// PUUID.
    pub puuid: String,
    /// `Name#TAG`.
    pub riot_id: String,
    /// Profile icon id (0 when unknown).
    pub profile_icon_id: i64,
    /// Champion played in the most recent shared game.
    pub champion_id: i64,
    /// Shared games won.
    pub wins: i64,
    /// Shared games lost.
    pub losses: i64,
}

/// Teammates in two or more of the games, most games first.
pub fn recently_played_with<'a>(
    games: impl IntoIterator<Item = &'a MatchView>,
    puuid: &str,
) -> Vec<Teammate> {
    let mut by_puuid: HashMap<String, Teammate> = HashMap::new();
    let mut order = Vec::new();
    for m in games {
        let arena = m.is_arena();
        let Some(me) = m.player(puuid).filter(|_| !m.is_remake()) else {
            continue;
        };
        let team = me.team(arena);
        for p in m
            .players
            .iter()
            .filter(|p| p.team(arena) == team && p.puuid != puuid && !p.puuid.is_empty())
        {
            let t = by_puuid.entry(p.puuid.clone()).or_insert_with(|| {
                order.push(p.puuid.clone());
                Teammate {
                    puuid: p.puuid.clone(),
                    riot_id: p.riot_id(),
                    profile_icon_id: p.profile_icon_id,
                    champion_id: p.champion_id,
                    wins: 0,
                    losses: 0,
                }
            });
            if me.win {
                t.wins += 1;
            } else {
                t.losses += 1;
            }
        }
    }
    let mut out: Vec<Teammate> = order
        .into_iter()
        .filter_map(|id| by_puuid.remove(&id))
        .filter(|t| t.wins + t.losses >= 2)
        .collect();
    out.sort_by_key(|t| std::cmp::Reverse(t.wins + t.losses));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profile::{DamageSplit, Frame, FramePlayer, GameEvent};

    fn player(puuid: &str, team: i64, k: i64, d: i64, a: i64, win: bool) -> PlayerStats {
        PlayerStats {
            puuid: puuid.to_owned(),
            game_name: puuid.to_owned(),
            team_id: team,
            kills: k,
            deaths: d,
            assists: a,
            win,
            champion_id: 1,
            ..PlayerStats::default()
        }
    }

    fn game(players: Vec<PlayerStats>, started_ms: i64, secs: i64) -> MatchView {
        MatchView {
            platform: "EUW1".to_owned(),
            game_id: started_ms as u64,
            queue_id: 420,
            game_mode: "CLASSIC".to_owned(),
            started_ms,
            duration_secs: secs,
            players,
            teams: Vec::new(),
            lp_change: None,
        }
    }

    #[test]
    fn ordinals() {
        assert_eq!(ordinal(1), "1st");
        assert_eq!(ordinal(2), "2nd");
        assert_eq!(ordinal(3), "3rd");
        assert_eq!(ordinal(4), "4th");
        assert_eq!(ordinal(11), "11th");
        assert_eq!(ordinal(12), "12th");
        assert_eq!(ordinal(21), "21st");
        assert_eq!(rank_label(1), "MVP");
    }

    #[test]
    fn ranks_order_by_score() {
        let mut a = player("a", 100, 10, 1, 5, true);
        a.damage_to_champions = DamageSplit {
            total: 30_000,
            ..DamageSplit::default()
        };
        let b = player("b", 100, 0, 8, 1, true);
        let c = player("c", 200, 1, 5, 0, false);
        let g = game(vec![b, a, c], 0, 1800);
        let ranks = performance_ranks(&g);
        assert_eq!(ranks[1], 1);
        let badges = badges(&g, 1);
        assert_eq!(badges[0].label, "MVP");
        assert!(badges.iter().any(|b| b.kind == BadgeKind::TopDamage));
    }

    #[test]
    fn multi_kill_badge_names_the_largest() {
        let mut a = player("a", 100, 10, 1, 5, true);
        a.multi_kills = [2, 1, 1, 0];
        let g = game(vec![a], 0, 1800);
        let b = badges(&g, 0);
        assert!(b.iter().any(|b| b.label == "Quadra Kill"));
        assert!(!b.iter().any(|b| b.label == "Double Kill"));
    }

    fn frame(minute: i64, blue: i64, red: i64) -> Frame {
        let p = |gold| FramePlayer {
            total_gold: gold,
            ..FramePlayer::default()
        };
        Frame {
            timestamp_ms: minute * 60_000,
            players: vec![p(blue), p(red)],
        }
    }

    #[test]
    fn win_probability_follows_the_gold_lead() {
        let g = game(
            vec![
                player("a", 100, 0, 0, 0, true),
                player("b", 200, 0, 0, 0, false),
            ],
            0,
            1800,
        );
        let t = MatchTimeline {
            frames: vec![
                frame(0, 500, 500),
                frame(1, 1000, 1000),
                frame(10, 9000, 6000),
            ],
            events: vec![GameEvent {
                timestamp_ms: 500_000,
                kind: EventKind::Monster {
                    killer: Some(0),
                    team_id: 100,
                    monster: "DRAGON".to_owned(),
                },
            }],
        };
        let blue = win_probability(&g, &t, 100);
        assert_eq!(blue.len(), 2);
        assert!((blue[0].value - 0.5).abs() < 1e-9);
        assert!(blue[1].value > 0.8);
        let red = win_probability(&g, &t, 200);
        assert!((red[1].value + blue[1].value - 1.0).abs() < 1e-9);
        let lead = team_gold_lead(&g, &t, 100);
        assert_eq!(lead[1].value, 3000.0);
    }

    #[test]
    fn farming_compares_with_the_benchmark() {
        let g = game(vec![player("a", 100, 0, 0, 0, true)], 0, 20 * 60);
        let frames = (0..=20)
            .map(|m| Frame {
                timestamp_ms: m * 60_000,
                players: vec![FramePlayer {
                    cs: (m - 1).max(0) * 5,
                    ..FramePlayer::default()
                }],
            })
            .collect();
        let t = MatchTimeline {
            frames,
            events: Vec::new(),
        };
        let mut g = g;
        g.players[0].minions = 95;
        let bench = Benchmark {
            games: 100,
            minutes: 30.0,
            deaths: 5.0,
            damage: 20_000.0,
            cs_per_minute: 7.0,
            ability_uses: 300.0,
            gold_per_minute: 400.0,
            vision_score: 20.0,
            takedowns: 10.0,
        };
        let f = farming(&g, &t, 0, &bench).unwrap();
        assert_eq!(f.phases[0], 65);
        assert!(f.key_window.2 < 0);
        assert!(f.key_gold() < 0);
        assert!(f.score < 50);
        assert_eq!(
            score_label(f.score),
            if f.score < 25 { "Poor" } else { "Fair" }
        );
    }

    #[test]
    fn deaths_carry_gold_swing() {
        let g = game(
            vec![
                player("a", 100, 0, 1, 0, true),
                player("b", 200, 1, 0, 0, false),
            ],
            0,
            1800,
        );
        let t = MatchTimeline {
            frames: Vec::new(),
            events: vec![GameEvent {
                timestamp_ms: 150_000,
                kind: EventKind::Kill {
                    killer: Some(1),
                    victim: 0,
                    assists: Vec::new(),
                    position: Some((1000, 2000)),
                    bounty: None,
                },
            }],
        };
        let bench = Benchmark {
            games: 1,
            minutes: 30.0,
            deaths: 5.0,
            damage: 20_000.0,
            cs_per_minute: 7.0,
            ability_uses: 300.0,
            gold_per_minute: 400.0,
            vision_score: 20.0,
            takedowns: 10.0,
        };
        let c = combat(&g, Some(&t), 0, &bench).unwrap();
        assert_eq!(c.deaths.len(), 1);
        assert!(c.deaths[0].solo);
        assert_eq!(c.deaths[0].gold_swing, 300);
        assert!(c.deaths[0].win_chance < 0.0);
        assert_eq!(c.most_impactful(), Some(0));
    }

    #[test]
    fn sessions_split_on_long_gaps() {
        let h = 3_600_000;
        let games = vec![
            game(vec![], 10 * h, 1800),
            game(vec![], 9 * h, 1800),
            game(vec![], 2 * h, 1800),
        ];
        assert_eq!(sessions(&games), vec![vec![0, 1], vec![2]]);
    }

    #[test]
    fn teammates_need_two_games() {
        let g1 = game(
            vec![
                player("me", 100, 1, 1, 1, true),
                player("mate", 100, 1, 1, 1, true),
                player("once", 100, 1, 1, 1, true),
                player("foe", 200, 1, 1, 1, false),
            ],
            0,
            1800,
        );
        let g2 = game(
            vec![
                player("me", 200, 1, 1, 1, false),
                player("mate", 200, 1, 1, 1, false),
                player("foe", 100, 1, 1, 1, true),
            ],
            0,
            1800,
        );
        let mates = recently_played_with([&g1, &g2], "me");
        assert_eq!(mates.len(), 1);
        assert_eq!(mates[0].puuid, "mate");
        assert_eq!((mates[0].wins, mates[0].losses), (1, 1));
        let totals = champion_totals([&g1, &g2], "me");
        assert_eq!(totals[0].games(), 2);
        assert_eq!(totals[0].role(), None);
        let role = |roles| {
            Totals {
                roles,
                ..Totals::default()
            }
            .role()
        };
        assert_eq!(role([1, 0, 2, 0, 0]), Some(Role::Middle));
        // The earlier lane wins a tie.
        assert_eq!(role([2, 0, 2, 0, 0]), Some(Role::Top));
    }
}
