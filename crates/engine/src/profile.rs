//! Player profiles and matches as the UI shows them.
//!
//! The logged-in player's games come from the League client (LCU match
//! history, then one full game per entry), a looked-up player's from the
//! Riot API (match-v5). Both are converted to the same view models here,
//! so the profile and match details pages have one layout for both
//! sources.
//!
//! Everything in this module is plain data and pure functions.

use std::collections::HashMap;

use rl_lcu::models::{
    Challenge, EogPlayer, EogStatsBlock, GameTimeline, MatchHistoryGame, MatchParticipant,
    ParticipantIdentity, RankedStats,
};
use rl_riot_api::dto::{LeagueEntryDto, MatchDto, ParticipantDto, TimelineDto};
use rl_stats::Role;
use serde::{Deserialize, Serialize};

use crate::lp_history::LpSnapshot;

/// Games shorter than this many seconds are remakes: no win or loss.
pub const REMAKE_MAX_SECS: i64 = 300;

/// Queue ids.
pub mod queue {
    /// Ranked solo/duo.
    pub const RANKED_SOLO: i64 = 420;
    /// Ranked flex.
    pub const RANKED_FLEX: i64 = 440;
    /// ARAM.
    pub const ARAM: i64 = 450;
    /// ARAM Mayhem (ARAM with augments).
    pub const ARAM_MAYHEM: i64 = 2400;
    /// Arena (2v2v2v2v2v2v2v2).
    pub const ARENA: i64 = 1700;
    /// Arena 3v3 variant.
    pub const ARENA_3V3: i64 = 1710;
}

/// Where a profile's data came from.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProfileSource {
    /// The League client: the logged-in player.
    #[default]
    Client,
    /// The Riot API with the user's key: a looked-up player.
    RiotApi,
}

/// Ranked standing in one queue.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct QueueRank {
    /// `RANKED_SOLO_5x5`, `RANKED_FLEX_SR`, ...
    pub queue: String,
    /// `IRON` to `CHALLENGER`; empty when unranked.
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

impl QueueRank {
    /// True when the queue has a placed tier.
    pub fn is_ranked(&self) -> bool {
        !self.tier.is_empty() && self.tier != "NONE"
    }

    /// Ranks from LCU ranked stats (every queue, ranked or not).
    pub fn from_lcu(stats: &RankedStats) -> Vec<QueueRank> {
        stats
            .queues
            .iter()
            .map(|q| QueueRank {
                queue: q.queue_type.clone(),
                tier: if q.is_ranked() {
                    q.tier.clone()
                } else {
                    String::new()
                },
                division: if q.division == "NA" {
                    String::new()
                } else {
                    q.division.clone()
                },
                league_points: q.league_points,
                wins: q.wins,
                losses: q.losses,
            })
            .collect()
    }

    /// Ranks from Riot API league entries.
    pub fn from_entries(entries: &[LeagueEntryDto]) -> Vec<QueueRank> {
        entries
            .iter()
            .map(|e| {
                let tier = e.tier.clone().unwrap_or_default();
                let division = if is_apex(&tier) {
                    String::new()
                } else {
                    e.rank.clone().unwrap_or_default()
                };
                (e, tier, division)
            })
            .map(|(e, tier, division)| QueueRank {
                queue: e.queue_type.clone(),
                tier,
                division,
                league_points: i64::from(e.league_points),
                wins: i64::from(e.wins),
                losses: i64::from(e.losses),
            })
            .collect()
    }
}

/// True for Master, Grandmaster and Challenger.
pub fn is_apex(tier: &str) -> bool {
    matches!(
        tier.to_ascii_uppercase().as_str(),
        "MASTER" | "GRANDMASTER" | "CHALLENGER"
    )
}

/// Failed requests within an otherwise successful Riot ID lookup.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LookupErrors {
    /// League entries failed. Missing ranks do not mean unranked.
    pub ranks: Option<String>,
    /// The list of recent match IDs could not be loaded.
    pub match_list: Option<String>,
    /// Failed match IDs and their errors, in match list order.
    pub matches: Vec<(String, String)>,
}

/// Progress in the Arena challenge "Adapt to All Situations": first
/// places with different champions, up to the title "Arena God".
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ArenaGod {
    /// Champions with a first place.
    pub done: i64,
    /// Champions needed for the title.
    pub goal: i64,
    /// Those champions, when the client lists them.
    pub champions: Vec<i64>,
}

impl ArenaGod {
    /// Id of the challenge.
    pub const CHALLENGE: i64 = 602_002;

    /// From the client's challenges; `None` when it is not among them or
    /// has no levels.
    pub fn from_lcu(challenges: &HashMap<String, Challenge>) -> Option<ArenaGod> {
        let c = challenges.get(&Self::CHALLENGE.to_string())?;
        let goal = c.thresholds.values().map(|t| t.value).fold(0., f64::max);
        (goal > 0.).then(|| ArenaGod {
            done: c.current_value as i64,
            goal: goal as i64,
            champions: c.completed_ids.clone(),
        })
    }
}

/// A player's profile with recent games.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ProfileView {
    /// PUUID.
    pub puuid: String,
    /// Riot ID name.
    pub game_name: String,
    /// Riot ID tag (without `#`).
    pub tag_line: String,
    /// Profile icon id.
    pub profile_icon_id: i64,
    /// Account level.
    pub level: i64,
    /// Platform such as `EUW1`.
    pub platform: String,
    /// Ranked standing per queue.
    pub ranks: Vec<QueueRank>,
    /// Recent games, newest first. Games that failed to load are left out.
    pub matches: Vec<MatchView>,
    /// Recorded ranked standings, oldest first (see `lp_history`).
    pub lp_history: Vec<LpSnapshot>,
    /// Progress towards "Arena God". Only the League client reports it, so
    /// it is `None` for looked-up players.
    pub arena_god: Option<ArenaGod>,
    /// Failures that left this search result incomplete.
    pub lookup_errors: LookupErrors,
    /// Client or Riot API.
    pub source: ProfileSource,
}

impl ProfileView {
    /// The rank in `queue` (`RANKED_SOLO_5x5`, ...), if listed.
    pub fn rank(&self, queue: &str) -> Option<&QueueRank> {
        self.ranks.iter().find(|r| r.queue == queue)
    }

    /// `Name#TAG`, or the bare name when the tag is unknown.
    pub fn riot_id(&self) -> String {
        if self.tag_line.is_empty() {
            self.game_name.clone()
        } else {
            format!("{}#{}", self.game_name, self.tag_line)
        }
    }
}

/// A finished game.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MatchView {
    /// Platform such as `EUW1`.
    pub platform: String,
    /// Numeric game id.
    pub game_id: u64,
    /// Queue id (see [`queue`]).
    pub queue_id: i64,
    /// `CLASSIC`, `ARAM`, `CHERRY` (Arena), ...
    pub game_mode: String,
    /// Epoch milliseconds when the game started.
    pub started_ms: i64,
    /// Length in seconds.
    pub duration_secs: i64,
    /// Every player, in participant id order. The participant at index
    /// `i` has participant id `i + 1`.
    pub players: Vec<PlayerStats>,
    /// Both teams (four to eight in Arena, where team ids are subteams).
    pub teams: Vec<TeamStats>,
    /// LP won or lost by the profile's player, when the LP history can
    /// tell (see `lp_history::assign_lp_changes`).
    pub lp_change: Option<i64>,
}

impl MatchView {
    /// match-v5 id such as `EUW1_7123456789`.
    pub fn match_id(&self) -> String {
        format!("{}_{}", self.platform, self.game_id)
    }

    /// The player with `puuid`.
    pub fn player(&self, puuid: &str) -> Option<&PlayerStats> {
        self.players.iter().find(|p| p.puuid == puuid)
    }

    /// Index of the player with `puuid`.
    pub fn player_index(&self, puuid: &str) -> Option<usize> {
        self.players.iter().position(|p| p.puuid == puuid)
    }

    /// True for Arena games.
    pub fn is_arena(&self) -> bool {
        self.game_mode == "CHERRY" || matches!(self.queue_id, queue::ARENA | queue::ARENA_3V3)
    }

    /// True for ARAM and ARAM Mayhem.
    pub fn is_aram(&self) -> bool {
        self.game_mode == "ARAM" || matches!(self.queue_id, queue::ARAM | queue::ARAM_MAYHEM)
    }

    /// True for games that ended before [`REMAKE_MAX_SECS`].
    pub fn is_remake(&self) -> bool {
        self.duration_secs > 0 && self.duration_secs < REMAKE_MAX_SECS
    }

    /// Epoch milliseconds when the game ended.
    pub fn ended_ms(&self) -> i64 {
        self.started_ms + self.duration_secs * 1000
    }

    /// Players of a team (or Arena subteam), in participant order.
    pub fn team_players(&self, team_id: i64) -> impl Iterator<Item = &PlayerStats> {
        let arena = self.is_arena();
        self.players
            .iter()
            .filter(move |p| p.team(arena) == team_id)
    }

    /// Team totals by team id.
    pub fn team(&self, team_id: i64) -> Option<&TeamStats> {
        self.teams.iter().find(|t| t.team_id == team_id)
    }

    /// Kills of the team (or Arena subteam) of `player`.
    pub fn team_kills(&self, player: &PlayerStats) -> i64 {
        let team = player.team(self.is_arena());
        self.team_players(team).map(|p| p.kills).sum()
    }

    /// Kill participation of `player`, 0 to 1.
    pub fn kill_participation(&self, player: &PlayerStats) -> Option<f64> {
        let kills = self.team_kills(player);
        (kills > 0).then(|| (player.kills + player.assists) as f64 / kills as f64)
    }

    /// Game length in minutes, at least one.
    pub fn minutes(&self) -> f64 {
        (self.duration_secs as f64 / 60.0).max(1.0)
    }

    /// Patch-independent role guess for every player, from the position
    /// the source reports.
    pub fn roles(&self) -> Vec<Option<Role>> {
        self.players.iter().map(|p| p.role).collect()
    }
}

/// One player's end of game stats.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PlayerStats {
    /// PUUID (empty for bots and hidden players).
    pub puuid: String,
    /// Riot ID name, or the summoner name.
    pub game_name: String,
    /// Riot ID tag.
    pub tag_line: String,
    /// Profile icon id.
    pub profile_icon_id: i64,
    /// Champion key.
    pub champion_id: i64,
    /// 100 or 200.
    pub team_id: i64,
    /// Arena team (1 to 8), 0 outside Arena.
    pub subteam_id: i64,
    /// Arena placement (1 to 8), 0 outside Arena.
    pub placement: i64,
    /// Lane, when the source reports one.
    pub role: Option<Role>,
    /// The player's team won.
    pub win: bool,
    /// Final champion level.
    pub champion_level: i64,
    /// Kills.
    pub kills: i64,
    /// Deaths.
    pub deaths: i64,
    /// Assists.
    pub assists: i64,
    /// Lane minions killed.
    pub minions: i64,
    /// Jungle monsters killed.
    pub neutral_minions: i64,
    /// Gold earned.
    pub gold_earned: i64,
    /// Gold spent.
    pub gold_spent: i64,
    /// Item slots, trinket last; 0 for empty.
    pub items: [i64; 7],
    /// Item in the role quest's slot; 0 for empty or not reported.
    pub quest_item: i64,
    /// Summoner spells (D, F).
    pub spells: [i64; 2],
    /// Keystone rune.
    pub keystone: i64,
    /// Secondary rune tree.
    pub secondary_style: i64,
    /// Augments (Arena, ARAM Mayhem).
    pub augments: Vec<i64>,
    /// Damage dealt to champions, by type.
    pub damage_to_champions: DamageSplit,
    /// Damage dealt to everything, by type.
    pub damage_total: DamageSplit,
    /// Damage taken, by type.
    pub damage_taken: DamageSplit,
    /// Largest critical strike.
    pub largest_crit: i64,
    /// Damage to epic monsters and buildings.
    pub damage_to_objectives: i64,
    /// Damage to turrets.
    pub damage_to_turrets: i64,
    /// Healing done.
    pub healed: i64,
    /// Healing done on teammates.
    pub ally_healing: i64,
    /// Shields on teammates.
    pub ally_shielding: i64,
    /// Damage mitigated.
    pub self_mitigated: i64,
    /// Vision score.
    pub vision_score: i64,
    /// Wards placed.
    pub wards_placed: i64,
    /// Wards destroyed.
    pub wards_killed: i64,
    /// Control wards bought.
    pub control_wards: i64,
    /// Largest killing spree.
    pub largest_spree: i64,
    /// Largest multi kill.
    pub largest_multi_kill: i64,
    /// Crowd control score.
    pub cc_score: i64,
    /// Turrets destroyed.
    pub turrets: i64,
    /// Inhibitors destroyed.
    pub inhibitors: i64,
    /// Double, triple, quadra and penta kills.
    pub multi_kills: [i64; 4],
    /// Took first blood.
    pub first_blood: bool,
    /// Ability casts; `None` when the source does not report them (LCU).
    pub ability_uses: Option<i64>,
}

/// Damage by type.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct DamageSplit {
    /// All damage.
    pub total: i64,
    /// Physical.
    pub physical: i64,
    /// Magic.
    pub magic: i64,
    /// True.
    pub true_damage: i64,
}

impl PlayerStats {
    /// `Name#TAG`, or the name alone.
    pub fn riot_id(&self) -> String {
        if self.tag_line.is_empty() {
            self.game_name.clone()
        } else {
            format!("{}#{}", self.game_name, self.tag_line)
        }
    }

    /// Lane minions plus jungle monsters.
    pub fn cs(&self) -> i64 {
        self.minions + self.neutral_minions
    }

    /// (K + A) / D, `None` for a deathless game.
    pub fn kda(&self) -> Option<f64> {
        (self.deaths > 0).then(|| (self.kills + self.assists) as f64 / self.deaths as f64)
    }

    /// Team id, or the Arena subteam in Arena.
    pub fn team(&self, arena: bool) -> i64 {
        if arena && self.subteam_id > 0 {
            self.subteam_id
        } else {
            self.team_id
        }
    }
}

/// One team's totals.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TeamStats {
    /// 100 or 200 (Arena: subteam 1 to 8).
    pub team_id: i64,
    /// The team won (Arena: placed first).
    pub win: bool,
    /// Banned champion keys.
    pub bans: Vec<i64>,
    /// Turrets destroyed.
    pub towers: i64,
    /// Inhibitors destroyed.
    pub inhibitors: i64,
    /// Barons.
    pub barons: i64,
    /// Dragons.
    pub dragons: i64,
    /// Rift Heralds.
    pub heralds: i64,
    /// Voidgrubs.
    pub grubs: i64,
}

// ---------------------------------------------------------------- timeline

/// Per-minute frames and events of a game.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MatchTimeline {
    /// Frames, one per minute plus the final one.
    pub frames: Vec<Frame>,
    /// Events in time order.
    pub events: Vec<GameEvent>,
}

/// Every player's state at a moment.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Frame {
    /// Milliseconds since the start.
    pub timestamp_ms: i64,
    /// Per player, same order as [`MatchView::players`].
    pub players: Vec<FramePlayer>,
}

/// A player's state at a frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct FramePlayer {
    /// Gold earned so far.
    pub total_gold: i64,
    /// Lane minions plus monsters so far.
    pub cs: i64,
    /// Champion level.
    pub level: i64,
    /// Experience.
    pub xp: i64,
    /// Damage dealt to champions so far; `None` from the LCU.
    pub damage_to_champions: Option<i64>,
    /// Damage taken so far; `None` from the LCU.
    pub damage_taken: Option<i64>,
    /// Maximum health; `None` from the LCU.
    pub health_max: Option<i64>,
    /// Armor; `None` from the LCU.
    pub armor: Option<i64>,
    /// Magic resist; `None` from the LCU.
    pub magic_resist: Option<i64>,
    /// Attack damage; `None` from the LCU.
    pub attack_damage: Option<i64>,
    /// Map position.
    pub position: Option<(i64, i64)>,
}

/// A timeline event. Players are indexes into [`MatchView::players`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameEvent {
    /// Milliseconds since the start.
    pub timestamp_ms: i64,
    /// What happened.
    pub kind: EventKind,
}

/// Kinds of timeline events the UI uses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EventKind {
    /// A champion died.
    Kill {
        /// Killer, `None` for turrets, minions and monsters.
        killer: Option<usize>,
        /// The champion that died.
        victim: usize,
        /// Assisting players.
        assists: Vec<usize>,
        /// Where.
        position: Option<(i64, i64)>,
        /// Gold the kill gave, when reported.
        bounty: Option<i64>,
    },
    /// A turret or inhibitor fell.
    Building {
        /// Who got the last hit, if a champion.
        killer: Option<usize>,
        /// Team that owned the building.
        team_id: i64,
        /// True for inhibitors.
        inhibitor: bool,
    },
    /// An epic monster died.
    Monster {
        /// Who got the last hit, if a champion.
        killer: Option<usize>,
        /// The killer's team.
        team_id: i64,
        /// `DRAGON`, `BARON_NASHOR`, `RIFTHERALD`, `HORDE`, `ATAKHAN`.
        monster: String,
    },
    /// A ward was placed.
    WardPlaced {
        /// Who placed it.
        player: usize,
        /// `YELLOW_TRINKET`, `CONTROL_WARD`, `SIGHT_WARD`, ...
        ward_type: String,
    },
    /// A ward was destroyed.
    WardKilled {
        /// Who destroyed it.
        player: usize,
    },
    /// An item was bought.
    ItemPurchased {
        /// Buyer.
        player: usize,
        /// Item id.
        item_id: i64,
    },
}

/// Index of a 1-based participant id among `count` players.
fn index_of(participant_id: i64, count: usize) -> Option<usize> {
    let i = usize::try_from(participant_id).ok()?.checked_sub(1)?;
    (i < count).then_some(i)
}

impl MatchTimeline {
    /// Converts an LCU game timeline. `players` is the number of players.
    pub fn from_lcu(timeline: &GameTimeline, players: usize) -> MatchTimeline {
        let mut events = Vec::new();
        let frames = timeline
            .frames
            .iter()
            .map(|f| {
                let mut row = vec![FramePlayer::default(); players];
                for pf in f.participant_frames.values() {
                    if let Some(i) = index_of(pf.participant_id, players) {
                        row[i] = FramePlayer {
                            total_gold: pf.total_gold,
                            cs: pf.minions_killed + pf.jungle_minions_killed,
                            level: pf.level,
                            xp: pf.xp,
                            position: pf.position.map(|p| (p.x, p.y)),
                            ..FramePlayer::default()
                        };
                    }
                }
                for e in &f.events {
                    let who = |id: i64| index_of(id, players);
                    let kind = match e.kind.as_str() {
                        "CHAMPION_KILL" => who(e.victim_id).map(|victim| EventKind::Kill {
                            killer: who(e.killer_id),
                            victim,
                            assists: e
                                .assisting_participant_ids
                                .iter()
                                .filter_map(|&a| who(a))
                                .collect(),
                            position: e.position.map(|p| (p.x, p.y)),
                            bounty: None,
                        }),
                        "BUILDING_KILL" => Some(EventKind::Building {
                            killer: who(e.killer_id),
                            team_id: e.team_id,
                            inhibitor: e.building_type == "INHIBITOR_BUILDING",
                        }),
                        "ELITE_MONSTER_KILL" => Some(EventKind::Monster {
                            killer: who(e.killer_id),
                            team_id: monster_team(e.team_id, who(e.killer_id), players),
                            monster: e.monster_type.clone(),
                        }),
                        "WARD_PLACED" => who(e.creator_id).map(|player| EventKind::WardPlaced {
                            player,
                            ward_type: e.ward_type.clone(),
                        }),
                        "WARD_KILL" => {
                            who(e.killer_id).map(|player| EventKind::WardKilled { player })
                        }
                        "ITEM_PURCHASED" => {
                            who(e.participant_id).map(|player| EventKind::ItemPurchased {
                                player,
                                item_id: e.item_id,
                            })
                        }
                        _ => None,
                    };
                    if let Some(kind) = kind {
                        events.push(GameEvent {
                            timestamp_ms: e.timestamp,
                            kind,
                        });
                    }
                }
                Frame {
                    timestamp_ms: f.timestamp,
                    players: row,
                }
            })
            .collect();
        events.sort_by_key(|e| e.timestamp_ms);
        MatchTimeline { frames, events }
    }

    /// Converts a match-v5 timeline. Participant ids map to indexes of
    /// `players` (the match's players in participant order).
    pub fn from_match_v5(timeline: &TimelineDto, players: usize) -> MatchTimeline {
        use rl_riot_api::dto::EventType;
        let mut events = Vec::new();
        let frames = timeline
            .info
            .frames
            .iter()
            .map(|f| {
                let mut row = vec![FramePlayer::default(); players];
                for pf in f.participant_frames.values() {
                    if let Some(i) = index_of(i64::from(pf.participant_id), players) {
                        let c = pf.champion_stats;
                        row[i] = FramePlayer {
                            total_gold: i64::from(pf.total_gold),
                            cs: i64::from(pf.minions_killed + pf.jungle_minions_killed),
                            level: i64::from(pf.level),
                            xp: i64::from(pf.xp),
                            damage_to_champions: Some(
                                pf.damage_stats.total_damage_done_to_champions,
                            ),
                            damage_taken: Some(pf.damage_stats.total_damage_taken),
                            health_max: Some(i64::from(c.health_max)),
                            armor: Some(i64::from(c.armor)),
                            magic_resist: Some(i64::from(c.magic_resist)),
                            attack_damage: Some(i64::from(c.attack_damage)),
                            position: pf.position.map(|p| (i64::from(p.x), i64::from(p.y))),
                        };
                    }
                }
                for e in &f.events {
                    let who = |id: Option<i32>| index_of(i64::from(id.unwrap_or(0)), players);
                    let kind = match &e.kind {
                        EventType::Other(kind) => match kind.as_str() {
                            "CHAMPION_KILL" => who(e.victim_id).map(|victim| EventKind::Kill {
                                killer: who(e.killer_id),
                                victim,
                                assists: e
                                    .assisting_participant_ids
                                    .iter()
                                    .filter_map(|&a| who(Some(a)))
                                    .collect(),
                                position: e.position.map(|p| (i64::from(p.x), i64::from(p.y))),
                                bounty: e
                                    .bounty
                                    .map(|b| i64::from(b + e.shutdown_bounty.unwrap_or(0))),
                            }),
                            "BUILDING_KILL" => Some(EventKind::Building {
                                killer: who(e.killer_id),
                                team_id: i64::from(e.team_id.unwrap_or(0)),
                                inhibitor: e.building_type.as_deref() == Some("INHIBITOR_BUILDING"),
                            }),
                            "ELITE_MONSTER_KILL" => Some(EventKind::Monster {
                                killer: who(e.killer_id),
                                team_id: monster_team(
                                    i64::from(e.team_id.unwrap_or(0)),
                                    who(e.killer_id),
                                    players,
                                ),
                                monster: e.monster_type.clone().unwrap_or_default(),
                            }),
                            "WARD_PLACED" => {
                                who(e.creator_id).map(|player| EventKind::WardPlaced {
                                    player,
                                    ward_type: e.ward_type.clone().unwrap_or_default(),
                                })
                            }
                            "WARD_KILL" => {
                                who(e.killer_id).map(|player| EventKind::WardKilled { player })
                            }
                            _ => None,
                        },
                        EventType::ItemPurchased => {
                            who(e.participant_id).map(|player| EventKind::ItemPurchased {
                                player,
                                item_id: e.item_id.unwrap_or(0),
                            })
                        }
                        _ => None,
                    };
                    if let Some(kind) = kind {
                        events.push(GameEvent {
                            timestamp_ms: e.timestamp,
                            kind,
                        });
                    }
                }
                Frame {
                    timestamp_ms: f.timestamp,
                    players: row,
                }
            })
            .collect();
        events.sort_by_key(|e| e.timestamp_ms);
        MatchTimeline { frames, events }
    }

    /// The last frame at or before `timestamp_ms`.
    pub fn frame_at(&self, timestamp_ms: i64) -> Option<&Frame> {
        self.frames
            .iter()
            .take_while(|f| f.timestamp_ms <= timestamp_ms)
            .last()
    }
}

/// Team of a monster kill: the reported team, else the killer's side
/// (participants 1 to 5 are blue in a 10 player game).
fn monster_team(reported: i64, killer: Option<usize>, players: usize) -> i64 {
    if reported > 0 {
        return reported;
    }
    match killer {
        Some(i) if i < players / 2 => 100,
        Some(_) => 200,
        None => 0,
    }
}

// ---------------------------------------------------------------- conversion

/// Converts a match-v5 match.
pub fn match_from_v5(m: &MatchDto) -> MatchView {
    let info = &m.info;
    let mut players: Vec<PlayerStats> = info.participants.iter().map(player_from_v5).collect();
    // Order by participant id so indexes match the timeline.
    let mut order: Vec<usize> = (0..players.len()).collect();
    order.sort_by_key(|&i| info.participants[i].participant_id);
    players = order.into_iter().map(|i| players[i].clone()).collect();
    let arena = info.game_mode == "CHERRY";
    let teams = if arena {
        arena_teams(&players)
    } else {
        info.teams
            .iter()
            .map(|t| {
                let o = &t.objectives;
                let n =
                    |o: Option<rl_riot_api::dto::ObjectiveDto>| o.map_or(0, |o| i64::from(o.kills));
                TeamStats {
                    team_id: i64::from(t.team_id),
                    win: t.win,
                    bans: t
                        .bans
                        .iter()
                        .map(|b| b.champion_id)
                        .filter(|&c| c > 0)
                        .collect(),
                    towers: n(o.tower),
                    inhibitors: n(o.inhibitor),
                    barons: n(o.baron),
                    dragons: n(o.dragon),
                    heralds: n(o.rift_herald),
                    grubs: n(o.horde),
                }
            })
            .collect()
    };
    // Games before patch 11.20 report milliseconds.
    let duration_secs = if info.game_end_timestamp.is_none() && info.game_duration > 100_000 {
        info.game_duration / 1000
    } else {
        info.game_duration
    };
    let (platform, game_id) = split_match_id(&m.metadata.match_id).unwrap_or((
        info.platform_id.clone(),
        u64::try_from(info.game_id).unwrap_or(0),
    ));
    MatchView {
        platform,
        game_id,
        queue_id: i64::from(info.queue_id),
        game_mode: info.game_mode.clone(),
        started_ms: if info.game_start_timestamp > 0 {
            info.game_start_timestamp
        } else {
            info.game_creation
        },
        duration_secs,
        players,
        teams,
        lp_change: None,
    }
}

/// Splits `EUW1_7123456789` into platform and game id.
pub fn split_match_id(id: &str) -> Option<(String, u64)> {
    let (platform, number) = id.rsplit_once('_')?;
    Some((platform.to_owned(), number.parse().ok()?))
}

fn player_from_v5(p: &ParticipantDto) -> PlayerStats {
    let i = i64::from;
    let casts = p.spell1_casts + p.spell2_casts + p.spell3_casts + p.spell4_casts;
    PlayerStats {
        puuid: p.puuid.clone(),
        game_name: p.riot_id_game_name.clone().unwrap_or_default(),
        tag_line: p.riot_id_tagline.clone().unwrap_or_default(),
        profile_icon_id: p.profile_icon,
        champion_id: p.champion_id,
        team_id: i(p.team_id),
        subteam_id: i(p.player_subteam_id),
        placement: i(if p.placement > 0 {
            p.placement
        } else {
            p.subteam_placement
        }),
        role: Role::from_team_position(&p.team_position),
        win: p.win,
        champion_level: i(p.champ_level),
        kills: i(p.kills),
        deaths: i(p.deaths),
        assists: i(p.assists),
        minions: i(p.total_minions_killed),
        neutral_minions: i(p.neutral_minions_killed),
        gold_earned: i(p.gold_earned),
        gold_spent: i(p.gold_spent),
        items: p.items(),
        quest_item: p.role_bound_item,
        spells: [p.summoner1_id, p.summoner2_id],
        keystone: p
            .perks
            .primary()
            .and_then(|s| s.selections.first())
            .map_or(0, |s| s.perk),
        secondary_style: p.perks.secondary().map_or(0, |s| s.style),
        augments: p.augments(),
        damage_to_champions: DamageSplit {
            total: i(p.total_damage_dealt_to_champions),
            physical: p.physical_damage_dealt_to_champions,
            magic: p.magic_damage_dealt_to_champions,
            true_damage: p.true_damage_dealt_to_champions,
        },
        damage_total: DamageSplit {
            total: p.total_damage_dealt,
            physical: p.physical_damage_dealt,
            magic: p.magic_damage_dealt,
            true_damage: p.true_damage_dealt,
        },
        damage_taken: DamageSplit {
            total: p.total_damage_taken,
            physical: p.physical_damage_taken,
            magic: p.magic_damage_taken,
            true_damage: p.true_damage_taken,
        },
        largest_crit: p.largest_critical_strike,
        damage_to_objectives: p.damage_dealt_to_objectives,
        damage_to_turrets: p.damage_dealt_to_turrets,
        healed: p.total_heal,
        ally_healing: p.total_heals_on_teammates,
        ally_shielding: p.total_damage_shielded_on_teammates,
        self_mitigated: p.damage_self_mitigated,
        vision_score: i(p.vision_score),
        wards_placed: i(p.wards_placed),
        wards_killed: i(p.wards_killed),
        control_wards: i(p.vision_wards_bought_in_game),
        largest_spree: i(p.largest_killing_spree),
        largest_multi_kill: i(p.largest_multi_kill),
        cc_score: p.time_ccing_others,
        turrets: i(p.turret_kills),
        inhibitors: i(p.inhibitor_kills),
        multi_kills: [
            i(p.double_kills),
            i(p.triple_kills),
            i(p.quadra_kills),
            i(p.penta_kills),
        ],
        first_blood: p.first_blood_kill,
        ability_uses: (casts > 0).then_some(casts),
    }
}

/// Arena teams from the players' subteams: placement 1 wins.
fn arena_teams(players: &[PlayerStats]) -> Vec<TeamStats> {
    let mut ids: Vec<i64> = players
        .iter()
        .map(|p| p.subteam_id)
        .filter(|&s| s > 0)
        .collect();
    ids.sort_unstable();
    ids.dedup();
    ids.into_iter()
        .map(|id| TeamStats {
            team_id: id,
            win: players
                .iter()
                .any(|p| p.subteam_id == id && p.placement == 1),
            ..TeamStats::default()
        })
        .collect()
}

/// Converts the client's end of game stats, so the after-game summary can
/// show the match details scoreboard before the game is in the match
/// history. The block has no bans, objective counts, platform or queue
/// id; those stay empty.
pub fn match_from_eog(eog: &EogStatsBlock) -> MatchView {
    let arena = eog.game_mode == "CHERRY";
    let players: Vec<PlayerStats> = eog
        .teams
        .iter()
        .flat_map(|t| {
            t.players.iter().map(move |p| {
                let mut player = player_from_eog(p);
                if player.team_id == 0 {
                    player.team_id = t.team_id;
                }
                // Arena counts the top four places as wins.
                player.win = if arena && player.placement > 0 {
                    player.placement <= 4
                } else {
                    t.is_winning_team
                };
                player
            })
        })
        .collect();
    // Without team totals the scoreboard hides the objective counts
    // instead of showing zeros.
    let teams = if arena {
        arena_teams(&players)
    } else {
        Vec::new()
    };
    MatchView {
        platform: String::new(),
        game_id: eog.game_id,
        queue_id: 0,
        game_mode: eog.game_mode.clone(),
        started_ms: if eog.end_of_game_timestamp > 0 {
            eog.end_of_game_timestamp - eog.game_length * 1000
        } else {
            0
        },
        duration_secs: eog.game_length,
        players,
        teams,
        lp_change: None,
    }
}

fn player_from_eog(p: &EogPlayer) -> PlayerStats {
    let s = |key: &str| p.stat(key).unwrap_or(0);
    let mut items = [0; 7];
    for (slot, &item) in items.iter_mut().zip(&p.items) {
        *slot = item;
    }
    PlayerStats {
        puuid: p.puuid.clone(),
        game_name: if p.riot_id_game_name.is_empty() {
            p.summoner_name.clone()
        } else {
            p.riot_id_game_name.clone()
        },
        tag_line: p.riot_id_tag_line.clone(),
        profile_icon_id: p.profile_icon_id,
        champion_id: p.champion_id,
        team_id: p.team_id,
        subteam_id: s("PLAYER_SUBTEAM"),
        placement: s("PLAYER_SUBTEAM_PLACEMENT"),
        // `level` is the summoner level; the champion level is a stat.
        champion_level: s("LEVEL"),
        kills: s("CHAMPIONS_KILLED"),
        deaths: s("NUM_DEATHS"),
        assists: s("ASSISTS"),
        minions: s("MINIONS_KILLED"),
        neutral_minions: s("NEUTRAL_MINIONS_KILLED"),
        gold_earned: s("GOLD_EARNED"),
        gold_spent: s("GOLD_SPENT"),
        items,
        spells: [p.spell1_id, p.spell2_id],
        keystone: s("PERK0"),
        secondary_style: s("PERK_SUB_STYLE"),
        augments: (1..=6)
            .map(|i| s(&format!("PLAYER_AUGMENT_{i}")))
            .filter(|&a| a > 0)
            .collect(),
        damage_to_champions: DamageSplit {
            total: s("TOTAL_DAMAGE_DEALT_TO_CHAMPIONS"),
            physical: s("PHYSICAL_DAMAGE_DEALT_TO_CHAMPIONS"),
            magic: s("MAGIC_DAMAGE_DEALT_TO_CHAMPIONS"),
            true_damage: s("TRUE_DAMAGE_DEALT_TO_CHAMPIONS"),
        },
        vision_score: s("VISION_SCORE"),
        ..PlayerStats::default()
    }
}

/// Converts a full LCU game (`/lol-match-history/v1/games/{id}`) or a match
/// history entry (which lists only one player).
pub fn match_from_lcu(game: &MatchHistoryGame) -> MatchView {
    let mut participants: Vec<&MatchParticipant> = game.participants.iter().collect();
    participants.sort_by_key(|p| p.participant_id);
    let identity = |id: i64| -> Option<&ParticipantIdentity> {
        game.participant_identities
            .iter()
            .find(|i| i.participant_id == id)
    };
    let players: Vec<PlayerStats> = participants
        .iter()
        .map(|p| player_from_lcu(p, identity(p.participant_id)))
        .collect();
    let arena = game.game_mode == "CHERRY";
    let teams = if arena {
        arena_teams(&players)
    } else {
        game.teams
            .iter()
            .map(|t| TeamStats {
                team_id: t.team_id,
                win: t.won(),
                bans: t
                    .bans
                    .iter()
                    .map(|b| b.champion_id)
                    .filter(|&c| c > 0)
                    .collect(),
                towers: t.tower_kills,
                inhibitors: t.inhibitor_kills,
                barons: t.baron_kills,
                dragons: t.dragon_kills,
                heralds: t.rift_herald_kills,
                grubs: t.horde_kills,
            })
            .collect()
    };
    MatchView {
        platform: game.platform_id.clone(),
        game_id: game.game_id,
        queue_id: game.queue_id,
        game_mode: game.game_mode.clone(),
        started_ms: i64::try_from(game.game_creation).unwrap_or(0),
        duration_secs: i64::try_from(game.game_duration).unwrap_or(0),
        players,
        teams,
        lp_change: None,
    }
}

fn player_from_lcu(p: &MatchParticipant, identity: Option<&ParticipantIdentity>) -> PlayerStats {
    let s = &p.stats;
    let player = identity.map(|i| &i.player);
    let name = player.map_or(String::new(), |pl| {
        if pl.game_name.is_empty() {
            pl.summoner_name.clone()
        } else {
            pl.game_name.clone()
        }
    });
    PlayerStats {
        puuid: player.map_or(String::new(), |pl| pl.puuid.clone()),
        game_name: name,
        tag_line: player.map_or(String::new(), |pl| pl.tag_line.clone()),
        profile_icon_id: player.map_or(0, |pl| pl.profile_icon),
        champion_id: p.champion_id,
        team_id: p.team_id,
        subteam_id: s.player_subteam_id,
        placement: s.subteam_placement,
        role: lane_role(&p.timeline.lane, &p.timeline.role),
        win: s.win,
        champion_level: s.champ_level,
        kills: s.kills,
        deaths: s.deaths,
        assists: s.assists,
        minions: s.total_minions_killed,
        neutral_minions: s.neutral_minions_killed,
        gold_earned: s.gold_earned,
        gold_spent: s.gold_spent,
        items: s.items(),
        quest_item: s.role_bound_item,
        spells: [p.spell1_id, p.spell2_id],
        keystone: s.perk0,
        secondary_style: s.perk_sub_style,
        augments: s.augments(),
        damage_to_champions: DamageSplit {
            total: s.total_damage_dealt_to_champions,
            physical: s.physical_damage_dealt_to_champions,
            magic: s.magic_damage_dealt_to_champions,
            true_damage: s.true_damage_dealt_to_champions,
        },
        damage_total: DamageSplit {
            total: s.total_damage_dealt,
            physical: s.physical_damage_dealt,
            magic: s.magic_damage_dealt,
            true_damage: s.true_damage_dealt,
        },
        damage_taken: DamageSplit {
            total: s.total_damage_taken,
            physical: s.physical_damage_taken,
            magic: s.magic_damage_taken,
            true_damage: s.true_damage_taken,
        },
        largest_crit: s.largest_critical_strike,
        damage_to_objectives: s.damage_dealt_to_objectives,
        damage_to_turrets: s.damage_dealt_to_turrets,
        healed: s.total_heal,
        ally_healing: 0,
        ally_shielding: 0,
        self_mitigated: s.damage_self_mitigated,
        vision_score: s.vision_score,
        wards_placed: s.wards_placed,
        wards_killed: s.wards_killed,
        control_wards: s.vision_wards_bought_in_game,
        largest_spree: s.largest_killing_spree,
        largest_multi_kill: s.largest_multi_kill,
        cc_score: s.time_ccing_others,
        turrets: s.turret_kills,
        inhibitors: s.inhibitor_kills,
        multi_kills: [
            s.double_kills,
            s.triple_kills,
            s.quadra_kills,
            s.penta_kills,
        ],
        first_blood: s.first_blood_kill,
        ability_uses: None,
    }
}

/// Role from the LCU's `lane` and `role` (`BOTTOM` + `DUO_SUPPORT` is
/// support).
pub fn lane_role(lane: &str, role: &str) -> Option<Role> {
    match lane.to_ascii_uppercase().as_str() {
        "TOP" => Some(Role::Top),
        "JUNGLE" => Some(Role::Jungle),
        "MID" | "MIDDLE" => Some(Role::Middle),
        "BOT" | "BOTTOM" if role.to_ascii_uppercase().contains("SUPPORT") => Some(Role::Utility),
        "BOT" | "BOTTOM" => Some(Role::Bottom),
        _ => None,
    }
}

// ---------------------------------------------------------------- match details

/// Match details: the game, its timeline and the players' ranks.
#[derive(Debug, Clone)]
pub struct MatchDetailView {
    /// The game.
    pub game: MatchView,
    /// PUUID of the player the page is about.
    pub puuid: String,
    /// Per-minute frames and events, when they loaded.
    pub timeline: Option<MatchTimeline>,
    /// Why the timeline is missing.
    pub timeline_error: Option<String>,
    /// Ranked solo standing of each player by PUUID, as far as known.
    pub ranks: HashMap<String, QueueRank>,
}

/// Rank group for benchmarks, as Blitz.gg names them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BenchmarkTier {
    /// Challenger only.
    Challenger,
    /// Grandmaster and up.
    Grandmaster,
    /// Master and up.
    Master,
    /// Diamond and up.
    Diamond,
    /// Emerald and up (the default).
    Emerald,
    /// Platinum and up.
    Platinum,
    /// Gold.
    Gold,
    /// Silver.
    Silver,
    /// Bronze.
    Bronze,
    /// Iron.
    Iron,
}

impl BenchmarkTier {
    /// Every tier, best first (the order of the Rank menu).
    pub const ALL: [BenchmarkTier; 10] = [
        BenchmarkTier::Challenger,
        BenchmarkTier::Grandmaster,
        BenchmarkTier::Master,
        BenchmarkTier::Diamond,
        BenchmarkTier::Emerald,
        BenchmarkTier::Platinum,
        BenchmarkTier::Gold,
        BenchmarkTier::Silver,
        BenchmarkTier::Bronze,
        BenchmarkTier::Iron,
    ];

    /// The Blitz.gg `tier` parameter.
    pub fn api_value(self) -> &'static str {
        match self {
            BenchmarkTier::Challenger => "CHALLENGER",
            BenchmarkTier::Grandmaster => "GRANDMASTER+",
            BenchmarkTier::Master => "MASTER+",
            BenchmarkTier::Diamond => "DIAMOND+",
            BenchmarkTier::Emerald => "EMERALD+",
            BenchmarkTier::Platinum => "PLATINUM+",
            BenchmarkTier::Gold => "GOLD",
            BenchmarkTier::Silver => "SILVER",
            BenchmarkTier::Bronze => "BRONZE",
            BenchmarkTier::Iron => "IRON",
        }
    }

    /// Menu label ("Emerald").
    pub fn name(self) -> &'static str {
        match self {
            BenchmarkTier::Challenger => "Challenger",
            BenchmarkTier::Grandmaster => "Grandmaster",
            BenchmarkTier::Master => "Master",
            BenchmarkTier::Diamond => "Diamond",
            BenchmarkTier::Emerald => "Emerald",
            BenchmarkTier::Platinum => "Platinum",
            BenchmarkTier::Gold => "Gold",
            BenchmarkTier::Silver => "Silver",
            BenchmarkTier::Bronze => "Bronze",
            BenchmarkTier::Iron => "Iron",
        }
    }

    /// Label in sentences ("Emerald+", "Gold").
    pub fn label(self) -> &'static str {
        match self {
            BenchmarkTier::Challenger => "Challenger",
            BenchmarkTier::Grandmaster => "Grandmaster+",
            BenchmarkTier::Master => "Master+",
            BenchmarkTier::Diamond => "Diamond+",
            BenchmarkTier::Emerald => "Emerald+",
            BenchmarkTier::Platinum => "Platinum+",
            BenchmarkTier::Gold => "Gold",
            BenchmarkTier::Silver => "Silver",
            BenchmarkTier::Bronze => "Bronze",
            BenchmarkTier::Iron => "Iron",
        }
    }
}

/// What a benchmark request asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BenchmarkKey {
    /// Champion key.
    pub champion_id: i64,
    /// Role; `None` for ARAM and for games without a role.
    pub role: Option<Role>,
    /// True for ARAM queues.
    pub aram: bool,
    /// Rank group.
    pub tier: BenchmarkTier,
}

/// Average per-game numbers of a champion in a role and rank group.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Benchmark {
    /// Games behind the averages.
    pub games: u64,
    /// Average game length in minutes.
    pub minutes: f64,
    /// Deaths per game.
    pub deaths: f64,
    /// Damage to champions per game.
    pub damage: f64,
    /// Lane minions per minute.
    pub cs_per_minute: f64,
    /// Ability casts per game.
    pub ability_uses: f64,
    /// Gold earned per minute.
    pub gold_per_minute: f64,
    /// Vision score per game.
    pub vision_score: f64,
    /// Kills plus assists per game.
    pub takedowns: f64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arena_god_reads_the_highest_level() {
        use rl_lcu::models::ChallengeThreshold;
        assert_eq!(ArenaGod::from_lcu(&HashMap::new()), None);
        let mut c = Challenge {
            current_value: 6.0,
            completed_ids: vec![22, 145],
            ..Challenge::default()
        };
        let key = ArenaGod::CHALLENGE.to_string();
        let all = HashMap::from([(key.clone(), c.clone())]);
        assert_eq!(ArenaGod::from_lcu(&all), None);
        for (level, value) in [("IRON", 3.0), ("MASTER", 60.0), ("GOLD", 20.0)] {
            c.thresholds
                .insert(level.into(), ChallengeThreshold { value });
        }
        assert_eq!(
            ArenaGod::from_lcu(&HashMap::from([(key, c)])),
            Some(ArenaGod {
                done: 6,
                goal: 60,
                champions: vec![22, 145],
            })
        );
    }

    #[test]
    fn end_of_game_stats_convert_to_a_match() {
        use rl_lcu::models::EogTeam;
        let player = |puuid: &str, team_id: i64| {
            let stats = [
                ("CHAMPIONS_KILLED", 7),
                ("NUM_DEATHS", 2),
                ("ASSISTS", 9),
                ("LEVEL", 16),
                ("MINIONS_KILLED", 180),
                ("NEUTRAL_MINIONS_KILLED", 12),
                ("TOTAL_DAMAGE_DEALT_TO_CHAMPIONS", 24_000),
                ("PERK0", 8010),
                ("PERK_SUB_STYLE", 8400),
            ]
            .into_iter()
            .map(|(k, v)| (k.to_owned(), v.into()))
            .collect();
            EogPlayer {
                puuid: puuid.to_owned(),
                riot_id_game_name: "Tester".to_owned(),
                team_id,
                level: 412,
                items: vec![3071, 0, 0, 0, 0, 0, 3340],
                stats,
                ..EogPlayer::default()
            }
        };
        let eog = EogStatsBlock {
            game_id: 42,
            game_length: 1_800,
            game_mode: "CLASSIC".to_owned(),
            end_of_game_timestamp: 2_000_000,
            teams: vec![
                EogTeam {
                    team_id: 100,
                    is_winning_team: true,
                    players: vec![player("a", 100)],
                    ..EogTeam::default()
                },
                EogTeam {
                    team_id: 200,
                    // A player without a team id gets the team's.
                    players: vec![player("b", 0)],
                    ..EogTeam::default()
                },
            ],
            ..EogStatsBlock::default()
        };
        let game = match_from_eog(&eog);
        assert_eq!(game.game_id, 42);
        assert_eq!(game.started_ms, 200_000);
        let a = game.player("a").expect("player a");
        assert!(a.win);
        let b = game.player("b").expect("player b");
        assert!(!b.win);
        assert_eq!(b.team_id, 200);
        // The champion level, not the summoner level.
        assert_eq!(a.champion_level, 16);
        assert_eq!((a.kills, a.deaths, a.assists, a.cs()), (7, 2, 9, 192));
        assert_eq!(a.items, [3071, 0, 0, 0, 0, 0, 3340]);
        assert_eq!((a.keystone, a.secondary_style), (8010, 8400));
        assert_eq!(a.damage_to_champions.total, 24_000);
        assert!(game.teams.is_empty());
    }

    #[test]
    fn match_ids_split() {
        assert_eq!(split_match_id("EUW1_7123"), Some(("EUW1".to_owned(), 7123)));
        assert_eq!(split_match_id("nope"), None);
    }

    #[test]
    fn lanes() {
        assert_eq!(lane_role("MIDDLE", "SOLO"), Some(Role::Middle));
        assert_eq!(lane_role("BOTTOM", "DUO_SUPPORT"), Some(Role::Utility));
        assert_eq!(lane_role("BOTTOM", "DUO_CARRY"), Some(Role::Bottom));
        assert_eq!(lane_role("NONE", ""), None);
    }

    #[test]
    fn participant_ids_map_to_indexes() {
        assert_eq!(index_of(1, 10), Some(0));
        assert_eq!(index_of(10, 10), Some(9));
        assert_eq!(index_of(0, 10), None);
        assert_eq!(index_of(11, 10), None);
    }
}
