//! Champions: the tier list and the champion build page
//! (docs/UI_REFERENCE.md "Tier list", "Champion build page" and
//! "Matchups").
//!
//! - Tier list: page header, a queue tab row, a filter row (name search,
//!   role group with "All", patch) and one row per tier: a 127px badge
//!   column in the tier color and a grid of champion cells (portrait with
//!   role glyph, name, win rate). "All" merges the five role lists, so a
//!   champion can appear once per role. Enter in the search box opens the
//!   first cell.
//! - The page requests all five roles' tier lists itself: on first show,
//!   when the patch changes, every [`RELOAD_EVERY_MATCHES`] matches the
//!   crawler stores, when a crawl ends, and on "Refresh".
//! - Clicking a cell calls `AppState::open_champion`, which loads a
//!   `ChampionBuildView`. The build page replaces the tier list until the
//!   header's back button: page header (portrait with tier badge), tabs
//!   (Build, Counters, Abilities), a filter row (role group, the Blitz.gg
//!   build rank pool, patch) and the tab's content:
//!   - Build: the stat strip and the build card, with the build variants
//!     in the card's list column (sortable by Best, Win Rate, Common).
//!   - Counters: a summary sentence and the "strong against" and "weak
//!     against" tables. Blitz.gg gives champion lists only; local
//!     statistics add win rate, percentage points and games.
//!   - Abilities: passive and Q/W/E/R from Data Dragon.
//! - Without statistics, both views explain how to get them (Riot API key
//!   and crawler in Settings) and show the crawler's progress.

use gpui::{
    AnchoredPositionMode, AnyElement, App, Context, Div, Entity, IntoElement, MouseButton, Render,
    Rgba, SharedString, Subscription, Window, anchored, deferred, div, linear_color_stop,
    linear_gradient, point, prelude::*, px, relative,
};
use rl_engine::builds::blitz_grade;
use rl_engine::ddragon::ImageKind;
use rl_engine::settings::BlitzBuildTier;
use rl_engine::stats::{CrawlProgress, CrawlState, Matchup, Role, Skill, TierEntry, TierGrade};
use rl_engine::{BuildOrigin, BuildSource, ChampionBuildView, Command, SourcedBuild};

use crate::assets::icons;
use crate::components::{
    ButtonStyle, PageHeader, SegmentStyle, TableColumn, TextInput, TextInputEvent, button, card,
    champion_icon, dashed_bar, empty_state, icon, icon_button, item_icon, rank_emblem, role_icon,
    role_name, role_segmented, section_header, segmented, skeleton, stat_cell, stat_strip,
    stat_value, tab_bar, table_header, table_row, tabular, tier_badge, tooltip, truncate_chars,
};
use crate::format::{format_count, format_percent};
use crate::state::AppState;
use crate::theme;
use crate::views::Page;
use crate::views::build_widget::{
    self, build_list, build_list_row, build_source, key_color, strip_html,
};

/// Reload the tier lists after the crawler stored this many more matches.
const RELOAD_EVERY_MATCHES: usize = 250;
/// Local matchups with fewer games are left out of the counters tables.
const MIN_MATCHUP_GAMES: u32 = 5;
/// Rows in each counters table.
const MATCHUPS_SHOWN: usize = 10;
/// Champions named per side in the counters summary sentence.
const SUMMARY_SHOWN: usize = 3;

/// Gap between the blocks of a page (header, tabs, filters, content).
const BLOCK_GAP: f32 = 20.;
/// Width of a tier row's badge column.
const TIER_BADGE_COLUMN: f32 = 127.;
/// Width of a tier grid cell; with the 6px gap the column pitch is 151px.
const TIER_CELL_WIDTH: f32 = 145.;
/// Longest champion name a tier cell shows before "…".
const TIER_NAME_CHARS: usize = 9;

/// Role filter of the tier list; `None` is "All".
const TIER_ROLES: [Option<Role>; 6] = [
    None,
    Some(Role::Top),
    Some(Role::Jungle),
    Some(Role::Middle),
    Some(Role::Bottom),
    Some(Role::Utility),
];
/// Role group of the build page.
const BUILD_ROLES: [Option<Role>; 5] = [
    Some(Role::Top),
    Some(Role::Jungle),
    Some(Role::Middle),
    Some(Role::Bottom),
    Some(Role::Utility),
];
/// Tiers in display order.
const TIERS: [TierGrade; 6] = [
    TierGrade::SPlus,
    TierGrade::S,
    TierGrade::A,
    TierGrade::B,
    TierGrade::C,
    TierGrade::D,
];

/// Tabs of the build page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DetailTab {
    Build,
    Counters,
    Abilities,
}

impl DetailTab {
    const ALL: [DetailTab; 3] = [DetailTab::Build, DetailTab::Counters, DetailTab::Abilities];

    fn label(self) -> &'static str {
        match self {
            DetailTab::Build => "Build",
            DetailTab::Counters => "Counters",
            DetailTab::Abilities => "Abilities",
        }
    }
}

/// Order of the build list: Best (Blitz.gg's order), Win Rate, Common.
const VARIANT_SORTS: [&str; 3] = ["Best", "Win Rate", "Common"];

/// One tier list cell: a champion in a role.
#[derive(Debug, Clone)]
struct Row {
    role: Role,
    entry: TierEntry,
    name: String,
}

/// A champion key and the requested role (`None`: most played).
type Selection = (i64, Option<Role>);

/// When the tier lists were last requested: patch, crawler match bucket,
/// whether the crawl had ended, the build source and the Blitz.gg URL.
type ReloadKey = (Option<String>, usize, bool, BuildSource, String);

/// The Champions page.
pub struct ChampionsPage {
    state: Entity<AppState>,
    _observe: Subscription,
    search: Entity<TextInput>,
    _search_events: Subscription,
    /// Tier list role filter; `None` is "All".
    role: Option<Role>,
    /// The selection whose build page the user closed. The page shows
    /// whenever `state.champion.selected` differs from this.
    closed: Option<Selection>,
    /// `state.champion.selected` and `loading` as last observed, to notice
    /// new requests (including those sent from other pages).
    last_request: (Option<Selection>, bool),
    /// Inputs of the last tier list request, `None` to request again.
    requested: Option<ReloadKey>,
    /// Selected Blitz.gg build variant (index into `view.variants`).
    variant: usize,
    /// Build list order, an index into [`VARIANT_SORTS`].
    variant_sort: usize,
    /// Build page tab.
    tab: DetailTab,
    /// Whether the build rank menu is open.
    rank_menu_open: bool,
}

impl ChampionsPage {
    /// Creates the page. Called once by `Pages::new`.
    pub fn new(state: Entity<AppState>, cx: &mut Context<Self>) -> Self {
        let _observe = cx.observe(&state, |page, state, cx| {
            let champion = &state.read(cx).champion;
            let request = (champion.selected, champion.loading);
            // A new request, from this page or another one, reopens the
            // build page. Closing it while loading keeps it closed.
            if request.1 && request != page.last_request {
                page.closed = None;
                page.variant = 0;
            }
            page.last_request = request;
            cx.notify();
        });
        let search = cx.new(|cx| TextInput::new("Search champions", cx));
        let _search_events = cx.subscribe(&search, |page, _, event, cx| match event {
            TextInputEvent::Changed => cx.notify(),
            TextInputEvent::Submitted => page.open_first_match(cx),
        });
        Self {
            state,
            _observe,
            search,
            _search_events,
            role: None,
            closed: None,
            last_request: (None, false),
            requested: None,
            variant: 0,
            variant_sort: 0,
            tab: DetailTab::Build,
            rank_menu_open: false,
        }
    }

    /// Requests every role's tier list when the reload key changed.
    fn ensure_tier_lists(&mut self, cx: &mut Context<Self>) {
        let key = reload_key(self.state.read(cx));
        if self.requested.as_ref() == Some(&key) {
            return;
        }
        self.requested = Some(key);
        let state = self.state.clone();
        // Not inside render: updating the state notifies observers.
        cx.defer(move |cx| {
            state.update(cx, |state, cx| {
                for role in Role::ALL {
                    state.load_tier_list(role, cx);
                }
            })
        });
    }

    /// Opens a champion's build page on the Build tab.
    fn open(&mut self, champion_id: i64, role: Option<Role>, cx: &mut Context<Self>) {
        self.closed = None;
        self.tab = DetailTab::Build;
        self.state
            .update(cx, |state, cx| state.open_champion(champion_id, role, cx));
    }

    /// Shows the open champion in another role, keeping the tab.
    fn switch_role(&mut self, champion_id: i64, role: Role, cx: &mut Context<Self>) {
        self.closed = None;
        self.state.update(cx, |state, cx| {
            state.open_champion(champion_id, Some(role), cx)
        });
    }

    fn open_first_match(&mut self, cx: &mut Context<Self>) {
        let query = self.search.read(cx).text().to_owned();
        let first = tier_rows(self.state.read(cx), self.role, &query)
            .into_iter()
            .next();
        if let Some(row) = first {
            self.open(row.entry.stats.champion_id, Some(row.role), cx);
        }
    }

    fn close_detail(&mut self, cx: &mut Context<Self>) {
        self.closed = self.state.read(cx).champion.selected;
        cx.notify();
    }

    /// Sets the Blitz.gg build pool and reloads the open champion with it.
    fn set_build_tier(&mut self, tier: BlitzBuildTier, cx: &mut Context<Self>) {
        self.rank_menu_open = false;
        self.state.update(cx, |state, cx| {
            if state.settings.blitz_build_tier == tier {
                return;
            }
            state.update_settings(|s| s.blitz_build_tier = tier, cx);
            if let Some((id, role)) = state.champion.selected {
                state.open_champion(id, role, cx);
            }
        });
        cx.notify();
    }

    /// A callback for shared components that report an index.
    fn index_handler(
        cx: &Context<Self>,
        f: impl Fn(&mut Self, usize, &mut Context<Self>) + 'static,
    ) -> impl Fn(usize, &mut Window, &mut App) + 'static {
        let page = cx.weak_entity();
        move |i, _, cx| {
            page.update(cx, |page, cx| f(page, i, cx)).ok();
        }
    }

    // ------------------------------------------------------------ tier list

    fn render_tier_list(&self, cx: &Context<Self>) -> Div {
        let state = self.state.read(cx);
        let query = self.search.read(cx).text().to_owned();
        let rows = tier_rows(state, self.role, &query);
        let loading = match self.role {
            Some(role) => state.tier_lists_loading.contains(&role),
            None => !state.tier_lists_loading.is_empty(),
        };
        let patch = state.tier_lists.values().find_map(|l| l.patch.clone());
        let blitz_lists = state
            .tier_lists
            .values()
            .any(|l| l.source == BuildOrigin::Blitz);
        let note = state.tier_lists.values().find_map(|l| l.note.clone());

        let title = match &patch {
            Some(patch) => format!("Tier List, Patch {patch}"),
            None => "Tier List".to_owned(),
        };
        let rest = if blitz_lists {
            "for Emerald+"
        } else {
            "from your crawled games"
        };
        let mut status = Vec::new();
        if blitz_lists {
            status.push("Ranked solo statistics from Blitz.gg".to_owned());
        } else if patch.is_some() {
            status.push("Ranked solo statistics computed by Riftlight".to_owned());
        }
        if let Some(progress) = state.crawler.as_ref().filter(|p| crawl_running(p)) {
            status.push(crawl_summary(progress));
        }
        let header = PageHeader::new(title)
            .title_rest(rest)
            .breadcrumb("Champions / Tier List")
            .portrait(tier_list_mark())
            .description(
                "Champions ranked by tier in each role. Open a champion for its build, \
                 counters and abilities.",
            )
            .when(!status.is_empty(), |h| h.updated(status.join(". ")));

        let page = cx.weak_entity();
        let filters = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(theme::SPACE_2)
            .child(div().w(px(200.)).child(self.search.clone()))
            .child(role_segmented(
                "champions-role",
                &TIER_ROLES,
                self.role,
                move |role, _, cx| {
                    page.update(cx, |page, cx| {
                        page.role = role;
                        cx.notify();
                    })
                    .ok();
                },
            ))
            .when_some(patch, |d, patch| d.child(patch_label(&patch)))
            .child(div().flex_1())
            .child(
                button("champions-refresh", "Refresh", ButtonStyle::Ghost).on_click(cx.listener(
                    |page, _, _, cx| {
                        page.requested = None;
                        cx.notify();
                    },
                )),
            );

        let body: AnyElement = if !has_stats(state) && all_loaded(state) {
            stats_help(state, "No statistics yet", cx).into_any_element()
        } else if rows.is_empty() && loading {
            tier_skeleton().into_any_element()
        } else if rows.is_empty() {
            let text = if query.trim().is_empty() {
                format!(
                    "No champion has enough games in {} yet.",
                    role_name(self.role)
                )
            } else {
                format!("No champion matches \"{}\".", query.trim())
            };
            card().child(empty_state(text)).into_any_element()
        } else {
            self.tier_rows_view(rows, cx).into_any_element()
        };

        div()
            .flex()
            .flex_col()
            .gap(px(BLOCK_GAP))
            .child(header)
            .child(tab_bar(
                "champions-queue",
                ["Ranked Solo Duo"],
                0,
                |_, _, _| {},
            ))
            .child(filters)
            .when_some(note, |d, note| d.child(note_text(note)))
            .child(body)
    }

    /// One row per tier that has champions, best tier first.
    fn tier_rows_view(&self, rows: Vec<Row>, cx: &Context<Self>) -> Div {
        let state = self.state.read(cx);
        let mut index = 0;
        div()
            .flex()
            .flex_col()
            .gap(theme::SPACE_3)
            .children(TIERS.into_iter().filter_map(|grade| {
                let cells: Vec<AnyElement> = rows
                    .iter()
                    .filter(|r| r.entry.tier == grade)
                    .map(|row| {
                        index += 1;
                        self.tier_cell(index, row, state, cx)
                    })
                    .collect();
                (!cells.is_empty()).then(|| tier_row(grade, cells))
            }))
    }

    /// A tier grid cell: portrait with tier border and role glyph, name and
    /// win rate. Opens the champion in the cell's role.
    fn tier_cell(
        &self,
        index: usize,
        row: &Row,
        state: &AppState,
        cx: &Context<Self>,
    ) -> AnyElement {
        let champion_id = row.entry.stats.champion_id;
        let role = row.role;
        let color = theme::tier_color(row.entry.tier);
        let win_rate = row.entry.stats.win_rate;
        let portrait = div()
            .relative()
            .flex_none()
            .size(px(48.))
            .rounded(theme::RADIUS_SMALL)
            .border_2()
            .border_color(color)
            .overflow_hidden()
            .child(champion_icon(
                state.champion_image(champion_id),
                &row.name,
                px(44.),
            ))
            .child(
                div()
                    .absolute()
                    .right_0()
                    .bottom_0()
                    .size(px(18.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_tl(px(4.))
                    .bg(theme::SHADE10)
                    .child(role_icon(Some(role), px(14.), theme::TEXT)),
            );
        div()
            .id(("champions-cell", index))
            .flex()
            .items_center()
            .gap(px(10.))
            .w(px(TIER_CELL_WIDTH))
            .p(px(6.))
            .rounded(theme::RADIUS_SMALL)
            .cursor_pointer()
            .hover(|s| s.bg(theme::alpha(theme::SHADE0, 0.06)))
            .tooltip(tooltip(format!("{} {}", row.name, role_name(Some(role)))))
            .on_click(cx.listener(move |page, _, _, cx| page.open(champion_id, Some(role), cx)))
            .child(portrait)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .min_w_0()
                    .child(
                        div()
                            .text_size(theme::BODY)
                            .font_weight(theme::SEMIBOLD)
                            .text_color(theme::TEXT)
                            .whitespace_nowrap()
                            .child(truncate_chars(&row.name, TIER_NAME_CHARS)),
                    )
                    .child(
                        tabular(div())
                            .text_size(theme::CAPTION)
                            .font_weight(theme::SEMIBOLD)
                            .text_color(if win_rate >= 0.5 {
                                theme::WIN
                            } else {
                                theme::LOSS
                            })
                            .child(format_percent(win_rate)),
                    ),
            )
            .into_any_element()
    }

    // ------------------------------------------------------------ build page

    fn render_detail(&self, champion_id: i64, cx: &Context<Self>) -> Div {
        let state = self.state.read(cx);
        let selected_role = state.champion.selected.and_then(|(_, role)| role);
        let view = loaded_view(state, champion_id);
        let role = view.and_then(|v| v.role).or(selected_role);
        let name = state
            .champion_name(champion_id)
            .map(str::to_owned)
            .unwrap_or_else(|| format!("Champion {champion_id}"));
        let summary = view
            .and_then(view_summary)
            .or_else(|| tier_summary(state, champion_id, role));
        let blitz = state.settings.build_source == BuildSource::Blitz;
        let patch = view
            .and_then(|v| v.patch.clone())
            .or_else(|| summary.as_ref().and_then(|s| s.patch.clone()));

        let tabs = tab_bar(
            "champions-detail-tab",
            DetailTab::ALL.map(DetailTab::label),
            DetailTab::ALL
                .iter()
                .position(|t| *t == self.tab)
                .unwrap_or(0),
            Self::index_handler(cx, |page, i, cx| {
                if let Some(&tab) = DetailTab::ALL.get(i) {
                    page.tab = tab;
                    cx.notify();
                }
            }),
        );

        let page = cx.weak_entity();
        let filters = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(theme::SPACE_2)
            .child(role_segmented(
                "champions-detail-role",
                &BUILD_ROLES,
                role,
                move |role, _, cx| {
                    if let Some(role) = role {
                        page.update(cx, |page, cx| page.switch_role(champion_id, role, cx))
                            .ok();
                    }
                },
            ))
            .when(blitz && self.tab == DetailTab::Build, |d| {
                d.child(self.rank_dropdown(cx))
            })
            .when_some(patch.clone(), |d, patch| d.child(patch_label(&patch)));

        let header =
            self.detail_header(champion_id, &name, role, summary.as_ref(), view, blitz, cx);
        let column = div()
            .flex()
            .flex_col()
            .gap(px(BLOCK_GAP))
            .child(header)
            .child(tabs)
            .child(filters);

        let Some(view) = view else {
            return column.child(detail_skeleton(self.tab));
        };
        match self.tab {
            DetailTab::Build => column
                .child(summary_strip(summary.as_ref()))
                .child(self.build_section(&name, role, view, patch.as_deref(), cx)),
            DetailTab::Counters => column.child(self.counters(&name, role, view, cx)),
            DetailTab::Abilities => column.child(abilities_card(view, state)),
        }
    }

    /// Page header: breadcrumb, portrait with tier badge, two-tone title,
    /// description, data source line, and a back button on the right.
    #[allow(clippy::too_many_arguments)]
    fn detail_header(
        &self,
        champion_id: i64,
        name: &str,
        role: Option<Role>,
        summary: Option<&Summary>,
        view: Option<&ChampionBuildView>,
        blitz: bool,
        cx: &Context<Self>,
    ) -> PageHeader {
        let state = self.state.read(cx);
        let role_text = role.map(|r| format!("{} ", role_name(Some(r))));
        let role_text = role_text.as_deref().unwrap_or("");
        let pool = state.settings.blitz_build_tier.label();
        let (crumb, rest, description) = match self.tab {
            DetailTab::Build => (
                format!("{role_text}Build"),
                format!("{role_text}build, runes and items")
                    + &summary
                        .and_then(|s| s.patch.as_deref())
                        .map(|p| format!(", patch {p}"))
                        .unwrap_or_default()
                    + &if blitz {
                        format!(" ({pool})")
                    } else {
                        String::new()
                    },
                format!(
                    "Runes, summoner spells, items and skill order for {name} {role_text}in \
                     ranked solo games."
                ),
            ),
            DetailTab::Counters => (
                format!("{role_text}Counters"),
                format!("{role_text}counters and matchups"),
                format!("Lane opponents {name} beats and the ones that beat {name}."),
            ),
            DetailTab::Abilities => (
                "Abilities".to_owned(),
                "abilities".to_owned(),
                format!("Passive and abilities of {name}."),
            ),
        };
        let source = view
            .and_then(|v| v.build.as_ref())
            .map(|b| b.label.clone())
            .filter(|l| !l.is_empty());
        PageHeader::new(name.to_owned())
            .title_rest(rest)
            .breadcrumb(format!("Champions / {name} {crumb}"))
            .portrait(header_portrait(
                state.champion_image(champion_id),
                name,
                summary.and_then(|s| s.grade),
            ))
            .description(description)
            .when_some(source, |h, source| h.updated(source))
            .action(
                icon_button("champions-back", icons::CHEVRON_LEFT, theme::CONTROL_HEIGHT)
                    .rounded_full()
                    .bg(theme::RAISED)
                    .tooltip(tooltip("Back to tier list"))
                    .on_click(cx.listener(|page, _, _, cx| page.close_detail(cx))),
            )
    }

    /// The rank pool of Blitz.gg builds (Platinum+ or Master+) as a
    /// dropdown with a two-entry menu.
    fn rank_dropdown(&self, cx: &Context<Self>) -> Div {
        let current = self.state.read(cx).settings.blitz_build_tier;
        let open = self.rank_menu_open;
        let trigger = crate::components::dropdown_button(
            "champions-rank",
            Some(rank_emblem(tier_emblem(current), px(20.)).into_any_element()),
            current.label(),
        )
        .min_w(px(144.))
        .tooltip(tooltip("Rank pool of the builds"))
        .on_click(cx.listener(|page, _, _, cx| {
            page.rank_menu_open = !page.rank_menu_open;
            cx.notify();
        }));
        let options = [BlitzBuildTier::Standard, BlitzBuildTier::Pro];
        let menu = div()
            .id("champions-rank-menu")
            .w(px(180.))
            .occlude()
            .p(theme::SPACE_1)
            .bg(theme::RAISED)
            .border_1()
            .border_color(theme::SHADE4)
            .rounded(theme::RADIUS_SMALL)
            .children(options.into_iter().enumerate().map(|(i, tier)| {
                let selected = tier == current;
                div()
                    .id(("champions-rank-option", i))
                    .flex()
                    .items_center()
                    .gap(theme::SPACE_2)
                    .h(px(32.))
                    .px(theme::SPACE_2)
                    .rounded(px(4.))
                    .text_size(theme::BODY)
                    .cursor_pointer()
                    .text_color(if selected {
                        theme::TEXT
                    } else {
                        theme::TEXT_SECONDARY
                    })
                    .when(selected, |d| d.bg(theme::HOVER))
                    .hover(|s| s.bg(theme::HOVER).text_color(theme::TEXT))
                    // Mouse down, not click: the outside handler closes the
                    // menu on the same mouse down.
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |page, _, _, cx| page.set_build_tier(tier, cx)),
                    )
                    .child(rank_emblem(tier_emblem(tier), px(20.)))
                    .child(tier.label())
            }));
        div().relative().child(trigger).when(open, |d| {
            d.on_mouse_down_out(cx.listener(|page, _, _, cx| {
                if page.rank_menu_open {
                    page.rank_menu_open = false;
                    cx.notify();
                }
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

    /// The build card with the variant list, or how to get a build.
    fn build_section(
        &self,
        name: &str,
        role: Option<Role>,
        view: &ChampionBuildView,
        patch: Option<&str>,
        cx: &Context<Self>,
    ) -> Div {
        let state = self.state.read(cx);
        // Blitz.gg variants go in the list; any other build is listed alone.
        let entries: Vec<(usize, &SourcedBuild)> = match &view.build {
            Some(b) if b.origin == BuildOrigin::Blitz && !view.variants.is_empty() => {
                view.variants.iter().enumerate().collect()
            }
            Some(b) => vec![(0, b)],
            None => Vec::new(),
        };
        let Some(&(_, first)) = entries.first() else {
            let title = if !has_stats(state) && view.blitz_stats.is_none() {
                "No statistics yet".to_owned()
            } else if let Some(role) = role {
                format!(
                    "Not enough games for {name} in {} yet",
                    role_name(Some(role))
                )
            } else {
                format!("Not enough games for {name} yet")
            };
            return div()
                .flex()
                .flex_col()
                .gap(theme::SPACE_3)
                .when_some(view.blitz_error.clone(), |d, e| {
                    d.child(note_text(format!("Blitz.gg is unavailable: {e}.")))
                })
                .child(stats_help(state, title, cx));
        };
        let shown = entries
            .iter()
            .find(|(i, _)| *i == self.variant)
            .map_or(first, |(_, b)| *b);

        let order = variant_order(&entries, self.variant_sort);
        let group = match first.origin {
            BuildOrigin::Blitz => format!("{} Builds", state.settings.blitz_build_tier.label()),
            BuildOrigin::Override => "Your Build".to_owned(),
            _ => "Riftlight Builds".to_owned(),
        };
        let mut rows: Vec<AnyElement> = vec![
            div()
                .p(theme::SPACE_1)
                .child(segmented(
                    "champions-variant-sort",
                    VARIANT_SORTS,
                    self.variant_sort,
                    SegmentStyle::Pill,
                    Self::index_handler(cx, |page, i, cx| {
                        page.variant_sort = i;
                        cx.notify();
                    }),
                ))
                .into_any_element(),
            div()
                .flex()
                .items_center()
                .gap(theme::SPACE_2)
                .px(theme::SPACE_2)
                .pt(theme::SPACE_2)
                .pb(theme::SPACE_1)
                .text_size(theme::BODY)
                .font_weight(theme::SEMIBOLD)
                .text_color(theme::WIN)
                .child(rank_emblem(
                    tier_emblem(state.settings.blitz_build_tier),
                    px(18.),
                ))
                .child(group)
                .into_any_element(),
        ];
        rows.extend(order.into_iter().map(|(i, sourced)| {
            let label = match sourced.origin {
                BuildOrigin::Override => "Your build".to_owned(),
                _ => sourced
                    .variant_name()
                    .unwrap_or_else(|| format!("Build {}", i + 1)),
            };
            build_list_row(
                ("champions-variant", i),
                label,
                &sourced.build,
                std::ptr::eq(sourced, shown),
                state,
            )
            .on_click(cx.listener(move |page, _, _, cx| {
                page.variant = i;
                cx.notify();
            }))
            .into_any_element()
        }));

        div()
            .flex()
            .flex_col()
            .gap(theme::SPACE_3)
            .when(shown.fallback.is_some(), |d| d.child(build_source(shown)))
            .child(
                card()
                    .relative()
                    .p(theme::SPACE_3)
                    .when_some(patch, |d, patch| {
                        d.child(
                            div()
                                .absolute()
                                .top(px(4.))
                                .right(theme::SPACE_3)
                                .text_size(theme::CAPTION)
                                .text_color(theme::TEXT_HINT)
                                .child(format!("Patch: {patch}")),
                        )
                    })
                    .child(build_widget::build_card_with_list(
                        "champions-build",
                        Some(build_list(None, rows).into_any_element()),
                        &shown.build,
                        &shown.late_items,
                        state,
                    )),
            )
    }

    /// Counters tab: summary sentence, then the strong and weak tables.
    fn counters(
        &self,
        name: &str,
        role: Option<Role>,
        view: &ChampionBuildView,
        cx: &Context<Self>,
    ) -> Div {
        let state = self.state.read(cx);
        let (strong, weak) = match &view.blitz_stats {
            Some(stats) => (
                blitz_counter_rows(&stats.strong_against),
                blitz_counter_rows(&stats.weak_against),
            ),
            None => {
                let base = view.aggregate.as_ref().map_or(0.5, |a| a.stats.win_rate);
                let (best, worst) =
                    split_matchups(&view.matchups, MIN_MATCHUP_GAMES, MATCHUPS_SHOWN);
                (
                    local_counter_rows(&best, base),
                    local_counter_rows(&worst, base),
                )
            }
        };
        if strong.is_empty() && weak.is_empty() {
            let text = if view.blitz_stats.is_none() && !view.matchups.is_empty() {
                format!(
                    "No lane opponent has {MIN_MATCHUP_GAMES} or more games against {name} yet."
                )
            } else {
                "No matchup data for this role yet.".to_owned()
            };
            return card().child(empty_state(text));
        }
        let ids = |rows: &[CounterRow]| -> Vec<i64> {
            rows.iter()
                .take(SUMMARY_SHOWN)
                .map(|r| r.champion_id)
                .collect()
        };
        let sentence = counters_sentence(name, &ids(&strong), &ids(&weak), state);
        let column = |title: String, part: &'static str, rows: &[CounterRow], strong: bool| {
            div()
                .flex_1()
                .min_w(px(360.))
                .flex()
                .flex_col()
                .gap(theme::SPACE_2)
                .child(
                    div()
                        .px(theme::SPACE_2)
                        .text_size(theme::SECTION)
                        .font_weight(theme::SEMIBOLD)
                        .text_color(theme::TEXT)
                        .child(title),
                )
                .child(self.counter_table(part, rows, strong, role, cx))
        };
        div()
            .flex()
            .flex_col()
            .gap(theme::SPACE_4)
            .child(
                card()
                    .min_h(px(62.))
                    .justify_center()
                    .py(theme::SPACE_3)
                    .child(sentence),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(theme::SPACE_4)
                    .child(column(
                        format!("{name} is strong against"),
                        "champions-strong",
                        &strong,
                        true,
                    ))
                    .child(column(
                        format!("{name} is weak against"),
                        "champions-weak",
                        &weak,
                        false,
                    )),
            )
    }

    /// A counters table. Rows open the opponent's build page in `role`.
    fn counter_table(
        &self,
        part: &'static str,
        rows: &[CounterRow],
        strong: bool,
        role: Option<Role>,
        cx: &Context<Self>,
    ) -> Div {
        let state = self.state.read(cx);
        let full = rows.iter().any(|r| r.win_rate.is_some());
        let mut columns = vec![
            TableColumn::flex("Champion"),
            TableColumn::fixed("Tier", px(60.)),
        ];
        if full {
            columns.push(TableColumn::fixed("PP", px(90.)));
            columns.push(TableColumn::fixed("Win Rate", px(90.)));
            columns.push(TableColumn::fixed("Games", px(80.)));
        }
        let color = if strong { theme::WIN } else { theme::LOSS };
        let max_pp = rows
            .iter()
            .filter_map(|r| r.pp)
            .map(f64::abs)
            .fold(0.0, f64::max);
        let header = table_header(
            format!("{part}-header"),
            &columns,
            full.then_some((2, strong)),
            None,
        );
        let body = rows.iter().enumerate().map(|(i, row)| {
            let id = row.champion_id;
            let name = state
                .champion_name(id)
                .map(str::to_owned)
                .unwrap_or_else(|| format!("Champion {id}"));
            let grade = role.and_then(|r| tier_entry(state, id, r)).map(|e| e.tier);
            let fraction = match (row.pp, max_pp > 0.0) {
                (Some(pp), true) => (pp.abs() / max_pp) as f32,
                _ => 0.0,
            };
            let mut cells = vec![
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .min_w_0()
                    .child(
                        div()
                            .flex_none()
                            .rounded(theme::RADIUS_SMALL)
                            .border_1()
                            .border_color(color)
                            .overflow_hidden()
                            .child(champion_icon(state.champion_image(id), &name, px(34.))),
                    )
                    .child(
                        div()
                            .text_size(theme::BODY)
                            .font_weight(theme::SEMIBOLD)
                            .text_color(theme::TEXT)
                            .whitespace_nowrap()
                            .child(truncate_chars(&name, 16)),
                    )
                    .into_any_element(),
                match grade {
                    Some(grade) => tier_badge(grade, px(20.)).into_any_element(),
                    None => hint_dash().into_any_element(),
                },
            ];
            if full {
                let pp = row
                    .pp
                    .map(|pp| format!("{:+.1} pp", pp * 100.))
                    .unwrap_or_else(|| "--".to_owned());
                let wr = row.win_rate.map(format_percent).unwrap_or_default();
                cells.push(value_with_bar(pp, color, fraction));
                cells.push(value_with_bar(wr, color, fraction));
                cells.push(
                    div()
                        .text_size(theme::BODY)
                        .text_color(theme::TEXT)
                        .child(
                            row.games
                                .map(|g| format_count(u64::from(g)))
                                .unwrap_or_default(),
                        )
                        .into_any_element(),
                );
            }
            table_row((part, i), &columns, cells)
                .cursor_pointer()
                .on_click(cx.listener(move |page, _, _, cx| page.open(id, role, cx)))
        });
        card()
            .p(px(0.))
            .gap(px(0.))
            .overflow_hidden()
            .child(header)
            .children(body)
    }
}

impl Render for ChampionsPage {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.ensure_tier_lists(cx);
        let content = match self.state.read(cx).champion.selected {
            Some(selection) if Some(selection) != self.closed => {
                self.render_detail(selection.0, cx)
            }
            _ => self.render_tier_list(cx),
        };
        div().flex().flex_col().child(content)
    }
}

// ---------------------------------------------------------------- data

/// Tier and rates shown in the build page header and stat strip.
#[derive(Debug, Clone, PartialEq)]
struct Summary {
    grade: Option<TierGrade>,
    win_rate: f64,
    pick_rate: f64,
    ban_rate: f64,
    games: u64,
    patch: Option<String>,
}

/// The summary from Blitz.gg stats, else from the local aggregate.
fn view_summary(view: &ChampionBuildView) -> Option<Summary> {
    if let Some(s) = &view.blitz_stats {
        return Some(Summary {
            grade: Some(blitz_grade(s.tier)),
            win_rate: s.win_rate,
            pick_rate: s.pick_rate,
            ban_rate: s.ban_rate,
            games: s.games,
            patch: Some(s.patch.clone()),
        });
    }
    let a = view.aggregate.as_ref()?;
    Some(Summary {
        grade: None,
        win_rate: a.stats.win_rate,
        pick_rate: a.stats.pick_rate,
        ban_rate: a.stats.ban_rate,
        games: u64::from(a.stats.games),
        patch: Some(a.patch.clone()),
    })
}

/// The summary from the tier list, while the build view is loading or when
/// it has no stats of its own.
fn tier_summary(state: &AppState, champion_id: i64, role: Option<Role>) -> Option<Summary> {
    let role = role?;
    let entry = tier_entry(state, champion_id, role)?;
    Some(Summary {
        grade: Some(entry.tier),
        win_rate: entry.stats.win_rate,
        pick_rate: entry.stats.pick_rate,
        ban_rate: entry.stats.ban_rate,
        games: u64::from(entry.stats.games),
        patch: state.tier_lists.get(&role).and_then(|l| l.patch.clone()),
    })
}

/// One row of a counters table. Blitz.gg gives only the champion.
#[derive(Debug, Clone, Copy, PartialEq)]
struct CounterRow {
    champion_id: i64,
    win_rate: Option<f64>,
    /// Win rate minus the champion's own, as a fraction (0.045 = 4.5 pp).
    pp: Option<f64>,
    games: Option<u32>,
}

fn blitz_counter_rows(ids: &[i64]) -> Vec<CounterRow> {
    ids.iter()
        .take(MATCHUPS_SHOWN)
        .map(|&champion_id| CounterRow {
            champion_id,
            win_rate: None,
            pp: None,
            games: None,
        })
        .collect()
}

/// Rows from local matchups; `base` is the champion's overall win rate.
fn local_counter_rows(matchups: &[Matchup], base: f64) -> Vec<CounterRow> {
    matchups
        .iter()
        .map(|m| CounterRow {
            champion_id: m.opponent_champion_id,
            win_rate: Some(m.win_rate),
            pp: Some(m.win_rate - base),
            games: Some(m.games),
        })
        .collect()
}

/// Build list entries in the order of `sort` (see [`VARIANT_SORTS`]):
/// Blitz.gg's order, win rate high to low, or games high to low.
fn variant_order<'a>(
    entries: &[(usize, &'a SourcedBuild)],
    sort: usize,
) -> Vec<(usize, &'a SourcedBuild)> {
    let mut order = entries.to_vec();
    match sort {
        1 => order.sort_by(|a, b| b.1.build.win_rate.total_cmp(&a.1.build.win_rate)),
        2 => order.sort_by_key(|e| std::cmp::Reverse(e.1.build.games)),
        _ => {}
    }
    order
}

fn reload_key(state: &AppState) -> ReloadKey {
    let (bucket, ended) = state.crawler.as_ref().map_or((0, false), |p| {
        (
            p.matches_ingested / RELOAD_EVERY_MATCHES,
            matches!(
                p.state,
                CrawlState::Finished | CrawlState::Cancelled | CrawlState::Failed
            ),
        )
    });
    let settings = &state.settings;
    (
        state.patch(),
        bucket,
        ended,
        settings.build_source,
        settings.blitz_url().to_owned(),
    )
}

/// The loaded build view of the selected champion, `None` while a request
/// is pending or when the last answer was for another champion or role.
fn loaded_view(state: &AppState, champion_id: i64) -> Option<&ChampionBuildView> {
    let champion = &state.champion;
    let (_, role) = champion.selected?;
    champion.build.as_deref().filter(|v| {
        !champion.loading && v.champion_id == champion_id && role.is_none_or(|r| v.role == Some(r))
    })
}

fn has_stats(state: &AppState) -> bool {
    state.tier_lists.values().any(|l| !l.entries.is_empty())
}

fn all_loaded(state: &AppState) -> bool {
    Role::ALL.iter().all(|r| state.tier_lists.contains_key(r))
}

fn tier_entry(state: &AppState, champion_id: i64, role: Role) -> Option<TierEntry> {
    state
        .tier_lists
        .get(&role)?
        .entries
        .iter()
        .find(|e| e.stats.champion_id == champion_id)
        .copied()
}

/// Cells for the tier list: the role's list (or every role's for "All"),
/// filtered by `query`, best tier first and by win rate within a tier.
fn tier_rows(state: &AppState, role: Option<Role>, query: &str) -> Vec<Row> {
    let roles: &[Role] = match &role {
        Some(role) => std::slice::from_ref(role),
        None => &Role::ALL,
    };
    let needle = normalize(query);
    let mut rows: Vec<Row> = roles
        .iter()
        .filter_map(|&role| Some((role, state.tier_lists.get(&role)?)))
        .flat_map(|(role, list)| {
            list.entries.iter().map(move |entry| Row {
                role,
                entry: *entry,
                name: state
                    .champion_name(entry.stats.champion_id)
                    .map(str::to_owned)
                    .unwrap_or_else(|| format!("Champion {}", entry.stats.champion_id)),
            })
        })
        .filter(|row| needle.is_empty() || normalize(&row.name).contains(&needle))
        .collect();
    sort_for_grid(&mut rows);
    rows
}

/// Best tier first; within a tier, highest win rate first.
fn sort_for_grid(rows: &mut [Row]) {
    rows.sort_by(|a, b| {
        a.entry
            .tier
            .cmp(&b.entry.tier)
            .then(b.entry.stats.win_rate.total_cmp(&a.entry.stats.win_rate))
    });
}

/// Lowercase letters and digits only, so "kaisa" finds "Kai'Sa" and
/// "drmundo" finds "Dr. Mundo".
fn normalize(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// Best and worst matchups by win rate among those with at least
/// `min_games` games, at most `count` each, without overlap. Best is
/// highest first, worst is lowest first; ties go to the larger sample.
fn split_matchups(
    matchups: &[Matchup],
    min_games: u32,
    count: usize,
) -> (Vec<Matchup>, Vec<Matchup>) {
    let mut sorted: Vec<Matchup> = matchups
        .iter()
        .filter(|m| m.games >= min_games)
        .copied()
        .collect();
    sorted.sort_by(|a, b| {
        b.win_rate
            .total_cmp(&a.win_rate)
            .then(b.games.cmp(&a.games))
    });
    let best_len = count.min(sorted.len().div_ceil(2));
    let worst: Vec<Matchup> = sorted[best_len..]
        .iter()
        .rev()
        .take(count)
        .copied()
        .collect();
    sorted.truncate(best_len);
    (sorted, worst)
}

fn crawl_running(progress: &CrawlProgress) -> bool {
    matches!(progress.state, CrawlState::Seeding | CrawlState::Crawling)
}

fn crawl_summary(p: &CrawlProgress) -> String {
    match p.state {
        CrawlState::Idle => "The crawler has not started yet".to_owned(),
        CrawlState::Seeding => "Crawler: reading the apex ladders".to_owned(),
        CrawlState::Crawling => format!(
            "Crawler: {} of {} players, {} games stored",
            format_count((p.players_done + p.players_skipped) as u64),
            format_count(p.players_total as u64),
            format_count(p.matches_ingested as u64)
        ),
        CrawlState::Finished => format!(
            "The last crawl finished and stored {} games",
            format_count(p.matches_ingested as u64)
        ),
        CrawlState::Cancelled => format!(
            "The crawler was stopped after storing {} games",
            format_count(p.matches_ingested as u64)
        ),
        CrawlState::Failed => {
            "The crawler stopped after an error. Check that your API key is valid".to_owned()
        }
    }
}

/// The rank whose emblem stands for a build pool.
fn tier_emblem(tier: BlitzBuildTier) -> &'static str {
    match tier {
        BlitzBuildTier::Standard => "PLATINUM",
        BlitzBuildTier::Pro => "MASTER",
    }
}

// ---------------------------------------------------------------- pieces

/// The tier list's header mark: the Champions nav glyph in a 64px tile.
fn tier_list_mark() -> Div {
    div()
        .size(px(64.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(theme::RADIUS_CARD)
        .bg(theme::RAISED)
        .border_1()
        .border_color(theme::BORDER)
        .child(icon(icons::GRID, px(30.), theme::TEXT_SECONDARY))
}

/// A 64px champion portrait with a 2px tier-colored frame and a 20px tier
/// badge over its bottom edge.
fn header_portrait(path: Option<std::path::PathBuf>, name: &str, grade: Option<TierGrade>) -> Div {
    let frame = grade.map_or(theme::BORDER, theme::tier_color);
    div()
        .relative()
        .flex_none()
        .size(px(64.))
        .child(
            div()
                .size_full()
                .rounded(theme::RADIUS_CARD)
                .border_2()
                .border_color(frame)
                .overflow_hidden()
                .child(champion_icon(path, name, px(60.))),
        )
        .when_some(grade, |d, grade| {
            d.child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .bottom(px(-8.))
                    .flex()
                    .justify_center()
                    .child(
                        tier_badge(grade, px(20.))
                            .border_1()
                            .border_color(theme::SHADE9),
                    ),
            )
        })
}

/// "Patch: 16.23" in `body` secondary, as in the filter rows.
fn patch_label(patch: &str) -> Div {
    div()
        .px(theme::SPACE_1)
        .text_size(theme::BODY)
        .text_color(theme::TEXT_SECONDARY)
        .child(format!("Patch: {patch}"))
}

/// A tier row: the 127px badge column and the grid of `cells`.
fn tier_row(grade: TierGrade, cells: Vec<AnyElement>) -> Div {
    let color = theme::tier_color(grade);
    div()
        .flex()
        .gap(px(9.))
        .child(
            div()
                .w(px(TIER_BADGE_COLUMN))
                .flex_none()
                .flex()
                .justify_center()
                .pt(px(32.))
                .rounded(theme::RADIUS_CARD)
                .bg(linear_gradient(
                    180.,
                    linear_color_stop(theme::mix(theme::SURFACE, color, 0.7), 0.),
                    linear_color_stop(theme::mix(theme::SURFACE, color, 0.35), 1.),
                ))
                .child(tier_shield(grade)),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_wrap()
                .content_start()
                .gap_x(px(6.))
                .gap_y(px(8.))
                .p(theme::SPACE_4)
                .rounded(theme::RADIUS_CARD)
                .bg(theme::mix(theme::SURFACE, color, 0.06))
                .border_1()
                .border_color(theme::alpha(color, 0.3))
                .children(cells),
        )
}

/// The 48px tier badge of a tier row: the letter in the tier color on a
/// dark tile with a tier-colored border.
fn tier_shield(grade: TierGrade) -> Div {
    let color = theme::tier_color(grade);
    div()
        .size(px(48.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(12.))
        .bg(theme::alpha(theme::SHADE10, 0.85))
        .border_2()
        .border_color(color)
        .text_size(px(22.))
        .font_weight(theme::BOLD)
        .text_color(color)
        .child(grade.as_str())
}

/// The stat strip: Tier, Win Rate, Pick Rate, Ban Rate, Matches.
fn summary_strip(summary: Option<&Summary>) -> Div {
    let Some(s) = summary else {
        return stat_strip(
            ["Tier", "Win Rate", "Pick Rate", "Ban Rate", "Matches"]
                .map(|label| stat_cell(label, hint_dash().text_size(theme::TITLE))),
        );
    };
    let tier = match s.grade {
        Some(grade) => tier_badge(grade, px(28.)).into_any_element(),
        None => hint_dash().text_size(theme::TITLE).into_any_element(),
    };
    stat_strip([
        stat_cell("Tier", tier),
        stat_cell(
            "Win Rate",
            stat_value(format_percent(s.win_rate), theme::TEXT),
        ),
        stat_cell(
            "Pick Rate",
            stat_value(format_percent(s.pick_rate), theme::TEXT),
        ),
        stat_cell(
            "Ban Rate",
            stat_value(format_percent(s.ban_rate), theme::TEXT),
        ),
        stat_cell("Matches", stat_value(format_count(s.games), theme::TEXT)),
    ])
}

/// "--" in the hint color, for a value with no data.
fn hint_dash() -> Div {
    div()
        .text_size(theme::BODY)
        .text_color(theme::TEXT_HINT)
        .child("--")
}

/// A table value in `color` over the 6-dash micro bar.
fn value_with_bar(text: String, color: Rgba, fraction: f32) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .items_center()
        .gap(px(6.))
        .child(
            div()
                .text_size(theme::BODY)
                .font_weight(theme::SEMIBOLD)
                .text_color(color)
                .child(text),
        )
        .child(dashed_bar(fraction, color))
        .into_any_element()
}

/// "Ahri is strong against [A], [B], and [C], and weak against [D], [E],
/// and [F]." with a 20px portrait before each name.
fn counters_sentence(name: &str, strong: &[i64], weak: &[i64], state: &AppState) -> Div {
    let clauses: Vec<(&str, &[i64])> = [("strong against", strong), ("weak against", weak)]
        .into_iter()
        .filter(|(_, ids)| !ids.is_empty())
        .collect();
    let secondary = |text: String| {
        div()
            .text_color(theme::TEXT_SECONDARY)
            .child(text)
            .into_any_element()
    };
    let mut parts = Vec::new();
    for (c, (verb, ids)) in clauses.iter().enumerate() {
        let last_clause = c + 1 == clauses.len();
        parts.push(secondary(if c == 0 {
            format!("{name} is {verb}")
        } else {
            format!("and {verb}")
        }));
        for (i, &id) in ids.iter().enumerate() {
            let last = i + 1 == ids.len();
            let punct = match (last, last_clause) {
                (true, true) => ".",
                (true, false) => ",",
                (false, _) if ids.len() > 2 => ",",
                _ => "",
            };
            let champion = state
                .champion_name(id)
                .map(str::to_owned)
                .unwrap_or_else(|| format!("Champion {id}"));
            parts.push(
                div()
                    .flex()
                    .items_center()
                    .gap(px(4.))
                    .child(champion_icon(state.champion_image(id), &champion, px(20.)))
                    .child(div().text_color(theme::TEXT).child(champion))
                    .child(
                        div()
                            .ml(px(-4.))
                            .text_color(theme::TEXT_SECONDARY)
                            .child(punct),
                    )
                    .into_any_element(),
            );
            if i + 2 == ids.len() {
                parts.push(secondary("and".to_owned()));
            }
        }
    }
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(5.))
        .text_size(theme::BODY)
        .children(parts)
}

/// A warning line, e.g. why Blitz.gg was not used.
fn note_text(text: impl Into<SharedString>) -> Div {
    div()
        .text_size(theme::META)
        .text_color(theme::YELLOW)
        .child(text.into())
}

fn meta_text(text: impl Into<SharedString>) -> Div {
    div()
        .text_size(theme::META)
        .text_color(theme::TEXT_SECONDARY)
        .child(text.into())
}

/// Grey blocks at the final sizes of the tier rows.
fn tier_skeleton() -> Div {
    div()
        .flex()
        .flex_col()
        .gap(theme::SPACE_3)
        .children((0..2).map(|_| {
            div()
                .flex()
                .gap(px(9.))
                .child(
                    div()
                        .w(px(TIER_BADGE_COLUMN))
                        .h(px(152.))
                        .flex_none()
                        .rounded(theme::RADIUS_CARD)
                        .bg(theme::RAISED),
                )
                .child(
                    div()
                        .flex_1()
                        .flex()
                        .flex_wrap()
                        .gap_x(px(6.))
                        .gap_y(px(8.))
                        .p(theme::SPACE_4)
                        .rounded(theme::RADIUS_CARD)
                        .bg(theme::SURFACE)
                        .border_1()
                        .border_color(theme::BORDER)
                        .children((0..12).map(|_| {
                            div()
                                .w(px(TIER_CELL_WIDTH))
                                .p(px(6.))
                                .flex()
                                .items_center()
                                .gap(px(10.))
                                .child(skeleton(px(48.), px(48.)))
                                .child(skeleton(px(64.), px(14.)))
                        })),
                )
        }))
}

/// Grey blocks at the final sizes of the build page's content.
fn detail_skeleton(tab: DetailTab) -> Div {
    let block = |height: f32| {
        div()
            .w_full()
            .h(px(height))
            .rounded(theme::RADIUS_CARD)
            .bg(theme::RAISED)
    };
    match tab {
        DetailTab::Build => div()
            .flex()
            .flex_col()
            .gap(px(BLOCK_GAP))
            .child(block(82.))
            .child(block(630.)),
        DetailTab::Counters => div()
            .flex()
            .flex_col()
            .gap(theme::SPACE_4)
            .child(block(62.))
            .child(block(560.)),
        DetailTab::Abilities => div().child(block(420.)),
    }
}

/// How to get statistics: API key, crawler, and the crawler's progress,
/// with buttons to Settings and to start the crawler.
fn stats_help(
    state: &AppState,
    title: impl Into<SharedString>,
    cx: &Context<ChampionsPage>,
) -> Div {
    let has_key = state.settings.api_key().is_some();
    let crawler_on = state.settings.crawler_enabled;
    let running = state.crawler.as_ref().is_some_and(crawl_running);
    let step = |done: bool, text: &'static str, status: &'static str| {
        let color = if done { theme::WIN } else { theme::TEXT_HINT };
        div()
            .flex()
            .items_center()
            .gap(theme::SPACE_2)
            .child(div().size(px(8.)).flex_none().rounded_full().bg(color))
            .child(
                div()
                    .flex_1()
                    .text_size(theme::BODY)
                    .text_color(theme::TEXT)
                    .child(text),
            )
            .child(
                div()
                    .text_size(theme::CAPTION)
                    .text_color(color)
                    .child(status),
            )
    };

    let progress = state.crawler.as_ref().map(|p| {
        let total = p.players_total.max(1) as f32;
        let fraction = ((p.players_done + p.players_skipped) as f32 / total).clamp(0.0, 1.0);
        div()
            .flex()
            .flex_col()
            .gap(theme::SPACE_2)
            .child(meta_text(crawl_summary(p)))
            .when(p.state == CrawlState::Crawling, |d| {
                d.child(
                    div()
                        .h(px(6.))
                        .w_full()
                        .rounded(px(3.))
                        .bg(theme::RAISED)
                        .child(
                            div()
                                .h_full()
                                .w(relative(fraction))
                                .rounded(px(3.))
                                .bg(theme::WIN),
                        ),
                )
            })
    });

    let commands = state.commands.clone();
    card()
        .child(section_header(title))
        .child(meta_text(
            "Riftlight computes tier lists, builds and matchups from ranked solo games \
             that it downloads with your own Riot API key. To fill this page:",
        ))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(theme::SPACE_2)
                .child(step(
                    has_key,
                    "Add a Riot API key in Settings.",
                    if has_key { "Key added" } else { "No key" },
                ))
                .child(step(
                    crawler_on,
                    "Turn on the match crawler in Settings.",
                    if crawler_on { "On" } else { "Off" },
                ))
                .child(step(
                    running,
                    "Wait while the crawler stores games. This page updates as they arrive.",
                    if running { "Running" } else { "Not running" },
                )),
        )
        .children(progress)
        .child(
            div()
                .flex()
                .gap(theme::SPACE_2)
                .child(
                    button(
                        "champions-open-settings",
                        "Open Settings",
                        ButtonStyle::Primary,
                    )
                    .on_click(cx.listener(|page, _, _, cx| {
                        page.state
                            .update(cx, |state, cx| state.navigate(Page::Settings, cx));
                    })),
                )
                .when(has_key && !running, |d| {
                    d.child(
                        button(
                            "champions-start-crawler",
                            "Start crawler",
                            ButtonStyle::Secondary,
                        )
                        .on_click(move |_, _, _| commands.send(Command::StartCrawler)),
                    )
                }),
        )
}

/// The Abilities tab: passive and Q/W/E/R with cooldowns.
fn abilities_card(view: &ChampionBuildView, state: &AppState) -> Div {
    let Some(detail) = view.detail.as_deref() else {
        return card().child(section_header("Abilities")).child(empty_state(
            "Ability details are not available. Data Dragon could not be reached.",
        ));
    };
    let passive = ability_row(
        AbilityKey::Passive,
        state.image(ImageKind::Passive, &detail.passive.image.full),
        &detail.passive.name,
        &detail.passive.description,
        "",
    );
    let spells = detail
        .spells
        .iter()
        .zip([Skill::Q, Skill::W, Skill::E, Skill::R])
        .map(|(spell, skill)| {
            let cooldown = if spell.cooldown_burn.is_empty() {
                String::new()
            } else {
                format!("Cooldown {}s", spell.cooldown_burn)
            };
            ability_row(
                AbilityKey::Skill(skill),
                state.image(ImageKind::Spell, &spell.image.full),
                &spell.name,
                &spell.description,
                &cooldown,
            )
        });
    card()
        .gap(theme::SPACE_4)
        .child(section_header("Abilities"))
        .child(passive)
        .children(spells)
}

/// What sits in an ability icon's corner.
#[derive(Debug, Clone, Copy)]
enum AbilityKey {
    Passive,
    Skill(Skill),
}

/// An ability: icon with its key, name, cooldown, and plain description.
fn ability_row(
    key: AbilityKey,
    image: Option<std::path::PathBuf>,
    name: &str,
    description: &str,
    cooldown: &str,
) -> Div {
    let (letter, color) = match key {
        AbilityKey::Passive => ("P".to_owned(), theme::TEXT_LABEL),
        AbilityKey::Skill(skill) => (skill.as_char().to_string(), key_color(skill)),
    };
    div()
        .flex()
        .items_start()
        .gap(theme::SPACE_3)
        .child(
            div()
                .relative()
                .flex_none()
                .child(item_icon(image, px(40.)))
                .child(
                    div()
                        .absolute()
                        .bottom(px(-4.))
                        .right(px(-4.))
                        .size(px(18.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(4.))
                        .bg(theme::SHADE10)
                        .border_1()
                        .border_color(color)
                        .text_size(theme::MICRO)
                        .font_weight(theme::BOLD)
                        .text_color(color)
                        .child(letter),
                ),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(
                    div()
                        .flex()
                        .items_baseline()
                        .gap(theme::SPACE_2)
                        .child(
                            div()
                                .text_size(theme::BODY)
                                .font_weight(theme::SEMIBOLD)
                                .text_color(theme::TEXT)
                                .child(name.to_owned()),
                        )
                        .when(!cooldown.is_empty(), |d| {
                            d.child(
                                div()
                                    .text_size(theme::CAPTION)
                                    .text_color(theme::TEXT_HINT)
                                    .child(cooldown.to_owned()),
                            )
                        }),
                )
                .child(
                    div()
                        .text_size(theme::META)
                        .text_color(theme::TEXT_SECONDARY)
                        .child(strip_html(description)),
                ),
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    use rl_engine::stats::ChampionStats;

    fn row(name: &str, tier: TierGrade, win_rate: f64) -> Row {
        Row {
            role: Role::Middle,
            entry: TierEntry {
                rank: 1,
                tier,
                score: 0.0,
                stats: ChampionStats {
                    champion_id: 1,
                    role: Role::Middle,
                    games: 100,
                    wins: 0,
                    win_rate,
                    pick_rate: 0.0,
                    ban_rate: 0.0,
                },
            },
            name: name.to_owned(),
        }
    }

    fn matchup(opponent: i64, games: u32, win_rate: f64) -> Matchup {
        Matchup {
            opponent_champion_id: opponent,
            games,
            wins: 0,
            win_rate,
        }
    }

    fn sourced(games: u32, win_rate: f64) -> SourcedBuild {
        let mut build = SourcedBuild::from_override(rl_engine::stats::Build::default());
        build.build.games = games;
        build.build.win_rate = win_rate;
        build
    }

    #[test]
    fn normalize_ignores_case_and_punctuation() {
        assert_eq!(normalize("Kai'Sa"), "kaisa");
        assert_eq!(normalize("Dr. Mundo"), "drmundo");
        assert_eq!(normalize("  "), "");
    }

    #[test]
    fn grid_sorts_by_tier_then_win_rate() {
        let mut rows = vec![
            row("Lux", TierGrade::B, 0.55),
            row("Zed", TierGrade::S, 0.50),
            row("Ahri", TierGrade::S, 0.53),
            row("Ornn", TierGrade::SPlus, 0.49),
        ];
        sort_for_grid(&mut rows);
        let names: Vec<&str> = rows.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(names, ["Ornn", "Ahri", "Zed", "Lux"]);
    }

    #[test]
    fn split_matchups_skips_small_samples_and_never_overlaps() {
        let matchups = [
            matchup(1, 10, 0.60),
            matchup(2, 10, 0.40),
            matchup(3, 2, 0.90),
            matchup(4, 10, 0.55),
        ];
        let (best, worst) = split_matchups(&matchups, 5, 5);
        let ids = |list: &[Matchup]| {
            list.iter()
                .map(|m| m.opponent_champion_id)
                .collect::<Vec<_>>()
        };
        assert_eq!(ids(&best), [1, 4]);
        assert_eq!(ids(&worst), [2]);

        let (best, worst) = split_matchups(&matchups[..1], 5, 5);
        assert_eq!(ids(&best), [1]);
        assert!(worst.is_empty());
    }

    #[test]
    fn local_counter_rows_measure_against_the_champion() {
        let rows = local_counter_rows(&[matchup(7, 40, 0.56)], 0.515);
        let pp = rows[0].pp.unwrap_or_default();
        assert!((pp - 0.045).abs() < 1e-9);
        assert_eq!(rows[0].games, Some(40));
    }

    #[test]
    fn variant_order_sorts_by_win_rate_or_games() {
        let builds = [sourced(100, 0.50), sourced(300, 0.49), sourced(50, 0.55)];
        let entries: Vec<(usize, &SourcedBuild)> = builds.iter().enumerate().collect();
        let indexes = |sort| {
            variant_order(&entries, sort)
                .into_iter()
                .map(|(i, _)| i)
                .collect::<Vec<_>>()
        };
        assert_eq!(indexes(0), [0, 1, 2]);
        assert_eq!(indexes(1), [2, 0, 1]);
        assert_eq!(indexes(2), [1, 0, 2]);
    }
}
