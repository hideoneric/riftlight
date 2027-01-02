//! Pieces shared by the champion stats tables ([`super::champion_stats`])
//! and the tier lists ([`super::tier_list`]): the filter row (search, role
//! group, rank and region dropdowns, patch), the mode tabs, the header
//! tile, tier shields, micro bars and the data states.
//!
//! The rank and region filters live in `AppState` (`meta_rank`,
//! `meta_region`) so both pages use the same choice. Search, role and the
//! open menu are page-local and live in [`Filters`].

use std::rc::Rc;
use std::time::Instant;

use gpui::{
    AnchoredPositionMode, AnimationElement, AnyElement, App, AppContext, Context, Div, ElementId,
    Entity, IntoElement, MouseButton, ParentElement, Pixels, Rgba, SharedString, Styled, Window,
    anchored, div, linear_color_stop, linear_gradient, point, prelude::*, px, svg,
};
use rl_engine::blitz::{MetaQuery, MetaStats, RankFilter, StatsRegion};
use rl_engine::stats::{Role, TierGrade};

use crate::assets::icons;
use crate::components::{
    TextInput, delayed, dropdown_button, empty_state, error_state, icon, icon_segmented,
    rank_filter_emblem, role_icon_path, role_name, skeleton,
};
use crate::game_art;
use crate::sized_image::sized_img;
use crate::state::{AppState, MetaState};
use crate::theme;
use crate::views::GameMode;

/// Gap between the blocks of a stats page (header, tabs, filters, body).
pub const BLOCK_GAP: Pixels = px(20.);

/// Role filter with "All" first.
pub const ROLE_FILTER: [Option<Role>; 6] = [
    None,
    Some(Role::Top),
    Some(Role::Jungle),
    Some(Role::Middle),
    Some(Role::Bottom),
    Some(Role::Utility),
];

/// The open dropdown of a filter row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Menu {
    /// Rank filter.
    Rank,
    /// Region filter.
    Region,
}

/// Page-local filter state.
pub struct Filters {
    /// The "Search Champions" box.
    pub search: Entity<TextInput>,
    /// Role filter; `None` is "All".
    pub role: Option<Role>,
    /// The open dropdown, if any.
    pub menu: Option<Menu>,
}

impl Filters {
    /// Filters with an empty search box and "All" roles.
    pub fn new<V: 'static>(cx: &mut Context<V>) -> Self {
        Filters {
            search: cx.new(|cx| TextInput::new("Search Champions", cx)),
            role: None,
            menu: demo_menu(),
        }
    }

    /// The search text, normalized for [`matches()`].
    pub fn needle(&self, cx: &App) -> String {
        normalize(self.search.read(cx).text())
    }
}

/// In demo mode, `RIFTLIGHT_DEMO_STATE=rank-menu` or `region-menu` opens
/// that menu at start, for screenshots.
fn demo_menu() -> Option<Menu> {
    if !crate::demo::enabled() {
        return None;
    }
    match std::env::var("RIFTLIGHT_DEMO_STATE").ok()?.trim() {
        "rank-menu" => Some(Menu::Rank),
        "region-menu" => Some(Menu::Region),
        _ => None,
    }
}

/// A page with [`Filters`].
pub trait HasFilters: 'static + Sized {
    /// The page's filters.
    fn filters(&mut self) -> &mut Filters;
}

/// Lowercase letters and digits only, so "kaisa" finds "Kai'Sa".
pub fn normalize(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// True when `name` matches a [`normalize`]d search text.
pub fn matches(name: &str, needle: &str) -> bool {
    needle.is_empty() || normalize(name).contains(needle)
}

/// "Data updated 3 minutes ago."
pub fn updated_text(at: Instant) -> String {
    let minutes = at.elapsed().as_secs() / 60;
    match minutes {
        0 => "Data updated just now.".to_owned(),
        1 => "Data updated 1 minute ago.".to_owned(),
        m if m < 60 => format!("Data updated {m} minutes ago."),
        m if m < 120 => "Data updated 1 hour ago.".to_owned(),
        m => format!("Data updated {} hours ago.", m / 60),
    }
}

/// Grade of a Blitz.gg tier 1..5.
pub fn grade(tier: Option<u8>) -> TierGrade {
    rl_engine::builds::blitz_grade(tier)
}

/// The app role of an rl-blitz role.
pub fn app_role(role: Option<rl_engine::blitz::Role>) -> Option<Role> {
    role.map(rl_engine::builds::stats_role)
}

/// Champion name, or "Champion 123" before static data loads.
pub fn champion_name(state: &AppState, champion_id: i64) -> String {
    state
        .champion_name(champion_id)
        .map(str::to_owned)
        .unwrap_or_else(|| format!("Champion {champion_id}"))
}

/// The loaded table of `query`, requesting it when it is missing. The
/// request runs after the render (`cx.defer`), as gpui requires.
pub fn request<V: 'static>(
    state_entity: &Entity<AppState>,
    query: MetaQuery,
    cx: &mut Context<V>,
) -> Option<MetaState> {
    let query = MetaQuery::new(query.table, query.rank, query.region);
    let current = state_entity.read(cx).meta_stats.get(&query).cloned();
    if current.is_none() {
        let state = state_entity.clone();
        cx.defer(move |cx| {
            state.update(cx, |state, cx| state.load_meta_stats(query, false, cx));
        });
    }
    current
}

/// The table when ready.
pub fn ready(meta: &Option<MetaState>) -> Option<(&MetaStats, Instant)> {
    match meta {
        Some(MetaState::Ready(stats, at)) => Some((stats, *at)),
        _ => None,
    }
}

// ---------------------------------------------------------------- header

/// Glyph and color of a mode's header tile.
pub fn mode_look(mode: GameMode) -> (&'static str, Rgba) {
    match mode {
        GameMode::Ranked => (icons::MODE_RIFT, theme::BLUE),
        GameMode::AramMayhem => (icons::MODE_BRIDGE, theme::ACCENT),
        GameMode::LeagueClassic => (icons::MODE_CLASSIC, theme::RUNE_RESOLVE),
        GameMode::Aram => (icons::MODE_BRIDGE, theme::BLUE),
        GameMode::Urf => (icons::MODE_URF, theme::TURQ),
        GameMode::Arena | GameMode::Arena3v3 => (icons::MODE_ARENA, theme::TIER_1),
    }
}

/// Riot's game mode icon of a mode, as the reference shows it. League
/// Classic has none.
fn mode_art(mode: GameMode) -> Option<&'static str> {
    match mode {
        GameMode::Ranked => Some(game_art::MODE_RIFT),
        GameMode::Aram | GameMode::AramMayhem => Some(game_art::MODE_ARAM),
        GameMode::Arena | GameMode::Arena3v3 => Some(game_art::MODE_ARENA),
        GameMode::Urf => Some(game_art::MODE_ROTATING),
        GameMode::LeagueClassic => None,
    }
}

/// The 68px header tile of a mode: Riot's game mode icon once it is
/// downloaded, before that (and for League Classic) the mode glyph on a
/// tinted square.
pub fn mode_tile(mode: GameMode) -> Div {
    if let Some(path) = mode_art(mode).and_then(game_art::file) {
        return div()
            .size(px(68.))
            .p(px(2.))
            .flex_none()
            .child(sized_img(path).size(px(64.)));
    }
    let (glyph, color) = mode_look(mode);
    div()
        .size(px(68.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(12.))
        .bg(linear_gradient(
            160.,
            linear_color_stop(theme::mix(theme::SHADE9, color, 0.32), 0.),
            linear_color_stop(theme::mix(theme::SHADE9, color, 0.12), 1.),
        ))
        .border_2()
        .border_color(theme::alpha(color, 0.55))
        .child(icon(glyph, px(34.), color))
}

/// A tab row like [`crate::components::tab_bar`], where a tab can carry a
/// small "New" badge.
pub fn mode_tabs(
    id: &'static str,
    tabs: &[(&'static str, bool)],
    selected: usize,
    on_select: impl Fn(usize, &mut Window, &mut App) + 'static,
) -> Div {
    let on_select = Rc::new(on_select);
    div()
        .flex()
        .flex_wrap()
        .h(px(40.))
        .border_b_1()
        .border_color(theme::SHADE6)
        .children(tabs.iter().enumerate().map(|(i, &(label, new))| {
            let on_select = on_select.clone();
            let active = i == selected;
            div()
                .id(ElementId::named_usize(id, i))
                .relative()
                .h_full()
                .flex()
                .items_center()
                .gap(px(6.))
                .px(theme::SPACE_3)
                .text_size(theme::TAB)
                .font_weight(if active {
                    theme::SEMIBOLD
                } else {
                    theme::MEDIUM
                })
                .text_color(if active {
                    theme::TEXT
                } else {
                    theme::TEXT_SECONDARY
                })
                .cursor_pointer()
                .hover(|s| s.text_color(theme::TEXT))
                .on_click(move |_, window, cx| on_select(i, window, cx))
                .child(label)
                .when(new, |d| {
                    d.child(
                        div()
                            .px(px(5.))
                            .py(px(1.))
                            .rounded(px(4.))
                            .bg(theme::alpha(theme::ACCENT, 0.22))
                            .text_size(theme::CAPTION)
                            .font_weight(theme::SEMIBOLD)
                            .text_color(theme::ACCENT)
                            .child("New"),
                    )
                })
                .when(active, |d| {
                    d.child(
                        div()
                            .absolute()
                            .left_0()
                            .right_0()
                            .bottom(px(-1.))
                            .flex()
                            .justify_center()
                            .child(div().w(px(22.)).h(px(3.)).rounded(px(2.)).bg(theme::ACCENT)),
                    )
                })
        }))
}

// ---------------------------------------------------------------- filter row

/// What a filter row shows besides the search box.
#[derive(Debug, Clone, Default)]
pub struct FilterParts {
    /// The role group.
    pub roles: bool,
    /// The rank dropdown.
    pub rank: bool,
    /// The region dropdown.
    pub region: bool,
    /// "Patch: 26.23".
    pub patch: Option<String>,
}

/// The search box, then the role group, extra controls, rank and region
/// dropdowns and the patch label, as `parts` asks.
pub fn filter_row<V: HasFilters>(
    page: &mut V,
    state: &Entity<AppState>,
    parts: FilterParts,
    extra: Option<AnyElement>,
    cx: &mut Context<V>,
) -> Div {
    let filters = page.filters();
    let (rank, region) = {
        let s = state.read(cx);
        (s.meta_rank, s.meta_region)
    };
    let this = cx.weak_entity();
    let role_index = ROLE_FILTER
        .iter()
        .position(|r| *r == filters.role)
        .unwrap_or(0);
    let menu = filters.menu;
    let search = filters.search.clone();
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(theme::SPACE_2)
        .child(div().w(px(200.)).child(search))
        .when(parts.roles, |d| {
            d.child(icon_segmented(
                "stats-role",
                ROLE_FILTER
                    .iter()
                    .map(|&r| (role_filter_icon(r), role_tip(r))),
                role_index,
                move |i, _, cx| {
                    this.update(cx, |page, cx| {
                        page.filters().role = ROLE_FILTER.get(i).copied().flatten();
                        cx.notify();
                    })
                    .ok();
                },
            ))
        })
        .children(extra)
        .when(parts.rank, |d| {
            let options = RankFilter::ALL
                .iter()
                .map(|&r| {
                    (
                        Some(rank_filter_emblem(r.emblem(), r.label(), px(20.)).into_any_element()),
                        SharedString::from(r.label()),
                        r == rank,
                    )
                })
                .collect();
            let state = state.clone();
            d.child(dropdown(
                Menu::Rank,
                menu == Some(Menu::Rank),
                rank_filter_emblem(rank.emblem(), rank.label(), px(20.)).into_any_element(),
                rank.label(),
                px(145.),
                options,
                Rc::new(move |i, cx| {
                    if let Some(&pick) = RankFilter::ALL.get(i) {
                        state.update(cx, |s, cx| {
                            let region = s.meta_region;
                            s.set_meta_filters(pick, region, cx)
                        });
                    }
                }),
                cx,
            ))
        })
        .when(parts.region, |d| {
            let options = StatsRegion::ALL
                .iter()
                .map(|&r| (None, SharedString::from(region_label(r)), r == region))
                .collect();
            let state = state.clone();
            d.child(dropdown(
                Menu::Region,
                menu == Some(Menu::Region),
                icon(icons::GLOBE, px(18.), theme::TEXT).into_any_element(),
                region.label(),
                px(122.),
                options,
                Rc::new(move |i, cx| {
                    if let Some(&pick) = StatsRegion::ALL.get(i) {
                        state.update(cx, |s, cx| {
                            let rank = s.meta_rank;
                            s.set_meta_filters(rank, pick, cx)
                        });
                    }
                }),
                cx,
            ))
        })
        .when_some(parts.patch, |d, patch| d.child(patch_label(&patch)))
}

/// Icon of a role filter entry; `None` is the "All" asterisk.
pub fn role_filter_icon(role: Option<Role>) -> &'static str {
    match role {
        None => icons::ROLE_ALL,
        some => role_icon_path(some),
    }
}

fn role_tip(role: Option<Role>) -> SharedString {
    SharedString::from(role_name(role))
}

/// Region names in the region menu.
fn region_label(region: StatsRegion) -> &'static str {
    match region {
        StatsRegion::World => "World",
        StatsRegion::Na => "North America",
        StatsRegion::Euw => "Europe West",
        StatsRegion::Eune => "Europe Nordic & East",
        StatsRegion::Kr => "Korea",
        StatsRegion::Br => "Brazil",
        StatsRegion::Lan => "Latin America North",
        StatsRegion::Las => "Latin America South",
        StatsRegion::Oce => "Oceania",
        StatsRegion::Ru => "Russia",
        StatsRegion::Tr => "Turkey",
        StatsRegion::Jp => "Japan",
        StatsRegion::Vn => "Vietnam",
        StatsRegion::Tw => "Taiwan",
        StatsRegion::Sg => "Southeast Asia",
    }
}

/// "Patch: 26.23" in `body` secondary text.
pub fn patch_label(patch: &str) -> Div {
    div()
        .px(theme::SPACE_1)
        .text_size(theme::BODY)
        .font_weight(theme::MEDIUM)
        .text_color(theme::TEXT_SECONDARY)
        .child(format!("Patch: {}", crate::format::display_patch(patch)))
}

type PickHandler = Rc<dyn Fn(usize, &mut App)>;

/// A dropdown trigger with its menu. `options` are (leading element,
/// label, selected).
#[allow(clippy::too_many_arguments)]
fn dropdown<V: HasFilters>(
    which: Menu,
    open: bool,
    leading: AnyElement,
    label: &'static str,
    width: Pixels,
    options: Vec<(Option<AnyElement>, SharedString, bool)>,
    on_pick: PickHandler,
    cx: &mut Context<V>,
) -> Div {
    let id = match which {
        Menu::Rank => "stats-rank",
        Menu::Region => "stats-region",
    };
    let trigger = dropdown_button(id, Some(leading), label)
        .w(width)
        .font_weight(theme::SEMIBOLD)
        .on_click(cx.listener(move |page: &mut V, _, _, cx| {
            let menu = &mut page.filters().menu;
            *menu = if *menu == Some(which) {
                None
            } else {
                Some(which)
            };
            cx.notify();
        }));
    let this = cx.weak_entity();
    let menu = div()
        .id((id, 1usize))
        .w(px(220.))
        .occlude()
        .p(theme::SPACE_1)
        .bg(theme::RAISED)
        .border_1()
        .border_color(theme::SHADE4)
        .rounded(theme::RADIUS_SMALL)
        .children(
            options
                .into_iter()
                .enumerate()
                .map(|(i, (leading, label, selected))| {
                    let on_pick = on_pick.clone();
                    let this = this.clone();
                    div()
                        .id(ElementId::named_usize(SharedString::from(id), i + 10))
                        .flex()
                        .items_center()
                        .gap(theme::SPACE_2)
                        .h(px(32.))
                        .px(theme::SPACE_2)
                        .rounded(px(4.))
                        .text_size(theme::LABEL)
                        .cursor_pointer()
                        .text_color(if selected {
                            theme::TEXT
                        } else {
                            theme::TEXT_SECONDARY
                        })
                        .when(selected, |d| d.bg(theme::HOVER))
                        .hover(|s| s.bg(theme::HOVER).text_color(theme::TEXT))
                        // Mouse down, not click: the outside handler closes
                        // the menu on the same mouse down.
                        .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                            on_pick(i, cx);
                            this.update(cx, |page, cx| {
                                page.filters().menu = None;
                                cx.notify();
                            })
                            .ok();
                        })
                        .children(leading)
                        .child(label)
                }),
        );
    div().relative().child(trigger).when(open, |d| {
        d.on_mouse_down_out(cx.listener(|page: &mut V, _, _, cx| {
            if page.filters().menu.is_some() {
                page.filters().menu = None;
                cx.notify();
            }
        }))
        .child(crate::components::page_popup(
            anchored()
                .position_mode(AnchoredPositionMode::Local)
                .position(point(px(0.), theme::CONTROL_HEIGHT + theme::SPACE_1))
                .snap_to_window_with_margin(theme::SPACE_2)
                .child(menu),
        ))
    })
}

// ---------------------------------------------------------------- badges and bars

/// The tier shield: a shield in the tier color with the grade letter and a
/// chevron band under it, in a dark outline. `width` is the width of the
/// colored shield; the dark outline is drawn outside the element. Small
/// shields (under 28px) use the thinner outline of the reference's table
/// shields.
pub fn tier_shield(grade: TierGrade, width: f32) -> Div {
    shield(grade, width, width >= 28.)
}

/// A small [`tier_shield`] with the thick outline of the large ones, for a
/// shield drawn over an icon.
pub fn tier_shield_on_icon(grade: TierGrade, width: f32) -> Div {
    shield(grade, width, true)
}

fn shield(grade: TierGrade, width: f32, thick_outline: bool) -> Div {
    // Measured in viewBox units, where the colored shield is 36.5 wide:
    // outline width, viewBox size, and the height of the colored part.
    let (fill, outline_path, outline, view_w, view_h, inner_h) = if thick_outline {
        (
            icons::TIER_SHIELD,
            icons::TIER_SHIELD_OUTLINE,
            4.,
            44.5,
            56.,
            48.,
        )
    } else {
        (
            icons::TIER_SHIELD_SMALL,
            icons::TIER_SHIELD_SMALL_OUTLINE,
            2.,
            40.5,
            52.3,
            48.3,
        )
    };
    let k = width / 36.5;
    let color = theme::tier_color(grade);
    let letter = match grade {
        TierGrade::SPlus => "S",
        other => other.as_str(),
    };
    let layer = |path: &'static str, color: Rgba| {
        svg()
            .path(path)
            .absolute()
            .left(px(-outline * k))
            .top(px(-outline * k))
            .w(px(view_w * k))
            .h(px(view_h * k))
            .text_color(color)
    };
    div()
        .relative()
        .flex_none()
        .w(px(width))
        .h(px(inner_h * k))
        .child(layer(outline_path, theme::SHADE9))
        .child(layer(fill, color))
        .child(
            // The layout rounds boxes to whole pixels. The letter's box has
            // the left edge and width of the layers, so it rounds like them,
            // and the text is centered when painted, which is not rounded.
            div()
                .absolute()
                .left(px(-outline * k))
                .top_0()
                .w(px(view_w * k))
                .h(px(width * 0.932))
                .flex()
                .flex_col()
                .justify_center()
                .text_center()
                .text_size(px(width * 0.72))
                .font_weight(theme::BOLD)
                .text_color(theme::SHADE9)
                .child(letter),
        )
}

/// The micro bar of six 6x2 dashes under a table value, the first
/// `fraction` of them lit in `color`.
pub fn dash_bar(fraction: f32, color: Rgba) -> Div {
    let lit = (fraction.clamp(0., 1.) * 6.).round() as usize;
    div().flex().gap(px(2.)).children((0..6).map(|i| {
        div()
            .w(px(6.))
            .h(px(2.))
            .bg(if i < lit { color } else { theme::DASH_TRACK })
    }))
}

/// A table value in `text_color` over a micro bar in `bar_color`.
pub fn bar_value(
    text: impl Into<SharedString>,
    text_color: Rgba,
    fraction: f32,
    bar_color: Rgba,
) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .items_center()
        .gap(px(6.))
        .child(
            div()
                .text_size(theme::BODY)
                .font_weight(theme::SEMIBOLD)
                .text_color(text_color)
                .whitespace_nowrap()
                .child(text.into()),
        )
        .child(dash_bar(fraction, bar_color))
        .into_any_element()
}

/// Where `value` sits between `min` and `max`, 0..1.
pub fn fraction(value: f64, min: f64, max: f64) -> f32 {
    if max > min {
        ((value - min) / (max - min)).clamp(0., 1.) as f32
    } else {
        1.
    }
}

/// Min and max of `values`.
pub fn range(values: impl Iterator<Item = f64>) -> (f64, f64) {
    values.fold((f64::MAX, f64::MIN), |(lo, hi), v| (lo.min(v), hi.max(v)))
}

// ---------------------------------------------------------------- states

/// The body for a table that is not ready: a skeleton while loading, the
/// error with Retry, or `None` when ready.
pub fn not_ready(
    meta: &Option<MetaState>,
    query: MetaQuery,
    state: &Entity<AppState>,
    skeleton_body: impl FnOnce() -> Div,
) -> Option<AnyElement> {
    match meta {
        None | Some(MetaState::Loading) => {
            Some(delayed("stats-loading", skeleton_body()).into_any_element())
        }
        Some(MetaState::Failed(reason)) => {
            let state = state.clone();
            Some(
                card_box()
                    .child(error_state(
                        "stats-retry",
                        format!("Could not load the stats from Blitz.gg: {reason}."),
                        move |_, _, cx| {
                            state.update(cx, |s, cx| s.load_meta_stats(query, true, cx));
                        },
                    ))
                    .into_any_element(),
            )
        }
        Some(MetaState::Ready(..)) => None,
    }
}

/// The empty state in a card.
pub fn empty_card(text: impl Into<SharedString>) -> AnyElement {
    card_box().child(empty_state(text)).into_any_element()
}

/// The stats card frame: table fill, 1px border, card radius.
pub fn card_box() -> Div {
    div()
        .flex()
        .flex_col()
        .bg(theme::STATS_CARD)
        .border_1()
        .border_color(theme::STATS_BORDER)
        .rounded(theme::RADIUS_CARD)
        .overflow_hidden()
}

/// A gray skeleton block.
pub fn bone(width: f32, height: f32) -> AnimationElement<Div> {
    skeleton(px(width), px(height))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_ignores_case_and_punctuation() {
        assert!(matches("Kai'Sa", &normalize("kaisa")));
        assert!(matches("Dr. Mundo", &normalize("drmun")));
        assert!(!matches("Ahri", &normalize("zed")));
        assert!(matches("Ahri", ""));
    }

    #[test]
    fn fractions_clamp() {
        assert_eq!(fraction(5., 0., 10.), 0.5);
        assert_eq!(fraction(20., 0., 10.), 1.);
        assert_eq!(fraction(1., 1., 1.), 1.);
    }
}
