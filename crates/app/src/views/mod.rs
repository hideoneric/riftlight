//! Pages of the main window and the overlay window's content.
//!
//! # Conventions for page authors
//!
//! Each page lives in its own file and is owned by one person at a time.
//! Keep to these rules so pages stay consistent and the shell does not need
//! changes when a page grows.
//!
//! 1. **Shape.** A page is a gpui view:
//!    ```ignore
//!    pub struct HomePage {
//!        state: Entity<AppState>,
//!        _observe: Subscription,
//!        // page-local UI state: selected tab, text inputs, scroll handles...
//!    }
//!    impl HomePage {
//!        pub fn new(state: Entity<AppState>, cx: &mut Context<Self>) -> Self {
//!            let _observe = cx.observe(&state, |_, _, cx| cx.notify());
//!            Self { state, _observe }
//!        }
//!    }
//!    impl Render for HomePage { ... }
//!    ```
//!    The constructor signature `new(Entity<AppState>, &mut Context<Self>)`
//!    is fixed: [`Pages::new`] calls it once at startup and keeps the
//!    entity for the life of the window, so page-local state survives
//!    navigation. Do not create pages anywhere else.
//!
//! 2. **Reading data.** Everything the engine reports lives in
//!    [`AppState`]. In `render`, call `let state = self.state.read(cx);`
//!    and read its public fields (`summoner`, `solo_rank`, `champ_select`,
//!    `live_game`, `static_data`, `tier_lists`, ...). Never cache engine
//!    data in the page; the observe subscription re-renders the page when
//!    the state changes.
//!
//! 3. **Sending commands.** Engine work goes through
//!    [`Commands`](crate::state::Commands), a cheap
//!    cloneable handle: `state.commands.send(Command::Refresh)`. Clone it
//!    into click handlers:
//!    ```ignore
//!    let commands = state.commands.clone();
//!    button("refresh", "Refresh", ButtonStyle::Secondary)
//!        .on_click(move |_, _, _| commands.send(Command::Refresh))
//!    ```
//!    Prefer the [`AppState`] helpers when one exists, because they also
//!    record the pending request: `open_champion`, `lookup_summoner`,
//!    `load_tier_list`, `update_settings`, `notify_user`. Call them with
//!    `self.state.update(cx, |state, cx| state.open_champion(id, None, cx))`.
//!
//! 4. **Navigation.** Call `state.navigate(Page::Champions, cx)` (inside
//!    `self.state.update`). The shell keeps back and forward history and
//!    switches to Champion Select and Live Game by itself when the client
//!    enters those phases.
//!
//! 5. **Images.** Ask the state for a local file:
//!    `state.champion_image(champion_id)`, `item_image`, `spell_image`,
//!    `rune_image`, `profile_icon_image`. They return `None` until the file
//!    is on disk and request the download the first time. Pass the result
//!    to the components in [`crate::components`] (`champion_icon`,
//!    `item_icon`, `rune_icon`, ...), which draw a placeholder for `None`.
//!
//! 6. **Look.** Use [`crate::theme`] constants for every color, size and
//!    spacing (they equal the palette in docs/ARCHITECTURE.md and the
//!    tokens in docs/UI_REFERENCE.md; a test checks both), and
//!    [`crate::components`] for the shared pieces of UI_REFERENCE:
//!    - page structure: `PageHeader` (breadcrumb, 64px portrait, two-tone
//!      title, description, updated line, right-hand actions) and
//!      `tab_bar` (accent bar under the selected tab). The top bar shows
//!      no page title, so every page starts with a `PageHeader` or its own
//!      header row.
//!    - filters: `segmented` (`SegmentStyle::Group` for filter rows,
//!      `SegmentStyle::Pill` for the build list sort), `role_segmented` /
//!      `icon_segmented` (45x36 icon groups), `dropdown_button` (36px
//!      trigger with caret), `TextInput`.
//!    - stats: `stat_strip` + `stat_cell` + `stat_value` (the 82px strip),
//!      `wr_chip`, `count_label` ("47,363 GAMES"), `progress_bar`,
//!      `dashed_bar`, and `tabular` for number columns and countdowns.
//!    - tables: `TableColumn`, `table_header` (34px, sortable),
//!      `table_row` (59px, divider, hover), `selected_row` (accent bar and
//!      tint for the selected list row).
//!    - badges and images: `tier_badge`, `rank_emblem`, `rank_label`,
//!      `champion_icon`, `avatar`, `item_icon`, `rune_icon`, `role_icon`.
//!    - states: `skeleton` (loading), `empty_state`, `error_state` (with
//!      Retry).
//!    - text: `two_tone`, `micro_text`, `truncate_chars` (gpui 0.2's
//!      `truncate()` draws no ellipsis).
//!
//!    The build card is [`build_widget::build_card_with_list`] (pass a
//!    `build_list` of `build_list_row`s for variants, or `None`); the
//!    match card is [`match_row::match_row`], stacked with
//!    `theme::MATCH_CARD_GAP`. Add a component to `components.rs` (not in
//!    the page) only when two pages need it. The shell already wraps the
//!    page in a vertical scroll area with a 1280px maximum width and 24px
//!    padding, so a page renders a plain `div().flex().flex_col()`.
//!
//! 7. **Element ids.** Ids must be unique within a page. Prefix them with
//!    the page name (`"home-refresh"`, `("champ-row", index)`).
//!
//! 8. **Timers.** The state notifies once per second while champ select or
//!    a live game is active, so countdowns computed from `Instant::now()` or
//!    the game clock stay current without a page-level timer.

pub mod build_widget;
pub mod champ_select;
pub mod champions;
pub mod home;
pub mod live_game;
pub mod match_row;
pub mod overlay;
pub mod search;
pub mod settings;

use gpui::{AnyView, App, AppContext, Entity};

use crate::assets::icons;
use crate::state::AppState;

/// A page of the main window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Page {
    /// Profile, ranks and recent matches of the logged-in player.
    Home,
    /// Live champion select.
    ChampSelect,
    /// Tier list and champion builds.
    Champions,
    /// Live game scoreboard and timers.
    LiveGame,
    /// Summoner search by Riot ID.
    Search,
    /// App settings.
    Settings,
}

impl Page {
    /// Pages in the sidebar's top group, in order. Settings sits at the
    /// bottom of the sidebar on its own.
    pub const MAIN: [Page; 5] = [
        Page::Home,
        Page::ChampSelect,
        Page::Champions,
        Page::LiveGame,
        Page::Search,
    ];

    /// Title shown in the top bar and the sidebar tooltip.
    pub fn title(self) -> &'static str {
        match self {
            Page::Home => "Home",
            Page::ChampSelect => "Champion Select",
            Page::Champions => "Champions",
            Page::LiveGame => "Live Game",
            Page::Search => "Summoner Search",
            Page::Settings => "Settings",
        }
    }

    /// Sidebar icon.
    pub fn icon(self) -> &'static str {
        match self {
            Page::Home => icons::HOME,
            Page::ChampSelect => icons::SWORDS,
            Page::Champions => icons::GRID,
            Page::LiveGame => icons::RADAR,
            Page::Search => icons::SEARCH,
            Page::Settings => icons::GEAR,
        }
    }

    /// Stable element id for this page's sidebar item.
    pub fn id(self) -> &'static str {
        match self {
            Page::Home => "nav-home",
            Page::ChampSelect => "nav-champ-select",
            Page::Champions => "nav-champions",
            Page::LiveGame => "nav-live-game",
            Page::Search => "nav-search",
            Page::Settings => "nav-settings",
        }
    }
}

/// One entity per page, created once by the root view.
pub struct Pages {
    home: Entity<home::HomePage>,
    champ_select: Entity<champ_select::ChampSelectPage>,
    champions: Entity<champions::ChampionsPage>,
    live_game: Entity<live_game::LiveGamePage>,
    search: Entity<search::SearchPage>,
    settings: Entity<settings::SettingsPage>,
}

impl Pages {
    /// Creates every page.
    pub fn new(state: &Entity<AppState>, cx: &mut App) -> Self {
        Pages {
            home: cx.new(|cx| home::HomePage::new(state.clone(), cx)),
            champ_select: cx.new(|cx| champ_select::ChampSelectPage::new(state.clone(), cx)),
            champions: cx.new(|cx| champions::ChampionsPage::new(state.clone(), cx)),
            live_game: cx.new(|cx| live_game::LiveGamePage::new(state.clone(), cx)),
            search: cx.new(|cx| search::SearchPage::new(state.clone(), cx)),
            settings: cx.new(|cx| settings::SettingsPage::new(state.clone(), cx)),
        }
    }

    /// The view to render for `page`.
    pub fn view(&self, page: Page) -> AnyView {
        match page {
            Page::Home => self.home.clone().into(),
            Page::ChampSelect => self.champ_select.clone().into(),
            Page::Champions => self.champions.clone().into(),
            Page::LiveGame => self.live_game.clone().into(),
            Page::Search => self.search.clone().into(),
            Page::Settings => self.settings.clone().into(),
        }
    }
}
