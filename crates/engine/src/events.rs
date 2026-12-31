//! Messages between the UI and the engine, and the view models they carry.
//!
//! Every type here is `Clone + Debug`. Large payloads that are sent often
//! (static data, live game snapshots) are wrapped in `Arc`.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use rl_blitz::{ChampionRoleStats, MetaQuery, MetaStats};
use rl_ddragon::{ChampionDetail, ImageKind, StaticData};
use rl_lcu::GameflowPhase;
use rl_lcu::models::{
    ChampSelectPlayer, ChampSelectSession, ChampSelectTrade, EogStatsBlock, RankedQueueStats,
    RankedStats, Summoner,
};
use rl_live_client::{AllGameData, CampKind, CampTimer, ObjectiveTimer};
use rl_stats::{ChampionAggregate, CrawlProgress, Matchup, Role, TierEntry};

use crate::builds::{BuildOrigin, Counters, SourcedBuild};
use crate::champ_select::{
    ArenaData, ChampionRecord, MyAction, PlayerInsight, SelectMeta, SelectMode, SynergyList,
    my_action,
};
use crate::champion_page::{ChampionPart, PartRequest};
use crate::planner::{MyPick, champion_choice, player_visible, position_role, team_bans};
use crate::profile::{Benchmark, BenchmarkKey, MatchDetailView, ProfileView};
use crate::settings::Settings;

/// Commands from the UI to the engine.
#[derive(Debug, Clone)]
pub enum Command {
    /// Fetch summoner, ranked stats, match history and gameflow again,
    /// reload build overrides and, in a game, the live game roster.
    Refresh,
    /// Import the build for the current champ select pick now, even when
    /// automatic import is off or the champion is only hovered.
    ImportNow,
    /// Replace the settings and save them.
    UpdateSettings(Box<Settings>),
    /// Look up a player by Riot ID (`Name#TAG`) with the Riot API.
    LookupSummoner {
        /// Identifies this search, including retries.
        request_id: u64,
        /// Riot ID, `GameName#TagLine`.
        riot_id: String,
    },
    /// Load the build, aggregate, matchups and Data Dragon detail of a
    /// champion. `role: None` uses the champion's most played role.
    LoadChampionBuild {
        /// Unique across the champion page and Live Game.
        request_id: u64,
        /// Champion key.
        champion_id: i64,
        /// Role, or `None` for the most played one.
        role: Option<Role>,
    },
    /// Load one piece of a champion page from Blitz.gg (stats rows, build
    /// variants, item stats, matchups, ...). Answered with
    /// [`EngineEvent::ChampionPart`].
    LoadChampionPart(PartRequest),
    /// Load a champion's Data Dragon detail (spells, passive). Answered
    /// with [`EngineEvent::ChampionDetail`].
    LoadChampionDetail(i64),
    /// Load the tier list of a role for the current patch.
    LoadTierList {
        /// Role.
        role: Role,
    },
    /// Load a Blitz.gg champion stats table or tier list (any mode).
    LoadMetaStats(MetaQuery),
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
    /// Load a game's details: every player, the timeline and the players'
    /// ranks. Answered with [`EngineEvent::MatchDetail`].
    LoadMatch {
        /// Platform such as `EUW1`.
        platform: String,
        /// Game id.
        game_id: u64,
        /// PUUID of the player the page is about. The League client is
        /// used for the logged-in player, the Riot API for others.
        puuid: String,
    },
    /// Load benchmark averages of a champion from Blitz.gg. Answered with
    /// [`EngineEvent::Benchmark`].
    LoadBenchmark(BenchmarkKey),
    /// Download an image into the cache and report its path.
    FetchImage {
        /// Image kind.
        kind: ImageKind,
        /// File name or rune icon path.
        name: String,
    },
    /// Hover a champion in the local player's current ban or pick (or the
    /// next pick, as an intent), and lock it in when `complete` is true and
    /// it is the player's turn. Sent only from a click.
    ChampSelectAction {
        /// Champion key.
        champion_id: i64,
        /// Lock in after hovering.
        complete: bool,
    },
    /// Take a champion from the ARAM bench.
    BenchSwap(i64),
    /// Ask the teammate in this cell to trade champions.
    RequestTrade(i64),
    /// Send a message to the champ select (lobby) chat.
    SendLobbyChat(String),
    /// Import this build for the current pick now (a variant, matchup,
    /// one-trick or pro build the user chose), with the parts that are
    /// switched on, or all parts when none is. The build stays the build of
    /// that champion and assigned role for later imports, such as the one
    /// on lock-in, until another is clicked or champ select ends. The
    /// engine ignores it when the pick is no longer `champion_id`.
    ImportBuild {
        /// The champion the build is for.
        champion_id: i64,
        /// The build.
        build: Box<SourcedBuild>,
    },
    /// Load League Classic data, augments or articles. Answered with
    /// [`EngineEvent::Content`].
    LoadContent(crate::content::ContentRequest),
    /// Stop the engine.
    Shutdown,
    /// Download the release's file for this platform, check its checksum
    /// and start the installer. Answers with
    /// [`EngineEvent::UpdateProgress`], ending in `Installing` (the app
    /// should quit) or `Failed`.
    InstallUpdate(crate::update::Download),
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

/// What Riftlight knows about a champ select player's ranked solo standing.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum MemberRank {
    /// The lookup has not answered yet.
    #[default]
    Loading,
    /// Looked up: the player has no ranked solo standing.
    Unranked,
    /// Looked up: the player's standing.
    Ranked(RankView),
    /// No standing to show: a hidden player, or the lookup failed.
    Unknown,
}

impl MemberRank {
    /// The standing, when the player is ranked.
    pub fn ranked(&self) -> Option<&RankView> {
        match self {
            MemberRank::Ranked(rank) => Some(rank),
            _ => None,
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
    /// Riot ID (`Name#TAG`) or bare name, `None` for hidden players.
    pub display_name: Option<String>,
    /// PUUID, empty for hidden players.
    pub puuid: String,
    /// Ranked solo standing, or why there is none.
    pub rank: MemberRank,
    /// Summoner spell keys (D, F). 0 when not chosen or hidden.
    pub spells: (u64, u64),
    /// True for the local player.
    pub is_local: bool,
    /// Mastery level on `champion_id`, `None` when unknown.
    pub mastery: Option<i64>,
    /// Recent games on `champion_id`, `None` when none or unknown.
    pub record: Option<ChampionRecord>,
    /// Recent games per champion, most played first.
    pub top_champions: Vec<ChampionRecord>,
}

/// Champ select as the UI shows it.
#[derive(Debug, Clone, PartialEq)]
pub struct ChampSelectView {
    /// Timer phase: `PLANNING`, `BAN_PICK`, `FINALIZATION`, `GAME_STARTING`.
    pub phase: String,
    /// Time left in the phase when the session was received.
    pub time_left: Duration,
    /// When the session's timer was received. Count down from here. The
    /// engine keeps it while the phase and time left stay the same, so
    /// updates about players or picks do not restart the countdown.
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
    /// Every valid build variant for the pick, best first (Blitz.gg only).
    pub my_variants: Vec<SourcedBuild>,
    /// Layout of the queue.
    pub mode: SelectMode,
    /// The local player's ban or pick in progress, else the next one.
    pub my_action: Option<MyAction>,
    /// ARAM bench champions.
    pub bench: Vec<i64>,
    /// The local player's champion cards to pick from (ARAM Mayhem), in
    /// the client's order. Empty in queues without cards.
    pub pickable: Vec<i64>,
    /// ARAM rerolls left.
    pub rerolls_remaining: u64,
    /// Trades with teammates.
    pub trades: Vec<ChampSelectTrade>,
    /// Damage split and win rate changes for the queue.
    pub meta: Arc<SelectMeta>,
    /// The local player's recent games and masteries.
    pub local_insight: Option<Arc<PlayerInsight>>,
    /// Champions in the local lane that pair well with allied picks, one
    /// list per ally with a champion and a role (Blitz.gg ranked solo data,
    /// draft queues only).
    pub synergies: Vec<SynergyList>,
    /// Arena suggestions and build. No source yet; the engine leaves it
    /// empty.
    pub arena: Option<Arc<ArenaData>>,
}

/// Ranks and stats known for visible champ select players, keyed by
/// PUUID. Cleared when champ select ends.
#[derive(Debug, Clone, Default)]
pub struct PlayerCache {
    /// Ranked solo standing of the players looked up already.
    pub ranks: HashMap<String, MemberRank>,
    /// Recent games and masteries.
    pub insights: HashMap<String, Arc<PlayerInsight>>,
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
            // Hidden players show as anonymous cards with no stats, even
            // if the client sent their PUUID.
            let visible = player_visible(p);
            let insight = players.insights.get(&p.puuid).filter(|_| visible);
            ChampSelectMember {
                cell_id: p.cell_id,
                champion_id: choice.champion_id,
                locked: choice.locked,
                assigned_position: position_role(&p.assigned_position),
                display_name: riot_id(&p.game_name, &p.tag_line),
                puuid: if visible {
                    p.puuid.clone()
                } else {
                    String::new()
                },
                rank: if visible {
                    players.ranks.get(&p.puuid).cloned().unwrap_or_default()
                } else {
                    MemberRank::Unknown
                },
                spells: (p.spell1_id, p.spell2_id),
                is_local: p.cell_id == session.local_player_cell_id && !session.is_spectating,
                mastery: insight.and_then(|i| {
                    if i.masteries.is_empty() {
                        None
                    } else {
                        Some(i.masteries.get(&choice.champion_id).copied().unwrap_or(0))
                    }
                }),
                record: insight.and_then(|i| i.record(choice.champion_id)),
                top_champions: insight.map(|i| i.recent.clone()).unwrap_or_default(),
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
            my_variants: Vec::new(),
            mode: SelectMode::from_queue(session.queue_id, session.bench_enabled),
            my_action: my_action(session),
            bench: if session.bench_champion_ids.is_empty() {
                session
                    .bench_champions
                    .iter()
                    .map(|b| b.champion_id)
                    .collect()
            } else {
                session.bench_champion_ids.clone()
            },
            pickable: Vec::new(),
            rerolls_remaining: session.rerolls_remaining,
            trades: session.trades.clone(),
            meta: Arc::default(),
            local_insight: session
                .local_player()
                .and_then(|p| players.insights.get(&p.puuid))
                .cloned(),
            synergies: Vec::new(),
            arena: None,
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
    /// The logged-in summoner's profile: ranks, recent games with every
    /// player, and the recorded LP history. Sent after the match history
    /// loads and whenever the ranked standing changes. At startup, before
    /// the client connects, it is the saved profile of the account that
    /// logged in last (see `last_profile`), if there is one.
    Profile(Box<ProfileView>),
    /// End of game stats of the last game.
    EndOfGame(Box<EogStatsBlock>),
    /// True while a game shows its loading screen. Sent on a change. Once a
    /// game has started it is never true again for that game.
    GameLoading(bool),
    /// Live game update; `None` when the game ended.
    LiveGame(Option<LiveGameSnapshot>),
    /// Where the game draws the minimap, from League's settings. Sent in a
    /// game when it differs from the last one sent.
    Hud(crate::hud::HudSettings),
    /// Which keys open the scoreboard, from League's settings. Sent in a
    /// game when they differ from the last ones sent.
    ScoreboardKeys(crate::keybinds::ScoreboardKeys),
    /// Players of the current game with rank, mastery and records (see
    /// [`crate::live_game`]); `None` when the game ended. `Err` says why
    /// no source listed the players.
    LiveRoster(Option<Result<Arc<crate::live_game::LiveRoster>, String>>),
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
    /// Answer to [`Command::LoadContent`].
    Content(crate::content::ContentResponse),
    /// Crawler progress.
    CrawlerProgress(CrawlProgress),
    /// Result of [`Command::LookupSummoner`].
    SummonerLookup {
        /// ID supplied by the caller.
        request_id: u64,
        /// Account and summoner failures are fatal. See the profile for partial errors.
        result: Result<Box<ProfileView>, String>,
    },
    /// Result of [`Command::LoadMatch`].
    MatchDetail {
        /// The requested game.
        game_id: u64,
        /// Details, or why they could not be loaded.
        result: Result<Box<MatchDetailView>, String>,
    },
    /// Result of [`Command::LoadBenchmark`]. `Ok(None)` when Blitz.gg has
    /// no games for the champion.
    Benchmark {
        /// The request.
        key: BenchmarkKey,
        /// Averages, or why they could not be loaded.
        result: Result<Option<Benchmark>, String>,
    },
    /// Result of [`Command::LoadChampionBuild`].
    ChampionBuild {
        /// ID supplied by the caller.
        request_id: u64,
        /// The build or its fallback, including any source error.
        view: Box<ChampionBuildView>,
    },
    /// Result of [`Command::LoadChampionPart`], with the request it answers.
    ChampionPart {
        /// The request, as sent.
        request: PartRequest,
        /// The piece, or why it could not be loaded.
        result: Result<Arc<ChampionPart>, String>,
    },
    /// Result of [`Command::LoadChampionDetail`]. `None` when Data Dragon
    /// could not provide it.
    ChampionDetail {
        /// Champion key.
        champion_id: i64,
        /// Spells, passive and lore.
        detail: Option<Arc<ChampionDetail>>,
    },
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
    /// Result of [`Command::LoadMetaStats`]. The error is a sentence part
    /// for the user ("no connection").
    MetaStats {
        /// The query answered, with the filters the table takes.
        query: MetaQuery,
        /// The table, or why it could not be loaded.
        result: Result<Arc<MetaStats>, String>,
    },
    /// Settings in effect (sent at start and after every change).
    Settings(Box<Settings>),
    /// GitHub has a Riftlight release newer than this build. Sent at most
    /// once per check. Checks run at start and when
    /// [`Settings::check_for_updates`] turns on; the app ignores the event
    /// while the setting is off.
    UpdateAvailable(crate::update::Release),
    /// How far [`Command::InstallUpdate`] got.
    UpdateProgress(crate::update::UpdateProgress),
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
