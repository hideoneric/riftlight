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
//! toasts      bottom right
//! ```
//! The search field in the title bar opens the search dialog; Ctrl K (Cmd
//! K on macOS) opens it from anywhere and Escape closes any dialog. The
//! root holds keyboard focus whenever nothing inside it does, because gpui
//! sends key bindings only along the path to the focused element. The
//! mouse's back and forward buttons move through the page history.
//!
//! The root view also opens and closes the overlay window when "overlay
//! enabled" and "in a game" change.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{
    Animation, AnimationExt, AnyElement, AnyImageCache, AnyView, App, Context, Decorations,
    DispatchPhase, Element, ElementId, Entity, FocusHandle, GlobalElementId, ImageCache,
    ImageCacheError, ImageCacheProvider, InspectorElementId, IntoElement, KeyBinding, LayoutId,
    MouseButton, NavigationDirection, Pixels, Point, Render, RenderImage, Resource,
    RetainAllImageCache, ScrollDelta, ScrollWheelEvent, SharedString, StyleRefinement,
    Subscription, Visibility, Window, WindowControlArea, actions, canvas, deferred, div,
    image_cache, linear_color_stop, linear_gradient, point, prelude::*, px,
};

use rl_engine::lcu::GameflowPhase;

use crate::assets::icons;
use crate::components::{
    TextInput, TextInputEvent, avatar, icon, scroll_container, toast_stack, tooltip,
};
use crate::overlay;
use crate::state::{AppState, LiveUpdated};
use crate::theme;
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
            .filter(|_| state.settings.check_for_updates);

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
            .pr(px(3.))
            .rounded(theme::RADIUS_SMALL)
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

        let summoner = state.summoner_name();
        let account = div()
            .id("title-account")
            .flex()
            .flex_none()
            .items_center()
            .gap(px(8.))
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
                    .text_size(theme::BODY)
                    .font_weight(theme::SEMIBOLD)
                    .text_color(theme::SHADE2)
                    .child(SharedString::from(
                        summoner
                            .as_deref()
                            .and_then(|n| n.split('#').next())
                            .unwrap_or("Offline")
                            .to_owned(),
                    )),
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
                            .pl(px(16.))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(theme::SPACE_1)
                                    .child(icon(icons::LOGO, px(24.), theme::PRIMARY))
                                    .child(icon(icons::WORDMARK, px(12.), theme::TEXT).w(px(93.))),
                            )
                            .when(window.viewport_size().width >= px(1080.), |d| {
                                d.child(
                                    div()
                                        .text_size(theme::META)
                                        .font_weight(theme::SEMIBOLD)
                                        .text_color(theme::SHADE3)
                                        .child(VERSION),
                                )
                            }),
                    )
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
                        title_button("nav-changelog", icons::CHANGELOG, "Changelog").on_click(
                            cx.listener(|this, _, _, cx| {
                                this.go(Target::Modal(Modal::Changelog), cx)
                            }),
                        ),
                    )
                    .when_some(update, |bar, release| bar.child(update_button(release)))
                    .child(drag_area())
                    .when(own_controls, |bar| {
                        bar.child(window_control(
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
                        ))
                    }),
            )
    }

    // ------------------------------------------------------------ nav row

    fn nav_row(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let state = self.state.read(cx);
        let owner = nav_owner(state.page, state.modal);
        let open = self.nav_hover.or(self.menu_hover);
        let connected = state.connected();
        let overlay_on = state.settings.overlay.enabled;
        let page_now = state.page;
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
                        .top(px(-2.))
                        .left(px(-2.))
                        .size(px(6.))
                        .rounded_full()
                        .bg(theme::ONLINE),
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
            let current = owner == Some(index);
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
                    } else if this.nav_hover == Some(index) {
                        this.nav_hover = None;
                    }
                    cx.notify();
                }))
                .on_click(cx.listener(move |this, _, _, cx| this.go(target, cx)))
                .child(
                    div()
                        .text_size(theme::NAV)
                        .font_weight(if current {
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
                            .px(px(4.))
                            .rounded(px(3.))
                            .bg(theme::alpha(theme::ACCENT, 0.18))
                            .text_size(px(11.))
                            .font_weight(theme::BOLD)
                            .text_color(theme::ACCENT)
                            .child("NEW"),
                    )
                })
                .when(current, |item| {
                    item.child(
                        div()
                            .absolute()
                            .bottom(px(6.))
                            .left_0()
                            .right_0()
                            .flex()
                            .justify_center()
                            .child(div().w(px(20.)).h(px(2.)).rounded(px(1.)).bg(theme::ACCENT)),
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
                    .text_size(theme::BODY)
                    .font_weight(if selected {
                        theme::SEMIBOLD
                    } else {
                        theme::MEDIUM
                    })
                    .text_color(if selected { theme::TEXT } else { theme::SHADE1 })
                    .when(selected, |r| r.bg(theme::MENU_HOVER))
                    .hover(|s| s.bg(theme::MENU_HOVER).text_color(theme::TEXT))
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
        let name = state
            .summoner_name()
            .unwrap_or_else(|| "Not signed in".to_owned());
        let icon_path = state
            .summoner
            .as_ref()
            .and_then(|s| state.profile_icon_image(s.profile_icon_id));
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
                    .text_color(theme::SHADE2)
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
                    .hover(|s| s.bg(theme::SHADE5))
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
                            .child(avatar(account.icon, &account.riot_id, px(22.)))
                            .child(
                                div()
                                    .absolute()
                                    .bottom(px(-6.))
                                    .left(px(-2.))
                                    .px(px(1.))
                                    .rounded(px(2.))
                                    .bg(theme::SHADE10)
                                    .text_size(px(8.))
                                    .font_weight(theme::BOLD)
                                    .text_color(theme::TEXT)
                                    .child(SharedString::from(account.region)),
                            ),
                    )
                    .child(
                        div()
                            .text_size(theme::META)
                            .font_weight(theme::SEMIBOLD)
                            .text_color(theme::SHADE1)
                            .child(SharedString::from(account.riot_id)),
                    )
            });
            switcher = switcher.child(
                deferred(
                    div()
                        .id("nav-profile-menu")
                        .absolute()
                        .top(px(34.))
                        .left(px(-6.))
                        .min_w(px(210.))
                        .p(px(4.))
                        .flex()
                        .flex_col()
                        .rounded(px(8.))
                        .bg(theme::SHADE6)
                        .border_1()
                        .border_color(theme::SHADE5)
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

/// The title bar's "Update" button, shown when a newer release exists. It
/// opens the release page in the browser; Riftlight downloads nothing.
fn update_button(release: rl_engine::update::Release) -> impl IntoElement {
    let url = release.url.clone();
    div()
        .id("nav-update")
        .ml(px(6.))
        .h(px(26.))
        .px(px(10.))
        .flex()
        .items_center()
        .gap(px(6.))
        .rounded(theme::RADIUS_SMALL)
        .bg(theme::ENABLED_FILL)
        .text_size(theme::META)
        .font_weight(theme::SEMIBOLD)
        .text_color(theme::ONLINE)
        .cursor_pointer()
        .hover(|s| s.bg(theme::TOGGLE_ON))
        .tooltip(tooltip(format!(
            "Open the download page for Riftlight {}",
            release.version
        )))
        .on_click(move |_, _, cx| cx.open_url(&url))
        .child(icon(icons::CARET_UP, px(14.), theme::ONLINE))
        .child(format!("Update to {}", release.version))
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
        .h(px(22.))
        .px(px(8.))
        .flex()
        .items_center()
        .rounded(px(4.))
        .bg(theme::MENU_HOVER)
        .text_size(theme::META)
        .font_weight(theme::SEMIBOLD)
        .text_color(theme::SHADE2)
        .child(text)
}

impl Render for AppView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (page, modal, show_banner) = {
            let s = self.state.read(cx);
            (s.page, s.modal, s.shows_live_banner())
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
                    .flex_1()
                    .min_h_0()
                    // Profiles fade from the nav row color into the page;
                    // other pages are flat.
                    .when(matches!(page, Page::Profile(_)), |d| {
                        d.bg(linear_gradient(
                            180.,
                            linear_color_stop(theme::SHADE8, 0.),
                            linear_color_stop(theme::SHADE9, 0.35),
                        ))
                    })
                    .child(page_view),
            )
            .when(show_banner, |d| d.child(live_banner(cx)))
            .children(dialog)
            // Toasts sit above the banner so they never cover its button.
            .child(toast_stack(&self.state, cx).when(show_banner, |d| {
                d.bottom(theme::SPACE_4 + LIVE_BANNER_HEIGHT + theme::SPACE_2)
            }))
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

/// How long a mouse wheel step takes to scroll.
const WHEEL_SCROLL_TIME: Duration = Duration::from_millis(140);

/// A running smooth scroll of the page area.
#[derive(Debug, Clone, Copy)]
struct WheelScroll {
    from: Point<Pixels>,
    to: Point<Pixels>,
    start: Instant,
}

/// Smooth scrolling state shared with the wheel listener.
#[derive(Default)]
struct Smooth {
    /// A mouse wheel step arrived since the last render.
    wheel: bool,
    /// The running animation.
    running: Option<WheelScroll>,
}

/// The scrolling page area. It is its own view so the root view can draw
/// it cached: hovering the nav row or opening a menu then does not rebuild
/// the page. It re-renders when the page is notified (every page observes
/// the state) and when the shown page changes.
///
/// gpui moves a scroll area by three lines per mouse wheel step at once.
/// The page area eases to the new position over [`WHEEL_SCROLL_TIME`]
/// instead; touchpads (pixel deltas) scroll directly.
struct PageHost {
    state: Entity<AppState>,
    pages: Pages,
    /// Page drawn in the last render.
    shown: Page,
    /// Whether the live game banner covered the bottom in the last render.
    banner: bool,
    /// The page drawn hidden in the last frame, and whether it built
    /// loading placeholders ([`LoadProbe`]).
    probe: Rc<Cell<Option<(Page, bool)>>>,
    /// The page drawn hidden, and since when.
    waiting_since: Option<(Page, Instant)>,
    /// Scroll offset drawn in the last render.
    drawn_offset: Point<Pixels>,
    smooth: Rc<RefCell<Smooth>>,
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
            probe: Rc::default(),
            waiting_since: None,
            drawn_offset: Point::default(),
            smooth: Rc::default(),
            _observe,
        }
    }

    /// Turns a jump of the scroll offset made by a wheel step into an
    /// eased scroll, and moves a running one forward.
    fn ease_scroll(&mut self, handle: &gpui::ScrollHandle, window: &mut Window) {
        let mut smooth = self.smooth.borrow_mut();
        let wheel = std::mem::take(&mut smooth.wheel);
        let offset = handle.offset();
        if offset != self.drawn_offset {
            smooth.running = wheel.then(|| {
                // gpui clamps the offset only when it lays out the area.
                let max = handle.max_offset();
                let to = point(
                    offset.x.clamp(-max.width, px(0.)),
                    offset.y.clamp(-max.height, px(0.)),
                );
                WheelScroll {
                    from: self.drawn_offset,
                    to,
                    start: Instant::now(),
                }
            });
        }
        if let Some(scroll) = smooth.running {
            let t = scroll.start.elapsed().as_secs_f32() / WHEEL_SCROLL_TIME.as_secs_f32();
            if t >= 1. {
                handle.set_offset(scroll.to);
                smooth.running = None;
            } else {
                // Ease out: fast start, slow end.
                let k = 1. - (1. - t).powi(3);
                handle.set_offset(point(
                    scroll.from.x + (scroll.to.x - scroll.from.x) * k,
                    scroll.from.y + (scroll.to.y - scroll.from.y) * k,
                ));
                window.request_animation_frame();
            }
        }
        self.drawn_offset = handle.offset();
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
            // Navigation sets the offset itself; do not animate to it.
            self.smooth.borrow_mut().running = None;
            self.drawn_offset = handle.offset();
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
        // The next page loads hidden; show it once its last layout built
        // no loading placeholders, or after `PAGE_WAIT`.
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
                    // A probe from an earlier wait says nothing about now.
                    self.probe.set(None);
                    now
                }
            };
            let loading = !matches!(self.probe.get(), Some((p, false)) if p == page);
            if !loading || since.elapsed() >= PAGE_WAIT {
                tracing::debug!(
                    ?page,
                    waited_ms = since.elapsed().as_millis() as u64,
                    loading,
                    "showing the next page"
                );
                let state = self.state.clone();
                cx.defer(move |cx| state.update(cx, |s, cx| s.show_page(page, cx)));
            } else {
                window.request_animation_frame();
            }
        }
        self.ease_scroll(&handle, window);
        let smooth = self.smooth.clone();
        let wheel_handle = handle.clone();
        // Sees wheel steps before the scroll area moves: it marks them, and
        // during an animation it puts the offset at the animation's end so
        // quick steps add up.
        let wheel_listener = canvas(
            |_, _, _| {},
            move |bounds, _, window, _| {
                window.on_mouse_event(move |event: &ScrollWheelEvent, phase, _, _| {
                    // Only whole wheel steps animate. Trackpads send pixels
                    // on macOS and small line fractions on Windows; they
                    // already move smoothly and would only lag.
                    let step = match event.delta {
                        ScrollDelta::Lines(d) => d.x.abs().max(d.y.abs()),
                        ScrollDelta::Pixels(_) => 0.0,
                    };
                    if phase != DispatchPhase::Capture
                        || !bounds.contains(&event.position)
                        || step < 1.0
                    {
                        return;
                    }
                    let mut smooth = smooth.borrow_mut();
                    smooth.wheel = true;
                    if let Some(scroll) = smooth.running {
                        wheel_handle.set_offset(scroll.to);
                    }
                });
            },
        )
        .absolute()
        .size_full();
        div()
            .relative()
            .size_full()
            .child(wheel_listener)
            .when(waiting, |d| d.child(progress_bar()))
            .child(
                scroll_container("page-scroll").track_scroll(&handle).child(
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
                                .child(self.page_area(page, shown, waiting)),
                        ),
                ),
            )
    }
}

impl PageHost {
    /// The page on screen, and while `waiting`, `page` drawn hidden on top
    /// of it.
    ///
    /// Another page view sits at the element path it will have on screen,
    /// so its images and element state carry over when it shows. Another
    /// tab of the page on screen is a second copy of the same view: it goes
    /// inside the same image cache, so it shares the decoded images, under
    /// its own id, so its element state stays apart from the copy on screen.
    fn page_area(&self, page: Page, shown: Page, waiting: bool) -> AnyElement {
        let visible = self.pages.view(shown);
        if !waiting {
            return page_images(visible).into_any_element();
        }
        let probe = |child: AnyElement| LoadProbe {
            page,
            out: self.probe.clone(),
            child,
        };
        if page.same_view(shown) {
            let next = self.pages.view(page);
            let id = visible.entity_id();
            let cache = PageImages(("page-images", id).into());
            crate::sized_image::scope(
                ("page-sized-images", id),
                image_cache(cache)
                    .relative()
                    .child(visible)
                    .child(hidden_layer(
                        Some("next-tab"),
                        probe(next.into_any_element()),
                    )),
            )
            .into_any_element()
        } else {
            let next = page_images(self.pages.view(page)).into_any_element();
            div()
                .relative()
                .child(page_images(visible))
                .child(hidden_layer(None, probe(next)))
                .into_any_element()
        }
    }
}

/// Longest time the page on screen stays while the next one loads.
const PAGE_WAIT: Duration = Duration::from_secs(2);

/// `content` laid out but not painted, on top of the page on screen. Its
/// views render, so they request their data. Hidden elements take no
/// clicks. `id` puts its element state under its own path.
fn hidden_layer(id: Option<&'static str>, content: LoadProbe) -> AnyElement {
    let mut layer = div().absolute().top_0().left_0().w_full();
    layer.style().visibility = Some(Visibility::Hidden);
    let layer = layer.child(content);
    match id {
        Some(id) => layer.id(id).into_any_element(),
        None => layer.into_any_element(),
    }
}

/// Records in `out` whether laying out `child` (which renders its views)
/// built loading placeholders (`components::placeholders_built`).
struct LoadProbe {
    page: Page,
    out: Rc<Cell<Option<(Page, bool)>>>,
    child: AnyElement,
}

impl IntoElement for LoadProbe {
    type Element = Self;

    fn into_element(self) -> Self::Element {
        self
    }
}

impl Element for LoadProbe {
    type RequestLayoutState = ();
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
    ) -> (LayoutId, ()) {
        let before = crate::components::placeholders_built();
        let layout_id = crate::components::draw_hidden(|| self.child.request_layout(window, cx));
        let loading = crate::components::placeholders_built() > before;
        self.out.set(Some((self.page, loading)));
        (layout_id, ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: gpui::Bounds<Pixels>,
        _request_layout: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.child.prepaint(window, cx);
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: gpui::Bounds<Pixels>,
        _request_layout: &mut (),
        _prepaint: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.child.paint(window, cx);
    }
}

/// A thin accent bar at the top of the page area while the next page
/// loads. It shows only after 150 ms, so a fast switch draws nothing.
fn progress_bar() -> impl IntoElement {
    let delay = 0.15 / PAGE_WAIT.as_secs_f32();
    div()
        .absolute()
        .top_0()
        .left_0()
        .h(px(2.))
        .bg(theme::ACCENT)
        .with_animation("page-progress", Animation::new(PAGE_WAIT), move |bar, t| {
            let k = ((t - delay) / (1. - delay)).max(0.);
            bar.w(gpui::relative(0.9 * (1. - (1. - k).powi(2))))
                .opacity(if t < delay { 0. } else { 1. })
        })
}

/// Gives the page its own image caches. gpui's default cache keeps every
/// decoded image for the life of the app, in RAM and on the GPU. The id
/// names the page, so when another page is shown these caches are no longer
/// drawn: gpui drops them at the end of the frame, and that frees their
/// images. Re-renders of the same page keep the caches and their images.
/// [`PageImages`] holds the page's `img()` images, `sized_image::scope` its
/// `sized_img()` ones. Menus and tooltips (drawn deferred or as their own
/// views) still use the default cache for `img()`.
///
/// Images still decoding count as loading (`components::note_loading`), so
/// a hidden next page waits for them.
fn page_images(page: AnyView) -> impl IntoElement {
    let id = page.entity_id();
    image_cache(PageImages(("page-images", id).into()))
        .child(crate::sized_image::scope(("page-sized-images", id), page))
}

/// Provides a [`PageImageCache`] kept in the element state under its id,
/// like gpui's `retain_all`.
struct PageImages(ElementId);

impl ImageCacheProvider for PageImages {
    fn provide(&mut self, window: &mut Window, cx: &mut App) -> AnyImageCache {
        window
            .with_global_id(self.0.clone(), |id, window| {
                window.with_element_state::<Entity<PageImageCache>, _>(id, |cache, _| {
                    let cache = cache.unwrap_or_else(|| {
                        let inner = RetainAllImageCache::new(cx);
                        cx.new(|_| PageImageCache(inner))
                    });
                    (cache.clone(), cache)
                })
            })
            .into()
    }
}

/// gpui's retain-all image cache that marks the page as loading while an
/// image decodes.
struct PageImageCache(Entity<RetainAllImageCache>);

impl ImageCache for PageImageCache {
    fn load(
        &mut self,
        resource: &Resource,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<Result<Arc<RenderImage>, ImageCacheError>> {
        let image = self
            .0
            .update(cx, |cache, cx| cache.load(resource, window, cx));
        if image.is_none() {
            crate::components::note_loading();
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
