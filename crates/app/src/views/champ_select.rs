//! Champion Select: ban suggestions and the build panel for the local pick
//! (docs/UI_REFERENCE.md, "Champion select build panel").
//!
//! The page has two tabs. Ban Suggestions is open until the local player
//! locks a champion, then the page switches to Builds by itself (a tab the
//! user picks stays until that automatic choice changes again).
//!
//! Builds (pick phase layout):
//! ```text
//! card, padding 12
//!   header row 48px: segmented tabs | countdown, queue, champion, role, "vs" matchup
//!   row, gap 24
//!     list 328px (own inner card, scrolls): import row, the build, both teams
//!     column flex 1
//!       patch label, right-aligned
//!       row: runes (flex 1, centered) | spells + items (240px), titles with import toggles
//!       Ability Max Order and the level grid
//! ```
//!
//! Ban Suggestions (ban phase layout):
//! ```text
//! column
//!   header row 75px, bottom divider: underline tabs | countdown, "vs", role dropdown, icon buttons
//!   row
//!     left 33%: search input, collapsible "Bans Tier List" (70px rows)
//!     right flex 1: bans so far, divider, "Meta ban suggestions", 3-column card grid
//! ```
//!
//! Suggestions come from the tier list of the chosen role (the assigned
//! position by default), minus banned and locked champions. The countdown
//! runs from `view.time_left` minus `view.received_at.elapsed()`; the state
//! re-renders once per second during champ select.

use std::collections::HashSet;

use gpui::{
    AnchoredPositionMode, AnyElement, Context, Div, Entity, IntoElement, MouseButton, Pixels,
    Render, Rgba, SharedString, Stateful, Subscription, Window, anchored, deferred, div, point,
    prelude::*, px, relative,
};
use rl_engine::stats::{Role, TierEntry};
use rl_engine::{
    BuildOrigin, BuildSource, ChampSelectMember, ChampSelectView, Command, ImportReport, RankView,
    Settings, SourcedBuild,
};

use crate::assets::icons;
use crate::components::{
    ButtonStyle, TextInput, TextInputEvent, button, card, champion_icon, divider, dropdown_button,
    empty_state, icon, item_icon, role_icon, role_name, skeleton, tabular, tier_badge, toggle,
    tooltip, truncate_chars,
};
use crate::format::{format_count, format_percent};
use crate::state::AppState;
use crate::theme;
use crate::views::Page;
use crate::views::build_widget::{
    build_list, build_list_row, item_groups, rune_page, skill_order, summoner_spells,
};
use crate::views::match_row::queue_name;

/// Height of the Builds header row.
const PICK_HEADER_HEIGHT: Pixels = px(48.);
/// Height of the Ban Suggestions header row.
const BAN_HEADER_HEIGHT: Pixels = px(75.);
/// Width of the build list column.
const LIST_WIDTH: Pixels = px(328.);
/// Width of the spells and items column.
const SIDE_WIDTH: Pixels = px(240.);
/// The build card never gets shorter than this, so the list has room.
const BUILD_MIN_HEIGHT: Pixels = px(630.);
/// Portrait size in team rows.
const TEAM_PORTRAIT: Pixels = px(36.);
/// Height of a team row.
const TEAM_ROW_HEIGHT: Pixels = px(52.);
/// Summoner spell size in team rows.
const ROW_SPELL: Pixels = px(22.);
/// Ban portrait size next to the team labels.
const LABEL_BAN: Pixels = px(20.);
/// Height of a row in the bans tier list.
const BAN_ROW_HEIGHT: Pixels = px(70.);
/// Portrait size in the bans tier list.
const BAN_ROW_PORTRAIT: Pixels = px(52.);
/// Portrait size on suggestion cards.
const SUGGESTION_PORTRAIT: Pixels = px(64.);
/// Portrait size of the bans made so far.
const BANNED_PORTRAIT: Pixels = px(48.);
/// Number of suggestion cards.
const SUGGESTIONS: usize = 6;
/// Countdowns at or under this many seconds turn yellow.
const COUNTDOWN_WARNING_SECS: u64 = 10;
/// Opacity of a champion that is only hovered, not locked in.
const HOVER_DIM: f32 = 0.45;

/// The two tabs of the page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tab {
    Suggestions,
    Builds,
}

/// The tab the page opens on: Builds once the local pick is locked or the
/// draft is over, Ban Suggestions before that.
fn auto_tab(view: &ChampSelectView) -> Tab {
    let locked = view.my_pick.as_ref().is_some_and(|p| p.locked);
    if locked || matches!(view.phase.as_str(), "FINALIZATION" | "GAME_STARTING") {
        Tab::Builds
    } else {
        Tab::Suggestions
    }
}

/// The Champion Select page.
pub struct ChampSelectPage {
    state: Entity<AppState>,
    /// Search field of the bans tier list.
    search: Entity<TextInput>,
    /// The tab the user clicked and the automatic tab at that moment. The
    /// choice is dropped when the automatic tab changes.
    chosen: Option<(Tab, Tab)>,
    /// Role of the ban suggestions, `None` for the local player's role.
    ban_role: Option<Role>,
    role_menu_open: bool,
    tier_list_collapsed: bool,
    _subscriptions: Vec<Subscription>,
}

impl ChampSelectPage {
    /// Creates the page. Called once by `Pages::new`.
    pub fn new(state: Entity<AppState>, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| TextInput::new("Search...", cx).with_leading_icon(icons::SEARCH));
        let _subscriptions = vec![
            cx.observe(&state, |_, _, cx| cx.notify()),
            cx.subscribe(&search, |_, _, event, cx| {
                if *event == TextInputEvent::Changed {
                    cx.notify();
                }
            }),
        ];
        Self {
            state,
            search,
            chosen: None,
            ban_role: None,
            role_menu_open: false,
            tier_list_collapsed: false,
            _subscriptions,
        }
    }

    fn tab(&self, auto: Tab) -> Tab {
        match self.chosen {
            Some((tab, at)) if at == auto => tab,
            _ => auto,
        }
    }

    fn select_tab(&mut self, tab: Tab, auto: Tab, cx: &mut Context<Self>) {
        self.chosen = Some((tab, auto));
        cx.notify();
    }

    /// Requests the tier list of `role` once. Not inside render: updating
    /// the state notifies observers.
    fn ensure_tier_list(&self, role: Role, cx: &mut Context<Self>) {
        let state = self.state.read(cx);
        if state.tier_lists.contains_key(&role) || state.tier_lists_loading.contains(&role) {
            return;
        }
        let entity = self.state.clone();
        cx.defer(move |cx| entity.update(cx, |state, cx| state.load_tier_list(role, cx)));
    }

    // ------------------------------------------------------------ builds

    fn render_builds(&self, view: &ChampSelectView, auto: Tab, cx: &Context<Self>) -> Div {
        let state = self.state.read(cx);
        card()
            .p(theme::SPACE_3)
            .gap(theme::SPACE_3)
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(theme::SPACE_3)
                    .min_h(PICK_HEADER_HEIGHT)
                    .child(self.pick_tabs(auto, cx))
                    .child(div().flex_1())
                    .child(countdown(view))
                    .children(view.queue_id.map(|q| info_chip(None, queue_name(q))))
                    .children(view.my_pick.as_ref().map(|pick| {
                        let name = state.champion_name(pick.champion_id).unwrap_or("Unknown");
                        info_chip(
                            Some(champion_icon(
                                state.champion_image(pick.champion_id),
                                name,
                                px(20.),
                            )),
                            name.to_owned(),
                        )
                    }))
                    .child(info_chip(
                        Some(
                            role_icon(view.my_role, px(16.), theme::TEXT_LABEL).into_any_element(),
                        ),
                        role_name(view.my_role),
                    ))
                    .child(
                        div()
                            .text_size(theme::BODY)
                            .font_weight(theme::SEMIBOLD)
                            .text_color(theme::TEXT_SECONDARY)
                            .child("vs"),
                    )
                    .child(matchup_chip(state, view)),
            )
            .child(build_body(state, &self.state, view))
    }

    /// Segmented [Suggestions | Builds] tabs: 36px, 16px icon and label,
    /// the selected one raised.
    fn pick_tabs(&self, auto: Tab, cx: &Context<Self>) -> Div {
        let selected = self.tab(auto);
        div()
            .flex()
            .flex_none()
            .h(theme::CONTROL_HEIGHT)
            .bg(theme::RAISED)
            .rounded(theme::RADIUS_SMALL)
            .children(
                [
                    (Tab::Suggestions, icons::GRID, "Suggestions"),
                    (Tab::Builds, icons::SWORDS, "Builds"),
                ]
                .into_iter()
                .enumerate()
                .map(|(i, (tab, path, label))| {
                    let active = tab == selected;
                    div()
                        .id(("champ-select-tab", i))
                        .flex()
                        .items_center()
                        .gap(theme::SPACE_2)
                        .h_full()
                        .px(theme::SPACE_3)
                        .rounded(theme::RADIUS_SMALL)
                        .text_size(theme::BODY)
                        .font_weight(theme::SEMIBOLD)
                        .cursor_pointer()
                        .when(active, |d| d.bg(theme::SHADE5).text_color(theme::TEXT))
                        .when(!active, |d| {
                            d.text_color(theme::TEXT_SECONDARY)
                                .hover(|s| s.text_color(theme::TEXT))
                        })
                        .on_click(cx.listener(move |page, _, _, cx| page.select_tab(tab, auto, cx)))
                        .child(icon(
                            path,
                            px(16.),
                            if active {
                                theme::TEXT
                            } else {
                                theme::TEXT_LABEL
                            },
                        ))
                        .child(label)
                }),
            )
    }

    // ------------------------------------------------------------ ban suggestions

    fn render_suggestions(
        &self,
        view: &ChampSelectView,
        auto: Tab,
        role: Role,
        cx: &Context<Self>,
    ) -> Div {
        let state = self.state.read(cx);
        let taken = unavailable(view);
        let list = state.tier_lists.get(&role);
        let loading = list.is_none();
        let entries: Vec<&TierEntry> = list
            .map(|l| {
                l.entries
                    .iter()
                    .filter(|e| !taken.contains(&e.stats.champion_id))
                    .collect()
            })
            .unwrap_or_default();
        let query = self.search.read(cx).text().trim().to_lowercase();
        let listed: Vec<&TierEntry> = entries
            .iter()
            .copied()
            .filter(|e| {
                query.is_empty()
                    || state
                        .champion_name(e.stats.champion_id)
                        .is_some_and(|n| n.to_lowercase().contains(&query))
            })
            .collect();
        let patch = list.and_then(|l| l.patch.clone());

        div()
            .flex()
            .flex_col()
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(theme::SPACE_3)
                    .min_h(BAN_HEADER_HEIGHT)
                    .border_b_1()
                    .border_color(theme::BORDER)
                    .child(self.ban_tabs(auto, cx))
                    .child(div().flex_1())
                    .child(countdown(view))
                    .child(versus_chip(state, view, role))
                    .child(self.role_dropdown(role, cx))
                    .child(self.shortcut_buttons(cx)),
            )
            .child(
                div()
                    .flex()
                    .items_start()
                    .child(
                        div()
                            .w(relative(0.33))
                            .flex_none()
                            .flex()
                            .flex_col()
                            .gap(theme::SPACE_4)
                            .pt(theme::SPACE_4)
                            .pr(theme::SPACE_4)
                            .child(self.search.clone())
                            .child(self.bans_tier_list(state, &listed, loading, cx)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .flex()
                            .flex_col()
                            .gap(theme::SPACE_6)
                            .pt(theme::SPACE_6)
                            .pl(px(40.))
                            .child(bans_so_far(state, view))
                            .child(divider())
                            .child(suggestion_grid(state, &entries, role, patch, loading)),
                    ),
            )
    }

    /// [Ban Suggestions | Builds] text tabs with a full-width accent line
    /// under the selected one.
    fn ban_tabs(&self, auto: Tab, cx: &Context<Self>) -> Div {
        let selected = self.tab(auto);
        div().flex().h(BAN_HEADER_HEIGHT).children(
            [
                (Tab::Suggestions, icons::GRID, "Ban Suggestions"),
                (Tab::Builds, icons::SWORDS, "Builds"),
            ]
            .into_iter()
            .enumerate()
            .map(|(i, (tab, path, label))| {
                let active = tab == selected;
                div()
                    .id(("champ-select-tab", i))
                    .relative()
                    .h_full()
                    .flex()
                    .items_center()
                    .gap(theme::SPACE_2)
                    .px(theme::SPACE_4)
                    .text_size(theme::SECTION)
                    .font_weight(theme::SEMIBOLD)
                    .cursor_pointer()
                    .text_color(if active {
                        theme::TEXT
                    } else {
                        theme::TEXT_HINT
                    })
                    .when(!active, |d| {
                        d.hover(|s| s.text_color(theme::TEXT_SECONDARY))
                    })
                    .on_click(cx.listener(move |page, _, _, cx| page.select_tab(tab, auto, cx)))
                    .child(icon(
                        path,
                        px(18.),
                        if active {
                            theme::TEXT
                        } else {
                            theme::TEXT_HINT
                        },
                    ))
                    .child(label)
                    .when(active, |d| {
                        d.child(
                            div()
                                .absolute()
                                .left_0()
                                .right_0()
                                .bottom(px(-1.))
                                .h(px(2.))
                                .bg(theme::PRIMARY),
                        )
                    })
            }),
        )
    }

    /// The role whose tier list feeds the suggestions, with a menu.
    fn role_dropdown(&self, role: Role, cx: &Context<Self>) -> Stateful<Div> {
        let trigger = dropdown_button(
            "champ-select-role",
            Some(role_icon(Some(role), px(16.), theme::TEXT).into_any_element()),
            role_name(Some(role)),
        )
        .font_weight(theme::SEMIBOLD)
        .on_click(cx.listener(|page, _, _, cx| {
            page.role_menu_open = !page.role_menu_open;
            cx.notify();
        }));
        let menu = div()
            .id("champ-select-role-menu")
            .w(px(160.))
            .occlude()
            .p(theme::SPACE_1)
            .bg(theme::RAISED)
            .border_1()
            .border_color(theme::SHADE4)
            .rounded(theme::RADIUS_SMALL)
            .children(Role::ALL.into_iter().enumerate().map(|(i, option)| {
                let active = option == role;
                div()
                    .id(("champ-select-role-option", i))
                    .flex()
                    .items_center()
                    .gap(theme::SPACE_2)
                    .h(px(32.))
                    .px(theme::SPACE_2)
                    .rounded(px(4.))
                    .text_size(theme::BODY)
                    .cursor_pointer()
                    .text_color(if active {
                        theme::TEXT
                    } else {
                        theme::TEXT_SECONDARY
                    })
                    .when(active, |d| d.bg(theme::HOVER))
                    .hover(|s| s.bg(theme::HOVER).text_color(theme::TEXT))
                    // Mouse down, not click: the outside-click handler closes
                    // the menu on the same mouse down.
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |page, _, _, cx| {
                            page.ban_role = Some(option);
                            page.role_menu_open = false;
                            cx.notify();
                        }),
                    )
                    .child(role_icon(Some(option), px(16.), theme::TEXT_LABEL))
                    .child(role_name(Some(option)))
            }));
        div()
            .id("champ-select-role-dropdown")
            .relative()
            .child(trigger)
            .when(self.role_menu_open, |d| {
                d.on_mouse_down_out(cx.listener(|page, _, _, cx| {
                    page.role_menu_open = false;
                    cx.notify();
                }))
                .child(deferred(
                    anchored()
                        .position_mode(AnchoredPositionMode::Local)
                        .position(point(px(0.), theme::CONTROL_HEIGHT + theme::SPACE_1))
                        .snap_to_window_with_margin(theme::SPACE_2)
                        .child(menu),
                ))
            })
    }

    /// Two icon buttons in one group: the tier list and the import
    /// settings.
    fn shortcut_buttons(&self, cx: &Context<Self>) -> Div {
        let button = |i: usize, path: &'static str, tip: &'static str, page: Page| {
            div()
                .id(("champ-select-shortcut", i))
                .w(px(45.))
                .h_full()
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .when(i > 0, |d| d.border_l_1().border_color(theme::BORDER))
                .hover(|s| s.bg(theme::SHADE5))
                .tooltip(tooltip(tip))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.state.update(cx, |state, cx| state.navigate(page, cx));
                }))
                .child(icon(path, px(18.), theme::TEXT_LABEL))
        };
        div()
            .flex()
            .flex_none()
            .h(theme::CONTROL_HEIGHT)
            .bg(theme::RAISED)
            .border_1()
            .border_color(theme::BORDER)
            .rounded(theme::RADIUS_SMALL)
            .overflow_hidden()
            .child(button(0, icons::GRID, "Tier list", Page::Champions))
            .child(button(1, icons::GEAR, "Import settings", Page::Settings))
    }

    /// The collapsible "Bans Tier List" card with 70px rows.
    fn bans_tier_list(
        &self,
        state: &AppState,
        entries: &[&TierEntry],
        loading: bool,
        cx: &Context<Self>,
    ) -> Div {
        let collapsed = self.tier_list_collapsed;
        let header = div()
            .id("champ-select-tier-list-toggle")
            .flex()
            .items_center()
            .justify_between()
            .h(px(40.))
            .px(theme::SPACE_3)
            .cursor_pointer()
            .on_click(cx.listener(|page, _, _, cx| {
                page.tier_list_collapsed = !page.tier_list_collapsed;
                cx.notify();
            }))
            .child(
                div()
                    .px(theme::SPACE_2)
                    .py(px(3.))
                    .rounded(px(4.))
                    .bg(theme::alpha(theme::LOSS, 0.22))
                    .text_size(theme::SECTION)
                    .font_weight(theme::MEDIUM)
                    .text_color(theme::LOSS)
                    .child("Bans Tier List"),
            )
            .child(icon(
                if collapsed {
                    icons::CHEVRON_RIGHT
                } else {
                    icons::CARET_DOWN
                },
                px(16.),
                theme::TEXT_LABEL,
            ));
        let body = if loading {
            div().flex().flex_col().children((0..5).map(|_| {
                div()
                    .flex()
                    .items_center()
                    .gap(theme::SPACE_3)
                    .h(BAN_ROW_HEIGHT)
                    .px(theme::SPACE_3)
                    .child(skeleton(BAN_ROW_PORTRAIT, BAN_ROW_PORTRAIT))
                    .child(skeleton(px(140.), px(32.)))
            }))
        } else if entries.is_empty() {
            empty_state("No champions to show.")
        } else {
            div().flex().flex_col().children(
                entries
                    .iter()
                    .enumerate()
                    .map(|(i, e)| ban_row(state, i, e)),
            )
        };
        div()
            .flex()
            .flex_col()
            .py(theme::SPACE_2)
            .bg(theme::SURFACE)
            .border_1()
            .border_color(theme::BORDER)
            .rounded(theme::RADIUS_CARD)
            .child(header)
            .when(!collapsed, |d| d.child(body))
    }
}

impl Render for ChampSelectPage {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(view) = self.state.read(cx).champ_select.clone() else {
            return div().flex().flex_col().child(card().child(empty_state(
                "Not in champion select. This page fills in when your next draft starts.",
            )));
        };
        let auto = auto_tab(&view);
        let content = match self.tab(auto) {
            Tab::Builds => self.render_builds(&view, auto, cx),
            Tab::Suggestions => {
                let role = self.ban_role.or(view.my_role).unwrap_or(Role::Middle);
                self.ensure_tier_list(role, cx);
                self.render_suggestions(&view, auto, role, cx)
            }
        };
        div().flex().flex_col().child(content)
    }
}

// ---------------------------------------------------------------- header parts

/// Phase name and the time left, yellow in the last seconds.
fn countdown(view: &ChampSelectView) -> Div {
    let secs = view
        .time_left
        .saturating_sub(view.received_at.elapsed())
        .as_secs();
    let color = if secs <= COUNTDOWN_WARNING_SECS {
        theme::YELLOW
    } else {
        theme::TEXT
    };
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(theme::SPACE_2)
        .child(
            div()
                .text_size(theme::META)
                .text_color(theme::TEXT_LABEL)
                .child(phase_label(&view.phase)),
        )
        .child(
            tabular(div())
                .min_w(px(40.))
                .text_size(theme::HEADING)
                .font_weight(theme::SEMIBOLD)
                .text_color(color)
                .child(format!("{}:{:02}", secs / 60, secs % 60)),
        )
}

/// Readable name of a champ select timer phase.
fn phase_label(phase: &str) -> String {
    match phase {
        "PLANNING" => "Planning".to_owned(),
        "BAN_PICK" => "Bans and picks".to_owned(),
        "FINALIZATION" => "Finalization".to_owned(),
        "GAME_STARTING" => "Game starting".to_owned(),
        "" => "Champion Select".to_owned(),
        other => other.replace('_', " ").to_lowercase(),
    }
}

/// A 36px dropdown-shaped chip without a caret, for values the client
/// decides (queue, champion, role, matchup).
fn info_chip(leading: Option<AnyElement>, label: impl Into<SharedString>) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(theme::SPACE_2)
        .h(theme::CONTROL_HEIGHT)
        .px(theme::SPACE_3)
        .bg(theme::RAISED)
        .border_1()
        .border_color(theme::BORDER)
        .rounded(theme::RADIUS_SMALL)
        .text_size(theme::BODY)
        .font_weight(theme::SEMIBOLD)
        .text_color(theme::TEXT)
        .children(leading)
        .child(label.into())
}

/// The lane opponent when the client shows enemy positions.
fn lane_opponent(view: &ChampSelectView, role: Role) -> Option<&ChampSelectMember> {
    view.their_team
        .iter()
        .find(|m| m.assigned_position == Some(role) && m.champion_id > 0)
}

/// The matchup chip of the Builds header: the opponent's portrait and
/// name, or "No matchup".
fn matchup_chip(state: &AppState, view: &ChampSelectView) -> Div {
    match view.my_role.and_then(|role| lane_opponent(view, role)) {
        Some(m) => {
            let name = state.champion_name(m.champion_id).unwrap_or("Unknown");
            info_chip(
                Some(champion_icon(
                    state.champion_image(m.champion_id),
                    name,
                    px(20.),
                )),
                name.to_owned(),
            )
        }
        None => info_chip(None, "No matchup").text_color(theme::TEXT_SECONDARY),
    }
}

/// The "vs" chip of the ban header: the lane opponent's portrait when
/// known.
fn versus_chip(state: &AppState, view: &ChampSelectView, role: Role) -> Div {
    let portrait = lane_opponent(view, role).map(|m| {
        let name = state.champion_name(m.champion_id).unwrap_or("Unknown");
        champion_icon(state.champion_image(m.champion_id), name, px(22.))
    });
    info_chip(portrait, "vs")
}

// ---------------------------------------------------------------- build card

/// The row under the header: list column, runes, spells and items, skill
/// order.
fn build_body(state: &AppState, entity: &Entity<AppState>, view: &ChampSelectView) -> Div {
    let main = match (&view.my_pick, &view.my_build) {
        (None, _) => empty_state("Hover or lock in a champion to see its build."),
        (Some(pick), None) => {
            let champion = state.champion_name(pick.champion_id).unwrap_or("this pick");
            empty_state(format!(
                "No build for {champion} yet. {}",
                no_build_hint(state)
            ))
        }
        (Some(_), Some(sourced)) => build_columns(state, entity, sourced),
    };
    // The frame goes on the scroll area so its border is never clipped.
    let list = build_list(None, list_rows(state, view)).border_0();
    div()
        .flex()
        .gap(theme::SPACE_6)
        .min_h(BUILD_MIN_HEIGHT)
        .child(
            // The list is absolutely placed so its length never makes
            // the card taller; it scrolls instead.
            div().relative().w(LIST_WIDTH).flex_none().child(
                div()
                    .id("champ-select-list")
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left_0()
                    .right_0()
                    .overflow_y_scroll()
                    .bg(theme::SHADE9)
                    .border_1()
                    .border_color(theme::BORDER)
                    .rounded(theme::RADIUS_CARD)
                    .child(list),
            ),
        )
        .child(div().flex_1().min_w(px(0.)).flex().flex_col().child(main))
}

fn no_build_hint(state: &AppState) -> &'static str {
    match state.settings.build_source {
        BuildSource::Blitz => {
            "Neither Blitz.gg nor your local statistics have one for this pick. \
             A build override file always works."
        }
        BuildSource::LocalStats => {
            "Builds come from crawled ranked matches (add a Riot API key in \
             Settings) or from a build override file."
        }
        BuildSource::OverridesOnly => {
            "Only build override files are used. Choose another build source in \
             Settings to get builds from Blitz.gg or local statistics."
        }
    }
}

/// Patch label, runes | spells + items with import toggles, skill order.
fn build_columns(state: &AppState, entity: &Entity<AppState>, sourced: &SourcedBuild) -> Div {
    let build = &sourced.build;
    let settings = &state.settings;
    let patch = sourced.patch.clone().or_else(|| state.patch());
    let prefix = "champ-select-build";
    div()
        .flex()
        .flex_col()
        .gap(theme::SPACE_6)
        .child(
            div()
                .flex()
                .flex_col()
                .gap(theme::SPACE_1)
                .child(
                    div()
                        .flex()
                        .justify_end()
                        .h(px(16.))
                        .text_size(theme::CAPTION)
                        .text_color(theme::TEXT_HINT)
                        .children(patch.map(|p| format!("Patch {p}"))),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap(theme::SPACE_6)
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .items_center()
                                .flex_1()
                                .min_w(px(360.))
                                .gap(theme::SPACE_4)
                                .child(import_title(
                                    entity,
                                    "Runes",
                                    "champ-select-auto-runes",
                                    settings.auto_import_runes,
                                    |s, v| s.auto_import_runes = v,
                                ))
                                .child(rune_page(prefix, &build.runes, state)),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .flex_none()
                                .w(SIDE_WIDTH)
                                .gap(theme::SPACE_3)
                                .child(import_title(
                                    entity,
                                    "Summoner Spells",
                                    "champ-select-auto-spells",
                                    settings.auto_import_spells,
                                    |s, v| s.auto_import_spells = v,
                                ))
                                .child(summoner_spells(prefix, build.spells, state))
                                .child(
                                    import_title(
                                        entity,
                                        "Items",
                                        "champ-select-auto-items",
                                        settings.auto_import_items,
                                        |s, v| s.auto_import_items = v,
                                    )
                                    .mt(theme::SPACE_3),
                                )
                                .child(item_groups(prefix, build, &sourced.late_items, state)),
                        ),
                ),
        )
        .child(skill_order(build))
}

/// A `section` title with its auto-import toggle. The title takes the win
/// color while the import is on.
fn import_title(
    entity: &Entity<AppState>,
    title: &'static str,
    id: &'static str,
    on: bool,
    set: fn(&mut Settings, bool),
) -> Div {
    let entity = entity.clone();
    div()
        .flex()
        .items_center()
        .gap(theme::SPACE_2)
        .child(
            div()
                .text_size(theme::SECTION)
                .font_weight(theme::SEMIBOLD)
                .text_color(if on { theme::WIN } else { theme::TEXT })
                .child(title),
        )
        .child(
            toggle(id, on, move |value, _, cx| {
                entity.update(cx, |s, cx| s.update_settings(|st| set(st, value), cx));
            })
            .tooltip(tooltip(format!(
                "Import {} automatically",
                title.to_lowercase()
            ))),
        )
}

// ---------------------------------------------------------------- build list

/// Rows of the list column: the import row, the build group, then both
/// teams with their bans.
fn list_rows(state: &AppState, view: &ChampSelectView) -> Vec<AnyElement> {
    let mut rows = vec![import_row(state)];
    let (label, build_rows) = build_group(state, view);
    rows.push(group_label(label, theme::WIN, None).into_any_element());
    rows.extend(build_rows);
    for side in [Side::Ally, Side::Enemy] {
        let (members, bans) = match side {
            Side::Ally => (&view.my_team, &view.my_bans),
            Side::Enemy => (&view.their_team, &view.their_bans),
        };
        rows.push(
            group_label(
                side.title(),
                side.color(),
                Some(ban_strip(state, side, bans)),
            )
            .mt(theme::SPACE_2)
            .into_any_element(),
        );
        if members.is_empty() {
            rows.push(
                div()
                    .px(theme::SPACE_3)
                    .py(theme::SPACE_2)
                    .text_size(theme::META)
                    .text_color(theme::TEXT_HINT)
                    .child("Players are hidden until the game loads.")
                    .into_any_element(),
            );
        }
        rows.extend(
            members
                .iter()
                .enumerate()
                .map(|(i, m)| member_row(state, side, i, m)),
        );
    }
    rows
}

/// The build's group label and its row (or a hint when there is none).
fn build_group(state: &AppState, view: &ChampSelectView) -> (&'static str, Vec<AnyElement>) {
    let Some(sourced) = &view.my_build else {
        let hint = if view.my_pick.is_some() {
            "No build for this pick."
        } else {
            "Waiting for your pick."
        };
        let row = div()
            .px(theme::SPACE_3)
            .py(theme::SPACE_2)
            .text_size(theme::META)
            .text_color(theme::TEXT_HINT)
            .child(hint)
            .into_any_element();
        return ("Builds", vec![row]);
    };
    let label = match sourced.origin {
        BuildOrigin::Blitz => "Blitz.gg Builds",
        BuildOrigin::LocalStats => "Local Builds",
        BuildOrigin::Override => "Your Builds",
    };
    let name = if sourced.origin == BuildOrigin::Override {
        "Override".to_owned()
    } else if sourced.name_tags.is_empty() {
        view.my_role
            .map_or("Recommended", |r| role_name(Some(r)))
            .to_owned()
    } else {
        sourced.name_tags.join(" / ")
    };
    let mut rows = vec![
        build_list_row("champ-select-build-row", name, &sourced.build, true, state)
            .tooltip(tooltip(sourced.label.clone()))
            .into_any_element(),
    ];
    if let Some(note) = &sourced.fallback {
        rows.push(
            div()
                .px(theme::SPACE_3)
                .text_size(theme::CAPTION)
                .text_color(theme::YELLOW)
                .child(note.clone())
                .into_any_element(),
        );
    }
    (label, rows)
}

/// The 32px row at the top of the list: the last import result and the
/// "Import now" button.
fn import_row(state: &AppState) -> AnyElement {
    let (text, color, problems) = import_summary(state.last_import.as_ref());
    let commands = state.commands.clone();
    div()
        .flex()
        .items_center()
        .gap(theme::SPACE_2)
        .h(theme::CONTROL_HEIGHT_SMALL)
        .px(theme::SPACE_1)
        .child(
            div()
                .id("champ-select-import-status")
                .flex_1()
                .min_w(px(0.))
                .overflow_hidden()
                .whitespace_nowrap()
                .text_size(theme::CAPTION)
                .text_color(color)
                .child(text)
                .when(!problems.is_empty(), |d| d.tooltip(tooltip(problems))),
        )
        .child(
            button("champ-select-import", "Import now", ButtonStyle::Primary)
                .h(theme::CONTROL_HEIGHT_SMALL)
                .px(theme::SPACE_3)
                .text_size(theme::META)
                .on_click(move |_, _, _| commands.send(Command::ImportNow)),
        )
        .into_any_element()
}

/// One line about the last import, its color, and the problems joined for
/// a tooltip.
fn import_summary(report: Option<&ImportReport>) -> (String, Rgba, String) {
    let Some(report) = report else {
        return ("No import yet".to_owned(), theme::TEXT_HINT, String::new());
    };
    let mut parts = Vec::new();
    if report.runes {
        parts.push("runes");
    }
    if report.items {
        parts.push("item set");
    }
    if report.spells {
        parts.push("spells");
    }
    let problems = report.problems.join("\n");
    let (text, color) = match (parts.is_empty(), report.problems.is_empty()) {
        (false, true) => (format!("Imported {}", join_words(&parts)), theme::WIN),
        (false, false) => (
            format!("Imported {}, with problems", join_words(&parts)),
            theme::YELLOW,
        ),
        (true, false) => ("Import failed".to_owned(), theme::LOSS),
        (true, true) => ("Nothing to import".to_owned(), theme::TEXT_HINT),
    };
    (text, color, problems)
}

/// A group label in the list (`body` semibold in `color`), with optional
/// content on the right.
fn group_label(text: &'static str, color: Rgba, right: Option<Div>) -> Div {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(theme::SPACE_2)
        .px(theme::SPACE_2)
        .pt(theme::SPACE_2)
        .pb(theme::SPACE_1)
        .child(
            div()
                .text_size(theme::BODY)
                .font_weight(theme::SEMIBOLD)
                .text_color(color)
                .child(text),
        )
        .children(right)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Side {
    Ally,
    Enemy,
}

impl Side {
    fn title(self) -> &'static str {
        match self {
            Side::Ally => "Your Team",
            Side::Enemy => "Enemy Team",
        }
    }

    fn color(self) -> Rgba {
        match self {
            Side::Ally => theme::BLUE,
            Side::Enemy => theme::RED,
        }
    }

    fn id(self, part: &str) -> SharedString {
        match self {
            Side::Ally => format!("champ-select-ally-{part}").into(),
            Side::Enemy => format!("champ-select-enemy-{part}").into(),
        }
    }
}

/// A team's bans as small dimmed portraits.
fn ban_strip(state: &AppState, side: Side, bans: &[i64]) -> Div {
    div()
        .flex()
        .gap(px(2.))
        .children(bans.iter().enumerate().map(|(i, &champion_id)| {
            let name = state.champion_name(champion_id).unwrap_or("Unknown");
            div()
                .id((side.id("ban"), i))
                .opacity(0.7)
                .tooltip(tooltip(format!("Banned: {name}")))
                .child(champion_icon(
                    state.champion_image(champion_id),
                    name,
                    LABEL_BAN,
                ))
        }))
}

/// One player: portrait with the position tag, Riot ID over rank (or the
/// champion for hidden enemies), summoner spells.
fn member_row(state: &AppState, side: Side, index: usize, m: &ChampSelectMember) -> AnyElement {
    let champion = (m.champion_id > 0)
        .then(|| state.champion_name(m.champion_id))
        .flatten();
    let hovering = m.champion_id > 0 && !m.locked;
    let portrait = div()
        .relative()
        .flex_none()
        .size(TEAM_PORTRAIT)
        .child(
            div()
                .when(hovering, |d| d.opacity(HOVER_DIM))
                .child(champion_icon(
                    (m.champion_id > 0)
                        .then(|| state.champion_image(m.champion_id))
                        .flatten(),
                    champion.unwrap_or("?"),
                    TEAM_PORTRAIT,
                )),
        )
        .children(m.assigned_position.map(|role| {
            div()
                .absolute()
                .left_0()
                .right_0()
                .bottom(px(-5.))
                .flex()
                .justify_center()
                .child(
                    div()
                        .px(px(3.))
                        .rounded(px(3.))
                        .bg(theme::SHADE9)
                        .border_1()
                        .border_color(side.color())
                        .text_size(px(9.))
                        .line_height(px(11.))
                        .font_weight(theme::BOLD)
                        .text_color(theme::TEXT)
                        .child(role_short(role)),
                )
        }));

    let champion_text = match (champion, hovering) {
        (Some(c), true) => format!("{c} (hovering)"),
        (Some(c), false) => c.to_owned(),
        (None, _) if m.champion_id > 0 => "Unknown champion".to_owned(),
        (None, _) => "Picking...".to_owned(),
    };
    let (name, tag) = match &m.display_name {
        Some(id) => match id.split_once('#') {
            Some((name, tag)) => (name.to_owned(), format!("#{tag}")),
            None => (id.clone(), String::new()),
        },
        None if side == Side::Enemy => (champion_text.clone(), String::new()),
        None => (format!("Summoner {}", index + 1), String::new()),
    };
    let second = if m.puuid.is_empty() {
        // Hidden enemy: the champion is already the first line.
        div()
            .text_size(theme::MICRO)
            .font_weight(theme::SEMIBOLD)
            .text_color(theme::TEXT_HINT)
            .child("HIDDEN PLAYER")
    } else {
        rank_line(m.rank.as_ref())
    };

    let (spell1, spell2) = m.spells;
    div()
        .id((side.id("row"), index))
        .flex()
        .items_center()
        .gap(theme::SPACE_3)
        .h(TEAM_ROW_HEIGHT)
        .px(theme::SPACE_2)
        .rounded(theme::RADIUS_SMALL)
        .when(m.is_local, |d| d.bg(theme::RAISED))
        .hover(|s| s.bg(theme::SHADE6))
        .tooltip(tooltip(champion_text))
        .child(portrait)
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .flex()
                .flex_col()
                .gap(px(1.))
                .child(
                    div()
                        .flex()
                        .items_baseline()
                        .gap(px(4.))
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_size(theme::BODY)
                        .font_weight(theme::SEMIBOLD)
                        .child(
                            div()
                                .text_color(theme::TEXT)
                                .child(truncate_chars(&name, 14)),
                        )
                        .when(!tag.is_empty(), |d| {
                            d.child(
                                div()
                                    .text_size(theme::CAPTION)
                                    .font_weight(theme::REGULAR)
                                    .text_color(theme::TEXT_HINT)
                                    .child(tag),
                            )
                        }),
                )
                .child(second),
        )
        .when(spell1 > 0 || spell2 > 0, |d| {
            d.child(
                div()
                    .flex()
                    .flex_none()
                    .gap(px(2.))
                    .child(row_spell(state, side, index * 2, spell1))
                    .child(row_spell(state, side, index * 2 + 1, spell2)),
            )
        })
        .into_any_element()
}

/// "GOLD II 45 LP" in the tier's text color, `micro` size.
fn rank_line(rank: Option<&RankView>) -> Div {
    let line = div().text_size(theme::MICRO).font_weight(theme::SEMIBOLD);
    match rank {
        Some(rank) => line
            .text_color(theme::rank_colors(&rank.tier).text)
            .child(format!(
                "{} {} LP",
                rank_text(rank).to_uppercase(),
                rank.league_points
            )),
        None => line.text_color(theme::TEXT_HINT).child("UNRANKED"),
    }
}

/// Summoner spell icon in a team row, empty when not chosen or hidden.
fn row_spell(state: &AppState, side: Side, slot: usize, key: u64) -> AnyElement {
    let key = i64::try_from(key).unwrap_or(0);
    if key == 0 {
        return item_icon(None, ROW_SPELL);
    }
    div()
        .id((side.id("spell"), slot))
        .tooltip(tooltip(spell_name(state, key)))
        .child(item_icon(state.spell_image(key), ROW_SPELL))
        .into_any_element()
}

/// "Gold II", or "Master" for apex tiers.
fn rank_text(rank: &RankView) -> String {
    let mut tier = rank.tier.to_lowercase();
    if let Some(first) = tier.get_mut(0..1) {
        first.make_ascii_uppercase();
    }
    if rank.division.is_empty() {
        tier
    } else {
        format!("{tier} {}", rank.division)
    }
}

fn role_short(role: Role) -> &'static str {
    match role {
        Role::Top => "TOP",
        Role::Jungle => "JGL",
        Role::Middle => "MID",
        Role::Bottom => "BOT",
        Role::Utility => "SUP",
    }
}

fn spell_name(state: &AppState, key: i64) -> String {
    state
        .static_data
        .as_ref()
        .and_then(|d| d.summoner_spell(key))
        .map_or_else(|| format!("Spell {key}"), |s| s.name.clone())
}

// ---------------------------------------------------------------- ban suggestions

/// Champions nobody can pick any more: both teams' bans and locked picks.
fn unavailable(view: &ChampSelectView) -> HashSet<i64> {
    view.my_bans
        .iter()
        .chain(&view.their_bans)
        .copied()
        .chain(
            view.my_team
                .iter()
                .chain(&view.their_team)
                .filter(|m| m.locked && m.champion_id > 0)
                .map(|m| m.champion_id),
        )
        .collect()
}

/// A 70px row of the bans tier list: portrait, name over tier and games,
/// win rate on the right.
fn ban_row(state: &AppState, index: usize, entry: &TierEntry) -> AnyElement {
    let id = entry.stats.champion_id;
    let name = state.champion_name(id).unwrap_or("Unknown");
    div()
        .id(("champ-select-ban-row", index))
        .flex()
        .items_center()
        .gap(theme::SPACE_3)
        .h(BAN_ROW_HEIGHT)
        .px(theme::SPACE_3)
        .hover(|s| s.bg(theme::SHADE6))
        .child(champion_icon(
            state.champion_image(id),
            name,
            BAN_ROW_PORTRAIT,
        ))
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .flex()
                .flex_col()
                .gap(px(4.))
                .child(
                    div()
                        .text_size(theme::BODY)
                        .font_weight(theme::SEMIBOLD)
                        .text_color(theme::TEXT)
                        .child(truncate_chars(name, 14)),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(theme::SPACE_2)
                        .child(tier_badge(entry.tier, px(16.)))
                        .child(
                            tabular(div())
                                .text_size(theme::MICRO)
                                .font_weight(theme::SEMIBOLD)
                                .text_color(theme::TEXT_LABEL)
                                .child(format!("{} GAMES", format_count(entry.stats.games))),
                        ),
                ),
        )
        .child(
            div()
                .flex()
                .flex_none()
                .items_baseline()
                .gap(theme::SPACE_2)
                .child(
                    div()
                        .text_size(theme::META)
                        .text_color(theme::TEXT_SECONDARY)
                        .child("WR"),
                )
                .child(
                    tabular(div())
                        .text_size(theme::BODY)
                        .font_weight(theme::SEMIBOLD)
                        .text_color(wr_color(entry.stats.win_rate))
                        .child(format_percent(entry.stats.win_rate)),
                ),
        )
        .into_any_element()
}

fn wr_color(win_rate: f64) -> Rgba {
    if win_rate >= 0.5 {
        theme::WIN
    } else {
        theme::TEXT
    }
}

/// The header of the right column: the bans of both teams so far.
fn bans_so_far(state: &AppState, view: &ChampSelectView) -> Div {
    let count = view.my_bans.len() + view.their_bans.len();
    let portrait = |side: Side, i: usize, champion_id: i64| {
        let name = state.champion_name(champion_id).unwrap_or("Unknown");
        div()
            .id((side.id("banned"), i))
            .rounded(theme::RADIUS_SMALL)
            .border_2()
            .border_color(theme::alpha(side.color(), 0.6))
            .tooltip(tooltip(format!("{}: {name}", side.title())))
            .child(champion_icon(
                state.champion_image(champion_id),
                name,
                BANNED_PORTRAIT,
            ))
    };
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap(theme::SPACE_4)
        .child(
            div()
                .flex()
                .flex_col()
                .gap(theme::SPACE_1)
                .child(
                    div()
                        .text_size(theme::TITLE)
                        .font_weight(theme::SEMIBOLD)
                        .text_color(theme::TEXT)
                        .child("Bans So Far"),
                )
                .child(
                    div()
                        .text_size(theme::BODY)
                        .text_color(theme::TEXT_SECONDARY)
                        .child(if count == 0 {
                            "Nobody has banned yet.".to_owned()
                        } else {
                            format!(
                                "Your team {}, enemy team {}.",
                                view.my_bans.len(),
                                view.their_bans.len()
                            )
                        }),
                ),
        )
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap(theme::SPACE_1)
                .children(
                    view.my_bans
                        .iter()
                        .enumerate()
                        .map(|(i, &c)| portrait(Side::Ally, i, c)),
                )
                .when(
                    !view.my_bans.is_empty() && !view.their_bans.is_empty(),
                    |d| d.child(div().w(theme::SPACE_2)),
                )
                .children(
                    view.their_bans
                        .iter()
                        .enumerate()
                        .map(|(i, &c)| portrait(Side::Enemy, i, c)),
                ),
        )
}

/// "Meta ban suggestions": title, one line on where they come from, and
/// the top available champions as a 3-column grid of cards.
fn suggestion_grid(
    state: &AppState,
    entries: &[&TierEntry],
    role: Role,
    patch: Option<String>,
    loading: bool,
) -> Div {
    let role_label = role_name(Some(role));
    let description = match patch {
        Some(patch) => format!(
            "Highest tier {role_label} champions on patch {patch} that are still available."
        ),
        None => format!("Highest tier {role_label} champions that are still available."),
    };
    let grid = div().grid().grid_cols(3).gap(theme::SPACE_3);
    let grid = if loading {
        grid.children((0..SUGGESTIONS).map(|_| {
            div()
                .h(px(220.))
                .bg(theme::RAISED)
                .rounded(theme::RADIUS_CARD)
        }))
    } else if entries.is_empty() {
        return title_block("Meta ban suggestions", description)
            .child(empty_state(format!("No tier list for {role_label} yet.")));
    } else {
        grid.children(
            entries
                .iter()
                .take(SUGGESTIONS)
                .enumerate()
                .map(|(i, e)| suggestion_card(state, i, e)),
        )
    };
    title_block("Meta ban suggestions", description).child(grid)
}

fn title_block(title: &'static str, description: String) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(theme::SPACE_1)
        .child(
            div()
                .text_size(theme::TITLE)
                .font_weight(theme::SEMIBOLD)
                .text_color(theme::TEXT)
                .child(title),
        )
        .child(
            div()
                .mb(theme::SPACE_4)
                .text_size(theme::BODY)
                .text_color(theme::TEXT_SECONDARY)
                .child(description),
        )
}

/// A suggestion card: portrait with a tier border and badge, name, rank of
/// the suggestion and a "Ban" button.
fn suggestion_card(state: &AppState, index: usize, entry: &TierEntry) -> AnyElement {
    let id = entry.stats.champion_id;
    let name = state.champion_name(id).unwrap_or("Unknown");
    let tier_color = theme::tier_color(entry.tier);
    let portrait = div()
        .relative()
        .flex_none()
        .child(
            div()
                .p(px(2.))
                .rounded(px(8.))
                .border_2()
                .border_color(tier_color)
                .child(champion_icon(
                    state.champion_image(id),
                    name,
                    SUGGESTION_PORTRAIT,
                )),
        )
        .child(
            div()
                .absolute()
                .left_0()
                .right_0()
                .bottom(px(-8.))
                .flex()
                .justify_center()
                .child(
                    div()
                        .min_w(px(18.))
                        .px(px(3.))
                        .flex()
                        .justify_center()
                        .rounded(px(4.))
                        .bg(theme::SHADE9)
                        .border_1()
                        .border_color(tier_color)
                        .text_size(theme::MICRO)
                        .line_height(px(14.))
                        .font_weight(theme::BOLD)
                        .text_color(tier_color)
                        .child(entry.tier.as_str()),
                ),
        );
    div()
        .flex()
        .flex_col()
        .items_center()
        .pt(theme::SPACE_6)
        .pb(theme::SPACE_4)
        .px(theme::SPACE_4)
        .bg(theme::SURFACE)
        .border_1()
        .border_color(theme::BORDER)
        .rounded(theme::RADIUS_CARD)
        .child(portrait)
        .child(
            div()
                .mt(theme::SPACE_4)
                .text_size(theme::TITLE)
                .font_weight(theme::SEMIBOLD)
                .text_color(theme::TEXT)
                .child(truncate_chars(name, 14)),
        )
        .child(
            div()
                .text_size(theme::BODY)
                .text_color(if index == 0 {
                    theme::YELLOW
                } else {
                    theme::TEXT_SECONDARY
                })
                .child(format!("#{} Suggestion", index + 1)),
        )
        .child(
            // Riftlight has no way to hover a ban in the client yet, so the
            // button explains where to ban instead of acting.
            div()
                .id(("champ-select-ban", index))
                .mt(theme::SPACE_3)
                .w_full()
                .h(theme::CONTROL_HEIGHT)
                .flex()
                .items_center()
                .justify_center()
                .rounded(theme::RADIUS_SMALL)
                .bg(theme::RAISED)
                .text_size(theme::BODY)
                .font_weight(theme::MEDIUM)
                .text_color(theme::TEXT_SECONDARY)
                .tooltip(tooltip(format!("Ban {name} in the League client")))
                .child("Ban"),
        )
        .into_any_element()
}

/// `["a", "b", "c"]` as `"a, b and c"`.
fn join_words(words: &[&str]) -> String {
    match words {
        [] => String::new(),
        [one] => (*one).to_owned(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use rl_engine::planner::MyPick;

    use super::*;

    fn member(champion_id: i64, locked: bool) -> ChampSelectMember {
        ChampSelectMember {
            cell_id: 0,
            champion_id,
            locked,
            assigned_position: None,
            display_name: None,
            puuid: String::new(),
            rank: None,
            spells: (0, 0),
            is_local: false,
        }
    }

    fn view(pick_locked: Option<bool>, phase: &str) -> ChampSelectView {
        ChampSelectView {
            phase: phase.to_owned(),
            time_left: Duration::from_secs(30),
            received_at: Instant::now(),
            queue_id: None,
            my_team: vec![member(103, true), member(64, false)],
            their_team: vec![member(86, true)],
            my_bans: vec![238],
            their_bans: vec![99],
            my_pick: pick_locked.map(|locked| MyPick {
                cell_id: 0,
                champion_id: 103,
                locked,
                assigned_role: None,
            }),
            my_role: None,
            my_build: None,
        }
    }

    #[test]
    fn joins_words() {
        assert_eq!(join_words(&[]), "");
        assert_eq!(join_words(&["runes"]), "runes");
        assert_eq!(join_words(&["runes", "items"]), "runes and items");
        assert_eq!(join_words(&["a", "b", "c"]), "a, b and c");
    }

    #[test]
    fn labels_phases() {
        assert_eq!(phase_label("BAN_PICK"), "Bans and picks");
        assert_eq!(phase_label("SOMETHING_NEW"), "something new");
    }

    #[test]
    fn opens_builds_once_the_pick_is_locked() {
        assert_eq!(auto_tab(&view(None, "BAN_PICK")), Tab::Suggestions);
        assert_eq!(auto_tab(&view(Some(false), "BAN_PICK")), Tab::Suggestions);
        assert_eq!(auto_tab(&view(Some(true), "BAN_PICK")), Tab::Builds);
        assert_eq!(auto_tab(&view(None, "FINALIZATION")), Tab::Builds);
    }

    #[test]
    fn bans_and_locked_picks_are_unavailable() {
        let taken = unavailable(&view(None, "BAN_PICK"));
        assert_eq!(taken, HashSet::from([238, 99, 103, 86]));
    }

    #[test]
    fn summarizes_imports() {
        assert_eq!(import_summary(None).0, "No import yet");
        let report = ImportReport {
            runes: true,
            spells: true,
            ..ImportReport::default()
        };
        assert_eq!(import_summary(Some(&report)).0, "Imported runes and spells");
    }
}
