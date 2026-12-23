//! Tier lists of every mode (the Tier List menu, docs/UI_REFERENCE.md
//! "Tier list").
//!
//! One page for seven tabs: Ranked Solo Duo, ARAM Mayhem, League Classic,
//! ARAM, URF, Arena and Arena 3v3. Each tab is one Blitz.gg table
//! ([`MetaTable`]) shown as tier blocks S to D: a 127px badge column with
//! the tier shield on a tier gradient, and a grid card of champion tiles
//! (portrait in a tier-colored frame, role badge, name, win rate). Arena
//! 3v3 shows trio tiles. Clicking a tile opens the champion's build for
//! the tab's mode.

use gpui::{
    AnyElement, App, BoxShadow, Context, Div, Entity, IntoElement, Render, Subscription, Window,
    div, linear_color_stop, linear_gradient, point, prelude::*, px,
};
use rl_engine::blitz::{MetaQuery, MetaRows, MetaStats, MetaTable};
use rl_engine::stats::{Role, TierGrade};

use crate::components::{
    PageHeader, TextInputEvent, champion_icon, role_icon, text_width, truncate_width,
};
use crate::format::format_percent;
use crate::state::AppState;
use crate::theme;
use crate::views::stats_common::{
    self as common, BLOCK_GAP, FilterParts, Filters, HasFilters, tier_shield,
};
use crate::views::{ChampionTab, GameMode, Page};

/// Tabs in display order, with the "New" badge flag.
const TABS: [(GameMode, &str, bool); 7] = [
    (GameMode::Ranked, "Ranked Solo Duo", false),
    (GameMode::AramMayhem, "ARAM Mayhem", false),
    (GameMode::LeagueClassic, "League Classic", true),
    (GameMode::Aram, "ARAM", false),
    (GameMode::Urf, "URF", false),
    (GameMode::Arena, "Arena", false),
    (GameMode::Arena3v3, "Arena 3v3", false),
];

/// Tiers in display order.
const GRADES: [TierGrade; 5] = [
    TierGrade::S,
    TierGrade::A,
    TierGrade::B,
    TierGrade::C,
    TierGrade::D,
];

/// Width of a tier block's badge column.
const BADGE_COLUMN: f32 = 127.;
/// Corner radius of the two parts of a tier block.
const BLOCK_RADIUS: gpui::Pixels = px(16.);
/// Width of a champion tile; with the 6px gap the pitch is 151px.
const TILE_WIDTH: f32 = 145.;
/// Width of a trio tile.
const TRIO_WIDTH: f32 = 175.;
/// Width of a champion tile's name; a longer one ends in "…".
const NAME_WIDTH: gpui::Pixels = px(67.);

/// The tier list page.
pub struct TierListPage {
    state: Entity<AppState>,
    _observe: Subscription,
    _search: Subscription,
    filters: Filters,
}

impl HasFilters for TierListPage {
    fn filters(&mut self) -> &mut Filters {
        &mut self.filters
    }
}

/// One tile.
#[derive(Debug, Clone)]
struct Tile {
    ids: Vec<i64>,
    names: Vec<String>,
    role: Option<Role>,
    grade: TierGrade,
    /// Win rate (top 4 rate in Arena, first place rate for trios).
    rate: Option<f64>,
    /// Color the rate by win rate (ranked only); other modes show it grey.
    tinted: bool,
}

impl TierListPage {
    /// Creates the page. Called once by `Pages::new`.
    pub fn new(state: Entity<AppState>, cx: &mut Context<Self>) -> Self {
        let _observe = cx.observe(&state, |_, _, cx| cx.notify());
        let filters = Filters::new(cx);
        let _search = cx.subscribe(&filters.search, |page, _, event, cx| match event {
            TextInputEvent::Changed => cx.notify(),
            TextInputEvent::Submitted => page.open_first(cx),
        });
        Self {
            state,
            _observe,
            _search,
            filters,
        }
    }

    fn mode(&self, cx: &App) -> GameMode {
        self.state
            .read(cx)
            .route(|p| match p {
                Page::TierList(mode) => Some(mode),
                _ => None,
            })
            .unwrap_or(GameMode::Ranked)
    }

    fn query(&self, mode: GameMode, cx: &App) -> MetaQuery {
        let state = self.state.read(cx);
        MetaQuery::new(table_of(mode), state.meta_rank, state.meta_region)
    }

    fn tiles(&self, stats: &MetaStats, cx: &App) -> Vec<Tile> {
        let state = self.state.read(cx);
        let needle = self.filters.needle(cx);
        let role = self.filters.role;
        let mut tiles = to_tiles(&stats.rows, state);
        tiles.retain(|t| {
            (role.is_none() || t.role == role)
                && t.names.iter().any(|n| common::matches(n, &needle))
        });
        tiles.sort_by(|a, b| {
            a.grade
                .cmp(&b.grade)
                .then(b.rate.unwrap_or(0.).total_cmp(&a.rate.unwrap_or(0.)))
        });
        tiles
    }

    /// Enter in the search box opens the first tile.
    fn open_first(&mut self, cx: &mut Context<Self>) {
        let mode = self.mode(cx);
        let query = self.query(mode, cx);
        let meta = self.state.read(cx).meta_stats.get(&query).cloned();
        let Some((stats, _)) = common::ready(&meta) else {
            return;
        };
        if let Some(tile) = self.tiles(stats, cx).first() {
            open(&self.state, mode, tile.ids[0], tile.role, cx);
        }
    }

    fn select_tab(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Some(&(mode, _, _)) = TABS.get(index) {
            self.filters.role = None;
            self.state
                .update(cx, |s, cx| s.navigate(Page::TierList(mode), cx));
        }
    }

    fn blocks(&self, mode: GameMode, tiles: &[Tile], window: &Window, cx: &Context<Self>) -> Div {
        let state = self.state.read(cx);
        let mut index = 0usize;
        div()
            .flex()
            .flex_col()
            .gap(theme::SPACE_3)
            .children(GRADES.into_iter().filter_map(|grade| {
                let cells: Vec<AnyElement> = tiles
                    .iter()
                    .filter(|t| t.grade == grade)
                    .map(|tile| {
                        index += 1;
                        let element = if tile.ids.len() > 1 {
                            trio_tile(tile, state)
                        } else {
                            champion_tile(tile, state, window)
                        };
                        let state = self.state.clone();
                        let (id, role) = (tile.ids[0], tile.role);
                        div()
                            .id(("tier-tile", index))
                            .rounded(theme::RADIUS_SMALL)
                            .cursor_pointer()
                            .hover(|s| s.bg(theme::alpha(theme::SHADE0, 0.05)))
                            .on_click(move |_, _, cx| open(&state, mode, id, role, cx))
                            .child(element)
                            .into_any_element()
                    })
                    .collect();
                (!cells.is_empty()).then(|| tier_block(grade, cells))
            }))
    }
}

/// Opens a champion's build for the mode.
fn open(state: &Entity<AppState>, mode: GameMode, id: i64, role: Option<Role>, cx: &mut App) {
    let mode = match mode {
        // The champion page has no League Classic build tab.
        GameMode::LeagueClassic => GameMode::Ranked,
        other => other,
    };
    state.update(cx, |s, cx| {
        s.open_champion_on(id, role, ChampionTab::Build(mode), cx)
    });
}

pub(crate) fn table_of(mode: GameMode) -> MetaTable {
    match mode {
        GameMode::Ranked => MetaTable::Ranked,
        GameMode::AramMayhem => MetaTable::AramMayhem,
        GameMode::LeagueClassic => MetaTable::Classic,
        GameMode::Aram => MetaTable::Aram,
        GameMode::Urf => MetaTable::Urf,
        GameMode::Arena => MetaTable::Arena,
        GameMode::Arena3v3 => MetaTable::ArenaTrios,
    }
}

fn to_tiles(rows: &MetaRows, state: &AppState) -> Vec<Tile> {
    let name = |id| common::champion_name(state, id);
    match rows {
        MetaRows::Champions(rows) => rows
            .iter()
            .map(|r| Tile {
                ids: vec![r.champion_id],
                names: vec![name(r.champion_id)],
                role: common::app_role(r.role),
                grade: common::grade(r.tier),
                rate: Some(r.win_rate),
                tinted: r.role.is_some(),
            })
            .collect(),
        MetaRows::Arena(rows) => rows
            .iter()
            .map(|r| Tile {
                ids: r.champion_ids.clone(),
                names: r.champion_ids.iter().map(|&id| name(id)).collect(),
                role: None,
                grade: common::grade(r.tier),
                rate: Some(if r.champion_ids.len() > 1 {
                    r.top1
                } else {
                    r.top4
                }),
                tinted: false,
            })
            .collect(),
        MetaRows::Tiers(rows) => rows
            .iter()
            .map(|r| Tile {
                ids: vec![r.champion_id],
                names: vec![name(r.champion_id)],
                role: common::app_role(r.role),
                grade: common::grade(r.tier),
                rate: None,
                tinted: false,
            })
            .collect(),
        MetaRows::Mastery(_) | MetaRows::Synergies(_) => Vec::new(),
    }
}

impl Render for TierListPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mode = self.mode(cx);
        let query = self.query(mode, cx);
        let meta = common::request(&self.state, query, cx);
        let ready = common::ready(&meta);
        let (rank, game_patch) = {
            let s = self.state.read(cx);
            (s.meta_rank, s.patch())
        };
        // League Classic data has no patch; use the game's.
        let patch = ready.and_then(|(s, _)| s.patch.clone()).or_else(|| {
            (mode == GameMode::LeagueClassic)
                .then_some(game_patch)
                .flatten()
        });
        let patch_text = patch.as_deref().map(crate::format::display_patch);

        let (title, rest, description) = header_text(mode, rank.label(), patch_text.as_deref());
        let breadcrumb = match mode {
            GameMode::Ranked => "League of Legends / Tier Lists".to_owned(),
            other => format!(
                "League of Legends / Tier Lists / {} Tier List",
                crumb(other)
            ),
        };
        let header = PageHeader::new(title)
            .title_rest(rest.trim_start().to_owned())
            .breadcrumb(breadcrumb)
            .portrait(common::mode_tile(mode))
            .description(description)
            .updated(match ready {
                Some((_, at)) => common::updated_text(at),
                // Holds the line's place so the page does not jump.
                None => "Loading data...".to_owned(),
            });

        let tab_index = TABS.iter().position(|(m, _, _)| *m == mode).unwrap_or(0);
        let tabs_view = common::mode_tabs(
            "tier-tabs",
            &TABS.map(|(_, label, new)| (label, new)),
            tab_index,
            {
                let page = cx.weak_entity();
                move |i, _, cx| {
                    page.update(cx, |page, cx| page.select_tab(i, cx)).ok();
                }
            },
        );

        let table = query.table;
        let parts = FilterParts {
            roles: matches!(table, MetaTable::Ranked | MetaTable::Classic),
            rank: table.has_rank(),
            region: table.has_region(),
            patch: patch.clone().filter(|_| mode != GameMode::LeagueClassic),
        };
        let state_entity = self.state.clone();
        let filters = common::filter_row(self, &state_entity, parts, None, cx);

        let trios = mode == GameMode::Arena3v3;
        let body = match common::not_ready(&meta, query, &self.state, || blocks_skeleton(trios)) {
            Some(body) => body,
            None => match ready {
                Some((stats, _)) => {
                    let tiles = self.tiles(stats, cx);
                    if tiles.is_empty() {
                        common::empty_card(empty_text(mode, stats))
                    } else {
                        self.blocks(mode, &tiles, window, cx).into_any_element()
                    }
                }
                None => common::empty_card("No data."),
            },
        };

        div()
            .flex()
            .flex_col()
            .gap(BLOCK_GAP)
            .pb(theme::SPACE_6)
            .child(header)
            .child(tabs_view)
            .child(filters)
            .child(body)
    }
}

fn empty_text(mode: GameMode, stats: &MetaStats) -> &'static str {
    if !stats.rows.is_empty() {
        "No champion matches the filters."
    } else if mode == GameMode::Urf {
        "URF is not in rotation, so there is no URF tier list right now."
    } else {
        "Blitz.gg has no tier list for this mode yet."
    }
}

fn crumb(mode: GameMode) -> &'static str {
    match mode {
        GameMode::LeagueClassic => "LoL Classic",
        other => other.name(),
    }
}

/// Title, title rest and description.
fn header_text(mode: GameMode, rank: &str, patch: Option<&str>) -> (String, String, String) {
    let patch_words = patch.map(|p| format!(" Patch {p}")).unwrap_or_default();
    let for_patch = patch.map(|p| format!(" for patch {p}")).unwrap_or_default();
    match mode {
        GameMode::Ranked => (
            format!("LoL Tier List: Best Champions by Role,{patch_words}"),
            format!("for {rank}"),
            format!(
                "Ranked Solo/Duo champion rankings{for_patch}, filtered by {rank}. Open a \
                 champion for its role build, runes and counters."
            ),
        ),
        GameMode::AramMayhem => (
            format!("ARAM Mayhem Tier List{patch_words}"),
            String::new(),
            format!(
                "ARAM Mayhem champion rankings{for_patch}. Open a champion for its build and augments."
            ),
        ),
        GameMode::LeagueClassic => (
            format!("LoL Classic Tier List{patch_words}"),
            String::new(),
            format!("Every League Classic champion and role ranked{for_patch}."),
        ),
        GameMode::Aram => (
            format!("ARAM Tier List{patch_words}"),
            String::new(),
            format!("ARAM champion rankings and win rates{for_patch}."),
        ),
        GameMode::Urf => (
            format!("URF Tier List{patch_words}"),
            String::new(),
            format!("URF champion rankings and win rates{for_patch}."),
        ),
        GameMode::Arena => (
            format!("Arena Tier List{patch_words}"),
            String::new(),
            format!("Arena champion rankings by top four rate{for_patch}."),
        ),
        GameMode::Arena3v3 => (
            format!("Arena 3v3 Tier List{patch_words}"),
            String::new(),
            format!("Arena 3v3 trio rankings by first place rate{for_patch}."),
        ),
    }
}

// ---------------------------------------------------------------- drawing

/// A tier block: the badge column and the grid card of `cells`.
fn tier_block(grade: TierGrade, cells: Vec<AnyElement>) -> Div {
    let colors = theme::tier_block_colors(grade);
    div()
        .flex()
        .gap(px(8.))
        .child(
            div()
                .w(px(BADGE_COLUMN))
                .flex_none()
                .flex()
                .relative()
                .overflow_hidden()
                .justify_center()
                .pt(px(33.))
                .rounded(BLOCK_RADIUS)
                .bg(linear_gradient(
                    180.,
                    linear_color_stop(colors.top, 0.),
                    linear_color_stop(colors.bottom, 1.),
                ))
                .child(light_spot())
                .child(
                    div()
                        .relative()
                        .h(px(48.))
                        .rounded(px(12.))
                        .shadow(vec![BoxShadow {
                            color: theme::alpha(theme::SHADE10, 0.5).into(),
                            offset: point(px(0.), px(4.)),
                            blur_radius: px(16.),
                            spread_radius: px(4.),
                        }])
                        .child(tier_shield(grade, 36.5)),
                ),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_wrap()
                .content_start()
                .gap_x(px(6.))
                .gap_y(px(20.))
                .pl(px(16.))
                .py(px(17.))
                .rounded(BLOCK_RADIUS)
                .bg(colors.card)
                .border_1()
                .border_color(colors.border)
                .children(cells),
        )
}

/// The soft light behind the shield of a tier block. gpui has no radial
/// gradient, so it is the blurred shadow of an empty box.
fn light_spot() -> Div {
    div()
        .absolute()
        .top(px(18.))
        .left(px((BADGE_COLUMN - 40.) / 2.))
        .size(px(40.))
        .rounded(px(20.))
        .shadow(vec![BoxShadow {
            color: theme::alpha(theme::SHADE0, 0.12).into(),
            offset: point(px(0.), px(0.)),
            blur_radius: px(40.),
            spread_radius: px(10.),
        }])
}

/// A 48px portrait in a 2px tier-colored frame.
fn framed_portrait(id: i64, name: &str, grade: TierGrade, size: f32, state: &AppState) -> Div {
    div()
        .size(px(size))
        .flex_none()
        .p(px(2.))
        .rounded(px(7.))
        .border_2()
        .border_color(theme::tier_color(grade))
        .bg(theme::SHADE8)
        .child(champion_icon(state.champion_image(id), name, px(size - 8.)))
}

/// Portrait with role badge, name and rate.
fn champion_tile(tile: &Tile, state: &AppState, window: &Window) -> AnyElement {
    let name = &tile.names[0];
    let portrait = div()
        .relative()
        .flex_none()
        .child(framed_portrait(tile.ids[0], name, tile.grade, 48., state))
        .when_some(tile.role, |d, role| {
            d.child(
                div()
                    .absolute()
                    .left(px(33.))
                    .top(px(29.))
                    .size(px(20.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(4.))
                    .bg(theme::SHADE8)
                    .child(role_icon(Some(role), px(14.), theme::TEXT)),
            )
        });
    div()
        .flex()
        .items_center()
        .gap(px(10.))
        .w(px(TILE_WIDTH))
        .h(px(48.))
        .child(portrait)
        .child(
            div()
                .flex()
                .flex_col()
                .min_w_0()
                .child(
                    div()
                        .text_size(theme::BODY)
                        .line_height(px(19.))
                        .font_weight(theme::SEMIBOLD)
                        .text_color(theme::TEXT)
                        .whitespace_nowrap()
                        .child(truncate_width(name, NAME_WIDTH, |text| {
                            text_width(text, theme::BODY, theme::SEMIBOLD, window)
                        })),
                )
                .when_some(tile.rate, |d, rate| {
                    d.child(
                        crate::components::tabular(div())
                            .text_size(theme::META)
                            .line_height(px(16.))
                            .font_weight(theme::SEMIBOLD)
                            .text_color(if tile.tinted {
                                theme::win_rate_color(rate)
                            } else {
                                theme::STATS_LABEL
                            })
                            .child(format_percent(rate)),
                    )
                }),
        )
        .into_any_element()
}

/// Three overlapping portraits (the middle one larger, in a dark ring that
/// cuts into the others), the names stacked and the first place rate.
fn trio_tile(tile: &Tile, state: &AppState) -> AnyElement {
    let side = |i: usize| framed_portrait(tile.ids[i], &tile.names[i], tile.grade, 40., state);
    let portraits = div()
        .relative()
        .flex_none()
        .w(px(110.))
        .h(px(48.))
        .child(side(1).absolute().left_0().top(px(4.)))
        .when(tile.ids.len() > 2, |d| {
            d.child(side(2).absolute().right_0().top(px(4.)))
        })
        .child(
            div()
                .absolute()
                .top(px(-4.))
                .left(px(27.))
                .p(px(4.))
                .rounded(px(11.))
                .bg(theme::SHADE9)
                .child(framed_portrait(
                    tile.ids[0],
                    &tile.names[0],
                    tile.grade,
                    48.,
                    state,
                )),
        );
    div()
        .flex()
        .flex_col()
        .items_center()
        .w(px(TRIO_WIDTH))
        .py(px(2.))
        .child(portraits)
        .child(
            div()
                .mt(px(5.))
                .flex()
                .flex_col()
                .items_center()
                .text_size(theme::TAB)
                .line_height(px(19.))
                .font_weight(theme::SEMIBOLD)
                .text_color(theme::TEXT)
                .children(tile.names.iter().map(|n| div().child(n.clone()))),
        )
        .when_some(tile.rate, |d, rate| {
            d.child(
                div()
                    .text_size(theme::BODY)
                    .line_height(px(19.))
                    .font_weight(theme::SEMIBOLD)
                    .text_color(theme::STATS_LABEL)
                    .child(format!("{} WR", format_percent(rate))),
            )
        })
        .into_any_element()
}

/// Gray tier blocks at the final sizes.
fn blocks_skeleton(trios: bool) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(theme::SPACE_3)
        .children((0..2).map(move |_| {
            div()
                .flex()
                .gap(px(8.))
                .child(
                    div()
                        .w(px(BADGE_COLUMN))
                        .h(px(if trios { 128. } else { 204. }))
                        .flex_none()
                        .rounded(BLOCK_RADIUS)
                        .bg(theme::RAISED),
                )
                .child(
                    div()
                        .flex_1()
                        .flex()
                        .flex_wrap()
                        .gap_x(px(6.))
                        .gap_y(px(20.))
                        .pl(px(16.))
                        .py(px(17.))
                        .rounded(BLOCK_RADIUS)
                        .bg(theme::SURFACE)
                        .border_1()
                        .border_color(theme::CARD_BORDER)
                        .children((0..if trios { 3 } else { 18 }).map(|_| {
                            div()
                                .w(px(TILE_WIDTH))
                                .flex()
                                .items_center()
                                .gap(px(10.))
                                .child(common::bone(48., 48.))
                                .child(common::bone(64., 13.))
                        })),
                )
        }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_names_are_cut_by_width() {
        // Every character 8px wide, but the space 4px.
        let width = |text: &str| {
            text.chars()
                .fold(px(0.), |sum, c| sum + px(if c == ' ' { 4. } else { 8. }))
        };
        let cut = |name| truncate_width(name, px(72.), width);
        assert_eq!(cut("Lissandra"), "Lissandra");
        assert_eq!(cut("Fiddlesticks"), "Fiddlest\u{2026}");
        assert_eq!(cut("Twisted Fate"), "Twisted \u{2026}");
        assert_eq!(truncate_width("Ivern", px(1.), width), "\u{2026}");
    }

    #[test]
    fn every_mode_has_a_table_and_a_title() {
        for (mode, _, _) in TABS {
            let _ = table_of(mode);
            let (title, _, _) = header_text(mode, "Emerald+", Some("26.23"));
            assert!(title.contains("26.23"), "{title}");
        }
    }
}
