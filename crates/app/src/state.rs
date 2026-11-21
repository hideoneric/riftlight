//! The app's single source of UI data and the bridge that feeds it.
//!
//! [`AppState`] is one gpui entity holding everything the engine reported,
//! plus navigation and the toast queue. [`EngineBridge::spawn`] starts a
//! gpui task that awaits [`EngineEvent`]s and calls [`AppState::apply`] for
//! each, and a one-second ticker for countdowns and toast expiry. Views
//! read the state and send [`Command`]s through [`Commands`].

use std::cell::RefCell;
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{App, Context, Entity};
use rl_engine::ddragon::{ImageKind, StaticData};
use rl_engine::lcu::GameflowPhase;
use rl_engine::lcu::models::{EogStatsBlock, MatchHistory, RankedStats, Summoner};
use rl_engine::riot_api::Platform;
use rl_engine::stats::{CrawlProgress, Role, TierEntry};
use rl_engine::{
    BuildOrigin, ChampSelectView, ChampionBuildView, Command, ConnectionState, Counters,
    EngineEvent, ImportReport, LiveGameSnapshot, Notification, NotificationLevel, RankView,
    Settings, SummonerProfile,
};

use crate::views::Page;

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
        if let Err(e) = self.0.try_send(command) {
            tracing::warn!(command = ?e.into_inner(), "engine is not running, command dropped");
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

/// State of the Riot ID lookup on the search page.
#[derive(Debug, Clone, Default)]
pub enum LookupState {
    /// Nothing searched yet.
    #[default]
    Idle,
    /// Waiting for the engine; holds the Riot ID searched for.
    Loading(String),
    /// The player was found on the platform.
    Found(Box<SummonerProfile>, Platform),
    /// The lookup failed; holds the error text.
    Failed(String),
}

/// Champion page selection and its data.
#[derive(Debug, Clone, Default)]
pub struct ChampionState {
    /// Champion key and role last requested, `None` before the first.
    pub selected: Option<(i64, Option<Role>)>,
    /// True between the request and the engine's answer.
    pub loading: bool,
    /// Data for the selected champion, once loaded.
    pub build: Option<Box<ChampionBuildView>>,
}

impl ChampionState {
    /// True when `view` answers the current selection: same champion, and
    /// the same role when one was requested. The engine answers requests in
    /// any order, so an answer to an earlier selection can arrive last.
    fn answers_selection(&self, view: &ChampionBuildView) -> bool {
        self.selected.is_some_and(|(champion_id, role)| {
            view.champion_id == champion_id && role.is_none_or(|r| view.role == Some(r))
        })
    }
}

/// One role's tier list.
#[derive(Debug, Clone)]
pub struct TierList {
    /// Patch of the statistics, `None` when no stats exist.
    pub patch: Option<String>,
    /// Entries, best first.
    pub entries: Vec<TierEntry>,
    /// Blitz.gg or local stats.
    pub source: BuildOrigin,
    /// Strong and weak matchups by champion key (Blitz.gg only).
    pub counters: HashMap<i64, Counters>,
    /// Why Blitz.gg was not used, when it was the chosen source.
    pub note: Option<String>,
}

type ImageKey = (ImageKind, String);

/// Everything the views show. Fields are public for reading; change them
/// only through the methods so requests and navigation stay consistent.
pub struct AppState {
    /// Handle for sending commands to the engine.
    pub commands: Commands,

    /// Page shown in the main window.
    pub page: Page,
    back: Vec<Page>,
    forward: Vec<Page>,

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
    /// Recent games of the logged-in summoner (LCU).
    pub match_history: Option<MatchHistory>,
    /// End of game stats of the last game.
    pub end_of_game: Option<Box<EogStatsBlock>>,
    /// Live game data, objective timers and manual camp timers while a game
    /// runs.
    pub live_game: Option<LiveGameSnapshot>,
    /// Data Dragon static data, once loaded.
    pub static_data: Option<Arc<StaticData>>,
    /// Crawler progress, once the crawler has reported.
    pub crawler: Option<CrawlProgress>,
    /// Summoner search state.
    pub lookup: LookupState,
    /// Riot ID and platform of the lookup the engine is working on. Its
    /// answer does not say which request it belongs to and lookups finish
    /// in any order, so only one is sent at a time (see
    /// [`AppState::lookup_summoner`]).
    lookup_sent: Option<(String, Platform)>,
    /// Champion page selection and data.
    pub champion: ChampionState,
    /// Tier lists by role, as loaded.
    pub tier_lists: HashMap<Role, TierList>,
    /// Roles whose tier list was requested and has not arrived yet.
    pub tier_lists_loading: HashSet<Role>,
    /// Settings in effect (the engine confirms every change).
    pub settings: Settings,
    /// Toasts, oldest first.
    pub notifications: VecDeque<Toast>,
    next_toast_id: u64,

    images: HashMap<ImageKey, PathBuf>,
    // Requests already sent. A `RefCell` so the image helpers work from
    // `&self` inside `render`, where views only have a shared borrow.
    requested_images: RefCell<HashSet<ImageKey>>,
}

impl AppState {
    /// Creates the state with the settings loaded at startup. `startup_notes`
    /// become toasts (for example "settings file is invalid").
    pub fn new(settings: Settings, commands: Commands, startup_notes: Vec<Notification>) -> Self {
        let mut state = AppState {
            commands,
            page: Page::Home,
            back: Vec::new(),
            forward: Vec::new(),
            connection: ConnectionState::Disconnected,
            summoner: None,
            ranked: None,
            solo_rank: None,
            phase: GameflowPhase::None,
            champ_select: None,
            last_import: None,
            match_history: None,
            end_of_game: None,
            live_game: None,
            static_data: None,
            crawler: None,
            lookup: LookupState::Idle,
            lookup_sent: None,
            champion: ChampionState::default(),
            tier_lists: HashMap::new(),
            tier_lists_loading: HashSet::new(),
            settings,
            notifications: VecDeque::new(),
            next_toast_id: 0,
            images: HashMap::new(),
            requested_images: RefCell::new(HashSet::new()),
        };
        for note in startup_notes {
            state.push_toast(note.level, note.message);
        }
        state
    }

    /// Applies one engine event.
    pub fn apply(&mut self, event: EngineEvent, cx: &mut Context<Self>) {
        match event {
            EngineEvent::Connection(connection) => {
                if connection == ConnectionState::Disconnected {
                    self.summoner = None;
                    self.ranked = None;
                    self.solo_rank = None;
                    self.champ_select = None;
                    self.match_history = None;
                    self.phase = GameflowPhase::None;
                }
                self.connection = connection;
            }
            EngineEvent::Summoner(summoner) => self.summoner = Some(summoner),
            EngineEvent::Ranked(ranked) => {
                self.solo_rank = RankView::solo_from_lcu(&ranked);
                self.ranked = Some(ranked);
            }
            EngineEvent::GameflowPhase(phase) => {
                if phase != self.phase {
                    // Auto-navigation: the engine has no setting for this,
                    // so it always happens, once per phase change.
                    match phase {
                        GameflowPhase::ChampSelect => self.navigate(Page::ChampSelect, cx),
                        GameflowPhase::InProgress => self.navigate(Page::LiveGame, cx),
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
            EngineEvent::MatchHistory(history) => self.match_history = Some(history),
            EngineEvent::EndOfGame(eog) => self.end_of_game = Some(eog),
            EngineEvent::LiveGame(snapshot) => self.live_game = snapshot,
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
            }
            EngineEvent::ImageReady { kind, name, path } => {
                self.images.insert((kind, name), path);
            }
            EngineEvent::CrawlerProgress(progress) => self.crawler = Some(progress),
            EngineEvent::SummonerLookup(result) => {
                let sent = self.lookup_sent.take();
                match lookup_answer(&self.lookup, sent, self.settings.platform) {
                    LookupAnswer::Show(platform) => {
                        self.lookup = match result {
                            Ok(profile) => LookupState::Found(profile, platform),
                            Err(e) => LookupState::Failed(e),
                        };
                    }
                    LookupAnswer::SendWanted => self.send_lookup(),
                    LookupAnswer::Drop => {}
                }
            }
            EngineEvent::ChampionBuild(view) => {
                if self.champion.answers_selection(&view) {
                    self.champion.loading = false;
                    self.champion.build = Some(view);
                }
            }
            EngineEvent::TierList {
                role,
                patch,
                entries,
                source,
                counters,
                note,
            } => {
                self.tier_lists_loading.remove(&role);
                self.tier_lists.insert(
                    role,
                    TierList {
                        patch,
                        entries,
                        source,
                        counters,
                        note,
                    },
                );
            }
            EngineEvent::Settings(settings) => self.settings = *settings,
            EngineEvent::Notification(note) => self.push_toast(note.level, note.message),
        }
        cx.notify();
    }

    // ------------------------------------------------------------ navigation

    /// Shows `page` and records the current page in the back history.
    pub fn navigate(&mut self, page: Page, cx: &mut Context<Self>) {
        if page == self.page {
            return;
        }
        self.back.push(self.page);
        self.forward.clear();
        self.page = page;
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
        if let Some(page) = self.back.pop() {
            self.forward.push(self.page);
            self.page = page;
            cx.notify();
        }
    }

    /// Goes to the next page after [`AppState::go_back`].
    pub fn go_forward(&mut self, cx: &mut Context<Self>) {
        if let Some(page) = self.forward.pop() {
            self.back.push(self.page);
            self.page = page;
            cx.notify();
        }
    }

    // ------------------------------------------------------------ requests

    /// Loads a champion's build page and shows the Champions page.
    /// `role: None` lets the engine pick the most played role.
    pub fn open_champion(&mut self, champion_id: i64, role: Option<Role>, cx: &mut Context<Self>) {
        self.champion.selected = Some((champion_id, role));
        self.champion.loading = true;
        self.commands
            .send(Command::LoadChampionBuild { champion_id, role });
        self.navigate(Page::Champions, cx);
        cx.notify();
    }

    /// Looks up a player by Riot ID (`Name#TAG`).
    pub fn lookup_summoner(&mut self, riot_id: &str, cx: &mut Context<Self>) {
        let riot_id = riot_id.trim();
        if riot_id.is_empty() {
            return;
        }
        self.lookup = LookupState::Loading(riot_id.to_owned());
        // With a lookup in flight, this one is sent when that answer
        // arrives (see the `SummonerLookup` arm of `apply`).
        if self.lookup_sent.is_none() {
            self.send_lookup();
        }
        cx.notify();
    }

    /// Sends the lookup in `LookupState::Loading` with the current platform.
    /// Settings changes go to the engine on the same channel first, so the
    /// engine uses this platform too.
    fn send_lookup(&mut self) {
        let LookupState::Loading(riot_id) = &self.lookup else {
            return;
        };
        let riot_id = riot_id.clone();
        self.lookup_sent = Some((riot_id.clone(), self.settings.platform));
        self.commands.send(Command::LookupSummoner { riot_id });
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
        self.settings = settings.clone();
        self.commands
            .send(Command::UpdateSettings(Box::new(settings)));
        cx.notify();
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
        let mut parts = Vec::new();
        if report.runes {
            parts.push("runes");
        }
        if report.items {
            parts.push("items");
        }
        if report.spells {
            parts.push("spells");
        }
        let who = if report.champion_name.is_empty() {
            "the build".to_owned()
        } else {
            report.champion_name.clone()
        };
        if !parts.is_empty() {
            self.push_toast(
                NotificationLevel::Info,
                format!("Imported {} for {who}", parts.join(", ")),
            );
        }
        for problem in &report.problems {
            self.push_toast(NotificationLevel::Warning, problem.clone());
        }
    }

    /// Called every second by the bridge: expires toasts and re-renders
    /// while a countdown is visible.
    fn tick(&mut self, cx: &mut Context<Self>) {
        let before = self.notifications.len();
        self.notifications
            .retain(|t| t.created.elapsed() < TOAST_LIFETIME);
        let countdown = self.champ_select.is_some() || self.live_game.is_some();
        if countdown || self.notifications.len() != before {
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

    /// True when connected to the League Client.
    pub fn connected(&self) -> bool {
        matches!(self.connection, ConnectionState::Connected { .. })
    }

    /// Riot ID (`Name#TAG`) of the logged-in summoner, else the legacy
    /// display name.
    pub fn summoner_name(&self) -> Option<String> {
        let s = self.summoner.as_ref()?;
        if !s.game_name.is_empty() {
            if s.tag_line.is_empty() {
                Some(s.game_name.clone())
            } else {
                Some(format!("{}#{}", s.game_name, s.tag_line))
            }
        } else if !s.display_name.is_empty() {
            Some(s.display_name.clone())
        } else {
            None
        }
    }

    /// Current patch (`"26.23"`) from Data Dragon, once loaded.
    pub fn patch(&self) -> Option<String> {
        self.static_data
            .as_ref()
            .map(|d| rl_engine::ddragon::patch_of(&d.version))
    }

    /// Champion display name by key.
    pub fn champion_name(&self, champion_id: i64) -> Option<&str> {
        self.static_data
            .as_ref()?
            .champion(champion_id)
            .map(|c| c.name.as_str())
    }

    // ------------------------------------------------------------ images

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
        if self.static_data.is_some() && self.requested_images.borrow_mut().insert(key) {
            self.commands.send(Command::FetchImage {
                kind,
                name: name.to_owned(),
            });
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

/// What to do with a `SummonerLookup` answer.
#[derive(Debug, PartialEq)]
enum LookupAnswer {
    /// Show it; the player was looked up on this platform.
    Show(Platform),
    /// It answers an older search: drop it and send the wanted one.
    SendWanted,
    /// Nothing wants it.
    Drop,
}

/// Decides what to do with a lookup answer. `sent` is the request it
/// answers, `None` for an answer nobody asked for (demo startup data).
fn lookup_answer(
    lookup: &LookupState,
    sent: Option<(String, Platform)>,
    platform: Platform,
) -> LookupAnswer {
    match (lookup, sent) {
        (LookupState::Loading(wanted), Some((riot_id, sent_platform))) => {
            if *wanted == riot_id && sent_platform == platform {
                LookupAnswer::Show(sent_platform)
            } else {
                LookupAnswer::SendWanted
            }
        }
        (LookupState::Loading(_), None) => LookupAnswer::Drop,
        (_, sent) => LookupAnswer::Show(sent.map_or(platform, |(_, p)| p)),
    }
}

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

    #[test]
    fn late_build_for_an_earlier_selection_is_ignored() {
        let champion = ChampionState {
            selected: Some((222, None)),
            loading: true,
            build: None,
        };
        // Ahri (103) was opened first; its answer arrives after Jinx's.
        assert!(!champion.answers_selection(&view(103, Some(Role::Middle))));
        assert!(champion.answers_selection(&view(222, Some(Role::Bottom))));

        let champion = ChampionState {
            selected: Some((103, Some(Role::Middle))),
            ..champion
        };
        // A late answer to `(103, None)` that resolved to another role.
        assert!(!champion.answers_selection(&view(103, Some(Role::Top))));
        assert!(champion.answers_selection(&view(103, Some(Role::Middle))));

        let nothing = ChampionState::default();
        assert!(!nothing.answers_selection(&view(103, None)));
    }

    #[test]
    fn lookup_answer_matches_the_wanted_search() {
        let loading = |id: &str| LookupState::Loading(id.to_owned());
        let sent = |id: &str, p| Some((id.to_owned(), p));
        let euw = Platform::Euw1;
        let na = Platform::Na1;

        assert_eq!(
            lookup_answer(&loading("B#2"), sent("B#2", euw), euw),
            LookupAnswer::Show(euw)
        );
        // The user searched again while "A#1" was in flight.
        assert_eq!(
            lookup_answer(&loading("B#2"), sent("A#1", euw), euw),
            LookupAnswer::SendWanted
        );
        // The region changed while the lookup was in flight.
        assert_eq!(
            lookup_answer(&loading("A#1"), sent("A#1", euw), na),
            LookupAnswer::SendWanted
        );
        // Demo startup data: shown under the current region.
        assert_eq!(
            lookup_answer(&LookupState::Idle, None, na),
            LookupAnswer::Show(na)
        );
        assert_eq!(
            lookup_answer(&loading("A#1"), None, euw),
            LookupAnswer::Drop
        );
    }
}
