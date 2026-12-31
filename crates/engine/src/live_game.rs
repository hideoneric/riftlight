//! The live game roster: who is in the game, their rank, mastery and record
//! on their champion, premade groups, and each champion's damage split.
//!
//! Sources, in order of preference:
//! - Players: the LCU gameflow session (`gameData.teamOne` / `teamTwo`),
//!   which also gives party ids for premade detection. When it has no
//!   players and a Riot API key is set, spectator-v5 for the local player.
//! - Rank: LCU `ranked-stats/{puuid}`, else league-v4 with the key.
//! - Mastery: LCU collections by summoner id, else champion-mastery-v4.
//! - Record on the champion: the player's last [`HISTORY_GAMES`] games
//!   from the LCU match history. Not available through the Riot API
//!   without many match requests, so it stays empty there.
//! - Damage split: Blitz.gg (`postmatch_damage`), one request per queue.
//! - Arena item and augment tiers of the local champion: Blitz.gg
//!   `arena_champion` (see [`crate::arena`]).
//!
//! Every lookup may fail on its own; the player then shows "--" for that
//! part. [`load_roster`] never fails as a whole when it has players.

use std::collections::HashMap;

use futures::future::join_all;
use std::sync::Arc;

use rl_blitz::{Benchmark, BlitzClient, DamageShare, Queue};
use rl_ddragon::StaticData;
use rl_lcu::LcuClient;
use rl_lcu::models::{GameflowPlayer, MatchHistory, RankedStats};
use rl_riot_api::RiotApi;
use rl_riot_api::dto::{CurrentGameInfo, LeagueEntryDto};
use rl_stats::{Role, Skill};

use crate::events::RankView;
use crate::planner::position_role;

/// Games of match history read per player for the champion record.
pub const HISTORY_GAMES: u32 = 20;

/// Champion mastery entries read from the Riot API per player.
const RIOT_MASTERY_COUNT: u32 = 50;

/// Kind of game, which decides the live game page layout.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LiveMode {
    /// Summoner's Rift and other 5v5 modes.
    #[default]
    Classic,
    /// ARAM and ARAM Mayhem on the Howling Abyss.
    Aram,
    /// Arena (2v2v2v2 and larger lobbies).
    Arena,
}

impl LiveMode {
    /// The mode of a queue, game mode and map. Arena is `CHERRY`, the
    /// Howling Abyss is map 12.
    pub fn detect(game_mode: &str, map_id: i64) -> LiveMode {
        if game_mode.eq_ignore_ascii_case("CHERRY") || map_id == 30 {
            LiveMode::Arena
        } else if map_id == 12 || game_mode.eq_ignore_ascii_case("ARAM") {
            LiveMode::Aram
        } else {
            LiveMode::Classic
        }
    }

    /// The Blitz.gg queue for damage splits and builds.
    pub fn blitz_queue(self) -> Queue {
        match self {
            LiveMode::Aram => Queue::Aram,
            LiveMode::Classic | LiveMode::Arena => Queue::RankedSolo,
        }
    }
}

/// A player's record on one champion over recent games.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ChampionRecord {
    /// Games played on the champion.
    pub games: u32,
    /// Games won.
    pub wins: u32,
    /// Kills, deaths and assists summed over the games.
    pub kills: u32,
    pub deaths: u32,
    pub assists: u32,
}

impl ChampionRecord {
    /// Win rate from 0 to 1, `None` without games.
    pub fn win_rate(&self) -> Option<f64> {
        (self.games > 0).then(|| f64::from(self.wins) / f64::from(self.games))
    }

    /// (kills + assists) / deaths, with 0 deaths counted as 1.
    pub fn kda(&self) -> f64 {
        f64::from(self.kills + self.assists) / f64::from(self.deaths.max(1))
    }

    /// Average kills, deaths and assists per game.
    pub fn averages(&self) -> (f64, f64, f64) {
        let n = f64::from(self.games.max(1));
        (
            f64::from(self.kills) / n,
            f64::from(self.deaths) / n,
            f64::from(self.assists) / n,
        )
    }
}

/// One player of the live game.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct RosterPlayer {
    /// PUUID, empty when the source hides it.
    pub puuid: String,
    /// Riot ID game name, or the summoner name.
    pub game_name: String,
    /// Riot ID tag line, empty when unknown.
    pub tag_line: String,
    /// Champion key.
    pub champion_id: i64,
    /// Team id: 100 or 200.
    pub team: i64,
    /// Assigned position, `None` in blind modes.
    pub position: Option<Role>,
    /// Number of players in this player's premade group (1 for solo).
    pub party_size: u8,
    /// True for the local player.
    pub is_me: bool,
    /// Ranked solo standing, `None` when unranked or unknown.
    pub rank: Option<RankView>,
    /// Mastery level on the champion, `None` when unknown.
    pub mastery_level: Option<i64>,
    /// Up to three highest mastery champions.
    pub top_champions: Vec<i64>,
    /// Record on the champion in recent games, `None` when unknown.
    pub record: Option<ChampionRecord>,
}

/// An item with its Arena tier and pick rate.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct TieredItem {
    /// Item id.
    pub item_id: i64,
    /// Tier from 1 (S) to 5 (D).
    pub tier: u8,
    /// Pick rate from 0 to 1.
    pub pick_rate: f64,
}

/// Arena items of the local player's champion.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ArenaBuild {
    /// Prismatic items, best first.
    pub prismatic: Vec<TieredItem>,
    /// Common legendary items, best first.
    pub common: Vec<TieredItem>,
    /// Starting items and boots.
    pub starting: Vec<TieredItem>,
    /// Ability per level, empty when unknown.
    pub skill_order: Vec<Skill>,
}

/// An augment with its tier and pick rate for the local champion. The app
/// looks up the name and icon in the mode's augment list.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct AugmentTier {
    /// Augment id.
    pub augment_id: i64,
    /// Tier from 1 (S) to 5 (D).
    pub tier: u8,
    /// Pick rate from 0 to 1.
    pub pick_rate: f64,
}

/// Where the player list came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RosterSource {
    /// The League client's gameflow session.
    #[default]
    Client,
    /// Riot API spectator-v5.
    RiotApi,
}

/// Everything the live game page shows about the players.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct LiveRoster {
    /// Game id.
    pub game_id: u64,
    /// Queue id, e.g. 420.
    pub queue_id: i64,
    /// Page layout.
    pub mode: LiveMode,
    /// Team of the local player (100 or 200).
    pub local_team: i64,
    /// Players, team 100 first, in position order. Players without a
    /// position keep the order of the game's own player list. Both match
    /// the cards on League's loading screen.
    pub players: Vec<RosterPlayer>,
    /// Damage split by champion key (Blitz.gg). Empty when unavailable.
    pub damage: HashMap<i64, DamageShare>,
    /// Blitz.gg averages of the local player's champion and role at the
    /// benchmark rank, for the benchmarking overlay.
    pub benchmark: Option<Benchmark>,
    /// Arena item tiers and skill order of the local champion (Blitz.gg
    /// `arena_champion`). `None` outside Arena or without data.
    pub arena: Option<ArenaBuild>,
    /// The local champion's best Arena augments from the same page, best
    /// first. Empty outside Arena or without data.
    pub augments: Vec<AugmentTier>,
    /// Lane win rate (0 to 1) of an ally champion against the enemy
    /// champion in the same position, keyed by (ally, enemy) champion key.
    /// No source is wired yet, so the engine leaves it empty and the
    /// loading screen overlay shows "--".
    pub lane_win_rates: HashMap<(i64, i64), f64>,
    /// Source of the player list.
    pub source: RosterSource,
    /// Short notes on missing data, for example "Blitz.gg is unavailable".
    pub notes: Vec<String>,
}

impl LiveRoster {
    /// Players of `team`, in roster order.
    pub fn team(&self, team: i64) -> impl Iterator<Item = &RosterPlayer> {
        self.players.iter().filter(move |p| p.team == team)
    }

    /// The local player.
    pub fn me(&self) -> Option<&RosterPlayer> {
        self.players.iter().find(|p| p.is_me)
    }

    /// Average damage split of `team`'s champions, `None` when no
    /// champion has data.
    pub fn team_damage(&self, team: i64) -> Option<DamageShare> {
        let splits: Vec<DamageShare> = self
            .team(team)
            .filter_map(|p| self.damage.get(&p.champion_id).copied())
            .collect();
        DamageShare::average(&splits)
    }

    /// Average damage split of every champion in the game.
    pub fn lobby_damage(&self) -> Option<DamageShare> {
        let splits: Vec<DamageShare> = self
            .players
            .iter()
            .filter_map(|p| self.damage.get(&p.champion_id).copied())
            .collect();
        DamageShare::average(&splits)
    }
}

// ------------------------------------------------------------ pure helpers

/// Sort key of a position: top, jungle, mid, bot, support, then unknown.
fn position_order(role: Option<Role>) -> u8 {
    match role {
        Some(Role::Top) => 0,
        Some(Role::Jungle) => 1,
        Some(Role::Middle) => 2,
        Some(Role::Bottom) => 3,
        Some(Role::Utility) => 4,
        None => 5,
    }
}

/// Players from the gameflow session's two teams, with party sizes from
/// shared `teamParticipantId`s. Players without a champion are skipped.
///
/// Each team is in position order, then in the order of `selections`: the
/// two orders League uses for its player list, with and without assigned
/// positions.
pub fn session_players(
    team_one: &[GameflowPlayer],
    team_two: &[GameflowPlayer],
    selections: &[GameflowPlayer],
    my_puuid: &str,
) -> Vec<RosterPlayer> {
    let selected = |p: &RosterPlayer| {
        let same_champion = |s: &GameflowPlayer| s.champion_id == p.champion_id;
        selections
            .iter()
            .position(|s| !s.puuid.is_empty() && s.puuid == p.puuid)
            // Both teams can have the same champion. Team one comes first.
            .or_else(|| match p.team {
                100 => selections.iter().position(same_champion),
                _ => selections.iter().rposition(same_champion),
            })
            .unwrap_or(usize::MAX)
    };
    let mut players = Vec::new();
    for (team, list) in [(100, team_one), (200, team_two)] {
        let mut parties: HashMap<u64, u8> = HashMap::new();
        for p in list {
            if let Some(id) = p.team_participant_id.filter(|id| *id != 0) {
                *parties.entry(id).or_default() += 1;
            }
        }
        let mut members: Vec<RosterPlayer> = list
            .iter()
            .filter(|p| p.champion_id > 0)
            .map(|p| {
                let (game_name, tag_line) = if !p.game_name.is_empty() {
                    (p.game_name.clone(), p.tag_line.clone())
                } else {
                    split_riot_id(&p.summoner_name)
                };
                RosterPlayer {
                    puuid: p.puuid.clone(),
                    game_name,
                    tag_line,
                    champion_id: p.champion_id,
                    team,
                    position: position_role(&p.selected_position),
                    party_size: p
                        .team_participant_id
                        .and_then(|id| parties.get(&id).copied())
                        .unwrap_or(1)
                        .max(1),
                    is_me: !my_puuid.is_empty() && p.puuid == my_puuid,
                    ..RosterPlayer::default()
                }
            })
            .collect();
        members.sort_by_key(|p| (position_order(p.position), selected(p)));
        players.extend(members);
    }
    players
}

/// Players from a spectator-v5 game. Party sizes are unknown (1).
pub fn spectator_players(game: &CurrentGameInfo, my_puuid: &str) -> Vec<RosterPlayer> {
    game.participants
        .iter()
        .filter(|p| p.champion_id > 0 && !p.bot)
        .map(|p| {
            let puuid = p.puuid.clone().unwrap_or_default();
            let (game_name, tag_line) = split_riot_id(p.riot_id.as_deref().unwrap_or_default());
            RosterPlayer {
                is_me: !my_puuid.is_empty() && puuid == my_puuid,
                puuid,
                game_name,
                tag_line,
                champion_id: p.champion_id,
                team: p.team_id,
                position: None,
                party_size: 1,
                ..RosterPlayer::default()
            }
        })
        .collect()
}

/// Splits `Name#TAG`; a name without `#` gets an empty tag.
fn split_riot_id(text: &str) -> (String, String) {
    match text.rsplit_once('#') {
        Some((name, tag)) if !name.is_empty() => (name.to_owned(), tag.to_owned()),
        _ => (text.to_owned(), String::new()),
    }
}

/// The player's record on `champion_id` in an LCU match history.
pub fn champion_record(history: &MatchHistory, puuid: &str, champion_id: i64) -> ChampionRecord {
    let mut record = ChampionRecord::default();
    for game in &history.games.games {
        // The history of another player lists only that player, so the
        // first participant is the fallback when identities are missing.
        let Some(p) = game
            .participant_by_puuid(puuid)
            .or_else(|| (game.participants.len() == 1).then(|| &game.participants[0]))
        else {
            continue;
        };
        if p.champion_id != champion_id {
            continue;
        }
        record.games += 1;
        record.wins += u32::from(p.stats.win);
        record.kills += clamp_u32(p.stats.kills);
        record.deaths += clamp_u32(p.stats.deaths);
        record.assists += clamp_u32(p.stats.assists);
    }
    record
}

fn clamp_u32(v: i64) -> u32 {
    u32::try_from(v.max(0)).unwrap_or(u32::MAX)
}

/// The solo queue entry of league-v4 entries.
pub fn solo_from_entries(entries: &[LeagueEntryDto]) -> Option<RankView> {
    let e = entries.iter().find(|e| e.queue_type == "RANKED_SOLO_5x5")?;
    let tier = e.tier.clone().filter(|t| !t.is_empty())?;
    let apex = matches!(tier.as_str(), "MASTER" | "GRANDMASTER" | "CHALLENGER");
    Some(RankView {
        tier,
        division: if apex {
            String::new()
        } else {
            e.rank.clone().unwrap_or_default()
        },
        league_points: i64::from(e.league_points),
        wins: i64::from(e.wins),
        losses: i64::from(e.losses),
    })
}

/// Mastery level on `champion_id` and the top three champions from a list
/// of `(champion, level, points)`.
pub fn mastery_summary(entries: &[(i64, i64, i64)], champion_id: i64) -> (Option<i64>, Vec<i64>) {
    let level = Some(
        entries
            .iter()
            .find(|(id, _, _)| *id == champion_id)
            .map_or(0, |(_, level, _)| *level),
    );
    let mut sorted: Vec<&(i64, i64, i64)> = entries.iter().collect();
    sorted.sort_by_key(|e| std::cmp::Reverse(e.2));
    let top = sorted.iter().take(3).map(|(id, _, _)| *id).collect();
    (level, top)
}

/// The benchmark row of a champion: its role's row, else the `ALL` row,
/// else the row with the most games.
pub fn pick_benchmark(
    rows: &[Benchmark],
    champion_id: i64,
    role: Option<Role>,
) -> Option<Benchmark> {
    let blitz_role = role.map(blitz_role);
    let mine = || rows.iter().filter(|b| b.champion_id == champion_id);
    mine()
        .find(|b| blitz_role.is_some() && b.role == blitz_role)
        .or_else(|| mine().find(|b| b.role.is_none()))
        .or_else(|| mine().max_by_key(|b| b.games))
        .copied()
}

fn blitz_role(role: Role) -> rl_blitz::Role {
    match role {
        Role::Top => rl_blitz::Role::Top,
        Role::Jungle => rl_blitz::Role::Jungle,
        Role::Middle => rl_blitz::Role::Middle,
        Role::Bottom => rl_blitz::Role::Bottom,
        Role::Utility => rl_blitz::Role::Utility,
    }
}

// ------------------------------------------------------------ loading

/// What [`load_roster`] needs.
pub struct RosterRequest {
    /// Game id from the gameflow session (0 when unknown).
    pub game_id: u64,
    /// Queue id.
    pub queue_id: i64,
    /// Page layout.
    pub mode: LiveMode,
    /// The local player's PUUID.
    pub my_puuid: String,
    /// Players from the gameflow session (may be empty).
    pub team_one: Vec<GameflowPlayer>,
    pub team_two: Vec<GameflowPlayer>,
    /// Picks of both teams from the session, for the player order.
    pub selections: Vec<GameflowPlayer>,
    /// The League client, when connected.
    pub lcu: Option<LcuClient>,
    /// Riot API client, when a key is set.
    pub riot: Option<RiotApi>,
    /// Blitz.gg client for damage splits and benchmarks.
    pub blitz: Option<BlitzClient>,
    /// Rank filter of the benchmarks, e.g. `EMERALD+`.
    pub benchmark_tier: String,
    /// Data Dragon data, to sort Arena items into groups.
    pub static_data: Option<Arc<StaticData>>,
}

/// Loads the roster. `Err` only when no source knows the players.
pub async fn load_roster(req: RosterRequest) -> Result<LiveRoster, String> {
    let mut notes = Vec::new();
    let mut source = RosterSource::Client;
    let mut players = session_players(&req.team_one, &req.team_two, &req.selections, &req.my_puuid);
    let summoner_ids: HashMap<String, u64> = req
        .team_one
        .iter()
        .chain(&req.team_two)
        .map(|p| (p.puuid.clone(), p.summoner_id))
        .collect();

    if players.is_empty() {
        let Some(riot) = &req.riot else {
            return Err("The League client did not list the players of this game.".into());
        };
        match riot.active_game_by_puuid(&req.my_puuid).await {
            Ok(Some(game)) => {
                players = spectator_players(&game, &req.my_puuid);
                source = RosterSource::RiotApi;
            }
            Ok(None) => return Err("The Riot API does not list a game for you.".into()),
            Err(e) => return Err(format!("Could not load the game from the Riot API: {e}")),
        }
    }
    let local_team = players.iter().find(|p| p.is_me).map_or(100, |p| p.team);

    let lookups = players.iter().map(|p| {
        enrich(
            p.clone(),
            summoner_ids.get(&p.puuid).copied().unwrap_or(0),
            req.lcu.as_ref(),
            req.riot.as_ref(),
        )
    });
    let players: Vec<RosterPlayer> = join_all(lookups).await;

    let me = players.iter().find(|p| p.is_me);
    let damage = async {
        let blitz = req.blitz.as_ref()?;
        match blitz.champion_damage(req.mode.blitz_queue()).await {
            Ok(rows) => Some(rl_blitz::damage_by_champion(&rows)),
            Err(e) => {
                tracing::debug!(error = %e, "no Blitz.gg damage splits");
                None
            }
        }
    };
    let benchmark = async {
        let (blitz, me) = (req.blitz.as_ref()?, me?);
        match blitz
            .champion_benchmarks(req.mode.blitz_queue(), &req.benchmark_tier)
            .await
        {
            Ok(rows) => pick_benchmark(&rows, me.champion_id, me.position),
            Err(e) => {
                tracing::debug!(error = %e, "no Blitz.gg benchmarks");
                None
            }
        }
    };
    // `Err` only when the request failed.
    let arena_page = async {
        let (Some(blitz), Some(me), LiveMode::Arena) = (&req.blitz, me, req.mode) else {
            return Ok(None);
        };
        blitz.arena_champion(me.champion_id).await.map_err(|e| {
            tracing::debug!(error = %e, "no Blitz.gg Arena page");
        })
    };
    let (damage, benchmark, arena_page) = tokio::join!(damage, benchmark, arena_page);
    if req.blitz.is_some() && damage.is_none() {
        notes.push("Damage splits are unavailable (Blitz.gg did not answer).".into());
    }
    let damage = damage.unwrap_or_default();
    let arena_page = arena_page.unwrap_or_else(|()| {
        notes
            .push("Arena item and augment tiers are unavailable (Blitz.gg did not answer).".into());
        None
    });
    let data = req.static_data.as_deref();

    Ok(LiveRoster {
        game_id: req.game_id,
        queue_id: req.queue_id,
        mode: req.mode,
        local_team,
        players,
        damage,
        benchmark,
        arena: arena_page
            .as_ref()
            .and_then(|p| crate::arena::live_build(p, data)),
        augments: arena_page
            .as_ref()
            .map(crate::arena::augment_tiers)
            .unwrap_or_default(),
        lane_win_rates: HashMap::new(),
        source,
        notes,
    })
}

/// Fills rank, mastery and champion record of one player.
async fn enrich(
    mut p: RosterPlayer,
    summoner_id: u64,
    lcu: Option<&LcuClient>,
    riot: Option<&RiotApi>,
) -> RosterPlayer {
    if p.puuid.is_empty() {
        return p;
    }
    let champion = p.champion_id;
    if p.game_name.is_empty()
        && let Some(lcu) = lcu
    {
        match lcu.summoner_by_puuid(&p.puuid).await {
            Ok(s) if !s.game_name.is_empty() => {
                p.game_name = s.game_name;
                p.tag_line = s.tag_line;
            }
            Ok(s) => p.game_name = s.display_name,
            Err(e) => tracing::debug!(error = %e, "no name for a live game player"),
        }
    }
    let rank = async {
        if let Some(lcu) = lcu {
            match lcu.ranked_stats(&p.puuid).await {
                Ok(stats) => return RankView::solo_from_lcu(&stats as &RankedStats),
                Err(e) => tracing::debug!(error = %e, "no LCU rank for a live game player"),
            }
        }
        if let Some(riot) = riot {
            match riot.league_entries_by_puuid(&p.puuid).await {
                Ok(entries) => return solo_from_entries(&entries),
                Err(e) => tracing::debug!(error = %e, "no league entries for a live game player"),
            }
        }
        None
    };
    let mastery = async {
        if let Some(lcu) = lcu
            && summoner_id != 0
        {
            match lcu.champion_masteries(summoner_id).await {
                Ok(list) => {
                    let entries: Vec<_> = list
                        .iter()
                        .map(|m| (m.champion_id, m.champion_level, m.champion_points))
                        .collect();
                    return Some(mastery_summary(&entries, champion));
                }
                Err(e) => tracing::debug!(error = %e, "no LCU mastery for a live game player"),
            }
        }
        if let Some(riot) = riot {
            match riot
                .top_masteries_by_puuid(&p.puuid, RIOT_MASTERY_COUNT)
                .await
            {
                Ok(list) => {
                    let entries: Vec<_> = list
                        .iter()
                        .map(|m| {
                            (
                                m.champion_id,
                                i64::from(m.champion_level),
                                m.champion_points,
                            )
                        })
                        .collect();
                    return Some(mastery_summary(&entries, champion));
                }
                Err(e) => tracing::debug!(error = %e, "no mastery for a live game player"),
            }
        }
        None
    };
    let record = async {
        let lcu = lcu?;
        match lcu.match_history(&p.puuid, 0, HISTORY_GAMES - 1).await {
            Ok(history) => Some(champion_record(&history, &p.puuid, champion)),
            Err(e) => {
                tracing::debug!(error = %e, "no match history for a live game player");
                None
            }
        }
    };
    let (rank, mastery, record) = tokio::join!(rank, mastery, record);
    p.rank = rank;
    if let Some((level, top)) = mastery {
        p.mastery_level = level;
        p.top_champions = top;
    }
    p.record = record;
    p
}

#[cfg(test)]
mod tests {
    use super::*;
    use rl_lcu::models::{MatchHistoryGame, MatchParticipant, ParticipantIdentity};

    fn gp(puuid: &str, champion: i64, position: &str, party: Option<u64>) -> GameflowPlayer {
        GameflowPlayer {
            puuid: puuid.into(),
            champion_id: champion,
            summoner_name: format!("{puuid}#TAG"),
            selected_position: position.into(),
            team_participant_id: party,
            ..GameflowPlayer::default()
        }
    }

    #[test]
    fn modes_follow_game_mode_and_map() {
        assert_eq!(LiveMode::detect("CLASSIC", 11), LiveMode::Classic);
        assert_eq!(LiveMode::detect("ARAM", 12), LiveMode::Aram);
        assert_eq!(LiveMode::detect("KIWI", 12), LiveMode::Aram);
        assert_eq!(LiveMode::detect("CHERRY", 30), LiveMode::Arena);
        assert_eq!(LiveMode::Aram.blitz_queue(), Queue::Aram);
    }

    #[test]
    fn session_players_sort_by_position_and_count_parties() {
        let one = [
            gp("a", 1, "UTILITY", Some(7)),
            gp("b", 2, "TOP", Some(7)),
            gp("c", 3, "MIDDLE", Some(8)),
            gp("hidden", 0, "JUNGLE", None),
        ];
        let two = [gp("d", 4, "", None)];
        let players = session_players(&one, &two, &[], "c");
        let ids: Vec<&str> = players.iter().map(|p| p.puuid.as_str()).collect();
        assert_eq!(ids, ["b", "c", "a", "d"]);
        assert_eq!(players[0].party_size, 2);
        assert_eq!(players[1].party_size, 1);
        assert_eq!(players[2].party_size, 2);
        assert!(players[1].is_me);
        assert_eq!(players[3].team, 200);
        assert_eq!(players[0].game_name, "b");
        assert_eq!(players[0].tag_line, "TAG");
    }

    #[test]
    fn players_without_positions_follow_the_selections() {
        let ids = |players: &[RosterPlayer]| -> Vec<i64> {
            players.iter().map(|p| p.champion_id).collect()
        };
        let one = [gp("a", 1, "", None), gp("b", 2, "", None)];
        // Hidden PUUIDs fall back to the champion.
        let two = [
            gp("", 3, "", None),
            gp("d", 4, "", None),
            gp("e", 5, "", None),
        ];
        let picks = [("b", 2), ("a", 1), ("e", 5), ("", 3), ("d", 4)]
            .map(|(puuid, champion)| gp(puuid, champion, "", None));
        let players = session_players(&one, &two, &picks, "d");
        assert_eq!(ids(&players), [2, 1, 5, 3, 4]);

        // The same champion on both teams.
        let mirror = [gp("", 4, "", None), gp("", 1, "", None)];
        let picks = [1, 2, 4, 1].map(|champion| gp("", champion, "", None));
        let players = session_players(&one, &mirror, &picks, "a");
        assert_eq!(ids(&players), [1, 2, 4, 1]);

        // Positions win over the order of the picks.
        let roles = [gp("a", 1, "JUNGLE", None), gp("b", 2, "TOP", None)];
        let picks = [gp("a", 1, "", None), gp("b", 2, "", None)];
        assert_eq!(ids(&session_players(&roles, &[], &picks, "a")), [2, 1]);

        // Without picks the session's order stays.
        assert_eq!(ids(&session_players(&one, &two, &[], "d")), [1, 2, 3, 4, 5]);
    }

    #[test]
    fn records_count_only_the_champion() {
        let game = |champion: i64, win: bool, k: i64, d: i64, a: i64| {
            let mut p = MatchParticipant {
                participant_id: 1,
                champion_id: champion,
                ..MatchParticipant::default()
            };
            p.stats.win = win;
            p.stats.kills = k;
            p.stats.deaths = d;
            p.stats.assists = a;
            let mut identity = ParticipantIdentity {
                participant_id: 1,
                ..ParticipantIdentity::default()
            };
            identity.player.puuid = "me".into();
            MatchHistoryGame {
                participants: vec![p],
                participant_identities: vec![identity],
                ..MatchHistoryGame::default()
            }
        };
        let mut history = MatchHistory::default();
        history.games.games = vec![
            game(10, true, 5, 2, 7),
            game(10, false, 1, 4, 3),
            game(20, true, 9, 0, 9),
        ];
        let r = champion_record(&history, "me", 10);
        assert_eq!(
            (r.games, r.wins, r.kills, r.deaths, r.assists),
            (2, 1, 6, 6, 10)
        );
        assert_eq!(r.win_rate(), Some(0.5));
        assert!((r.kda() - 16.0 / 6.0).abs() < 1e-9);
        assert_eq!(champion_record(&history, "me", 99).win_rate(), None);
    }

    #[test]
    fn mastery_summary_finds_level_and_top_three() {
        let entries = [(1, 7, 500), (2, 5, 900), (3, 3, 100), (4, 10, 2000)];
        let (level, top) = mastery_summary(&entries, 1);
        assert_eq!(level, Some(7));
        assert_eq!(top, [4, 2, 1]);
        assert_eq!(mastery_summary(&entries, 99).0, Some(0));
    }

    #[test]
    fn solo_entry_drops_apex_divisions() {
        let entry = |queue: &str, tier: &str| LeagueEntryDto {
            league_id: None,
            puuid: None,
            summoner_id: None,
            queue_type: queue.into(),
            tier: Some(tier.into()),
            rank: Some("I".into()),
            league_points: 50,
            wins: 10,
            losses: 8,
            hot_streak: false,
            veteran: false,
            fresh_blood: false,
            inactive: false,
            mini_series: None,
        };
        let rank = solo_from_entries(&[
            entry("RANKED_FLEX_SR", "GOLD"),
            entry("RANKED_SOLO_5x5", "MASTER"),
        ])
        .unwrap();
        assert_eq!(rank.tier, "MASTER");
        assert_eq!(rank.division, "");
        assert_eq!(rank.wins, 10);
        assert_eq!(solo_from_entries(&[entry("RANKED_FLEX_SR", "GOLD")]), None);
    }

    #[test]
    fn benchmark_prefers_role_then_all_then_most_games() {
        let row = |champion: i64, role: Option<rl_blitz::Role>, games: u64| Benchmark {
            champion_id: champion,
            role,
            games,
            ..Benchmark::default()
        };
        let rows = [
            row(1, Some(rl_blitz::Role::Top), 10),
            row(1, None, 50),
            row(1, Some(rl_blitz::Role::Middle), 30),
            row(2, Some(rl_blitz::Role::Jungle), 5),
            row(2, Some(rl_blitz::Role::Top), 9),
        ];
        let pick = |c, r| pick_benchmark(&rows, c, r).map(|b| (b.role, b.games));
        assert_eq!(
            pick(1, Some(Role::Middle)),
            Some((Some(rl_blitz::Role::Middle), 30))
        );
        assert_eq!(pick(1, Some(Role::Utility)), Some((None, 50)));
        assert_eq!(pick(2, None), Some((Some(rl_blitz::Role::Top), 9)));
        assert_eq!(pick(3, None), None);
    }

    #[test]
    fn team_damage_averages_known_champions() {
        let mut roster = LiveRoster {
            players: vec![
                RosterPlayer {
                    champion_id: 1,
                    team: 100,
                    ..RosterPlayer::default()
                },
                RosterPlayer {
                    champion_id: 2,
                    team: 100,
                    ..RosterPlayer::default()
                },
                RosterPlayer {
                    champion_id: 3,
                    team: 200,
                    ..RosterPlayer::default()
                },
            ],
            ..LiveRoster::default()
        };
        roster
            .damage
            .insert(1, DamageShare::from_totals(1.0, 0.0, 0.0).unwrap());
        let team = roster.team_damage(100).unwrap();
        assert!((team.physical - 1.0).abs() < 1e-9, "champion 2 has no data");
        assert_eq!(roster.team_damage(200), None);
    }
}
