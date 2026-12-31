//! Root view of the main window: title bar, nav row, the current page, the
//! dialog layer and the toast stack.
//!
//! Layout (docs/UI_REFERENCE.md, "App shell"):
//! ```text
//! column
//!   title bar 40px: wordmark and version | back, forward, reload, settings,
//!                   search field, language, bug report, changelog | window
//!                   controls (client-side decorations only)
//!   nav row   40px: aligned with the page column: game badge, overlay
//!                   toggle, profile switcher, then the menus (Champions,
//!                   Tier List, League Classic, ARAM Mayhem, New Dawn, Arena,
//!                   Articles, Overlays, Settings). Menus open on hover.
//!   content   scrolls; the page is centered at theme::PAGE_MAX_WIDTH
//! live banner bottom center while a game runs and another page is open
//! dialogs     over everything, with a dark backdrop (views::dialogs)
//! toasts      top right, under the nav row
//! ```
//! The search field in the title bar opens the search dialog; Ctrl K (Cmd
//! K on macOS) opens it from anywhere and Escape closes any dialog. The
//! root holds keyboard focus whenever nothing inside it does, because gpui
//! sends key bindings only along the path to the focused element. The
//! mouse's back and forward buttons move through the page history.
//!
//! The root view also opens and closes the overlay window when "overlay
//! enabled" and "in a game" change.

use std::cell::Cell;
use std::collections::HashSet;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, AnyView, App, BoxShadow, Context, Decorations, Element, ElementId, Entity,
    FocusHandle, GlobalElementId, ImageCache, ImageCacheError, InspectorElementId, IntoElement,
    KeyBinding, LayoutId, MouseButton, NavigationDirection, Pixels, Point, Render, RenderImage,
    Resource, RetainAllImageCache, SharedString, StyleRefinement, Subscription, Window,
    WindowControlArea, actions, deferred, div, image_cache, linear_color_stop, linear_gradient,
    point, prelude::*, px, relative,
};

use rl_engine::lcu::GameflowPhase;

use crate::assets::icons;
use crate::components::{
    TextInput, TextInputEvent, avatar, icon, scroll_container, tabular, toast_stack, tooltip,
};
use crate::overlay;
use crate::state::{AppState, LiveUpdated};
use crate::theme;
use crate::views::backdrop::backdrop;
use crate::views::{
    AugmentsTab, ClassicTab, GameMode, Modal, Page, Pages, ProfileTab, SettingsTab, StatsTab,
    dialogs,
};

actions!(app_view, [OpenSearch, CloseDialog]);

/// Where a nav entry leads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    /// A page.
    Page(Page),
    /// A dialog.
    Modal(Modal),
}

/// One entry of the nav row.
struct NavEntry {
    label: &'static str,
    /// Drawn in gold with a "NEW" badge.
    highlight: bool,
    target: Target,
    menu: &'static [(&'static str, Target)],
}

const fn page(p: Page) -> Target {
    Target::Page(p)
}

/// The nav row, in order.
const NAV: [NavEntry; 9] = [
    NavEntry {
        label: "Champions",
        highlight: false,
        target: page(Page::ChampionStats(StatsTab::Mode(GameMode::Ranked))),
        menu: &[
            (
                "Ranked Solo/Duo Stats",
                page(Page::ChampionStats(StatsTab::Mode(GameMode::Ranked))),
            ),
            (
                "League Classic Champions",
                page(Page::Classic(ClassicTab::Champions)),
            ),
            (
                "Mastery Stats",
                page(Page::ChampionStats(StatsTab::Mastery)),
            ),
            (
                "Synergies Stats",
                page(Page::ChampionStats(StatsTab::Synergies)),
            ),
            (
                "ARAM Stats",
                page(Page::ChampionStats(StatsTab::Mode(GameMode::Aram))),
            ),
            (
                "URF Stats",
                page(Page::ChampionStats(StatsTab::Mode(GameMode::Urf))),
            ),
            (
                "Arena Stats",
                page(Page::ChampionStats(StatsTab::Mode(GameMode::Arena))),
            ),
            (
                "Arena 3v3",
                page(Page::ChampionStats(StatsTab::Mode(GameMode::Arena3v3))),
            ),
        ],
    },
    NavEntry {
        label: "Tier List",
        highlight: false,
        target: page(Page::TierList(GameMode::Ranked)),
        menu: &[
            (
                "Ranked Solo/Duo Tier List",
                page(Page::TierList(GameMode::Ranked)),
            ),
            (
                "ARAM Mayhem Tier List",
                page(Page::TierList(GameMode::AramMayhem)),
            ),
            (
                "League Classic Tier List",
                page(Page::TierList(GameMode::LeagueClassic)),
            ),
            ("ARAM Tier List", page(Page::TierList(GameMode::Aram))),
            ("URF Tier List", page(Page::TierList(GameMode::Urf))),
            ("Arena Tier List", page(Page::TierList(GameMode::Arena))),
            (
                "Arena 3v3 Tier List",
                page(Page::TierList(GameMode::Arena3v3)),
            ),
        ],
    },
    NavEntry {
        label: "League Classic",
        highlight: false,
        target: page(Page::TierList(GameMode::LeagueClassic)),
        menu: &[
            (
                "League Classic Tier List",
                page(Page::TierList(GameMode::LeagueClassic)),
            ),
            (
                "League Classic Champions",
                page(Page::Classic(ClassicTab::Champions)),
            ),
            (
                "League Classic Items",
                page(Page::Classic(ClassicTab::Items)),
            ),
            (
                "League Classic Masteries",
                page(Page::Classic(ClassicTab::Masteries)),
            ),
            (
                "League Classic Runes",
                page(Page::Classic(ClassicTab::Runes)),
            ),
        ],
    },
    NavEntry {
        label: "ARAM Mayhem",
        highlight: false,
        target: page(Page::TierList(GameMode::AramMayhem)),
        menu: &[
            (
                "ARAM Mayhem Tier List",
                page(Page::TierList(GameMode::AramMayhem)),
            ),
            (
                "ARAM Mayhem Augments Tier List",
                page(Page::Augments(AugmentsTab::AramMayhem)),
            ),
            (
                "ARAM Mayhem Augments Update",
                page(Page::Augments(AugmentsTab::AramMayhemUpdate)),
            ),
        ],
    },
    NavEntry {
        label: "New Dawn",
        highlight: true,
        target: page(Page::Article(0)),
        menu: &[],
    },
    NavEntry {
        label: "Arena",
        highlight: false,
        target: page(Page::TierList(GameMode::Arena)),
        menu: &[
            ("Arena Tier List", page(Page::TierList(GameMode::Arena))),
            (
                "Arena 3v3 Tier List",
                page(Page::TierList(GameMode::Arena3v3)),
            ),
            (
                "Arena Augments Tier List",
                page(Page::Augments(AugmentsTab::Arena)),
            ),
        ],
    },
    NavEntry {
        label: "Articles",
        highlight: false,
        target: page(Page::Articles(crate::views::ArticleFilter::All)),
        menu: &[
            (
                "All Articles",
                page(Page::Articles(crate::views::ArticleFilter::All)),
            ),
            (
                "News",
                page(Page::Articles(crate::views::ArticleFilter::News)),
            ),
            (
                "Guides",
                page(Page::Articles(crate::views::ArticleFilter::Guides)),
            ),
        ],
    },
    NavEntry {
        label: "Overlays",
        highlight: false,
        target: Target::Modal(Modal::Settings(SettingsTab::Overlays)),
        menu: &[],
    },
    NavEntry {
        label: "Settings",
        highlight: false,
        target: Target::Modal(Modal::Settings(SettingsTab::League)),
        menu: &[],
    },
];

/// Index into [`NAV`] of the entry that owns `page`, if any.
fn nav_owner(page: Page, modal: Option<Modal>) -> Option<usize> {
    if let Some(Modal::Settings(tab)) = modal {
        return Some(match tab {
            SettingsTab::Overlays | SettingsTab::Overlay(_) => 7,
            _ => 8,
        });
    }
    Some(match page {
        Page::ChampionStats(_) | Page::Champion(_) => 0,
        Page::TierList(GameMode::LeagueClassic) | Page::Classic(_) => 2,
        Page::TierList(GameMode::AramMayhem)
        | Page::Augments(AugmentsTab::AramMayhem | AugmentsTab::AramMayhemUpdate) => 3,
        Page::Article(0) => 4,
        Page::TierList(GameMode::Arena | GameMode::Arena3v3)
        | Page::Augments(AugmentsTab::Arena) => 5,
        Page::TierList(_) => 1,
        Page::Articles(_) | Page::Article(_) => 6,
        _ => return None,
    })
}

/// Whether the [`NAV`] entry `index` is marked as current: it owns `page`, or
/// its menu lists it. The Arena tier list marks "Tier List" and "Arena".
fn nav_current(index: usize, page: Page, modal: Option<Modal>) -> bool {
    nav_owner(page, modal) == Some(index)
        || (!matches!(modal, Some(Modal::Settings(_)))
            && NAV[index]
                .menu
                .iter()
                .any(|&(_, target)| target == Target::Page(page)))
}

/// The nav entry that leads back to a running draft or game, if any.
fn live_entry(state: &AppState) -> Option<(&'static str, Page)> {
    if state.in_game() || state.live_game.is_some() || state.live_roster.is_some() {
        Some(("Live Game", Page::LiveGame))
    } else if state.champ_select.is_some() {
        Some(("Champ Select", Page::ChampSelect))
    } else if state.end_of_game.is_some()
        && matches!(
            state.phase,
            GameflowPhase::WaitingForStats | GameflowPhase::PreEndOfGame | GameflowPhase::EndOfGame
        )
    {
        Some(("Post Game", Page::LiveGame))
    } else {
        None
    }
}

/// Height of a menu row.
const MENU_ROW_HEIGHT: f32 = 33.5;
/// Version shown next to the wordmark.
const VERSION: &str = concat!("v", env!("CARGO_PKG_VERSION"));

/// The main window's root view.
pub struct AppView {
    state: Entity<AppState>,
    pages: Pages,
    /// The page area, drawn as a cached view (see [`PageHost`]).
    page_host: Entity<PageHost>,
    /// Text field of the search dialog.
    search: Entity<TextInput>,
    /// Nav entry under the mouse.
    nav_hover: Option<usize>,
    /// Menu (by nav index) under the mouse.
    menu_hover: Option<usize>,
    /// Profile switcher menu is open.
    profiles_open: bool,
    /// Game switcher (behind the game badge) is open.
    games_open: bool,
    /// Keyboard focus of the root, so Ctrl K and Escape always arrive.
    focus: FocusHandle,
    _subscriptions: Vec<Subscription>,
}

impl AppView {
    /// Creates the root view and every page.
    pub fn new(state: Entity<AppState>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus);
        cx.bind_keys([
            KeyBinding::new("secondary-k", OpenSearch, None),
            KeyBinding::new("escape", CloseDialog, None),
        ]);
        let pages = Pages::new(&state, cx);
        let page_host = cx.new(|cx| PageHost::new(state.clone(), pages.clone(), cx));
        let search = cx.new(|cx| TextInput::new("Search...", cx).borderless());
        let observe = cx.observe(&state, |_, state, cx| {
            overlay::sync(&state, cx);
            cx.notify();
        });
        // Which overlay widgets show depends on the live snapshot, but the
        // main window does not, so a snapshot only syncs the overlays.
        let live = cx.subscribe(&state, |_, state, _: &LiveUpdated, cx| {
            overlay::sync(&state, cx);
        });
        let search_events = cx.subscribe(&search, |this, input, event, cx| {
            if *event == TextInputEvent::Submitted {
                let query = input.read(cx).text().trim().to_owned();
                dialogs::submit_search(&this.state, &query, cx);
                input.update(cx, |i, cx| i.clear(cx));
            }
            cx.notify();
        });
        let (nav_hover, profiles_open, games_open) = demo_menu();
        AppView {
            state,
            pages,
            page_host,
            search,
            nav_hover,
            menu_hover: None,
            profiles_open,
            games_open,
            focus,
            _subscriptions: vec![observe, live, search_events],
        }
    }

    fn go(&mut self, target: Target, cx: &mut Context<Self>) {
        self.nav_hover = None;
        self.menu_hover = None;
        self.profiles_open = false;
        self.games_open = false;
        self.state.update(cx, |s, cx| match target {
            Target::Page(page) => {
                s.set_modal(None, cx);
                s.navigate(page, cx);
            }
            Target::Modal(modal) => s.set_modal(Some(modal), cx),
        });
    }

    /// Starts loading the page behind a link the pointer is on, so it opens
    /// at once when clicked.
    fn load_ahead(&mut self, target: Target, cx: &mut Context<Self>) {
        if let Target::Page(page) = target {
            self.state.update(cx, |s, cx| s.set_prefetch(page, cx));
        }
    }

    fn open_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Ctrl+K must not replace the setup dialog: it has no way back.
        if self.state.read(cx).modal == Some(Modal::Onboarding) {
            return;
        }
        self.state
            .update(cx, |s, cx| s.set_modal(Some(Modal::Search), cx));
        self.search.read(cx).focus(window);
    }

    // ------------------------------------------------------------ title bar

    fn title_bar(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let state = self.state.read(cx);
        let (can_back, can_forward) = (state.can_go_back(), state.can_go_forward());
        // On Windows gpui hides the system title bar but reports server
        // decorations, so the window controls are drawn there too. Windows
        // moves the window and runs the controls itself through their
        // `window_control_area`; Linux needs `start_window_move`.
        let client_decorations = matches!(window.window_decorations(), Decorations::Client { .. });
        let own_controls = client_decorations || cfg!(target_os = "windows");
        let back_state = self.state.clone();
        let forward_state = self.state.clone();
        let refresh_commands = state.commands.clone();
        let update = state
            .update
            .clone()
            // A running download keeps its button, so the app never quits
            // to install without the user seeing why.
            .filter(|_| state.settings.check_for_updates || state.update_download.is_some());
        let update_download = state.update_download;
        let update_state = self.state.clone();
        let has_update = update.is_some();
        // macOS draws its own buttons over the left end of the title bar,
        // except in full screen, where it hides them.
        let mac_buttons = cfg!(target_os = "macos") && !window.is_fullscreen();
        let TitleBarLayout {
            left_padding,
            compact,
            shows_version,
        } = title_bar_layout(window.viewport_size().width, has_update, mac_buttons);
        let unread_notes = state.settings.changelog_seen != env!("CARGO_PKG_VERSION");

        let drag_area = move || {
            div()
                .flex_1()
                .h_full()
                .window_control_area(WindowControlArea::Drag)
                // The root's track_focus handler calls prevent_default on
                // mouse down, which cancels native Windows title bar actions.
                .when(cfg!(windows), |d| d.occlude())
                .when(client_decorations, |d| {
                    d.on_mouse_down(MouseButton::Left, |e, window, _| {
                        if e.click_count >= 2 {
                            window.zoom_window();
                        } else {
                            window.start_window_move();
                        }
                    })
                })
        };

        let search_field = div()
            .id("title-search")
            .flex_none()
            .w(px(448.))
            .h(px(28.))
            .flex()
            .items_center()
            .gap(px(8.))
            .pl(px(7.))
            .pr(px(5.))
            .rounded(px(8.))
            .bg(theme::TITLE_FIELD)
            .cursor_pointer()
            .hover(|s| s.bg(theme::MENU_HOVER))
            .on_click(cx.listener(|this, _, window, cx| this.open_search(window, cx)))
            .child(icon(
                icons::SEARCH,
                px(21.),
                theme::alpha(theme::SHADE2, 0.9),
            ))
            .child(
                div()
                    .flex_1()
                    .text_size(theme::META)
                    .font_weight(theme::MEDIUM)
                    .text_color(theme::SHADE2)
                    .child("Search Profiles (Name#Tag), Champions, etc."),
            )
            .child(
                div()
                    .flex()
                    .gap(px(4.))
                    .child(key_chip(if cfg!(target_os = "macos") {
                        "Cmd"
                    } else {
                        "Ctrl"
                    }))
                    .child(key_chip("K")),
            );

        let account_name = state
            .account()
            .map_or_else(|| "Offline".to_owned(), |a| a.game_name);
        let account = div()
            .id("title-account")
            .flex()
            .flex_none()
            .items_center()
            .gap(px(6.))
            .h(px(30.))
            .px(px(6.))
            .rounded(theme::RADIUS_SMALL)
            .cursor_pointer()
            .hover(|s| s.bg(theme::SHADE6))
            .on_click(cx.listener(|this, _, _, cx| {
                this.go(Target::Modal(Modal::Settings(SettingsTab::Account)), cx)
            }))
            .child(icon(icons::USER, px(18.), theme::alpha(theme::SHADE2, 0.9)))
            .child(
                div()
                    .text_size(theme::META)
                    .font_weight(theme::SEMIBOLD)
                    .text_color(theme::SHADE2)
                    .child(SharedString::from(account_name)),
            );

        // Three columns: the two sides share the leftover width equally, so
        // the search field sits in the middle of the window.
        div()
            .flex()
            .items_center()
            .flex_none()
            .h(theme::TITLE_BAR_HEIGHT)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .flex()
                    .items_center()
                    .child(
                        drag_area()
                            .flex()
                            .items_center()
                            .gap(theme::SPACE_2)
                            .pl(left_padding)
                            .when(has_update, |d| d.flex_initial())
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(theme::SPACE_1)
                                    .child(icon(icons::LOGO, px(24.), theme::PRIMARY))
                                    .when(!compact, |d| {
                                        d.child(
                                            icon(icons::WORDMARK, px(12.), theme::TEXT).w(px(93.)),
                                        )
                                    }),
                            )
                            .when(shows_version, |d| {
                                d.child(
                                    div()
                                        .text_size(theme::META)
                                        .font_weight(theme::SEMIBOLD)
                                        .text_color(theme::SHADE3)
                                        .child(VERSION),
                                )
                            }),
                    )
                    .when_some(update, |bar, release| {
                        bar.child(update_button(
                            release,
                            update_download,
                            compact,
                            update_state,
                        ))
                        .child(drag_area())
                    })
                    .child(
                        title_button("nav-back", icons::CHEVRON_LEFT, "Back")
                            .opacity(if can_back { 0.78 } else { 0.4 })
                            .on_click(move |_, _, cx| back_state.update(cx, |s, cx| s.go_back(cx))),
                    )
                    .child(div().w(px(2.)))
                    .child(
                        title_button("nav-forward", icons::CHEVRON_RIGHT, "Forward")
                            .opacity(if can_forward { 0.78 } else { 0.4 })
                            .on_click(move |_, _, cx| {
                                forward_state.update(cx, |s, cx| s.go_forward(cx))
                            }),
                    )
                    .child(div().w(px(2.)))
                    .child(
                        title_button("nav-refresh", icons::REFRESH, "Reload").on_click(
                            move |_, _, _| refresh_commands.send(rl_engine::Command::Refresh),
                        ),
                    )
                    .child(div().w(px(2.)))
                    .child(
                        title_button("nav-settings", icons::GEAR, "Settings").on_click(
                            cx.listener(|this, _, _, cx| {
                                this.go(Target::Modal(Modal::Settings(SettingsTab::App)), cx)
                            }),
                        ),
                    )
                    .child(div().w(px(8.))),
            )
            .child(search_field)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .flex()
                    .items_center()
                    .gap(px(2.))
                    .child(div().w(px(7.)))
                    .child(account)
                    .child(
                        title_button("nav-language", icons::LANGUAGE, "Language").on_click(
                            cx.listener(|this, _, _, cx| {
                                this.go(Target::Modal(Modal::Language), cx)
                            }),
                        ),
                    )
                    .child(title_button("nav-bug", icons::BUG, "Feedback").on_click(
                        cx.listener(|this, _, _, cx| this.go(Target::Modal(Modal::Feedback), cx)),
                    ))
                    .child(
                        if unread_notes {
                            unread_changelog_button()
                        } else {
                            title_button("nav-changelog", icons::CHANGELOG, "Changelog")
                        }
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.go(Target::Modal(Modal::Changelog), cx)
                        })),
                    )
                    .child(drag_area())
                    .when(own_controls, |bar| {
                        bar.child(
                            div()
                                .h_full()
                                .flex()
                                .flex_none()
                                .child(window_control(
                                    "win-min",
                                    icons::MINIMIZE,
                                    WindowControlArea::Min,
                                    |w| w.minimize_window(),
                                ))
                                .child(window_control(
                                    "win-max",
                                    icons::MAXIMIZE,
                                    WindowControlArea::Max,
                                    |w| w.zoom_window(),
                                ))
                                .child(window_control(
                                    "win-close",
                                    icons::CLOSE_THIN,
                                    WindowControlArea::Close,
                                    |w| w.remove_window(),
                                )),
                        )
                    }),
            )
    }

    // ------------------------------------------------------------ nav row

    fn nav_row(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let state = self.state.read(cx);
        let open = self.nav_hover.or(self.menu_hover);
        let connected = state.connected();
        let overlay_on = state.settings.overlay.enabled;
        let page_now = state.page;
        let modal_now = state.modal;
        let live = live_entry(state);

        let game_badge = div()
            .id("nav-game")
            .relative()
            .flex_none()
            .size(px(20.))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(4.))
            .bg(theme::ACCENT)
            .cursor_pointer()
            .tooltip(tooltip(if connected {
                "League client connected"
            } else {
                "League client not found"
            }))
            .on_click(cx.listener(|this, _, _, cx| {
                this.games_open = !this.games_open;
                cx.notify();
            }))
            .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                if this.games_open {
                    this.games_open = false;
                    cx.notify();
                }
            }))
            .child(icon(
                crate::components::league_icon(),
                px(15.),
                theme::SHADE10,
            ))
            .when(connected, |b| {
                b.child(
                    div()
                        .absolute()
                        .top(px(-4.))
                        .left(px(-4.))
                        .size(px(10.))
                        .p(px(2.))
                        .rounded_full()
                        // A ring that cuts the dot out of the gold square. As a
                        // border it would let the green shine through its edge.
                        .bg(theme::SHADE9)
                        .child(div().size(px(6.)).rounded_full().bg(theme::ONLINE)),
                )
            })
            .when(self.games_open, |b| b.child(game_switcher(&self.state, cx)));

        let overlay_state = self.state.clone();
        let overlay_toggle = div()
            .id("nav-overlay-toggle")
            .flex_none()
            .size(px(24.))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(5.))
            .cursor_pointer()
            .hover(|s| s.bg(theme::SHADE6))
            .tooltip(tooltip(if overlay_on {
                "Overlays on"
            } else {
                "Overlays off"
            }))
            .on_click(move |_, _, cx| {
                overlay_state.update(cx, |s, cx| {
                    s.update_settings(|st| st.overlay.enabled = !st.overlay.enabled, cx)
                })
            })
            .child(icon(
                icons::OVERLAY_TOGGLE,
                px(20.),
                theme::alpha(theme::SHADE2, if overlay_on { 0.4 } else { 0.2 }),
            ));

        // The row may be wider than the page column (the reference lets it
        // run past the right edge), so nothing in it shrinks.
        let mut row = div()
            .flex()
            .items_center()
            .h_full()
            .child(game_badge)
            .child(div().flex_none().w(px(6.)))
            .child(overlay_toggle)
            .child(div().flex_none().w(px(12.)))
            .child(self.profile_switcher(cx))
            .child(div().flex_none().w(px(8.)));

        if let Some((label, target)) = live {
            let current = page_now == target;
            row = row.child(
                div()
                    .id("nav-live")
                    .flex_none()
                    .h_full()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .px(px(12.))
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| this.go(Target::Page(target), cx)))
                    .child(div().size(px(7.)).rounded_full().bg(theme::ONLINE))
                    .child(
                        div()
                            .text_size(theme::NAV)
                            .font_weight(if current {
                                theme::SEMIBOLD
                            } else {
                                theme::MEDIUM
                            })
                            .text_color(if current { theme::TEXT } else { theme::ONLINE })
                            .child(label),
                    ),
            );
        }

        for (index, entry) in NAV.iter().enumerate() {
            let current = nav_current(index, page_now, modal_now);
            let target = entry.target;
            let has_menu = !entry.menu.is_empty();
            let text_color = if entry.highlight {
                theme::ACCENT
            } else if current || open == Some(index) {
                theme::TEXT
            } else {
                theme::SHADE2
            };
            let mut item = div()
                .id(("nav-entry", index))
                .relative()
                .flex_none()
                .h_full()
                .flex()
                .items_center()
                .gap(px(4.))
                .px(px(12.))
                .cursor_pointer()
                .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                    if *hovered {
                        this.nav_hover = Some(index);
                        this.menu_hover = None;
                        this.load_ahead(target, cx);
                    } else if this.nav_hover == Some(index) {
                        this.nav_hover = None;
                    }
                    cx.notify();
                }))
                .on_click(cx.listener(move |this, _, _, cx| this.go(target, cx)))
                // First, so it paints behind the label.
                .when(current, |item| item.child(nav_glow()))
                .child(
                    div()
                        .text_size(theme::NAV)
                        .font_weight(if current || entry.highlight {
                            theme::SEMIBOLD
                        } else {
                            theme::MEDIUM
                        })
                        .text_color(text_color)
                        .child(entry.label),
                )
                .when(entry.highlight, |item| {
                    item.child(
                        div()
                            .h(px(20.))
                            .flex()
                            .items_center()
                            .px(px(4.))
                            .rounded(px(5.))
                            .bg(theme::alpha(theme::ACCENT, 0.18))
                            .text_size(theme::META)
                            .font_weight(theme::BOLD)
                            .text_color(theme::ACCENT)
                            .child("NEW"),
                    )
                })
                .when(current, |item| {
                    item.child(
                        div()
                            .absolute()
                            .bottom_0()
                            .left_0()
                            .right_0()
                            .flex()
                            .justify_center()
                            .child(
                                div()
                                    .w(px(24.))
                                    .h(px(3.))
                                    .rounded_t(px(3.))
                                    .bg(theme::ACCENT),
                            ),
                    )
                });
            if has_menu && open == Some(index) {
                item = item.child(self.nav_menu(index, cx));
            }
            row = row.child(item);
        }

        div()
            .flex()
            .flex_none()
            .justify_center()
            .border_b_1()
            .border_color(theme::NAV_BORDER)
            .child(
                div()
                    .w_full()
                    .max_w(theme::PAGE_MAX_WIDTH)
                    .h(theme::NAV_ROW_HEIGHT)
                    .px(px(12.))
                    .child(row),
            )
    }

    fn nav_menu(&self, index: usize, cx: &mut Context<Self>) -> AnyElement {
        let current = self.state.read(cx).page;
        let rows = NAV[index]
            .menu
            .iter()
            .enumerate()
            .map(|(i, (label, target))| {
                let target = *target;
                let selected = Target::Page(current) == target;
                div()
                    .id(("nav-menu-row", i))
                    .h(px(MENU_ROW_HEIGHT))
                    .flex()
                    .items_center()
                    .pl(px(13.))
                    .pr(px(48.))
                    .rounded(px(6.))
                    .cursor_pointer()
                    .text_size(theme::LABEL)
                    .font_weight(theme::SEMIBOLD)
                    .text_color(if selected { theme::TEXT } else { theme::SHADE2 })
                    .when(selected, |r| r.bg(theme::MENU_HOVER))
                    .hover(|s| {
                        s.bg(theme::alpha(theme::ACCENT, 0.15))
                            .text_color(theme::ACCENT)
                    })
                    .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                        if *hovered {
                            this.load_ahead(target, cx);
                        }
                    }))
                    .on_click(cx.listener(move |this, _, _, cx| this.go(target, cx)))
                    .child(*label)
            });
        deferred(
            div()
                .id(("nav-menu", index))
                .absolute()
                .top(px(36.))
                .left(px(0.))
                .p(px(4.))
                .flex()
                .flex_col()
                .rounded(px(8.))
                .bg(theme::MENU_SURFACE)
                .border_1()
                .border_color(theme::SHADE6)
                .shadow_lg()
                .occlude()
                .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                    if *hovered {
                        this.menu_hover = Some(index);
                    } else if this.menu_hover == Some(index) {
                        this.menu_hover = None;
                    }
                    cx.notify();
                }))
                .children(rows),
        )
        .with_priority(2)
        .into_any_element()
    }

    fn profile_switcher(&self, cx: &mut Context<Self>) -> AnyElement {
        let state = self.state.read(cx);
        let account = state.account();
        let name = account
            .as_ref()
            .map_or_else(|| "Not signed in".to_owned(), |a| a.riot_id());
        let icon_path = account.and_then(|a| state.profile_icon_image(a.profile_icon_id));
        let accounts = dialogs::known_accounts(state);

        let mut switcher = div()
            .id("nav-profile")
            .relative()
            .flex_none()
            .h(px(30.))
            .flex()
            .items_center()
            .gap(px(5.))
            .px(px(6.))
            .rounded(theme::RADIUS_SMALL)
            .cursor_pointer()
            .hover(|s| s.bg(theme::SHADE6))
            .on_click(cx.listener(|this, _, _, cx| {
                this.profiles_open = !this.profiles_open;
                cx.notify();
            }))
            .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                if this.profiles_open {
                    this.profiles_open = false;
                    cx.notify();
                }
            }))
            .child(avatar(icon_path, &name, px(20.)))
            .child(
                div()
                    .text_size(theme::NAV)
                    .font_weight(theme::MEDIUM)
                    .text_color(if self.profiles_open {
                        theme::TEXT
                    } else {
                        theme::SHADE2
                    })
                    .child(SharedString::from(name)),
            )
            .child(icon(
                icons::CHEVRONS_UP_DOWN,
                px(20.),
                theme::alpha(theme::SHADE2, 0.9),
            ));

        if self.profiles_open {
            let rows = accounts.into_iter().enumerate().map(|(i, account)| {
                let state = self.state.clone();
                let riot_id = account.riot_id.clone();
                let own = account.own;
                div()
                    .id(("nav-profile-row", i))
                    .h(px(40.))
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .px(px(8.))
                    .rounded(px(5.))
                    .cursor_pointer()
                    .hover(|s| s.bg(theme::SHADE6))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.profiles_open = false;
                        state.update(cx, |s, cx| {
                            s.set_modal(None, cx);
                            if !own {
                                s.lookup_summoner(&riot_id, cx);
                            }
                            s.open_profile(!own, ProfileTab::Overview, cx);
                        });
                    }))
                    .child(
                        div()
                            .relative()
                            .child(avatar(account.icon, &account.riot_id, px(24.)))
                            .child(
                                div()
                                    .absolute()
                                    .bottom(px(-1.))
                                    .left_0()
                                    .w_full()
                                    .h(px(8.))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    // The menu's own color: the tag cuts the
                                    // avatar off instead of showing a box.
                                    .bg(theme::MENU_SURFACE)
                                    .text_size(px(8.))
                                    .font_weight(theme::BOLD)
                                    .text_color(theme::TEXT)
                                    .child(SharedString::from(account.region)),
                            ),
                    )
                    .child(
                        div()
                            .text_size(theme::LABEL)
                            .font_weight(theme::SEMIBOLD)
                            .text_color(theme::SHADE2)
                            .child(SharedString::from(account.riot_id)),
                    )
            });
            switcher = switcher.child(
                deferred(
                    div()
                        .id("nav-profile-menu")
                        .absolute()
                        .top(px(31.))
                        .left(px(-6.))
                        .min_w(px(210.))
                        .p(px(4.))
                        .flex()
                        .flex_col()
                        .rounded(px(8.))
                        .bg(theme::MENU_SURFACE)
                        .border_1()
                        .border_color(theme::SHADE6)
                        .shadow_lg()
                        .occlude()
                        .children(rows),
                )
                .with_priority(2),
            );
        }
        switcher.into_any_element()
    }
}

/// Width and height of a game tile in the game switcher.
const GAME_TILE: (f32, f32) = (128., 166.);

/// The menu behind the game badge: one tile per supported game. Riftlight
/// supports League of Legends only, so it holds that one tile.
fn game_switcher(state: &Entity<AppState>, cx: &mut Context<AppView>) -> impl IntoElement {
    let art = crate::views::settings::league_tile(state.read(cx), GAME_TILE.0, GAME_TILE.1);
    deferred(
        div()
            .id("nav-game-menu")
            .absolute()
            .top(px(28.))
            .left(px(-16.))
            .flex()
            .flex_col()
            .items_start()
            .p(px(15.))
            .rounded(px(12.))
            .bg(theme::SHADE8)
            .border_1()
            .border_color(theme::SHADE6)
            .shadow_lg()
            .occlude()
            .child(
                div()
                    .id("nav-game-league")
                    .flex()
                    .flex_col()
                    .gap(px(9.))
                    .cursor_pointer()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.games_open = false;
                        cx.notify();
                    }))
                    .child(art)
                    .child(
                        div()
                            .whitespace_nowrap()
                            .text_size(theme::META)
                            .font_weight(theme::MEDIUM)
                            .text_color(theme::SHADE2)
                            .child("League of Legends"),
                    ),
            ),
    )
    .with_priority(2)
}

/// What the left side of the title bar shows.
struct TitleBarLayout {
    /// Space before the logo.
    left_padding: Pixels,
    /// Leaves out the wordmark and shortens the update button.
    compact: bool,
    shows_version: bool,
}

/// Lays out the left side of the title bar for a window `width`. The search
/// field stays in the middle, so a narrow window drops the version first and
/// then the wordmark, sooner when the update button or the macOS window
/// buttons need room.
fn title_bar_layout(width: Pixels, has_update: bool, mac_buttons: bool) -> TitleBarLayout {
    let left_padding = if mac_buttons {
        theme::MAC_WINDOW_BUTTONS_INSET
    } else {
        theme::SPACE_4
    };
    // The left side gets half of what the search field leaves, so each pixel
    // of extra padding takes two pixels of window width.
    let content_width = width - (left_padding - theme::SPACE_4) * 2.;
    TitleBarLayout {
        left_padding,
        compact: if has_update {
            content_width < px(1300.)
        } else {
            mac_buttons && width < px(1140.)
        },
        shows_version: content_width >= if has_update { px(1400.) } else { px(1080.) },
    }
}

/// The title bar's "Update" button beside the logo, shown when a newer
/// release exists. A click downloads and installs the release (Riftlight
/// quits while the installer runs), or opens the release page when there is
/// no file for this platform. While the file downloads, the button fills up
/// and shows the percent. `compact` leaves out the icon and long label.
fn update_button(
    release: rl_engine::update::Release,
    downloading: Option<u8>,
    compact: bool,
    state: Entity<AppState>,
) -> impl IntoElement {
    let (label, hint) = match (downloading, &release.download) {
        (Some(percent), _) => (
            if compact {
                format!("{percent}%")
            } else {
                format!("Updating {percent}%")
            },
            format!("Riftlight restarts when {} is installed", release.version),
        ),
        (None, Some(_)) => (
            "Update".to_owned(),
            format!("Download and install Riftlight {}", release.version),
        ),
        (None, None) => (
            "Update".to_owned(),
            format!("Open the download page for Riftlight {}", release.version),
        ),
    };
    div()
        .id("nav-update")
        .relative()
        .flex_none()
        .ml(theme::SPACE_2)
        .h(px(28.))
        .px(if compact { px(10.) } else { theme::SPACE_3 })
        .flex()
        .items_center()
        .gap(px(6.))
        .rounded(theme::RADIUS_SMALL)
        .bg(theme::ENABLED_FILL)
        .text_size(theme::LABEL)
        .font_weight(theme::SEMIBOLD)
        .text_color(theme::ONLINE)
        .when_some(downloading, |d, percent| {
            d.child(
                div()
                    .absolute()
                    .left_0()
                    .top_0()
                    .h_full()
                    .w(relative(f32::from(percent.min(100)) / 100.))
                    .rounded(theme::RADIUS_SMALL)
                    .bg(theme::TOGGLE_ON),
            )
        })
        .when(downloading.is_none(), |d| {
            d.cursor_pointer()
                .hover(|s| s.bg(theme::TOGGLE_ON))
                .on_click(move |_, _, cx| state.update(cx, |s, cx| s.install_update(cx)))
        })
        .tooltip(tooltip(hint))
        .when(!compact, |d| {
            d.child(icon(icons::DOWNLOAD, px(14.), theme::ONLINE))
        })
        .child(tabular(div().child(label)))
}

/// The soft light behind the selected nav entry, rising from the nav
/// border. gpui has no radial gradient, so it is the shadow of a small box.
fn nav_glow() -> impl IntoElement {
    div()
        .absolute()
        .inset_0()
        .overflow_hidden()
        .flex()
        .items_end()
        .justify_center()
        .child(
            div()
                .w(px(50.))
                .h(px(6.))
                .rounded(px(3.))
                .shadow(vec![BoxShadow {
                    color: theme::alpha(theme::ACCENT, 0.3).into(),
                    offset: point(px(0.), px(4.)),
                    blur_radius: px(26.),
                    spread_radius: px(4.),
                }]),
        )
}

/// A 30px square icon button of the title bar.
fn title_button(
    id: &'static str,
    icon_path: &'static str,
    label: &'static str,
) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .size(px(30.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(theme::RADIUS_SMALL)
        .cursor_pointer()
        .hover(|s| s.bg(theme::SHADE6))
        .tooltip(tooltip(label))
        .child(icon(icon_path, px(17.), theme::alpha(theme::SHADE2, 0.9)))
}

/// The changelog button while the notes of this version were not opened:
/// blue on a tinted tile that is lighter at the top right, with a dot.
fn unread_changelog_button() -> gpui::Stateful<gpui::Div> {
    div()
        .id("nav-changelog")
        .relative()
        .size(px(28.))
        .mx(px(1.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(8.))
        .bg(linear_gradient(
            45.,
            linear_color_stop(theme::alpha(theme::BLUE, 0.12), 0.4),
            linear_color_stop(theme::alpha(theme::BLUE, 0.3), 1.),
        ))
        .cursor_pointer()
        .hover(|s| s.bg(theme::alpha(theme::BLUE, 0.3)))
        .tooltip(tooltip("Changelog"))
        .child(icon(icons::CHANGELOG, px(17.), theme::BLUE))
        .child(
            div()
                .absolute()
                .top(px(3.))
                .right(px(3.))
                .size(px(6.))
                .rounded_full()
                .bg(theme::BLUE)
                .border_1()
                .border_color(theme::SHADE8),
        )
}

/// A minimize, maximize or close button at the right end of the title bar.
///
/// Windows runs `area` itself. gpui skips that when an element handles the
/// mouse down, and its `zoom_window` there can only maximize, so on Windows
/// the button has no click handler. Other platforms call `action`.
fn window_control(
    id: &'static str,
    icon_path: &'static str,
    area: WindowControlArea,
    action: fn(&mut Window),
) -> impl IntoElement {
    let control = div()
        .id(id)
        .window_control_area(area)
        .w(px(36.))
        .h_full()
        // The icons sit 13px below the window's top edge.
        .pb(px(14.))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(|s| s.bg(theme::SHADE6))
        .child(icon(icon_path, px(10.), theme::alpha(theme::SHADE2, 0.6)));
    if cfg!(target_os = "windows") {
        // Keep the root focus handler out of the hit test, as for dragging.
        control.occlude()
    } else {
        control
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(move |_, window, _| action(window))
    }
}

/// A key chip ("Ctrl", "K") inside the search field.
fn key_chip(text: &'static str) -> impl IntoElement {
    div()
        .h(px(19.))
        .px(px(8.))
        .flex()
        .items_center()
        .rounded(px(5.))
        .bg(theme::MENU_HOVER)
        .text_size(theme::META)
        .font_weight(theme::SEMIBOLD)
        .text_color(theme::SHADE2)
        .child(text)
}

impl Render for AppView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (backdrop, modal, show_banner) = {
            let s = self.state.read(cx);
            (backdrop(s.shown, s), s.modal, s.shows_live_banner())
        };
        // A closed dialog or a page change can drop the focused element.
        if !self.focus.contains_focused(window, cx) {
            window.focus(&self.focus);
        }
        // Cached: a frame that only changes the title bar, nav row, menus,
        // dialogs or toasts reuses the page's last layout and paint. The
        // page still re-renders when it or the host is notified.
        let page_view =
            AnyView::from(self.page_host.clone()).cached(StyleRefinement::default().size_full());
        let dialog = modal.map(|modal| {
            dialogs::render(modal, &self.state, &self.search, &self.pages, window, cx)
        });
        div()
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .font_family(theme::FONT_FAMILY)
            .text_size(theme::BODY)
            .text_color(theme::TEXT)
            .bg(theme::SHADE9)
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &OpenSearch, window, cx| this.open_search(window, cx)))
            .on_action(cx.listener(|this, _: &CloseDialog, window, cx| {
                this.profiles_open = false;
                this.games_open = false;
                this.state.update(cx, |s, cx| {
                    if s.modal != Some(Modal::Onboarding) {
                        s.set_modal(None, cx)
                    }
                });
                window.focus(&this.focus);
            }))
            .on_mouse_down(
                MouseButton::Navigate(NavigationDirection::Back),
                cx.listener(|this, _, _, cx| this.state.update(cx, |s, cx| s.go_back(cx))),
            )
            .on_mouse_down(
                MouseButton::Navigate(NavigationDirection::Forward),
                cx.listener(|this, _, _, cx| this.state.update(cx, |s, cx| s.go_forward(cx))),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_none()
                    .bg(theme::SHADE8)
                    .child(self.title_bar(window, cx))
                    .child(self.nav_row(cx)),
            )
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .children(backdrop)
                    .child(page_view),
            )
            .when(show_banner, |d| d.child(live_banner(cx)))
            .children(dialog)
            .child(toast_stack(&self.state, cx))
    }
}

/// Height of the live game banner.
const LIVE_BANNER_HEIGHT: Pixels = px(64.);

/// The "Live Game" banner at the bottom of the window. It shows while a game
/// runs and another page is open, and its button opens the Live Game page.
fn live_banner(cx: &mut Context<AppView>) -> impl IntoElement {
    div()
        .absolute()
        .left_0()
        .right_0()
        .bottom(theme::SPACE_4)
        .px(theme::SPACE_4)
        .flex()
        .justify_center()
        .child(
            div()
                .id("live-banner")
                // Clicks stop here; the wheel still scrolls the page.
                .block_mouse_except_scroll()
                .w_full()
                .max_w(px(668.))
                .h(LIVE_BANNER_HEIGHT)
                .flex()
                .items_center()
                .gap(theme::SPACE_3)
                .pl(px(20.))
                .pr(theme::SPACE_4)
                .bg(theme::SHADE6)
                .border_1()
                .border_color(theme::SHADE5)
                .rounded(theme::RADIUS_CARD)
                .shadow_lg()
                .child(
                    div()
                        .flex_none()
                        .size(px(40.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(theme::RADIUS_SMALL)
                        .bg(theme::ACCENT)
                        .child(icon(
                            crate::components::league_icon(),
                            px(28.),
                            theme::SHADE10,
                        )),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .text_size(theme::SECTION)
                                .font_weight(theme::SEMIBOLD)
                                .text_color(theme::TEXT)
                                .child("Live Game"),
                        )
                        .child(
                            div()
                                .text_size(theme::META)
                                .font_weight(theme::MEDIUM)
                                .text_color(theme::SHADE1)
                                .child(
                                    "You're currently in a game. Return to view teams and builds.",
                                ),
                        ),
                )
                .child(
                    div()
                        .id("live-banner-return")
                        .flex_none()
                        .h(px(35.))
                        .px(theme::SPACE_4)
                        .flex()
                        .items_center()
                        .rounded(theme::RADIUS_SMALL)
                        .bg(theme::BLUE)
                        .hover(|s| s.bg(theme::alpha(theme::BLUE, 0.85)))
                        .cursor_pointer()
                        .text_size(theme::TAB)
                        .font_weight(theme::MEDIUM)
                        .text_color(theme::SHADE10)
                        .child("Return to game")
                        .on_click(
                            cx.listener(|this, _, _, cx| this.go(Target::Page(Page::LiveGame), cx)),
                        ),
                ),
        )
}

/// The scrolling page area. It is its own view so the root view can draw
/// it cached: hovering the nav row or opening a menu then does not rebuild
/// the page. It re-renders when the page is notified (every page observes
/// the state) and when the shown page changes.
///
/// Mouse wheel steps ease in every scroll area; that lives in the patched
/// gpui (`vendor/gpui/PATCHED.md`).
struct PageHost {
    state: Entity<AppState>,
    pages: Pages,
    /// Page drawn in the last render.
    shown: Page,
    /// Whether the live game banner covered the bottom in the last render.
    banner: bool,
    /// The page drawn hidden, and since when.
    waiting_since: Option<(Page, Instant)>,
    /// Image caches of the page views shown last, newest first (see
    /// [`PageCaches`]).
    caches: Vec<PageCaches>,
    /// The page loading ahead of a click (`AppState::prefetch`), and since
    /// when.
    prefetch_since: Option<(Page, Instant)>,
    /// The last page loaded ahead that is ready, or that took too long.
    prefetched: Rc<Cell<Option<Page>>>,
    _observe: Subscription,
}

impl PageHost {
    fn new(state: Entity<AppState>, pages: Pages, cx: &mut Context<Self>) -> Self {
        let shown = state.read(cx).page;
        let banner = state.read(cx).shows_live_banner();
        let _observe = cx.observe(&state, |this, state, cx| {
            let state = state.read(cx);
            if state.page != this.shown || state.shows_live_banner() != this.banner {
                cx.notify();
            }
        });
        PageHost {
            state,
            pages,
            shown,
            banner,
            waiting_since: None,
            caches: Vec::new(),
            prefetch_since: None,
            prefetched: Rc::default(),
            _observe,
        }
    }
}

impl Render for PageHost {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (page, shown) = {
            let s = self.state.read(cx);
            (s.page, s.shown)
        };
        let handle = self.state.read(cx).page_scroll.clone();
        if shown != self.shown {
            // A wheel step on the old page must not keep scrolling the new one.
            handle.stop_wheel_scroll();
        }
        self.shown = shown;
        self.banner = self.state.read(cx).shows_live_banner();
        // The banner floats over the bottom of the page; extra padding lets
        // the end of the page scroll above it.
        let bottom = if self.banner {
            theme::SPACE_6 + LIVE_BANNER_HEIGHT + theme::SPACE_4
        } else {
            theme::SPACE_6
        };
        // The next page loads hidden. `PageSwitch` shows it in the first
        // frame whose layout builds no loading placeholders; after
        // `PAGE_WAIT` it shows with them.
        let waiting = page != shown;
        if !waiting {
            self.waiting_since = None;
        } else {
            // Timed from the first hidden frame: at startup the navigation
            // comes before the window draws at all.
            let since = match self.waiting_since {
                Some((p, at)) if p == page => at,
                _ => {
                    let now = Instant::now();
                    self.waiting_since = Some((page, now));
                    now
                }
            };
            if since.elapsed() >= PAGE_WAIT {
                tracing::debug!(?page, "showing the next page while it loads");
                let state = self.state.clone();
                cx.defer(move |cx| state.update(cx, |s, cx| s.show_page(page, cx)));
            } else {
                window.request_animation_frame();
            }
        }
        // A page loading ahead is laid out hidden until it is ready. Once
        // the pointer moves to another link, or the user goes to a page,
        // a page loaded ahead may load ahead again.
        let wanted = self.state.read(cx).prefetch();
        if self.prefetched.get() != wanted {
            self.prefetched.set(None);
        }
        let prefetch =
            wanted.filter(|&p| !waiting && !p.same_view(shown) && self.prefetched.get() != Some(p));
        match prefetch {
            Some(p) => {
                let since = match self.prefetch_since {
                    Some((q, at)) if q == p => at,
                    _ => self.prefetch_since.insert((p, Instant::now())).1,
                };
                if since.elapsed() >= PREFETCH_WAIT {
                    self.prefetched.set(Some(p));
                }
            }
            None => self.prefetch_since = None,
        }
        let prefetch = prefetch.filter(|&p| self.prefetched.get() != Some(p));
        self.keep_caches(shown, prefetch, cx);
        let area = self.page_area(page, shown, waiting, prefetch, cx);
        div().relative().size_full().child(
            scroll_container(
                "page-scroll",
                div()
                    .flex()
                    .justify_center()
                    .pt(theme::PAGE_PADDING)
                    .pb(bottom)
                    .px(theme::SPACE_4)
                    .child(
                        div()
                            .relative()
                            .w_full()
                            .max_w(theme::PAGE_MAX_WIDTH)
                            .child(area),
                    ),
            )
            .track_scroll(&handle),
        )
    }
}

impl PageHost {
    /// The page on screen, and while `waiting`, `page` drawn hidden on top
    /// of it.
    ///
    /// Another page view sits at the element path it will have on screen,
    /// so its element state carries over when it shows. Another tab of the
    /// page on screen is a second copy of the same view: it shares the
    /// view's image caches and has its own id, so its element state stays
    /// apart from the copy on screen.
    fn page_area(
        &mut self,
        page: Page,
        shown: Page,
        waiting: bool,
        prefetch: Option<Page>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let visible = self.pages.view(shown);
        let visible_caches = self.caches_for(&visible, cx);
        if !waiting {
            let visible = page_images(visible, &visible_caches).into_any_element();
            let Some(ahead) = prefetch else {
                return visible;
            };
            let view = self.pages.view(ahead);
            let caches = self.caches_for(&view, cx);
            return PageSwitch {
                page: ahead,
                state: self.state.clone(),
                offset: None,
                scroll: self.state.read(cx).page_scroll.clone(),
                ahead: Some(self.prefetched.clone()),
                old: visible,
                next: page_images(view, &caches).into_any_element(),
            }
            .into_any_element();
        }
        let state = self.state.clone();
        let (offset, scroll) = {
            let s = state.read(cx);
            (s.next_offset(), s.page_scroll.clone())
        };
        let switch = |old: AnyElement, next: AnyElement| PageSwitch {
            page,
            state,
            offset,
            scroll,
            ahead: None,
            old,
            next,
        };
        if page.same_view(shown) {
            // The next tab is a second copy of the view under its own id.
            let next = div().id("next-tab").child(self.pages.view(page));
            let id = visible.entity_id();
            let switch = switch(visible.into_any_element(), next.into_any_element());
            crate::sized_image::scope_with(
                ("page-sized-images", id),
                &visible_caches.sized,
                image_cache(visible_caches.images.clone()).child(switch),
            )
            .into_any_element()
        } else {
            let next_view = self.pages.view(page);
            let next_caches = self.caches_for(&next_view, cx);
            switch(
                page_images(visible, &visible_caches).into_any_element(),
                page_images(next_view, &next_caches).into_any_element(),
            )
            .into_any_element()
        }
    }

    /// The image caches of a page view, made on its first draw.
    fn caches_for(&mut self, view: &AnyView, cx: &mut App) -> PageCaches {
        let id = view.entity_id();
        if let Some(caches) = self.caches.iter().find(|c| c.view == id) {
            return caches.clone();
        }
        let inner = RetainAllImageCache::new(cx);
        let caches = PageCaches {
            view: id,
            images: cx.new(|_| PageImageCache {
                cache: inner,
                counted: HashSet::new(),
                bytes: 0,
            }),
            sized: crate::sized_image::ScopeHandle::new(cx),
        };
        self.caches.push(caches.clone());
        caches
    }

    /// Moves the caches of the page on screen to the front, and frees
    /// those of pages beyond [`KEEP_PAGES`] or [`KEEP_BYTES`], except the
    /// page loading hidden and the one loading or loaded ahead.
    fn keep_caches(&mut self, shown: Page, prefetch: Option<Page>, cx: &App) {
        let id = self.pages.view(shown).entity_id();
        if let Some(i) = self.caches.iter().position(|c| c.view == id) {
            let caches = self.caches.remove(i);
            self.caches.insert(0, caches);
        }
        let mut bytes = 0;
        let mut kept = 1;
        while kept < self.caches.len() {
            let caches = &self.caches[kept];
            bytes += caches.sized.bytes(cx) + caches.images.read(cx).bytes;
            if kept >= KEEP_PAGES || bytes > KEEP_BYTES {
                break;
            }
            kept += 1;
        }
        // Pages loading hidden are at the end, after the pages kept.
        let next = self.pages.view(self.state.read(cx).page).entity_id();
        let ahead = prefetch
            .or(self.prefetched.get())
            .map(|p| self.pages.view(p).entity_id());
        let mut index = 0;
        self.caches.retain(|c| {
            index += 1;
            index <= kept || c.view == next || Some(c.view) == ahead
        });
    }
}

/// Longest time the page on screen stays while the next one loads. A
/// shorter wait than this is hard to notice; a longer one makes the click
/// seem lost. Data that takes longer shows skeletons.
const PAGE_WAIT: Duration = Duration::from_millis(100);

/// Longest time a page loading ahead of a click is laid out hidden.
const PREFETCH_WAIT: Duration = Duration::from_secs(2);

/// Page views whose decoded images stay in memory, the one on screen
/// included, so going back to a page draws its images at once.
const KEEP_PAGES: usize = 4;

/// Decoded image bytes the page views off screen may keep in all, on top
/// of the page on screen. The GPU holds a copy of each image as well.
const KEEP_BYTES: usize = 48 << 20;

/// The page on screen (`old`) and the next one (`next`), while the next
/// one loads. It lays out `next` first, hidden (`components::draw_hidden`,
/// so its views render and request their data). When that layout builds no
/// loading placeholders (`components::placeholders_built`), the next page is
/// ready: it is painted in place of the old one in this same frame, which
/// is not laid out at all, and the state shows it right after the frame.
/// Otherwise the old page is laid out and painted with the next one laid
/// out but not painted on top of it. Hidden elements take no clicks.
///
/// A page loading ahead of a click (`ahead`) is laid out the same way, but
/// never shown: once ready, it is recorded in `ahead` and no longer drawn.
struct PageSwitch {
    page: Page,
    state: Entity<AppState>,
    /// Scroll offset the next page shows at, if it sets one.
    offset: Option<Point<Pixels>>,
    scroll: gpui::ScrollHandle,
    ahead: Option<Rc<Cell<Option<Page>>>>,
    old: AnyElement,
    next: AnyElement,
}

impl IntoElement for PageSwitch {
    type Element = Self;

    fn into_element(self) -> Self::Element {
        self
    }
}

impl Element for PageSwitch {
    /// True when the next page is ready.
    type RequestLayoutState = bool;
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, bool) {
        // The next page lays out at the offset it shows at: lists that
        // build only the rows in view read it while they lay out.
        let old_offset = self.offset.map(|offset| {
            let old_offset = self.scroll.offset();
            self.scroll.set_offset(offset);
            old_offset
        });
        let before = crate::components::placeholders_built();
        let next = crate::components::draw_hidden(|| self.next.request_layout(window, cx));
        let ready = crate::components::placeholders_built() == before;
        if let Some(ahead) = &self.ahead {
            if ready {
                ahead.set(Some(self.page));
            }
        } else if ready {
            let (state, page) = (self.state.clone(), self.page);
            cx.defer(move |cx| state.update(cx, |s, cx| s.show_page(page, cx)));
            return (
                window.request_layout(gpui::Style::default(), [next], cx),
                true,
            );
        }
        if let Some(old_offset) = old_offset {
            self.scroll.set_offset(old_offset);
        }
        let old = self.old.request_layout(window, cx);
        let mut on_top = gpui::Style {
            position: gpui::Position::Absolute,
            ..Default::default()
        };
        on_top.inset.top = px(0.).into();
        on_top.inset.left = px(0.).into();
        on_top.size.width = gpui::relative(1.).into();
        let next = window.request_layout(on_top, [next], cx);
        let container = gpui::Style {
            position: gpui::Position::Relative,
            ..Default::default()
        };
        (window.request_layout(container, [old, next], cx), false)
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: gpui::Bounds<Pixels>,
        ready: &mut bool,
        window: &mut Window,
        cx: &mut App,
    ) {
        if !*ready {
            self.old.prepaint(window, cx);
        }
        // Also while hidden: images start decoding in prepaint.
        self.next.prepaint(window, cx);
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: gpui::Bounds<Pixels>,
        ready: &mut bool,
        _prepaint: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        if *ready {
            self.next.paint(window, cx);
        } else {
            self.old.paint(window, cx);
        }
    }
}

/// The image caches of one page view. [`PageHost`] keeps them for the last
/// few pages shown. Dropping the last clone frees the images, in RAM and on
/// the GPU: gpui's default cache would keep every image for the life of the
/// app. `images` holds the page's `img()` images, `sized` its `sized_img()`
/// ones. Menus and tooltips (drawn deferred or as their own views) still use
/// the default cache for `img()`.
#[derive(Clone)]
struct PageCaches {
    view: gpui::EntityId,
    images: Entity<PageImageCache>,
    sized: crate::sized_image::ScopeHandle,
}

/// Draws `page` with its image caches. Images still decoding count as
/// loading (`components::note_loading`), so a hidden next page waits for
/// them.
fn page_images(page: AnyView, caches: &PageCaches) -> impl IntoElement {
    let id = page.entity_id();
    image_cache(caches.images.clone()).child(crate::sized_image::scope_with(
        ("page-sized-images", id),
        &caches.sized,
        page,
    ))
}

/// gpui's retain-all image cache that marks the page as loading while an
/// image decodes, and counts the bytes of the images it holds.
struct PageImageCache {
    cache: Entity<RetainAllImageCache>,
    counted: HashSet<Resource>,
    /// Bytes of decoded pixels of the images in `counted`.
    bytes: usize,
}

impl ImageCache for PageImageCache {
    fn load(
        &mut self,
        resource: &Resource,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<Result<Arc<RenderImage>, ImageCacheError>> {
        let image = self
            .cache
            .update(cx, |cache, cx| cache.load(resource, window, cx));
        match &image {
            None => crate::components::note_loading(),
            Some(Ok(image)) if !self.counted.contains(resource) => {
                self.counted.insert(resource.clone());
                let size = image.size(0);
                self.bytes += size.width.0.max(0) as usize * size.height.0.max(0) as usize * 4;
            }
            Some(_) => {}
        }
        image
    }
}

/// Demo only: `RIFTLIGHT_DEMO_STATE=menu-<label>` opens that nav menu (for
/// example `menu-tier-list`), `menu-game-switcher` the game switcher and
/// `profiles` the profile switcher, so the menus can be captured in
/// screenshots.
fn demo_menu() -> (Option<usize>, bool, bool) {
    if !crate::demo::enabled() {
        return (None, false, false);
    }
    let state = std::env::var("RIFTLIGHT_DEMO_STATE").unwrap_or_default();
    let state = state.trim();
    let nav = state.strip_prefix("menu-").and_then(|name| {
        NAV.iter()
            .position(|n| n.label.to_lowercase().replace(' ', "-") == name)
    });
    (nav, state == "profiles", state == "menu-game-switcher")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn title_bar_leaves_room_for_the_mac_window_buttons() {
        let layout = |width: f32, update, mac| title_bar_layout(px(width), update, mac);
        for width in [960., 1200., 1600., 2560.] {
            for update in [false, true] {
                assert_eq!(layout(width, update, false).left_padding, px(16.));
                // The buttons end at most 60px after their left edge.
                assert!(
                    layout(width, update, true).left_padding
                        >= theme::MAC_WINDOW_BUTTONS.x + px(60.) + theme::SPACE_2
                );
            }
        }
    }

    #[test]
    fn title_bar_drops_parts_in_narrow_windows() {
        let parts = |width: f32, update, mac| {
            let layout = title_bar_layout(px(width), update, mac);
            (!layout.compact, layout.shows_version)
        };
        // (wordmark, version)
        assert_eq!(parts(960., false, false), (true, false));
        assert_eq!(parts(1080., false, false), (true, true));
        assert_eq!(parts(1299., true, false), (false, false));
        assert_eq!(parts(1300., true, false), (true, false));
        assert_eq!(parts(1400., true, false), (true, true));

        assert_eq!(parts(960., false, true), (false, false));
        assert_eq!(parts(1140., false, true), (true, false));
        assert_eq!(parts(1216., false, true), (true, true));
        assert_eq!(parts(1435., true, true), (false, false));
        assert_eq!(parts(1436., true, true), (true, false));
        assert_eq!(parts(1536., true, true), (true, true));
    }

    #[test]
    fn nav_marks_every_menu_with_the_page() {
        let current = |page, modal| -> Vec<&str> {
            (0..NAV.len())
                .filter(|&i| nav_current(i, page, modal))
                .map(|i| NAV[i].label)
                .collect()
        };
        let arena = Page::TierList(GameMode::Arena3v3);
        assert_eq!(current(arena, None), ["Tier List", "Arena"]);
        assert_eq!(
            current(Page::Classic(ClassicTab::Champions), None),
            ["Champions", "League Classic"]
        );
        assert_eq!(current(Page::Augments(AugmentsTab::Arena), None), ["Arena"]);
        assert_eq!(
            current(arena, Some(Modal::Settings(SettingsTab::Overlays))),
            ["Overlays"]
        );
    }
}
