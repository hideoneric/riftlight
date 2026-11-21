//! Summoner Search: look up any player by Riot ID.
//!
//! A found player gets the profile layout from docs/UI_REFERENCE.md "Home /
//! profile":
//! - Page header: breadcrumb with the region, the 64px round profile icon
//!   with the level under it, the Riot ID (`name` primary, `#tag`
//!   secondary), and on the right the region picker, Refresh and a round
//!   "copy Riot ID" button.
//! - Tabs: Overview, Champion Pool, LP History.
//! - Overview: a fixed 320px left column (Ranked Solo card, other queues
//!   list, Champion Performance from the loaded matches with Show More,
//!   Recently Played With, Champion Mastery) and the match cards on the
//!   right, `theme::MATCH_CARD_GAP` apart.
//! - Champion Pool: a sortable table of the loaded matches per champion.
//! - LP History: Riot's API has no LP history, so the card says so.
//!
//! Before the first lookup, and after a failed one, the page shows a
//! header and a search card: the region picker (the `settings.platform`
//! the engine uses for lookups, so changing it here also changes it in
//! Settings), the Riot ID input and the Search button. Recent searches
//! from this session sit under it as chips. Lookups started from the top
//! bar's search field land here too and are recorded the same way.

use std::collections::HashMap;

use gpui::{
    AnchoredPositionMode, AnyElement, ClipboardItem, Context, Div, Entity, IntoElement,
    MouseButton, Pixels, Render, SharedString, Stateful, Subscription, Window, anchored, deferred,
    div, point, prelude::*, px,
};
use rl_engine::riot_api::Platform;
use rl_engine::riot_api::dto::{AccountDto, ChampionMasteryDto, LeagueEntryDto, MatchDto};
use rl_engine::stats::Role;
use rl_engine::{NotificationLevel, SummonerProfile};

use super::match_row::{MatchSummary, REMAKE_MAX_SECS, kda_color, kda_text, match_row};
use crate::assets::icons;
use crate::components::{
    ButtonStyle, PageHeader, SortHandler, TableColumn, TextInput, TextInputEvent, avatar, button,
    card, champion_icon, divider, dropdown_button, empty_state, icon, icon_button, progress_bar,
    rank_emblem, role_icon, section_header, skeleton, tab_bar, table_header, table_row, tabular,
    tooltip, truncate_chars,
};
use crate::format::{format_count, platform_name};
use crate::state::{AppState, LookupState};
use crate::theme;
use crate::views::Page;

/// Most recent searches kept on the page.
const MAX_RECENT: usize = 8;
/// Width of the left column, as on Home.
const LEFT_COLUMN: Pixels = px(320.);
/// Champion Performance rows shown before "Show More".
const PERFORMANCE_ROWS: usize = 4;
/// Most rows in Recently Played With.
const MAX_TEAMMATES: usize = 5;
/// Most rows in Champion Mastery.
const MAX_MASTERIES: usize = 5;
/// Height of a row in the queue list card.
const QUEUE_ROW_HEIGHT: Pixels = px(49.);
/// Tabs of a found profile.
const TABS: [&str; 3] = ["Overview", "Champion Pool", "LP History"];

/// A player found earlier in this session.
#[derive(Debug, Clone)]
struct RecentSearch {
    /// Riot ID as `Name#TAG`.
    riot_id: String,
    /// Platform the player was found on.
    platform: Platform,
    /// Profile icon id, for the chip avatar.
    profile_icon_id: i64,
}

/// The Summoner Search page.
pub struct SearchPage {
    state: Entity<AppState>,
    input: Entity<TextInput>,
    /// The region menu is open.
    platform_menu_open: bool,
    /// Players found in this session, newest first.
    recent: Vec<RecentSearch>,
    /// Riot ID of the last lookup, for Retry and Refresh.
    last_query: String,
    /// Riot ID of the profile last added to `recent`, so each result is
    /// recorded once. Cleared when a new lookup starts.
    recorded: Option<String>,
    /// Selected tab of a found profile (index into [`TABS`]).
    tab: usize,
    /// Champion Performance shows every champion.
    show_all_champions: bool,
    /// Champion Pool sort: column index and descending.
    pool_sort: (usize, bool),
    _subscriptions: Vec<Subscription>,
}

impl SearchPage {
    /// Creates the page. Called once by `Pages::new`.
    pub fn new(state: Entity<AppState>, cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| {
            TextInput::new("Riot ID, e.g. Name#TAG", cx).with_leading_icon(icons::SEARCH)
        });
        let _subscriptions = vec![
            cx.observe(&state, |page, _, cx| {
                page.track_lookup(cx);
                cx.notify();
            }),
            cx.subscribe(&input, |page, _, event, cx| {
                if *event == TextInputEvent::Submitted {
                    page.search(cx);
                }
            }),
        ];
        let mut page = Self {
            state,
            input,
            platform_menu_open: false,
            recent: Vec::new(),
            last_query: String::new(),
            recorded: None,
            tab: 0,
            show_all_champions: false,
            pool_sort: (1, true),
            _subscriptions,
        };
        page.track_lookup(cx);
        page
    }

    /// Looks up the Riot ID in the input.
    fn search(&mut self, cx: &mut Context<Self>) {
        let riot_id = self.input.read(cx).text().trim().to_owned();
        self.lookup(riot_id, cx);
    }

    /// Sends a lookup for `riot_id` on the current platform.
    fn lookup(&mut self, riot_id: String, cx: &mut Context<Self>) {
        if riot_id.is_empty() {
            return;
        }
        self.platform_menu_open = false;
        self.state
            .update(cx, |state, cx| state.lookup_summoner(&riot_id, cx));
        cx.notify();
    }

    /// Runs a recent search again on the platform it was found on.
    fn search_recent(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(recent) = self.recent.get(index).cloned() else {
            return;
        };
        self.input
            .update(cx, |input, cx| input.set_text(recent.riot_id.clone(), cx));
        // Settings go to the engine before the lookup on the same channel,
        // so the lookup already uses the new platform.
        self.set_platform(recent.platform, cx);
        self.lookup(recent.riot_id, cx);
    }

    fn set_platform(&mut self, platform: Platform, cx: &mut Context<Self>) {
        self.state.update(cx, |state, cx| {
            state.update_settings(|s| s.platform = platform, cx)
        });
    }

    /// Picks a region from the menu. With a player on screen (or a failed
    /// lookup), the same Riot ID is looked up again on the new region.
    fn pick_platform(&mut self, platform: Platform, cx: &mut Context<Self>) {
        self.platform_menu_open = false;
        let changed = self.state.read(cx).settings.platform != platform;
        self.set_platform(platform, cx);
        let rerun = matches!(
            self.state.read(cx).lookup,
            LookupState::Found(..) | LookupState::Failed(_)
        );
        if changed && rerun {
            let query = self.last_query.clone();
            self.lookup(query, cx);
        }
        cx.notify();
    }

    /// Follows the lookup state, whichever page started the lookup:
    /// remembers the query for Retry and adds each found player to the
    /// recent list once.
    fn track_lookup(&mut self, cx: &mut Context<Self>) {
        let state = self.state.read(cx);
        let found = match &state.lookup {
            LookupState::Idle | LookupState::Failed(_) => return,
            LookupState::Loading(riot_id) => {
                self.last_query = riot_id.clone();
                self.recorded = None;
                return;
            }
            LookupState::Found(profile, platform) => RecentSearch {
                riot_id: riot_id_text(&profile.account).unwrap_or_else(|| self.last_query.clone()),
                platform: *platform,
                profile_icon_id: profile.summoner.profile_icon_id,
            },
        };
        if self.recorded.as_deref() == Some(found.riot_id.as_str()) {
            return;
        }
        if self.last_query.is_empty() {
            self.last_query = found.riot_id.clone();
        }
        self.recorded = Some(found.riot_id.clone());
        self.tab = 0;
        self.show_all_champions = false;
        self.recent.retain(|r| {
            !(r.platform == found.platform && r.riot_id.eq_ignore_ascii_case(&found.riot_id))
        });
        self.recent.insert(0, found);
        self.recent.truncate(MAX_RECENT);
    }

    fn open_settings(&mut self, cx: &mut Context<Self>) {
        self.state
            .update(cx, |state, cx| state.navigate(Page::Settings, cx));
    }

    // ------------------------------------------------------------ region menu

    /// The region dropdown: a trigger with the short region name and, while
    /// open, a list of every platform under it.
    fn platform_dropdown(&self, platform: Platform, cx: &Context<Self>) -> Stateful<Div> {
        let open = self.platform_menu_open;
        let trigger = dropdown_button("search-platform-trigger", None, platform_short(platform))
            .min_w(px(96.))
            .when(open, |d| d.border_color(theme::PRIMARY))
            .tooltip(tooltip(format!("Region: {}", platform_name(platform))))
            .on_click(cx.listener(|page, _, _, cx| {
                page.platform_menu_open = !page.platform_menu_open;
                cx.notify();
            }));

        let list = div()
            .id("search-platform-list")
            .w(px(240.))
            .max_h(px(320.))
            .overflow_y_scroll()
            .occlude()
            .p(theme::SPACE_1)
            .bg(theme::RAISED)
            .border_1()
            .border_color(theme::SHADE4)
            .rounded(theme::RADIUS_SMALL)
            .children(Platform::ALL.into_iter().enumerate().map(|(i, option)| {
                let selected = option == platform;
                div()
                    .id(("search-platform-option", i))
                    .flex()
                    .items_center()
                    .gap(theme::SPACE_3)
                    .h(px(32.))
                    .px(theme::SPACE_2)
                    .rounded(px(4.))
                    .cursor_pointer()
                    .when(selected, |d| d.bg(theme::HOVER))
                    .hover(|s| s.bg(theme::HOVER))
                    // Mouse down, not click: the outside handler closes the
                    // menu on the same mouse down.
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |page, _, _, cx| page.pick_platform(option, cx)),
                    )
                    .child(
                        div()
                            .w(px(40.))
                            .text_size(theme::META)
                            .font_weight(theme::SEMIBOLD)
                            .text_color(theme::TEXT)
                            .child(platform_short(option)),
                    )
                    .child(
                        div()
                            .text_size(theme::META)
                            .text_color(if selected {
                                theme::TEXT
                            } else {
                                theme::TEXT_SECONDARY
                            })
                            .child(platform_name(option)),
                    )
            }));

        div()
            .id("search-platform")
            .relative()
            .flex_none()
            .child(trigger)
            .when(open, |d| {
                d.on_mouse_down_out(cx.listener(|page, _, _, cx| {
                    if page.platform_menu_open {
                        page.platform_menu_open = false;
                        cx.notify();
                    }
                }))
                .child(deferred(
                    anchored()
                        .position_mode(AnchoredPositionMode::Local)
                        .position(point(px(0.), theme::CONTROL_HEIGHT + theme::SPACE_1))
                        .snap_to_window_with_margin(theme::SPACE_2)
                        .child(list),
                ))
            })
    }

    // ------------------------------------------------------------ search form

    /// Header, search card and recent searches: the page before a lookup,
    /// and above the error after a failed one.
    fn search_form(&self, state: &AppState, has_key: bool, cx: &Context<Self>) -> Div {
        let platform = state.settings.platform;
        let form = card()
            .child(
                div()
                    .flex()
                    .gap(theme::SPACE_2)
                    .child(self.platform_dropdown(platform, cx))
                    .child(div().flex_1().min_w_0().child(self.input.clone()))
                    .child(
                        button("search-submit", "Search", ButtonStyle::Primary)
                            .on_click(cx.listener(|page, _, _, cx| page.search(cx))),
                    ),
            )
            .child(if has_key {
                div()
                    .text_size(theme::META)
                    .text_color(theme::TEXT_SECONDARY)
                    .child(format!(
                        "Searching {}. A Riot ID is the name and tag shown in the League \
                         client, such as Name#TAG.",
                        platform_name(platform)
                    ))
            } else {
                api_key_notice(
                    "Summoner search uses the Riot API and needs your API key.",
                    "Add one in Settings, or set the RIOT_API_KEY environment variable.",
                    "search-key-settings",
                    cx,
                )
            });

        div()
            .flex()
            .flex_col()
            .gap(theme::SPACE_4)
            .child(
                PageHeader::new("Summoner Search")
                    .breadcrumb(format!("Search / {}", platform_name(platform)))
                    .description("Look up any player's ranks, champions and recent matches."),
            )
            .child(form)
            .when(!self.recent.is_empty(), |page| {
                page.child(self.recent_searches(state, cx))
            })
    }

    fn recent_searches(&self, state: &AppState, cx: &Context<Self>) -> Div {
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(theme::SPACE_2)
            .child(
                div()
                    .text_size(theme::MICRO)
                    .font_weight(theme::SEMIBOLD)
                    .text_color(theme::TEXT_LABEL)
                    .mr(theme::SPACE_1)
                    .child("RECENT"),
            )
            .children(self.recent.iter().enumerate().map(|(i, recent)| {
                let (name, tag) = split_riot_id(&recent.riot_id);
                div()
                    .id(("search-recent", i))
                    .flex()
                    .items_center()
                    .gap(theme::SPACE_2)
                    .h(theme::CONTROL_HEIGHT_SMALL)
                    .pl(theme::SPACE_1)
                    .pr(px(2.))
                    .bg(theme::RAISED)
                    .border_1()
                    .border_color(theme::BORDER)
                    .rounded(theme::RADIUS_SMALL)
                    .cursor_pointer()
                    .hover(|s| s.bg(theme::HOVER))
                    .on_click(cx.listener(move |page, _, _, cx| page.search_recent(i, cx)))
                    .child(avatar(
                        state.profile_icon_image(recent.profile_icon_id),
                        name,
                        px(22.),
                    ))
                    .child(
                        div()
                            .flex()
                            .items_baseline()
                            .text_size(theme::META)
                            .child(div().text_color(theme::TEXT).child(name.to_owned()))
                            .child(div().text_color(theme::TEXT_HINT).child(tag.to_owned())),
                    )
                    .child(
                        div()
                            .text_size(theme::MICRO)
                            .font_weight(theme::SEMIBOLD)
                            .text_color(theme::TEXT_LABEL)
                            .child(platform_short(recent.platform)),
                    )
                    .child(
                        icon_button(("search-recent-remove", i), icons::CLOSE, px(24.)).on_click(
                            cx.listener(move |page, _, _, cx| {
                                // Keep the click from also running the search.
                                cx.stop_propagation();
                                if i < page.recent.len() {
                                    page.recent.remove(i);
                                }
                                cx.notify();
                            }),
                        ),
                    )
            }))
    }

    /// The error card under the search form.
    fn failed(&self, error: &str, has_key: bool, cx: &Context<Self>) -> Div {
        card()
            .child(section_header("Lookup failed"))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(theme::SPACE_2)
                    .py(theme::SPACE_4)
                    .child(
                        div()
                            .text_size(theme::META)
                            .text_color(theme::LOSS)
                            .child(error.to_owned()),
                    )
                    .when(!self.last_query.is_empty(), |d| {
                        d.child(
                            button("search-retry", "Retry", ButtonStyle::Ghost).on_click(
                                cx.listener(|page, _, _, cx| {
                                    let query = page.last_query.clone();
                                    page.lookup(query, cx);
                                }),
                            ),
                        )
                    }),
            )
            // Without a key the search card already shows the notice.
            .when(has_key && is_api_key_error(error), |card| {
                card.child(api_key_notice(
                    "Your Riot API key was rejected.",
                    "Development keys expire every 24 hours. Generate a new one at \
                     developer.riotgames.com and paste it in Settings.",
                    "search-error-settings",
                    cx,
                ))
            })
    }

    // ------------------------------------------------------------ profile

    fn profile(&self, profile: &SummonerProfile, state: &AppState, cx: &Context<Self>) -> Div {
        let games = player_games(profile);
        let tabs_listener = cx.listener(|page, index: &usize, _, cx| {
            page.tab = *index;
            cx.notify();
        });
        let tabs = tab_bar("search-tab", TABS, self.tab, move |i, window, cx| {
            tabs_listener(&i, window, cx)
        });
        let body = match self.tab {
            1 => self.champion_pool(&games, state, cx).into_any_element(),
            2 => lp_history_card().into_any_element(),
            _ => self.overview(profile, &games, state, cx).into_any_element(),
        };
        div()
            .flex()
            .flex_col()
            .child(self.profile_header(profile, state, cx))
            .child(tabs.mt(theme::SPACE_6))
            .child(div().mt(theme::SPACE_4).child(body))
    }

    fn profile_header(
        &self,
        profile: &SummonerProfile,
        state: &AppState,
        cx: &Context<Self>,
    ) -> PageHeader {
        let full = riot_id_text(&profile.account).unwrap_or_else(|| self.last_query.clone());
        let (name, tag) = split_riot_id(&full);
        let platform = state.settings.platform;
        let copy_text = full.clone();
        PageHeader::new(name.to_owned())
            .title_rest(tag.to_owned())
            .breadcrumb(format!("Search / {}", platform_name(platform)))
            .portrait(profile_portrait(
                state.profile_icon_image(profile.summoner.profile_icon_id),
                name,
                profile.summoner.summoner_level,
            ))
            .action(self.platform_dropdown(platform, cx))
            .action(
                button("search-refresh", "Refresh", ButtonStyle::Secondary).on_click(cx.listener(
                    |page, _, _, cx| {
                        let query = page.last_query.clone();
                        page.lookup(query, cx);
                    },
                )),
            )
            .action(
                round_button("search-copy", icons::LINK, "Copy Riot ID").on_click(cx.listener(
                    move |page, _, _, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(copy_text.clone()));
                        let message = format!("Copied {copy_text}");
                        page.state.update(cx, |state, cx| {
                            state.notify_user(NotificationLevel::Info, message, cx)
                        });
                    },
                )),
            )
    }

    fn overview(
        &self,
        profile: &SummonerProfile,
        games: &[PlayerGame],
        state: &AppState,
        cx: &Context<Self>,
    ) -> Div {
        let pool = champion_pool(games);
        let left = div()
            .flex()
            .flex_col()
            .gap(theme::SPACE_4)
            .child(ranked_solo_card(&profile.league_entries))
            .child(queues_card(&profile.league_entries))
            .child(self.performance_card(&pool, state, cx))
            .child(teammates_card(
                &profile.matches,
                &profile.account.puuid,
                state,
            ))
            .child(masteries_card(&profile.masteries, state, cx));
        let summaries: Vec<MatchSummary> = profile
            .matches
            .iter()
            .filter_map(|m| MatchSummary::from_match_v5(m, &profile.account.puuid))
            .collect();
        let right = div()
            .flex()
            .flex_col()
            .gap(theme::MATCH_CARD_GAP)
            .when(summaries.is_empty(), |list| {
                list.child(
                    card()
                        .child(section_header("Match History"))
                        .child(empty_state("No recent matches found.")),
                )
            })
            .children(
                summaries
                    .iter()
                    .enumerate()
                    .map(|(i, m)| match_row(("search-match", i), m, state)),
            );
        columns(left, right)
    }

    /// Champion Performance: one row per champion in the loaded matches,
    /// most played first, with Show More / Show Less.
    fn performance_card(
        &self,
        pool: &[ChampionTotals],
        state: &AppState,
        cx: &Context<Self>,
    ) -> Div {
        let shown = if self.show_all_champions {
            pool.len()
        } else {
            PERFORMANCE_ROWS
        };
        let card = card()
            .gap(px(0.))
            .pb(px(0.))
            .overflow_hidden()
            .child(section_header("Champion Performance").pb(theme::SPACE_2));
        if pool.is_empty() {
            return card.child(empty_state("No ranked or normal games loaded.").pb(theme::SPACE_6));
        }
        let card = card.children(pool.iter().take(shown).enumerate().map(|(i, c)| {
            let name = state
                .champion_name(c.champion_id)
                .unwrap_or("Unknown")
                .to_owned();
            let wr = c.win_rate();
            list_row(
                ("search-perf", i),
                champion_portrait(state, c.champion_id, &name, c.role),
                name.clone(),
                format!("{} KDA", kda_text(c.kda())),
                format!("{wr:.1}% WR"),
                win_rate_color(wr),
                format!("{}W - {}L", c.wins, c.games - c.wins),
            )
            .cursor_pointer()
            .hover(|s| s.bg(theme::HOVER))
            .tooltip(tooltip(format!("Open the {name} build")))
            .on_click(open_champion_listener(c.champion_id, cx))
        }));
        if pool.len() <= PERFORMANCE_ROWS {
            return card.child(div().h(theme::SPACE_3));
        }
        let expanded = self.show_all_champions;
        card.child(divider().mt(theme::SPACE_2)).child(
            div()
                .id("search-perf-more")
                .flex()
                .items_center()
                .justify_between()
                .h(px(34.))
                .mx(-theme::SPACE_4)
                .px(theme::SPACE_4)
                .cursor_pointer()
                .text_size(theme::META)
                .text_color(theme::TEXT_SECONDARY)
                .hover(|s| s.bg(theme::RAISED).text_color(theme::TEXT))
                .on_click(cx.listener(|page, _, _, cx| {
                    page.show_all_champions = !page.show_all_champions;
                    cx.notify();
                }))
                .child(if expanded { "Show Less" } else { "Show More" })
                .child(
                    icon(icons::CARET_DOWN, px(16.), theme::TEXT_LABEL).when(expanded, |s| {
                        s.with_transformation(gpui::Transformation::rotate(gpui::radians(
                            std::f32::consts::PI,
                        )))
                    }),
                ),
        )
    }

    /// Champion Pool tab: every champion of the loaded matches in a
    /// sortable table.
    fn champion_pool(&self, games: &[PlayerGame], state: &AppState, cx: &Context<Self>) -> Div {
        let mut pool = champion_pool(games);
        let (column, descending) = self.pool_sort;
        pool.sort_by(|a, b| {
            let order = match column {
                0 => {
                    let name =
                        |c: &ChampionTotals| state.champion_name(c.champion_id).unwrap_or("");
                    name(b).cmp(name(a))
                }
                2 => a.win_rate().total_cmp(&b.win_rate()),
                3 => a
                    .kda()
                    .unwrap_or(f64::INFINITY)
                    .total_cmp(&b.kda().unwrap_or(f64::INFINITY)),
                4 => a.cs_per_minute().total_cmp(&b.cs_per_minute()),
                _ => a.games.cmp(&b.games),
            };
            if descending { order.reverse() } else { order }
        });
        let columns = [
            TableColumn::flex("Champion"),
            TableColumn::fixed("Games", px(110.)),
            TableColumn::fixed("Win Rate", px(130.)),
            TableColumn::fixed("KDA", px(130.)),
            TableColumn::fixed("CS / Min", px(130.)),
        ];
        let sort_listener = cx.listener(|page, column: &usize, _, cx| {
            page.pool_sort = if page.pool_sort.0 == *column {
                (*column, !page.pool_sort.1)
            } else {
                (*column, true)
            };
            cx.notify();
        });
        let on_sort: SortHandler =
            std::rc::Rc::new(move |column, window, cx| sort_listener(&column, window, cx));

        let card = card().gap(px(0.)).p(theme::SPACE_3).child(
            section_header("Champion Pool")
                .px(theme::SPACE_1)
                .pb(theme::SPACE_3)
                .child(
                    div()
                        .text_size(theme::META)
                        .text_color(theme::TEXT_SECONDARY)
                        .child(format!("Last {} games", games.len())),
                ),
        );
        if pool.is_empty() {
            return card.child(empty_state("No ranked or normal games loaded."));
        }
        card.child(table_header(
            "search-pool-head",
            &columns,
            Some(self.pool_sort),
            Some(on_sort),
        ))
        .children(pool.iter().enumerate().map(|(i, c)| {
            let name = state
                .champion_name(c.champion_id)
                .unwrap_or("Unknown")
                .to_owned();
            let wr = c.win_rate();
            let cells = [
                div()
                    .flex()
                    .items_center()
                    .gap(theme::SPACE_3)
                    .child(champion_portrait(state, c.champion_id, &name, c.role))
                    .child(
                        div()
                            .text_size(theme::BODY)
                            .font_weight(theme::SEMIBOLD)
                            .text_color(theme::TEXT)
                            .child(name.clone()),
                    )
                    .into_any_element(),
                cell_text(c.games.to_string(), theme::TEXT).into_any_element(),
                cell_text(format!("{wr:.1}%"), win_rate_color(wr)).into_any_element(),
                cell_text(kda_text(c.kda()), kda_color(c.kda())).into_any_element(),
                cell_text(format!("{:.1}", c.cs_per_minute()), theme::TEXT).into_any_element(),
            ];
            table_row(("search-pool-row", i), &columns, cells)
                .cursor_pointer()
                .tooltip(tooltip(format!("Open the {name} build")))
                .on_click(open_champion_listener(c.champion_id, cx))
        }))
    }
}

impl Render for SearchPage {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let state = self.state.read(cx);
        let has_key = state.settings.api_key().is_some();
        match &state.lookup {
            LookupState::Idle => self.search_form(state, has_key, cx),
            LookupState::Loading(riot_id) => loading(riot_id),
            LookupState::Failed(error) => self
                .search_form(state, has_key, cx)
                .child(self.failed(error, has_key, cx)),
            LookupState::Found(profile, _) => self.profile(profile, state, cx),
        }
    }
}

// ---------------------------------------------------------------- layout

/// The profile layout from Home: a fixed left column and a flexible right
/// column.
fn columns(left: Div, right: Div) -> Div {
    div()
        .flex()
        .items_start()
        .gap(theme::SPACE_4)
        .child(left.flex_none().w(LEFT_COLUMN))
        .child(right.flex_1().min_w_0())
}

/// Skeletons in the shape of the profile while the lookup runs.
fn loading(riot_id: &str) -> Div {
    let (name, tag) = split_riot_id(riot_id);
    let header = PageHeader::new(name.to_owned())
        .title_rest(tag.to_owned())
        .breadcrumb("Search")
        .portrait(skeleton(px(64.), px(64.)).rounded(px(32.)))
        .description("Looking up this player...");
    let skeleton_card = |title: &'static str, rows: usize, height: Pixels| {
        card()
            .child(section_header(title))
            .children((0..rows).map(move |_| skeleton(px(0.), height).w_full()))
    };
    let left = div()
        .flex()
        .flex_col()
        .gap(theme::SPACE_4)
        .child(skeleton_card("Ranked Solo", 1, px(56.)))
        .child(skeleton_card("Champion Performance", 4, px(40.)));
    let right = div()
        .flex()
        .flex_col()
        .gap(theme::MATCH_CARD_GAP)
        .children((0..3).map(|_| {
            skeleton(px(0.), px(140.))
                .w_full()
                .rounded(theme::RADIUS_CARD)
        }));
    div()
        .flex()
        .flex_col()
        .child(header)
        .child(tab_bar("search-tab-loading", TABS, 0, |_, _, _| {}).mt(theme::SPACE_6))
        .child(columns(left, right).mt(theme::SPACE_4))
}

/// The 64px round profile icon with the level in a pill under it.
fn profile_portrait(path: Option<std::path::PathBuf>, name: &str, level: i64) -> Div {
    div()
        .relative()
        .flex_none()
        .size(px(64.))
        .child(avatar(path, name, px(64.)))
        .child(
            div()
                .absolute()
                .bottom(px(-8.))
                .left_0()
                .right_0()
                .flex()
                .justify_center()
                .child(
                    tabular(div())
                        .px(theme::SPACE_2)
                        .rounded(px(9.))
                        .bg(theme::SHADE10)
                        .border_1()
                        .border_color(theme::BORDER)
                        .text_size(theme::MICRO)
                        .font_weight(theme::SEMIBOLD)
                        .text_color(theme::TEXT)
                        .child(level.to_string()),
                ),
        )
}

/// A 36px round icon button on the raised fill, as the header's copy-link
/// button.
fn round_button(id: &'static str, path: &'static str, tip: &'static str) -> Stateful<Div> {
    div()
        .id(id)
        .size(theme::CONTROL_HEIGHT)
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(theme::CONTROL_HEIGHT / 2.)
        .bg(theme::RAISED)
        .border_1()
        .border_color(theme::BORDER)
        .cursor_pointer()
        .hover(|s| s.bg(theme::HOVER))
        .tooltip(tooltip(tip))
        .child(icon(path, px(18.), theme::TEXT_SECONDARY))
}

// ---------------------------------------------------------------- left column

/// Ranked Solo: emblem, tier and LP, the LP bar and win rate with W-L.
fn ranked_solo_card(entries: &[LeagueEntryDto]) -> Div {
    let card = card().child(section_header("Ranked Solo"));
    let Some(entry) = entries
        .iter()
        .find(|e| e.queue_type == "RANKED_SOLO_5x5" && e.tier.is_some())
    else {
        return card.child(
            div()
                .flex()
                .items_center()
                .gap(theme::SPACE_3)
                .child(rank_emblem("", px(56.)))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(theme::SPACE_1)
                        .child(
                            div()
                                .text_size(theme::BODY)
                                .font_weight(theme::SEMIBOLD)
                                .text_color(theme::TEXT_HINT)
                                .child("Unranked"),
                        )
                        .child(
                            div()
                                .text_size(theme::META)
                                .text_color(theme::TEXT_SECONDARY)
                                .child("No ranked games this split."),
                        ),
                ),
        );
    };
    let tier = entry.tier.clone().unwrap_or_default();
    let colors = theme::rank_colors(&tier);
    let progress = if is_apex(&tier) {
        1.0
    } else {
        (entry.league_points.clamp(0, 100) as f32) / 100.0
    };
    let games = entry.wins + entry.losses;
    let wr = if games > 0 {
        format!(
            "{:.1}% WR",
            f64::from(entry.wins) / f64::from(games) * 100.0
        )
    } else {
        "No games".to_owned()
    };
    card.child(
        div()
            .flex()
            .items_center()
            .gap(theme::SPACE_3)
            .child(rank_emblem(&tier, px(56.)))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(
                        div()
                            .flex()
                            .items_baseline()
                            .justify_between()
                            .child(
                                div()
                                    .text_size(theme::BODY)
                                    .font_weight(theme::SEMIBOLD)
                                    .text_color(colors.text)
                                    .child(rank_name(entry)),
                            )
                            .child(
                                tabular(div())
                                    .text_size(theme::META)
                                    .text_color(theme::TEXT)
                                    .child(format!("{} LP", entry.league_points)),
                            ),
                    )
                    .child(progress_bar(progress, colors.fill, px(4.)))
                    .child(
                        tabular(div())
                            .flex()
                            .justify_between()
                            .text_size(theme::META)
                            .text_color(theme::TEXT_SECONDARY)
                            .child(wr)
                            .child(format!("{}W - {}L", entry.wins, entry.losses)),
                    ),
            ),
    )
}

/// The other queues as a list: queue glyph, name, rank on the right.
/// Ranked Flex is always listed ("Unranked" without an entry).
fn queues_card(entries: &[LeagueEntryDto]) -> Div {
    let mut others: Vec<&LeagueEntryDto> = entries
        .iter()
        .filter(|e| e.queue_type != "RANKED_SOLO_5x5")
        .collect();
    others.sort_by_key(|e| queue_order(&e.queue_type));
    let mut rows: Vec<(String, Option<&LeagueEntryDto>)> = Vec::new();
    if !others.iter().any(|e| e.queue_type == "RANKED_FLEX_SR") {
        rows.push((queue_label("RANKED_FLEX_SR"), None));
    }
    rows.extend(
        others
            .into_iter()
            .map(|e| (queue_label(&e.queue_type), Some(e))),
    );

    let count = rows.len();
    div()
        .flex()
        .flex_col()
        .bg(theme::SURFACE)
        .border_1()
        .border_color(theme::BORDER)
        .rounded(theme::RADIUS_CARD)
        .children(rows.into_iter().enumerate().map(|(i, (label, entry))| {
            let tier = entry.and_then(|e| e.tier.clone()).unwrap_or_default();
            let colors = theme::rank_colors(&tier);
            let (rank, color) = match entry {
                Some(e) if e.tier.is_some() => (
                    format!("{} {} LP", rank_name(e), e.league_points),
                    colors.text,
                ),
                Some(e) if e.wins + e.losses > 0 => (
                    format!("{}W - {}L", e.wins, e.losses),
                    theme::TEXT_SECONDARY,
                ),
                _ => ("Unranked".to_owned(), theme::TEXT_HINT),
            };
            div()
                .flex()
                .items_center()
                .gap(theme::SPACE_3)
                .h(QUEUE_ROW_HEIGHT)
                .px(theme::SPACE_4)
                .when(i + 1 < count, |d| {
                    d.border_b_1().border_color(theme::BORDER)
                })
                .child(queue_glyph(&tier))
                .child(
                    div()
                        .flex_1()
                        .text_size(theme::BODY)
                        .text_color(theme::TEXT_SECONDARY)
                        .child(label),
                )
                .child(
                    tabular(div())
                        .text_size(theme::BODY)
                        .font_weight(theme::SEMIBOLD)
                        .text_color(color)
                        .child(rank),
                )
        }))
}

/// A 20px queue glyph tinted with the tier color (Riftlight has no queue
/// artwork).
fn queue_glyph(tier: &str) -> Div {
    let colors = theme::rank_colors(tier);
    div()
        .size(px(20.))
        .flex_none()
        .rounded(px(5.))
        .bg(theme::mix(theme::SURFACE, colors.fill, 0.3))
        .border_1()
        .border_color(colors.fill)
}

/// Recently Played With: teammates who shared at least two of the loaded
/// games, with games together and the win rate in them.
fn teammates_card(matches: &[MatchDto], puuid: &str, state: &AppState) -> Div {
    let mates = teammates(matches, puuid);
    let card = card()
        .gap(px(0.))
        .child(section_header("Recently Played With").pb(theme::SPACE_2));
    if mates.is_empty() {
        return card.child(empty_state("No repeat teammates in the loaded games."));
    }
    card.children(mates.iter().take(MAX_TEAMMATES).enumerate().map(|(i, m)| {
        let wr = m.wins as f64 * 100.0 / f64::from(m.games.max(1));
        let games = if m.games == 1 { "Game" } else { "Games" };
        list_row(
            ("search-mate", i),
            avatar(state.champion_image(m.last_champion), &m.riot_id, px(40.)),
            truncate_chars(&m.riot_id, 22),
            format!("{} {games}", m.games),
            format!("{wr:.0}% WR"),
            win_rate_color(wr),
            format!("{}W - {}L", m.wins, m.games - m.wins),
        )
    }))
}

/// Champion Mastery: the highest mastery champions.
fn masteries_card(
    masteries: &[ChampionMasteryDto],
    state: &AppState,
    cx: &Context<SearchPage>,
) -> Div {
    let card = card()
        .gap(px(0.))
        .child(section_header("Champion Mastery").pb(theme::SPACE_2));
    if masteries.is_empty() {
        return card.child(empty_state("No champion mastery yet."));
    }
    card.children(
        masteries
            .iter()
            .take(MAX_MASTERIES)
            .enumerate()
            .map(|(i, m)| {
                let name = state
                    .champion_name(m.champion_id)
                    .unwrap_or("Unknown")
                    .to_owned();
                list_row(
                    ("search-mastery", i),
                    champion_icon(state.champion_image(m.champion_id), &name, px(40.)),
                    name.clone(),
                    format!("Level {}", m.champion_level),
                    format_count(m.champion_points),
                    theme::TEXT,
                    "points".to_owned(),
                )
                .cursor_pointer()
                .hover(|s| s.bg(theme::HOVER))
                .tooltip(tooltip(format!("Open the {name} build")))
                .on_click(open_champion_listener(m.champion_id, cx))
            }),
    )
}

/// LP History tab. Riot's API reports only the current LP.
fn lp_history_card() -> Div {
    card()
        .min_h(px(240.))
        .child(section_header("LP History"))
        .child(
            empty_state(
                "Riot's API only reports current LP, so there is no history for other players.",
            )
            .flex_1(),
        )
}

/// A 50px list row: a 40px image, a name over a detail line, and a value
/// over a detail on the right. The row bleeds into the card's padding so
/// its hover fill spans the card.
fn list_row(
    id: impl Into<gpui::ElementId>,
    image: AnyElement,
    name: String,
    detail: String,
    value: String,
    value_color: gpui::Rgba,
    value_detail: String,
) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .gap(theme::SPACE_3)
        .h(theme::LIST_ROW_HEIGHT)
        .mx(-theme::SPACE_4)
        .px(theme::SPACE_4)
        .child(image)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(
                    div()
                        .text_size(theme::BODY)
                        .font_weight(theme::SEMIBOLD)
                        .text_color(theme::TEXT)
                        .child(name),
                )
                .child(
                    div()
                        .text_size(theme::CAPTION)
                        .text_color(theme::TEXT_SECONDARY)
                        .child(detail),
                ),
        )
        .child(
            tabular(div())
                .flex()
                .flex_col()
                .items_end()
                .child(
                    div()
                        .text_size(theme::META)
                        .font_weight(theme::SEMIBOLD)
                        .text_color(value_color)
                        .child(value),
                )
                .child(
                    div()
                        .text_size(theme::CAPTION)
                        .text_color(theme::TEXT_SECONDARY)
                        .child(value_detail),
                ),
        )
}

/// A 40px champion portrait with a small role glyph in its bottom right
/// corner.
fn champion_portrait(
    state: &AppState,
    champion_id: i64,
    name: &str,
    role: Option<Role>,
) -> AnyElement {
    div()
        .relative()
        .flex_none()
        .size(px(40.))
        .child(champion_icon(
            state.champion_image(champion_id),
            name,
            px(40.),
        ))
        .when_some(role, |d, role| {
            d.child(
                div()
                    .absolute()
                    .right(px(-3.))
                    .bottom(px(-3.))
                    .size(px(16.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(4.))
                    .bg(theme::SHADE10)
                    .child(role_icon(Some(role), px(12.), theme::TEXT)),
            )
        })
        .into_any_element()
}

/// A number cell in `body` text.
fn cell_text(text: String, color: gpui::Rgba) -> Div {
    div()
        .text_size(theme::BODY)
        .font_weight(theme::SEMIBOLD)
        .text_color(color)
        .child(text)
}

/// Click handler that opens a champion's build page.
fn open_champion_listener(
    champion_id: i64,
    cx: &Context<SearchPage>,
) -> impl Fn(&gpui::ClickEvent, &mut Window, &mut gpui::App) + 'static {
    cx.listener(move |page, _, _, cx| {
        page.state
            .update(cx, |state, cx| state.open_champion(champion_id, None, cx));
    })
}

/// A highlighted box that points to Settings for the API key.
fn api_key_notice(
    title: &'static str,
    detail: &'static str,
    id: &'static str,
    cx: &Context<SearchPage>,
) -> Div {
    div()
        .flex()
        .items_center()
        .gap(theme::SPACE_3)
        .p(theme::SPACE_3)
        .bg(theme::alpha(theme::YELLOW, 0.08))
        .border_1()
        .border_color(theme::alpha(theme::YELLOW, 0.35))
        .rounded(theme::RADIUS_SMALL)
        .child(
            div()
                .flex_1()
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(
                    div()
                        .text_size(theme::BODY)
                        .font_weight(theme::SEMIBOLD)
                        .text_color(theme::YELLOW)
                        .child(title),
                )
                .child(
                    div()
                        .text_size(theme::META)
                        .text_color(theme::TEXT_SECONDARY)
                        .child(detail),
                ),
        )
        .child(
            button(id, "Open Settings", ButtonStyle::Secondary)
                .on_click(cx.listener(|page, _, _, cx| page.open_settings(cx))),
        )
}

// ---------------------------------------------------------------- data

/// The searched player's line in one match.
#[derive(Debug, Clone, Copy, PartialEq)]
struct PlayerGame {
    champion_id: i64,
    role: Option<Role>,
    win: bool,
    kills: i64,
    deaths: i64,
    assists: i64,
    cs: i64,
    seconds: i64,
}

/// The searched player's games, remakes left out.
fn player_games(profile: &SummonerProfile) -> Vec<PlayerGame> {
    profile
        .matches
        .iter()
        .filter_map(|m| {
            let me = m
                .info
                .participants
                .iter()
                .find(|p| p.puuid == profile.account.puuid)?;
            let seconds = match_seconds(m);
            (seconds >= REMAKE_MAX_SECS).then(|| PlayerGame {
                champion_id: me.champion_id,
                role: Role::from_team_position(&me.team_position),
                win: me.win,
                kills: i64::from(me.kills),
                deaths: i64::from(me.deaths),
                assists: i64::from(me.assists),
                cs: i64::from(me.total_minions_killed) + i64::from(me.neutral_minions_killed),
                seconds,
            })
        })
        .collect()
}

/// Game length in seconds. Before patch 11.20 `gameDuration` was in
/// milliseconds, and those games have no `gameEndTimestamp`.
fn match_seconds(m: &MatchDto) -> i64 {
    match m.info.game_end_timestamp {
        Some(_) => m.info.game_duration,
        None => m.info.game_duration / 1000,
    }
}

/// Totals of one champion over the loaded games.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct ChampionTotals {
    champion_id: i64,
    /// Role of the most recent game on the champion.
    role: Option<Role>,
    games: u32,
    wins: u32,
    kills: i64,
    deaths: i64,
    assists: i64,
    cs: i64,
    seconds: i64,
}

impl ChampionTotals {
    fn win_rate(&self) -> f64 {
        f64::from(self.wins) * 100.0 / f64::from(self.games.max(1))
    }

    /// (K + A) / D, `None` without deaths.
    fn kda(&self) -> Option<f64> {
        (self.deaths > 0).then(|| (self.kills + self.assists) as f64 / self.deaths as f64)
    }

    fn cs_per_minute(&self) -> f64 {
        if self.seconds > 0 {
            self.cs as f64 * 60.0 / self.seconds as f64
        } else {
            0.0
        }
    }
}

/// Per-champion totals, most played first (ties: more wins, then id).
/// `games` is newest first, so the first game sets the role.
fn champion_pool(games: &[PlayerGame]) -> Vec<ChampionTotals> {
    let mut by_champion: HashMap<i64, ChampionTotals> = HashMap::new();
    for g in games {
        let c = by_champion
            .entry(g.champion_id)
            .or_insert_with(|| ChampionTotals {
                champion_id: g.champion_id,
                role: g.role,
                ..ChampionTotals::default()
            });
        c.games += 1;
        c.wins += u32::from(g.win);
        c.kills += g.kills;
        c.deaths += g.deaths;
        c.assists += g.assists;
        c.cs += g.cs;
        c.seconds += g.seconds;
    }
    let mut pool: Vec<_> = by_champion.into_values().collect();
    pool.sort_by(|a, b| {
        b.games
            .cmp(&a.games)
            .then(b.wins.cmp(&a.wins))
            .then(a.champion_id.cmp(&b.champion_id))
    });
    pool
}

/// A teammate from the loaded games.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Teammate {
    riot_id: String,
    games: u32,
    wins: u32,
    /// Champion of the most recent game together, for the avatar.
    last_champion: i64,
}

/// Teammates in at least two of `matches` (remakes left out), most games
/// first, then most wins, then name.
fn teammates(matches: &[MatchDto], puuid: &str) -> Vec<Teammate> {
    let mut by_puuid: HashMap<&str, Teammate> = HashMap::new();
    for m in matches
        .iter()
        .filter(|m| match_seconds(m) >= REMAKE_MAX_SECS)
    {
        let Some(me) = m.info.participants.iter().find(|p| p.puuid == puuid) else {
            continue;
        };
        for p in m
            .info
            .participants
            .iter()
            .filter(|p| p.team_id == me.team_id && p.puuid != puuid && !p.puuid.is_empty())
        {
            let Some(name) = p.riot_id_game_name.as_deref().filter(|n| !n.is_empty()) else {
                continue;
            };
            let riot_id = match p.riot_id_tagline.as_deref().filter(|t| !t.is_empty()) {
                Some(tag) => format!("{name}#{tag}"),
                None => name.to_owned(),
            };
            let mate = by_puuid.entry(&p.puuid).or_insert_with(|| Teammate {
                riot_id,
                games: 0,
                wins: 0,
                last_champion: p.champion_id,
            });
            mate.games += 1;
            mate.wins += u32::from(me.win);
        }
    }
    let mut mates: Vec<_> = by_puuid.into_values().filter(|m| m.games >= 2).collect();
    mates.sort_by(|a, b| {
        b.games
            .cmp(&a.games)
            .then(b.wins.cmp(&a.wins))
            .then(a.riot_id.cmp(&b.riot_id))
    });
    mates
}

// ---------------------------------------------------------------- helpers

/// `Name#TAG` from an account, `None` when it has no Riot ID.
fn riot_id_text(account: &AccountDto) -> Option<String> {
    let name = account.game_name.as_deref().filter(|n| !n.is_empty())?;
    Some(
        match account.tag_line.as_deref().filter(|t| !t.is_empty()) {
            Some(tag) => format!("{name}#{tag}"),
            None => name.to_owned(),
        },
    )
}

/// Splits `Name#TAG` into `("Name", "#TAG")` for two-tone display.
fn split_riot_id(riot_id: &str) -> (&str, &str) {
    match riot_id.rfind('#') {
        Some(i) => riot_id.split_at(i),
        None => (riot_id, ""),
    }
}

/// True when an error text points at a missing, invalid or expired key.
/// Matches the engine's missing-key message and the Riot API client's 401
/// and 403 messages.
fn is_api_key_error(error: &str) -> bool {
    let lower = error.to_ascii_lowercase();
    lower.contains("api key") || lower.contains("(401)") || lower.contains("(403)")
}

/// Master and above have no divisions.
fn is_apex(tier: &str) -> bool {
    matches!(
        tier.to_ascii_uppercase().as_str(),
        "MASTER" | "GRANDMASTER" | "CHALLENGER"
    )
}

/// "Emerald 3", or "Master" for apex tiers.
fn rank_name(entry: &LeagueEntryDto) -> String {
    let tier = entry.tier.as_deref().unwrap_or_default();
    let mut name = tier.to_lowercase();
    if let Some(first) = name.get_mut(0..1) {
        first.make_ascii_uppercase();
    }
    if is_apex(tier) {
        return name;
    }
    match entry.rank.as_deref().map(division_number) {
        Some(Some(division)) => format!("{name} {division}"),
        _ => name,
    }
}

/// League-v4 division ("I" to "IV") as a number.
fn division_number(rank: &str) -> Option<u8> {
    match rank {
        "I" => Some(1),
        "II" => Some(2),
        "III" => Some(3),
        "IV" => Some(4),
        _ => None,
    }
}

fn win_rate_color(wr: f64) -> gpui::Rgba {
    if wr >= 50.0 { theme::WIN } else { theme::LOSS }
}

/// Sort key that puts solo queue before flex and other queues.
fn queue_order(queue_type: &str) -> u8 {
    match queue_type {
        "RANKED_SOLO_5x5" => 0,
        "RANKED_FLEX_SR" => 1,
        _ => 2,
    }
}

/// Display name of a league-v4 queue type.
fn queue_label(queue_type: &str) -> String {
    match queue_type {
        "RANKED_SOLO_5x5" => "Ranked Solo".to_owned(),
        "RANKED_FLEX_SR" => "Ranked Flex".to_owned(),
        "RANKED_FLEX_TT" => "Ranked Flex 3v3".to_owned(),
        "CHERRY" => "Arena".to_owned(),
        other => other.to_owned(),
    }
}

/// The region name players use for a platform (as in the League client).
fn platform_short(platform: Platform) -> SharedString {
    SharedString::new_static(match platform {
        Platform::Na1 => "NA",
        Platform::Euw1 => "EUW",
        Platform::Eun1 => "EUNE",
        Platform::Kr => "KR",
        Platform::Jp1 => "JP",
        Platform::Br1 => "BR",
        Platform::La1 => "LAN",
        Platform::La2 => "LAS",
        Platform::Oc1 => "OCE",
        Platform::Tr1 => "TR",
        Platform::Ru => "RU",
        Platform::Ph2 => "PH",
        Platform::Sg2 => "SEA",
        Platform::Th2 => "TH",
        Platform::Tw2 => "TW",
        Platform::Vn2 => "VN",
        Platform::Me1 => "ME",
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use rl_engine::riot_api::dto::{InfoDto, MetadataDto, ParticipantDto};

    #[test]
    fn riot_id_helpers() {
        assert_eq!(split_riot_id("Name#TAG"), ("Name", "#TAG"));
        assert_eq!(split_riot_id("NoTag"), ("NoTag", ""));
        let account = AccountDto {
            puuid: "p".into(),
            game_name: Some("Name".into()),
            tag_line: Some("EUW".into()),
        };
        assert_eq!(riot_id_text(&account).as_deref(), Some("Name#EUW"));
    }

    #[test]
    fn key_errors() {
        assert!(is_api_key_error(
            "Add a Riot API key in settings to use this feature."
        ));
        assert!(is_api_key_error(
            "Riot API refused the key for x (403). ..."
        ));
        assert!(!is_api_key_error("No player named A#B was found."));
    }

    #[test]
    fn rank_names() {
        let entry = |tier: &str, rank: &str| LeagueEntryDto {
            tier: Some(tier.into()),
            rank: Some(rank.into()),
            ..LeagueEntryDto::default()
        };
        assert_eq!(rank_name(&entry("EMERALD", "III")), "Emerald 3");
        assert_eq!(rank_name(&entry("MASTER", "I")), "Master");
        assert_eq!(rank_name(&entry("GOLD", "")), "Gold");
    }

    fn participant(puuid: &str, team: i32, champion: i64, win: bool) -> ParticipantDto {
        ParticipantDto {
            puuid: puuid.into(),
            riot_id_game_name: Some(puuid.to_uppercase()),
            riot_id_tagline: Some("T".into()),
            team_id: team,
            champion_id: champion,
            win,
            kills: 4,
            deaths: 2,
            assists: 6,
            ..ParticipantDto::default()
        }
    }

    fn game(win: bool, mate: &str, seconds: i64) -> MatchDto {
        MatchDto {
            metadata: MetadataDto {
                match_id: "EUW1_1".into(),
                data_version: None,
                participants: Vec::new(),
            },
            info: InfoDto {
                game_duration: seconds,
                game_end_timestamp: Some(1),
                participants: vec![
                    participant("me", 100, 1, win),
                    participant(mate, 100, 2, win),
                    participant("enemy", 200, 3, !win),
                ],
                ..InfoDto::default()
            },
        }
    }

    #[test]
    fn teammates_need_two_games() {
        let matches = [
            game(true, "a", 1_800),
            game(false, "a", 1_700),
            game(true, "b", 1_600),
            // A remake does not count.
            game(true, "b", 200),
        ];
        let mates = teammates(&matches, "me");
        assert_eq!(mates.len(), 1);
        assert_eq!(mates[0].riot_id, "A#T");
        assert_eq!((mates[0].games, mates[0].wins), (2, 1));
    }

    #[test]
    fn pool_totals() {
        let g = |champion_id, win| PlayerGame {
            champion_id,
            role: None,
            win,
            kills: 3,
            deaths: 1,
            assists: 3,
            cs: 200,
            seconds: 1_200,
        };
        let pool = champion_pool(&[g(5, true), g(7, false), g(7, true)]);
        assert_eq!(pool[0].champion_id, 7);
        assert_eq!(pool[0].games, 2);
        assert_eq!(pool[0].win_rate(), 50.0);
        assert_eq!(pool[0].kda(), Some(6.0));
        assert_eq!(pool[0].cs_per_minute(), 10.0);
    }
}
