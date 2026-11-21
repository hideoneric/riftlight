//! Objective and camp timers for Summoner's Rift.
//!
//! Everything here is pure: [`ObjectiveTracker::update`] derives the timers
//! from one [`AllGameData`] snapshot, because the game resends the full event
//! history on every poll. Camp kills are not reported by the Live Client Data
//! API, so [`CampTimer`] is started by hand.

use crate::models::{AllGameData, DragonType, EventKind, GameEvent, Player, Team};

/// Game time in seconds, as in `gameData.gameTime` and `EventTime`.
pub type Seconds = f64;

/// First spawn and respawn of a jungle camp.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CampTiming {
    pub first_spawn: Seconds,
    pub respawn: Seconds,
}

/// Spawn and respawn durations for Summoner's Rift (map 11).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Timings {
    pub dragon_first_spawn: Seconds,
    /// Time from a drake kill to the next drake.
    pub dragon_respawn: Seconds,
    /// Drakes one team needs for its soul. The next dragon is the Elder.
    pub dragons_for_soul: u32,
    /// Time from the soul drake kill, and from each Elder kill, to the next Elder.
    pub elder_respawn: Seconds,
    pub baron_first_spawn: Seconds,
    pub baron_respawn: Seconds,
    /// The Herald spawns once.
    pub herald_spawn: Seconds,
    /// The Herald leaves at this time if nobody killed it (10 s later if in combat).
    pub herald_despawn: Seconds,
    /// One group of Voidgrubs spawns once.
    pub voidgrubs_spawn: Seconds,
    /// Voidgrubs leave at this time if alive (10 s later if in combat).
    pub voidgrubs_despawn: Seconds,
    pub voidgrubs_count: u32,
    /// `None` while Atakhan is not in the game.
    pub atakhan_spawn: Option<Seconds>,
    pub inhibitor_respawn: Seconds,
    pub blue: CampTiming,
    pub red: CampTiming,
    pub gromp: CampTiming,
    pub wolves: CampTiming,
    pub raptors: CampTiming,
    pub krugs: CampTiming,
    pub scuttle: CampTiming,
}

/// The single timing table.
///
/// Verified on 2026-11-21 against patch 26.23 (no epic monster timer changed
/// after 26.1, whose notes say "Epic Monster spawn times are unchanged unless
/// noted above"). Sources:
/// - Patch 26.1 notes, <https://www.leagueoflegends.com/en-us/news/game-updates/patch-26-1-notes/>:
///   Baron 25:00 to 20:00, Atakhan removed, camps at 0:55 (Blue, Red, Wolves,
///   Raptors), 1:07 (Gromp, Krugs), Scuttle at 2:55.
/// - League wiki, <https://wiki.leagueoflegends.com/en-us/Voidgrub>: 8:00 spawn,
///   14:45 despawn, the second wave was removed in V25.09.
/// - <https://wiki.leagueoflegends.com/en-us/Rift_Herald>: 15:00 spawn, 19:45 despawn, no respawn.
/// - <https://wiki.leagueoflegends.com/en-us/Baron_Nashor>: 20:00, 6:00 respawn.
/// - <https://wiki.leagueoflegends.com/en-us/Dragon_pit>: drakes 5:00 and every
///   5:00, Elder 6:00 after the soul and after each Elder.
/// - <https://wiki.leagueoflegends.com/en-us/Inhibitor>: 5:00 respawn.
/// - Wiki camp pages (Blue Sentinel, Gromp, Rift Scuttler): respawn 5:00 for
///   buffs, 2:15 for small camps, 2:30 for Scuttle.
pub const TIMINGS: Timings = Timings {
    dragon_first_spawn: 5.0 * 60.0,
    dragon_respawn: 5.0 * 60.0,
    dragons_for_soul: 4,
    elder_respawn: 6.0 * 60.0,
    baron_first_spawn: 20.0 * 60.0,
    baron_respawn: 6.0 * 60.0,
    herald_spawn: 15.0 * 60.0,
    herald_despawn: 19.0 * 60.0 + 45.0,
    voidgrubs_spawn: 8.0 * 60.0,
    voidgrubs_despawn: 14.0 * 60.0 + 45.0,
    voidgrubs_count: 3,
    atakhan_spawn: None,
    inhibitor_respawn: 5.0 * 60.0,
    blue: CampTiming {
        first_spawn: 55.0,
        respawn: 5.0 * 60.0,
    },
    red: CampTiming {
        first_spawn: 55.0,
        respawn: 5.0 * 60.0,
    },
    gromp: CampTiming {
        first_spawn: 67.0,
        respawn: 135.0,
    },
    wolves: CampTiming {
        first_spawn: 55.0,
        respawn: 135.0,
    },
    raptors: CampTiming {
        first_spawn: 55.0,
        respawn: 135.0,
    },
    krugs: CampTiming {
        first_spawn: 67.0,
        respawn: 135.0,
    },
    scuttle: CampTiming {
        first_spawn: 2.0 * 60.0 + 55.0,
        respawn: 150.0,
    },
};

/// Summoner's Rift map number in `gameData.mapNumber`.
const SUMMONERS_RIFT: u32 = 11;

/// Lane of an inhibitor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Lane {
    Top,
    Mid,
    Bot,
}

impl Lane {
    fn name(self) -> &'static str {
        match self {
            Lane::Top => "Top",
            Lane::Mid => "Mid",
            Lane::Bot => "Bot",
        }
    }
}

/// What a timer is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ObjectiveKind {
    Dragon,
    Elder,
    Baron,
    Herald,
    Voidgrubs,
    Atakhan,
    /// The inhibitor of `ObjectiveTimer::team_side` in `lane`.
    Inhibitor {
        lane: Lane,
    },
}

/// Where an objective is in its cycle.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TimerState {
    /// Has not spawned yet this game.
    NotSpawned { spawns_at: Seconds },
    /// Up right now.
    Alive,
    /// Killed, comes back at `at`.
    Respawning { at: Seconds },
    /// Will not spawn again this game (Herald or Voidgrubs killed or gone).
    Gone,
}

/// One timer for the UI.
#[derive(Debug, Clone, PartialEq)]
pub struct ObjectiveTimer {
    pub kind: ObjectiveKind,
    /// For monsters, the team that last killed it (`None` before the first
    /// kill or when the killer is not a player). For inhibitors, the owner.
    pub team_side: Option<Team>,
    pub state: TimerState,
    /// Short display text, for example "Baron Nashor" or "Red Top Inhibitor".
    pub label: String,
}

impl ObjectiveTimer {
    /// Seconds until the objective (re)spawns, or `None` when it is alive or gone.
    pub fn remaining(&self, game_time: Seconds) -> Option<Seconds> {
        match self.state {
            TimerState::NotSpawned { spawns_at: at } | TimerState::Respawning { at } => {
                Some((at - game_time).max(0.0))
            }
            TimerState::Alive | TimerState::Gone => None,
        }
    }
}

/// Derives objective timers from Live Client Data snapshots.
#[derive(Debug, Clone, Copy, Default)]
pub struct ObjectiveTracker;

impl ObjectiveTracker {
    /// Timers for dragon or Elder (whichever is next), Baron, Herald,
    /// Voidgrubs, Atakhan (only when it is in the game) and the six
    /// inhibitors. Returns nothing for maps other than Summoner's Rift.
    pub fn update(data: &AllGameData) -> Vec<ObjectiveTimer> {
        if data.game_data.map_number != SUMMONERS_RIFT {
            return Vec::new();
        }
        let now = data.game_data.game_time;
        let players = data.all_players.as_slice();
        let events = data.events.events.as_slice();

        let mut timers = vec![
            dragon_timer(players, events, now),
            baron_timer(players, events, now),
            herald_timer(players, events, now),
            voidgrubs_timer(players, events, now),
        ];
        timers.extend(atakhan_timer(players, events, now));
        timers.extend(inhibitor_timers(events, now));
        timers
    }
}

/// Team of the player called `name` (Riot ID, Riot ID game name or legacy
/// summoner name). Minions, turrets and monsters have no team here.
pub fn team_of(players: &[Player], name: &str) -> Option<Team> {
    players
        .iter()
        .find(|p| p.is_named(name))
        .map(|p| p.team)
        .filter(|t| *t != Team::Unknown)
}

/// Team credited with an event: the killer's team, or the first assister
/// whose team is known when the killer is not a player.
pub fn credited_team(players: &[Player], event: &GameEvent) -> Option<Team> {
    event
        .killer_name
        .as_deref()
        .and_then(|name| team_of(players, name))
        .or_else(|| event.assisters.iter().find_map(|a| team_of(players, a)))
}

/// Parses an inhibitor id like `Barracks_T1_L1` into its owner and lane.
/// `T1` is ORDER (blue), `T2` is CHAOS (red); `L1` top, `C1` mid, `R1` bot.
pub fn parse_inhibitor(id: &str) -> Option<(Team, Lane)> {
    let mut parts = id.split('_');
    if parts.next()? != "Barracks" {
        return None;
    }
    let team = match parts.next()? {
        "T1" => Team::Order,
        "T2" => Team::Chaos,
        _ => return None,
    };
    let lane = match parts.next()? {
        "L1" => Lane::Top,
        "C1" => Lane::Mid,
        "R1" => Lane::Bot,
        _ => return None,
    };
    parts.next().is_none().then_some((team, lane))
}

fn kills<'a>(events: &'a [GameEvent], kind: EventKind) -> impl Iterator<Item = &'a GameEvent> + 'a {
    events.iter().filter(move |e| e.kind() == kind)
}

/// State for a monster that spawns at `first_spawn` and respawns
/// `respawn` seconds after `last_kill`.
fn cycle_state(
    first_spawn: Seconds,
    respawn: Seconds,
    last_kill: Option<Seconds>,
    now: Seconds,
) -> TimerState {
    match last_kill {
        None if now < first_spawn => TimerState::NotSpawned {
            spawns_at: first_spawn,
        },
        None => TimerState::Alive,
        Some(t) if now < t + respawn => TimerState::Respawning { at: t + respawn },
        Some(_) => TimerState::Alive,
    }
}

fn dragon_timer(players: &[Player], events: &[GameEvent], now: Seconds) -> ObjectiveTimer {
    let mut order = 0;
    let mut chaos = 0;
    let mut last_drake: Option<(Seconds, Option<Team>)> = None;
    let mut soul: Option<(Seconds, Team)> = None;
    let mut last_elder: Option<(Seconds, Option<Team>)> = None;

    for event in kills(events, EventKind::DragonKill) {
        let t = event.event_time;
        let team = credited_team(players, event);
        if event.dragon() == Some(DragonType::Elder) {
            last_elder = Some((t, team));
            continue;
        }
        last_drake = Some((t, team));
        let count = match team {
            Some(Team::Order) => &mut order,
            Some(Team::Chaos) => &mut chaos,
            _ => continue,
        };
        *count += 1;
        if *count >= TIMINGS.dragons_for_soul
            && soul.is_none()
            && let Some(team) = team
        {
            soul = Some((t, team));
        }
    }

    if let Some((soul_at, soul_team)) = soul {
        let (state, side) = match last_elder {
            Some((t, side)) if t >= soul_at => {
                (cycle_state(0.0, TIMINGS.elder_respawn, Some(t), now), side)
            }
            _ => {
                let at = soul_at + TIMINGS.elder_respawn;
                let state = if now < at {
                    TimerState::NotSpawned { spawns_at: at }
                } else {
                    TimerState::Alive
                };
                (state, Some(soul_team))
            }
        };
        return ObjectiveTimer {
            kind: ObjectiveKind::Elder,
            team_side: side,
            state,
            label: "Elder Dragon".to_owned(),
        };
    }

    ObjectiveTimer {
        kind: ObjectiveKind::Dragon,
        team_side: last_drake.and_then(|(_, team)| team),
        state: cycle_state(
            TIMINGS.dragon_first_spawn,
            TIMINGS.dragon_respawn,
            last_drake.map(|(t, _)| t),
            now,
        ),
        label: format!("Dragon (Blue {order}, Red {chaos})"),
    }
}

fn baron_timer(players: &[Player], events: &[GameEvent], now: Seconds) -> ObjectiveTimer {
    let last = kills(events, EventKind::BaronKill).last();
    ObjectiveTimer {
        kind: ObjectiveKind::Baron,
        team_side: last.and_then(|e| credited_team(players, e)),
        state: cycle_state(
            TIMINGS.baron_first_spawn,
            TIMINGS.baron_respawn,
            last.map(|e| e.event_time),
            now,
        ),
        label: "Baron Nashor".to_owned(),
    }
}

/// State of a monster that spawns once and leaves at `despawn`.
fn single_spawn_state(spawn: Seconds, despawn: Seconds, taken: bool, now: Seconds) -> TimerState {
    if taken || now >= despawn {
        TimerState::Gone
    } else if now < spawn {
        TimerState::NotSpawned { spawns_at: spawn }
    } else {
        TimerState::Alive
    }
}

fn herald_timer(players: &[Player], events: &[GameEvent], now: Seconds) -> ObjectiveTimer {
    let kill = kills(events, EventKind::HeraldKill).last();
    ObjectiveTimer {
        kind: ObjectiveKind::Herald,
        team_side: kill.and_then(|e| credited_team(players, e)),
        state: single_spawn_state(
            TIMINGS.herald_spawn,
            TIMINGS.herald_despawn,
            kill.is_some(),
            now,
        ),
        label: "Rift Herald".to_owned(),
    }
}

fn voidgrubs_timer(players: &[Player], events: &[GameEvent], now: Seconds) -> ObjectiveTimer {
    let mut order = 0u32;
    let mut chaos = 0u32;
    let mut killed = 0u32;
    for event in kills(events, EventKind::HordeKill) {
        killed += 1;
        match credited_team(players, event) {
            Some(Team::Order) => order += 1,
            Some(Team::Chaos) => chaos += 1,
            _ => {}
        }
    }
    let team_side = match order.cmp(&chaos) {
        std::cmp::Ordering::Greater => Some(Team::Order),
        std::cmp::Ordering::Less => Some(Team::Chaos),
        std::cmp::Ordering::Equal => None,
    };
    let all_taken = killed >= TIMINGS.voidgrubs_count;
    ObjectiveTimer {
        kind: ObjectiveKind::Voidgrubs,
        team_side,
        state: single_spawn_state(
            TIMINGS.voidgrubs_spawn,
            TIMINGS.voidgrubs_despawn,
            all_taken,
            now,
        ),
        label: format!("Voidgrubs (Blue {order}, Red {chaos})"),
    }
}

fn atakhan_timer(players: &[Player], events: &[GameEvent], now: Seconds) -> Option<ObjectiveTimer> {
    let kill = kills(events, EventKind::AtakhanKill).last();
    let state = match (TIMINGS.atakhan_spawn, kill) {
        (_, Some(_)) => TimerState::Gone,
        (Some(spawn), None) if now < spawn => TimerState::NotSpawned { spawns_at: spawn },
        (Some(_), None) => TimerState::Alive,
        (None, None) => return None,
    };
    Some(ObjectiveTimer {
        kind: ObjectiveKind::Atakhan,
        team_side: kill.and_then(|e| credited_team(players, e)),
        state,
        label: "Atakhan".to_owned(),
    })
}

fn inhibitor_timers(events: &[GameEvent], now: Seconds) -> Vec<ObjectiveTimer> {
    let mut timers = Vec::with_capacity(6);
    for team in [Team::Order, Team::Chaos] {
        for lane in [Lane::Top, Lane::Mid, Lane::Bot] {
            let last_kill = kills(events, EventKind::InhibKilled)
                .filter(|e| {
                    e.inhib_killed.as_deref().and_then(parse_inhibitor) == Some((team, lane))
                })
                .map(|e| e.event_time)
                .last();
            let state = match last_kill {
                Some(t) if now < t + TIMINGS.inhibitor_respawn => TimerState::Respawning {
                    at: t + TIMINGS.inhibitor_respawn,
                },
                _ => TimerState::Alive,
            };
            timers.push(ObjectiveTimer {
                kind: ObjectiveKind::Inhibitor { lane },
                team_side: Some(team),
                state,
                label: format!("{} {} Inhibitor", team.side_name(), lane.name()),
            });
        }
    }
    timers
}

/// A jungle camp that can be timed by hand.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CampKind {
    Blue,
    Red,
    Gromp,
    Wolves,
    Raptors,
    Krugs,
    Scuttle,
}

impl CampKind {
    /// All camp kinds, in display order.
    pub const ALL: [CampKind; 7] = [
        CampKind::Blue,
        CampKind::Red,
        CampKind::Gromp,
        CampKind::Wolves,
        CampKind::Raptors,
        CampKind::Krugs,
        CampKind::Scuttle,
    ];

    /// First spawn and respawn of this camp, from [`TIMINGS`].
    pub fn timing(self) -> CampTiming {
        match self {
            CampKind::Blue => TIMINGS.blue,
            CampKind::Red => TIMINGS.red,
            CampKind::Gromp => TIMINGS.gromp,
            CampKind::Wolves => TIMINGS.wolves,
            CampKind::Raptors => TIMINGS.raptors,
            CampKind::Krugs => TIMINGS.krugs,
            CampKind::Scuttle => TIMINGS.scuttle,
        }
    }

    /// Display name.
    pub fn label(self) -> &'static str {
        match self {
            CampKind::Blue => "Blue Sentinel",
            CampKind::Red => "Red Brambleback",
            CampKind::Gromp => "Gromp",
            CampKind::Wolves => "Murk Wolves",
            CampKind::Raptors => "Raptors",
            CampKind::Krugs => "Krugs",
            CampKind::Scuttle => "Rift Scuttler",
        }
    }
}

/// A camp timer the user started when they saw the camp die.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CampTimer {
    pub kind: CampKind,
    /// Game time when the camp was killed.
    pub killed_at: Seconds,
}

impl CampTimer {
    /// Starts a timer for `kind` killed at `game_time`.
    pub fn start(kind: CampKind, game_time: Seconds) -> CampTimer {
        CampTimer {
            kind,
            killed_at: game_time,
        }
    }

    /// Game time when the camp respawns.
    pub fn respawns_at(&self) -> Seconds {
        self.killed_at + self.kind.timing().respawn
    }

    /// Seconds until the camp respawns, never below zero.
    pub fn remaining(&self, game_time: Seconds) -> Seconds {
        (self.respawns_at() - game_time).max(0.0)
    }

    /// True once the camp is back.
    pub fn is_up(&self, game_time: Seconds) -> bool {
        game_time >= self.respawns_at()
    }
}
