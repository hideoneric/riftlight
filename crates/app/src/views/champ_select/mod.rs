//! Champion Select (docs/UI_REFERENCE.md, "Champion select").
//!
//! ```text
//! column
//!   ARAM only: teammates (click to trade) | bench (click to swap)
//!   panel card, padding 12
//!     header 36px: [Suggestions | Builds] ... Focus toggle, champion, role, "vs" matchup, Lock in
//!     Suggestions: tier list + synergies (328px) | favorites, suggestion grid (3 x 2)
//!     Builds: build variants (328px) | runes, spells, items, skill order
//!     ARAM: "Pick a Champion" cards; Arena: favorites, champion lists, 3v3 teams
//!   team damage: AD / AP / true bars per team, click to send to the lobby chat
//!   player cards: 5 per team (6 per row in Arena)
//! ```
//!
//! The parts live in submodules: [`suggestions`] (ban and pick
//! suggestions, weights), [`builds`], [`team`] (damage bars, player cards),
//! [`aram`] and [`arena`]. Everything the client can do (hover or lock a
//! champion, swap from the bench, trade, chat) is sent only from a click.
//!
//! Hover popups (champion tooltips, favorites, player champions) are drawn
//! from page state instead of gpui tooltips, so demo mode can show them
//! (`RIFTLIGHT_DEMO_STATE`, see `demo::champ_select`).

mod aram;
mod arena;
mod builds;
mod suggestions;
mod team;
pub(crate) use team::{open_champion_on_click, player_name};

use gpui::{
    AnchoredPositionMode, AnyElement, Context, Div, Entity, IntoElement, MouseButton, Pixels,
    Render, SharedString, Stateful, Subscription, Window, anchored, div, point, prelude::*, px,
};
use rl_engine::champ_select::{SelectMode, SuggestionWeights, TurnKind};
use rl_engine::ddragon::ImageKind;
use rl_engine::stats::Role;
use rl_engine::{ChampSelectMember, ChampSelectView, Command};

use crate::assets::icons;
use crate::components::{champion_icon, empty_state, icon, primary_fill, role_icon, role_name};
use crate::game_art;
use crate::state::AppState;
use crate::theme;
use crate::views::backdrop::card_landscape;
use crate::views::live_game::splash_art;

/// Height of the header row and its controls.
pub(crate) const HEADER_HEIGHT: Pixels = px(36.);
/// Width of the left column (tier list, build variants).
pub(crate) const LEFT_WIDTH: Pixels = px(328.);
/// Background of the left column cards.
pub(crate) const LIST_BG: gpui::Rgba = theme::BUILD_LIST_BG;
/// Corner radius of the player and suggestion cards.
pub(crate) const CARD_RADIUS: Pixels = px(16.);

/// The two tabs of the panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Tab {
    Suggestions,
    Builds,
}

/// An open dropdown or popover.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Menu {
    Role,
    Matchup,
    Weights,
}

/// The element under the mouse that shows a popup or a hover state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Hover {
    /// A tier list row (champion key).
    TierRow(i64),
    /// A synergy row: list index and champion key.
    Synergy(usize, i64),
    /// A suggestion card by position.
    Suggestion(usize),
    /// A favorite champion.
    Favorite(i64),
    /// The top champions of a player card: team (0 ally, 1 enemy) and index.
    PlayerChampions(usize, usize),
    /// An Arena list row: list number and champion key.
    ArenaRow(usize, i64),
}

/// Sort order of the build variants.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BuildSort {
    Best,
    WinRate,
    Common,
}

/// Page state a demo screenshot can preset.
#[derive(Debug, Clone, Copy, Default)]
pub struct PresetState {
    pub tab: Option<Tab>,
    pub hover: Option<Hover>,
    pub menu: Option<Menu>,
    pub enemy_menu: Option<usize>,
    pub sort: Option<BuildSort>,
}

/// The tab the page opens on: Builds once the player hovers or locks a
/// champion, and when the draft is over; Suggestions before that and while
/// the player's own ban turn runs, so the ban suggestions show.
fn auto_tab(view: &ChampSelectView) -> Tab {
    let banning = view
        .my_action
        .is_some_and(|a| a.in_progress && a.kind == TurnKind::Ban);
    let has_champion = view.my_pick.is_some() && !banning;
    if has_champion || matches!(view.phase.as_str(), "FINALIZATION" | "GAME_STARTING") {
        Tab::Builds
    } else {
        Tab::Suggestions
    }
}

/// The Champion Select page.
pub struct ChampSelectPage {
    pub(crate) state: Entity<AppState>,
    /// The tab the user clicked and the automatic tab at that moment.
    chosen: Option<(Tab, Tab)>,
    /// Role of the suggestions, `None` for the assigned one.
    pub(crate) role: Option<Role>,
    /// The matchup the user chose: `Some(None)` is "No matchup".
    pub(crate) matchup: Option<Option<i64>>,
    pub(crate) menu: Option<Menu>,
    pub(crate) hover: Option<Hover>,
    /// "Show More" of the tier list and of each synergy list.
    pub(crate) tier_more: bool,
    pub(crate) synergy_more: Vec<usize>,
    pub(crate) weights: SuggestionWeights,
    /// Sort the tier list by the suggestion score.
    pub(crate) weights_on_lists: bool,
    /// A click on a suggestion locks it in (otherwise it only hovers).
    pub(crate) one_click: bool,
    /// Comfort counts only from this mastery share of the top champion.
    pub(crate) mastery_floor: usize,
    /// The ARAM strip shows win rates instead of tiers.
    pub(crate) strip_rates: bool,
    pub(crate) sort: BuildSort,
    /// The build row the user clicked and the build it imported.
    pub(crate) picked: Option<builds::Picked>,
    /// Keystone and spell pair the user picked in the shown build.
    pub(crate) build_choice: Option<builds::BuildChoice>,
    /// Enemy card with its menu open.
    pub(crate) enemy_menu: Option<usize>,
    /// Demo screenshots keep the preset hover whatever the mouse does.
    hover_frozen: bool,
    _subscriptions: Vec<Subscription>,
}

impl ChampSelectPage {
    /// Creates the page. Called once by `Pages::new`.
    pub fn new(state: Entity<AppState>, cx: &mut Context<Self>) -> Self {
        let _subscriptions = vec![cx.observe(&state, |page, state, cx| {
            // The engine forgets the chosen build when champ select ends;
            // so does the page, or the next draft would show it again.
            if state.read(cx).champ_select.is_none() {
                page.picked = None;
                page.build_choice = None;
            }
            cx.notify();
        })];
        let preset = if crate::demo::enabled() {
            crate::demo::champ_select::page_state()
        } else {
            PresetState::default()
        };
        Self {
            state,
            chosen: preset.tab.map(|t| (t, t)),
            role: None,
            matchup: None,
            menu: preset.menu,
            hover: preset.hover,
            tier_more: false,
            synergy_more: Vec::new(),
            weights: SuggestionWeights::default(),
            weights_on_lists: false,
            one_click: true,
            mastery_floor: 0,
            strip_rates: false,
            sort: preset.sort.unwrap_or(BuildSort::Best),
            picked: None,
            build_choice: None,
            enemy_menu: preset.enemy_menu,
            hover_frozen: crate::demo::enabled() && crate::demo::champ_select::hover_frozen(),
            _subscriptions,
        }
    }

    fn tab(&self, auto: Tab) -> Tab {
        match self.chosen {
            Some((tab, at)) if at == auto || self.chosen_is_preset() => tab,
            _ => auto,
        }
    }

    fn chosen_is_preset(&self) -> bool {
        // A demo preset keeps its tab whatever the automatic tab is.
        crate::demo::enabled() && self.chosen.is_some_and(|(a, b)| a == b)
    }

    /// Sets or clears the hovered element.
    pub(crate) fn set_hover(&mut self, target: Hover, on: bool, cx: &mut Context<Self>) {
        if self.hover_frozen {
            return;
        }
        if on {
            self.hover = Some(target);
        } else if self.hover == Some(target) {
            self.hover = None;
        }
        cx.notify();
    }

    /// Opens or closes a menu.
    pub(crate) fn toggle_menu(&mut self, menu: Menu, cx: &mut Context<Self>) {
        self.menu = if self.menu == Some(menu) {
            None
        } else {
            Some(menu)
        };
        cx.notify();
    }

    /// The role the suggestions and tier list use.
    pub(crate) fn role(&self, view: &ChampSelectView) -> Role {
        self.role.or(view.my_role).unwrap_or(Role::Middle)
    }

    /// The lane opponent: the user's choice, else the enemy in the same
    /// assigned position.
    pub(crate) fn matchup(&self, view: &ChampSelectView) -> Option<i64> {
        if let Some(choice) = self.matchup {
            return choice;
        }
        let role = view.my_role?;
        view.their_team
            .iter()
            .find(|m| m.assigned_position == Some(role) && m.champion_id > 0)
            .map(|m| m.champion_id)
    }

    /// Requests the tier list of `role` once, outside render.
    fn ensure_tier_list(&self, role: Role, cx: &mut Context<Self>) {
        let state = self.state.read(cx);
        if state.tier_lists.contains_key(&role) || state.tier_lists_loading.contains(&role) {
            return;
        }
        let entity = self.state.clone();
        cx.defer(move |cx| entity.update(cx, |state, cx| state.load_tier_list(role, cx)));
    }

    /// The dim art behind the panel: the player's champion on Builds, the
    /// map on Suggestions.
    fn panel_art(&self, view: &ChampSelectView, tab: Tab, cx: &Context<Self>) -> Option<Div> {
        let state = self.state.read(cx);
        if tab == Tab::Builds {
            let champion = view.my_pick.as_ref()?.champion_id;
            let path = state.champion_splash_image(champion)?;
            return Some(
                div()
                    .absolute()
                    .inset_0()
                    .overflow_hidden()
                    .child(splash_art(path, 0.14)),
            );
        }
        let (name, top) = if view.mode == SelectMode::Arena {
            (game_art::ARENA_LANDSCAPE, px(-300.))
        } else {
            (game_art::RIFT_LANDSCAPE, px(-260.))
        };
        let path = state.image(ImageKind::ClientAsset, name)?;
        Some(card_landscape(path, top, true))
    }

    // ------------------------------------------------------------ header

    /// [Suggestions | Builds]: 36px buttons with a 16px icon; the selected
    /// one raised. Builds shows once the player has a champion.
    fn tabs(&self, view: &ChampSelectView, auto: Tab, cx: &Context<Self>) -> Div {
        let selected = self.tab(auto);
        let mut tabs = vec![(Tab::Suggestions, icons::CS_SPARKLES, "Suggestions")];
        if view.my_pick.is_some() {
            tabs.push((Tab::Builds, icons::CS_BUILDS, "Builds"));
        }
        if view.mode.is_aram() {
            tabs.retain(|t| t.0 == Tab::Builds);
        }
        div()
            .flex()
            .flex_none()
            .bg(theme::SHADE6)
            .rounded(theme::RADIUS_SMALL)
            .children(tabs.into_iter().enumerate().map(|(i, (tab, path, label))| {
                let active = tab == selected;
                div()
                    .id(("cs-tab", i))
                    .flex()
                    .items_center()
                    .gap(theme::SPACE_2)
                    .h(HEADER_HEIGHT)
                    .px(theme::SPACE_3)
                    .rounded(theme::RADIUS_SMALL)
                    .text_size(theme::TAB)
                    .font_weight(theme::SEMIBOLD)
                    .text_color(theme::TEXT)
                    .cursor_pointer()
                    .when(active, |d| d.bg(button_bg()))
                    .when(!active, |d| d.hover(|s| s.bg(theme::HOVER)))
                    .on_click(cx.listener(move |page, _, _, cx| {
                        page.chosen = Some((tab, auto));
                        cx.notify();
                    }))
                    .child(icon(path, px(16.), theme::TEXT))
                    .child(label)
            }))
    }

    /// The right side of the header: Focus toggle, champion, role, "vs",
    /// matchup and the Lock in button.
    fn header_controls(&self, view: &ChampSelectView, tab: Tab, cx: &Context<Self>) -> Div {
        let state = self.state.read(cx);
        let mut row = div()
            .flex()
            .items_center()
            .gap(theme::SPACE_2)
            .child(focus_toggle(
                &self.state,
                state.settings.champ_select.focus_window,
                "cs-focus",
                "Focus Riftlight",
            ));
        let champion = view.my_pick.as_ref().map(|p| p.champion_id);
        if let (Tab::Builds, Some(champion)) = (tab, champion) {
            let name = state.champion_name(champion).unwrap_or("Unknown");
            row = row.child(
                chip("cs-champion", px(124.))
                    .child(champion_icon(state.champion_image(champion), name, px(22.)))
                    .child(div().flex_1().whitespace_nowrap().child(name.to_owned()))
                    .child(icon(icons::CARET_DOWN, px(16.), theme::TEXT)),
            );
        }
        if view.mode == SelectMode::Classic {
            let role = self.role(view);
            row = row
                .child(self.role_dropdown(role, cx))
                .child(
                    div()
                        .px(px(2.))
                        .text_size(theme::LABEL)
                        .font_weight(theme::SEMIBOLD)
                        .text_color(theme::TEXT)
                        .child("vs"),
                )
                .child(self.matchup_dropdown(view, cx));
        }
        if let Some(action) = view.my_action
            && action.in_progress
            && action.champion_id > 0
        {
            let name = state
                .champion_name(action.champion_id)
                .unwrap_or("champion");
            let label = match action.kind {
                TurnKind::Ban => format!("Ban {name}"),
                TurnKind::Pick => format!("Lock in {name}"),
            };
            let commands = state.commands.clone();
            let champion_id = action.champion_id;
            row = row.child(
                div()
                    .id("cs-lock-in")
                    .flex()
                    .items_center()
                    .h(HEADER_HEIGHT)
                    .px(theme::SPACE_3)
                    .rounded(px(8.))
                    .bg(primary_fill())
                    .hover(|s| s.bg(theme::PRIMARY_HOVER))
                    .cursor_pointer()
                    .text_size(px(14.))
                    .font_weight(theme::SEMIBOLD)
                    .text_color(theme::TEXT)
                    .on_click(move |_, _, _| {
                        commands.send(Command::ChampSelectAction {
                            champion_id,
                            complete: true,
                        })
                    })
                    .child(label),
            );
        }
        row
    }

    fn role_dropdown(&self, role: Role, cx: &Context<Self>) -> Stateful<Div> {
        let trigger = chip("cs-role", px(108.))
            .cursor_pointer()
            .on_click(cx.listener(|page, _, _, cx| page.toggle_menu(Menu::Role, cx)))
            .child(role_icon(Some(role), px(16.), theme::TEXT))
            .child(div().flex_1().child(role_name(Some(role))))
            .child(icon(icons::CARET_DOWN, px(16.), theme::TEXT));
        let options = Role::ALL.into_iter().enumerate().map(|(i, option)| {
            menu_row(("cs-role-option", i), option == role)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |page, _, _, cx| {
                        page.role = Some(option);
                        page.menu = None;
                        cx.notify();
                    }),
                )
                .child(role_icon(Some(option), px(16.), theme::TEXT_LABEL))
                .child(role_name(Some(option)))
                .into_any_element()
        });
        self.with_menu("cs-role-dd", Menu::Role, trigger, options.collect(), cx)
    }

    fn matchup_dropdown(&self, view: &ChampSelectView, cx: &Context<Self>) -> Stateful<Div> {
        let state = self.state.read(cx);
        let current = self.matchup(view);
        let trigger = chip("cs-matchup", px(136.))
            .cursor_pointer()
            .on_click(cx.listener(|page, _, _, cx| page.toggle_menu(Menu::Matchup, cx)));
        let trigger = match current {
            Some(id) => {
                let name = state.champion_name(id).unwrap_or("Unknown");
                trigger
                    .child(champion_icon(state.champion_image(id), name, px(20.)))
                    .child(div().flex_1().child(name.to_owned()))
            }
            None => trigger.child(div().flex_1().child("No matchup")),
        }
        .child(icon(icons::CARET_DOWN, px(16.), theme::TEXT));
        let mut options = vec![
            menu_row(("cs-matchup-option", 0usize), current.is_none())
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|page, _, _, cx| {
                        page.matchup = Some(None);
                        page.menu = None;
                        cx.notify();
                    }),
                )
                .child("No matchup")
                .into_any_element(),
        ];
        for (i, m) in view
            .their_team
            .iter()
            .filter(|m| m.champion_id > 0)
            .enumerate()
        {
            let id = m.champion_id;
            let name = state.champion_name(id).unwrap_or("Unknown");
            options.push(
                menu_row(("cs-matchup-option", i + 1), current == Some(id))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |page, _, _, cx| {
                            page.matchup = Some(Some(id));
                            page.menu = None;
                            cx.notify();
                        }),
                    )
                    .child(champion_icon(state.champion_image(id), name, px(20.)))
                    .child(name.to_owned())
                    .into_any_element(),
            );
        }
        self.with_menu("cs-matchup-dd", Menu::Matchup, trigger, options, cx)
    }

    /// A trigger with a dropdown list under it while `menu` is open.
    fn with_menu(
        &self,
        id: &'static str,
        menu: Menu,
        trigger: Stateful<Div>,
        options: Vec<AnyElement>,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let open = self.menu == Some(menu);
        div().id(id).relative().child(trigger).when(open, |d| {
            d.on_mouse_down_out(cx.listener(move |page, _, _, cx| {
                if page.menu == Some(menu) {
                    page.menu = None;
                    cx.notify();
                }
            }))
            .child(crate::components::page_popup(
                anchored()
                    .position_mode(AnchoredPositionMode::Local)
                    .position(point(px(0.), HEADER_HEIGHT + theme::SPACE_1))
                    .snap_to_window_with_margin(theme::SPACE_2)
                    .child(
                        div()
                            .id((id, 1usize))
                            .occlude()
                            .min_w(px(160.))
                            .p(theme::SPACE_1)
                            .bg(theme::RAISED)
                            .border_1()
                            .border_color(theme::SHADE4)
                            .rounded(theme::RADIUS_SMALL)
                            .children(options),
                    ),
            ))
        })
    }
}

impl Render for ChampSelectPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(view) = self.state.read(cx).champ_select.clone() else {
            return div().flex().flex_col().child(panel().child(empty_state(
                "Not in champion select. This page fills in when your next draft starts.",
            )));
        };
        let auto = auto_tab(&view);
        let tab = self.tab(auto);
        if view.mode == SelectMode::Classic && tab == Tab::Suggestions {
            self.ensure_tier_list(self.role(&view), cx);
        }
        let header = div()
            .flex()
            .items_center()
            .justify_between()
            .gap(theme::SPACE_3)
            .h(HEADER_HEIGHT)
            .child(self.tabs(&view, auto, cx))
            .child(self.header_controls(&view, tab, cx));
        let art = self.panel_art(&view, tab, cx);
        let body = match (view.mode, tab) {
            (SelectMode::Arena, Tab::Builds) => arena::builds(self, &view, cx),
            (SelectMode::Arena, Tab::Suggestions) => arena::suggestions(self, &view, cx),
            (mode, _) if mode.is_aram() && !aram::show_builds(&view) => {
                return div()
                    .flex()
                    .flex_col()
                    .gap(theme::SPACE_3)
                    .child(aram::strip(self, &view, cx))
                    .child(aram::pick_panel(self, &view, cx))
                    .child(team::damage_row(self, &view, cx))
                    .child(team::cards(self, &view, cx));
            }
            (_, Tab::Builds) => builds::body(self, &view, window.viewport_size().width, cx),
            (_, Tab::Suggestions) => suggestions::body(self, &view, cx),
        };
        div()
            .flex()
            .flex_col()
            .gap(theme::SPACE_3)
            .mt(crate::demo::profile::scroll_margin())
            .when(view.mode.is_aram(), |d| {
                d.child(aram::strip(self, &view, cx))
            })
            .child(panel().children(art).child(header).child(body))
            .child(team::damage_row(self, &view, cx))
            .child(team::cards(self, &view, cx))
    }
}

// ---------------------------------------------------------------- shared parts

/// The main card: surface fill, 1px border, 16px radius, 12px padding.
pub(crate) fn panel() -> Div {
    div()
        .relative()
        .flex()
        .flex_col()
        .gap(theme::SPACE_3)
        .p(theme::SPACE_3)
        .bg(theme::SHADE8)
        .border_1()
        .border_color(theme::RAISED)
        .rounded(CARD_RADIUS)
}

/// The champion's colors as a faint tint over a whole card: its icon,
/// blurred and stretched. Goes first into a `relative` card, `radius` is
/// that of the card's inner edge.
pub(crate) fn champion_tint(
    image: Option<std::path::PathBuf>,
    radius: Pixels,
) -> Option<impl IntoElement> {
    image.map(|path| {
        crate::sized_image::sized_img(path)
            .blurred()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .rounded(radius)
            .opacity(0.12)
    })
}

/// Fill of the selected tab and other raised buttons.
pub(crate) fn button_bg() -> gpui::Rgba {
    theme::mix(theme::SHADE5, theme::SHADE4, 0.25)
}

/// A 36px header chip as wide as its content, but at least `min_width`.
pub(crate) fn chip(id: &'static str, min_width: Pixels) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .gap(theme::SPACE_2)
        .min_w(min_width)
        .h(HEADER_HEIGHT)
        .px(theme::SPACE_3)
        .bg(theme::RAISED)
        .border_1()
        .border_color(theme::mix(theme::SHADE6, theme::SHADE5, 0.8))
        .rounded(px(8.))
        .text_size(theme::TAB)
        .font_weight(theme::SEMIBOLD)
        .text_color(theme::TEXT)
        .overflow_hidden()
        .whitespace_nowrap()
}

fn menu_row(id: impl Into<gpui::ElementId>, active: bool) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .gap(theme::SPACE_2)
        .h(px(32.))
        .px(theme::SPACE_2)
        .rounded(px(4.))
        .text_size(theme::LABEL)
        .cursor_pointer()
        .text_color(if active {
            theme::TEXT
        } else {
            theme::TEXT_SECONDARY
        })
        .when(active, |d| d.bg(theme::HOVER))
        .hover(|s| s.bg(theme::HOVER).text_color(theme::TEXT))
}

/// A small 20x12 switch with a green knob when on.
pub(crate) fn mini_toggle(on: bool) -> Div {
    div()
        .relative()
        .flex_none()
        .w(px(20.))
        .h(px(12.))
        .rounded(px(6.))
        .bg(if on {
            theme::alpha(theme::ONLINE, 0.25)
        } else {
            theme::SHADE5
        })
        .child(
            div()
                .absolute()
                .top(px(1.))
                .left(if on { px(9.) } else { px(1.) })
                .size(px(10.))
                .rounded(px(5.))
                .bg(if on { theme::ONLINE } else { theme::SHADE3 }),
        )
}

/// "Focus Riftlight" and its switch: bring the window to the front when
/// champ select starts.
pub(crate) fn focus_toggle(
    state: &Entity<AppState>,
    on: bool,
    id: &'static str,
    label: &'static str,
) -> Stateful<Div> {
    let entity = state.clone();
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .gap(theme::SPACE_1)
        // 9px to the next chip, with the row's own 8px gap.
        .mr(px(1.))
        .cursor_pointer()
        .text_size(theme::META)
        .font_weight(theme::SEMIBOLD)
        .text_color(theme::TEXT_LABEL)
        .tooltip(crate::components::tooltip(
            "Bring Riftlight to the front when champion select starts",
        ))
        .on_click(move |_, _, cx| {
            entity.update(cx, |s, cx| {
                s.update_settings(|st| st.champ_select.focus_window = !on, cx)
            });
        })
        .child(label)
        .child(mini_toggle(on))
}

/// A title and a one-line description.
pub(crate) fn title_block(title: impl Into<SharedString>, description: &'static str) -> Div {
    div()
        .flex()
        .flex_col()
        .child(
            div()
                .text_size(theme::HEADING)
                .line_height(px(20.))
                .font_weight(theme::SEMIBOLD)
                .text_color(theme::TEXT)
                .child(title.into()),
        )
        .child(
            div()
                .text_size(theme::META)
                .line_height(px(18.))
                .text_color(theme::TEXT_LABEL)
                .child(description),
        )
}

/// A floating panel for hover popups and menus.
pub(crate) fn popup() -> Div {
    div()
        .flex()
        .flex_col()
        .p(theme::SPACE_3)
        .bg(theme::SHADE7)
        .border_1()
        .border_color(theme::SHADE5)
        .rounded(px(12.))
        .shadow_lg()
}

/// Draws `content` above everything, anchored at `offset` from the parent.
pub(crate) fn float(offset: gpui::Point<Pixels>, content: impl IntoElement) -> AnyElement {
    crate::components::page_popup(
        anchored()
            .position_mode(AnchoredPositionMode::Local)
            .position(offset)
            .snap_to_window_with_margin(theme::SPACE_2)
            .child(content),
    )
    .with_priority(1)
    .into_any_element()
}

/// Champion name or a fallback.
pub(crate) fn name_of(state: &AppState, champion_id: i64) -> String {
    state
        .champion_name(champion_id)
        .unwrap_or("Unknown")
        .to_owned()
}

/// Champion keys picked or hovered by a team.
pub(crate) fn champions(team: &[ChampSelectMember]) -> Vec<i64> {
    team.iter()
        .map(|m| m.champion_id)
        .filter(|&c| c > 0)
        .collect()
}

/// The tier shield with the grade letter and a chevron, `height` tall
/// (0.8x as wide).
pub(crate) fn tier_shield(grade: rl_engine::stats::TierGrade, height: Pixels) -> Div {
    crate::views::stats_common::tier_shield(grade, f32::from(height) * 0.8)
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use rl_engine::champ_select::MyAction;
    use rl_engine::planner::MyPick;

    use super::*;

    fn view(pick_locked: Option<bool>, phase: &str) -> ChampSelectView {
        let mut view = crate::demo::champ_select::view_for("bans");
        view.phase = phase.to_owned();
        view.time_left = Duration::from_secs(30);
        view.received_at = Instant::now();
        view.my_action = None;
        view.my_pick = pick_locked.map(|locked| MyPick {
            cell_id: 0,
            champion_id: 103,
            locked,
            assigned_role: None,
        });
        view
    }

    #[test]
    fn opens_builds_once_a_champion_is_hovered() {
        assert_eq!(auto_tab(&view(None, "BAN_PICK")), Tab::Suggestions);
        assert_eq!(auto_tab(&view(Some(false), "BAN_PICK")), Tab::Builds);
        assert_eq!(auto_tab(&view(Some(true), "BAN_PICK")), Tab::Builds);
        assert_eq!(auto_tab(&view(None, "FINALIZATION")), Tab::Builds);
    }

    #[test]
    fn keeps_suggestions_during_the_own_ban_turn() {
        let mut banning = view(Some(false), "BAN_PICK");
        banning.my_action = Some(MyAction {
            action_id: 1,
            kind: TurnKind::Ban,
            champion_id: 0,
            in_progress: true,
        });
        assert_eq!(auto_tab(&banning), Tab::Suggestions);
    }
}
