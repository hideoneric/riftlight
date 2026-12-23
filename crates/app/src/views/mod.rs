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
//!    the state changes. There are two exceptions. A page that shows
//!    `crawler` also subscribes to
//!    [`CrawlerUpdated`](crate::state::CrawlerUpdated). A view that shows
//!    more of `live_game` than whether it is `Some` also subscribes to
//!    [`LiveUpdated`](crate::state::LiveUpdated), because a new snapshot
//!    every second would otherwise redraw the whole page.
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
//!    To draw a file yourself, use
//!    [`sized_img(path)`](crate::sized_image::sized_img), not gpui's
//!    `img(path)`: `img` decodes the file at full size, which for a loading
//!    screen or splash art costs several MB of RAM and GPU memory however
//!    small it is drawn. `sized_img` decodes it at its laid out size.
//!
//! 6. **Look.** Use [`crate::theme`] constants for every color, size and
//!    spacing (they equal the palette in docs/ARCHITECTURE.md and the
//!    tokens in docs/UI_REFERENCE.md; a test checks both), and
//!    [`crate::components`] for the shared pieces of UI_REFERENCE:
//!    - page structure: `PageHeader` (breadcrumb, portrait, two-tone
//!      title, description, updated line, right-hand actions) and
//!      `tab_bar` (accent bar under the selected tab). The title bar and
//!      nav row show no page title, so every page starts with a
//!      `PageHeader` or its own header row.
//!    - filters: `segmented` (text segments), `role_segmented` /
//!      `icon_segmented` (45x36 icon groups), `dropdown_button` (36px
//!      trigger with caret), `TextInput`.
//!    - stats: `stat_strip` + `stat_cell` + `stat_value` (the 82px strip),
//!      `wr_chip`, `count_label` ("47,363 GAMES"), `progress_bar`,
//!      `dashed_bar`, and `tabular` for number columns and countdowns.
//!    - tables: `TableColumn`, `table_header` (34px, sortable),
//!      `table_row` (59px, divider, hover).
//!    - badges and images: `rank_emblem`, `champion_icon`, `avatar`, `item_icon`, `rune_icon`, `role_icon`.
//!    - states: `skeleton` (loading), `empty_state`, `error_state` (with
//!      Retry).
//!    - text: `two_tone`, `micro_text`, `truncate_chars`, `truncate_width`
//!      (gpui 0.2's `truncate()` draws no ellipsis).
//!
//!    The build card is [`build_widget::build_card_full`], and build
//!    variant rows are `build_widget::build_list_row`; the match card is
//!    [`match_row::match_card`]. Add a component to `components.rs` (not in
//!    the page) only when two pages need it. The shell already wraps the
//!    page in a vertical scroll area, centered at `theme::PAGE_MAX_WIDTH`
//!    with `theme::PAGE_PADDING` on top, so a page renders a plain
//!    `div().flex().flex_col()`.
//!
//! 7. **Element ids.** Ids must be unique within a page. Prefix them with
//!    the page name (`"home-refresh"`, `("champ-row", index)`).
//!
//! 8. **Timers.** The state does not notify on a clock. During a game the
//!    engine sends a live game snapshot every second, so anything computed
//!    from the game clock stays current. A countdown computed from
//!    `Instant::now()` needs its own timer in the page that shows it.
//!
//! 9. **Routes.** A [`Page`] variant may carry a small `Copy` sub-route
//!    (a tab or mode). Every value of one variant maps to the same page
//!    entity, which reads the sub-route with `state.route(..)` in `render`
//!    (not `state.page`: while the next page loads hidden, the page on
//!    screen keeps its own tab). Switching tabs goes through
//!    `state.navigate`, so back and forward work for tabs too.
//!
//! 10. **Page switches.** A new page stays hidden until it builds no
//!     loading placeholders (`components::delayed`) or loading images, for
//!     at most 100 ms, and the old page stays on screen meanwhile (`PageHost`
//!     in `app_view.rs`). Build a placeholder only when it is drawn: one
//!     built and dropped still marks the page as loading. Tabs of one page wait the same way: the view is
//!     drawn twice, the tab on screen and a hidden copy of the next tab.
//!     Code in `render` that resets view state on a tab change must skip
//!     the hidden copy (`components::drawing_hidden`). A page that shows
//!     nothing while it loads would switch at once, so every loading state
//!     uses skeletons.

pub mod articles;
pub mod augments;
pub mod backdrop;
pub mod build_widget;
pub mod champ_select;
pub mod champion;
pub mod champion_stats;
pub mod changelog;
pub mod charts;
pub mod classic;
pub mod content_ui;
pub mod dialogs;
pub mod feedback;
pub mod language;
pub mod live_game;
pub mod match_detail;
pub mod match_row;
pub mod onboarding;
pub mod overlay;
pub mod overlay_widgets;
pub mod post_game;
pub mod profile;
pub mod settings;
pub mod stats_common;
pub mod support;
pub mod tier_list;

use gpui::{AnyView, App, AppContext, Entity};

use crate::state::AppState;

/// Tabs of a player profile.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ProfileTab {
    /// Ranks, champion performance and the match list.
    Overview,
    /// Champions grouped by role.
    ChampionPool,
    /// LP over time.
    LpHistory,
}

/// Tabs of the match details page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MatchTab {
    /// Both teams' scoreboards.
    Overview,
    /// Per-player stat table.
    Stats,
    /// Event timeline.
    Timeline,
    /// Gold, CS, level and damage graphs.
    Graphs,
    /// Win probability over time.
    WinProbability,
}

/// Game modes that have their own tier list, stats and champion builds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GameMode {
    /// Ranked solo/duo on Summoner's Rift.
    Ranked,
    /// ARAM Mayhem (ARAM with augments).
    AramMayhem,
    /// League Classic (the classic-rules rotating mode).
    LeagueClassic,
    /// ARAM.
    Aram,
    /// Ultra Rapid Fire.
    Urf,
    /// Arena (2v2v2v2).
    Arena,
    /// Arena 3v3.
    Arena3v3,
}

impl GameMode {
    /// Short name ("Ranked Solo Duo", "ARAM Mayhem", ...).
    pub fn name(self) -> &'static str {
        match self {
            GameMode::Ranked => "Ranked Solo Duo",
            GameMode::AramMayhem => "ARAM Mayhem",
            GameMode::LeagueClassic => "League Classic",
            GameMode::Aram => "ARAM",
            GameMode::Urf => "URF",
            GameMode::Arena => "Arena",
            GameMode::Arena3v3 => "Arena 3v3",
        }
    }
}

/// Tabs of the champion stats tables (the Champions menu).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StatsTab {
    /// Stats of one game mode.
    Mode(GameMode),
    /// Mastery leaderboard stats.
    Mastery,
    /// Duo synergies.
    Synergies,
}

/// Tabs of a champion's page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ChampionTab {
    /// Build for a game mode (Ranked is the "Build" tab).
    Build(GameMode),
    /// Builds of professional players.
    ProBuilds,
    /// Builds of one-trick players.
    OneTricks,
    /// Strong and weak matchups.
    Counters,
    /// Best duo partners.
    Synergies,
    /// Abilities and skill order.
    Abilities,
    /// Custom item set builder.
    ItemBuilder,
}

/// League Classic data pages.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ClassicTab {
    /// Champion grid.
    Champions,
    /// Item list.
    Items,
    /// Mastery trees.
    Masteries,
    /// Rune list.
    Runes,
}

/// Augment pages.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AugmentsTab {
    /// ARAM Mayhem augment tier list.
    AramMayhem,
    /// ARAM Mayhem augment patch changes.
    AramMayhemUpdate,
    /// Arena augment tier list.
    Arena,
}

/// Article list filters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ArticleFilter {
    /// Every article.
    All,
    /// News only.
    News,
    /// Guides only.
    Guides,
}

/// A page of the main window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Page {
    /// A player profile: the logged-in player, or the last looked-up one.
    Profile(ProfileTab),
    /// Details of the selected match.
    MatchDetail(MatchTab),
    /// Champion stats tables (Champions menu).
    ChampionStats(StatsTab),
    /// Tier list of a game mode.
    TierList(GameMode),
    /// The selected champion's page.
    Champion(ChampionTab),
    /// League Classic data pages.
    Classic(ClassicTab),
    /// Augment tier lists.
    Augments(AugmentsTab),
    /// Article list.
    Articles(ArticleFilter),
    /// One article, by index into the article list.
    Article(usize),
    /// Live champion select.
    ChampSelect,
    /// Live game scoreboard and timers.
    LiveGame,
    /// Help and contact.
    Support,
}

impl Page {
    /// The start page.
    pub const HOME: Page = Page::Profile(ProfileTab::Overview);

    /// True when one page view draws both pages (tabs of one page, or the
    /// article list and an article), as in [`Pages::view`].
    pub fn same_view(self, other: Page) -> bool {
        let key = |p: Page| match p {
            Page::Article(_) => std::mem::discriminant(&Page::Articles(ArticleFilter::All)),
            p => std::mem::discriminant(&p),
        };
        key(self) == key(other)
    }
}

/// One entity per page, created once by the root view. Cloning copies the
/// handles, not the pages.
#[derive(Clone)]
pub struct Pages {
    profile: Entity<profile::ProfilePage>,
    match_detail: Entity<match_detail::MatchDetailPage>,
    champ_select: Entity<champ_select::ChampSelectPage>,
    champion: Entity<champion::ChampionPage>,
    champion_stats: Entity<champion_stats::ChampionStatsPage>,
    tier_list: Entity<tier_list::TierListPage>,
    live_game: Entity<live_game::LiveGamePage>,
    settings: Entity<settings::SettingsPage>,
    support: Entity<support::SupportPage>,
    changelog: Entity<changelog::ChangelogDialog>,
    feedback: Entity<feedback::FeedbackDialog>,
    onboarding: Entity<onboarding::OnboardingDialog>,
    classic: Entity<classic::ClassicPage>,
    augments: Entity<augments::AugmentsPage>,
    articles: Entity<articles::ArticlesPage>,
}

impl Pages {
    /// Creates every page.
    pub fn new(state: &Entity<AppState>, cx: &mut App) -> Self {
        Pages {
            profile: cx.new(|cx| profile::ProfilePage::new(state.clone(), cx)),
            match_detail: cx.new(|cx| match_detail::MatchDetailPage::new(state.clone(), cx)),
            champ_select: cx.new(|cx| champ_select::ChampSelectPage::new(state.clone(), cx)),
            champion: cx.new(|cx| champion::ChampionPage::new(state.clone(), cx)),
            champion_stats: cx.new(|cx| champion_stats::ChampionStatsPage::new(state.clone(), cx)),
            tier_list: cx.new(|cx| tier_list::TierListPage::new(state.clone(), cx)),
            live_game: cx.new(|cx| live_game::LiveGamePage::new(state.clone(), cx)),
            settings: cx.new(|cx| settings::SettingsPage::new(state.clone(), cx)),
            support: cx.new(|cx| support::SupportPage::new(state.clone(), cx)),
            changelog: cx.new(|cx| changelog::ChangelogDialog::new(state.clone(), cx)),
            feedback: cx.new(|cx| feedback::FeedbackDialog::new(state.clone(), cx)),
            onboarding: cx.new(|cx| onboarding::OnboardingDialog::new(state.clone(), cx)),
            classic: cx.new(|cx| classic::ClassicPage::new(state.clone(), cx)),
            augments: cx.new(|cx| augments::AugmentsPage::new(state.clone(), cx)),
            articles: cx.new(|cx| articles::ArticlesPage::new(state.clone(), cx)),
        }
    }

    /// The settings view, drawn inside the settings dialog.
    pub fn settings(&self) -> AnyView {
        self.settings.clone().into()
    }

    /// The changelog dialog content.
    pub fn changelog(&self) -> AnyView {
        self.changelog.clone().into()
    }

    /// The feedback dialog content.
    pub fn feedback(&self) -> AnyView {
        self.feedback.clone().into()
    }

    /// The first-run setup dialog content.
    pub fn onboarding(&self) -> AnyView {
        self.onboarding.clone().into()
    }

    /// The view to render for `page`.
    pub fn view(&self, page: Page) -> AnyView {
        match page {
            Page::Profile(_) => self.profile.clone().into(),
            Page::MatchDetail(_) => self.match_detail.clone().into(),
            Page::ChampionStats(_) => self.champion_stats.clone().into(),
            Page::TierList(_) => self.tier_list.clone().into(),
            Page::Champion(_) => self.champion.clone().into(),
            Page::ChampSelect => self.champ_select.clone().into(),
            Page::LiveGame => self.live_game.clone().into(),
            Page::Classic(_) => self.classic.clone().into(),
            Page::Augments(_) => self.augments.clone().into(),
            Page::Articles(_) | Page::Article(_) => self.articles.clone().into(),
            Page::Support => self.support.clone().into(),
        }
    }
}

/// Overlays that have a Customize page in settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OverlayKind {
    /// CS, gold and KDA benchmarks.
    Benchmarking,
    /// Jungle clear route.
    JunglePathing,
    /// Camp and inhibitor timers on the minimap.
    MinimapTimers,
    /// Objective spawn alerts.
    ObjectiveNotifications,
    /// Skill order reminder.
    SkillOrder,
}

/// Sections of the settings dialog.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SettingsTab {
    /// App-wide settings.
    App,
    /// League of Legends settings (imports, champ select, API key).
    League,
    /// The overlay list.
    Overlays,
    /// One overlay's options.
    Overlay(OverlayKind),
    /// Accounts seen on this computer and app data.
    Account,
}

/// Dialogs drawn over the page. They are not part of back and forward
/// history.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Modal {
    /// The settings dialog.
    Settings(SettingsTab),
    /// Full search (Ctrl K).
    Search,
    /// What changed in each version.
    Changelog,
    /// Feedback and bug report form.
    Feedback,
    /// Language picker.
    Language,
    /// First-run setup (see `views/onboarding.rs`).
    Onboarding,
}
