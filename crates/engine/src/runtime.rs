//! The background runtime: a tokio runtime on its own OS thread, one actor
//! task that owns all state, and helper tasks that talk to the League
//! Client, the game, Data Dragon, the Riot API and the stats database.
//!
//! Helper tasks never touch state. They send their results to the actor
//! over an internal channel, and the actor turns them into
//! [`EngineEvent`]s. Every failure becomes [`EngineEvent::Notification`] or a
//! log line; nothing here panics on external data.

use std::collections::HashSet;
use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use futures::{Stream, StreamExt};
use rl_blitz::{BlitzClient, BuildKey, BuildTier, ChampionRoleStats, Queue, StaticRefs};
use rl_ddragon::{DataDragon, ImageCache, StaticData, patch_of};
use rl_lcu::models::{
    ChampSelectSession, EogStatsBlock, GameflowSession, PerkPage, RankedStats, ReadyCheck, Summoner,
};
use rl_lcu::{Credentials, EventKind, GameflowPhase, LcuClient, LcuEvent, LcuEvents};
use rl_live_client::{AllGameData, CampKind, CampTimer, LiveClient, ObjectiveTracker};
use rl_riot_api::{MatchQuery, Platform, RiotApi};
use rl_stats::{
    Build, CancellationToken, CrawlProgress, CrawlState, Crawler, CrawlerConfig, ItemClassifier,
    Overrides, Role, StatsDb,
};
use serde_json::Value;
use tokio::sync::{mpsc, watch};
use tokio::task::JoinHandle;

use crate::builds::{
    BuildOrigin, SourcedBuild, blitz_queue, blitz_role, blitz_roles, blitz_tier_list, first_build,
    source_order, static_refs, stats_role,
};
use crate::error::{Error, Result};
use crate::events::{
    ChampSelectView, ChampionBuildView, Command, ConnectionState, EngineEvent, ImportReport,
    LiveGameSnapshot, PlayerCache, RankView, SummonerProfile, riot_id,
};
use crate::paths::Paths;
use crate::planner::{
    ImportDeduper, ImportKey, ImportParts, PlanInput, merge_item_sets, my_pick, plan_import,
    resolve_role, validate_rune_page,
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
pub const LOOKUP_MATCHES: u32 = 10;

/// Mastery entries loaded for a summoner lookup.
pub const LOOKUP_MASTERIES: u32 = 10;

/// Games shown in the local match history.
const HISTORY_GAMES: u32 = 20;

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

    /// Every resource above.
    pub const WATCHED: [&str; 7] = [
        PHASE,
        GAMEFLOW_SESSION,
        CHAMP_SELECT,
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

fn phase_in_game(phase: &GameflowPhase) -> bool {
    matches!(
        phase,
        GameflowPhase::GameStart | GameflowPhase::InProgress | GameflowPhase::Reconnect
    )
}

async fn live_poller(
    client: LiveClient,
    mut mode: watch::Receiver<PollMode>,
    tx: mpsc::UnboundedSender<Internal>,
) {
    let mut had_data = false;
    loop {
        let current = *mode.borrow_and_update();
        let Some(interval) = poll_interval(current, had_data) else {
            if mode.changed().await.is_err() {
                return;
            }
            continue;
        };
        let snapshot = match client.all_game_data().await {
            Ok(data) => data,
            Err(e) => {
                tracing::debug!(error = %e, "live client poll failed");
                None
            }
        };
        let has_data = snapshot.is_some();
        if (has_data || had_data) && tx.send(Internal::Live(snapshot.map(Box::new))).is_err() {
            return;
        }
        had_data = has_data;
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
    /// [`Actor::build_generation`] when the lookup started. Results from
    /// before a settings or data change are dropped.
    pub generation: u64,
}

impl ResolvedBuild {
    fn key(&self) -> (i64, Option<Role>) {
        (self.champion_id, self.assigned)
    }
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
        variants: Vec<rl_blitz::BlitzBuild>,
    ) -> std::result::Result<Vec<SourcedBuild>, String> {
        let total = variants.len();
        let valid: Vec<SourcedBuild> = variants
            .iter()
            .map(SourcedBuild::from_blitz)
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
    ResolvedBuild {
        champion_id: req.champion_id,
        assigned: req.role,
        role,
        build,
        generation,
    }
}

/// The first valid Blitz.gg variant for a champ select pick. Without an
/// assigned role the champion's most popular role is used; queues without
/// roles (ARAM, URF) ignore it.
async fn blitz_pick_build(
    req: &BuildRequest,
    queue: Option<Queue>,
) -> std::result::Result<Option<(Option<Role>, SourcedBuild)>, String> {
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
        .build_variants(key, &refs)
        .await
        .map_err(blitz_reason)?;
    let first = req.valid_variants(variants)?.into_iter().next();
    Ok(first.map(|b| (role.map(stats_role), b)))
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
    let rows = client
        .champion_role_stats(req.champion_id, Queue::RankedSolo)
        .await
        .map_err(blitz_reason)?;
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
    let (variants, note) = match (role, &req.refs) {
        (None, _) => (
            Vec::new(),
            Some("Blitz.gg has no data for this champion.".to_owned()),
        ),
        (Some(_), None) => (Vec::new(), Some("Game data is still loading.".to_owned())),
        (Some(role), Some(refs)) => {
            let key = BuildKey::new(req.champion_id, Some(role), Queue::RankedSolo, req.tier);
            match client.build_variants(key, refs).await {
                Ok(variants) => match req.valid_variants(variants) {
                    Ok(v) if v.is_empty() => {
                        (v, Some("Blitz.gg has no build for this role.".to_owned()))
                    }
                    Ok(v) => (v, None),
                    Err(e) => (Vec::new(), Some(format!("Blitz.gg build skipped: {e}."))),
                },
                Err(e) => (
                    Vec::new(),
                    Some(format!("Blitz.gg build unavailable: {}.", blitz_reason(e))),
                ),
            }
        }
    };
    Ok(BlitzChampion {
        role: role.map(stats_role),
        roles,
        stats,
        variants,
        note,
    })
}

/// The Champions page view: Blitz.gg stats and builds when that is the
/// source, local stats otherwise or as fallback, and an override build
/// above all.
async fn champion_page(
    req: BuildRequest,
    detail_source: Option<(DataDragon, String, String)>,
) -> ChampionBuildView {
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

    view.detail = match detail_source {
        Some((dd, version, key)) => match dd.champion_detail(&version, &key).await {
            Ok(detail) => Some(Arc::new(detail)),
            Err(e) => {
                tracing::warn!(error = %e, "champion detail failed");
                None
            }
        },
        None => None,
    };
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
) -> std::result::Result<SummonerProfile, String> {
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
    let (entries, ids, masteries) = tokio::join!(
        api.league_entries_by_puuid(&account.puuid),
        api.match_ids_by_puuid(&account.puuid, query),
        api.top_masteries_by_puuid(&account.puuid, LOOKUP_MASTERIES),
    );
    let league_entries = entries.unwrap_or_else(|e| {
        tracing::warn!(error = %e, "lookup: league entries failed");
        Vec::new()
    });
    let masteries = masteries.unwrap_or_else(|e| {
        tracing::warn!(error = %e, "lookup: masteries failed");
        Vec::new()
    });
    let ids = ids.unwrap_or_else(|e| {
        tracing::warn!(error = %e, "lookup: match ids failed");
        Vec::new()
    });
    let matches = futures::future::join_all(
        ids.iter()
            .take(LOOKUP_MATCHES as usize)
            .map(|id| api.match_by_id(id)),
    )
    .await
    .into_iter()
    .filter_map(|r| {
        r.map_err(|e| tracing::warn!(error = %e, "lookup: match failed"))
            .ok()
    })
    .collect();
    Ok(SummonerProfile {
        account,
        summoner,
        league_entries,
        matches,
        masteries,
    })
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
        name: Option<String>,
        rank: Option<Option<RankView>>,
    },
    Live(Option<Box<AllGameData>>),
    CrawlerDone(std::result::Result<CrawlProgress, String>),
}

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
    players: PlayerCache,
    looked_up: HashSet<String>,
    build: Option<ResolvedBuild>,
    build_pending: Option<(i64, Option<Role>)>,
    /// Bumped whenever builds must be looked up again; older results are
    /// dropped.
    build_generation: u64,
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
    stats: Option<Arc<StatsDb>>,
    overrides: Arc<Overrides>,
    riot: Option<(String, Platform, RiotApi)>,
    crawler: Option<CancellationToken>,
    auto_crawl_done: bool,

    poll_mode: watch::Sender<PollMode>,
    live: Option<Arc<AllGameData>>,
    camps: Vec<CampTimer>,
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
        let (poll_mode, _) = watch::channel(PollMode::default());
        let mut actor = Actor {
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
            players: PlayerCache::default(),
            looked_up: HashSet::new(),
            build: None,
            build_pending: None,
            build_generation: 0,
            deduper: ImportDeduper::default(),
            no_build_noted: None,
            import_lock: Arc::new(tokio::sync::Mutex::new(())),
            accept_task: None,
            ddragon: None,
            static_data: None,
            blitz_refs: None,
            blitz: None,
            images: None,
            stats: None,
            overrides: Arc::new(Overrides::default()),
            riot: None,
            crawler: None,
            auto_crawl_done: false,
            poll_mode,
            live: None,
            camps: Vec::new(),
            tasks: Vec::new(),
        };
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

        self.tasks.push(tokio::spawn(connector_loop(
            || async {
                tokio::task::spawn_blocking(rl_lcu::discover)
                    .await
                    .ok()
                    .flatten()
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
                self.replay(&[
                    uri::SUMMONER,
                    uri::RANKED,
                    uri::PHASE,
                    uri::GAMEFLOW_SESSION,
                    uri::CHAMP_SELECT,
                ]);
                self.refresh_history();
                self.load_overrides();
            }
            Command::ImportNow => self.import_now(),
            Command::UpdateSettings(settings) => self.update_settings(*settings),
            Command::LookupSummoner { riot_id } => self.lookup(&riot_id),
            Command::LoadChampionBuild { champion_id, role } => {
                self.load_champion_build(champion_id, role)
            }
            Command::LoadTierList { role } => self.load_tier_list(role),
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
            Command::Shutdown => {}
        }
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

        if old.locale != self.settings.locale {
            self.load_static_data();
        }
        if old.build_source != self.settings.build_source
            || old.blitz_url() != self.settings.blitz_url()
            || old.blitz_build_tier != self.settings.blitz_build_tier
        {
            self.invalidate_build();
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
                    uri::READY_CHECK,
                ]);
            }
            ConnectorMsg::Event(event) => self.handle_lcu_event(event),
            ConnectorMsg::Disconnected => {
                self.lcu = None;
                self.summoner = None;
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
                    session.game_data.queue.game_mode
                } else {
                    session.map.game_mode
                };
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
                Ok(block) => self.events.send(EngineEvent::EndOfGame(Box::new(block))),
                Err(e) => tracing::debug!(error = %e, "bad end of game stats"),
            },
            uri::SUMMONER if !deleted => match event.data_as::<Summoner>() {
                Ok(summoner) => self.on_summoner(summoner),
                Err(e) => tracing::debug!(error = %e, "bad summoner"),
            },
            uri::RANKED if !deleted => match event.data_as::<RankedStats>() {
                Ok(stats) => self.events.send(EngineEvent::Ranked(stats)),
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
        self.summoner = Some(summoner.clone());
        self.events.send(EngineEvent::Summoner(summoner));
        if changed {
            self.refresh_history();
        }
    }

    fn refresh_history(&self) {
        let Some(client) = self.lcu.clone() else {
            return;
        };
        let events = self.events.clone();
        self.spawn(async move {
            match client.current_match_history(0, HISTORY_GAMES - 1).await {
                Ok(history) => events.send(EngineEvent::MatchHistory(history)),
                Err(e) if e.is_not_found() => {}
                Err(e) => events.send(EngineEvent::warning(format!(
                    "Could not load match history: {e}"
                ))),
            }
        });
    }

    fn on_phase(&mut self, phase: GameflowPhase) {
        if phase == self.phase {
            return;
        }
        let previous = std::mem::replace(&mut self.phase, phase.clone());
        self.events.send(EngineEvent::GameflowPhase(phase.clone()));
        self.update_poll_mode();

        if phase != GameflowPhase::ChampSelect {
            self.on_champ_select(None);
        }
        match phase {
            GameflowPhase::ChampSelect => self.replay(&[uri::GAMEFLOW_SESSION, uri::CHAMP_SELECT]),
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
                    self.no_build_noted = None;
                    self.build = None;
                    self.build_pending = None;
                    self.looked_up.clear();
                    self.players.ranks.clear();
                    self.events.send(EngineEvent::ChampSelect(None));
                }
            }
            Some(session) => {
                self.session = Some(session);
                self.request_player_info();
                self.ensure_build();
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

    fn emit_champ_select(&self) {
        let Some(session) = &self.session else {
            return;
        };
        let pick = my_pick(session);
        let resolved = self.current_pick_build();
        let view = ChampSelectView::new(
            session,
            &self.players,
            pick,
            resolved
                .and_then(|b| b.role)
                .or(pick.and_then(|p| p.assigned_role)),
            resolved.and_then(|b| b.build.clone()),
        );
        self.events
            .send(EngineEvent::ChampSelect(Some(Box::new(view))));
    }

    fn request_player_info(&mut self) {
        let (Some(session), Some(client)) = (&self.session, &self.lcu) else {
            return;
        };
        for player in session.my_team.iter().chain(&session.their_team) {
            let puuid = &player.puuid;
            if puuid.is_empty() || self.looked_up.contains(puuid) {
                continue;
            }
            let need_name = riot_id(&player.game_name, &player.tag_line).is_none()
                && !self.players.names.contains_key(puuid);
            let need_rank = !self.players.ranks.contains_key(puuid);
            if !need_name && !need_rank {
                continue;
            }
            self.looked_up.insert(puuid.clone());
            let client = client.clone();
            let tx = self.internal.clone();
            let puuid = puuid.clone();
            tokio::spawn(async move {
                let name = if need_name {
                    match client.summoner_by_puuid(&puuid).await {
                        Ok(s) => riot_id(&s.game_name, &s.tag_line)
                            .or_else(|| (!s.display_name.is_empty()).then_some(s.display_name)),
                        Err(e) => {
                            tracing::debug!(error = %e, "champ select name lookup failed");
                            None
                        }
                    }
                } else {
                    None
                };
                let rank = if need_rank {
                    match client.ranked_stats(&puuid).await {
                        Ok(stats) => Some(RankView::solo_from_lcu(&stats)),
                        Err(e) => {
                            tracing::debug!(error = %e, "champ select rank lookup failed");
                            None
                        }
                    }
                } else {
                    None
                };
                Self::send_internal(&tx, Internal::Player { puuid, name, rank });
            });
        }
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
        let Some(resolved) = self.current_pick_build().cloned() else {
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
        match self.current_pick_build().cloned() {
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
                    self.images = Some(dd.image_cache(self.paths.images_dir(), &data.version));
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
                    self.emit_champ_select();
                    self.maybe_auto_import();
                }
            }
            Internal::Player { puuid, name, rank } => {
                if let Some(name) = name {
                    self.players.names.insert(puuid.clone(), name);
                }
                if let Some(rank) = rank {
                    self.players.ranks.insert(puuid, rank);
                }
                self.emit_champ_select();
            }
            Internal::Live(Some(data)) => {
                self.live = Some(Arc::new(*data));
                self.emit_live();
            }
            Internal::Live(None) => {
                if self.live.take().is_some() || !self.camps.is_empty() {
                    self.camps.clear();
                    self.events.send(EngineEvent::LiveGame(None));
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

    fn lookup(&mut self, text: &str) {
        let Some((name, tag)) = parse_riot_id(text) else {
            return self.events.send(EngineEvent::SummonerLookup(Err(
                "Enter a Riot ID like Name#TAG.".into(),
            )));
        };
        let api = match self.riot_api() {
            Ok(api) => api,
            Err(e) => return self.events.send(EngineEvent::SummonerLookup(Err(e))),
        };
        let events = self.events.clone();
        self.spawn(async move {
            let result = lookup_summoner(api, name, tag).await.map(Box::new);
            events.send(EngineEvent::SummonerLookup(result));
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

    fn load_champion_build(&mut self, champion_id: i64, role: Option<Role>) {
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
            events.send(EngineEvent::ChampionBuild(Box::new(view)));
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;
    use std::sync::Mutex;

    #[test]
    fn riot_ids_parse() {
        assert_eq!(
            parse_riot_id(" Faker # KR1 "),
            Some(("Faker".into(), "KR1".into()))
        );
        assert_eq!(
            parse_riot_id("Name#With#Hash#TAG"),
            Some(("Name#With#Hash".into(), "TAG".into()))
        );
        assert_eq!(parse_riot_id("NoTag"), None);
        assert_eq!(parse_riot_id("#TAG"), None);
        assert_eq!(parse_riot_id("Name#"), None);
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
    fn in_game_phases() {
        assert!(phase_in_game(&GameflowPhase::InProgress));
        assert!(phase_in_game(&GameflowPhase::Reconnect));
        assert!(phase_in_game(&GameflowPhase::GameStart));
        assert!(!phase_in_game(&GameflowPhase::ChampSelect));
        assert!(!phase_in_game(&GameflowPhase::EndOfGame));
    }

    #[test]
    fn watched_uris() {
        assert!(is_watched("/lol-champ-select/v1/session"));
        assert!(is_watched("/lol-gameflow/v1/gameflow-phase"));
        assert!(!is_watched("/lol-champ-select/v1/session/timer"));
        assert!(!is_watched("/lol-chat/v1/me"));
    }

    fn creds(port: u16) -> Credentials {
        Credentials {
            port,
            token: "token".into(),
            pid: None,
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
