//! The background runtime: a tokio runtime on its own OS thread, one actor
//! task that owns all state, and helper tasks that talk to the League
//! Client, the game, Data Dragon, the Riot API and the stats database.
//!
//! Helper tasks never touch state. They send their results to the actor
//! over an internal channel, and the actor turns them into
//! [`EngineEvent`]s. Every failure becomes [`EngineEvent::Notification`] or a
//! log line; nothing here panics on external data.

use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::sync::Arc;
use std::time::{Duration, Instant};

use futures::{Stream, StreamExt};
use rl_blitz::{
    ArenaChampion as ArenaPage, BlitzClient, BuildFilter, BuildKey, BuildTier, ChampionRoleStats,
    MetaQuery, MetaStats, MetaTable, Queue, StaticRefs,
};
use rl_ddragon::{DataDragon, ImageCache, StaticData, patch_of};
use rl_lcu::models::{
    ChampSelectSession, ChampSelectTimer, ChatConversation, EogStatsBlock, GameflowSession,
    PerkPage, RankedStats, ReadyCheck, Summoner,
};
use rl_lcu::{
    Credentials, EventKind, GameflowPhase, LcuClient, LcuEvent, LcuEvents, ProcessScanner,
};
use rl_live_client::{AllGameData, CampKind, CampTimer, LiveClient, ObjectiveTracker};
use rl_riot_api::{MatchQuery, Platform, RiotApi};
use rl_stats::{
    Build, CancellationToken, CrawlProgress, CrawlState, Crawler, CrawlerConfig, ItemClassifier,
    Overrides, Role, StatsDb,
};
use serde_json::Value;
use tokio::sync::{mpsc, watch};
use tokio::task::JoinHandle;

use crate::arena;
use crate::builds::{
    BuildOrigin, SourcedBuild, blitz_queue, blitz_role, blitz_roles, blitz_tier_list, first_build,
    source_order, static_refs, stats_role,
};
use crate::champ_select::{
    ArenaData, PlayerInsight, SelectMeta, SelectMode, SynergyEntry, SynergyList, TurnKind,
    add_favorite, completed_actions, records_from_history, synergy_allies, synergy_entries,
};
use crate::champion_page::PartRequest;
use crate::content::ContentRequest;
use crate::error::{Error, Result};
use crate::events::{
    ChampSelectView, ChampionBuildView, Command, ConnectionState, EngineEvent, ImportReport,
    LiveGameSnapshot, MemberRank, PlayerCache, RankView,
};
use crate::game_load::{DataHold, GameLoad, PollAnswer, phase_in_game};
use crate::hud::HudSettings;
use crate::keybinds::ScoreboardKeys;
use crate::live_game::{LiveMode, LiveRoster, RosterRequest, load_roster};
use crate::lp_history::{LpHistory, assign_lp_changes};
use crate::paths::Paths;
use crate::planner::{
    ImportDeduper, ImportKey, ImportParts, PlanInput, merge_item_sets, my_pick, plan_import,
    resolve_role, validate_rune_page, visible_puuids,
};
use crate::profile::{
    ArenaGod, Benchmark, BenchmarkKey, LookupErrors, MatchDetailView, MatchTimeline, MatchView,
    ProfileSource, ProfileView, QueueRank, match_from_lcu, match_from_v5,
};
use crate::settings::{BuildSource, Settings};

/// How long the connector waits between attempts to find the League Client.
pub const RETRY_INTERVAL: Duration = Duration::from_secs(2);

/// Live Client Data poll interval while a game runs.
pub const LIVE_POLL_INTERVAL: Duration = Duration::from_secs(1);

/// Live Client Data probe interval while the League Client is not running,
/// so a game is still noticed (for example after a client crash).
pub const LIVE_PROBE_INTERVAL: Duration = Duration::from_secs(5);

/// Matches loaded for a summoner lookup.
pub const LOOKUP_MATCHES: u32 = 20;

/// Games shown in the local match history.
const HISTORY_GAMES: u32 = 20;
/// Wait between match history loads while the game that just ended is not
/// listed yet. The client lists it some time after the end of game stats.
const HISTORY_RETRY: Duration = Duration::from_secs(10);
/// Match history loads after the end of game stats before giving up.
const HISTORY_RETRIES: u32 = 12;

/// LCU resources the engine reacts to.
pub mod uri {
    /// Gameflow phase (a JSON string).
    pub const PHASE: &str = "/lol-gameflow/v1/gameflow-phase";
    /// Gameflow session (map and mode).
    pub const GAMEFLOW_SESSION: &str = "/lol-gameflow/v1/session";
    /// Champ select session.
    pub const CHAMP_SELECT: &str = "/lol-champ-select/v1/session";
    /// Ready check.
    pub const READY_CHECK: &str = "/lol-matchmaking/v1/ready-check";
    /// End of game stats.
    pub const EOG: &str = "/lol-end-of-game/v1/eog-stats-block";
    /// Logged-in summoner.
    pub const SUMMONER: &str = "/lol-summoner/v1/current-summoner";
    /// Ranked stats of the logged-in summoner.
    pub const RANKED: &str = "/lol-ranked/v1/current-ranked-stats";
    /// The local player's champion cards in ARAM Mayhem (champion ids).
    pub const SUBSET_CHAMPIONS: &str =
        "/lol-lobby-team-builder/champ-select/v1/subset-champion-list";

    /// Every resource above.
    pub const WATCHED: [&str; 8] = [
        PHASE,
        GAMEFLOW_SESSION,
        CHAMP_SELECT,
        SUBSET_CHAMPIONS,
        READY_CHECK,
        EOG,
        SUMMONER,
        RANKED,
    ];
}

/// The UI's side of a running engine.
#[derive(Debug)]
pub struct EngineHandle {
    /// Send commands here.
    pub commands: async_channel::Sender<Command>,
    /// Receive events here.
    pub events: async_channel::Receiver<EngineEvent>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl EngineHandle {
    /// Asks the engine to stop and waits for its thread (about a second at
    /// most).
    pub fn shutdown(mut self) {
        let _ = self.commands.try_send(Command::Shutdown);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Entry point of the background runtime.
#[derive(Debug)]
pub struct Engine;

impl Engine {
    /// Starts the engine on its own thread with a multi-threaded tokio
    /// runtime and returns the channels to talk to it.
    ///
    /// The engine stops on [`Command::Shutdown`] or when every command
    /// sender is dropped.
    pub fn start(settings: Settings, paths: Paths) -> Result<EngineHandle> {
        let (cmd_tx, cmd_rx) = async_channel::unbounded();
        let (ev_tx, ev_rx) = async_channel::unbounded();
        let events = Events(ev_tx);
        let thread = std::thread::Builder::new()
            .name("riftlight-engine".into())
            .spawn(move || {
                let runtime = match tokio::runtime::Builder::new_multi_thread()
                    .worker_threads(2)
                    .thread_name("riftlight-worker")
                    .enable_all()
                    .build()
                {
                    Ok(rt) => rt,
                    Err(e) => {
                        events.send(EngineEvent::error(format!(
                            "Could not start the background runtime: {e}"
                        )));
                        return;
                    }
                };
                runtime.block_on(Actor::run(settings, paths, events, cmd_rx));
                runtime.shutdown_timeout(Duration::from_secs(1));
            })
            .map_err(Error::Spawn)?;
        Ok(EngineHandle {
            commands: cmd_tx,
            events: ev_rx,
            thread: Some(thread),
        })
    }
}

/// Sends events to the UI, ignoring a closed channel (the UI is gone).
#[derive(Debug, Clone)]
struct Events(async_channel::Sender<EngineEvent>);

impl Events {
    fn send(&self, event: EngineEvent) {
        let _ = self.0.try_send(event);
    }
}

// ---------------------------------------------------------------- connector

/// Messages from the LCU connector loop.
#[derive(Debug)]
pub(crate) enum ConnectorMsg {
    Connected(LcuClient),
    Event(LcuEvent),
    Disconnected,
}

/// True for LCU resources the engine handles.
pub(crate) fn is_watched(uri: &str) -> bool {
    uri::WATCHED.contains(&uri)
}

/// Finds the League Client, connects its WebSocket and forwards watched
/// events until the socket closes, then starts over after `retry`.
///
/// `discover` and `connect` are parameters so tests can replace the real
/// process scan and WebSocket. The loop ends when `tx` is closed.
pub(crate) async fn connector_loop<D, DF, C, CF, S>(
    mut discover: D,
    mut connect: C,
    tx: mpsc::UnboundedSender<ConnectorMsg>,
    retry: Duration,
) where
    D: FnMut() -> DF,
    DF: Future<Output = Option<Credentials>>,
    C: FnMut(Credentials) -> CF,
    CF: Future<Output = rl_lcu::Result<S>>,
    S: Stream<Item = LcuEvent> + Unpin,
{
    while !tx.is_closed() {
        let Some(creds) = discover().await else {
            tokio::time::sleep(retry).await;
            continue;
        };
        let client = match LcuClient::new(creds.clone()) {
            Ok(client) => client,
            Err(e) => {
                tracing::warn!(error = %e, "could not create LCU client");
                tokio::time::sleep(retry).await;
                continue;
            }
        };
        let mut stream = match connect(creds).await {
            Ok(stream) => stream,
            Err(e) => {
                // The client opens its port before the WebSocket is ready.
                tracing::debug!(error = %e, "LCU WebSocket not ready");
                tokio::time::sleep(retry).await;
                continue;
            }
        };
        tracing::info!(port = client.port(), "connected to the League Client");
        if tx.send(ConnectorMsg::Connected(client)).is_err() {
            return;
        }
        while let Some(event) = stream.next().await {
            if is_watched(&event.uri) && tx.send(ConnectorMsg::Event(event)).is_err() {
                return;
            }
        }
        tracing::info!("League Client connection closed");
        if tx.send(ConnectorMsg::Disconnected).is_err() {
            return;
        }
        tokio::time::sleep(retry).await;
    }
}

// ---------------------------------------------------------------- live poller

/// What the live poller knows about the client.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct PollMode {
    pub lcu_connected: bool,
    pub in_game: bool,
}

/// How long to wait before the next Live Client Data request, or `None` to
/// wait for the mode to change.
///
/// Polls every second while the gameflow says a game runs or the last poll
/// returned data, probes every 5 seconds while no League Client is
/// connected, and stays idle otherwise.
pub(crate) fn poll_interval(mode: PollMode, had_data: bool) -> Option<Duration> {
    if mode.in_game || had_data {
        Some(LIVE_POLL_INTERVAL)
    } else if !mode.lcu_connected {
        Some(LIVE_PROBE_INTERVAL)
    } else {
        None
    }
}

/// When the countdown of a champ select session starts: `now` when its
/// timer's phase or time left differs from the previous session's, else
/// the previous start. Updates that change only players or picks keep the
/// countdown where it is.
pub(crate) fn timer_received_at(
    previous: Option<(&ChampSelectTimer, Instant)>,
    timer: &ChampSelectTimer,
    now: Instant,
) -> Instant {
    match previous {
        Some((old, at))
            if old.phase == timer.phase
                && old.adjusted_time_left_in_phase == timer.adjusted_time_left_in_phase =>
        {
            at
        }
        _ => now,
    }
}

/// What one poll of the Live Client Data API gave.
#[derive(Debug)]
enum LivePoll {
    Data(Box<AllGameData>),
    /// No data, and why.
    Missed(PollAnswer),
}

async fn live_poller(
    client: LiveClient,
    mut mode: watch::Receiver<PollMode>,
    tx: mpsc::UnboundedSender<Internal>,
) {
    let mut hold = DataHold::default();
    // The last error, so a poll that keeps failing the same way (a payload
    // that does not parse, for example) warns once and not every second.
    let mut last_error: Option<String> = None;
    loop {
        let current = *mode.borrow_and_update();
        let Some(interval) = poll_interval(current, hold.holding()) else {
            if mode.changed().await.is_err() {
                return;
            }
            continue;
        };
        let poll = match client.all_game_data().await {
            Ok(data) => {
                last_error = None;
                match data {
                    Some(data) => LivePoll::Data(Box::new(data)),
                    None => LivePoll::Missed(PollAnswer::NotReady),
                }
            }
            Err(e) => {
                let error = e.to_string();
                if last_error.as_ref() != Some(&error) {
                    tracing::warn!(%error, "live client poll failed; overlays get no game data");
                    last_error = Some(error);
                }
                LivePoll::Missed(match e {
                    rl_live_client::Error::Json(_) => PollAnswer::Unreadable,
                    _ => PollAnswer::Failed,
                })
            }
        };
        // The phase may have changed during the request.
        let now = *mode.borrow();
        let gone = hold.poll(
            matches!(poll, LivePoll::Data(_)),
            now.lcu_connected && !now.in_game,
        );
        if tx.send(Internal::Live(poll)).is_err() || (gone && tx.send(Internal::LiveGone).is_err())
        {
            return;
        }
        tokio::select! {
            _ = tokio::time::sleep(interval) => {}
            changed = mode.changed() => if changed.is_err() { return },
        }
    }
}

// ---------------------------------------------------------------- builds

/// A build looked up for the local champ select pick.
#[derive(Debug, Clone)]
pub(crate) struct ResolvedBuild {
    pub champion_id: i64,
    pub assigned: Option<Role>,
    pub role: Option<Role>,
    pub build: Option<SourcedBuild>,
    /// Every valid Blitz.gg variant, best first, when `build` came from
    /// Blitz.gg.
    pub variants: Vec<SourcedBuild>,
    /// [`Actor::build_generation`] when the lookup started. Results from
    /// before a settings or data change are dropped.
    pub generation: u64,
}

impl ResolvedBuild {
    fn key(&self) -> (i64, Option<Role>) {
        (self.champion_id, self.assigned)
    }
}

/// `resolved` with the build the user chose in place of the looked-up one,
/// when the choice is for the same champion and assigned role.
fn with_chosen(
    resolved: &ResolvedBuild,
    chosen: Option<&((i64, Option<Role>), SourcedBuild)>,
) -> ResolvedBuild {
    let mut out = resolved.clone();
    if let Some((key, build)) = chosen
        && *key == resolved.key()
    {
        out.build = Some(build.clone());
    }
    out
}

/// The patch to read stats for: the current Data Dragon patch when the
/// database has matches from it, else the newest patch in the database.
fn stats_patch(db: &StatsDb, static_patch: Option<&str>) -> Option<String> {
    if let Some(patch) = static_patch
        && db.match_count(Some(patch)).unwrap_or(0) > 0
    {
        return Some(patch.to_owned());
    }
    match db.latest_patch() {
        Ok(patch) => patch,
        Err(e) => {
            tracing::warn!(error = %e, "could not read the latest stats patch");
            None
        }
    }
}

/// A champion's role, patch and build from local statistics.
#[derive(Debug, Clone, Default)]
struct LocalBuild {
    role: Option<Role>,
    patch: Option<String>,
    build: Option<Build>,
}

/// Finds the role and build for a champion in local statistics (blocking:
/// reads SQLite).
fn local_build(
    db: Option<&StatsDb>,
    champion_id: i64,
    assigned: Option<Role>,
    static_patch: Option<&str>,
) -> LocalBuild {
    let patch = db.and_then(|db| stats_patch(db, static_patch));
    let games: Vec<(Role, u32)> = match (db, &patch) {
        (Some(db), Some(patch)) if assigned.is_none() => Role::ALL
            .into_iter()
            .filter_map(|role| match db.champion_stats(champion_id, role, patch) {
                Ok(stats) => stats.map(|s| (role, s.games)),
                Err(e) => {
                    tracing::warn!(error = %e, "could not read champion stats");
                    None
                }
            })
            .collect(),
        _ => Vec::new(),
    };
    let role = resolve_role(assigned, &games);
    let build = match (db, &patch, role) {
        (Some(db), Some(patch), Some(role)) => match db.best_build(champion_id, role, patch) {
            Ok(build) => build,
            Err(e) => {
                tracing::warn!(error = %e, "could not compute build");
                None
            }
        },
        _ => None,
    };
    LocalBuild { role, patch, build }
}

/// A short reason for a Blitz.gg failure. The full error goes to the log.
fn blitz_reason(e: rl_blitz::Error) -> String {
    tracing::warn!(error = %e, "Blitz.gg request failed");
    match e {
        rl_blitz::Error::Status { status, .. } => format!("HTTP {status}"),
        rl_blitz::Error::Http { .. } | rl_blitz::Error::Client(_) => "no connection".to_owned(),
        rl_blitz::Error::Incomplete(_) | rl_blitz::Error::InvalidRunePage(_) => {
            "its build data is incomplete".to_owned()
        }
        rl_blitz::Error::Parse { .. } | rl_blitz::Error::Api { .. } => {
            "it answered in an unexpected format".to_owned()
        }
        rl_blitz::Error::MissingRole(_) => "no role is known".to_owned(),
    }
}

/// Everything a build lookup needs. Cheap to clone.
#[derive(Clone)]
struct BuildRequest {
    champion_id: i64,
    /// Assigned or requested role; `None` picks the most popular one.
    role: Option<Role>,
    source: BuildSource,
    tier: BuildTier,
    blitz: Option<BlitzClient>,
    refs: Option<Arc<StaticRefs>>,
    static_data: Option<Arc<StaticData>>,
    db: Option<Arc<StatsDb>>,
    overrides: Arc<Overrides>,
    champion_key: Option<String>,
    static_patch: Option<String>,
}

impl BuildRequest {
    fn override_build(&self) -> Option<SourcedBuild> {
        let key = self.champion_key.as_deref()?;
        self.overrides
            .get(key)
            .cloned()
            .map(SourcedBuild::from_override)
    }

    /// Local stats for `role` (or the most played role), off the async
    /// threads.
    async fn local(&self, role: Option<Role>) -> std::result::Result<LocalBuild, String> {
        let db = self.db.clone();
        let champion_id = self.champion_id;
        let patch = self.static_patch.clone();
        tokio::task::spawn_blocking(move || {
            local_build(db.as_deref(), champion_id, role, patch.as_deref())
        })
        .await
        .map_err(|e| {
            tracing::warn!(error = %e, "local build task failed");
            "the stats lookup failed".to_owned()
        })
    }

    fn blitz_parts(&self) -> std::result::Result<(BlitzClient, Arc<StaticRefs>), String> {
        let client = self
            .blitz
            .clone()
            .ok_or_else(|| "its client could not be created".to_owned())?;
        let refs = self
            .refs
            .clone()
            .ok_or_else(|| "game data is still loading".to_owned())?;
        Ok((client, refs))
    }

    /// Converts Blitz.gg variants, dropping any whose rune page fails the
    /// planner's validation. An error when every variant fails.
    fn valid_variants(
        &self,
        variants: Vec<rl_blitz::PageBuild>,
    ) -> std::result::Result<Vec<SourcedBuild>, String> {
        let total = variants.len();
        let valid: Vec<SourcedBuild> = variants
            .iter()
            .map(SourcedBuild::from_page)
            .filter(
                |b| match validate_rune_page(&b.build.runes, self.static_data.as_deref()) {
                    Ok(()) => true,
                    Err(e) => {
                        tracing::warn!(champion = self.champion_id, error = %e, "invalid Blitz.gg rune page");
                        false
                    }
                },
            )
            .collect();
        if total > 0 && valid.is_empty() {
            return Err("its rune page failed validation".to_owned());
        }
        Ok(valid)
    }
}

/// The champ select build: an override, Blitz.gg or local stats, in the
/// order of [`source_order`].
async fn resolve_pick_build(
    req: BuildRequest,
    queue: Option<Queue>,
    generation: u64,
) -> ResolvedBuild {
    let (found, notes) = first_build(source_order(req.source), |origin| {
        let req = req.clone();
        async move {
            match origin {
                BuildOrigin::Override => Ok(req.override_build().map(|b| (req.role, b))),
                BuildOrigin::Blitz => blitz_pick_build(&req, queue).await,
                BuildOrigin::LocalStats => {
                    let local = req.local(req.role).await?;
                    Ok(local
                        .build
                        .map(|b| (local.role, SourcedBuild::from_local(b, local.patch))))
                }
            }
        }
    })
    .await;
    let (role, build) = match found {
        Some((role, mut build)) => {
            if !notes.is_empty() {
                build.fallback = Some(notes.join(" "));
            }
            (role, Some(build))
        }
        None => {
            if !notes.is_empty() {
                tracing::info!(champion = req.champion_id, notes = %notes.join(" "), "no build found");
            }
            (req.role, None)
        }
    };
    let variants = match &build {
        Some(b) if b.origin == BuildOrigin::Blitz => blitz_pick_variants(&req, queue)
            .await
            .ok()
            .flatten()
            .map(|(_, variants)| variants)
            .unwrap_or_default(),
        _ => Vec::new(),
    };
    ResolvedBuild {
        champion_id: req.champion_id,
        assigned: req.role,
        role,
        build,
        variants,
        generation,
    }
}

/// The first valid Blitz.gg variant for a champ select pick (see
/// [`blitz_pick_variants`]).
async fn blitz_pick_build(
    req: &BuildRequest,
    queue: Option<Queue>,
) -> std::result::Result<Option<(Option<Role>, SourcedBuild)>, String> {
    Ok(blitz_pick_variants(req, queue)
        .await?
        .and_then(|(role, variants)| variants.into_iter().next().map(|b| (role, b))))
}

/// Every valid Blitz.gg variant for a champ select pick, best first. Without
/// an assigned role the champion's most popular role is used; queues
/// without roles (ARAM, URF) ignore it. The client caches the request, so a
/// second call costs nothing.
async fn blitz_pick_variants(
    req: &BuildRequest,
    queue: Option<Queue>,
) -> std::result::Result<Option<(Option<Role>, Vec<SourcedBuild>)>, String> {
    let Some(queue) = queue else {
        return Ok(None);
    };
    let (client, refs) = req.blitz_parts()?;
    let role = if queue.has_roles() {
        match req.role {
            Some(role) => Some(blitz_role(role)),
            None => match client
                .most_popular_role(req.champion_id)
                .await
                .map_err(blitz_reason)?
            {
                Some(role) => Some(role),
                None => return Ok(None),
            },
        }
    } else {
        None
    };
    let key = BuildKey::new(req.champion_id, role, queue, req.tier);
    let variants = client
        .page_builds(key, BuildFilter::default(), &refs)
        .await
        .map_err(blitz_reason)?;
    let valid = req.valid_variants(variants)?;
    Ok((!valid.is_empty()).then(|| (role.map(stats_role), valid)))
}

/// Blitz.gg data for the Champions page.
struct BlitzChampion {
    role: Option<Role>,
    roles: Vec<Role>,
    stats: Option<ChampionRoleStats>,
    variants: Vec<SourcedBuild>,
    /// Why `variants` is empty.
    note: Option<String>,
}

async fn blitz_champion(req: &BuildRequest) -> std::result::Result<BlitzChampion, String> {
    let client = req
        .blitz
        .clone()
        .ok_or_else(|| "its client could not be created".to_owned())?;
    let stats = client.champion_role_stats(req.champion_id, Queue::RankedSolo);
    // With a role, the builds do not need the stats: load both at once.
    let (rows, builds) = match req.role.map(blitz_role) {
        Some(role) => {
            let (rows, builds) = tokio::join!(stats, blitz_variants(&client, req, role));
            (rows, Some(builds))
        }
        None => (stats.await, None),
    };
    let rows = rows.map_err(blitz_reason)?;
    let role = req
        .role
        .map(blitz_role)
        .or_else(|| rl_blitz::most_popular_role(&rows));
    let mut roles = blitz_roles(&rows);
    if let Some(role) = role.map(stats_role)
        && !roles.contains(&role)
    {
        roles.push(role);
        roles.sort();
    }
    let stats = role.and_then(|role| rows.iter().find(|r| r.role == Some(role)).cloned());
    let (variants, note) = match (role, builds) {
        (None, _) => (
            Vec::new(),
            Some("Blitz.gg has no data for this champion.".to_owned()),
        ),
        (Some(_), Some(builds)) => builds,
        (Some(role), None) => blitz_variants(&client, req, role).await,
    };
    Ok(BlitzChampion {
        role: role.map(stats_role),
        roles,
        stats,
        variants,
        note,
    })
}

/// Blitz.gg build variants of the champion in `role`, and why there are
/// none when the list is empty.
async fn blitz_variants(
    client: &BlitzClient,
    req: &BuildRequest,
    role: rl_blitz::Role,
) -> (Vec<SourcedBuild>, Option<String>) {
    let Some(refs) = &req.refs else {
        return (Vec::new(), Some("Game data is still loading.".to_owned()));
    };
    let key = BuildKey::new(req.champion_id, Some(role), Queue::RankedSolo, req.tier);
    match client.page_builds(key, BuildFilter::default(), refs).await {
        Ok(variants) => match req.valid_variants(variants) {
            Ok(v) if v.is_empty() => (v, Some("Blitz.gg has no build for this role.".to_owned())),
            Ok(v) => (v, None),
            Err(e) => (Vec::new(), Some(format!("Blitz.gg build skipped: {e}."))),
        },
        Err(e) => (
            Vec::new(),
            Some(format!("Blitz.gg build unavailable: {}.", blitz_reason(e))),
        ),
    }
}

/// The Champions page view: Blitz.gg stats and builds when that is the
/// source, local stats otherwise or as fallback, and an override build
/// above all.
async fn champion_page(
    req: BuildRequest,
    detail_source: Option<(DataDragon, String, String)>,
) -> ChampionBuildView {
    // Data Dragon's champion file does not depend on the rest.
    let detail = async move {
        let (dd, version, key) = detail_source?;
        match dd.champion_detail(&version, &key).await {
            Ok(detail) => Some(Arc::new(detail)),
            Err(e) => {
                tracing::warn!(error = %e, "champion detail failed");
                None
            }
        }
    };
    let (mut view, detail) = tokio::join!(champion_view(req), detail);
    view.detail = detail;
    view
}

/// [`champion_page`] without the Data Dragon detail.
async fn champion_view(req: BuildRequest) -> ChampionBuildView {
    let mut view = ChampionBuildView {
        champion_id: req.champion_id,
        role: req.role,
        patch: None,
        build: None,
        variants: Vec::new(),
        roles: Vec::new(),
        blitz_stats: None,
        blitz_error: None,
        aggregate: None,
        matchups: Vec::new(),
        detail: None,
    };
    let mut notes = Vec::new();
    if req.source == BuildSource::Blitz {
        match blitz_champion(&req).await {
            Ok(page) => {
                view.role = page.role.or(view.role);
                view.roles = page.roles;
                view.patch = page.stats.as_ref().map(|s| s.patch.clone());
                view.blitz_stats = page.stats;
                view.variants = page.variants;
                notes.extend(page.note);
            }
            Err(e) => {
                notes.push(format!("Blitz.gg is unavailable: {e}."));
                view.blitz_error = Some(e);
            }
        }
    }

    // Local stats: the chosen source, or the fallback when Blitz.gg had no
    // build.
    let mut local = None;
    if req.source != BuildSource::Blitz || view.variants.is_empty() {
        let db = req.db.clone();
        let champion_id = req.champion_id;
        let role = view.role;
        let static_patch = req.static_patch.clone();
        let result = tokio::task::spawn_blocking(move || {
            let found = local_build(db.as_deref(), champion_id, role, static_patch.as_deref());
            let (aggregate, matchups) = match (&db, &found.patch, found.role) {
                (Some(db), Some(patch), Some(role)) => (
                    db.aggregate(champion_id, role, patch).unwrap_or_else(|e| {
                        tracing::warn!(error = %e, "aggregate failed");
                        None
                    }),
                    db.matchups(champion_id, role, patch).unwrap_or_else(|e| {
                        tracing::warn!(error = %e, "matchups failed");
                        Vec::new()
                    }),
                ),
                _ => (None, Vec::new()),
            };
            (found, aggregate, matchups)
        })
        .await;
        match result {
            Ok((found, aggregate, matchups)) => {
                view.role = view.role.or(found.role);
                view.patch = view.patch.take().or(found.patch.clone());
                view.aggregate = aggregate;
                view.matchups = matchups;
                if req.source != BuildSource::OverridesOnly {
                    local = found.build.map(|b| {
                        let mut b = SourcedBuild::from_local(b, found.patch);
                        b.fallback = (!notes.is_empty()).then(|| notes.join(" "));
                        b
                    });
                }
            }
            Err(e) => tracing::warn!(error = %e, "champion stats task failed"),
        }
    }
    view.build = req
        .override_build()
        .or_else(|| view.variants.first().cloned())
        .or(local);
    view
}

/// A role's tier list: Blitz.gg when that is the source and it has data,
/// else local stats. Never fails: errors give an empty list and a note.
async fn tier_list_event(
    role: Role,
    source: BuildSource,
    blitz: Option<BlitzClient>,
    db: Option<Arc<StatsDb>>,
    static_patch: Option<String>,
) -> EngineEvent {
    let mut note = None;
    if source == BuildSource::Blitz {
        let rows = match blitz {
            Some(client) => client
                .champion_stats(Queue::RankedSolo)
                .await
                .map_err(blitz_reason),
            None => Err("its client could not be created".to_owned()),
        };
        match rows {
            Ok(rows) => {
                let (patch, entries, counters) = blitz_tier_list(&rows, role);
                if !entries.is_empty() {
                    return EngineEvent::TierList {
                        role,
                        patch,
                        entries,
                        source: BuildOrigin::Blitz,
                        counters,
                        note: None,
                    };
                }
                note = Some("Blitz.gg has no tier list for this role.".to_owned());
            }
            Err(e) => note = Some(format!("Blitz.gg is unavailable: {e}.")),
        }
    }
    let result = tokio::task::spawn_blocking(move || {
        let Some(db) = db else {
            return Ok((None, Vec::new()));
        };
        let Some(patch) = stats_patch(&db, static_patch.as_deref()) else {
            return Ok((None, Vec::new()));
        };
        db.tier_list(role, &patch).map(|e| (Some(patch), e))
    })
    .await;
    let (patch, entries) = match result {
        Ok(Ok(list)) => list,
        Ok(Err(e)) => {
            tracing::warn!(error = %e, "tier list failed");
            note.get_or_insert_with(|| format!("Could not load the tier list: {e}."));
            (None, Vec::new())
        }
        Err(e) => {
            tracing::warn!(error = %e, "tier list task failed");
            (None, Vec::new())
        }
    };
    EngineEvent::TierList {
        role,
        patch,
        entries,
        source: BuildOrigin::LocalStats,
        counters: Default::default(),
        note,
    }
}

// ---------------------------------------------------------------- import

struct ImportJob {
    client: LcuClient,
    summoner_id: Option<u64>,
    parts: ImportParts,
    resolved: ResolvedBuild,
    build: SourcedBuild,
    settings: Settings,
    static_data: Option<Arc<StaticData>>,
    champion_name: String,
    map_id: i64,
    game_mode: String,
}

async fn run_import(job: ImportJob) -> ImportReport {
    let ImportJob {
        client,
        summoner_id,
        mut parts,
        resolved,
        build,
        settings,
        static_data,
        champion_name,
        map_id,
        game_mode,
    } = job;
    let mut report = ImportReport {
        champion_id: resolved.champion_id,
        champion_name: champion_name.clone(),
        role: resolved.role,
        ..ImportReport::default()
    };

    let (pages, inventory) = if parts.runes {
        match client.perk_pages().await {
            Ok(pages) => {
                let inventory = match client.perk_inventory().await {
                    Ok(inv) => Some(inv),
                    Err(e) => {
                        tracing::warn!(error = %e, "could not read rune page inventory");
                        None
                    }
                };
                (pages, inventory)
            }
            Err(e) => {
                report
                    .problems
                    .push(format!("Could not read rune pages: {e}"));
                parts.runes = false;
                (Vec::new(), None)
            }
        }
    } else {
        (Vec::new(), None)
    };

    let plan = plan_import(&PlanInput {
        champion_id: resolved.champion_id,
        champion_name: &champion_name,
        role: resolved.role,
        map_id,
        game_mode: &game_mode,
        build: &build.build,
        late_items: &build.late_items,
        settings: &settings,
        parts,
        static_data: static_data.as_deref(),
        perk_pages: &pages,
        perk_inventory: inventory.as_ref(),
    });
    report.problems.extend(plan.warnings.iter().cloned());

    if let Some(page) = &plan.rune_page {
        // Overwrite the chosen page in place. Nothing is deleted, so a page
        // the client rejects leaves the old page as it was.
        let existing = plan
            .page_to_replace
            .and_then(|id| pages.iter().find(|p| p.id == id));
        let written = match existing {
            Some(old) => {
                let updated = PerkPage {
                    name: page.name.clone(),
                    primary_style_id: page.primary_style_id,
                    sub_style_id: page.sub_style_id,
                    selected_perk_ids: page.selected_perk_ids.clone(),
                    current: true,
                    ..old.clone()
                };
                match client.update_perk_page(&updated).await {
                    Ok(()) => Ok((old.id, old.current)),
                    // The page was deleted since it was read: create one.
                    Err(e) if e.is_not_found() => client
                        .create_perk_page(page)
                        .await
                        .map(|created| (created.id, created.current)),
                    Err(e) => Err(e),
                }
            }
            None => client
                .create_perk_page(page)
                .await
                .map(|created| (created.id, created.current)),
        };
        match written {
            Ok((id, current)) => {
                report.runes = true;
                if !current
                    && id != 0
                    && let Err(e) = client.set_current_perk_page(id).await
                {
                    report
                        .problems
                        .push(format!("Could not select the rune page: {e}"));
                }
            }
            Err(e) => report
                .problems
                .push(format!("Could not write the rune page: {e}")),
        }
    }

    if let Some((d, f)) = plan.spells {
        match (u64::try_from(d), u64::try_from(f)) {
            (Ok(d), Ok(f)) => match client.set_summoner_spells(d, f).await {
                Ok(()) => report.spells = true,
                Err(e) => report
                    .problems
                    .push(format!("Could not set summoner spells: {e}")),
            },
            _ => report
                .problems
                .push("The build has invalid spell ids.".into()),
        }
    }

    if let Some(set) = plan.item_set {
        match write_item_set(&client, summoner_id, set).await {
            Ok(()) => report.items = true,
            Err(message) => report.problems.push(message),
        }
    }
    report
}

async fn write_item_set(
    client: &LcuClient,
    summoner_id: Option<u64>,
    set: rl_lcu::models::ItemSet,
) -> std::result::Result<(), String> {
    let id = match summoner_id.filter(|&id| id > 0) {
        Some(id) => id,
        None => {
            client
                .current_summoner()
                .await
                .map_err(|e| format!("Could not read the summoner for item sets: {e}"))?
                .summoner_id
        }
    };
    let existing = client
        .item_sets(id)
        .await
        .map_err(|e| format!("Could not read item sets: {e}"))?;
    let merged = merge_item_sets(&existing, set);
    client
        .put_item_sets(id, &merged)
        .await
        .map_err(|e| format!("Could not write the item set: {e}"))
}

// ---------------------------------------------------------------- summoner lookup

/// Splits `Name#TAG` at the last `#`. Both parts must be non-empty after
/// trimming.
pub(crate) fn parse_riot_id(text: &str) -> Option<(String, String)> {
    let (name, tag) = text.trim().rsplit_once('#')?;
    let (name, tag) = (name.trim(), tag.trim());
    (!name.is_empty() && !tag.is_empty()).then(|| (name.to_owned(), tag.to_owned()))
}

async fn lookup_summoner(
    api: RiotApi,
    name: String,
    tag: String,
) -> std::result::Result<ProfileView, String> {
    let platform = api.platform();
    let account = api
        .account_by_riot_id(&name, &tag)
        .await
        .map_err(|e| match e {
            rl_riot_api::Error::NotFound => format!("No player named {name}#{tag} was found."),
            e => e.to_string(),
        })?;
    let summoner = api
        .summoner_by_puuid(&account.puuid)
        .await
        .map_err(|e| match e {
            rl_riot_api::Error::NotFound => {
                format!("{name}#{tag} has no League of Legends profile on {platform}.")
            }
            e => e.to_string(),
        })?;
    let query = MatchQuery {
        count: Some(LOOKUP_MATCHES),
        ..MatchQuery::default()
    };
    let (entries, ids) = tokio::join!(
        api.league_entries_by_puuid(&account.puuid),
        api.match_ids_by_puuid(&account.puuid, query),
    );
    let mut lookup_errors = LookupErrors::default();
    let league_entries = entries.unwrap_or_else(|e| {
        tracing::warn!(error = %e, "lookup: league entries failed");
        lookup_errors.ranks = Some(e.to_string());
        Vec::new()
    });
    let ids = ids.unwrap_or_else(|e| {
        tracing::warn!(error = %e, "lookup: match ids failed");
        lookup_errors.match_list = Some(e.to_string());
        Vec::new()
    });
    let matches = futures::future::join_all(
        ids.iter()
            .take(LOOKUP_MATCHES as usize)
            .map(|id| api.match_by_id(id)),
    )
    .await
    .into_iter()
    .zip(ids)
    .filter_map(|(result, id)| match result {
        Ok(game) => Some(match_from_v5(&game)),
        Err(e) => {
            tracing::warn!(error = %e, "lookup: match failed");
            lookup_errors.matches.push((id, e.to_string()));
            None
        }
    })
    .collect();
    Ok(ProfileView {
        puuid: account.puuid.clone(),
        game_name: account.game_name.clone().unwrap_or(name),
        tag_line: account.tag_line.clone().unwrap_or(tag),
        profile_icon_id: summoner.profile_icon_id,
        level: summoner.summoner_level,
        platform: platform.to_string(),
        ranks: QueueRank::from_entries(&league_entries),
        matches,
        lp_history: Vec::new(),
        arena_god: None,
        lookup_errors,
        source: ProfileSource::RiotApi,
    })
}

/// The logged-in player's recent games with every participant: the match
/// history, then each game in full (the history lists only the player).
/// A game whose full version fails keeps the history entry.
async fn load_own_games(client: LcuClient) -> std::result::Result<Vec<MatchView>, String> {
    let history = match client.current_match_history(0, HISTORY_GAMES - 1).await {
        Ok(history) => history,
        Err(e) if e.is_not_found() => return Ok(Vec::new()),
        Err(e) => return Err(format!("Could not load match history: {e}")),
    };
    let mut entries = history.games.games;
    entries.sort_by_key(|g| std::cmp::Reverse(g.game_creation));
    let full = futures::future::join_all(entries.iter().map(|g| client.game(g.game_id))).await;
    Ok(entries
        .iter()
        .zip(full)
        .map(|(entry, full)| match full {
            Ok(game) if game.participants.len() > 1 => {
                let mut game = game;
                if game.platform_id.is_empty() {
                    game.platform_id = entry.platform_id.clone();
                }
                match_from_lcu(&game)
            }
            Ok(_) => match_from_lcu(entry),
            Err(e) => {
                tracing::debug!(error = %e, game = entry.game_id, "full game failed");
                match_from_lcu(entry)
            }
        })
        .collect())
}

/// Match details from the League client: the full game, its timeline and
/// each player's ranked stats.
async fn match_from_client(
    client: LcuClient,
    game_id: u64,
    puuid: String,
) -> std::result::Result<MatchDetailView, String> {
    let game = client
        .game(game_id)
        .await
        .map_err(|e| format!("Could not load the game: {e}"))?;
    let game = match_from_lcu(&game);
    let timeline = client.game_timeline(game_id).await;
    let ranks = futures::future::join_all(game.players.iter().filter(|p| !p.puuid.is_empty()).map(
        |p| {
            let client = client.clone();
            let puuid = p.puuid.clone();
            async move {
                let stats = client.ranked_stats(&puuid).await.ok()?;
                let solo = QueueRank::from_lcu(&stats)
                    .into_iter()
                    .find(|r| r.queue == "RANKED_SOLO_5x5")?;
                Some((puuid, solo))
            }
        },
    ))
    .await
    .into_iter()
    .flatten()
    .collect();
    let players = game.players.len();
    let (timeline, timeline_error) = match timeline {
        Ok(t) => (Some(MatchTimeline::from_lcu(&t, players)), None),
        Err(e) => (None, Some(format!("Could not load the timeline: {e}"))),
    };
    Ok(MatchDetailView {
        game,
        puuid,
        timeline,
        timeline_error,
        ranks,
    })
}

/// Match details from the Riot API: match-v5, its timeline and each
/// player's league entries.
async fn match_from_riot(
    api: RiotApi,
    match_id: String,
    puuid: String,
) -> std::result::Result<MatchDetailView, String> {
    let (game, timeline) = tokio::join!(api.match_by_id(&match_id), api.timeline_by_id(&match_id));
    let game = match_from_v5(&game.map_err(|e| format!("Could not load the game: {e}"))?);
    let ranks = futures::future::join_all(game.players.iter().filter(|p| !p.puuid.is_empty()).map(
        |p| {
            let api = api.clone();
            let puuid = p.puuid.clone();
            async move {
                let entries = api.league_entries_by_puuid(&puuid).await.ok()?;
                let solo = QueueRank::from_entries(&entries)
                    .into_iter()
                    .find(|r| r.queue == "RANKED_SOLO_5x5")?;
                Some((puuid, solo))
            }
        },
    ))
    .await
    .into_iter()
    .flatten()
    .collect();
    let players = game.players.len();
    let (timeline, timeline_error) = match timeline {
        Ok(t) => (Some(MatchTimeline::from_match_v5(&t, players)), None),
        Err(e) => (None, Some(format!("Could not load the timeline: {e}"))),
    };
    Ok(MatchDetailView {
        game,
        puuid,
        timeline,
        timeline_error,
        ranks,
    })
}

/// Writes each profile from `profiles` to `path`, or deletes the file when
/// there is none.
async fn save_last_profile(
    mut profiles: watch::Receiver<Option<Box<ProfileView>>>,
    path: std::path::PathBuf,
) {
    while profiles.changed().await.is_ok() {
        let profile = profiles.borrow_and_update().clone();
        let path = path.clone();
        let saved = tokio::task::spawn_blocking(move || {
            crate::last_profile::save(profile.as_deref(), &path)
        })
        .await;
        if let Ok(Err(e)) = saved {
            tracing::warn!(error = %e, "could not save the last profile");
        }
    }
}

/// Milliseconds since the Unix epoch.
fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}

/// Per-game averages from Blitz.gg totals.
async fn load_benchmark(
    client: BlitzClient,
    key: BenchmarkKey,
) -> std::result::Result<Option<Benchmark>, String> {
    let queue = if key.aram {
        Queue::Aram
    } else {
        Queue::RankedSolo
    };
    let role = key.role.filter(|_| !key.aram).map(blitz_role);
    let totals = client
        .champion_benchmark(key.champion_id, queue, role, key.tier.api_value())
        .await
        .map_err(|e| format!("Blitz.gg benchmarks are unavailable: {e}"))?;
    Ok(totals.filter(|t| t.games > 0 && t.seconds > 0.0).map(|t| {
        let games = t.games as f64;
        let minutes = t.seconds / 60.0;
        Benchmark {
            games: t.games,
            minutes: minutes / games,
            deaths: t.deaths / games,
            damage: t.damage_to_champions / games,
            cs_per_minute: t.minions / minutes,
            ability_uses: t.ability_uses / games,
            gold_per_minute: t.gold_earned / minutes,
            vision_score: t.vision_score / games,
            takedowns: (t.kills + t.assists) / games,
        }
    }))
}

// ---------------------------------------------------------------- actor

/// Results sent to the actor by helper tasks.
#[derive(Debug)]
enum Internal {
    Lcu(LcuEvent),
    StaticData(std::result::Result<Box<StaticData>, String>),
    Stats(std::result::Result<Arc<StatsDb>, String>),
    Overrides(Arc<Overrides>),
    Build(Box<ResolvedBuild>),
    Player {
        puuid: String,
        rank: MemberRank,
    },
    Insight {
        puuid: String,
        insight: Box<PlayerInsight>,
    },
    Meta(Queue, Arc<SelectMeta>),
    /// Synergies for an ally's champion and role with the local role.
    /// `None` when the request failed.
    Synergies(SynergyKey, Option<Vec<SynergyEntry>>),
    /// The Arena champion and trio tables from the Blitz.gg URL; a failed
    /// table is empty.
    ArenaTables(String, Arc<MetaStats>, Arc<MetaStats>),
    /// A champion's Arena page from the Blitz.gg URL; `None` when Blitz.gg
    /// had none or failed.
    ArenaPage(String, i64, Option<Arc<ArenaPage>>),
    /// One Live Client Data poll.
    Live(LivePoll),
    /// Polls have had no data for long enough that the last data is out of
    /// date.
    LiveGone,
    Hud(HudSettings),
    ScoreboardKeys(ScoreboardKeys),
    GameLocale(String),
    /// Roster of the game with this id.
    Roster(u64, std::result::Result<Arc<LiveRoster>, String>),
    CrawlerDone(std::result::Result<CrawlProgress, String>),
    OwnGames {
        /// The account the games were loaded for.
        puuid: String,
        games: std::result::Result<Vec<MatchView>, String>,
    },
    /// The logged-in player's Arena challenge.
    ArenaGod {
        /// The account the challenge was loaded for.
        puuid: String,
        arena_god: Option<ArenaGod>,
    },
    /// The wait before the next history load for `awaited_game` is over.
    RetryHistory,
    LookedUp {
        request_id: u64,
        result: std::result::Result<Box<ProfileView>, String>,
    },
}

/// An ally's champion and role, and the local player's role.
type SynergyKey = (i64, Role, Role);

struct Actor {
    settings: Settings,
    paths: Paths,
    events: Events,
    internal: mpsc::UnboundedSender<Internal>,

    lcu: Option<LcuClient>,
    summoner: Option<Summoner>,
    phase: GameflowPhase,
    map_id: i64,
    game_mode: String,
    session: Option<ChampSelectSession>,
    /// When the session's timer (phase and time left) last changed. The
    /// UI counts down from here.
    timer_received_at: Instant,
    /// The last champ select view sent to the UI, to skip unchanged ones.
    sent_champ_select: Option<ChampSelectView>,
    players: PlayerCache,
    /// PUUIDs whose rank was requested this champ select.
    looked_up: HashSet<String>,
    /// PUUIDs whose recent games and masteries were requested.
    insight_requested: HashSet<String>,
    /// Blitz.gg damage and win rate changes for the session's queue.
    select_meta: Option<(Queue, Arc<SelectMeta>)>,
    /// The queue whose meta is being fetched.
    meta_pending: Option<Queue>,
    /// Blitz.gg synergies requested this champ select, `None` while the
    /// request runs.
    synergies: HashMap<SynergyKey, Option<Vec<SynergyEntry>>>,
    /// Blitz.gg Arena champion and trio tables, once they answered.
    arena_tables: Option<(Arc<MetaStats>, Arc<MetaStats>)>,
    arena_tables_pending: bool,
    /// Blitz.gg Arena pages requested this champ select by champion key:
    /// `None` while loading, `Some(None)` when Blitz.gg had none or failed.
    arena_pages: HashMap<i64, Option<Option<Arc<ArenaPage>>>>,
    /// The local player's champion cards (ARAM Mayhem), as the client
    /// last sent them.
    pickable: Vec<i64>,
    /// Local actions already recorded as favorites.
    recorded_actions: HashSet<i64>,
    build: Option<ResolvedBuild>,
    build_pending: Option<(i64, Option<Role>)>,
    /// Bumped whenever builds must be looked up again; older results are
    /// dropped.
    build_generation: u64,
    /// The build the user clicked for a pick, keyed like
    /// [`ResolvedBuild::key`]. Imports for that pick use it in place of the
    /// looked-up build.
    chosen_build: Option<((i64, Option<Role>), SourcedBuild)>,
    deduper: ImportDeduper,
    no_build_noted: Option<i64>,
    import_lock: Arc<tokio::sync::Mutex<()>>,
    accept_task: Option<JoinHandle<()>>,

    ddragon: Option<DataDragon>,
    static_data: Option<Arc<StaticData>>,
    /// Data Dragon references for rl-blitz, built with the static data.
    blitz_refs: Option<Arc<StaticRefs>>,
    /// One Blitz.gg client per base URL, so its cache survives until the
    /// URL changes.
    blitz: Option<(String, BlitzClient)>,
    images: Option<ImageCache>,
    /// Client for the content pages, created on first use.
    content: Option<crate::content::ContentClient>,
    stats: Option<Arc<StatsDb>>,
    overrides: Arc<Overrides>,
    riot: Option<(String, Platform, RiotApi)>,
    crawler: Option<CancellationToken>,
    auto_crawl_done: bool,

    /// Only the latest search may update LP history.
    latest_lookup: Option<u64>,
    /// Recorded ranked standings by PUUID.
    lp_history: LpHistory,
    /// The logged-in summoner's ranks, from the last ranked stats.
    own_ranks: Vec<QueueRank>,
    /// The logged-in summoner's recent games, once loaded.
    own_games: Option<Vec<MatchView>>,
    /// The logged-in summoner's Arena challenge, once loaded.
    arena_god: Option<ArenaGod>,
    /// The profile saved for the next start. It also stands in for data the
    /// client has not sent or could not load. One task writes it, so two
    /// writes never overlap and only the newest waiting one is written.
    last_profile: watch::Sender<Option<Box<ProfileView>>>,
    /// The game that just ended and the history loads left until it is
    /// listed, so the after-game page can switch to its match details.
    awaited_game: Option<(u64, u32)>,
    /// The timer of the next history load for `awaited_game`; at most one
    /// runs.
    history_retry: Option<JoinHandle<()>>,

    poll_mode: watch::Sender<PollMode>,
    live: Option<Arc<AllGameData>>,
    /// Tells the loading screen from the running game.
    game_load: GameLoad,
    /// The last [`EngineEvent::GameLoading`] sent.
    game_loading: bool,
    /// The last HUD settings the UI got.
    /// HUD settings the app knows.
    hud: HudSettings,
    /// HUD settings of the last read.
    hud_read: HudSettings,
    /// Scoreboard keys the app knows.
    scoreboard_keys: ScoreboardKeys,
    /// Scoreboard keys of the last read.
    scoreboard_keys_read: ScoreboardKeys,
    /// The game's language, once the League client has told it.
    game_locale: Option<String>,
    camps: Vec<CampTimer>,
    /// Game id whose roster was requested, while in game.
    roster_game: Option<u64>,
    tasks: Vec<JoinHandle<()>>,
}

impl Actor {
    async fn run(
        settings: Settings,
        paths: Paths,
        events: Events,
        commands: async_channel::Receiver<Command>,
    ) {
        let (internal, mut internal_rx) = mpsc::unbounded_channel();
        let (connector_tx, mut connector_rx) = mpsc::unbounded_channel();
        let mut actor = Actor::new(settings, paths, events, internal);
        actor.start(connector_tx);
        loop {
            tokio::select! {
                command = commands.recv() => match command {
                    Ok(Command::Shutdown) | Err(_) => break,
                    Ok(command) => actor.handle_command(command),
                },
                Some(msg) = connector_rx.recv() => actor.handle_connector(msg),
                Some(msg) = internal_rx.recv() => actor.handle_internal(msg),
            }
        }
        actor.stop();
    }

    fn new(
        settings: Settings,
        paths: Paths,
        events: Events,
        internal: mpsc::UnboundedSender<Internal>,
    ) -> Actor {
        let (poll_mode, _) = watch::channel(PollMode::default());
        Actor {
            settings,
            paths,
            events,
            internal,
            lcu: None,
            summoner: None,
            phase: GameflowPhase::None,
            map_id: 0,
            game_mode: String::new(),
            session: None,
            timer_received_at: Instant::now(),
            sent_champ_select: None,
            players: PlayerCache::default(),
            looked_up: HashSet::new(),
            insight_requested: HashSet::new(),
            select_meta: None,
            meta_pending: None,
            synergies: HashMap::new(),
            arena_tables: None,
            arena_tables_pending: false,
            arena_pages: HashMap::new(),
            pickable: Vec::new(),
            recorded_actions: HashSet::new(),
            build: None,
            build_pending: None,
            build_generation: 0,
            chosen_build: None,
            deduper: ImportDeduper::default(),
            no_build_noted: None,
            import_lock: Arc::new(tokio::sync::Mutex::new(())),
            accept_task: None,
            ddragon: None,
            static_data: None,
            blitz_refs: None,
            blitz: None,
            images: None,
            content: None,
            stats: None,
            overrides: Arc::new(Overrides::default()),
            riot: None,
            crawler: None,
            auto_crawl_done: false,
            latest_lookup: None,
            lp_history: LpHistory::default(),
            own_ranks: Vec::new(),
            own_games: None,
            arena_god: None,
            last_profile: watch::channel(None).0,
            awaited_game: None,
            history_retry: None,
            poll_mode,
            live: None,
            game_load: GameLoad::default(),
            game_loading: false,
            hud: HudSettings::default(),
            hud_read: HudSettings::default(),
            scoreboard_keys: ScoreboardKeys::default(),
            scoreboard_keys_read: ScoreboardKeys::default(),
            game_locale: None,
            camps: Vec::new(),
            roster_game: None,
            tasks: Vec::new(),
        }
    }

    fn start(&mut self, connector_tx: mpsc::UnboundedSender<ConnectorMsg>) {
        self.events
            .send(EngineEvent::Settings(Box::new(self.settings.clone())));
        self.events
            .send(EngineEvent::Connection(ConnectionState::Disconnected));
        if let Err(e) = self.paths.create_dirs() {
            self.events.send(EngineEvent::error(format!(
                "Could not create Riftlight's folders: {e}"
            )));
        }
        self.load_last_profile();

        // One scanner for the life of the engine, so each scan only reads
        // processes that started since the last one.
        let scanner = Arc::new(std::sync::Mutex::new(ProcessScanner::new()));
        self.tasks.push(tokio::spawn(connector_loop(
            move || {
                let scanner = Arc::clone(&scanner);
                async move {
                    tokio::task::spawn_blocking(move || {
                        scanner
                            .lock()
                            .unwrap_or_else(std::sync::PoisonError::into_inner)
                            .scan()
                    })
                    .await
                    .ok()
                    .flatten()
                }
            },
            |creds| async move { LcuEvents::connect(creds).await },
            connector_tx,
            RETRY_INTERVAL,
        )));

        match LiveClient::new() {
            Ok(client) => self.tasks.push(tokio::spawn(live_poller(
                client,
                self.poll_mode.subscribe(),
                self.internal.clone(),
            ))),
            Err(e) => self.events.send(EngineEvent::error(format!(
                "Live game data is unavailable: {e}"
            ))),
        }

        self.load_static_data();
        self.open_stats();
        self.load_overrides();
        // Small file, read once at start.
        match LpHistory::load(&self.paths.lp_history_file()) {
            Ok(history) => self.lp_history = history,
            Err(e) => tracing::warn!(error = %e, "could not read the LP history, starting empty"),
        }
        if self.settings.check_for_updates {
            self.check_for_update();
        }
    }

    /// Sends the saved profile of the last account and starts the task that
    /// saves newer ones. Runs before the connector, so the saved profile
    /// never replaces the client's own answer.
    fn load_last_profile(&mut self) {
        let path = self.paths.last_profile_file();
        let account = self.settings.seen_accounts.first();
        if let Some(profile) = crate::last_profile::load(&path, account).map(Box::new) {
            self.last_profile.send_replace(Some(profile.clone()));
            self.events.send(EngineEvent::Profile(profile));
        }
        let profiles = self.last_profile.subscribe();
        self.tasks
            .push(tokio::spawn(save_last_profile(profiles, path)));
    }

    /// The saved profile, if it is the account `puuid`'s.
    fn saved_profile(&self, puuid: &str) -> Option<Box<ProfileView>> {
        self.last_profile
            .borrow()
            .as_ref()
            .filter(|p| p.puuid == puuid)
            .cloned()
    }

    /// Asks GitHub for a newer release in the background and tells the UI
    /// if there is one.
    fn check_for_update(&self) {
        let events = self.events.clone();
        self.spawn(async move {
            if let Some(release) = crate::update::check(crate::update::LATEST_RELEASE_URL).await {
                events.send(EngineEvent::UpdateAvailable(release));
            }
        });
    }

    fn stop(&mut self) {
        if let Some(cancel) = self.crawler.take() {
            cancel.cancel();
        }
        if let Some(task) = self.accept_task.take() {
            task.abort();
        }
        for task in self.tasks.drain(..) {
            task.abort();
        }
    }

    fn spawn<F>(&self, future: F)
    where
        F: Future<Output = ()> + Send + 'static,
    {
        tokio::spawn(future);
    }

    fn send_internal(tx: &mpsc::UnboundedSender<Internal>, msg: Internal) {
        let _ = tx.send(msg);
    }

    // ------------------------------------------------------------ commands

    fn handle_command(&mut self, command: Command) {
        match command {
            Command::Refresh => {
                // Load the live game roster again when the session replays.
                self.roster_game = None;
                self.replay(&[
                    uri::SUMMONER,
                    uri::RANKED,
                    uri::PHASE,
                    uri::GAMEFLOW_SESSION,
                    uri::CHAMP_SELECT,
                    uri::SUBSET_CHAMPIONS,
                ]);
                self.refresh_history();
                self.load_overrides();
            }
            Command::ImportNow => self.import_now(),
            Command::UpdateSettings(settings) => self.update_settings(*settings),
            Command::LookupSummoner {
                request_id,
                riot_id,
            } => self.lookup(request_id, &riot_id),
            Command::LoadChampionBuild {
                request_id,
                champion_id,
                role,
            } => self.load_champion_build(request_id, champion_id, role),
            Command::LoadChampionPart(request) => self.load_champion_part(request),
            Command::LoadChampionDetail(champion_id) => self.load_champion_detail(champion_id),
            Command::LoadTierList { role } => self.load_tier_list(role),
            Command::LoadMetaStats(query) => self.load_meta_stats(query),
            Command::StartCrawler => self.start_crawler(true),
            // The token stays until the crawl task reports back, so a new
            // crawl cannot start while the old one is still winding down.
            Command::StopCrawler => match &self.crawler {
                Some(cancel) => cancel.cancel(),
                None => self
                    .events
                    .send(EngineEvent::info("The crawler is not running.")),
            },
            Command::StartCampTimer(kind) => self.start_camp(kind),
            Command::ResetCampTimer(kind) => {
                self.camps.retain(|c| c.kind != kind);
                self.emit_live();
            }
            Command::SetOverlay(enabled) => {
                let mut settings = self.settings.clone();
                settings.overlay.enabled = enabled;
                self.update_settings(settings);
            }
            Command::FetchImage { kind, name } => self.fetch_image(kind, name),
            Command::ChampSelectAction {
                champion_id,
                complete,
            } => self.champ_select_action(champion_id, complete),
            Command::BenchSwap(champion_id) => self.bench_swap(champion_id),
            Command::RequestTrade(cell_id) => self.request_trade(cell_id),
            Command::SendLobbyChat(text) => self.send_lobby_chat(text),
            Command::ImportBuild { champion_id, build } => self.import_build(champion_id, *build),
            Command::LoadMatch {
                platform,
                game_id,
                puuid,
            } => self.load_match(platform, game_id, puuid),
            Command::LoadBenchmark(key) => self.load_benchmark(key),
            Command::LoadContent(request) => self.load_content(request),
            Command::InstallUpdate(file) => self.install_update(file),
            Command::Shutdown => {}
        }
    }

    /// Downloads and starts an update in the background. The app quits
    /// when it gets `Installing`.
    fn install_update(&self, file: crate::update::Download) {
        use crate::update::UpdateProgress;

        let events = self.events.clone();
        let dir = self.paths.updates_dir();
        self.spawn(async move {
            let progress = events.clone();
            let result = crate::update::download(&file, &dir, |percent| {
                progress.send(EngineEvent::UpdateProgress(UpdateProgress::Downloading(
                    percent,
                )));
            })
            .await
            .and_then(|path| crate::update::install(&path));
            let state = match result {
                Ok(()) => UpdateProgress::Installing,
                Err(e) => {
                    tracing::warn!(error = %e, "update failed");
                    UpdateProgress::Failed(e)
                }
            };
            events.send(EngineEvent::UpdateProgress(state));
        });
    }

    fn update_settings(&mut self, new: Settings) {
        let old = std::mem::replace(&mut self.settings, new);
        // Small file, rare action: saving inline keeps saves in order.
        if let Err(e) = self.settings.save(&self.paths.settings_file()) {
            self.events
                .send(EngineEvent::error(format!("Could not save settings: {e}")));
        }
        self.events
            .send(EngineEvent::Settings(Box::new(self.settings.clone())));

        // Forgetting an account also forgets its saved profile.
        let forgotten = self.last_profile.borrow().as_ref().is_some_and(|p| {
            let accounts = &self.settings.seen_accounts;
            accounts.iter().all(|a| a.puuid != p.puuid)
        });
        if forgotten {
            self.last_profile.send_replace(None);
        }
        if old.locale != self.settings.locale {
            self.load_static_data();
        }
        if old.build_source != self.settings.build_source
            || old.blitz_url() != self.settings.blitz_url()
            || old.blitz_build_tier != self.settings.blitz_build_tier
        {
            if old.build_source != self.settings.build_source
                || old.blitz_url() != self.settings.blitz_url()
            {
                // Synergies and Arena data come from Blitz.gg only; fetch
                // them again from the new URL, or drop them for another
                // source.
                self.synergies.clear();
                self.arena_tables = None;
                self.arena_tables_pending = false;
                self.arena_pages.clear();
                self.ensure_arena();
                self.emit_champ_select();
            }
            self.invalidate_build();
        }
        if !old.check_for_updates && self.settings.check_for_updates {
            self.check_for_update();
        }
        if !self.settings.auto_accept
            && let Some(task) = self.accept_task.take()
        {
            task.abort();
        }
        if old.crawler_enabled && !self.settings.crawler_enabled {
            if let Some(cancel) = &self.crawler {
                cancel.cancel();
            }
        } else if !old.crawler_enabled && self.settings.crawler_enabled {
            self.auto_crawl_done = false;
            self.maybe_auto_crawl();
        }
    }

    fn start_camp(&mut self, kind: CampKind) {
        let Some(live) = &self.live else {
            self.events
                .send(EngineEvent::info("Camp timers need a running game."));
            return;
        };
        let timer = CampTimer::start(kind, live.game_data.game_time);
        self.camps.retain(|c| c.kind != kind);
        self.camps.push(timer);
        self.emit_live();
    }

    fn load_content(&mut self, request: ContentRequest) {
        let blitz_url = self.settings.blitz_url().to_owned();
        if self
            .content
            .as_ref()
            .is_none_or(|c| c.blitz_api() != blitz_url.trim_end_matches('/'))
        {
            match crate::content::ContentClient::new(self.paths.images_dir(), &blitz_url) {
                Ok(client) => self.content = Some(client),
                Err(e) => {
                    tracing::warn!(error = %e, "content client failed");
                    self.events.send(EngineEvent::Content(
                        crate::content::ContentResponse::failed(request, e),
                    ));
                    return;
                }
            }
        }
        let Some(client) = self.content.clone() else {
            return;
        };
        let mut locale = self.settings.locale.clone();
        let game_locale = self.game_locale.clone();
        let lcu = self.lcu.clone();
        let events = self.events.clone();
        let tx = self.internal.clone();
        self.spawn(async move {
            // The cards are in the game's language, which can differ from
            // Riftlight's.
            if let ContentRequest::CardNames(_) = &request {
                if let Some(known) = game_locale {
                    locale = known;
                }
                if let Some(lcu) = lcu {
                    match lcu.region_locale().await {
                        Ok(game) if !game.locale.is_empty() => {
                            locale.clone_from(&game.locale);
                            Self::send_internal(&tx, Internal::GameLocale(game.locale));
                        }
                        Ok(_) => {}
                        Err(e) => tracing::debug!(error = %e, "the game's language is unknown"),
                    }
                }
            }
            events.send(EngineEvent::Content(client.load(request, &locale).await));
        });
    }

    /// Sends `ImageReady` for every image already on disk, so the app can
    /// draw them without asking for each one first.
    fn announce_cached_images(&self, images: ImageCache) {
        let events = self.events.clone();
        self.spawn(async move {
            match tokio::task::spawn_blocking(move || images.cached_files()).await {
                Ok(files) => {
                    tracing::debug!(count = files.len(), "images on disk");
                    for (kind, name, path) in files {
                        events.send(EngineEvent::ImageReady { kind, name, path });
                    }
                }
                Err(e) => tracing::warn!(error = %e, "listing cached images failed"),
            }
        });
    }

    fn fetch_image(&self, kind: rl_ddragon::ImageKind, name: String) {
        let Some(images) = self.images.clone() else {
            tracing::debug!(%name, "image requested before static data loaded");
            return;
        };
        let events = self.events.clone();
        self.spawn(async move {
            match images.ensure(kind, &name).await {
                Ok(path) => events.send(EngineEvent::ImageReady { kind, name, path }),
                Err(e) => tracing::debug!(%name, error = %e, "image download failed"),
            }
        });
    }

    // ------------------------------------------------------------ LCU

    fn handle_connector(&mut self, msg: ConnectorMsg) {
        match msg {
            ConnectorMsg::Connected(client) => {
                let port = client.port();
                self.lcu = Some(client);
                self.events
                    .send(EngineEvent::Connection(ConnectionState::Connected { port }));
                self.update_poll_mode();
                self.replay(&[
                    uri::SUMMONER,
                    uri::RANKED,
                    uri::PHASE,
                    uri::GAMEFLOW_SESSION,
                    uri::CHAMP_SELECT,
                    uri::SUBSET_CHAMPIONS,
                    uri::READY_CHECK,
                ]);
            }
            ConnectorMsg::Event(event) => self.handle_lcu_event(event),
            ConnectorMsg::Disconnected => {
                self.lcu = None;
                self.summoner = None;
                self.own_games = None;
                self.arena_god = None;
                self.own_ranks.clear();
                self.on_champ_select(None);
                if let Some(task) = self.accept_task.take() {
                    task.abort();
                }
                if self.phase != GameflowPhase::None {
                    self.phase = GameflowPhase::None;
                    self.events
                        .send(EngineEvent::GameflowPhase(GameflowPhase::None));
                }
                self.events
                    .send(EngineEvent::Connection(ConnectionState::Disconnected));
                self.update_poll_mode();
                self.game_load.client_gone();
                self.emit_game_loading();
            }
        }
    }

    /// Fetches the current state of `uris` and handles each like a
    /// WebSocket event (Update when it exists, Delete on 404).
    fn replay(&self, uris: &[&'static str]) {
        let Some(client) = self.lcu.clone() else {
            return;
        };
        let uris = uris.to_vec();
        let tx = self.internal.clone();
        self.spawn(async move {
            for uri in uris {
                let (kind, data) = match client.get_opt::<Value>(uri).await {
                    Ok(Some(data)) => (EventKind::Update, data),
                    Ok(None) => (EventKind::Delete, Value::Null),
                    Err(e) => {
                        tracing::debug!(%uri, error = %e, "LCU fetch failed");
                        continue;
                    }
                };
                let event = LcuEvent {
                    uri: uri.to_owned(),
                    kind,
                    data,
                };
                Self::send_internal(&tx, Internal::Lcu(event));
            }
        });
    }

    fn handle_lcu_event(&mut self, event: LcuEvent) {
        if self.lcu.is_none() {
            return;
        }
        let deleted = event.kind == EventKind::Delete;
        match event.uri.as_str() {
            uri::PHASE => {
                let phase = if deleted {
                    GameflowPhase::None
                } else {
                    match event.data_as::<GameflowPhase>() {
                        Ok(phase) => phase,
                        Err(e) => return tracing::debug!(error = %e, "bad gameflow phase"),
                    }
                };
                self.on_phase(phase);
            }
            uri::GAMEFLOW_SESSION => {
                let session = if deleted {
                    GameflowSession::default()
                } else {
                    match event.data_as::<GameflowSession>() {
                        Ok(s) => s,
                        Err(e) => return tracing::debug!(error = %e, "bad gameflow session"),
                    }
                };
                self.map_id = if session.map.id != 0 {
                    session.map.id
                } else {
                    session.game_data.queue.map_id
                };
                self.game_mode = if session.map.game_mode.is_empty() {
                    session.game_data.queue.game_mode.clone()
                } else {
                    session.map.game_mode.clone()
                };
                self.game_load
                    .game(session.game_data.game_id, Instant::now());
                self.emit_game_loading();
                self.maybe_load_roster(&session);
            }
            uri::CHAMP_SELECT => {
                if deleted {
                    self.on_champ_select(None);
                } else if self.phase != GameflowPhase::ChampSelect {
                    // A late update after champ select ended, or one that
                    // beat the phase change; entering champ select fetches
                    // the session again.
                    tracing::debug!(phase = ?self.phase, "ignoring champ select session");
                } else {
                    match event.data_as::<ChampSelectSession>() {
                        Ok(s) => self.on_champ_select(Some(s)),
                        Err(e) => tracing::debug!(error = %e, "bad champ select session"),
                    }
                }
            }
            uri::SUBSET_CHAMPIONS => {
                // A body that is not a list (such as null) means no cards.
                let ids = if deleted {
                    Vec::new()
                } else {
                    event.data_as::<Vec<i64>>().unwrap_or_else(|e| {
                        tracing::debug!(error = %e, "bad champion cards");
                        Vec::new()
                    })
                };
                if ids != self.pickable {
                    self.pickable = ids;
                    self.emit_champ_select();
                }
            }
            uri::READY_CHECK => {
                let check = if deleted {
                    None
                } else {
                    match event.data_as::<ReadyCheck>() {
                        Ok(c) => Some(c),
                        Err(e) => return tracing::debug!(error = %e, "bad ready check"),
                    }
                };
                self.on_ready_check(check);
            }
            uri::EOG if !deleted => match event.data_as::<EogStatsBlock>() {
                Ok(block) => {
                    // The finished game, for the summary's Match Details.
                    // The client also sends updates of the same block.
                    let new_game = self.awaited_game.map(|(id, _)| id) != Some(block.game_id);
                    if new_game {
                        self.stop_awaiting_game();
                        self.awaited_game = Some((block.game_id, HISTORY_RETRIES));
                    }
                    self.events.send(EngineEvent::EndOfGame(Box::new(block)));
                    if new_game {
                        self.refresh_history();
                    }
                }
                Err(e) => tracing::debug!(error = %e, "bad end of game stats"),
            },
            uri::SUMMONER if !deleted => match event.data_as::<Summoner>() {
                Ok(summoner) => self.on_summoner(summoner),
                Err(e) => tracing::debug!(error = %e, "bad summoner"),
            },
            uri::RANKED if !deleted => match event.data_as::<RankedStats>() {
                Ok(stats) => self.on_ranked(stats),
                Err(e) => tracing::debug!(error = %e, "bad ranked stats"),
            },
            _ => {}
        }
    }

    fn on_summoner(&mut self, summoner: Summoner) {
        if summoner.puuid.is_empty() {
            return;
        }
        let changed = self.summoner.as_ref().map(|s| &s.puuid) != Some(&summoner.puuid);
        if changed && self.summoner.is_some() {
            // Another account logged in: nothing of the old one is its own.
            self.own_games = None;
            self.own_ranks.clear();
            self.arena_god = None;
        }
        self.remember_account(&summoner);
        self.summoner = Some(summoner.clone());
        self.events.send(EngineEvent::Summoner(summoner));
        if changed {
            self.refresh_history();
        }
    }

    /// Adds the logged-in account to `Settings::seen_accounts` (the
    /// Account page's list) and saves when it changed.
    fn remember_account(&mut self, summoner: &Summoner) {
        let last_seen = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let mut settings = self.settings.clone();
        let account = crate::settings::SeenAccount {
            puuid: summoner.puuid.clone(),
            game_name: summoner.game_name.clone(),
            tag_line: summoner.tag_line.clone(),
            profile_icon_id: summoner.profile_icon_id,
            summoner_level: summoner.summoner_level,
            last_seen,
        };
        if settings.remember_account(account) {
            self.update_settings(settings);
        }
    }

    fn refresh_history(&self) {
        // Without a summoner there is nothing to load yet; `on_summoner`
        // loads the history when it arrives.
        let (Some(client), Some(summoner)) = (self.lcu.clone(), &self.summoner) else {
            return;
        };
        let puuid = summoner.puuid.clone();
        let tx = self.internal.clone();
        let challenges = (client.clone(), tx.clone(), puuid.clone());
        self.spawn(async move {
            let games = load_own_games(client).await;
            Self::send_internal(&tx, Internal::OwnGames { puuid, games });
        });
        self.spawn(async move {
            let (client, tx, puuid) = challenges;
            match client.challenges().await {
                Ok(all) => {
                    let arena_god = ArenaGod::from_lcu(&all);
                    Self::send_internal(&tx, Internal::ArenaGod { puuid, arena_god });
                }
                Err(e) => tracing::debug!(error = %e, "could not load the challenges"),
            }
        });
    }

    fn on_ranked(&mut self, stats: RankedStats) {
        self.own_ranks = QueueRank::from_lcu(&stats);
        self.events.send(EngineEvent::Ranked(stats));
        if let Some(puuid) = self.summoner.as_ref().map(|s| s.puuid.clone()) {
            self.record_lp(&puuid, &self.own_ranks.clone());
        }
        self.emit_profile();
    }

    /// Records a standing and saves the LP history when it changed.
    fn record_lp(&mut self, puuid: &str, ranks: &[QueueRank]) {
        if !self.lp_history.record(puuid, ranks, now_ms()) {
            return;
        }
        let history = self.lp_history.clone();
        let path = self.paths.lp_history_file();
        self.spawn(async move {
            let saved = tokio::task::spawn_blocking(move || history.save(&path)).await;
            if let Ok(Err(e)) = saved {
                tracing::warn!(error = %e, "could not save the LP history");
            }
        });
    }

    /// Sends the logged-in player's profile once summoner and games are
    /// known.
    fn emit_profile(&self) {
        let (Some(summoner), Some(games)) = (&self.summoner, &self.own_games) else {
            return;
        };
        // Ranks or a challenge that did not load must not replace good ones.
        // The client lists every queue, so no ranks means not loaded.
        let saved = self.saved_profile(&summoner.puuid);
        let ranks = match &saved {
            Some(saved) if self.own_ranks.is_empty() => saved.ranks.clone(),
            _ => self.own_ranks.clone(),
        };
        let arena_god = self
            .arena_god
            .clone()
            .or_else(|| saved.and_then(|p| p.arena_god));
        let lp_history = self.lp_history.of(&summoner.puuid);
        let mut matches = games.clone();
        assign_lp_changes(&mut matches, &lp_history);
        let platform = matches
            .first()
            .map(|m| m.platform.clone())
            .unwrap_or_default();
        let game_name = if summoner.game_name.is_empty() {
            summoner.display_name.clone()
        } else {
            summoner.game_name.clone()
        };
        let profile = Box::new(ProfileView {
            puuid: summoner.puuid.clone(),
            game_name,
            tag_line: summoner.tag_line.clone(),
            profile_icon_id: summoner.profile_icon_id,
            level: i64::try_from(summoner.summoner_level).unwrap_or(0),
            platform,
            ranks,
            matches,
            lp_history,
            arena_god,
            lookup_errors: LookupErrors::default(),
            source: ProfileSource::Client,
        });
        // No games can mean that they failed to load, so do not save that.
        if !profile.matches.is_empty() {
            self.last_profile.send_replace(Some(profile.clone()));
        }
        self.events.send(EngineEvent::Profile(profile));
    }

    fn load_match(&mut self, platform: String, game_id: u64, puuid: String) {
        let own = self.summoner.as_ref().is_some_and(|s| s.puuid == puuid);
        let client = self.lcu.clone();
        let api = self.riot_api().ok();
        let events = self.events.clone();
        self.spawn(async move {
            let match_id = format!("{platform}_{game_id}");
            let result = match (own, client, api) {
                (true, Some(client), api) => {
                    match match_from_client(client, game_id, puuid.clone()).await {
                        Ok(view) => Ok(view),
                        Err(e) => match api {
                            Some(api) => match_from_riot(api, match_id, puuid).await,
                            None => Err(e),
                        },
                    }
                }
                (_, client, Some(api)) => {
                    match match_from_riot(api, match_id, puuid.clone()).await {
                        Ok(view) => Ok(view),
                        Err(e) => match client {
                            Some(client) => match_from_client(client, game_id, puuid)
                                .await
                                .map_err(|_| e),
                            None => Err(e),
                        },
                    }
                }
                (_, Some(client), None) => match_from_client(client, game_id, puuid).await,
                (_, None, None) => Err(
                    "Match details need the League client or a Riot API key in settings."
                        .to_owned(),
                ),
            };
            events.send(EngineEvent::MatchDetail {
                game_id,
                result: result.map(Box::new),
            });
        });
    }

    fn load_benchmark(&mut self, key: BenchmarkKey) {
        let Some(client) = self.blitz_client() else {
            return self.events.send(EngineEvent::Benchmark {
                key,
                result: Err("The Blitz.gg client could not start.".to_owned()),
            });
        };
        let events = self.events.clone();
        self.spawn(async move {
            let result = load_benchmark(client, key).await;
            events.send(EngineEvent::Benchmark { key, result });
        });
    }

    fn on_phase(&mut self, phase: GameflowPhase) {
        // Also for the same phase: after a connect the client's first "None"
        // says that no game runs.
        self.game_load.phase(&phase, Instant::now());
        self.emit_game_loading();
        if phase == self.phase {
            return;
        }
        let previous = std::mem::replace(&mut self.phase, phase.clone());
        self.events.send(EngineEvent::GameflowPhase(phase.clone()));
        self.update_poll_mode();

        if phase != GameflowPhase::ChampSelect {
            self.on_champ_select(None);
        }
        if !phase_in_game(&phase) && self.roster_game.take().is_some() {
            self.events.send(EngineEvent::LiveRoster(None));
        }
        if matches!(
            phase,
            GameflowPhase::ChampSelect | GameflowPhase::GameStart | GameflowPhase::InProgress
        ) {
            // A new game: the app no longer shows the last one.
            self.stop_awaiting_game();
        }
        match phase {
            GameflowPhase::ChampSelect => self.replay(&[
                uri::GAMEFLOW_SESSION,
                uri::CHAMP_SELECT,
                uri::SUBSET_CHAMPIONS,
            ]),
            GameflowPhase::GameStart | GameflowPhase::InProgress | GameflowPhase::Reconnect => {
                self.replay(&[uri::GAMEFLOW_SESSION])
            }
            GameflowPhase::EndOfGame => self.replay(&[uri::EOG]),
            _ => {}
        }
        let after_game = |p: &GameflowPhase| {
            matches!(
                p,
                GameflowPhase::InProgress
                    | GameflowPhase::WaitingForStats
                    | GameflowPhase::PreEndOfGame
                    | GameflowPhase::EndOfGame
            )
        };
        if after_game(&previous) && !after_game(&phase) {
            self.replay(&[uri::RANKED]);
            self.refresh_history();
        }
    }

    /// After a history load: schedules another load until the history
    /// lists the game that just ended, or the retries run out.
    fn await_listed_game(&mut self) {
        let Some((game_id, left)) = self.awaited_game else {
            return;
        };
        let games = self.own_games.as_deref().unwrap_or_default();
        match history_wait(game_id, left, games, self.history_retry.is_some()) {
            HistoryWait::Done => return self.stop_awaiting_game(),
            HistoryWait::Wait => return,
            HistoryWait::Retry => {}
        }
        self.awaited_game = Some((game_id, left - 1));
        let tx = self.internal.clone();
        self.history_retry = Some(tokio::spawn(async move {
            tokio::time::sleep(HISTORY_RETRY).await;
            Self::send_internal(&tx, Internal::RetryHistory);
        }));
    }

    /// Ends the wait for the game that just ended.
    fn stop_awaiting_game(&mut self) {
        self.awaited_game = None;
        if let Some(timer) = self.history_retry.take() {
            timer.abort();
        }
    }

    fn update_poll_mode(&self) {
        let mode = PollMode {
            lcu_connected: self.lcu.is_some(),
            in_game: phase_in_game(&self.phase),
        };
        self.poll_mode.send_if_modified(|m| {
            let changed = *m != mode;
            *m = mode;
            changed
        });
    }

    // ------------------------------------------------------------ ready check

    fn on_ready_check(&mut self, check: Option<ReadyCheck>) {
        let wanted = check
            .as_ref()
            .is_some_and(|c| self.settings.auto_accept && c.awaiting_response());
        if !wanted {
            if let Some(task) = self.accept_task.take() {
                task.abort();
            }
            return;
        }
        if self.accept_task.as_ref().is_some_and(|t| !t.is_finished()) {
            return;
        }
        let Some(client) = self.lcu.clone() else {
            return;
        };
        let delay = self.settings.accept_delay();
        let events = self.events.clone();
        self.accept_task = Some(tokio::spawn(async move {
            tokio::time::sleep(delay).await;
            // The player may have answered during the delay.
            match client.ready_check().await {
                Ok(Some(check)) if check.awaiting_response() => {}
                Ok(_) => return,
                Err(e) => {
                    return tracing::debug!(error = %e, "could not re-check the ready check");
                }
            }
            match client.accept_ready_check().await {
                Ok(()) => events.send(EngineEvent::info("Match accepted.")),
                Err(e) => events.send(EngineEvent::error(format!(
                    "Could not accept the match: {e}"
                ))),
            }
        }));
    }

    // ------------------------------------------------------------ champ select

    fn on_champ_select(&mut self, session: Option<ChampSelectSession>) {
        match session {
            None => {
                if self.session.take().is_some() {
                    self.deduper.reset();
                    self.chosen_build = None;
                    self.no_build_noted = None;
                    self.build = None;
                    self.build_pending = None;
                    self.looked_up.clear();
                    self.players.ranks.clear();
                    self.insight_requested.clear();
                    self.players.insights.clear();
                    self.synergies.clear();
                    self.arena_tables = None;
                    self.arena_pages.clear();
                    self.pickable.clear();
                    self.recorded_actions.clear();
                    self.sent_champ_select = None;
                    self.events.send(EngineEvent::ChampSelect(None));
                }
            }
            Some(session) => {
                self.timer_received_at = timer_received_at(
                    self.session
                        .as_ref()
                        .map(|old| (&old.timer, self.timer_received_at)),
                    &session.timer,
                    Instant::now(),
                );
                self.session = Some(session);
                self.request_player_info();
                self.request_insights();
                self.ensure_meta();
                self.record_favorites();
                self.ensure_build();
                self.ensure_synergies();
                self.ensure_arena();
                self.emit_champ_select();
                self.maybe_auto_import();
            }
        }
    }

    fn current_pick_build(&self) -> Option<&ResolvedBuild> {
        let pick = my_pick(self.session.as_ref()?)?;
        self.build
            .as_ref()
            .filter(|b| b.key() == (pick.champion_id, pick.assigned_role))
    }

    /// Sends the champ select view, unless it equals the last one sent.
    /// The client resends the session for changes the view does not show,
    /// and every event redraws the page.
    fn emit_champ_select(&mut self) {
        let Some(session) = &self.session else {
            return;
        };
        let pick = my_pick(session);
        let resolved = self.current_pick_build();
        let mut view = ChampSelectView::new(
            session,
            &self.players,
            pick,
            resolved
                .and_then(|b| b.role)
                .or(pick.and_then(|p| p.assigned_role)),
            resolved.and_then(|b| b.build.clone()),
        );
        view.my_variants = resolved.map(|b| b.variants.clone()).unwrap_or_default();
        if let Some(role) = self.synergy_role() {
            view.synergies = synergy_allies(session, Some(role))
                .into_iter()
                .filter_map(|(champion, ally_role)| {
                    let entries = self.synergies.get(&(champion, ally_role, role))?.as_ref()?;
                    (!entries.is_empty()).then(|| SynergyList {
                        with_champion: champion,
                        entries: entries.clone(),
                    })
                })
                .collect();
        }
        if session.allow_subset_champion_picks {
            view.pickable = self.pickable.clone();
        }
        view.arena = self.arena_view(session);
        if let Some((_, meta)) = &self.select_meta {
            view.meta = Arc::clone(meta);
        }
        view.received_at = self.timer_received_at;
        if self.sent_champ_select.as_ref() == Some(&view) {
            return;
        }
        self.sent_champ_select = Some(view.clone());
        self.events
            .send(EngineEvent::ChampSelect(Some(Box::new(view))));
    }

    /// True in Arena champ select with Blitz.gg as the build source, the
    /// only source of Arena statistics.
    fn arena_wanted(&self, session: &ChampSelectSession) -> bool {
        SelectMode::from_queue(session.queue_id, session.bench_enabled) == SelectMode::Arena
            && self.settings.build_source == BuildSource::Blitz
    }

    /// Arena suggestions and the build for the view. `None` outside Arena,
    /// without Blitz.gg as the source, or while the tables load.
    fn arena_view(&self, session: &ChampSelectSession) -> Option<Arc<ArenaData>> {
        if !self.arena_wanted(session) {
            return None;
        }
        let (champions, trios) = self.arena_tables.as_ref()?;
        let page = |champion: Option<i64>| match champion.and_then(|c| self.arena_pages.get(&c)) {
            None => arena::PageState::Missing,
            Some(None) => arena::PageState::Loading,
            Some(Some(page)) => arena::PageState::Loaded(page.as_deref()),
        };
        let teammate = arena::teammate(session);
        Some(Arc::new(arena::select_data(
            champions,
            trios,
            teammate,
            page(teammate),
            page(my_pick(session).map(|p| p.champion_id).filter(|&c| c > 0)),
            self.static_data.as_deref(),
        )))
    }

    /// Fetches the Blitz.gg Arena tables once per champ select, and the
    /// Arena page of the local pick and the teammate's champion once per
    /// champion. Failures are not retried until the next champ select.
    fn ensure_arena(&mut self) {
        let Some(session) = &self.session else {
            return;
        };
        if !self.arena_wanted(session) {
            return;
        }
        let wanted: Vec<i64> = [
            my_pick(session).map(|p| p.champion_id),
            arena::teammate(session),
        ]
        .into_iter()
        .flatten()
        .filter(|&c| c > 0 && !self.arena_pages.contains_key(&c))
        .collect();
        let tables = self.arena_tables.is_none() && !self.arena_tables_pending;
        if wanted.is_empty() && !tables {
            return;
        }
        let Some(client) = self.blitz_client() else {
            // No client for this URL: answer with empty data so the view
            // shows its empty states instead of loading forever.
            if tables {
                self.arena_tables = Some(Default::default());
            }
            for champion in wanted {
                self.arena_pages.insert(champion, Some(None));
            }
            return;
        };
        let url = self.settings.blitz_url().to_owned();
        if tables {
            self.arena_tables_pending = true;
            let client = client.clone();
            let tx = self.internal.clone();
            let url = url.clone();
            self.spawn(async move {
                let table = |table| {
                    let client = client.clone();
                    async move {
                        let query = MetaQuery::new(table, Default::default(), Default::default());
                        client.meta_stats(query).await.unwrap_or_else(|e| {
                            tracing::debug!(error = %e, "Blitz.gg Arena table failed");
                            Arc::new(MetaStats::default())
                        })
                    }
                };
                let (champions, trios) =
                    futures::join!(table(MetaTable::Arena), table(MetaTable::ArenaTrios));
                Self::send_internal(&tx, Internal::ArenaTables(url, champions, trios));
            });
        }
        for champion in wanted {
            self.arena_pages.insert(champion, None);
            let client = client.clone();
            let tx = self.internal.clone();
            let url = url.clone();
            self.spawn(async move {
                let page = match client.arena_champion(champion).await {
                    Ok(page) => page.map(Arc::new),
                    Err(e) => {
                        tracing::debug!(error = %e, "Blitz.gg Arena page failed");
                        None
                    }
                };
                Self::send_internal(&tx, Internal::ArenaPage(url, champion, page));
            });
        }
    }

    /// The local role synergies are for: the assigned lane, else the
    /// build's role. `None` outside draft with Blitz.gg as the source.
    fn synergy_role(&self) -> Option<Role> {
        let session = self.session.as_ref()?;
        if SelectMode::from_queue(session.queue_id, session.bench_enabled) != SelectMode::Classic
            || self.settings.build_source != BuildSource::Blitz
        {
            return None;
        }
        my_pick(session)
            .and_then(|p| p.assigned_role)
            .or_else(|| self.current_pick_build().and_then(|b| b.role))
    }

    /// Fetches Blitz.gg synergies for each allied champion with a role,
    /// once per champion, role and local role. Failed requests are tried
    /// again on the next session update.
    fn ensure_synergies(&mut self) {
        let (Some(session), Some(my_role)) = (&self.session, self.synergy_role()) else {
            return;
        };
        let wanted: Vec<SynergyKey> = synergy_allies(session, Some(my_role))
            .into_iter()
            .map(|(champion, role)| (champion, role, my_role))
            .filter(|key| !self.synergies.contains_key(key))
            .collect();
        if wanted.is_empty() {
            return;
        }
        let Some(client) = self.blitz_client() else {
            return;
        };
        for key in wanted {
            self.synergies.insert(key, None);
            let client = client.clone();
            let tx = self.internal.clone();
            self.spawn(async move {
                let (champion, role, mine) = key;
                let entries = match client
                    .synergies(
                        champion,
                        blitz_role(role),
                        blitz_role(mine),
                        rl_blitz::RankFilter::default(),
                    )
                    .await
                {
                    Ok(rows) => Some(synergy_entries(&rows)),
                    Err(e) => {
                        tracing::debug!(error = %e, "Blitz.gg synergies failed");
                        None
                    }
                };
                Self::send_internal(&tx, Internal::Synergies(key, entries));
            });
        }
    }

    /// Fetches the solo rank of every visible player once per champ
    /// select. Hidden players are never looked up (see
    /// [`crate::planner::player_visible`]).
    fn request_player_info(&mut self) {
        let (Some(session), Some(client)) = (&self.session, &self.lcu) else {
            return;
        };
        let puuids: Vec<String> = visible_puuids(session)
            .filter(|p| !self.looked_up.contains(*p) && !self.players.ranks.contains_key(*p))
            .map(str::to_owned)
            .collect();
        for puuid in puuids {
            self.looked_up.insert(puuid.clone());
            let client = client.clone();
            let tx = self.internal.clone();
            tokio::spawn(async move {
                let rank = match client.ranked_stats(&puuid).await {
                    Ok(stats) => match RankView::solo_from_lcu(&stats) {
                        Some(rank) => MemberRank::Ranked(rank),
                        None => MemberRank::Unranked,
                    },
                    Err(e) => {
                        tracing::debug!(error = %e, "champ select rank lookup failed");
                        MemberRank::Unknown
                    }
                };
                Self::send_internal(&tx, Internal::Player { puuid, rank });
            });
        }
    }

    /// Fetches recent games (LCU match history) and champion masteries
    /// (LCU collections, else the Riot API with a key) of every visible
    /// player once per champ select.
    fn request_insights(&mut self) {
        let (Some(session), Some(client)) = (&self.session, &self.lcu) else {
            return;
        };
        let players: Vec<(String, u64)> = visible_puuids(session)
            .filter(|p| !self.insight_requested.contains(*p))
            .map(|puuid| {
                let summoner_id = session
                    .my_team
                    .iter()
                    .chain(&session.their_team)
                    .find(|p| p.puuid == puuid)
                    .map_or(0, |p| p.summoner_id);
                (puuid.to_owned(), summoner_id)
            })
            .collect();
        if players.is_empty() {
            return;
        }
        let client = client.clone();
        let riot = self.riot_api().ok();
        for (puuid, summoner_id) in players {
            self.insight_requested.insert(puuid.clone());
            let client = client.clone();
            let riot = riot.clone();
            let tx = self.internal.clone();
            tokio::spawn(async move {
                let recent = match client.match_history(&puuid, 0, 19).await {
                    Ok(history) => records_from_history(&history, &puuid),
                    Err(e) => {
                        tracing::debug!(error = %e, "champ select match history failed");
                        Vec::new()
                    }
                };
                let from_client = if summoner_id == 0 {
                    None
                } else {
                    match client.champion_masteries(summoner_id).await {
                        // An empty list falls back to the Riot API.
                        Ok(list) if !list.is_empty() => Some(
                            list.into_iter()
                                .map(|m| (m.champion_id, m.champion_level))
                                .collect(),
                        ),
                        Ok(_) => None,
                        Err(e) => {
                            tracing::debug!(error = %e, "champ select LCU masteries failed");
                            None
                        }
                    }
                };
                let masteries = match (from_client, &riot) {
                    (Some(masteries), _) => masteries,
                    (None, Some(api)) => match api.top_masteries_by_puuid(&puuid, 200).await {
                        Ok(list) => list
                            .into_iter()
                            .map(|m| (m.champion_id, i64::from(m.champion_level)))
                            .collect(),
                        Err(e) => {
                            tracing::debug!(error = %e, "champ select masteries failed");
                            Default::default()
                        }
                    },
                    (None, None) => Default::default(),
                };
                let insight = Box::new(PlayerInsight { recent, masteries });
                Self::send_internal(&tx, Internal::Insight { puuid, insight });
            });
        }
    }

    /// Fetches the Blitz.gg damage split and win rate changes for the
    /// session's queue once.
    fn ensure_meta(&mut self) {
        let queue_id = self.session.as_ref().and_then(|s| s.queue_id);
        let Some(queue) = blitz_queue(queue_id, self.map_id) else {
            return;
        };
        if self.select_meta.as_ref().is_some_and(|(q, _)| *q == queue)
            || self.meta_pending == Some(queue)
            || self.settings.build_source != BuildSource::Blitz
        {
            return;
        }
        let Some(client) = self.blitz_client() else {
            return;
        };
        self.meta_pending = Some(queue);
        let tx = self.internal.clone();
        self.spawn(async move {
            let meta = match client.champion_damage(queue).await {
                Ok(rows) => SelectMeta::from_rows(&rows),
                Err(e) => {
                    tracing::debug!(error = %e, "Blitz.gg champion meta failed");
                    SelectMeta::default()
                }
            };
            Self::send_internal(&tx, Internal::Meta(queue, Arc::new(meta)));
        });
    }

    /// Remembers the local player's completed bans and picks as favorites.
    fn record_favorites(&mut self) {
        let Some(session) = &self.session else {
            return;
        };
        let arena =
            SelectMode::from_queue(session.queue_id, session.bench_enabled) == SelectMode::Arena;
        let done = completed_actions(session, &self.recorded_actions);
        if done.is_empty() {
            return;
        }
        let mut settings = self.settings.clone();
        let mut changed = false;
        for (action_id, kind, champion_id) in done {
            self.recorded_actions.insert(action_id);
            let list = match (kind, arena) {
                (TurnKind::Ban, _) => &mut settings.champ_select.favorite_bans,
                (TurnKind::Pick, false) => &mut settings.champ_select.favorite_picks,
                (TurnKind::Pick, true) => &mut settings.champ_select.favorite_arena,
            };
            changed |= add_favorite(list, champion_id);
        }
        if changed {
            self.update_settings(settings);
        }
    }

    /// Hovers (and with `complete`, locks in) a champion in the local
    /// player's current action. Before the player's turn only a pick can
    /// be hovered, as an intent.
    fn champ_select_action(&self, champion_id: i64, complete: bool) {
        let Some(client) = self.lcu.clone() else {
            return self
                .events
                .send(EngineEvent::info("The League client is not connected."));
        };
        let Some(action) = self
            .session
            .as_ref()
            .and_then(crate::champ_select::my_action)
        else {
            return self.events.send(EngineEvent::info(
                "You have no ban or pick left in this draft.",
            ));
        };
        if !action.in_progress && action.kind == TurnKind::Ban {
            return self.events.send(EngineEvent::info(
                "Wait for your ban turn to ban a champion.",
            ));
        }
        let complete = complete && action.in_progress;
        let name = self.champion_name(champion_id);
        let events = self.events.clone();
        tokio::spawn(async move {
            // One request hovers and locks in. A hover followed by a POST to
            // `.../complete` left the champion only hovered in the client.
            let result = client
                .set_champ_select_action(action.action_id, champion_id, complete)
                .await;
            if let Err(e) = result {
                let verb = match (action.kind, complete) {
                    (TurnKind::Ban, true) => "ban",
                    (TurnKind::Pick, true) => "lock in",
                    _ => "hover",
                };
                events.send(EngineEvent::warning(format!(
                    "Could not {verb} {name}: {e}"
                )));
            }
        });
    }

    fn bench_swap(&self, champion_id: i64) {
        let Some(client) = self.lcu.clone() else {
            return;
        };
        let name = self.champion_name(champion_id);
        let events = self.events.clone();
        tokio::spawn(async move {
            if let Err(e) = client.bench_swap(champion_id).await {
                events.send(EngineEvent::warning(format!(
                    "Could not take {name} from the bench: {e}"
                )));
            }
        });
    }

    fn request_trade(&self, cell_id: i64) {
        let (Some(client), Some(session)) = (self.lcu.clone(), &self.session) else {
            return;
        };
        let Some(trade) = session
            .trades
            .iter()
            .find(|t| t.cell_id == cell_id && t.state == "AVAILABLE")
        else {
            return self
                .events
                .send(EngineEvent::info("This teammate cannot trade right now."));
        };
        let trade_id = trade.id;
        let events = self.events.clone();
        tokio::spawn(async move {
            match client.request_trade(trade_id).await {
                Ok(()) => events.send(EngineEvent::info("Trade request sent.")),
                Err(e) => events.send(EngineEvent::warning(format!(
                    "Could not request the trade: {e}"
                ))),
            }
        });
    }

    fn send_lobby_chat(&self, text: String) {
        let Some(client) = self.lcu.clone() else {
            return self
                .events
                .send(EngineEvent::info("The League client is not connected."));
        };
        let events = self.events.clone();
        tokio::spawn(async move {
            let result: rl_lcu::Result<bool> = async {
                let rooms = client.chat_conversations().await?;
                let Some(room) = rooms
                    .into_iter()
                    .find(|c| c.kind == ChatConversation::CHAMP_SELECT)
                else {
                    return Ok(false);
                };
                client.send_chat_message(&room.id, &text).await?;
                Ok(true)
            }
            .await;
            match result {
                Ok(true) => events.send(EngineEvent::info("Sent to the lobby chat.")),
                Ok(false) => {
                    events.send(EngineEvent::info("The champ select chat is not open yet."))
                }
                Err(e) => events.send(EngineEvent::warning(format!(
                    "Could not send to the lobby chat: {e}"
                ))),
            }
        });
    }

    /// Imports a build the user chose for the current pick and keeps it as
    /// the pick's build, so the import on lock-in does not replace it with
    /// the default one.
    fn import_build(&mut self, champion_id: i64, build: SourcedBuild) {
        let Some(pick) = self.session.as_ref().and_then(my_pick) else {
            return self.events.send(EngineEvent::info(
                "Pick or hover a champion in champ select to import a build.",
            ));
        };
        if pick.champion_id != champion_id {
            return self.events.send(EngineEvent::info(format!(
                "Your pick changed, so the {} build was not imported.",
                self.champion_name(champion_id)
            )));
        }
        let key = (pick.champion_id, pick.assigned_role);
        self.chosen_build = Some((key, build.clone()));
        let looked_up = self.current_pick_build().cloned();
        let auto = ImportParts::from_settings(&self.settings);
        // After lock-in, record the import so the automatic import does not
        // write it again. Before lock-in the import on lock-in writes it
        // once more, so a later "Import now" for another champion cannot
        // leave the wrong page in the client.
        if let Some(resolved) = &looked_up
            && pick.locked
            && !auto.is_empty()
        {
            self.deduper.should_import(ImportKey::new(
                champion_id,
                resolved.role,
                self.map_id,
                auto,
                &self.settings,
                &build.build,
            ));
        }
        // The lookup may still run; the role then is the assigned one.
        let mut resolved = looked_up.unwrap_or(ResolvedBuild {
            champion_id,
            assigned: pick.assigned_role,
            role: pick.assigned_role,
            build: None,
            variants: Vec::new(),
            generation: self.build_generation,
        });
        resolved.build = Some(build);
        let parts = if auto.is_empty() {
            ImportParts::ALL
        } else {
            auto
        };
        self.start_import(parts, resolved);
    }

    /// The build to import for the current pick: the looked-up one, or the
    /// build the user chose for this pick.
    fn import_target(&self) -> Option<ResolvedBuild> {
        let resolved = self.current_pick_build()?;
        Some(with_chosen(resolved, self.chosen_build.as_ref()))
    }

    fn champion_key(&self, champion_id: i64) -> Option<String> {
        self.static_data
            .as_ref()?
            .champion(champion_id)
            .map(|c| c.id.clone())
    }

    fn champion_name(&self, champion_id: i64) -> String {
        self.static_data
            .as_ref()
            .and_then(|d| d.champion(champion_id))
            .map(|c| c.name.clone())
            .unwrap_or_else(|| format!("Champion {champion_id}"))
    }

    fn static_patch(&self) -> Option<String> {
        self.static_data.as_ref().map(|d| patch_of(&d.version))
    }

    /// The Blitz.gg client for the configured base URL, created on first
    /// use and again when the URL changes.
    fn blitz_client(&mut self) -> Option<BlitzClient> {
        let url = self.settings.blitz_url().to_owned();
        if let Some((current, client)) = &self.blitz
            && *current == url
        {
            return Some(client.clone());
        }
        match BlitzClient::with_base_url(&url) {
            Ok(client) => {
                self.blitz = Some((url, client.clone()));
                Some(client)
            }
            Err(e) => {
                tracing::warn!(error = %e, "could not create the Blitz.gg client");
                None
            }
        }
    }

    /// Inputs for a build lookup with the current settings and data.
    fn build_request(&mut self, champion_id: i64, role: Option<Role>) -> BuildRequest {
        let source = self.settings.build_source;
        BuildRequest {
            champion_id,
            role,
            source,
            tier: self.settings.blitz_build_tier.build_tier(),
            blitz: (source == BuildSource::Blitz)
                .then(|| self.blitz_client())
                .flatten(),
            refs: self.blitz_refs.clone(),
            static_data: self.static_data.clone(),
            db: self.stats.clone(),
            overrides: Arc::clone(&self.overrides),
            champion_key: self.champion_key(champion_id),
            static_patch: self.static_patch(),
        }
    }

    /// Starts a build lookup for the current pick unless one is known or
    /// already running.
    fn ensure_build(&mut self) {
        let Some(pick) = self.session.as_ref().and_then(my_pick) else {
            return;
        };
        let key = (pick.champion_id, pick.assigned_role);
        if self.build.as_ref().is_some_and(|b| b.key() == key) || self.build_pending == Some(key) {
            return;
        }
        self.build_pending = Some(key);
        let queue = blitz_queue(self.session.as_ref().and_then(|s| s.queue_id), self.map_id);
        let req = self.build_request(key.0, key.1);
        let generation = self.build_generation;
        let tx = self.internal.clone();
        self.spawn(async move {
            let resolved = resolve_pick_build(req, queue, generation).await;
            Self::send_internal(&tx, Internal::Build(Box::new(resolved)));
        });
    }

    /// Forgets the current build so it is looked up again with new data.
    fn invalidate_build(&mut self) {
        self.build_generation += 1;
        self.build = None;
        self.build_pending = None;
        self.ensure_build();
    }

    fn maybe_auto_import(&mut self) {
        let parts = ImportParts::from_settings(&self.settings);
        if parts.is_empty() || self.lcu.is_none() {
            return;
        }
        let Some(pick) = self.session.as_ref().and_then(my_pick) else {
            return;
        };
        if !pick.locked {
            return;
        }
        let Some(resolved) = self.import_target() else {
            return;
        };
        let Some(build) = &resolved.build else {
            if self.no_build_noted != Some(pick.champion_id) {
                self.no_build_noted = Some(pick.champion_id);
                let hint = match self.settings.build_source {
                    BuildSource::Blitz => "Blitz.gg and local stats have none for this pick.",
                    BuildSource::LocalStats => {
                        "Add a build override or crawl matches with a Riot API key."
                    }
                    BuildSource::OverridesOnly => {
                        "Add a build override, or choose another build source in Settings."
                    }
                };
                self.events.send(EngineEvent::info(format!(
                    "No build for {} yet. {hint}",
                    self.champion_name(pick.champion_id)
                )));
            }
            return;
        };
        let key = ImportKey::new(
            pick.champion_id,
            resolved.role,
            self.map_id,
            parts,
            &self.settings,
            &build.build,
        );
        if self.deduper.should_import(key) {
            self.start_import(parts, resolved);
        }
    }

    fn import_now(&mut self) {
        let Some(pick) = self.session.as_ref().and_then(my_pick) else {
            self.events.send(EngineEvent::info(
                "Pick or hover a champion in champ select to import a build.",
            ));
            return;
        };
        match self.import_target() {
            Some(resolved) if resolved.build.is_some() => {
                self.start_import(ImportParts::ALL, resolved)
            }
            Some(_) => self.events.send(EngineEvent::info(format!(
                "No build for {} yet.",
                self.champion_name(pick.champion_id)
            ))),
            None => self.events.send(EngineEvent::info(
                "The build is still loading. Try again in a moment.",
            )),
        }
    }

    fn start_import(&self, parts: ImportParts, resolved: ResolvedBuild) {
        let (Some(client), Some(build)) = (self.lcu.clone(), resolved.build.clone()) else {
            return;
        };
        let job = ImportJob {
            client,
            summoner_id: self.summoner.as_ref().map(|s| s.summoner_id),
            parts,
            champion_name: self.champion_name(resolved.champion_id),
            resolved,
            build,
            settings: self.settings.clone(),
            static_data: self.static_data.clone(),
            map_id: self.map_id,
            game_mode: self.game_mode.clone(),
        };
        let lock = Arc::clone(&self.import_lock);
        let events = self.events.clone();
        self.spawn(async move {
            let _guard = lock.lock().await;
            let report = run_import(job).await;
            events.send(EngineEvent::ImportResult(report));
        });
    }

    // ------------------------------------------------------------ data

    fn load_static_data(&mut self) {
        let dd = match DataDragon::new(self.paths.ddragon_dir(), self.settings.locale.clone()) {
            Ok(dd) => dd,
            Err(e) => {
                return self.events.send(EngineEvent::error(format!(
                    "Could not set up game data downloads: {e}"
                )));
            }
        };
        self.ddragon = Some(dd.clone());
        let tx = self.internal.clone();
        self.spawn(async move {
            let result = async {
                let version = dd.latest_version().await?;
                dd.load(&version).await
            }
            .await
            .map(Box::new)
            .map_err(|e| e.to_string());
            Self::send_internal(&tx, Internal::StaticData(result));
        });
    }

    fn open_stats(&self) {
        let path = self.paths.stats_db();
        let tx = self.internal.clone();
        self.spawn(async move {
            let result = tokio::task::spawn_blocking(move || StatsDb::open(&path))
                .await
                .map_err(|e| e.to_string())
                .and_then(|r| r.map(Arc::new).map_err(|e| e.to_string()));
            Self::send_internal(&tx, Internal::Stats(result));
        });
    }

    fn load_overrides(&self) {
        let dir = self.paths.builds_dir();
        let tx = self.internal.clone();
        let events = self.events.clone();
        self.spawn(async move {
            match tokio::task::spawn_blocking(move || Overrides::load(&dir)).await {
                Ok(Ok(overrides)) => {
                    Self::send_internal(&tx, Internal::Overrides(Arc::new(overrides)))
                }
                Ok(Err(e)) => events.send(EngineEvent::warning(format!(
                    "Could not load build overrides: {e}"
                ))),
                Err(e) => tracing::warn!(error = %e, "override loading task failed"),
            }
        });
    }

    fn handle_internal(&mut self, msg: Internal) {
        match msg {
            Internal::Lcu(event) => self.handle_lcu_event(event),
            Internal::StaticData(Ok(data)) => {
                let data = Arc::new(*data);
                if let Some(dd) = &self.ddragon {
                    let images = dd.image_cache(self.paths.images_dir(), &data.version);
                    self.announce_cached_images(images.clone());
                    self.images = Some(images);
                }
                if let Some(db) = &self.stats {
                    db.set_item_classifier(Arc::clone(&data) as Arc<dyn ItemClassifier>);
                }
                self.blitz_refs = Some(Arc::new(static_refs(&data)));
                self.static_data = Some(Arc::clone(&data));
                self.events.send(EngineEvent::StaticDataReady(data));
                self.invalidate_build();
                self.maybe_auto_crawl();
            }
            Internal::StaticData(Err(e)) => self.events.send(EngineEvent::warning(format!(
                "Could not load game data (champions, items, runes): {e}"
            ))),
            Internal::Stats(Ok(db)) => {
                if let Some(data) = &self.static_data {
                    db.set_item_classifier(Arc::clone(data) as Arc<dyn ItemClassifier>);
                }
                self.stats = Some(db);
                self.invalidate_build();
                self.maybe_auto_crawl();
            }
            Internal::Stats(Err(e)) => self.events.send(EngineEvent::warning(format!(
                "Could not open the stats database: {e}"
            ))),
            Internal::Overrides(overrides) => {
                self.overrides = overrides;
                self.invalidate_build();
            }
            Internal::Build(resolved) => {
                if resolved.generation != self.build_generation {
                    return;
                }
                if self.build_pending == Some(resolved.key()) {
                    self.build_pending = None;
                }
                let current = self
                    .session
                    .as_ref()
                    .and_then(my_pick)
                    .map(|p| (p.champion_id, p.assigned_role));
                if current == Some(resolved.key()) {
                    self.build = Some(*resolved);
                    // The build can change the role the synergies are for.
                    self.ensure_synergies();
                    self.emit_champ_select();
                    self.maybe_auto_import();
                }
            }
            // An answer for an account that has logged out since.
            Internal::OwnGames { puuid, .. } | Internal::ArenaGod { puuid, .. }
                if self.summoner.as_ref().map(|s| &s.puuid) != Some(&puuid) => {}
            Internal::OwnGames {
                games: Ok(games), ..
            } => {
                self.own_games = Some(games);
                self.emit_profile();
                self.await_listed_game();
            }
            Internal::ArenaGod { arena_god, .. } => {
                if self.arena_god != arena_god {
                    self.arena_god = arena_god;
                    self.emit_profile();
                }
            }
            Internal::OwnGames {
                puuid,
                games: Err(e),
            } => {
                self.events.send(EngineEvent::warning(e));
                // Show the profile with the saved games, or without games
                // rather than a page that loads forever; keep the games of
                // an earlier load.
                if self.own_games.is_none() {
                    let saved = self.saved_profile(&puuid);
                    self.own_games = Some(saved.map(|p| p.matches).unwrap_or_default());
                    self.emit_profile();
                }
                // Retrying would repeat the warning.
                self.stop_awaiting_game();
            }
            Internal::RetryHistory => {
                self.history_retry = None;
                if self.awaited_game.is_some() {
                    self.refresh_history();
                }
            }
            Internal::LookedUp {
                request_id,
                mut result,
            } => {
                if self.latest_lookup == Some(request_id)
                    && let Ok(profile) = &mut result
                {
                    self.record_lp(&profile.puuid, &profile.ranks);
                    profile.lp_history = self.lp_history.of(&profile.puuid);
                    assign_lp_changes(&mut profile.matches, &profile.lp_history);
                }
                self.events
                    .send(EngineEvent::SummonerLookup { request_id, result });
            }
            // Answers for a champ select that ended are dropped: the sets
            // of requested PUUIDs are cleared with the session.
            Internal::Player { puuid, rank } => {
                if self.looked_up.contains(&puuid) {
                    self.players.ranks.insert(puuid, rank);
                    self.emit_champ_select();
                }
            }
            Internal::Insight { puuid, insight } => {
                if self.insight_requested.contains(&puuid) {
                    self.players.insights.insert(puuid, Arc::new(*insight));
                    self.emit_champ_select();
                }
            }
            Internal::Meta(queue, meta) => {
                if self.meta_pending == Some(queue) {
                    self.meta_pending = None;
                }
                self.select_meta = Some((queue, meta));
                self.emit_champ_select();
            }
            Internal::Synergies(key, entries) => match entries {
                // Dropped when champ select ended while the request ran.
                Some(entries) => {
                    if let Some(slot) = self.synergies.get_mut(&key) {
                        *slot = Some(entries);
                        self.emit_champ_select();
                    }
                }
                // Forget the request so the next session update retries.
                None => {
                    self.synergies.remove(&key);
                }
            },
            // Answers are dropped when champ select ended or the Blitz.gg
            // URL changed while the request ran.
            Internal::ArenaTables(url, champions, trios) => {
                if url != self.settings.blitz_url() {
                    return;
                }
                self.arena_tables_pending = false;
                if self.session.is_some() {
                    self.arena_tables = Some((champions, trios));
                    self.emit_champ_select();
                }
            }
            Internal::ArenaPage(url, champion, page) => {
                if url != self.settings.blitz_url() {
                    return;
                }
                if let Some(slot) = self.arena_pages.get_mut(&champion) {
                    *slot = Some(page);
                    self.emit_champ_select();
                }
            }
            Internal::Live(LivePoll::Missed(answer)) => {
                self.game_load.poll(answer);
                self.emit_game_loading();
            }
            Internal::Live(LivePoll::Data(data)) => {
                self.game_load
                    .poll(PollAnswer::Clock(data.game_data.game_time));
                self.emit_game_loading();
                self.read_game_settings();
                // A paused game returns the same data every second.
                if self.live.as_deref() == Some(&*data) {
                    return;
                }
                self.live = Some(Arc::new(*data));
                self.emit_live();
            }
            Internal::LiveGone => {
                if self.live.take().is_some() || !self.camps.is_empty() {
                    self.camps.clear();
                    self.events.send(EngineEvent::LiveGame(None));
                }
            }
            Internal::Hud(hud) => {
                // Counts from the second equal read: one read can hit the
                // file while the game writes it.
                if self.hud != hud && self.hud_read == hud {
                    self.hud = hud;
                    self.events.send(EngineEvent::Hud(hud));
                }
                self.hud_read = hud;
            }
            Internal::ScoreboardKeys(keys) => {
                // From the second equal read, like the HUD settings.
                if self.scoreboard_keys != keys && self.scoreboard_keys_read == keys {
                    self.scoreboard_keys = keys.clone();
                    self.events.send(EngineEvent::ScoreboardKeys(keys.clone()));
                }
                self.scoreboard_keys_read = keys;
            }
            Internal::GameLocale(locale) => self.game_locale = Some(locale),
            Internal::Roster(game_id, result) => {
                if self.roster_game == Some(game_id) {
                    if let Err(e) = &result {
                        tracing::debug!(error = %e, "no live game roster");
                    }
                    self.events.send(EngineEvent::LiveRoster(Some(result)));
                }
            }
            Internal::CrawlerDone(result) => {
                self.crawler = None;
                match result {
                    Ok(p) if p.state == CrawlState::Finished => {
                        self.events.send(EngineEvent::info(format!(
                            "Crawl finished: {} new matches stored.",
                            p.matches_ingested
                        )));
                        self.invalidate_build();
                    }
                    Ok(_) => {}
                    Err(e) => self
                        .events
                        .send(EngineEvent::error(format!("The crawler stopped: {e}"))),
                }
            }
        }
    }

    /// Loads the roster of the running game once per game id.
    fn maybe_load_roster(&mut self, session: &GameflowSession) {
        if !phase_in_game(&self.phase) {
            return;
        }
        let game_id = session.game_data.game_id;
        if self.roster_game == Some(game_id) {
            return;
        }
        let (team_one, team_two) = session.game_data.players();
        if game_id == 0 && team_one.is_empty() && team_two.is_empty() {
            return;
        }
        self.roster_game = Some(game_id);
        let request = RosterRequest {
            game_id,
            queue_id: session.game_data.queue.id,
            mode: LiveMode::detect(&self.game_mode, self.map_id),
            my_puuid: self
                .summoner
                .as_ref()
                .map(|s| s.puuid.clone())
                .unwrap_or_default(),
            team_one,
            team_two,
            selections: session.game_data.selections(),
            lcu: self.lcu.clone(),
            riot: self.riot_api().ok(),
            blitz: (self.settings.build_source == BuildSource::Blitz)
                .then(|| self.blitz_client())
                .flatten(),
            benchmark_tier: self
                .settings
                .overlays
                .benchmarking
                .division
                .blitz_tier()
                .to_owned(),
            static_data: self.static_data.clone(),
        };
        let tx = self.internal.clone();
        self.spawn(async move {
            let result = load_roster(request).await.map(Arc::new);
            Self::send_internal(&tx, Internal::Roster(game_id, result));
        });
    }

    /// Reads League's HUD settings and scoreboard keys. Runs with every live
    /// snapshot, because the player can change both during a game.
    fn read_game_settings(&self) {
        let Some(dir) = self.lcu.as_ref().and_then(|c| c.install_dir()) else {
            return;
        };
        let config = dir.join("Config");
        let tx = self.internal.clone();
        tokio::task::spawn_blocking(move || {
            let read = |name: &str| {
                let path = config.join(name);
                match std::fs::read(&path) {
                    Ok(bytes) => Some(String::from_utf8_lossy(&bytes).into_owned()),
                    Err(e) => {
                        tracing::debug!(path = %path.display(), error = %e, "cannot read League's settings");
                        None
                    }
                }
            };
            if let Some(text) = read("game.cfg") {
                Self::send_internal(&tx, Internal::Hud(HudSettings::parse(&text)));
            }
            if let Some(text) = read("input.ini") {
                let keys = ScoreboardKeys::parse(&text);
                Self::send_internal(&tx, Internal::ScoreboardKeys(keys));
            }
        });
    }

    /// Tells the UI when the loading screen appears or goes away.
    fn emit_game_loading(&mut self) {
        let loading = self.game_load.loading(Instant::now());
        if loading != self.game_loading {
            self.game_loading = loading;
            self.events.send(EngineEvent::GameLoading(loading));
        }
    }

    fn emit_live(&self) {
        let Some(data) = &self.live else {
            return;
        };
        let snapshot = LiveGameSnapshot {
            objectives: ObjectiveTracker::update(data),
            data: Arc::clone(data),
            camps: self.camps.clone(),
        };
        self.events.send(EngineEvent::LiveGame(Some(snapshot)));
    }

    // ------------------------------------------------------------ Riot API

    fn riot_api(&mut self) -> std::result::Result<RiotApi, String> {
        let key = self
            .settings
            .api_key()
            .ok_or_else(|| "Add a Riot API key in settings to use this feature.".to_owned())?;
        let platform = self.settings.platform;
        if let Some((k, p, api)) = &self.riot
            && *k == key
            && *p == platform
        {
            return Ok(api.clone());
        }
        let api = RiotApi::new(&key, platform).map_err(|e| e.to_string())?;
        self.riot = Some((key, platform, api.clone()));
        Ok(api)
    }

    fn lookup(&mut self, request_id: u64, text: &str) {
        self.latest_lookup = Some(request_id);
        let failed = |error| EngineEvent::SummonerLookup {
            request_id,
            result: Err(error),
        };
        let Some((name, tag)) = parse_riot_id(text) else {
            return self
                .events
                .send(failed("Enter a Riot ID like Name#TAG.".into()));
        };
        let api = match self.riot_api() {
            Ok(api) => api,
            Err(e) => return self.events.send(failed(e)),
        };
        let tx = self.internal.clone();
        self.spawn(async move {
            let result = lookup_summoner(api, name, tag).await.map(Box::new);
            Self::send_internal(&tx, Internal::LookedUp { request_id, result });
        });
    }

    fn maybe_auto_crawl(&mut self) {
        if self.auto_crawl_done
            || !self.settings.crawler_enabled
            || self.settings.api_key().is_none()
            || self.stats.is_none()
            || self.static_data.is_none()
        {
            return;
        }
        self.auto_crawl_done = true;
        self.start_crawler(false);
    }

    fn start_crawler(&mut self, manual: bool) {
        if self.crawler.is_some() {
            if manual {
                let message = if self.crawler.as_ref().is_some_and(|c| c.is_cancelled()) {
                    "The crawler is still stopping. Try again in a moment."
                } else {
                    "The crawler is already running."
                };
                self.events.send(EngineEvent::info(message));
            }
            return;
        }
        let api = match self.riot_api() {
            Ok(api) => api,
            Err(e) => {
                if manual {
                    self.events.send(EngineEvent::warning(e));
                }
                return;
            }
        };
        let Some(db) = self.stats.clone() else {
            if manual {
                self.events
                    .send(EngineEvent::warning("The stats database is not available."));
            }
            return;
        };
        let config = CrawlerConfig {
            patch: self.static_patch(),
            ..CrawlerConfig::default()
        };
        let cancel = CancellationToken::new();
        self.crawler = Some(cancel.clone());
        let (progress_tx, mut progress_rx) = watch::channel(CrawlProgress::default());
        let events = self.events.clone();
        self.spawn(async move {
            while progress_rx.changed().await.is_ok() {
                let progress = progress_rx.borrow_and_update().clone();
                events.send(EngineEvent::CrawlerProgress(progress));
            }
        });
        let tx = self.internal.clone();
        self.spawn(async move {
            let result = Crawler::new(api, db, config)
                .run(&cancel, &progress_tx)
                .await
                .map_err(|e| e.to_string());
            drop(progress_tx);
            Self::send_internal(&tx, Internal::CrawlerDone(result));
        });
    }

    // ------------------------------------------------------------ champion pages

    fn load_champion_build(&mut self, request_id: u64, champion_id: i64, role: Option<Role>) {
        let req = self.build_request(champion_id, role);
        let detail_source = match (&self.ddragon, &self.static_data, &req.champion_key) {
            (Some(dd), Some(data), Some(key)) => {
                Some((dd.clone(), data.version.clone(), key.clone()))
            }
            _ => None,
        };
        let events = self.events.clone();
        self.spawn(async move {
            let view = champion_page(req, detail_source).await;
            events.send(EngineEvent::ChampionBuild {
                request_id,
                view: Box::new(view),
            });
        });
    }

    fn load_champion_detail(&mut self, champion_id: i64) {
        let source = match (&self.ddragon, &self.static_data) {
            (Some(dd), Some(data)) => data
                .champion(champion_id)
                .map(|c| (dd.clone(), data.version.clone(), c.id.clone())),
            _ => None,
        };
        let events = self.events.clone();
        self.spawn(async move {
            let detail = match source {
                Some((dd, version, key)) => match dd.champion_detail(&version, &key).await {
                    Ok(detail) => Some(Arc::new(detail)),
                    Err(e) => {
                        tracing::warn!(error = %e, "champion detail failed");
                        None
                    }
                },
                None => None,
            };
            events.send(EngineEvent::ChampionDetail {
                champion_id,
                detail,
            });
        });
    }

    /// Loads a Blitz.gg stats table or tier list. These exist only on
    /// Blitz.gg, so the build source setting does not apply.
    fn load_meta_stats(&mut self, query: MetaQuery) {
        let query = MetaQuery::new(query.table, query.rank, query.region);
        let blitz = self.blitz_client();
        let events = self.events.clone();
        self.spawn(async move {
            let result = match blitz {
                Some(client) => client.meta_stats(query).await.map_err(blitz_reason),
                None => Err("its client could not be created".to_owned()),
            };
            if let Err(e) = &result {
                tracing::warn!(?query, error = %e, "Blitz.gg stats table unavailable");
            }
            events.send(EngineEvent::MetaStats { query, result });
        });
    }

    fn load_champion_part(&mut self, request: PartRequest) {
        let events = self.events.clone();
        if self.settings.build_source != BuildSource::Blitz {
            events.send(EngineEvent::ChampionPart {
                request,
                result: Err(
                    "This data comes from Blitz.gg. Choose Blitz.gg as the build source in \
                     Settings to see it."
                        .to_owned(),
                ),
            });
            return;
        }
        let Some(client) = self.blitz_client() else {
            events.send(EngineEvent::ChampionPart {
                request,
                result: Err("The Blitz.gg client could not be created.".to_owned()),
            });
            return;
        };
        let refs = self.blitz_refs.clone();
        let patch = self.static_patch();
        self.spawn(async move {
            let result = crate::champion_page::load_part(client, refs, patch, request).await;
            events.send(EngineEvent::ChampionPart { request, result });
        });
    }

    fn load_tier_list(&mut self, role: Role) {
        let source = self.settings.build_source;
        let blitz = (source == BuildSource::Blitz)
            .then(|| self.blitz_client())
            .flatten();
        let db = self.stats.clone();
        let static_patch = self.static_patch();
        let events = self.events.clone();
        self.spawn(async move {
            events.send(tier_list_event(role, source, blitz, db, static_patch).await);
        });
    }
}

/// The next step after a match history load while the game that just
/// ended is awaited.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HistoryWait {
    /// The history lists the game, or the retries ran out.
    Done,
    /// A retry is already scheduled.
    Wait,
    /// Schedule a retry.
    Retry,
}

/// Decides [`HistoryWait`] for `game_id` with `left` retries, the loaded
/// `games`, and whether a retry timer is running.
fn history_wait(game_id: u64, left: u32, games: &[MatchView], timer: bool) -> HistoryWait {
    if left == 0 || games.iter().any(|g| g.game_id == game_id) {
        HistoryWait::Done
    } else if timer {
        HistoryWait::Wait
    } else {
        HistoryWait::Retry
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;

    #[test]
    fn history_waits_for_the_ended_game() {
        let game = |game_id| MatchView {
            platform: String::new(),
            game_id,
            queue_id: 0,
            game_mode: String::new(),
            started_ms: 0,
            duration_secs: 0,
            players: Vec::new(),
            teams: Vec::new(),
            lp_change: None,
        };
        let older = [game(1)];
        let listed = [game(2), game(1)];
        assert_eq!(history_wait(2, 5, &older, false), HistoryWait::Retry);
        // Other loads finishing while a retry waits add no second timer.
        assert_eq!(history_wait(2, 5, &older, true), HistoryWait::Wait);
        assert_eq!(history_wait(2, 5, &listed, true), HistoryWait::Done);
        assert_eq!(history_wait(2, 0, &older, false), HistoryWait::Done);
    }
    use std::sync::Mutex;

    #[test]
    fn champ_select_countdown_restarts_only_when_the_timer_changes() {
        let timer = |phase: &str, left: i64| ChampSelectTimer {
            phase: phase.to_owned(),
            adjusted_time_left_in_phase: left,
            ..ChampSelectTimer::default()
        };
        let start = Instant::now();
        let later = start + Duration::from_secs(5);
        let picks = timer("BAN_PICK", 30_000);

        assert_eq!(timer_received_at(None, &picks, start), start);
        // Same timer, other changes (a hover, a name): keep counting.
        assert_eq!(
            timer_received_at(Some((&picks, start)), &picks.clone(), later),
            start
        );
        // New time left or a new phase: count from now.
        assert_eq!(
            timer_received_at(Some((&picks, start)), &timer("BAN_PICK", 25_000), later),
            later
        );
        assert_eq!(
            timer_received_at(Some((&picks, start)), &timer("FINALIZATION", 30_000), later),
            later
        );
    }

    #[test]
    fn a_chosen_build_replaces_the_default_for_its_pick_only() {
        let build = |tags: &[&str]| {
            let mut b = SourcedBuild::from_override(rl_stats::Build::default());
            b.name_tags = tags.iter().map(|t| (*t).to_owned()).collect();
            b
        };
        let resolved = ResolvedBuild {
            champion_id: 103,
            assigned: Some(Role::Middle),
            role: Some(Role::Middle),
            build: Some(build(&["Default"])),
            variants: Vec::new(),
            generation: 0,
        };
        let tags = |r: ResolvedBuild| r.build.map(|b| b.name_tags).unwrap_or_default();
        assert_eq!(tags(with_chosen(&resolved, None)), ["Default"]);
        let chosen = ((103, Some(Role::Middle)), build(&["Pro"]));
        assert_eq!(tags(with_chosen(&resolved, Some(&chosen))), ["Pro"]);
        // A choice for another champion or role does not apply.
        let other = ((55, Some(Role::Middle)), build(&["Pro"]));
        assert_eq!(tags(with_chosen(&resolved, Some(&other))), ["Default"]);
        let other_role = ((103, Some(Role::Top)), build(&["Pro"]));
        assert_eq!(tags(with_chosen(&resolved, Some(&other_role))), ["Default"]);
    }

    #[tokio::test]
    async fn missed_polls_keep_the_game_and_the_loading_screen_away() {
        let (tx, events) = async_channel::unbounded();
        let (internal, _internal_rx) = mpsc::unbounded_channel();
        let root = std::env::temp_dir().join(format!("rl-live-actor-{}", std::process::id()));
        let mut actor = Actor::new(
            Settings::default(),
            Paths::under(&root),
            Events(tx),
            internal,
        );
        let data = |time: f64| {
            let mut data = AllGameData::default();
            data.game_data.game_time = time;
            Internal::Live(LivePoll::Data(Box::new(data)))
        };
        let missed = || Internal::Live(LivePoll::Missed(PollAnswer::NotReady));
        // The loading and live game events since the last call: the loading
        // state, or the number of camp timers in the snapshot.
        let sent = || {
            let mut out = Vec::new();
            while let Ok(event) = events.try_recv() {
                match event {
                    EngineEvent::GameLoading(on) => out.push(format!("loading {on}")),
                    EngineEvent::LiveGame(Some(live)) => {
                        out.push(format!("camps {}", live.camps.len()))
                    }
                    EngineEvent::LiveGame(None) => out.push("gone".to_owned()),
                    _ => {}
                }
            }
            out
        };

        actor.on_phase(GameflowPhase::ChampSelect);
        actor.on_phase(GameflowPhase::InProgress);
        assert_eq!(sent(), ["loading true"]);
        actor.handle_internal(missed());
        assert!(sent().is_empty());
        actor.handle_internal(data(313.0));
        actor.start_camp(CampKind::Blue);
        assert_eq!(sent(), ["loading false", "camps 0", "camps 1"]);

        // A hiccup changes nothing.
        actor.handle_internal(missed());
        assert!(sent().is_empty());
        actor.handle_internal(data(315.0));
        assert_eq!(sent(), ["camps 1"]);

        // Data that stays away ends the snapshot, not the game.
        actor.handle_internal(Internal::LiveGone);
        assert_eq!(sent(), ["gone"]);
        actor.handle_internal(missed());
        assert!(sent().is_empty());

        actor.on_phase(GameflowPhase::EndOfGame);
        actor.on_phase(GameflowPhase::GameStart);
        assert_eq!(sent(), ["loading true"]);
    }

    #[tokio::test]
    async fn the_last_profile_survives_failed_loads_and_a_restart() {
        fn games(puuid: &str, games: std::result::Result<&[u64], &str>) -> Internal {
            Internal::OwnGames {
                puuid: puuid.to_owned(),
                games: games
                    .map(|ids| {
                        ids.iter()
                            .map(|&game_id| MatchView {
                                game_id,
                                ..MatchView::default()
                            })
                            .collect()
                    })
                    .map_err(str::to_owned),
            }
        }
        fn summoner(puuid: &str) -> Summoner {
            Summoner {
                puuid: puuid.to_owned(),
                game_name: puuid.to_owned(),
                ..Summoner::default()
            }
        }
        /// Account, ranks and game ids of the last profile sent.
        fn sent(
            events: &async_channel::Receiver<EngineEvent>,
        ) -> Option<(String, usize, Vec<u64>)> {
            let mut last = None;
            while let Ok(event) = events.try_recv() {
                if let EngineEvent::Profile(p) = event {
                    let ids = p.matches.iter().map(|m| m.game_id).collect();
                    last = Some((p.puuid.clone(), p.ranks.len(), ids));
                }
            }
            last
        }
        async fn wait_for(what: &str, done: impl Fn() -> bool) {
            for _ in 0..500 {
                if done() {
                    return;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
            panic!("timed out: {what}");
        }

        let root = std::env::temp_dir().join(format!("rl-last-actor-{}", std::process::id()));
        let paths = Paths::under(&root);
        let file = paths.last_profile_file();
        let start = |settings: Settings| {
            let (tx, events) = async_channel::unbounded();
            let (internal, _) = mpsc::unbounded_channel();
            let mut actor = Actor::new(settings, paths.clone(), Events(tx), internal);
            actor.load_last_profile();
            (actor, events)
        };
        let ranked: RankedStats = serde_json::from_value(serde_json::json!({
            "queues": [{ "queueType": "RANKED_SOLO_5x5", "tier": "GOLD", "division": "II" }]
        }))
        .unwrap();

        // The first login saves the profile.
        let (mut actor, events) = start(Settings::default());
        assert_eq!(sent(&events), None);
        actor.on_summoner(summoner("a"));
        actor.on_ranked(ranked);
        actor.handle_internal(games("a", Ok(&[1, 2])));
        assert_eq!(sent(&events), Some(("a".into(), 1, vec![1, 2])));
        wait_for("the profile is saved", || file.exists()).await;
        let settings = actor.settings.clone();
        actor.stop();

        // The next start shows it before the client runs, and keeps it when
        // the client's history and ranks do not load.
        let (mut actor, events) = start(settings);
        assert_eq!(sent(&events), Some(("a".into(), 1, vec![1, 2])));
        actor.on_summoner(summoner("a"));
        actor.handle_internal(games("a", Err("not ready")));
        assert_eq!(sent(&events), Some(("a".into(), 1, vec![1, 2])));

        // Another account gets nothing of the first one, also when an
        // answer for the first one arrives late.
        actor.on_summoner(summoner("b"));
        actor.handle_internal(games("a", Ok(&[1, 2])));
        assert_eq!(sent(&events), None);
        actor.handle_internal(games("b", Ok(&[3])));
        assert_eq!(sent(&events), Some(("b".into(), 0, vec![3])));
        let account = |name: &str| crate::settings::SeenAccount {
            puuid: name.to_owned(),
            ..Default::default()
        };
        wait_for("the other profile is saved", || {
            crate::last_profile::load(&file, Some(&account("b"))).is_some()
        })
        .await;

        // Forgetting the account deletes its file.
        let mut settings = actor.settings.clone();
        settings.seen_accounts.retain(|a| a.puuid != "b");
        actor.update_settings(settings);
        wait_for("the file is deleted", || !file.exists()).await;
        actor.stop();
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn riot_ids_parse() {
        assert_eq!(
            parse_riot_id(" Paper Comet # EUW "),
            Some(("Paper Comet".into(), "EUW".into()))
        );
        assert_eq!(
            parse_riot_id("Name#With#Hash#TAG"),
            Some(("Name#With#Hash".into(), "TAG".into()))
        );
        assert_eq!(parse_riot_id("NoTag"), None);
        assert_eq!(parse_riot_id("#TAG"), None);
        assert_eq!(parse_riot_id("Name#"), None);
    }

    // The rank and match list requests run concurrently. Route by path,
    // so the test does not depend on which request reaches the server first.
    async fn lookup_fixture(entries: &'static str, ids: &'static str) -> ProfileView {
        use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
        use tokio::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}/", listener.local_addr().unwrap());
        let server = tokio::spawn(async move {
            loop {
                let (mut socket, _) = listener.accept().await.unwrap();
                let mut lines = BufReader::new(&mut socket).lines();
                let request = lines.next_line().await.unwrap().unwrap();
                while lines
                    .next_line()
                    .await
                    .unwrap()
                    .is_some_and(|s| !s.is_empty())
                {}
                let path = request.split_whitespace().nth(1).unwrap();
                let body = if path.starts_with("/riot/account/") {
                    r#"{"puuid":"player"}"#
                } else if path.starts_with("/lol/summoner/") {
                    r#"{"summonerLevel":42}"#
                } else if path.starts_with("/lol/league/") {
                    entries
                } else if path.contains("/by-puuid/player/ids") {
                    ids
                } else if path.ends_with("/EUW1_2") {
                    r#"{"metadata":{"matchId":"EUW1_2"},"info":{"gameId":2,"gameCreation":0,
                        "gameDuration":1000,"gameStartTimestamp":0,"gameVersion":"16.1",
                        "gameMode":"CLASSIC","gameType":"MATCHED_GAME","queueId":420,
                        "mapId":11,"platformId":"EUW1","participants":[],"teams":[]}}"#
                } else {
                    ""
                };
                let status = if body.is_empty() {
                    "404 Not Found"
                } else {
                    "200 OK"
                };
                let response = format!(
                    "HTTP/1.1 {status}\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}",
                    body.len()
                );
                socket.write_all(response.as_bytes()).await.unwrap();
            }
        });
        let api = RiotApi::new("test", Platform::Euw1)
            .unwrap()
            .with_base_url(base.parse().unwrap());
        let profile = lookup_summoner(api, "Player".into(), "TAG".into())
            .await
            .unwrap();
        server.abort();
        profile
    }

    #[tokio::test]
    async fn lookup_keeps_successful_games_and_reports_rank_and_individual_failures() {
        let profile = lookup_fixture("", r#"["EUW1_3","EUW1_2","EUW1_1"]"#).await;
        assert_eq!(profile.level, 42);
        assert!(profile.lookup_errors.ranks.is_some());
        assert!(profile.lookup_errors.match_list.is_none());
        assert_eq!(profile.matches.len(), 1);
        assert_eq!(profile.matches[0].game_id, 2);
        let failed: Vec<_> = profile
            .lookup_errors
            .matches
            .iter()
            .map(|(id, _)| id.as_str())
            .collect();
        assert_eq!(failed, ["EUW1_3", "EUW1_1"]);
    }

    #[tokio::test]
    async fn lookup_distinguishes_a_failed_match_list_from_an_empty_one() {
        let profile =
            lookup_fixture(r#"[{"queueType":"RANKED_SOLO_5x5","tier":"GOLD"}]"#, "").await;
        assert_eq!(profile.ranks[0].tier, "GOLD");
        assert!(profile.lookup_errors.ranks.is_none());
        assert!(profile.lookup_errors.match_list.is_some());
        assert!(profile.lookup_errors.matches.is_empty());

        let empty = lookup_fixture("[]", "[]").await;
        assert!(empty.matches.is_empty() && empty.ranks.is_empty());
        assert_eq!(empty.lookup_errors, LookupErrors::default());
    }

    #[test]
    fn poll_intervals() {
        let idle = PollMode {
            lcu_connected: true,
            in_game: false,
        };
        let in_game = PollMode {
            lcu_connected: true,
            in_game: true,
        };
        let no_client = PollMode::default();
        assert_eq!(poll_interval(idle, false), None);
        assert_eq!(poll_interval(idle, true), Some(LIVE_POLL_INTERVAL));
        assert_eq!(poll_interval(in_game, false), Some(LIVE_POLL_INTERVAL));
        assert_eq!(poll_interval(no_client, false), Some(LIVE_PROBE_INTERVAL));
        assert_eq!(poll_interval(no_client, true), Some(LIVE_POLL_INTERVAL));
    }

    #[test]
    fn watched_uris() {
        assert!(is_watched("/lol-champ-select/v1/session"));
        assert!(is_watched("/lol-gameflow/v1/gameflow-phase"));
        assert!(is_watched(
            "/lol-lobby-team-builder/champ-select/v1/subset-champion-list"
        ));
        assert!(!is_watched("/lol-champ-select/v1/pickable-champion-ids"));
        assert!(!is_watched("/lol-champ-select/v1/session/timer"));
        assert!(!is_watched("/lol-chat/v1/me"));
    }

    fn creds(port: u16) -> Credentials {
        Credentials {
            port,
            token: "token".into(),
            pid: None,
            install_dir: None,
        }
    }

    fn event(uri: &str) -> LcuEvent {
        LcuEvent {
            uri: uri.into(),
            kind: EventKind::Update,
            data: Value::String("ChampSelect".into()),
        }
    }

    /// Scripted connector run: discovery fails twice, the first WebSocket
    /// connect fails, the second yields two events (one unwatched) and
    /// closes.
    #[tokio::test(start_paused = true)]
    async fn connector_retries_and_forwards_watched_events() {
        let discoveries = Arc::new(Mutex::new(VecDeque::from([
            None,
            None,
            Some(creds(50001)),
            Some(creds(50002)),
        ])));
        let connects = Arc::new(Mutex::new(0u32));
        let (tx, mut rx) = mpsc::unbounded_channel();

        let d = Arc::clone(&discoveries);
        let c = Arc::clone(&connects);
        let started = tokio::time::Instant::now();
        let task = tokio::spawn(connector_loop(
            move || {
                let next = d.lock().map(|mut q| q.pop_front().flatten()).ok().flatten();
                async move { next }
            },
            move |_creds: Credentials| {
                let attempt = {
                    let mut n = c.lock().expect("lock");
                    *n += 1;
                    *n
                };
                async move {
                    if attempt == 1 {
                        Err(rl_lcu::LcuError::Setup("not ready".into()))
                    } else {
                        Ok(futures::stream::iter(vec![
                            event(uri::PHASE),
                            event("/lol-chat/v1/me"),
                        ]))
                    }
                }
            },
            tx,
            RETRY_INTERVAL,
        ));

        match rx.recv().await {
            Some(ConnectorMsg::Connected(client)) => assert_eq!(client.port(), 50002),
            other => panic!("expected Connected, got {other:?}"),
        }
        // Two empty discoveries and one failed connect each wait 2 s.
        assert_eq!(started.elapsed(), RETRY_INTERVAL * 3);
        match rx.recv().await {
            Some(ConnectorMsg::Event(e)) => assert_eq!(e.uri, uri::PHASE),
            other => panic!("expected Event, got {other:?}"),
        }
        assert!(matches!(rx.recv().await, Some(ConnectorMsg::Disconnected)));

        // After the disconnect it keeps looking; the queue is empty now, so
        // nothing else arrives. Dropping the receiver ends the loop.
        tokio::time::sleep(RETRY_INTERVAL * 3).await;
        assert!(rx.try_recv().is_err());
        drop(rx);
        tokio::time::sleep(RETRY_INTERVAL * 2).await;
        assert!(task.is_finished());
    }
}
