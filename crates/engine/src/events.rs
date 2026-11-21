//! Messages between the UI and the engine, and the view models they carry.
//!
//! Every type here is `Clone + Debug`. Large payloads that are sent often
//! (static data, live game snapshots) are wrapped in `Arc`.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use rl_blitz::ChampionRoleStats;
use rl_ddragon::{ChampionDetail, ImageKind, StaticData};
use rl_lcu::GameflowPhase;
use rl_lcu::models::{
    ChampSelectPlayer, ChampSelectSession, EogStatsBlock, MatchHistory, RankedQueueStats,
    RankedStats, Summoner,
};
use rl_live_client::{AllGameData, CampKind, CampTimer, ObjectiveTimer};
use rl_riot_api::dto::{AccountDto, ChampionMasteryDto, LeagueEntryDto, MatchDto, SummonerDto};
use rl_stats::{ChampionAggregate, CrawlProgress, Matchup, Role, TierEntry};

use crate::builds::{BuildOrigin, Counters, SourcedBuild};
use crate::planner::{MyPick, champion_choice, position_role, team_bans};
use crate::settings::Settings;

/// Commands from the UI to the engine.
#[derive(Debug, Clone)]
pub enum Command {
    /// Fetch summoner, ranked stats, match history and gameflow again, and
    /// reload build overrides.
    Refresh,
    /// Import the build for the current champ select pick now, even when
    /// automatic import is off or the champion is only hovered.
    ImportNow,
    /// Replace the settings and save them.
    UpdateSettings(Box<Settings>),
    /// Look up a player by Riot ID (`Name#TAG`) with the Riot API.
    LookupSummoner {
        /// Riot ID, `GameName#TagLine`.
        riot_id: String,
    },
    /// Load the build, aggregate, matchups and Data Dragon detail of a
    /// champion. `role: None` uses the champion's most played role.
    LoadChampionBuild {
        /// Champion key.
        champion_id: i64,
        /// Role, or `None` for the most played one.
        role: Option<Role>,
    },
    /// Load the tier list of a role for the current patch.
    LoadTierList {
        /// Role.
        role: Role,
    },
    /// Start the match crawler (needs an API key).
    StartCrawler,
    /// Stop the match crawler.
    StopCrawler,
    /// Start a manual camp timer at the current game time.
    StartCampTimer(CampKind),
    /// Remove a camp timer.
    ResetCampTimer(CampKind),
    /// Show or hide the overlay (saved in settings).
    SetOverlay(bool),
    /// Download an image into the cache and report its path.
    FetchImage {
        /// Image kind.
        kind: ImageKind,
        /// File name or rune icon path.
        name: String,
    },
    /// Stop the engine.
    Shutdown,
}

/// League Client connection state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConnectionState {
    /// No client found. The engine looks again every 2 seconds.
    Disconnected,
    /// Connected to the client on this port.
    Connected {
        /// LCU port.
        port: u16,
    },
}

/// Severity of a notification.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotificationLevel {
    /// Something happened that the user may want to know.
    Info,
    /// Something did not work, but the app keeps going.
    Warning,
    /// An action failed.
    Error,
}

/// A message for the user.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notification {
    /// Severity.
    pub level: NotificationLevel,
    /// Text to show.
    pub message: String,
}

/// Ranked solo queue standing of a player.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RankView {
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

impl RankView {
    /// The `RANKED_SOLO_5x5` entry of LCU ranked stats, `None` when unranked.
    pub fn solo_from_lcu(stats: &RankedStats) -> Option<RankView> {
        stats
            .queue("RANKED_SOLO_5x5")
            .filter(|q| q.is_ranked())
            .map(RankView::from_lcu_queue)
    }

    fn from_lcu_queue(q: &RankedQueueStats) -> RankView {
        RankView {
            tier: q.tier.clone(),
            division: if q.division == "NA" {
                String::new()
            } else {
                q.division.clone()
            },
            league_points: q.league_points,
            wins: q.wins,
            losses: q.losses,
        }
    }
}

/// One player in champ select.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChampSelectMember {
    /// Cell id.
    pub cell_id: i64,
    /// Picked or hovered champion, 0 for none.
    pub champion_id: i64,
    /// True when the pick is locked in.
    pub locked: bool,
    /// Assigned position, `None` in blind pick and for hidden enemies.
    pub assigned_position: Option<Role>,
    /// Riot ID (`Name#TAG`) or summoner name, `None` while unknown or hidden.
    pub display_name: Option<String>,
    /// PUUID, empty for hidden players.
    pub puuid: String,
    /// Ranked solo standing, `None` while unknown or unranked.
    pub rank: Option<RankView>,
    /// Summoner spell keys (D, F). 0 when not chosen or hidden.
    pub spells: (u64, u64),
    /// True for the local player.
    pub is_local: bool,
}

/// Champ select as the UI shows it.
#[derive(Debug, Clone, PartialEq)]
pub struct ChampSelectView {
    /// Timer phase: `PLANNING`, `BAN_PICK`, `FINALIZATION`, `GAME_STARTING`.
    pub phase: String,
    /// Time left in the phase when the session was received.
    pub time_left: Duration,
    /// When the session was received. Count down from here.
    pub received_at: Instant,
    /// Queue id, when the client reports it.
    pub queue_id: Option<i64>,
    /// The local player's team.
    pub my_team: Vec<ChampSelectMember>,
    /// The other team (may be empty or hidden in blind pick).
    pub their_team: Vec<ChampSelectMember>,
    /// Bans of the local team.
    pub my_bans: Vec<i64>,
    /// Bans of the other team.
    pub their_bans: Vec<i64>,
    /// The local player's pick.
    pub my_pick: Option<MyPick>,
    /// The role the build is for (assigned, or most played).
    pub my_role: Option<Role>,
    /// The build for the local pick and where it came from, when one is
    /// known.
    pub my_build: Option<SourcedBuild>,
}

/// Names and ranks known for champ select players, keyed by PUUID.
#[derive(Debug, Clone, Default)]
pub struct PlayerCache {
    /// Display names.
    pub names: HashMap<String, String>,
    /// Ranked solo standing; `None` means unranked (looked up already).
    pub ranks: HashMap<String, Option<RankView>>,
}

/// Formats a Riot ID, falling back to the bare name.
pub fn riot_id(game_name: &str, tag_line: &str) -> Option<String> {
    match (game_name.is_empty(), tag_line.is_empty()) {
        (true, _) => None,
        (false, true) => Some(game_name.to_owned()),
        (false, false) => Some(format!("{game_name}#{tag_line}")),
    }
}

impl ChampSelectView {
    /// Builds the view from a session and what is known about the players.
    pub fn new(
        session: &ChampSelectSession,
        players: &PlayerCache,
        my_pick: Option<MyPick>,
        my_role: Option<Role>,
        my_build: Option<SourcedBuild>,
    ) -> ChampSelectView {
        let member = |p: &ChampSelectPlayer| {
            let choice = champion_choice(session, p);
            let display_name =
                riot_id(&p.game_name, &p.tag_line).or_else(|| players.names.get(&p.puuid).cloned());
            ChampSelectMember {
                cell_id: p.cell_id,
                champion_id: choice.champion_id,
                locked: choice.locked,
                assigned_position: position_role(&p.assigned_position),
                display_name,
                puuid: p.puuid.clone(),
                rank: players.ranks.get(&p.puuid).cloned().flatten(),
                spells: (p.spell1_id, p.spell2_id),
                is_local: p.cell_id == session.local_player_cell_id && !session.is_spectating,
            }
        };
        let (my_bans, their_bans) = team_bans(session);
        ChampSelectView {
            phase: session.timer.phase.clone(),
            time_left: Duration::from_millis(
                u64::try_from(session.timer.adjusted_time_left_in_phase).unwrap_or(0),
            ),
            received_at: Instant::now(),
            queue_id: session.queue_id,
            my_team: session.my_team.iter().map(member).collect(),
            their_team: session.their_team.iter().map(member).collect(),
            my_bans,
            their_bans,
            my_pick,
            my_role,
            my_build,
        }
    }
}

/// What an import did.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ImportReport {
    /// Champion key.
    pub champion_id: i64,
    /// Champion name.
    pub champion_name: String,
    /// Role of the build.
    pub role: Option<Role>,
    /// The rune page was created.
    pub runes: bool,
    /// The item set was written.
    pub items: bool,
    /// The summoner spells were set.
    pub spells: bool,
    /// Skipped parts and failures.
    pub problems: Vec<String>,
}

/// The local player's game as the Live Client Data API reports it.
#[derive(Debug, Clone)]
pub struct LiveGameSnapshot {
    /// Full payload.
    pub data: Arc<AllGameData>,
    /// Objective timers derived from the event history.
    pub objectives: Vec<ObjectiveTimer>,
    /// Manual camp timers.
    pub camps: Vec<CampTimer>,
}

/// Result of a Riot ID lookup.
#[derive(Debug, Clone)]
pub struct SummonerProfile {
    /// Riot account.
    pub account: AccountDto,
    /// Summoner on the configured platform.
    pub summoner: SummonerDto,
    /// Ranked entries (solo, flex).
    pub league_entries: Vec<LeagueEntryDto>,
    /// Up to 10 recent matches, newest first. Matches that failed to load
    /// are left out.
    pub matches: Vec<MatchDto>,
    /// Highest mastery champions.
    pub masteries: Vec<ChampionMasteryDto>,
}

/// Champion page data.
#[derive(Debug, Clone)]
pub struct ChampionBuildView {
    /// Champion key.
    pub champion_id: i64,
    /// Role used: the requested one, else the most popular (Blitz.gg) or
    /// most played (local stats) one.
    pub role: Option<Role>,
    /// Patch of the statistics, when any exist.
    pub patch: Option<String>,
    /// Build to show: an override, else the first Blitz.gg variant, else
    /// the local stats build (see [`SourcedBuild::origin`]).
    pub build: Option<SourcedBuild>,
    /// Every Blitz.gg build variant for the role, best first. The first is
    /// `build` unless an override wins. Empty for other sources.
    pub variants: Vec<SourcedBuild>,
    /// Roles Blitz.gg has data for, in lane order. Empty for other sources.
    pub roles: Vec<Role>,
    /// Blitz.gg stats of the champion in `role` (tier, rates, games and
    /// strong / weak matchups).
    pub blitz_stats: Option<ChampionRoleStats>,
    /// Why Blitz.gg data is missing, when the Blitz.gg source failed.
    pub blitz_error: Option<String>,
    /// Full local aggregate, when local stats exist.
    pub aggregate: Option<ChampionAggregate>,
    /// Local matchups in the role.
    pub matchups: Vec<Matchup>,
    /// Spells, passive and lore from Data Dragon.
    pub detail: Option<Arc<ChampionDetail>>,
}

/// Events from the engine to the UI.
#[derive(Debug, Clone)]
pub enum EngineEvent {
    /// League Client connection changed.
    Connection(ConnectionState),
    /// The logged-in summoner.
    Summoner(Summoner),
    /// Ranked stats of the logged-in summoner.
    Ranked(RankedStats),
    /// Gameflow phase changed.
    GameflowPhase(GameflowPhase),
    /// Champ select changed; `None` when it ended.
    ChampSelect(Option<Box<ChampSelectView>>),
    /// An import finished.
    ImportResult(ImportReport),
    /// Recent games of the logged-in summoner (LCU match history).
    MatchHistory(MatchHistory),
    /// End of game stats of the last game.
    EndOfGame(Box<EogStatsBlock>),
    /// Live game update; `None` when the game ended.
    LiveGame(Option<LiveGameSnapshot>),
    /// Static data finished loading.
    StaticDataReady(Arc<StaticData>),
    /// An image requested with [`Command::FetchImage`] is on disk.
    ImageReady {
        /// Image kind.
        kind: ImageKind,
        /// Requested name.
        name: String,
        /// Local file.
        path: PathBuf,
    },
    /// Crawler progress.
    CrawlerProgress(CrawlProgress),
    /// Result of [`Command::LookupSummoner`].
    SummonerLookup(Result<Box<SummonerProfile>, String>),
    /// Result of [`Command::LoadChampionBuild`].
    ChampionBuild(Box<ChampionBuildView>),
    /// Result of [`Command::LoadTierList`].
    TierList {
        /// Role.
        role: Role,
        /// Patch, `None` when no stats exist.
        patch: Option<String>,
        /// Entries, best first.
        entries: Vec<TierEntry>,
        /// Blitz.gg or local stats.
        source: BuildOrigin,
        /// Strong and weak matchups by champion key (Blitz.gg only).
        counters: HashMap<i64, Counters>,
        /// Why Blitz.gg was not used, when it was the chosen source.
        note: Option<String>,
    },
    /// Settings in effect (sent at start and after every change).
    Settings(Box<Settings>),
    /// A message for the user.
    Notification(Notification),
}

impl EngineEvent {
    /// An info notification.
    pub fn info(message: impl Into<String>) -> EngineEvent {
        Self::note(NotificationLevel::Info, message)
    }

    /// A warning notification.
    pub fn warning(message: impl Into<String>) -> EngineEvent {
        Self::note(NotificationLevel::Warning, message)
    }

    /// An error notification.
    pub fn error(message: impl Into<String>) -> EngineEvent {
        Self::note(NotificationLevel::Error, message)
    }

    fn note(level: NotificationLevel, message: impl Into<String>) -> EngineEvent {
        EngineEvent::Notification(Notification {
            level,
            message: message.into(),
        })
    }
}
