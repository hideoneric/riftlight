//! Champion stats tables (the Champions menu, docs/UI_REFERENCE.md
//! "Champion stats").
//!
//! One page for seven tabs: Ranked, Mastery, ARAM, URF, Arena, Arena 3v3
//! and Synergies. Each tab is one Blitz.gg table ([`MetaTable`]) shown as a
//! sortable table in a card: 36px header, 47px rows with alternating
//! fills, values over six-dash micro bars. The filter row has the search
//! box and, per tab, the role group, the rank and region dropdowns and the
//! patch. Clicking a row opens the champion's build for the tab's mode.

use std::cell::Cell;
use std::ops::Range;
use std::rc::Rc;

use gpui::{
    AnyElement, App, Context, Div, Entity, IntoElement, PathBuilder, Pixels, Render, Rgba,
    ScrollHandle, SharedString, Subscription, Transformation, Window, canvas, div, point,
    prelude::*, px, radians,
};
use rl_engine::blitz::{MetaQuery, MetaRows, MetaStats, MetaTable};
use rl_engine::builds::blitz_role;
use rl_engine::stats::Role;

use crate::assets::icons;
use crate::components::{
    PageHeader, TextInputEvent, champion_icon, icon, icon_segmented, role_icon, role_icon_path,
    role_name, tabular,
};
use crate::format::{format_count, format_percent};
use crate::state::AppState;
use crate::theme;
use crate::views::stats_common::{
    self as common, BLOCK_GAP, FilterParts, Filters, HasFilters, bar_value, card_box, fraction,
    range, tier_shield,
};
use crate::views::{ChampionTab, GameMode, Page, StatsTab};

/// Tabs in display order.
const TABS: [(StatsTab, &str); 7] = [
    (StatsTab::Mode(GameMode::Ranked), "Ranked Stats"),
    (StatsTab::Mastery, "Mastery Stats"),
    (StatsTab::Mode(GameMode::Aram), "ARAM Stats"),
    (StatsTab::Mode(GameMode::Urf), "URF Stats"),
    (StatsTab::Mode(GameMode::Arena), "Arena Stats"),
    (StatsTab::Mode(GameMode::Arena3v3), "Arena 3v3 Stats"),
    (StatsTab::Synergies, "Synergies"),
];

/// First role of a synergy duo.
const DUO_ROLES: [Role; 4] = [Role::Top, Role::Jungle, Role::Middle, Role::Bottom];

/// Height of a body row, without its 1px divider.
const ROW_HEIGHT: f32 = 46.;
/// Height of the header row, without its 1px divider.
const HEADER_HEIGHT: f32 = 35.;
/// A win rate change at least this large gets an arrow and color.
const CLEAR_CHANGE: f64 = 0.012;
/// Rows built above and below the window, so a scroll step shows built
/// rows before the next frame measures the table again.
const OVERSCAN_ROWS: usize = 10;

/// The champion stats page.
pub struct ChampionStatsPage {
    state: Entity<AppState>,
    _observe: Subscription,
    _search: Subscription,
    filters: Filters,
    /// Synergy roles: the first champion's and the ally's.
    duo: (Role, Role),
    /// Sorted column index and direction (`true` = best first), per tab.
    sort: Option<(StatsTab, usize, bool)>,
    /// Where the table body was in the last frame (see [`RowWindow`]).
    rows: RowWindow,
}

impl HasFilters for ChampionStatsPage {
    fn filters(&mut self) -> &mut Filters {
        &mut self.filters
    }
}

impl ChampionStatsPage {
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
            duo: (Role::Bottom, Role::Utility),
            sort: None,
            rows: RowWindow::default(),
        }
    }

    fn tab(&self, cx: &App) -> StatsTab {
        self.state
            .read(cx)
            .route(|p| match p {
                Page::ChampionStats(tab) => Some(tab),
                _ => None,
            })
            .unwrap_or(StatsTab::Mode(GameMode::Ranked))
    }

    fn query(&self, tab: StatsTab, cx: &App) -> MetaQuery {
        let state = self.state.read(cx);
        let table = match tab {
            StatsTab::Mode(GameMode::Aram) => MetaTable::Aram,
            StatsTab::Mode(GameMode::Urf) => MetaTable::Urf,
            StatsTab::Mode(GameMode::Arena) => MetaTable::Arena,
            StatsTab::Mode(GameMode::Arena3v3) => MetaTable::ArenaTrios,
            StatsTab::Mode(GameMode::AramMayhem) => MetaTable::AramMayhem,
            StatsTab::Mode(GameMode::LeagueClassic) => MetaTable::Classic,
            StatsTab::Mode(GameMode::Ranked) => MetaTable::Ranked,
            StatsTab::Mastery => MetaTable::Mastery,
            StatsTab::Synergies => MetaTable::Synergies {
                role: blitz_role(self.duo.0),
                ally: blitz_role(self.duo.1),
            },
        };
        MetaQuery::new(table, state.meta_rank, state.meta_region)
    }

    /// Enter in the search box opens the first row.
    fn open_first(&mut self, cx: &mut Context<Self>) {
        let tab = self.tab(cx);
        let query = self.query(tab, cx);
        let lines = match common::ready(&self.state.read(cx).meta_stats.get(&query).cloned()) {
            Some((stats, _)) => self.lines(tab, stats, cx),
            None => return,
        };
        if let Some(line) = lines.first() {
            let (id, role) = (line.ids[0], line.roles[0]);
            open(&self.state, tab, id, role, cx);
        }
    }

    /// The tab's rows, filtered and sorted.
    fn lines(&self, tab: StatsTab, stats: &MetaStats, cx: &App) -> Vec<Line> {
        let state = self.state.read(cx);
        let needle = self.filters.needle(cx);
        let role = self.filters.role;
        let columns = columns(tab);
        let mut lines: Vec<Line> = to_lines(&stats.rows, state)
            .into_iter()
            .filter(|l| role.is_none() || l.roles.first().copied().flatten() == role)
            .filter(|l| l.names.iter().any(|n| common::matches(n, &needle)))
            .collect();
        let (column, best_first) = match self.sort {
            Some((t, c, d)) if t == tab && c < columns.len() => (c, d),
            _ => (default_sort(&columns), true),
        };
        sort_lines(&mut lines, &columns, column, best_first);
        lines
    }

    fn select_tab(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Some(&(tab, _)) = TABS.get(index) {
            self.filters.role = None;
            self.state
                .update(cx, |s, cx| s.navigate(Page::ChampionStats(tab), cx));
        }
    }

    /// The synergy role groups: "TOP JGL MID BOT with ...".
    fn duo_controls(&self, cx: &Context<Self>) -> AnyElement {
        let (first, ally) = self.duo;
        let allies: Vec<Role> = Role::ALL.into_iter().filter(|r| *r != first).collect();
        let page = cx.weak_entity();
        let page2 = cx.weak_entity();
        let allies_for_pick = allies.clone();
        div()
            .flex()
            .items_center()
            .gap(theme::SPACE_2)
            .child(icon_segmented(
                "stats-duo-first",
                DUO_ROLES.iter().map(|&r| {
                    (
                        role_icon_path(Some(r)),
                        SharedString::from(role_name(Some(r))),
                    )
                }),
                DUO_ROLES.iter().position(|r| *r == first).unwrap_or(0),
                move |i, _, cx| {
                    page.update(cx, |page, cx| {
                        if let Some(&role) = DUO_ROLES.get(i) {
                            page.duo.0 = role;
                            if page.duo.1 == role {
                                page.duo.1 = if role == Role::Bottom {
                                    Role::Utility
                                } else {
                                    Role::Jungle
                                };
                            }
                            cx.notify();
                        }
                    })
                    .ok();
                },
            ))
            .child(
                div()
                    .text_size(theme::META)
                    .text_color(theme::TEXT_SECONDARY)
                    .child("with"),
            )
            .child(icon_segmented(
                "stats-duo-ally",
                allies.iter().map(|&r| {
                    (
                        role_icon_path(Some(r)),
                        SharedString::from(role_name(Some(r))),
                    )
                }),
                allies.iter().position(|r| *r == ally).unwrap_or(0),
                move |i, _, cx| {
                    page2
                        .update(cx, |page, cx| {
                            if let Some(&role) = allies_for_pick.get(i) {
                                page.duo.1 = role;
                                cx.notify();
                            }
                        })
                        .ok();
                },
            ))
            .into_any_element()
    }

    fn table(&self, tab: StatsTab, lines: &[Line], window: &Window, cx: &Context<Self>) -> Div {
        let state = self.state.read(cx);
        let columns = columns(tab);
        let sorted = match self.sort {
            Some((t, c, d)) if t == tab && c < columns.len() => (c, d),
            _ => (default_sort(&columns), true),
        };
        // Value ranges for the micro bars.
        let ranges: Vec<(f64, f64)> = columns
            .iter()
            .map(|c| match c.kind {
                Kind::Num(n) => range(lines.iter().map(|l| l.nums[n.index])),
                Kind::Change(i) => range(lines.iter().map(|l| l.nums[i])),
                _ => (0., 1.),
            })
            .collect();
        let page = cx.weak_entity();
        let on_sort: SortHandler = Rc::new(move |i, _, cx| {
            page.update(cx, |page, cx| {
                let tab = page.tab(cx);
                let all = self::columns(tab);
                let current = match page.sort {
                    Some((t, c, d)) if t == tab && c < all.len() => (c, d),
                    _ => (default_sort(&all), true),
                };
                page.sort = Some((tab, i, if current.0 == i { !current.1 } else { true }));
                cx.notify();
            })
            .ok();
        });
        // Only the rows near the window are built, but every portrait is
        // still requested so scrolling finds the files on disk. Rows off
        // screen do not keep the page loading.
        crate::components::without_loading(|| {
            for line in lines {
                for &id in &line.ids {
                    state.champion_image(id);
                }
            }
        });
        let built = self.rows.range(
            lines.len(),
            &state.page_scroll,
            window.viewport_size().height,
        );
        let body = self.rows.body(
            lines.len(),
            state.page_scroll.clone(),
            built.clone(),
            lines[built.clone()].iter().enumerate().map(|(k, line)| {
                let i = built.start + k;
                let cells = columns
                    .iter()
                    .zip(&ranges)
                    .map(|(column, &range)| cell(column, line, i, range, state))
                    .collect::<Vec<_>>();
                let state_entity = self.state.clone();
                let (id, role) = (line.ids[0], line.roles[0]);
                place_cells(
                    div()
                        .id(("stats-row", i))
                        .h(px(ROW_HEIGHT + 1.))
                        .bg(if i.is_multiple_of(2) {
                            theme::STATS_CARD
                        } else {
                            theme::STATS_ROW_ALT
                        })
                        // The card's radius does not clip the row's fill.
                        .when(i + 1 == lines.len(), |d| {
                            d.rounded_b(theme::RADIUS_CARD - px(1.))
                        })
                        .border_t_1()
                        .border_color(theme::STATS_BORDER)
                        .cursor_pointer()
                        .hover(|s| s.bg(theme::SHADE6))
                        .on_click(move |_, _, cx| open(&state_entity, tab, id, role, cx)),
                    &columns,
                    cells,
                )
            }),
        );
        card_box()
            .child(header_row(&columns, sorted, on_sort))
            .child(body)
    }
}

/// Height of a body row with its divider.
const ROW_PITCH: f32 = ROW_HEIGHT + 1.;

/// Builds only the table rows near the window. The rows all have the same
/// height, so the rows above and below are spacers of the same height and
/// the page keeps its size and scroll range. A Blitz.gg table has about 250
/// rows; building every one made each hover, scroll step and state change
/// rebuild the whole table.
///
/// It remembers the body's top in the page's scroll content, as measured in
/// the last frame. That does not change when the page scrolls, so a render
/// finds the body's place on screen from the current scroll offset. The
/// body's prepaint measures it again and asks for one more frame when the
/// built rows do not cover the window (after a layout change above the
/// table).
#[derive(Debug, Default, Clone)]
struct RowWindow(Rc<Cell<Option<Pixels>>>);

/// Top of the page's scrolled content in window coordinates.
fn content_origin(scroll: &ScrollHandle) -> Pixels {
    scroll.bounds().origin.y + scroll.offset().y
}

impl RowWindow {
    /// Rows to build for a table of `count` rows in a window `height` tall.
    fn range(&self, count: usize, scroll: &ScrollHandle, height: Pixels) -> Range<usize> {
        match self.0.get() {
            Some(top) => visible_rows(content_origin(scroll) + top, height, count, OVERSCAN_ROWS),
            // Before the first measurement: enough rows to fill the window.
            None => 0..count.min((f32::from(height) / ROW_PITCH).ceil() as usize + OVERSCAN_ROWS),
        }
    }

    /// The body: spacers around the `built` rows, and a canvas that measures
    /// the body each frame.
    fn body(
        &self,
        count: usize,
        scroll: ScrollHandle,
        built: Range<usize>,
        rows: impl IntoIterator<Item = impl IntoElement>,
    ) -> Div {
        let measured = self.0.clone();
        let (above, below) = (built.start, count - built.end);
        div()
            .relative()
            .flex()
            .flex_col()
            .when(above > 0, |d| {
                d.child(div().flex_none().h(px(above as f32 * ROW_PITCH)))
            })
            .children(rows)
            .when(below > 0, |d| {
                d.child(div().flex_none().h(px(below as f32 * ROW_PITCH)))
            })
            .child(
                canvas(
                    move |bounds, window, _| {
                        // The scroll container sets the handle's bounds and
                        // offset before its children prepaint.
                        let top = bounds.origin.y;
                        measured.set(Some(top - content_origin(&scroll)));
                        // Ask for another layout before a spacer enters the
                        // viewport, even after a large wheel step.
                        let first = if above == 0 {
                            -Pixels::MAX
                        } else {
                            top + px(above as f32 * ROW_PITCH)
                        };
                        let last = if below == 0 {
                            Pixels::MAX
                        } else {
                            top + px(built.end as f32 * ROW_PITCH)
                        };
                        window.limit_scroll_replay(first..last);
                        let height = window.viewport_size().height;
                        let needed = visible_rows(top, height, count, 0);
                        let covered = needed.is_empty()
                            || (needed.start >= built.start && needed.end <= built.end);
                        if !covered {
                            window.request_animation_frame();
                        }
                    },
                    |_, _, _, _| (),
                )
                .absolute()
                .top_0()
                .left_0()
                .size_0(),
            )
    }
}

/// Rows of a body whose top is at `top` (window coordinates) that overlap
/// a window `height` tall, plus `extra` rows on each side.
fn visible_rows(top: Pixels, height: Pixels, count: usize, extra: usize) -> Range<usize> {
    let top = f32::from(top);
    let first = (-top / ROW_PITCH).floor() as i64 - extra as i64;
    let last = ((f32::from(height) - top) / ROW_PITCH).ceil() as i64 + extra as i64;
    let clamp = |v: i64| v.clamp(0, count as i64) as usize;
    let (start, end) = (clamp(first), clamp(last));
    start..end.max(start)
}

/// Opens a champion's build for the tab's mode.
fn open(state: &Entity<AppState>, tab: StatsTab, id: i64, role: Option<Role>, cx: &mut App) {
    let mode = match tab {
        StatsTab::Mode(mode) => mode,
        StatsTab::Mastery | StatsTab::Synergies => GameMode::Ranked,
    };
    state.update(cx, |s, cx| {
        s.open_champion_on(id, role, ChampionTab::Build(mode), cx)
    });
}

impl Render for ChampionStatsPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tab = self.tab(cx);
        let query = self.query(tab, cx);
        let meta = common::request(&self.state, query, cx);
        let ready = common::ready(&meta);
        let patch = ready.and_then(|(s, _)| s.patch.clone());
        let patch_text = patch.as_deref().map(crate::format::display_patch);
        let rank = self.state.read(cx).meta_rank;

        let (mode, title, rest, description) =
            header_text(tab, rank.label(), patch_text.as_deref(), self.duo);
        let header = PageHeader::new(title)
            .title_rest(rest.trim_start().to_owned())
            .portrait(common::mode_tile(mode))
            .description(description)
            .updated(match ready {
                Some((_, at)) => common::updated_text(at),
                // Holds the line's place so the page does not jump.
                None => "Loading data...".to_owned(),
            });

        let tab_index = TABS.iter().position(|(t, _)| *t == tab).unwrap_or(0);
        let tabs_view = common::mode_tabs(
            "stats-tabs",
            &TABS.map(|(_, label)| (label, false)),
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
            roles: matches!(table, MetaTable::Ranked | MetaTable::Mastery),
            rank: table.has_rank(),
            region: table.has_region(),
            // The Synergies row has no patch label, as on Blitz.gg.
            patch: patch.clone().filter(|_| tab != StatsTab::Synergies),
        };
        let extra = (tab == StatsTab::Synergies).then(|| self.duo_controls(cx));
        let state_entity = self.state.clone();
        let filters = common::filter_row(self, &state_entity, parts, extra, cx);

        let columns = columns(tab);
        let body = match common::not_ready(&meta, query, &self.state, || table_skeleton(&columns)) {
            Some(body) => body,
            None => match ready {
                Some((stats, _)) => {
                    let lines = self.lines(tab, stats, cx);
                    if lines.is_empty() {
                        common::empty_card(empty_text(tab, stats, &self.filters.needle(cx)))
                    } else {
                        self.table(tab, &lines, window, cx).into_any_element()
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

fn empty_text(tab: StatsTab, stats: &MetaStats, needle: &str) -> String {
    if !needle.is_empty() || !stats.rows.is_empty() {
        return "No champion matches the filters.".to_owned();
    }
    match tab {
        StatsTab::Mode(GameMode::Urf) => {
            "URF is not in rotation, so there are no URF stats right now.".to_owned()
        }
        _ => "Blitz.gg has no stats for this table yet.".to_owned(),
    }
}

/// Mode (for the header tile), title, title rest and description.
fn header_text(
    tab: StatsTab,
    rank: &str,
    patch: Option<&str>,
    duo: (Role, Role),
) -> (GameMode, &'static str, String, String) {
    let on_patch = |p: Option<&str>| p.map(|p| format!("Patch {p}")).unwrap_or_default();
    let for_patch = patch.map(|p| format!(" for patch {p}")).unwrap_or_default();
    match tab {
        StatsTab::Mode(GameMode::Ranked) => (
            GameMode::Ranked,
            "LoL Meta Ranked Champion Stats",
            format!("for {rank} {}", on_patch(patch)),
            format!(
                "Win, ban, pick and lane win rates of every champion and role in {rank} ranked games{for_patch}."
            ),
        ),
        StatsTab::Mastery => (
            GameMode::Ranked,
            "LoL Mastery Stats",
            on_patch(patch),
            format!("Champions that gain the most win rate with mastery{for_patch}."),
        ),
        StatsTab::Synergies => (
            GameMode::Ranked,
            "LoL Meta Ranked Synergies Stats",
            format!(
                "{} + {} for {rank} {}",
                duo_role_name(duo.0),
                duo_role_name(duo.1),
                on_patch(patch)
            ),
            format!(
                "The strongest {} and {} duos in {rank} ranked games{for_patch}.",
                duo_role_name(duo.0),
                duo_role_name(duo.1)
            ),
        ),
        StatsTab::Mode(GameMode::Aram) => (
            GameMode::Aram,
            "LoL ARAM Champion Stats",
            on_patch(patch),
            format!("Win and play rates of every champion in ARAM{for_patch}."),
        ),
        StatsTab::Mode(GameMode::Urf) => (
            GameMode::Urf,
            "LoL URF Champion Stats",
            on_patch(patch),
            format!("Win and play rates of every champion in URF{for_patch}."),
        ),
        StatsTab::Mode(GameMode::Arena) => (
            GameMode::Arena,
            "LoL Arena Champion Stats",
            on_patch(patch),
            format!("Placements of every champion in Arena{for_patch}."),
        ),
        StatsTab::Mode(GameMode::Arena3v3) => (
            GameMode::Arena3v3,
            "LoL Arena 3v3 Stats",
            on_patch(patch),
            format!("Placements of champion trios in Arena 3v3{for_patch}."),
        ),
        StatsTab::Mode(mode) => (mode, "LoL Champion Stats", on_patch(patch), String::new()),
    }
}

fn duo_role_name(role: Role) -> &'static str {
    match role {
        Role::Top => "Top",
        Role::Jungle => "Jungle",
        Role::Middle => "Mid",
        Role::Bottom => "ADC",
        Role::Utility => "Support",
    }
}

// ---------------------------------------------------------------- rows

/// One table row in a common shape.
#[derive(Debug, Clone)]
struct Line {
    /// One champion, two for a duo, three for a trio.
    ids: Vec<i64>,
    /// Role per champion.
    roles: Vec<Option<Role>>,
    /// Name per champion.
    names: Vec<String>,
    /// Tier 1..5.
    tier: Option<u8>,
    /// Values by `Num::index`.
    nums: [f64; 8],
}

fn to_lines(rows: &MetaRows, state: &AppState) -> Vec<Line> {
    let name = |id| common::champion_name(state, id);
    match rows {
        MetaRows::Champions(rows) => rows
            .iter()
            .map(|r| Line {
                ids: vec![r.champion_id],
                roles: vec![common::app_role(r.role)],
                names: vec![name(r.champion_id)],
                tier: r.tier,
                nums: [
                    r.win_rate,
                    r.previous_win_rate.map_or(0., |p| r.win_rate - p),
                    r.ban_rate,
                    r.pick_rate,
                    r.lane_win_rate.unwrap_or(f64::NAN),
                    r.games as f64,
                    0.,
                    0.,
                ],
            })
            .collect(),
        MetaRows::Mastery(rows) => rows
            .iter()
            .map(|r| {
                let w = |i: usize| r.win_rates[i].unwrap_or(f64::NAN);
                Line {
                    ids: vec![r.champion_id],
                    roles: vec![common::app_role(r.role)],
                    names: vec![name(r.champion_id)],
                    tier: None,
                    nums: [
                        w(1),
                        w(2),
                        w(3),
                        w(4),
                        r.improvement().unwrap_or(0.),
                        w(0),
                        0.,
                        0.,
                    ],
                }
            })
            .collect(),
        MetaRows::Synergies(rows) => rows
            .iter()
            .map(|r| Line {
                ids: vec![r.champion_id, r.ally_id],
                roles: vec![common::app_role(r.role), common::app_role(r.ally_role)],
                names: vec![name(r.champion_id), name(r.ally_id)],
                tier: r.tier,
                nums: [r.win_rate, r.games as f64, 0., 0., 0., 0., 0., 0.],
            })
            .collect(),
        MetaRows::Arena(rows) => rows
            .iter()
            .map(|r| Line {
                ids: r.champion_ids.clone(),
                roles: vec![None; r.champion_ids.len()],
                names: r.champion_ids.iter().map(|&id| name(id)).collect(),
                tier: r.tier,
                nums: [
                    r.avg_placement,
                    r.top1,
                    r.top2,
                    r.top4,
                    r.pick_rate,
                    r.games as f64,
                    0.,
                    0.,
                ],
            })
            .collect(),
        MetaRows::Tiers(rows) => rows
            .iter()
            .map(|r| Line {
                ids: vec![r.champion_id],
                roles: vec![common::app_role(r.role)],
                names: vec![name(r.champion_id)],
                tier: r.tier,
                nums: [0.; 8],
            })
            .collect(),
    }
}

// ---------------------------------------------------------------- columns

/// How a numeric value is written.
#[derive(Debug, Clone, Copy)]
enum Fmt {
    /// "52.3%".
    Percent,
    /// "+1.5%".
    SignedPercent,
    /// "12,345".
    Count,
    /// "3.2".
    Decimal,
}

/// How a numeric value is colored.
#[derive(Debug, Clone, Copy)]
enum Tint {
    /// By win rate around 50%.
    WinRate,
    /// By position in the column, red to teal.
    Relative,
    /// By position in the column, reversed (lower is better).
    RelativeLow,
    /// Plain gray.
    Plain,
    /// Teal.
    Good,
}

#[derive(Debug, Clone, Copy)]
struct Num {
    index: usize,
    fmt: Fmt,
    tint: Tint,
    bar: Rgba,
    higher_better: bool,
}

#[derive(Debug, Clone, Copy)]
enum Kind {
    Rank,
    Roles,
    Champions,
    Tier,
    Num(Num),
    /// Patch win rate change from `nums[i]`.
    Change(usize),
    /// Mastery trend line.
    Trend,
}

/// A column: header label, horizontal position in the 1056px card and
/// content.
#[derive(Debug, Clone, Copy)]
struct Column {
    label: &'static str,
    /// Center of a centered column, or left edge of the champion column.
    x: f32,
    kind: Kind,
}

const fn col(label: &'static str, x: f32, kind: Kind) -> Column {
    Column { label, x, kind }
}

const fn num(index: usize, fmt: Fmt, tint: Tint, bar: Rgba) -> Kind {
    Kind::Num(Num {
        index,
        fmt,
        tint,
        bar,
        higher_better: true,
    })
}

/// Columns per tab, at the positions measured on the reference.
fn columns(tab: StatsTab) -> Vec<Column> {
    use Fmt::*;
    use Kind::*;
    use Tint::*;
    match tab {
        StatsTab::Mode(GameMode::Ranked) => vec![
            col("Rank", 34., Rank),
            col("Role", 101., Roles),
            col("Champion", 147., Champions),
            col("Tier", 384., Tier),
            col("Win Rate", 461., num(0, Percent, WinRate, theme::STAT_LIME)),
            col("Patch WR Change", 589., Change(1)),
            col("Ban Rate", 718., num(2, Percent, Plain, theme::BLUE)),
            col("Pick Rate", 815., num(3, Percent, Plain, theme::TURQ)),
            col("Lane WR", 912., num(4, Percent, WinRate, theme::YELLOW)),
            col("Matches", 1007., num(5, Count, Plain, theme::STAT_ORANGE)),
        ],
        StatsTab::Mastery => vec![
            col("Rank", 31., Rank),
            col("Role", 93., Roles),
            col("Champion", 137., Champions),
            col(
                "Mastery 5+",
                376.,
                num(0, Percent, WinRate, theme::STAT_LIME),
            ),
            col(
                "Mastery 20+",
                488.,
                num(1, Percent, WinRate, theme::STAT_PURPLE),
            ),
            col("Mastery 50+", 604., num(2, Percent, WinRate, theme::BLUE)),
            col("Mastery 100+", 723., num(3, Percent, WinRate, theme::TURQ)),
            col(
                "Improvement",
                846.,
                num(4, SignedPercent, Good, theme::YELLOW),
            ),
            col("Trend", 980., Trend),
        ],
        StatsTab::Synergies => vec![
            col("Rank", 47., Rank),
            col("Roles", 155., Roles),
            col("Champions", 230., Champions),
            col("Tier", 704., Tier),
            col(
                "Duo Win Rate",
                834.,
                num(0, Percent, WinRate, theme::STAT_LIME),
            ),
            col("Matches", 989., num(1, Count, Plain, theme::BLUE)),
        ],
        StatsTab::Mode(GameMode::Aram | GameMode::Urf) => vec![
            col("Rank", 57., Rank),
            col("Champion", 128., Champions),
            col("Tier", 507., Tier),
            col("Win Rate", 639., num(0, Percent, WinRate, theme::STAT_LIME)),
            col(
                "Play Rate",
                806.,
                num(3, Percent, Plain, theme::STAT_PURPLE),
            ),
            col("Matches", 974., num(5, Count, Plain, theme::BLUE)),
        ],
        StatsTab::Mode(GameMode::Arena) => vec![
            col("Rank", 39., Rank),
            col("Champion", 93., Champions),
            col("Tier", 352., Tier),
            col("Avg. Placement", 473., low(0, Decimal, theme::STAT_LIME)),
            col(
                "1st Place",
                618.,
                num(1, Percent, Relative, theme::STAT_PURPLE),
            ),
            col("Top 4", 732., num(3, Percent, Relative, theme::BLUE)),
            col("Pick Rate", 845., num(4, Percent, Plain, theme::TURQ)),
            col("Appearances", 979., num(5, Count, Plain, theme::YELLOW)),
        ],
        StatsTab::Mode(_) => vec![
            col("Rank", 42., Rank),
            col("Champions", 97., Champions),
            col("Tier", 322., Tier),
            col("Avg. Placement", 449., low(0, Decimal, theme::STAT_LIME)),
            col(
                "1st Place",
                602.,
                num(1, Percent, Relative, theme::STAT_PURPLE),
            ),
            col("Top 2", 722., num(2, Percent, Relative, theme::BLUE)),
            col("Top 4", 838., num(3, Percent, Relative, theme::TURQ)),
            col("Appearances", 975., num(5, Count, Plain, theme::YELLOW)),
        ],
    }
}

/// A numeric column where lower is better (average placement).
const fn low(index: usize, fmt: Fmt, bar: Rgba) -> Kind {
    Kind::Num(Num {
        index,
        fmt,
        tint: Tint::RelativeLow,
        bar,
        higher_better: false,
    })
}

fn sortable(kind: &Kind) -> bool {
    matches!(kind, Kind::Tier | Kind::Num(_) | Kind::Change(_))
}

/// Tier when the table has one, else the first numeric column that is not
/// a plain mastery level (Improvement), else the first numeric one.
fn default_sort(columns: &[Column]) -> usize {
    columns
        .iter()
        .position(|c| matches!(c.kind, Kind::Tier))
        .or_else(|| {
            columns
                .iter()
                .position(|c| matches!(c.kind, Kind::Num(n) if matches!(n.fmt, Fmt::SignedPercent)))
        })
        .or_else(|| columns.iter().position(|c| sortable(&c.kind)))
        .unwrap_or(0)
}

/// A sort key where larger is better; missing values sort last.
fn sort_key(kind: &Kind, l: &Line) -> f64 {
    let v = match kind {
        // A lower tier number is better.
        Kind::Tier => -f64::from(l.tier.unwrap_or(6)),
        Kind::Num(n) if !n.higher_better => -l.nums[n.index],
        Kind::Num(n) => l.nums[n.index],
        Kind::Change(i) => l.nums[*i],
        _ => 0.,
    };
    if v.is_nan() { f64::MIN } else { v }
}

/// Sorts by `columns[column]`, best first (or worst first). Ties break on
/// the table's first numeric column (win rate or placement).
fn sort_lines(lines: &mut [Line], columns: &[Column], column: usize, best_first: bool) {
    let Some(main) = columns.get(column) else {
        return;
    };
    let tiebreak = columns
        .iter()
        .find(|c| matches!(c.kind, Kind::Num(_)))
        .map_or(Kind::Rank, |c| c.kind);
    lines.sort_by(|a, b| {
        let order = sort_key(&main.kind, b)
            .total_cmp(&sort_key(&main.kind, a))
            .then(sort_key(&tiebreak, b).total_cmp(&sort_key(&tiebreak, a)));
        if best_first { order } else { order.reverse() }
    });
}

// ---------------------------------------------------------------- drawing

/// Places `cells` in a row at the columns' positions.
fn place_cells<E: ParentElement + Styled>(row: E, columns: &[Column], cells: Vec<AnyElement>) -> E {
    let row = row.relative();
    let mut out = Vec::new();
    for (i, (column, cell)) in columns.iter().zip(cells).enumerate() {
        let slot = div().absolute().top_0().bottom_0().flex().items_center();
        let slot = match column.kind {
            Kind::Champions => {
                let right = columns.get(i + 1).map_or(1056., |next| next.x - 70.);
                slot.left(px(column.x)).w(px((right - column.x).max(60.)))
            }
            _ => slot.left(px(column.x - 70.)).w(px(140.)).justify_center(),
        };
        out.push(slot.child(cell));
    }
    row.children(out)
}

/// Called with the column index when a header is clicked.
type SortHandler = Rc<dyn Fn(usize, &mut Window, &mut App)>;

fn header_row(columns: &[Column], sorted: (usize, bool), on_sort: SortHandler) -> AnyElement {
    let cells = columns
        .iter()
        .enumerate()
        .map(|(i, column)| {
            let active = sorted.0 == i;
            let label = div()
                .text_size(theme::CAPTION)
                .font_weight(theme::SEMIBOLD)
                .text_color(if active {
                    theme::TEXT
                } else {
                    theme::STATS_LABEL
                })
                .whitespace_nowrap()
                .child(column.label.to_uppercase());
            let caret = active.then(|| {
                icon(icons::CARET_DOWN, px(16.), theme::TEXT).when(!sorted.1, |s| {
                    s.with_transformation(Transformation::rotate(radians(std::f32::consts::PI)))
                })
            });
            let content = div()
                .id(("stats-sort", i))
                .flex()
                .items_center()
                .gap(px(2.))
                .child(label)
                .children(caret);
            if sortable(&column.kind) {
                let on_sort = on_sort.clone();
                content
                    .cursor_pointer()
                    .on_click(move |_, window, cx| on_sort(i, window, cx))
                    .into_any_element()
            } else {
                content.into_any_element()
            }
        })
        .collect();
    place_cells(div().h(px(HEADER_HEIGHT)), columns, cells).into_any_element()
}

fn cell(
    column: &Column,
    line: &Line,
    index: usize,
    range: (f64, f64),
    state: &AppState,
) -> AnyElement {
    match column.kind {
        Kind::Rank => tabular(div())
            .text_size(theme::BODY)
            .font_weight(theme::MEDIUM)
            .text_color(theme::STATS_LABEL)
            .child((index + 1).to_string())
            .into_any_element(),
        Kind::Roles => div()
            .flex()
            .gap(px(6.))
            .children(
                line.roles
                    .iter()
                    .flatten()
                    .map(|&r| role_icon(Some(r), px(26.), theme::SHADE0)),
            )
            .into_any_element(),
        Kind::Champions => champions_cell(line, state),
        Kind::Tier => tier_shield(common::grade(line.tier), 18.).into_any_element(),
        Kind::Num(n) => {
            let v = line.nums[n.index];
            if v.is_nan() {
                return div()
                    .text_size(theme::BODY)
                    .text_color(theme::TEXT_HINT)
                    .child("--")
                    .into_any_element();
            }
            let f = fraction(v, range.0, range.1);
            let text = match n.fmt {
                Fmt::Percent => format_percent(v),
                Fmt::SignedPercent => format!("{:+.1}%", v * 100.),
                Fmt::Count => format_count(v.max(0.) as u64),
                Fmt::Decimal => format!("{v:.1}"),
            };
            let color = match n.tint {
                Tint::WinRate => theme::win_rate_color(v),
                Tint::Relative => relative_color(f),
                Tint::RelativeLow => relative_color(1. - f),
                Tint::Plain => theme::STATS_LABEL,
                Tint::Good => theme::WIN,
            };
            let bar = if n.higher_better { f } else { 1. - f };
            tabular(div())
                .child(bar_value(text, color, bar, n.bar))
                .into_any_element()
        }
        Kind::Change(i) => change_cell(line.nums[i], fraction(line.nums[i], range.0, range.1)),
        Kind::Trend => trend_cell(line),
    }
}

/// Red for the bottom of a column, light gray in the middle, teal on top.
fn relative_color(f: f32) -> Rgba {
    theme::win_rate_color(0.45 + f as f64 * 0.11)
}

/// "^ +1.5%" in green for a clear gain, "v -1.5%" in red for a clear loss,
/// plain gray otherwise; a purple micro bar under it.
fn change_cell(delta: f64, f: f32) -> AnyElement {
    let clear = delta.abs() >= CLEAR_CHANGE;
    let color = match (clear, delta > 0.) {
        (true, true) => theme::STAT_GAIN,
        (true, false) => theme::LOSS,
        _ => theme::STAT_FLAT,
    };
    let arrow = clear.then(|| {
        icon(icons::CHEVRON_UP, px(14.), color).when(delta < 0., |s| {
            s.with_transformation(Transformation::rotate(radians(std::f32::consts::PI)))
        })
    });
    div()
        .flex()
        .flex_col()
        .items_center()
        .gap(px(6.))
        .child(
            tabular(div())
                .flex()
                .items_center()
                .gap(px(8.))
                .text_size(theme::BODY)
                .font_weight(theme::SEMIBOLD)
                .text_color(color)
                .children(arrow)
                .child(format!("{:+.1}%", delta * 100.)),
        )
        .child(common::dash_bar(f, theme::STAT_PURPLE))
        .into_any_element()
}

/// Portraits and the name ("Xayah & Rakan"); trios show portraits only.
fn champions_cell(line: &Line, state: &AppState) -> AnyElement {
    let trio = line.ids.len() > 2;
    let portraits = div().flex().gap(px(8.)).children(
        line.ids
            .iter()
            .zip(&line.names)
            .map(|(&id, name)| champion_icon(state.champion_image(id), name, px(32.))),
    );
    div()
        .flex()
        .items_center()
        .gap(px(10.))
        .min_w_0()
        .child(portraits)
        .when(!trio, |d| {
            d.child(
                div()
                    .text_size(theme::BODY)
                    .font_weight(theme::SEMIBOLD)
                    .text_color(theme::TEXT)
                    .whitespace_nowrap()
                    .overflow_hidden()
                    .child(line.names.join(" & ")),
            )
        })
        .into_any_element()
}

/// Win rate by mastery level as a small area chart, with a dashed line at
/// 50%.
fn trend_cell(line: &Line) -> AnyElement {
    let values: Vec<f64> = [5, 0, 1, 2, 3]
        .iter()
        .map(|&i| line.nums[i])
        .filter(|v| !v.is_nan())
        .collect();
    let (lo, hi) = range(values.iter().copied());
    let (lo, hi) = (lo - 0.005, hi.max(lo + 0.02));
    div()
        .w(px(124.))
        .h(px(24.))
        .child(
            canvas(
                move |_, _, _| (),
                move |bounds, _, window, _| {
                    if values.len() < 2 {
                        return;
                    }
                    let w = f32::from(bounds.size.width);
                    let h = f32::from(bounds.size.height);
                    let at = |i: usize, v: f64| {
                        let x = w * i as f32 / (values.len() - 1) as f32;
                        let y = h * (1. - ((v - lo) / (hi - lo)) as f32);
                        bounds.origin + point(px(x), px(y))
                    };
                    let mut area = PathBuilder::fill();
                    area.move_to(bounds.origin + point(px(0.), px(h)));
                    for (i, &v) in values.iter().enumerate() {
                        area.line_to(at(i, v));
                    }
                    area.line_to(bounds.origin + point(px(w), px(h)));
                    area.close();
                    if let Ok(path) = area.build() {
                        window.paint_path(path, theme::alpha(theme::WIN, 0.18));
                    }
                    if (lo..=hi).contains(&0.5) {
                        let y = h * (1. - ((0.5 - lo) / (hi - lo)) as f32);
                        let mut half = PathBuilder::stroke(px(1.)).dash_array(&[px(4.), px(3.)]);
                        half.move_to(bounds.origin + point(px(0.), px(y)));
                        half.line_to(bounds.origin + point(px(w), px(y)));
                        if let Ok(path) = half.build() {
                            window.paint_path(path, theme::alpha(theme::SHADE2, 0.6));
                        }
                    }
                    let mut line = PathBuilder::stroke(px(1.5));
                    line.move_to(at(0, values[0]));
                    for (i, &v) in values.iter().enumerate().skip(1) {
                        line.line_to(at(i, v));
                    }
                    if let Ok(path) = line.build() {
                        window.paint_path(path, theme::WIN);
                    }
                },
            )
            .size_full(),
        )
        .into_any_element()
}

/// Rows of gray blocks at the table's final sizes.
fn table_skeleton(columns: &[Column]) -> Div {
    let rows = (0..12).map(|i| {
        let cells = columns
            .iter()
            .map(|c| match c.kind {
                Kind::Champions => div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .child(common::bone(32., 32.))
                    .child(common::bone(90., 13.))
                    .into_any_element(),
                Kind::Rank => common::bone(14., 13.).into_any_element(),
                Kind::Roles | Kind::Tier => common::bone(20., 20.).into_any_element(),
                _ => common::bone(46., 13.).into_any_element(),
            })
            .collect();
        place_cells(
            div()
                .h(px(ROW_HEIGHT + 1.))
                .bg(if i % 2 == 0 {
                    theme::STATS_CARD
                } else {
                    theme::STATS_ROW_ALT
                })
                .border_t_1()
                .border_color(theme::STATS_BORDER),
            columns,
            cells,
        )
    });
    let header = place_cells(
        div().h(px(HEADER_HEIGHT)),
        columns,
        columns
            .iter()
            .map(|_| common::bone(48., 10.).into_any_element())
            .collect(),
    );
    card_box().child(header).children(rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn visible_rows_cover_the_window() {
        let rows = |top: f32, extra| visible_rows(px(top), px(1000.), 250, extra);
        // Body starts 300px down: rows 0..15 reach the bottom of the window.
        assert_eq!(rows(300., 0), 0..15);
        assert_eq!(rows(300., 10), 0..25);
        // Scrolled 2000px into the body: rows 42..64 are on screen.
        assert_eq!(rows(-2000., 0), 42..64);
        assert_eq!(rows(-2000., 10), 32..74);
        // Just below the window: only the overscan. Far above it: nothing.
        assert_eq!(rows(1200., 0), 0..0);
        assert_eq!(rows(1200., 10), 0..6);
        assert_eq!(rows(-20_000., 0), 250..250);
        assert_eq!(rows(-20_000., 10), 250..250);
    }

    fn line(tier: u8, win_rate: f64) -> Line {
        Line {
            ids: vec![1],
            roles: vec![Some(Role::Middle)],
            names: vec!["A".to_owned()],
            tier: Some(tier),
            nums: [win_rate, 0., 0., 0., 0., 100., 0., 0.],
        }
    }

    #[test]
    fn default_sort_is_tier_then_win_rate() {
        let columns = columns(StatsTab::Mode(GameMode::Ranked));
        let c = default_sort(&columns);
        assert!(matches!(columns[c].kind, Kind::Tier));
        let mut lines = vec![line(2, 0.55), line(1, 0.51), line(1, 0.53)];
        sort_lines(&mut lines, &columns, c, true);
        let order: Vec<_> = lines.iter().map(|l| (l.tier, l.nums[0])).collect();
        assert_eq!(
            order,
            vec![(Some(1), 0.53), (Some(1), 0.51), (Some(2), 0.55)]
        );
        sort_lines(&mut lines, &columns, c, false);
        assert_eq!(lines[0].tier, Some(2));
    }

    #[test]
    fn mastery_sorts_by_improvement() {
        let columns = columns(StatsTab::Mastery);
        let c = default_sort(&columns);
        assert_eq!(columns[c].label, "Improvement");
    }

    #[test]
    fn lower_placement_is_better() {
        let columns = columns(StatsTab::Mode(GameMode::Arena));
        let placement = columns
            .iter()
            .position(|c| c.label == "Avg. Placement")
            .unwrap();
        let mut lines = vec![line(1, 3.4), line(1, 3.1)];
        sort_lines(&mut lines, &columns, placement, true);
        assert_eq!(lines[0].nums[0], 3.1);
        // Tier ties also break on placement.
        let mut lines = vec![line(1, 3.4), line(1, 3.1), line(2, 2.0)];
        sort_lines(&mut lines, &columns, default_sort(&columns), true);
        assert_eq!(lines[0].nums[0], 3.1);
        assert_eq!(lines[2].tier, Some(2));
    }
}
