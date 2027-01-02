//! The app's single source of UI data and the bridge that feeds it.
//!
//! [`AppState`] is one gpui entity holding everything the engine reported,
//! plus navigation and the toast queue. [`EngineBridge::spawn`] starts a
//! gpui task that awaits [`EngineEvent`]s and calls [`AppState::apply`] for
//! each, and a one-second ticker for toast expiry. Views
//! read the state and send [`Command`]s through [`Commands`].

use std::cell::RefCell;
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{App, Context, Entity, EventEmitter, Pixels, Point, ScrollHandle, point, px};
use rl_engine::blitz::{MetaQuery, MetaStats, RankFilter, StatsRegion};
use rl_engine::ddragon::{ChampionDetail, ImageKind, StaticData};
use rl_engine::lcu::GameflowPhase;
use rl_engine::lcu::models::{EogStatsBlock, RankedStats, Summoner};
use rl_engine::profile::{Benchmark, BenchmarkKey, MatchDetailView, MatchView, ProfileView};
use rl_engine::riot_api::Platform;
use rl_engine::settings::SeenAccount;
use rl_engine::stats::{CrawlProgress, Role, TierEntry};
use rl_engine::update::UpdateProgress;
use rl_engine::{
    ChampSelectView, ChampionBuildView, ChampionPart, Command, ConnectionState, Counters,
    EngineEvent, ImportReport, LiveGameSnapshot, LiveRoster, Notification, NotificationLevel,
    PartRequest, RankView, Settings,
};

use crate::views::{ChampionTab, GameMode, Modal, Page};

/// How long a toast stays on screen.
pub const TOAST_LIFETIME: Duration = Duration::from_secs(6);

/// At most this many toasts are kept; older ones are dropped.
const MAX_TOASTS: usize = 5;

/// Most events applied in one state update. Bursts (for example the replay
/// after connecting) then cost one re-render instead of one per event.
const MAX_EVENTS_PER_UPDATE: usize = 64;

/// Cloneable handle for sending commands to the engine.
#[derive(Debug, Clone)]
pub struct Commands(async_channel::Sender<Command>);

impl Commands {
    /// Wraps the engine's command sender.
    pub fn new(sender: async_channel::Sender<Command>) -> Self {
        Commands(sender)
    }

    /// Sends a command. The channel is unbounded, so this never blocks; it
    /// only fails when the engine has stopped, which is logged.
    pub fn send(&self, command: Command) {
        self.sent(command);
    }

    /// Like [`Commands::send`], but returns `false` when the engine is not
    /// running and the command was dropped.
    pub fn sent(&self, command: Command) -> bool {
        match self.0.try_send(command) {
            Ok(()) => true,
            Err(e) => {
                tracing::warn!(command = ?e.into_inner(), "engine is not running, command dropped");
                false
            }
        }
    }
}

/// A message shown in the toast stack.
#[derive(Debug, Clone)]
pub struct Toast {
    /// Unique id, for dismissing and element ids.
    pub id: u64,
    /// Severity.
    pub level: NotificationLevel,
    /// Text.
    pub message: String,
    /// When it was added; it expires [`TOAST_LIFETIME`] later.
    pub created: Instant,
}

/// Most entries kept in the recent profile and champion lists.
const MAX_RECENT: usize = 8;

/// Champion build answers kept for reopening a champion.
const MAX_RECENT_BUILDS: usize = 16;

/// A champion and the role its build is for.
type BuildKey = (i64, Option<Role>);

/// A player found by a lookup.
#[derive(Debug, Clone, PartialEq)]
pub struct RecentProfile {
    /// `Name#TAG`.
    pub riot_id: String,
    /// Platform the lookup used.
    pub platform: Platform,
    /// Profile icon.
    pub profile_icon_id: i64,
}

/// State of the Riot ID lookup on the search page.
#[derive(Debug, Clone, Default)]
pub enum LookupState {
    /// Nothing searched yet.
    #[default]
    Idle,
    /// Only this request may replace the displayed search. `stale` is the
    /// player's profile from an earlier lookup this session, shown until the
    /// answer arrives.
    Loading {
        request_id: u64,
        platform: Platform,
        stale: Option<Box<ProfileView>>,
    },
    /// The player was found on the platform.
    Found(Box<ProfileView>),
    /// The lookup failed; holds the error text.
    Failed(String),
}

/// Champion page selection and its data.
#[derive(Debug, Clone, Default)]
pub struct ChampionState {
    /// Champion key and role last requested, `None` before the first.
    pub selected: Option<(i64, Option<Role>)>,
    /// The only request that can supply this build.
    pending: Option<u64>,
    /// Data for the selected champion, once loaded.
    pub build: Option<Box<ChampionBuildView>>,
}

impl ChampionState {
    /// True between the request and the engine's answer.
    pub fn loading(&self) -> bool {
        self.pending.is_some()
    }
}

/// One part of a champion page (stats, builds, matchups, ...), as loaded.
#[derive(Debug, Clone)]
pub enum PartState {
    /// Requested, no answer yet.
    Loading,
    /// The engine's answer and when it arrived.
    Ready(Arc<ChampionPart>, Instant),
    /// Why the part could not be loaded.
    Failed(String),
}

/// The match shown on the match details page.
#[derive(Debug, Clone, Default)]
pub struct MatchState {
    /// The game as the profile listed it (shown while details load).
    pub game: Option<MatchView>,
    /// PUUID of the player the page is about.
    pub puuid: String,
    /// True between the request and the answer.
    pub loading: bool,
    /// Details once loaded, or why they failed.
    pub detail: Option<Result<Box<MatchDetailView>, String>>,
}

impl MatchState {
    /// The full game: the loaded details, else the listed one.
    pub fn game(&self) -> Option<&MatchView> {
        match &self.detail {
            Some(Ok(d)) => Some(&d.game),
            _ => self.game.as_ref(),
        }
    }

    /// The loaded details.
    pub fn view(&self) -> Option<&MatchDetailView> {
        match &self.detail {
            Some(Ok(d)) => Some(d),
            _ => None,
        }
    }
}

/// A benchmark request and its answer.
#[derive(Debug, Clone)]
pub enum BenchmarkState {
    /// Waiting for the engine.
    Loading,
    /// Averages, or `None` when Blitz.gg has no games.
    Ready(Option<Benchmark>),
    /// Why it failed.
    Failed(String),
}

/// One role's tier list.
#[derive(Debug, Clone)]
pub struct TierList {
    /// Patch of the statistics, `None` when no stats exist.
    pub patch: Option<String>,
    /// Entries, best first.
    pub entries: Vec<TierEntry>,
    /// Strong and weak matchups by champion key (Blitz.gg only).
    pub counters: HashMap<i64, Counters>,
    /// Why Blitz.gg was not used, when it was the chosen source.
    pub note: Option<String>,
}

/// A Blitz.gg stats table or tier list as loaded.
#[derive(Debug, Clone)]
pub enum MetaState {
    /// Requested, no answer yet.
    Loading,
    /// The table and when it arrived.
    Ready(Arc<MetaStats>, Instant),
    /// Why it could not be loaded (a sentence part, "no connection").
    Failed(String),
}

type ImageKey = (ImageKind, String);

/// Overlay window state that lives only while the app runs.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct OverlayUi {
    /// The overlay settings panel is open (gear in the benchmark box).
    pub settings_open: bool,
    /// Game id whose loading screen overlay the user hid.
    pub hidden_loading: Option<u64>,
    /// Objective alert the user closed: the monster and when the reminder
    /// was due, in game seconds.
    pub closed_alert: Option<(rl_engine::live_client::ObjectiveKind, f64)>,
    /// Overlay windows can be dragged (lock in the benchmark box).
    pub unlocked: bool,
    /// Another window is in front of the game, so no overlay shows (set by
    /// `crate::game_focus`).
    pub game_in_background: bool,
    /// Tiers of the augment or Arena item cards on screen (set by
    /// `crate::offer_reader`).
    pub offers: Option<crate::offer_reader::Offers>,
    /// The player's creep score as last read from the game's HUD (set by
    /// `crate::cs_reader`, which also decides when it still counts).
    pub creep_score: Option<u32>,
    /// Time left on the allies' ultimates, by portrait (set by
    /// `crate::ult_reader`). `None` for one that is ready or not known.
    pub ultimates: [Option<crate::ult_reader::UltTimer>; 4],
    /// League's scoreboard is open (set by `crate::scoreboard`).
    pub scoreboard_open: bool,
}

/// How long a requested image counts as still loading (see
/// [`AppState::image`]).
const IMAGE_WAIT: Duration = Duration::from_secs(2);

/// Everything the views show. Fields are public for reading; change them
/// only through the methods so requests and navigation stay consistent.
pub struct AppState {
    /// Handle for sending commands to the engine.
    pub commands: Commands,

    /// The page the user went to. Navigation changes it right away.
    pub page: Page,
    /// The page on screen. When `page` needs another page view, the root
    /// view keeps this one on screen and draws `page` hidden until it shows
    /// no loading placeholders (for at most 100 ms), then calls
    /// [`AppState::show_page`]. Pages read their tab with
    /// [`AppState::route`].
    pub shown: Page,
    /// Scroll offset to apply when `page` goes on screen.
    next_offset: Option<Point<Pixels>>,
    /// A page the pointer is on a link to. The root view lays it out
    /// hidden, so it loads before the click (see [`AppState::set_prefetch`]).
    prefetch: Option<Page>,
    /// When the user went to `page`, while it is not on screen yet. The
    /// time to show it is logged at debug level.
    nav_started: Option<Instant>,
    /// Dialog drawn over the page, if any.
    pub modal: Option<Modal>,
    /// Scroll position of the page area in the main window. Pages that
    /// build only the rows near the window read it.
    pub page_scroll: ScrollHandle,
    /// True when the profile page shows the looked-up player
    /// (`lookup`) instead of the logged-in one.
    pub profile_looked_up: bool,
    /// Players found by lookups this session, newest first.
    pub recent_profiles: Vec<RecentProfile>,
    /// Champions opened this session, newest first.
    pub recent_champions: Vec<i64>,
    /// Earlier and later pages with the scroll offset they had.
    back: Vec<(Page, Point<Pixels>)>,
    forward: Vec<(Page, Point<Pixels>)>,

    /// League Client connection.
    pub connection: ConnectionState,
    /// Logged-in summoner, `None` while disconnected.
    pub summoner: Option<Summoner>,
    /// Full ranked stats of the logged-in summoner.
    pub ranked: Option<RankedStats>,
    /// Ranked solo standing, derived from `ranked`. `None` when unranked.
    pub solo_rank: Option<RankView>,
    /// Current gameflow phase.
    pub phase: GameflowPhase,
    /// Champ select view model while champ select is active.
    pub champ_select: Option<Box<ChampSelectView>>,
    /// Result of the last rune / item / spell import.
    pub last_import: Option<ImportReport>,
    /// The logged-in summoner's profile with recent games. While the client
    /// is closed, the profile of the account that logged in last.
    pub profile: Option<Box<ProfileView>>,
    /// The match details page's game.
    pub selected_match: MatchState,
    /// Benchmarks by request.
    pub benchmarks: HashMap<BenchmarkKey, BenchmarkState>,
    /// End of game stats of the last game.
    pub end_of_game: Option<Box<EogStatsBlock>>,
    /// The game is on its loading screen.
    pub game_loading: bool,
    /// Live game data, objective timers and manual camp timers while a game
    /// runs.
    pub live_game: Option<LiveGameSnapshot>,
    /// Players of the running game (rank, mastery, records, damage);
    /// `Err` says why no source listed them.
    pub live_roster: Option<Result<Arc<LiveRoster>, String>>,
    /// Build panel of the Live Game page: the champion and role last
    /// requested and its answer. Kept apart from `champion` so the Live
    /// Game page does not change the Champions page's selection.
    pub live_build: ChampionState,
    /// Overlay window state that is not saved.
    pub overlay_ui: OverlayUi,
    /// Where the game draws the minimap.
    pub hud: rl_engine::HudSettings,
    /// The keys that open the scoreboard.
    pub scoreboard_keys: rl_engine::ScoreboardKeys,
    /// Data Dragon static data, once loaded.
    pub static_data: Option<Arc<StaticData>>,
    /// Crawler progress, once the crawler has reported. A change does not
    /// notify observers; it emits [`CrawlerUpdated`].
    pub crawler: Option<CrawlProgress>,
    /// Summoner search state.
    pub lookup: LookupState,
    /// The last Riot ID searched for (for Retry).
    pub last_lookup: String,
    /// Players found this session and their platform, newest last, so
    /// looking one up again shows them at once (see [`LookupState::Loading`]).
    found_profiles: VecDeque<(Platform, Box<ProfileView>)>,
    // Shared across searches and both build panels.
    next_request_id: u64,
    /// Champion page selection and data.
    pub champion: ChampionState,
    /// The last build answers by champion and role, newest last. Opening
    /// one of them again shows it at once while a new request refreshes it.
    recent_builds: VecDeque<(BuildKey, Box<ChampionBuildView>)>,
    /// Champion page parts by request, as loaded (see
    /// [`AppState::champion_part`]).
    champion_parts: HashMap<PartRequest, PartState>,
    // Parts already requested. A `RefCell` like `requested_images`.
    requested_parts: RefCell<HashSet<PartRequest>>,
    /// Data Dragon details by champion key, as loaded (see
    /// [`AppState::ability_icons`]). `None` when loading failed.
    champion_details: HashMap<i64, Option<Arc<ChampionDetail>>>,
    // Details already requested. A `RefCell` like `requested_images`.
    requested_details: RefCell<HashSet<i64>>,
    /// Tier lists by role, as loaded.
    pub tier_lists: HashMap<Role, TierList>,
    /// Roles whose tier list was requested and has not arrived yet.
    pub tier_lists_loading: HashSet<Role>,
    /// Blitz.gg stats tables and tier lists by query.
    pub meta_stats: HashMap<MetaQuery, MetaState>,
    /// Rank filter of the stats tables and tier lists.
    pub meta_rank: RankFilter,
    /// Region filter of the stats tables and tier lists.
    pub meta_region: StatsRegion,
    /// Settings in effect (the engine confirms every change).
    pub settings: Settings,
    /// Toasts, oldest first.
    pub notifications: VecDeque<Toast>,
    next_toast_id: u64,
    /// A newer Riftlight release, once the engine's update check found one.
    /// The title bar shows a button that installs it, or opens its page
    /// when the release has no file for this platform.
    pub update: Option<rl_engine::update::Release>,
    /// Percent downloaded while an update downloads, `None` otherwise.
    pub update_download: Option<u8>,

    images: HashMap<ImageKey, PathBuf>,
    // Requests already sent. A `RefCell` so the image helpers work from
    // `&self` inside `render`, where views only have a shared borrow.
    requested_images: RefCell<HashMap<ImageKey, Instant>>,
    /// League Classic data, augments and articles.
    pub content: crate::content::ContentStore,
}

impl AppState {
    /// Creates the state with the settings loaded at startup. `startup_notes`
    /// become toasts (for example "settings file is invalid").
    pub fn new(settings: Settings, commands: Commands, startup_notes: Vec<Notification>) -> Self {
        let mut state = AppState {
            commands,
            page: Page::HOME,
            shown: Page::HOME,
            next_offset: None,
            nav_started: None,
            prefetch: None,
            modal: None,
            page_scroll: ScrollHandle::new(),
            profile_looked_up: false,
            recent_profiles: Vec::new(),
            recent_champions: Vec::new(),
            back: Vec::new(),
            forward: Vec::new(),
            connection: ConnectionState::Disconnected,
            summoner: None,
            ranked: None,
            solo_rank: None,
            phase: GameflowPhase::None,
            champ_select: None,
            last_import: None,
            profile: None,
            selected_match: MatchState::default(),
            benchmarks: HashMap::new(),
            end_of_game: None,
            game_loading: false,
            live_game: None,
            live_roster: None,
            live_build: ChampionState::default(),
            overlay_ui: OverlayUi::default(),
            hud: rl_engine::HudSettings::default(),
            scoreboard_keys: rl_engine::ScoreboardKeys::default(),
            static_data: None,
            crawler: None,
            found_profiles: VecDeque::new(),
            lookup: LookupState::Idle,
            last_lookup: String::new(),
            next_request_id: 0,
            champion: ChampionState::default(),
            recent_builds: VecDeque::new(),
            champion_parts: HashMap::new(),
            requested_parts: RefCell::new(HashSet::new()),
            champion_details: HashMap::new(),
            requested_details: RefCell::new(HashSet::new()),
            tier_lists: HashMap::new(),
            tier_lists_loading: HashSet::new(),
            meta_stats: HashMap::new(),
            meta_rank: RankFilter::default(),
            meta_region: StatsRegion::default(),
            settings,
            notifications: VecDeque::new(),
            next_toast_id: 0,
            update: None,
            update_download: None,
            images: HashMap::new(),
            requested_images: RefCell::new(HashMap::new()),
            content: Default::default(),
        };
        for note in startup_notes {
            state.push_toast(note.level, note.message);
        }
        state
    }

    /// Applies one engine event.
    pub fn apply(&mut self, event: EngineEvent, cx: &mut Context<Self>) {
        // Crawler progress can arrive several times a second while the
        // crawler runs, and only the settings dialog shows it. Tell only the
        // views that subscribe, so the page and overlays do not redraw.
        if let EngineEvent::CrawlerProgress(progress) = event {
            self.crawler = Some(progress);
            cx.emit(CrawlerUpdated);
            return;
        }
        // A live snapshot arrives every second during a game, and only the
        // overlay windows show it. Tell only the views that subscribe, so
        // the page in the main window does not redraw every second. Views
        // that only check whether a snapshot exists get a notify when one
        // appears or goes away.
        if let EngineEvent::LiveGame(snapshot) = event {
            let started_or_ended = self.live_game.is_some() != snapshot.is_some();
            if snapshot.is_none() {
                self.overlay_ui.creep_score = None;
                // The next game has the same first spawns.
                self.overlay_ui.closed_alert = None;
            }
            self.live_game = snapshot;
            cx.emit(LiveUpdated);
            if started_or_ended {
                cx.notify();
            }
            return;
        }
        match event {
            EngineEvent::Connection(connection) => {
                if connection == ConnectionState::Disconnected {
                    self.summoner = None;
                    self.ranked = None;
                    self.solo_rank = None;
                    self.champ_select = None;
                    self.phase = GameflowPhase::None;
                }
                self.connection = connection;
            }
            EngineEvent::Summoner(summoner) => self.set_summoner(summoner),
            EngineEvent::Ranked(ranked) => {
                self.solo_rank = RankView::solo_from_lcu(&ranked);
                self.ranked = Some(ranked);
            }
            EngineEvent::GameflowPhase(phase) => {
                // The last game's summary shows until the next game starts.
                if matches!(
                    phase,
                    GameflowPhase::ChampSelect
                        | GameflowPhase::GameStart
                        | GameflowPhase::InProgress
                ) {
                    self.end_of_game = None;
                }
                if phase != self.phase {
                    // Auto-navigation: the engine has no setting for this,
                    // so it always happens, once per phase change.
                    match phase {
                        GameflowPhase::ChampSelect => {
                            self.navigate(Page::ChampSelect, cx);
                            if self.settings.champ_select.focus_window {
                                cx.activate(true);
                            }
                        }
                        // The Live Game page shows the game, then its
                        // summary.
                        GameflowPhase::InProgress | GameflowPhase::EndOfGame => {
                            self.navigate(Page::LiveGame, cx)
                        }
                        // A dodge or a cancelled draft goes back to the lobby
                        // or to matchmaking.
                        GameflowPhase::None
                        | GameflowPhase::Lobby
                        | GameflowPhase::Matchmaking
                        | GameflowPhase::ReadyCheck
                        | GameflowPhase::CheckedIntoTournament
                            if self.phase == GameflowPhase::ChampSelect =>
                        {
                            self.leave_champ_select();
                        }
                        _ => {}
                    }
                }
                self.phase = phase;
            }
            EngineEvent::ChampSelect(view) => self.champ_select = view,
            EngineEvent::ImportResult(report) => {
                self.import_toast(&report);
                self.last_import = Some(report);
            }
            EngineEvent::Profile(profile) => self.profile = Some(profile),
            EngineEvent::MatchDetail { game_id, result } => {
                let current = self.selected_match.game.as_ref().map(|g| g.game_id);
                if current == Some(game_id) {
                    self.selected_match.loading = false;
                    self.selected_match.detail = Some(result);
                }
            }
            EngineEvent::Benchmark { key, result } => {
                let state = match result {
                    Ok(b) => BenchmarkState::Ready(b),
                    Err(e) => BenchmarkState::Failed(e),
                };
                self.benchmarks.insert(key, state);
            }
            EngineEvent::EndOfGame(eog) => self.end_of_game = Some(eog),
            EngineEvent::GameLoading(loading) => {
                self.game_loading = loading;
                if !loading {
                    // Custom games can share the id 0.
                    self.overlay_ui.hidden_loading = None;
                }
            }
            EngineEvent::Hud(hud) => self.hud = hud,
            EngineEvent::ScoreboardKeys(keys) => self.scoreboard_keys = keys,
            EngineEvent::LiveRoster(roster) => self.live_roster = roster,
            EngineEvent::StaticDataReady(data) => {
                let version_changed = self
                    .static_data
                    .as_ref()
                    .is_none_or(|old| old.version != data.version);
                if version_changed {
                    self.images.clear();
                }
                // Requests sent before the engine had an image cache were
                // dropped by the engine, so allow them again.
                self.requested_images.borrow_mut().clear();
                self.static_data = Some(data);
                for name in crate::game_art::files() {
                    self.image(ImageKind::ClientAsset, &name);
                }
            }
            EngineEvent::ImageReady { kind, name, path } => {
                if kind == ImageKind::ClientAsset {
                    crate::game_art::file_ready(name.clone(), path.clone(), cx);
                }
                self.images.insert((kind, name), path);
            }
            // Handled above.
            EngineEvent::CrawlerProgress(_) | EngineEvent::LiveGame(_) => {}
            EngineEvent::SummonerLookup { request_id, result } => {
                self.finish_lookup(request_id, result)
            }
            EngineEvent::ChampionDetail {
                champion_id,
                detail,
            } => {
                self.champion_details.insert(champion_id, detail);
            }
            EngineEvent::ChampionBuild { request_id, view } => self.finish_build(request_id, view),
            EngineEvent::TierList {
                role,
                patch,
                entries,
                counters,
                note,
                ..
            } => {
                self.tier_lists_loading.remove(&role);
                self.tier_lists.insert(
                    role,
                    TierList {
                        patch,
                        entries,
                        counters,
                        note,
                    },
                );
            }
            EngineEvent::MetaStats { query, result } => {
                let state = match result {
                    Ok(stats) => MetaState::Ready(stats, Instant::now()),
                    Err(e) => MetaState::Failed(e),
                };
                self.meta_stats.insert(query, state);
            }
            EngineEvent::ChampionPart { request, result } => {
                let part = match result {
                    Ok(part) => PartState::Ready(part, Instant::now()),
                    Err(e) => PartState::Failed(e),
                };
                self.champion_parts.insert(request, part);
            }
            EngineEvent::Settings(settings) => self.apply_settings(*settings),
            EngineEvent::UpdateAvailable(release) => {
                // A check that was running when the setting went off may
                // still answer.
                if self.settings.check_for_updates {
                    self.update = Some(release);
                }
            }
            EngineEvent::UpdateProgress(progress) => match progress {
                UpdateProgress::Downloading(percent) => self.update_download = Some(percent),
                // The installer replaces this copy, so it must not be
                // running.
                UpdateProgress::Installing => cx.quit(),
                UpdateProgress::Failed(message) => {
                    self.update_download = None;
                    self.push_toast(NotificationLevel::Error, message);
                }
            },
            EngineEvent::Notification(note) => self.push_toast(note.level, note.message),
            EngineEvent::Content(response) => self.content.apply(response),
        }
        cx.notify();
    }

    /// Sets the logged-in summoner. The profile on screen may be another
    /// account's, from before this login.
    fn set_summoner(&mut self, summoner: Summoner) {
        if self
            .profile
            .as_ref()
            .is_some_and(|p| p.puuid != summoner.puuid)
        {
            self.profile = None;
        }
        self.summoner = Some(summoner);
    }

    // ------------------------------------------------------------ navigation

    /// Shows `page` and records the current page in the back history.
    pub fn navigate(&mut self, page: Page, cx: &mut Context<Self>) {
        if page == self.page {
            return;
        }
        self.back.push((self.page, self.page_offset()));
        self.forward.clear();
        // Tabs of one page keep the scroll position; a new page starts at
        // the top.
        let offset = (!page.same_view(self.page)).then(|| point(px(0.), px(0.)));
        self.set_page(page, offset);
        cx.notify();
    }

    /// After a draft ended without a game, leaves the Champion Select page
    /// for the page shown before it, so the empty "Not in champion select"
    /// page does not stay on screen. The caller notifies.
    fn leave_champ_select(&mut self) {
        if self.page != Page::ChampSelect {
            return;
        }
        let (page, offset) = std::iter::from_fn(|| self.back.pop())
            .find(|&(page, _)| page != Page::ChampSelect)
            .unwrap_or((Page::HOME, point(px(0.), px(0.))));
        self.set_page(page, Some(offset));
    }

    /// The route of a page view: `pick` applied to the page on screen,
    /// else to the page the user went to. Inside the hidden copy of the next
    /// page (`components::drawing_hidden`) the order is reversed. While the
    /// next page or tab loads hidden, both are drawn, and each copy finds
    /// its own tab this way; click handlers see the tab on screen.
    pub fn route<T>(&self, pick: impl Fn(Page) -> Option<T>) -> Option<T> {
        if crate::components::drawing_hidden() {
            // The hidden copy is the next page or the one loading ahead.
            pick(self.page)
                .or_else(|| self.prefetch.and_then(&pick))
                .or_else(|| pick(self.shown))
        } else {
            pick(self.shown).or_else(|| pick(self.page))
        }
    }

    /// The page loading ahead of a click, if any.
    pub fn prefetch(&self) -> Option<Page> {
        self.prefetch
    }

    /// Loads `page` ahead of a click on a link to it: the root view lays it
    /// out hidden until it is ready, so its data and images are there when
    /// it opens. Tabs of the page on screen are not loaded ahead.
    pub fn set_prefetch(&mut self, page: Page, cx: &mut Context<Self>) {
        if self.prefetch != Some(page) && !page.same_view(self.page) {
            self.prefetch = Some(page);
            cx.notify();
        }
    }

    /// Puts the page the user went to on screen, if it is still `page`.
    pub fn show_page(&mut self, page: Page, cx: &mut Context<Self>) {
        if self.page == page && self.shown != page {
            self.shown = page;
            if let Some(at) = self.nav_started.take() {
                tracing::debug!(
                    ?page,
                    ms = at.elapsed().as_secs_f64() * 1000.0,
                    "page shown"
                );
            }
            if let Some(offset) = self.next_offset.take() {
                self.page_scroll.set_offset(offset);
            }
            cx.notify();
        }
    }

    /// Sets `page`. Unless it is the page on screen, it waits for
    /// [`AppState::show_page`], also when it is only another tab. `offset`
    /// is the scroll position to show it at; `None` keeps the current one.
    fn set_page(&mut self, page: Page, offset: Option<Point<Pixels>>) {
        self.page = page;
        self.prefetch = None;
        if page == self.shown {
            self.next_offset = None;
            if let Some(offset) = offset {
                self.page_scroll.set_offset(offset);
            }
        } else {
            self.next_offset = offset;
            self.nav_started = Some(Instant::now());
        }
    }

    /// Scroll offset `page` will show at, while it is not on screen yet.
    /// `None` keeps the current one.
    pub fn next_offset(&self) -> Option<Point<Pixels>> {
        self.next_offset
    }

    /// Scroll offset of `page`: the drawn one, or the one it will show at.
    fn page_offset(&self) -> Point<Pixels> {
        if self.page == self.shown {
            self.page_scroll.offset()
        } else {
            self.next_offset.unwrap_or_default()
        }
    }

    /// Opens a dialog over the page, or closes it with `None`.
    pub fn set_modal(&mut self, modal: Option<Modal>, cx: &mut Context<Self>) {
        if modal == Some(Modal::Changelog) {
            // Read from now on: the title bar's button goes back to gray.
            self.update_settings(
                |s| s.changelog_seen = env!("CARGO_PKG_VERSION").to_owned(),
                cx,
            );
        }
        if self.modal != modal {
            self.modal = modal;
            cx.notify();
        }
    }

    /// Opens the settings dialog on `tab`.
    pub fn open_settings(&mut self, tab: crate::views::SettingsTab, cx: &mut Context<Self>) {
        self.set_modal(Some(Modal::Settings(tab)), cx);
    }

    /// Shows the logged-in player's profile (`false`) or the looked-up
    /// player's (`true`) on `tab`.
    pub fn open_profile(
        &mut self,
        looked_up: bool,
        tab: crate::views::ProfileTab,
        cx: &mut Context<Self>,
    ) {
        self.profile_looked_up = looked_up;
        self.navigate(Page::Profile(tab), cx);
        cx.notify();
    }

    /// True when there is a page to go back to.
    pub fn can_go_back(&self) -> bool {
        !self.back.is_empty()
    }

    /// True when there is a page to go forward to.
    pub fn can_go_forward(&self) -> bool {
        !self.forward.is_empty()
    }

    /// Goes to the previous page.
    pub fn go_back(&mut self, cx: &mut Context<Self>) {
        if let Some((page, offset)) = self.back.pop() {
            self.forward.push((self.page, self.page_offset()));
            self.set_page(page, Some(offset));
            cx.notify();
        }
    }

    /// Goes to the next page after [`AppState::go_back`].
    pub fn go_forward(&mut self, cx: &mut Context<Self>) {
        if let Some((page, offset)) = self.forward.pop() {
            self.back.push((self.page, self.page_offset()));
            self.set_page(page, Some(offset));
            cx.notify();
        }
    }

    // ------------------------------------------------------------ requests

    /// Loads a champion's build page and shows its Build tab.
    /// `role: None` lets the engine pick the most played role.
    pub fn open_champion(&mut self, champion_id: i64, role: Option<Role>, cx: &mut Context<Self>) {
        self.open_champion_on(champion_id, role, ChampionTab::Build(GameMode::Ranked), cx);
    }

    /// Loads a champion's data and shows its page on `tab`.
    pub fn open_champion_on(
        &mut self,
        champion_id: i64,
        role: Option<Role>,
        tab: ChampionTab,
        cx: &mut Context<Self>,
    ) {
        self.recent_champions.retain(|&id| id != champion_id);
        self.recent_champions.insert(0, champion_id);
        self.recent_champions.truncate(MAX_RECENT);
        self.champion = self.request_build(champion_id, role);
        self.navigate(Page::Champion(tab), cx);
        cx.notify();
    }

    /// Changes the overlay window state.
    pub fn update_overlay_ui(
        &mut self,
        change: impl FnOnce(&mut OverlayUi),
        cx: &mut Context<Self>,
    ) {
        change(&mut self.overlay_ui);
        cx.notify();
    }

    /// Loads the Live Game page's build panel for a champion, unless that
    /// champion and role is already shown or requested.
    pub fn load_live_build(
        &mut self,
        champion_id: i64,
        role: Option<Role>,
        cx: &mut Context<Self>,
    ) {
        if self.live_build.selected == Some((champion_id, role)) {
            return;
        }
        self.live_build = self.request_build(champion_id, role);
        cx.notify();
    }

    fn request_build(&mut self, champion_id: i64, role: Option<Role>) -> ChampionState {
        self.next_request_id += 1;
        let request_id = self.next_request_id;
        self.commands.send(Command::LoadChampionBuild {
            request_id,
            champion_id,
            role,
        });
        let selected = (champion_id, role);
        let build = self
            .recent_builds
            .iter()
            .find(|(key, _)| *key == selected)
            .map(|(_, view)| view.clone());
        ChampionState {
            selected: Some(selected),
            pending: Some(request_id),
            build,
        }
    }

    fn finish_build(&mut self, request_id: u64, view: Box<ChampionBuildView>) {
        for panel in [&mut self.champion, &mut self.live_build] {
            if panel.pending == Some(request_id) {
                panel.pending = None;
                if let Some(selected) = panel.selected {
                    self.recent_builds.retain(|(key, _)| *key != selected);
                    if self.recent_builds.len() >= MAX_RECENT_BUILDS {
                        self.recent_builds.pop_front();
                    }
                    self.recent_builds.push_back((selected, view.clone()));
                }
                panel.build = Some(view);
                break;
            }
        }
    }

    /// Removes a champion from the recent searches.
    pub fn forget_champion(&mut self, champion_id: i64, cx: &mut Context<Self>) {
        self.recent_champions.retain(|&id| id != champion_id);
        cx.notify();
    }

    /// Looks up a player by Riot ID (`Name#TAG`).
    pub fn lookup_summoner(&mut self, riot_id: &str, cx: &mut Context<Self>) {
        let riot_id = riot_id.trim();
        if riot_id.is_empty() {
            return;
        }
        self.send_lookup(riot_id.to_owned());
        cx.notify();
    }

    /// Opens the match details page for `game`, about the player `puuid`,
    /// and loads the details.
    pub fn open_match(&mut self, game: &MatchView, puuid: &str, cx: &mut Context<Self>) {
        self.show_match(game, puuid, cx);
        self.navigate(Page::MatchDetail(crate::views::MatchTab::Overview), cx);
    }

    /// Selects a match for the match details view and loads its details,
    /// without leaving the page (the post-game page shows it in place).
    pub fn show_match(&mut self, game: &MatchView, puuid: &str, cx: &mut Context<Self>) {
        let same = self
            .selected_match
            .game
            .as_ref()
            .is_some_and(|g| g.game_id == game.game_id)
            && self.selected_match.puuid == puuid;
        if !same || matches!(self.selected_match.detail, Some(Err(_))) {
            self.selected_match = MatchState {
                game: Some(game.clone()),
                puuid: puuid.to_owned(),
                loading: true,
                detail: None,
            };
            self.commands.send(Command::LoadMatch {
                platform: game.platform.clone(),
                game_id: game.game_id,
                puuid: puuid.to_owned(),
            });
        }
        cx.notify();
    }

    /// Loads the selected match again (after a failure).
    pub fn reload_match(&mut self, cx: &mut Context<Self>) {
        if let Some(game) = self.selected_match.game.clone() {
            self.selected_match.detail = None;
            self.selected_match.loading = true;
            self.commands.send(Command::LoadMatch {
                platform: game.platform.clone(),
                game_id: game.game_id,
                puuid: self.selected_match.puuid.clone(),
            });
            cx.notify();
        }
    }

    /// Requests a benchmark unless it is loaded or loading.
    pub fn load_benchmark(&mut self, key: BenchmarkKey, cx: &mut Context<Self>) {
        let retry = matches!(self.benchmarks.get(&key), Some(BenchmarkState::Failed(_)));
        if retry || !self.benchmarks.contains_key(&key) {
            self.benchmarks.insert(key, BenchmarkState::Loading);
            self.commands.send(Command::LoadBenchmark(key));
            cx.notify();
        }
    }

    /// Records a found player for the profile switcher.
    fn remember_profile(&mut self, profile: &ProfileView, platform: Platform) {
        let riot_id = format!("{}#{}", profile.game_name, profile.tag_line);
        self.recent_profiles.retain(|p| p.riot_id != riot_id);
        self.recent_profiles.insert(
            0,
            RecentProfile {
                riot_id,
                platform,
                profile_icon_id: profile.profile_icon_id,
            },
        );
        self.recent_profiles.truncate(MAX_RECENT);
    }

    fn send_lookup(&mut self, riot_id: String) {
        self.next_request_id += 1;
        let request_id = self.next_request_id;
        let platform = self.settings.platform;
        let stale = self
            .found_profiles
            .iter()
            .find(|(p, view)| *p == platform && view.riot_id().eq_ignore_ascii_case(&riot_id))
            .map(|(_, view)| view.clone());
        self.last_lookup = riot_id.clone();
        self.lookup = LookupState::Loading {
            request_id,
            platform,
            stale,
        };
        self.commands.send(Command::LookupSummoner {
            request_id,
            riot_id,
        });
    }

    fn finish_lookup(&mut self, request_id: u64, result: Result<Box<ProfileView>, String>) {
        let LookupState::Loading {
            request_id: pending,
            platform,
            stale,
        } = &mut self.lookup
        else {
            return;
        };
        if *pending != request_id {
            return;
        }
        let (platform, stale) = (*platform, stale.take());
        self.lookup = match (result, stale) {
            (Ok(profile), _) => {
                self.remember_profile(&profile, platform);
                let riot_id = profile.riot_id();
                self.found_profiles.retain(|(p, view)| {
                    *p != platform || !view.riot_id().eq_ignore_ascii_case(&riot_id)
                });
                if self.found_profiles.len() >= MAX_RECENT {
                    self.found_profiles.pop_front();
                }
                self.found_profiles.push_back((platform, profile.clone()));
                LookupState::Found(profile)
            }
            // Keep showing the earlier answer.
            (Err(error), Some(stale)) => {
                self.push_toast(
                    NotificationLevel::Warning,
                    format!("Could not refresh {}: {error}", stale.riot_id()),
                );
                LookupState::Found(stale)
            }
            (Err(error), None) => LookupState::Failed(error),
        };
    }

    /// Requests a stats table or tier list unless it is loaded or loading.
    /// `retry` also requests it again after a failure.
    pub fn load_meta_stats(&mut self, query: MetaQuery, retry: bool, cx: &mut Context<Self>) {
        let query = MetaQuery::new(query.table, query.rank, query.region);
        let send = match self.meta_stats.get(&query) {
            None => true,
            Some(MetaState::Failed(_)) => retry,
            Some(_) => false,
        };
        if send {
            self.meta_stats.insert(query, MetaState::Loading);
            self.commands.send(Command::LoadMetaStats(query));
            cx.notify();
        }
    }

    /// Changes the rank and region filters of the stats pages.
    pub fn set_meta_filters(
        &mut self,
        rank: RankFilter,
        region: StatsRegion,
        cx: &mut Context<Self>,
    ) {
        self.meta_rank = rank;
        self.meta_region = region;
        cx.notify();
    }

    /// Requests a role's tier list unless a request is already pending.
    pub fn load_tier_list(&mut self, role: Role, cx: &mut Context<Self>) {
        if self.tier_lists_loading.insert(role) {
            self.commands.send(Command::LoadTierList { role });
            cx.notify();
        }
    }

    /// Changes settings: applies `change` to a copy, shows it at once and
    /// sends it to the engine, which saves it and confirms with a
    /// `Settings` event.
    pub fn update_settings(&mut self, change: impl FnOnce(&mut Settings), cx: &mut Context<Self>) {
        let mut settings = self.settings.clone();
        change(&mut settings);
        if settings == self.settings {
            return;
        }
        self.send_settings(settings);
        cx.notify();
    }

    fn send_settings(&mut self, settings: Settings) {
        // The actor must see the settings before any replacement requests.
        self.commands
            .send(Command::UpdateSettings(Box::new(settings.clone())));
        self.apply_settings(settings);
    }

    fn apply_settings(&mut self, settings: Settings) {
        let old = std::mem::replace(&mut self.settings, settings);
        // The account of the saved profile was forgotten.
        if self.summoner.is_none()
            && let Some(profile) = &self.profile
            && old.seen_accounts.iter().any(|a| a.puuid == profile.puuid)
            && !(self.settings.seen_accounts.iter()).any(|a| a.puuid == profile.puuid)
        {
            self.profile = None;
        }
        if old.build_source != self.settings.build_source
            || old.blitz_build_tier != self.settings.blitz_build_tier
            || old.blitz_url() != self.settings.blitz_url()
        {
            self.champion_parts.clear();
            self.requested_parts.borrow_mut().clear();
            self.recent_builds.clear();
            if let Some((id, role)) = self.champion.selected {
                self.champion = self.request_build(id, role);
            }
            if let Some((id, role)) = self.live_build.selected {
                self.live_build = self.request_build(id, role);
            }
        }
        if old.platform != self.settings.platform
            && matches!(self.lookup, LookupState::Loading { .. })
        {
            self.send_lookup(self.last_lookup.clone());
        }
    }

    // ------------------------------------------------------------ toasts

    /// Shows a toast.
    pub fn notify_user(
        &mut self,
        level: NotificationLevel,
        message: impl Into<String>,
        cx: &mut Context<Self>,
    ) {
        self.push_toast(level, message.into());
        cx.notify();
    }

    /// Removes a toast.
    pub fn dismiss_toast(&mut self, id: u64, cx: &mut Context<Self>) {
        self.notifications.retain(|t| t.id != id);
        cx.notify();
    }

    /// Starts installing the update, or opens its page when it has no file
    /// for this platform. Does nothing while a download runs.
    pub fn install_update(&mut self, cx: &mut Context<Self>) {
        let Some(release) = &self.update else { return };
        if self.update_download.is_some() {
            return;
        }
        match &release.download {
            Some(file) => {
                if self.commands.sent(Command::InstallUpdate(file.clone())) {
                    self.update_download = Some(0);
                } else {
                    self.push_toast(
                        NotificationLevel::Error,
                        "Could not start the update. Restart Riftlight and try again.".to_owned(),
                    );
                }
                cx.notify();
            }
            None => cx.open_url(&release.url),
        }
    }

    fn push_toast(&mut self, level: NotificationLevel, message: String) {
        self.next_toast_id += 1;
        self.notifications.push_back(Toast {
            id: self.next_toast_id,
            level,
            message,
            created: Instant::now(),
        });
        while self.notifications.len() > MAX_TOASTS {
            self.notifications.pop_front();
        }
    }

    fn import_toast(&mut self, report: &ImportReport) {
        // A successful import shows in the Builds tab's import row. A toast
        // for every import popped up each time the runes or spells changed.
        for problem in &report.problems {
            self.push_toast(NotificationLevel::Warning, problem.clone());
        }
    }

    /// Called every second by the bridge: expires toasts. It notifies only
    /// when a toast went away. Nothing on screen counts down from the wall
    /// clock: live game times come from the engine's snapshots, which arrive
    /// every second during a game. A notify here would re-render every
    /// window for nothing.
    fn tick(&mut self, cx: &mut Context<Self>) {
        let before = self.notifications.len();
        self.notifications
            .retain(|t| t.created.elapsed() < TOAST_LIFETIME);
        if self.notifications.len() != before {
            cx.notify();
        }
    }

    // ------------------------------------------------------------ derived data

    /// True while the client is in a game (loading screen included).
    pub fn in_game(&self) -> bool {
        matches!(
            self.phase,
            GameflowPhase::GameStart | GameflowPhase::InProgress | GameflowPhase::Reconnect
        )
    }

    /// True when the "Live Game" return banner shows: a game runs and the
    /// Live Game page is not on screen.
    pub fn shows_live_banner(&self) -> bool {
        self.in_game() && self.shown != Page::LiveGame
    }

    /// True when connected to the League Client.
    pub fn connected(&self) -> bool {
        matches!(self.connection, ConnectionState::Connected { .. })
    }

    /// The logged-in account, else the last one that logged in on this
    /// computer, so the app still shows whose it is until the League client
    /// reports a login. `last_seen` is 0 for the logged-in one. An account
    /// without a name counts as none.
    pub fn account(&self) -> Option<SeenAccount> {
        let account = match &self.summoner {
            Some(s) => Some(SeenAccount {
                puuid: s.puuid.clone(),
                game_name: if s.game_name.is_empty() {
                    s.display_name.clone()
                } else {
                    s.game_name.clone()
                },
                tag_line: s.tag_line.clone(),
                profile_icon_id: s.profile_icon_id,
                summoner_level: s.summoner_level,
                last_seen: 0,
            }),
            None => self.settings.seen_accounts.first().cloned(),
        };
        account.filter(|a| !a.game_name.is_empty())
    }

    /// PUUID of the account `profile` belongs to: the logged-in summoner,
    /// else the account that logged in last.
    pub fn own_puuid(&self) -> Option<&str> {
        match &self.summoner {
            Some(summoner) => Some(&summoner.puuid),
            None => self.profile.as_ref().map(|p| p.puuid.as_str()),
        }
    }

    /// Current patch (`"26.23"`) from Data Dragon, once loaded.
    pub fn patch(&self) -> Option<String> {
        self.static_data
            .as_ref()
            .map(|d| crate::format::display_patch(&rl_engine::ddragon::patch_of(&d.version)))
    }

    /// Champion display name by key.
    pub fn champion_name(&self, champion_id: i64) -> Option<&str> {
        self.static_data
            .as_ref()?
            .champion(champion_id)
            .map(|c| c.name.as_str())
    }

    // ------------------------------------------------------------ images

    /// A champion page part. The first call for a request asks the engine
    /// for it and returns [`PartState::Loading`]; the state re-renders when
    /// the answer arrives. Callable from `render` like the image helpers.
    pub fn champion_part(&self, request: PartRequest) -> PartState {
        let request = request.normalized();
        if let Some(part) = self.champion_parts.get(&request) {
            return part.clone();
        }
        if self.requested_parts.borrow_mut().insert(request) {
            self.commands.send(Command::LoadChampionPart(request));
        }
        PartState::Loading
    }

    /// Forgets a part (after an error) and requests it again.
    pub fn retry_champion_part(&mut self, request: PartRequest, cx: &mut Context<Self>) {
        let request = request.normalized();
        self.champion_parts.remove(&request);
        self.requested_parts.borrow_mut().remove(&request);
        self.champion_part(request);
        cx.notify();
    }

    /// Local path of a Data Dragon image, or `None` while it is not on
    /// disk. The first call for an image asks the engine to download it;
    /// the view re-renders when the `ImageReady` event arrives. Requests
    /// wait until static data has loaded, because the engine's image cache
    /// needs the game version.
    pub fn image(&self, kind: ImageKind, name: &str) -> Option<PathBuf> {
        if name.is_empty() {
            return None;
        }
        let key = (kind, name.to_owned());
        if let Some(path) = self.images.get(&key) {
            return Some(path.clone());
        }
        if self.static_data.is_some() {
            let mut requested = self.requested_images.borrow_mut();
            match requested.get(&key) {
                None => {
                    requested.insert(key, Instant::now());
                    self.commands.send(Command::FetchImage {
                        kind,
                        name: name.to_owned(),
                    });
                    crate::components::note_loading();
                }
                // A new page waits for its images to arrive. The engine
                // sends nothing for an image it cannot get, so after two
                // seconds the image counts as missing.
                Some(at) if at.elapsed() < IMAGE_WAIT => crate::components::note_loading(),
                Some(_) => {}
            }
        }
        None
    }

    /// Square portrait of a champion by key.
    pub fn champion_image(&self, champion_id: i64) -> Option<PathBuf> {
        let name = self
            .static_data
            .as_ref()?
            .champion(champion_id)?
            .image
            .full
            .clone();
        self.image(ImageKind::ChampionSquare, &name)
    }

    /// Loading screen art of a champion's base skin, by key.
    pub fn champion_loading_image(&self, champion_id: i64) -> Option<PathBuf> {
        let id = self.static_data.as_ref()?.champion(champion_id)?.id.clone();
        self.image(ImageKind::ChampionLoading, &format!("{id}_0.jpg"))
    }

    /// Splash art of the base skin with the champion in the middle, from the
    /// client's files.
    pub fn champion_centered_splash(&self, champion_id: i64) -> Option<PathBuf> {
        let id = &self.static_data.as_ref()?.champion(champion_id)?.id;
        self.image(
            ImageKind::ClientAsset,
            &crate::game_art::centered_splash(id),
        )
    }

    /// Splash art of a champion's base skin, by key.
    pub fn champion_splash_image(&self, champion_id: i64) -> Option<PathBuf> {
        let id = self.static_data.as_ref()?.champion(champion_id)?.id.clone();
        self.image(ImageKind::ChampionSplash, &format!("{id}_0.jpg"))
    }

    /// Data Dragon detail of a champion, by key. Requests it the first
    /// time; `None` until it arrives.
    fn champion_detail(&self, champion_id: i64) -> Option<&ChampionDetail> {
        let Some(detail) = self.champion_details.get(&champion_id) else {
            if self.static_data.is_some() && self.requested_details.borrow_mut().insert(champion_id)
            {
                self.commands.send(Command::LoadChampionDetail(champion_id));
            }
            return None;
        };
        detail.as_deref()
    }

    /// Base cooldown of a champion's ultimate at a champion level, in
    /// seconds, for the usual ranks at levels 6, 11 and 16. `None` before
    /// level 6 and until the champion's detail arrives.
    pub fn ultimate_cooldown(&self, champion_id: i64, level: u32) -> Option<f64> {
        let cooldowns = &self.champion_detail(champion_id)?.spells.get(3)?.cooldown;
        let rank = match level {
            0..=5 => return None,
            6..=10 => 0,
            11..=15 => 1,
            _ => 2,
        };
        cooldowns.get(rank).or(cooldowns.last()).copied()
    }

    /// Q, W, E, R and passive icons of a champion, by key. Requests the
    /// champion's Data Dragon detail the first time; `None` until it
    /// arrives.
    pub fn ability_icons(
        &self,
        champion_id: i64,
    ) -> Option<crate::views::build_widget::AbilityIcons> {
        let detail = self.champion_detail(champion_id)?;
        let icon = |i: usize| {
            detail
                .spells
                .get(i)
                .and_then(|s| self.image(ImageKind::Spell, &s.image.full))
        };
        let passive = self.image(ImageKind::Passive, &detail.passive.image.full);
        Some([icon(0), icon(1), icon(2), icon(3), passive])
    }

    /// Item icon by item id.
    pub fn item_image(&self, item_id: i64) -> Option<PathBuf> {
        let name = self.static_data.as_ref()?.item(item_id)?.image.full.clone();
        self.image(ImageKind::Item, &name)
    }

    /// Summoner spell icon by spell key (4 is Flash).
    pub fn spell_image(&self, spell_key: i64) -> Option<PathBuf> {
        let name = self
            .static_data
            .as_ref()?
            .summoner_spell(spell_key)?
            .image
            .full
            .clone();
        self.image(ImageKind::Spell, &name)
    }

    /// Rune, stat shard or rune tree icon by perk or style id.
    pub fn rune_image(&self, perk_id: i64) -> Option<PathBuf> {
        let data = self.static_data.as_ref()?;
        let icon = match data.rune(perk_id) {
            Some(rune) => rune.icon.clone(),
            None => data.rune_tree(perk_id)?.icon.clone(),
        };
        self.image(ImageKind::Rune, &icon)
    }

    /// Profile icon by icon id.
    pub fn profile_icon_image(&self, icon_id: i64) -> Option<PathBuf> {
        if icon_id < 0 {
            return None;
        }
        self.image(ImageKind::ProfileIcon, &format!("{icon_id}.png"))
    }
}

/// Emitted by [`AppState`] instead of a notify when only `crawler` changed.
/// Views that show crawler progress subscribe to it.
#[derive(Debug, Clone, Copy)]
pub struct CrawlerUpdated;

impl EventEmitter<CrawlerUpdated> for AppState {}

/// Emitted by [`AppState`] instead of a notify when only `live_game`
/// (see [`AppState::apply`]), the creep score read from the screen
/// (`crate::cs_reader`), the allies' ultimates (`crate::ult_reader`) or the
/// scoreboard (`crate::scoreboard`) changed. The overlay views subscribe to it.
#[derive(Debug, Clone, Copy)]
pub struct LiveUpdated;

impl EventEmitter<LiveUpdated> for AppState {}

/// Connects the engine's event channel to an [`AppState`] entity.
pub struct EngineBridge;

impl EngineBridge {
    /// Spawns the event task and the one-second ticker. Both stop when the
    /// state entity is dropped; the event task also stops when the engine
    /// closes its channel.
    pub fn spawn(
        state: &Entity<AppState>,
        events: async_channel::Receiver<EngineEvent>,
        cx: &mut App,
    ) {
        let weak = state.downgrade();
        cx.spawn(async move |cx| {
            while let Ok(first) = events.recv().await {
                let mut batch = vec![first];
                while batch.len() < MAX_EVENTS_PER_UPDATE {
                    match events.try_recv() {
                        Ok(event) => batch.push(event),
                        Err(_) => break,
                    }
                }
                let applied = weak.update(cx, |state, cx| {
                    for event in batch {
                        state.apply(event, cx);
                    }
                });
                if applied.is_err() {
                    return;
                }
            }
            tracing::info!("engine event channel closed");
        })
        .detach();

        let weak = state.downgrade();
        cx.spawn(async move |cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                if weak.update(cx, |state, cx| state.tick(cx)).is_err() {
                    return;
                }
            }
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leaving_champ_select_returns_to_the_page_before() {
        let (sender, _receiver) = async_channel::unbounded();
        let mut state = AppState::new(Settings::default(), Commands::new(sender), Vec::new());
        let top = point(px(0.), px(0.));
        state.back = vec![
            (Page::HOME, top),
            (Page::LiveGame, top),
            (Page::ChampSelect, top),
        ];
        state.page = Page::ChampSelect;
        state.leave_champ_select();
        assert_eq!(state.page, Page::LiveGame);

        state.page = Page::ChampSelect;
        state.back.clear();
        state.leave_champ_select();
        assert_eq!(state.page, Page::HOME);

        // Another page stays where it is.
        state.page = Page::LiveGame;
        state.leave_champ_select();
        assert_eq!(state.page, Page::LiveGame);
    }

    #[test]
    fn account_falls_back_to_the_last_one_seen() {
        let (mut state, _rx) = test_state();
        assert_eq!(state.account(), None);

        let seen = |name: &str| SeenAccount {
            puuid: name.to_owned(),
            game_name: name.to_owned(),
            tag_line: "TAG".to_owned(),
            ..SeenAccount::default()
        };
        state.settings.seen_accounts = vec![seen("Latest"), seen("Older")];
        assert_eq!(state.account().unwrap().riot_id(), "Latest#TAG");

        state.summoner = Some(Summoner {
            game_name: "Online".to_owned(),
            tag_line: "NOW".to_owned(),
            ..Summoner::default()
        });
        assert_eq!(state.account().unwrap().riot_id(), "Online#NOW");

        state.summoner = Some(Summoner::default());
        assert_eq!(state.account(), None);
    }

    #[test]
    fn the_last_profile_stays_until_another_account_logs_in() {
        let (mut state, _rx) = test_state();
        assert_eq!(state.own_puuid(), None);
        let profile = crate::demo::profile::own_profile();
        let puuid = profile.puuid.clone();
        state.profile = Some(Box::new(profile));
        assert_eq!(state.own_puuid(), Some(puuid.as_str()));

        // Forgetting the account while the client is closed drops it.
        let mut settings = state.settings.clone();
        settings.seen_accounts = crate::demo::settings::seen_accounts();
        state.apply_settings(settings.clone());
        let saved = state.profile.clone();
        assert!(saved.is_some());
        settings.seen_accounts.remove(0);
        state.apply_settings(settings);
        assert!(state.profile.is_none());
        state.profile = saved;

        let summoner = |puuid: &str| Summoner {
            puuid: puuid.to_owned(),
            ..Summoner::default()
        };
        state.set_summoner(summoner(&puuid));
        assert!(state.profile.is_some());
        state.set_summoner(summoner("another"));
        assert!(state.profile.is_none());
        assert_eq!(state.own_puuid(), Some("another"));
    }

    fn view(champion_id: i64, role: Option<Role>) -> ChampionBuildView {
        ChampionBuildView {
            champion_id,
            role,
            patch: None,
            build: None,
            variants: Vec::new(),
            roles: Vec::new(),
            blitz_stats: None,
            blitz_error: None,
            aggregate: None,
            matchups: Vec::new(),
            detail: None,
        }
    }

    fn test_state() -> (AppState, async_channel::Receiver<Command>) {
        let (sender, rx) = async_channel::unbounded();
        (
            AppState::new(Settings::default(), Commands::new(sender), Vec::new()),
            rx,
        )
    }

    fn build_id(rx: &async_channel::Receiver<Command>) -> u64 {
        let Command::LoadChampionBuild {
            request_id,
            champion_id: 103,
            role: None,
        } = rx.try_recv().unwrap()
        else {
            panic!("expected an automatic role build for Ahri");
        };
        request_id
    }

    #[test]
    fn late_auto_role_build_cannot_replace_a_new_selection() {
        let (mut state, rx) = test_state();
        state.champion = state.request_build(103, None);
        let old = build_id(&rx);
        state.champion = state.request_build(103, Some(Role::Middle));
        let current = state.champion.pending.unwrap();
        state.finish_build(old, Box::new(view(103, Some(Role::Middle))));
        assert!(state.champion.loading());
        state.finish_build(current, Box::new(view(103, Some(Role::Middle))));
        state.finish_build(old, Box::new(view(103, Some(Role::Top))));
        assert_eq!(state.champion.build.unwrap().role, Some(Role::Middle));
    }

    #[test]
    fn tier_change_replaces_loaded_and_pending_builds_independently() {
        let (mut state, rx) = test_state();
        state.champion = state.request_build(103, None);
        state.live_build = state.request_build(103, None);
        let old_page = build_id(&rx);
        let old_live = build_id(&rx);
        let build = || Box::new(view(103, Some(Role::Middle)));
        state.finish_build(old_page, build());
        assert!(state.live_build.loading());

        let mut settings = state.settings.clone();
        settings.blitz_build_tier = rl_engine::BlitzBuildTier::Pro;
        state.send_settings(settings.clone());
        assert!(matches!(rx.try_recv(), Ok(Command::UpdateSettings(_))));
        let page = build_id(&rx);
        let live = build_id(&rx);
        state.apply_settings(settings);
        assert!(
            rx.is_empty(),
            "the settings confirmation must not reload twice"
        );
        assert!(state.champion.build.is_none() && state.live_build.build.is_none());

        state.finish_build(old_live, build());
        assert!(state.champion.loading() && state.live_build.loading());
        state.finish_build(live, build());
        assert!(state.champion.loading());
        assert!(!state.live_build.loading());
        state.finish_build(page, build());
        state.finish_build(old_live, Box::new(view(103, Some(Role::Top))));
        for panel in [&state.champion, &state.live_build] {
            assert_eq!(panel.build.as_ref().unwrap().role, Some(Role::Middle));
        }
    }

    fn lookup_id(rx: &async_channel::Receiver<Command>, expected: &str) -> u64 {
        let Command::LookupSummoner {
            request_id,
            riot_id,
        } = rx.try_recv().unwrap()
        else {
            panic!("expected a lookup");
        };
        assert_eq!(riot_id, expected);
        request_id
    }

    #[test]
    fn overlapping_searches_and_retries_only_accept_the_latest_answer() {
        let (mut state, rx) = test_state();
        state.send_lookup("A#1".into());
        state.send_lookup("B#2".into());
        state.send_lookup("A#1".into());
        let first = lookup_id(&rx, "A#1");
        let second = lookup_id(&rx, "B#2");
        let latest = lookup_id(&rx, "A#1");
        let found = |id| Ok(Box::new(crate::demo::profile::searched_profile(id)));
        state.finish_lookup(first, Err("stale".into()));
        state.finish_lookup(second, found("B#2"));
        assert!(matches!(state.lookup, LookupState::Loading { .. }));
        assert!(state.recent_profiles.is_empty());

        state.finish_lookup(latest, found("A#1"));
        state.finish_lookup(second, Err("late".into()));
        state.finish_lookup(first, found("Stale#1"));
        assert!(matches!(&state.lookup, LookupState::Found(p) if p.riot_id() == "A#1"));
        assert_eq!(state.recent_profiles.len(), 1);
        assert_eq!(state.recent_profiles[0].riot_id, "A#1");
        assert!(rx.is_empty());
    }

    #[test]
    fn changing_platform_restarts_a_pending_lookup_before_the_old_answer() {
        let (mut state, rx) = test_state();
        state.send_lookup("A#1".into());
        let old = lookup_id(&rx, "A#1");
        let mut settings = state.settings.clone();
        settings.platform = Platform::Euw1;
        state.send_settings(settings);
        assert!(matches!(rx.try_recv(), Ok(Command::UpdateSettings(_))));
        let new = lookup_id(&rx, "A#1");
        let profile = || Ok(Box::new(crate::demo::profile::searched_profile("A#1")));
        state.finish_lookup(old, profile());
        assert!(state.recent_profiles.is_empty());
        state.finish_lookup(new, profile());
        assert_eq!(state.recent_profiles[0].platform, Platform::Euw1);
    }

    #[test]
    fn reopening_a_champion_shows_the_last_build_while_it_reloads() {
        let (mut state, rx) = test_state();
        state.champion = state.request_build(103, None);
        let first = build_id(&rx);
        state.finish_build(first, Box::new(view(103, Some(Role::Middle))));

        state.champion = state.request_build(103, None);
        let second = build_id(&rx);
        assert!(state.champion.loading());
        assert_eq!(
            state.champion.build.as_ref().unwrap().role,
            Some(Role::Middle)
        );
        // Another champion or role has no earlier answer.
        state.champion = state.request_build(103, Some(Role::Top));
        assert!(state.champion.build.is_none());
        state.finish_build(second, Box::new(view(103, Some(Role::Middle))));
        assert!(state.champion.build.is_none());
    }

    #[test]
    fn looking_up_a_player_again_shows_the_last_answer_until_the_new_one() {
        let (mut state, rx) = test_state();
        let profile = |id| Box::new(crate::demo::profile::searched_profile(id));
        state.send_lookup("A#1".into());
        let first = lookup_id(&rx, "A#1");
        state.finish_lookup(first, Ok(profile("A#1")));

        state.send_lookup("a#1".into());
        let second = lookup_id(&rx, "a#1");
        assert!(matches!(
            &state.lookup,
            LookupState::Loading { stale: Some(p), .. } if p.riot_id() == "A#1"
        ));
        // A failed refresh keeps the earlier answer on screen.
        state.finish_lookup(second, Err("rate limited".into()));
        assert!(matches!(&state.lookup, LookupState::Found(p) if p.riot_id() == "A#1"));

        // Another player, or the same one on another platform, waits.
        state.send_lookup("B#2".into());
        assert!(matches!(
            state.lookup,
            LookupState::Loading { stale: None, .. }
        ));
        let mut settings = state.settings.clone();
        settings.platform = Platform::Euw1;
        state.apply_settings(settings);
        state.send_lookup("A#1".into());
        assert!(matches!(
            state.lookup,
            LookupState::Loading { stale: None, .. }
        ));
    }
}
