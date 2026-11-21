//! Root view of the main window: sidebar, top bar, the current page and
//! the toast stack.
//!
//! Layout (docs/UI_REFERENCE.md, "App shell"):
//! ```text
//! row
//!   sidebar   64px: app mark and wordmark, nav icons, spacer, settings, connection dot
//!   column
//!     top bar 48px: back / forward, page title, spacer, summoner, patch
//!     content scrolls; the page is centered, max 1280px wide, 24px padding
//! toasts      bottom right, over everything
//! ```
//! The root view also opens and closes the overlay window when "overlay
//! enabled" and "in a game" change.

use gpui::{
    AnyElement, Context, Entity, IntoElement, Render, SharedString, Subscription, Window, div,
    prelude::*, px,
};
use rl_engine::lcu::GameflowPhase;

use crate::assets::icons;
use crate::components::{icon, icon_button, scroll_container, toast_stack, tooltip};
use crate::overlay;
use crate::state::AppState;
use crate::theme;
use crate::views::{Page, Pages};

/// The main window's root view.
pub struct AppView {
    state: Entity<AppState>,
    pages: Pages,
    overlay_wanted: bool,
    _observe: Subscription,
}

impl AppView {
    /// Creates the root view and every page.
    pub fn new(state: Entity<AppState>, cx: &mut Context<Self>) -> Self {
        let pages = Pages::new(&state, cx);
        let _observe = cx.observe(&state, |this, state, cx| {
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
        AppView {
            state,
            pages,
            overlay_wanted: false,
            _observe,
        }
    }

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
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(2.))
                    .mb(theme::SPACE_3)
                    .child(icon(icons::LOGO, px(32.), theme::PRIMARY))
                    .child(
                        div()
                            .text_size(px(10.))
                            .font_weight(theme::SEMIBOLD)
                            .text_color(theme::TEXT)
                            .child("Riftlight"),
                    ),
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

    fn top_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let state = self.state.read(cx);
        let title = state.page.title();
        let patch = state.patch().map(|p| format!("Patch {p}"));
        let summoner = state.summoner_name();
        let (can_back, can_forward) = (state.can_go_back(), state.can_go_forward());
        let back_state = self.state.clone();
        let forward_state = self.state.clone();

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
                            .when(!can_back, |b| b.opacity(0.4))
                            .on_click(move |_, _, cx| back_state.update(cx, |s, cx| s.go_back(cx))),
                    )
                    .child(
                        icon_button("nav-forward", icons::CHEVRON_RIGHT, px(32.))
                            .when(!can_forward, |b| b.opacity(0.4))
                            .on_click(move |_, _, cx| {
                                forward_state.update(cx, |s, cx| s.go_forward(cx))
                            }),
                    ),
            )
            .child(
                div()
                    .text_size(theme::TITLE)
                    .font_weight(theme::SEMIBOLD)
                    .text_color(theme::TEXT)
                    .child(SharedString::from(title)),
            )
            .child(div().flex_1())
            .when_some(summoner, |this, name| {
                this.child(
                    div()
                        .text_size(theme::META)
                        .text_color(theme::TEXT_SECONDARY)
                        .child(name),
                )
            })
            .when_some(patch, |this, patch| {
                this.child(
                    div()
                        .text_size(theme::META)
                        .text_color(theme::TEXT_HINT)
                        .child(patch),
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
