//! Root view of the main window: sidebar, top bar, the current page and
//! the toast stack.
//!
//! Layout (docs/UI_REFERENCE.md, "App shell"):
//! ```text
//! row
//!   sidebar   64px: app mark, nav icons, spacer, settings, connection dot
//!   column
//!     top bar 48px: back / forward, search (up to 640px), spacer, patch
//!     content scrolls; the page is centered, max 1280px wide, 24px padding
//! toasts      bottom right, over everything
//! ```
//! The top bar has no page title; pages draw their own header
//! (`components::PageHeader`). The search field finds champions by name
//! and players by Riot ID; Ctrl K (Cmd K on macOS) focuses it from
//! anywhere, Escape closes its dropdown.
//!
//! The root view also opens and closes the overlay window when "overlay
//! enabled" and "in a game" change.

use gpui::{
    AnyElement, Context, Entity, IntoElement, KeyBinding, MouseButton, Render, SharedString,
    Subscription, Window, actions, deferred, div, prelude::*, px,
};
use rl_engine::lcu::GameflowPhase;

use crate::assets::icons;
use crate::components::{
    TextInput, TextInputEvent, champion_icon, icon, icon_button, micro_text, scroll_container,
    toast_stack, tooltip,
};
use crate::overlay;
use crate::state::AppState;
use crate::theme;
use crate::views::{Page, Pages};

actions!(app_view, [FocusSearch, CloseSearch]);

/// Key context of the top bar search, for the Escape binding.
const SEARCH_CONTEXT: &str = "TopSearch";

/// Champion rows shown in the search dropdown.
const MAX_CHAMPION_RESULTS: usize = 5;

/// Height of a search dropdown row.
const RESULT_ROW_HEIGHT: f32 = 40.;

/// The main window's root view.
pub struct AppView {
    state: Entity<AppState>,
    pages: Pages,
    overlay_wanted: bool,
    search: Entity<TextInput>,
    search_open: bool,
    _subscriptions: Vec<Subscription>,
}

impl AppView {
    /// Creates the root view and every page.
    pub fn new(state: Entity<AppState>, cx: &mut Context<Self>) -> Self {
        cx.bind_keys([
            KeyBinding::new("secondary-k", FocusSearch, None),
            KeyBinding::new("escape", CloseSearch, Some(SEARCH_CONTEXT)),
        ]);
        let pages = Pages::new(&state, cx);
        let search = cx.new(|cx| {
            TextInput::new("Search Riot ID or champion", cx)
                .with_leading_icon(icons::SEARCH)
                .with_key_hint(if cfg!(target_os = "macos") {
                    "Cmd K"
                } else {
                    "Ctrl K"
                })
        });
        let observe = cx.observe(&state, |this, state, cx| {
            let wanted = {
                let s = state.read(cx);
                s.settings.overlay.enabled && (s.in_game() || s.live_game.is_some())
            };
            if wanted != this.overlay_wanted {
                this.overlay_wanted = wanted;
                overlay::set_open(wanted, &state, cx);
            }
            cx.notify();
        });
        let search_events = cx.subscribe(&search, |this, input, event, cx| match event {
            TextInputEvent::Changed => {
                this.search_open = !input.read(cx).text().trim().is_empty();
                cx.notify();
            }
            TextInputEvent::Submitted => {
                let query = input.read(cx).text().trim().to_owned();
                let first = this.champion_matches(&query, cx).first().map(|(id, _)| *id);
                if query.contains('#') {
                    this.search_player(query, cx);
                } else if let Some(id) = first {
                    this.open_champion(id, cx);
                }
            }
        });
        AppView {
            state,
            pages,
            overlay_wanted: false,
            search,
            search_open: false,
            _subscriptions: vec![observe, search_events],
        }
    }

    // ------------------------------------------------------------ search

    /// Champions whose name contains `query` (case-insensitive), names
    /// starting with it first, at most [`MAX_CHAMPION_RESULTS`].
    fn champion_matches(&self, query: &str, cx: &Context<Self>) -> Vec<(i64, String)> {
        let query = query.trim().to_lowercase();
        let Some(data) = self.state.read(cx).static_data.as_deref() else {
            return Vec::new();
        };
        if query.is_empty() {
            return Vec::new();
        }
        let mut found: Vec<(bool, i64, String)> = data
            .champions
            .iter()
            .filter_map(|(&id, c)| {
                let name = c.name.to_lowercase();
                name.contains(&query)
                    .then(|| (!name.starts_with(&query), id, c.name.clone()))
            })
            .collect();
        found.sort_by(|a, b| (a.0, &a.2).cmp(&(b.0, &b.2)));
        found
            .into_iter()
            .take(MAX_CHAMPION_RESULTS)
            .map(|(_, id, name)| (id, name))
            .collect()
    }

    fn close_search(&mut self, cx: &mut Context<Self>) {
        self.search_open = false;
        self.search.update(cx, |input, cx| input.clear(cx));
        cx.notify();
    }

    fn open_champion(&mut self, champion_id: i64, cx: &mut Context<Self>) {
        self.close_search(cx);
        self.state
            .update(cx, |s, cx| s.open_champion(champion_id, None, cx));
    }

    fn search_player(&mut self, riot_id: String, cx: &mut Context<Self>) {
        self.close_search(cx);
        self.state.update(cx, |s, cx| {
            s.lookup_summoner(&riot_id, cx);
            s.navigate(Page::Search, cx);
        });
    }

    /// The dropdown under the search field: a Champions group and a
    /// Players group of 40px rows.
    fn search_results(&self, cx: &mut Context<Self>) -> AnyElement {
        let query = self.search.read(cx).text().trim().to_owned();
        let champions = self.champion_matches(&query, cx);
        let state = self.state.read(cx);

        let group_label = |text: &'static str| {
            div()
                .px(theme::SPACE_3)
                .pt(theme::SPACE_2)
                .pb(theme::SPACE_1)
                .child(micro_text(text))
        };
        let row = |id: (&'static str, usize)| {
            div()
                .id(id)
                .flex()
                .items_center()
                .gap(theme::SPACE_2)
                .h(px(RESULT_ROW_HEIGHT))
                .px(theme::SPACE_3)
                .rounded(theme::RADIUS_SMALL)
                .cursor_pointer()
                .hover(|s| s.bg(theme::HOVER))
        };

        let mut list = div()
            .flex()
            .flex_col()
            .p(theme::SPACE_1)
            .child(group_label("Champions"));
        if champions.is_empty() {
            list = list.child(
                div()
                    .px(theme::SPACE_3)
                    .h(px(RESULT_ROW_HEIGHT))
                    .flex()
                    .items_center()
                    .text_size(theme::META)
                    .text_color(theme::TEXT_HINT)
                    .child("No champion matches"),
            );
        }
        for (i, (id, name)) in champions.into_iter().enumerate() {
            let portrait = champion_icon(state.champion_image(id), &name, px(24.));
            list = list.child(
                row(("top-search-champion", i))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| this.open_champion(id, cx)),
                    )
                    .child(portrait)
                    .child(div().text_size(theme::BODY).child(name)),
            );
        }

        list = list.child(group_label("Players"));
        if query.contains('#') {
            let riot_id = query.clone();
            list = list.child(
                row(("top-search-player", 0))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| this.search_player(riot_id.clone(), cx)),
                    )
                    .child(
                        div()
                            .size(px(24.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded_full()
                            .bg(theme::RAISED)
                            .child(icon(icons::SEARCH, px(14.), theme::TEXT_LABEL)),
                    )
                    .child(
                        div()
                            .text_size(theme::BODY)
                            .child(format!("Look up {query}")),
                    ),
            );
        } else {
            list = list.child(
                div()
                    .px(theme::SPACE_3)
                    .h(px(RESULT_ROW_HEIGHT))
                    .flex()
                    .items_center()
                    .text_size(theme::META)
                    .text_color(theme::TEXT_HINT)
                    .child("Type Name#TAG to look up a player"),
            );
        }

        deferred(
            div()
                .id("top-search-results")
                .absolute()
                .top(px(40.))
                .left_0()
                .w_full()
                .occlude()
                .bg(theme::SHADE6)
                .border_1()
                .border_color(theme::SHADE4)
                .rounded(theme::RADIUS_SMALL)
                .child(list),
        )
        .with_priority(1)
        .into_any_element()
    }

    // ------------------------------------------------------------ sidebar

    fn sidebar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let state = self.state.read(cx);
        let current = state.page;
        let champ_select_active = state.phase == GameflowPhase::ChampSelect;
        let in_game = state.in_game();
        let (dot_color, dot_text) = if state.connected() {
            let who = state
                .summoner_name()
                .unwrap_or_else(|| "League client".to_owned());
            (theme::WIN, format!("Connected: {who}"))
        } else {
            (theme::TEXT_HINT, "League client not found".to_owned())
        };

        let nav = Page::MAIN.into_iter().map(|page| {
            let active = match page {
                Page::ChampSelect => champ_select_active,
                Page::LiveGame => in_game,
                _ => false,
            };
            self.nav_item(page, current == page, active)
        });

        div()
            .flex()
            .flex_col()
            .items_center()
            .flex_none()
            .w(theme::SIDEBAR_WIDTH)
            .h_full()
            .pt(theme::SPACE_4)
            .pb(theme::SPACE_4)
            .gap(theme::SPACE_1)
            .bg(theme::SHADE8)
            .border_r_1()
            .border_color(theme::SHADE6)
            .child(
                div()
                    .id("app-mark")
                    .mb(theme::SPACE_4)
                    .tooltip(tooltip("Riftlight"))
                    .child(icon(icons::LOGO, px(32.), theme::PRIMARY)),
            )
            .children(nav)
            .child(div().flex_1())
            .child(self.nav_item(Page::Settings, current == Page::Settings, false))
            .child(
                div()
                    .id("connection-dot")
                    .size(px(24.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .mt(theme::SPACE_2)
                    .tooltip(tooltip(dot_text))
                    .child(div().size(px(8.)).rounded(px(4.)).bg(dot_color)),
            )
    }

    fn nav_item(&self, page: Page, selected: bool, phase_active: bool) -> AnyElement {
        let state = self.state.clone();
        let icon_color = if selected {
            theme::PRIMARY
        } else {
            theme::TEXT_LABEL
        };
        div()
            .id(page.id())
            .relative()
            .w(theme::SIDEBAR_WIDTH)
            .h(px(48.))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .tooltip(tooltip(page.title()))
            .on_click(move |_, _, cx| state.update(cx, |s, cx| s.navigate(page, cx)))
            .when(selected, |this| {
                this.child(
                    div()
                        .absolute()
                        .left_0()
                        .top(px(12.))
                        .w(px(3.))
                        .h(px(24.))
                        .rounded_r(px(2.))
                        .bg(theme::PRIMARY),
                )
            })
            .child(
                div()
                    .id((page.id(), 1usize))
                    .relative()
                    .size(px(40.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(theme::RADIUS_SMALL)
                    .hover(|s| s.bg(theme::HOVER))
                    .child(icon(page.icon(), px(22.), icon_color))
                    .when(phase_active, |this| {
                        this.child(
                            div()
                                .absolute()
                                .top(px(6.))
                                .right(px(6.))
                                .size(px(7.))
                                .rounded(px(4.))
                                .bg(theme::PRIMARY),
                        )
                    }),
            )
            .into_any_element()
    }

    // ------------------------------------------------------------ top bar

    fn top_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let state = self.state.read(cx);
        let patch = state.patch().map(|p| format!("Patch {p}"));
        let (can_back, can_forward) = (state.can_go_back(), state.can_go_forward());
        let back_state = self.state.clone();
        let forward_state = self.state.clone();
        let results = self.search_open.then(|| self.search_results(cx));

        div()
            .flex()
            .items_center()
            .flex_none()
            .gap(theme::SPACE_3)
            .h(theme::TOP_BAR_HEIGHT)
            .px(theme::SPACE_3)
            .bg(theme::NAV_BAR)
            .border_b_1()
            .border_color(theme::SHADE6)
            .child(
                div()
                    .flex()
                    .gap(theme::SPACE_1)
                    .child(
                        icon_button("nav-back", icons::CHEVRON_LEFT, px(32.))
                            .tooltip(tooltip("Back"))
                            .when(!can_back, |b| b.opacity(0.4))
                            .on_click(move |_, _, cx| back_state.update(cx, |s, cx| s.go_back(cx))),
                    )
                    .child(
                        icon_button("nav-forward", icons::CHEVRON_RIGHT, px(32.))
                            .tooltip(tooltip("Forward"))
                            .when(!can_forward, |b| b.opacity(0.4))
                            .on_click(move |_, _, cx| {
                                forward_state.update(cx, |s, cx| s.go_forward(cx))
                            }),
                    ),
            )
            .child(
                div()
                    .id("top-search")
                    .key_context(SEARCH_CONTEXT)
                    .relative()
                    .flex_1()
                    .max_w(px(640.))
                    .on_action(cx.listener(|this, _: &CloseSearch, window, cx| {
                        this.close_search(cx);
                        window.blur();
                    }))
                    .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                        if this.search_open {
                            this.search_open = false;
                            cx.notify();
                        }
                    }))
                    .child(self.search.clone())
                    .children(results),
            )
            .child(div().flex_1())
            .when_some(patch, |this, patch| {
                this.child(
                    div()
                        .text_size(theme::META)
                        .text_color(theme::TEXT_SECONDARY)
                        .child(SharedString::from(patch)),
                )
            })
    }
}

impl Render for AppView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let page = self.state.read(cx).page;
        let page_view = self.pages.view(page);
        div()
            .relative()
            .size_full()
            .flex()
            .font_family(theme::FONT_FAMILY)
            .text_size(theme::BODY)
            .text_color(theme::TEXT)
            .bg(theme::SHADE9)
            .on_action(cx.listener(|this, _: &FocusSearch, window, cx| {
                this.search.read(cx).focus(window);
                if !this.search.read(cx).text().trim().is_empty() {
                    this.search_open = true;
                    cx.notify();
                }
            }))
            .child(self.sidebar(cx))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .h_full()
                    .min_w_0()
                    .child(self.top_bar(cx))
                    .child(div().flex_1().min_h_0().child(
                        scroll_container("page-scroll").child(
                            div().flex().justify_center().p(theme::SPACE_6).child(
                                div().w_full().max_w(theme::PAGE_MAX_WIDTH).child(page_view),
                            ),
                        ),
                    )),
            )
            .child(toast_stack(&self.state, cx))
    }
}
