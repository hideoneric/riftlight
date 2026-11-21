//! Champions: the tier list table and the champion detail panel.
//!
//! - Tier list: role tabs (All and the five roles), a name search
//!   ([`TextInput`]) and a table with rank, champion, tier, win rate, pick
//!   rate, ban rate and games. Clicking a column header sorts by it;
//!   clicking it again flips the direction. "All" merges the five role
//!   lists and ranks them by tier score. Enter in the search box opens the
//!   first row.
//! - The page requests all five roles' tier lists itself: on first show,
//!   when the patch changes, every [`RELOAD_EVERY_MATCHES`] matches the
//!   crawler stores, when a crawl ends, and on "Refresh".
//! - Clicking a row calls `AppState::open_champion`, which loads a
//!   `ChampionBuildView`. The detail panel replaces the table until "Back
//!   to tier list": header (portrait, name, title, role tabs for roles that
//!   have tier list data, tier badge, stat strip), the build
//!   ([`build_widget::build_card`]), abilities from Data Dragon (passive
//!   and Q/W/E/R with HTML stripped), and the best and worst matchups by
//!   win rate with their game counts.
//! - Without statistics, both views explain how to get them (Riot API key
//!   and crawler in Settings) and show the crawler's progress.

use gpui::{
    AnyElement, Context, Div, Entity, IntoElement, Render, Rgba, SharedString, Stateful,
    Subscription, Window, div, prelude::*, px, relative,
};
use rl_engine::Command;
use rl_engine::ddragon::ImageKind;
use rl_engine::stats::{CrawlProgress, CrawlState, Matchup, Role, Skill, TierEntry};

use crate::components::{
    ButtonStyle, TextInput, TextInputEvent, button, card, champion_icon, empty_state, item_icon,
    section_header, skeleton, stat_pill, tier_badge,
};
use crate::state::AppState;
use crate::theme;
use crate::views::Page;
use crate::views::build_widget::{self, format_count, format_percent, key_color, strip_html};

/// Reload the tier lists after the crawler stored this many more matches.
const RELOAD_EVERY_MATCHES: usize = 250;
/// Matchups with fewer games are left out of best and worst.
const MIN_MATCHUP_GAMES: u32 = 5;
/// Matchups shown in each of the best and worst lists.
const MATCHUPS_SHOWN: usize = 5;

/// Role filter tabs; `None` is "All".
const ROLE_TABS: [Option<Role>; 6] = [
    None,
    Some(Role::Top),
    Some(Role::Jungle),
    Some(Role::Middle),
    Some(Role::Bottom),
    Some(Role::Utility),
];

const COL_RANK: f32 = 44.;
const COL_TIER: f32 = 56.;
const COL_NUMBER: f32 = 88.;

/// Short role name for tabs and labels.
fn role_label(role: Option<Role>) -> &'static str {
    match role {
        None => "All",
        Some(Role::Top) => "Top",
        Some(Role::Jungle) => "Jungle",
        Some(Role::Middle) => "Mid",
        Some(Role::Bottom) => "Bot",
        Some(Role::Utility) => "Support",
    }
}

fn role_index(role: Option<Role>) -> usize {
    ROLE_TABS.iter().position(|r| *r == role).unwrap_or(0)
}

/// Table column to sort by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SortKey {
    Rank,
    Champion,
    Tier,
    WinRate,
    PickRate,
    BanRate,
    Games,
}

impl SortKey {
    fn label(self) -> &'static str {
        match self {
            SortKey::Rank => "Rank",
            SortKey::Champion => "Champion",
            SortKey::Tier => "Tier",
            SortKey::WinRate => "Win rate",
            SortKey::PickRate => "Pick rate",
            SortKey::BanRate => "Ban rate",
            SortKey::Games => "Games",
        }
    }

    fn id(self) -> &'static str {
        match self {
            SortKey::Rank => "champions-sort-rank",
            SortKey::Champion => "champions-sort-champion",
            SortKey::Tier => "champions-sort-tier",
            SortKey::WinRate => "champions-sort-win-rate",
            SortKey::PickRate => "champions-sort-pick-rate",
            SortKey::BanRate => "champions-sort-ban-rate",
            SortKey::Games => "champions-sort-games",
        }
    }

    /// Direction of the first click: numbers start high, rank, name and
    /// tier start at the top of the list.
    fn starts_descending(self) -> bool {
        matches!(
            self,
            SortKey::WinRate | SortKey::PickRate | SortKey::BanRate | SortKey::Games
        )
    }
}

/// One table row: a champion in a role.
#[derive(Debug, Clone)]
struct Row {
    /// Position in the role list, or by score across roles for "All".
    rank: u32,
    role: Role,
    entry: TierEntry,
    name: String,
}

/// When the tier lists were last requested: patch, crawler match bucket,
/// and whether the crawl had ended.
type ReloadKey = (Option<String>, usize, bool);

/// The Champions page.
pub struct ChampionsPage {
    state: Entity<AppState>,
    _observe: Subscription,
    search: Entity<TextInput>,
    _search_events: Subscription,
    /// Role tab; `None` is "All".
    role: Option<Role>,
    sort: SortKey,
    descending: bool,
    /// The selection whose detail panel the user closed. The panel shows
    /// whenever `state.champion.selected` differs from this.
    closed: Option<(i64, Option<Role>)>,
    /// Inputs of the last tier list request, `None` to request again.
    requested: Option<ReloadKey>,
}

impl ChampionsPage {
    /// Creates the page. Called once by `Pages::new`.
    pub fn new(state: Entity<AppState>, cx: &mut Context<Self>) -> Self {
        let _observe = cx.observe(&state, |_, _, cx| cx.notify());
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
            sort: SortKey::Rank,
            descending: false,
            closed: None,
            requested: None,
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

    fn set_sort(&mut self, key: SortKey, cx: &mut Context<Self>) {
        if self.sort == key {
            self.descending = !self.descending;
        } else {
            self.sort = key;
            self.descending = key.starts_descending();
        }
        cx.notify();
    }

    fn open(&mut self, champion_id: i64, role: Option<Role>, cx: &mut Context<Self>) {
        self.closed = None;
        self.state
            .update(cx, |state, cx| state.open_champion(champion_id, role, cx));
    }

    fn open_first_match(&mut self, cx: &mut Context<Self>) {
        let query = self.search.read(cx).text().to_owned();
        let first = table_rows(
            self.state.read(cx),
            self.role,
            &query,
            self.sort,
            self.descending,
        )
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

    // ------------------------------------------------------------ tier list

    fn render_tier_list(&self, cx: &Context<Self>) -> Div {
        let state = self.state.read(cx);
        let query = self.search.read(cx).text().to_owned();
        let rows = table_rows(state, self.role, &query, self.sort, self.descending);
        let loading = match self.role {
            Some(role) => state.tier_lists_loading.contains(&role),
            None => !state.tier_lists_loading.is_empty(),
        };
        let patch = state.tier_lists.values().find_map(|l| l.patch.clone());

        let tabs = div()
            .flex()
            .gap(theme::SPACE_1)
            .children(ROLE_TABS.iter().map(|&role| {
                tab(
                    ("champions-role", role_index(role)),
                    role_label(role),
                    role == self.role,
                )
                .on_click(cx.listener(move |page, _, _, cx| {
                    page.role = role;
                    cx.notify();
                }))
            }));
        let controls = div()
            .flex()
            .items_center()
            .gap(theme::SPACE_2)
            .child(div().w(px(220.)).child(self.search.clone()))
            .child(
                button("champions-refresh", "Refresh", ButtonStyle::Ghost).on_click(cx.listener(
                    |page, _, _, cx| {
                        page.requested = None;
                        cx.notify();
                    },
                )),
            );

        let mut status = Vec::new();
        if let Some(patch) = &patch {
            status.push(format!("Patch {patch} ranked solo statistics"));
        }
        if let Some(progress) = state.crawler.as_ref().filter(|p| crawl_running(p)) {
            status.push(crawl_summary(progress));
        }

        let body: AnyElement = if !has_stats(state) && all_loaded(state) {
            stats_help(state, "No statistics yet", cx).into_any_element()
        } else if rows.is_empty() && loading {
            table_skeleton().into_any_element()
        } else if rows.is_empty() {
            let text = if query.trim().is_empty() {
                format!(
                    "No champion has enough games in {} yet.",
                    role_label(self.role)
                )
            } else {
                format!("No champion matches \"{}\".", query.trim())
            };
            card().child(empty_state(text)).into_any_element()
        } else {
            self.table(rows, cx).into_any_element()
        };

        div()
            .flex()
            .flex_col()
            .gap(theme::SPACE_4)
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap(theme::SPACE_3)
                    .child(tabs)
                    .child(controls),
            )
            .when(!status.is_empty(), |d| {
                d.child(
                    div()
                        .text_size(theme::META)
                        .text_color(theme::TEXT_SECONDARY)
                        .child(status.join(". ")),
                )
            })
            .child(body)
    }

    fn table(&self, rows: Vec<Row>, cx: &Context<Self>) -> Div {
        let state = self.state.read(cx);
        let show_role = self.role.is_none();
        let header = div()
            .flex()
            .items_center()
            .h(px(34.))
            .px(theme::SPACE_3)
            .bg(theme::RAISED)
            .child(self.header_cell(SortKey::Rank, px(COL_RANK), cx))
            .child(self.header_cell(SortKey::Champion, px(0.), cx).flex_1())
            .child(self.header_cell(SortKey::Tier, px(COL_TIER), cx))
            .child(self.header_cell(SortKey::WinRate, px(COL_NUMBER), cx))
            .child(self.header_cell(SortKey::PickRate, px(COL_NUMBER), cx))
            .child(self.header_cell(SortKey::BanRate, px(COL_NUMBER), cx))
            .child(self.header_cell(SortKey::Games, px(COL_NUMBER), cx));

        let body = rows.into_iter().enumerate().map(|(i, row)| {
            let champion_id = row.entry.stats.champion_id;
            let role = row.role;
            let stats = row.entry.stats;
            div()
                .id(("champions-row", i))
                .flex()
                .items_center()
                .h(px(52.))
                .px(theme::SPACE_3)
                .border_t_1()
                .border_color(theme::BORDER)
                .cursor_pointer()
                .hover(|s| s.bg(theme::HOVER))
                .on_click(cx.listener(move |page, _, _, cx| page.open(champion_id, Some(role), cx)))
                .child(
                    div()
                        .w(px(COL_RANK))
                        .flex_none()
                        .text_size(theme::META)
                        .text_color(theme::TEXT_SECONDARY)
                        .child(row.rank.to_string()),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .items_center()
                        .gap(theme::SPACE_3)
                        .child(champion_icon(
                            state.champion_image(champion_id),
                            &row.name,
                            px(32.),
                        ))
                        .child(
                            div()
                                .min_w_0()
                                .truncate()
                                .text_size(theme::BODY)
                                .font_weight(theme::SEMIBOLD)
                                .text_color(theme::TEXT)
                                .child(row.name),
                        )
                        .when(show_role, |d| {
                            d.child(
                                div()
                                    .flex_none()
                                    .text_size(theme::CAPTION)
                                    .text_color(theme::TEXT_HINT)
                                    .child(role_label(Some(role))),
                            )
                        }),
                )
                .child(
                    div()
                        .w(px(COL_TIER))
                        .flex_none()
                        .flex()
                        .justify_center()
                        .child(tier_badge(row.entry.tier, px(24.))),
                )
                .child(number_cell(
                    format_percent(stats.win_rate),
                    win_rate_color(stats.win_rate),
                ))
                .child(number_cell(format_percent(stats.pick_rate), theme::TEXT))
                .child(number_cell(format_percent(stats.ban_rate), theme::TEXT))
                .child(number_cell(
                    format_count(u64::from(stats.games)),
                    theme::TEXT_SECONDARY,
                ))
        });

        card()
            .p(px(0.))
            .gap(px(0.))
            .overflow_hidden()
            .child(header)
            .children(body)
    }

    fn header_cell(&self, key: SortKey, width: gpui::Pixels, cx: &Context<Self>) -> Stateful<Div> {
        let active = self.sort == key;
        let label = if active {
            let arrow = if self.descending { "↓" } else { "↑" };
            format!("{} {arrow}", key.label().to_uppercase())
        } else {
            key.label().to_uppercase()
        };
        let numeric = !matches!(key, SortKey::Rank | SortKey::Champion);
        div()
            .id(key.id())
            .flex_none()
            .when(width > px(0.), |d| d.w(width))
            .flex()
            .when(numeric, |d| d.justify_center())
            .text_size(theme::MICRO)
            .font_weight(theme::SEMIBOLD)
            .text_color(if active {
                theme::TEXT
            } else {
                theme::TEXT_LABEL
            })
            .cursor_pointer()
            .hover(|s| s.text_color(theme::TEXT))
            .on_click(cx.listener(move |page, _, _, cx| page.set_sort(key, cx)))
            .child(label)
    }

    // ------------------------------------------------------------ detail

    fn render_detail(&self, champion_id: i64, cx: &Context<Self>) -> Div {
        let state = self.state.read(cx);
        let selected_role = state.champion.selected.and_then(|(_, role)| role);
        let view = state
            .champion
            .build
            .as_deref()
            .filter(|v| v.champion_id == champion_id && !state.champion.loading);
        let role = view.and_then(|v| v.role).or(selected_role);

        let static_champion = state
            .static_data
            .as_deref()
            .and_then(|d| d.champion(champion_id));
        let name = static_champion
            .map(|c| c.name.clone())
            .unwrap_or_else(|| format!("Champion {champion_id}"));
        let title = view
            .and_then(|v| v.detail.as_ref())
            .map(|d| d.title.clone())
            .or_else(|| static_champion.map(|c| c.title.clone()))
            .unwrap_or_default();

        let back = div().flex().child(
            button("champions-back", "Back to tier list", ButtonStyle::Ghost)
                .on_click(cx.listener(|page, _, _, cx| page.close_detail(cx))),
        );

        let header = self.detail_header(champion_id, &name, &title, role, cx);

        let mut column = div()
            .flex()
            .flex_col()
            .gap(theme::SPACE_4)
            .child(back)
            .child(header);

        let Some(view) = view else {
            return column.child(detail_skeleton());
        };

        // Build.
        column = match &view.build {
            Some(build) => {
                let summary = if view.from_override {
                    "Your custom build".to_owned()
                } else if build.games > 0 {
                    format!(
                        "{} games, {} win rate",
                        format_count(u64::from(build.games)),
                        format_percent(build.win_rate)
                    )
                } else {
                    String::new()
                };
                column.child(
                    card()
                        .child(
                            section_header(format!("{name} {} build", role_label(role)))
                                .child(meta_text(summary)),
                        )
                        .child(build_widget::build_card("champions-build", build, state)),
                )
            }
            None => {
                let title = if has_stats(state) {
                    format!("Not enough games for {name} in {} yet", role_label(role))
                } else {
                    "No statistics yet".to_owned()
                };
                column.child(stats_help(state, title, cx))
            }
        };

        // Abilities.
        let abilities = match view.detail.as_deref() {
            Some(detail) => {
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
                    .child(section_header("Abilities"))
                    .child(passive)
                    .children(spells)
            }
            None => card().child(section_header("Abilities")).child(empty_state(
                "Ability details are not available. Data Dragon could not be reached.",
            )),
        };
        column = column.child(abilities);

        // Matchups.
        column.child(self.matchups(&name, role, &view.matchups, cx))
    }

    fn detail_header(
        &self,
        champion_id: i64,
        name: &str,
        title: &str,
        role: Option<Role>,
        cx: &Context<Self>,
    ) -> Div {
        let state = self.state.read(cx);
        let roles: Vec<Role> = Role::ALL
            .into_iter()
            .filter(|r| tier_entry(state, champion_id, *r).is_some())
            .collect();
        let entry = role.and_then(|r| tier_entry(state, champion_id, r));
        let aggregate = state
            .champion
            .build
            .as_deref()
            .filter(|v| v.champion_id == champion_id && !state.champion.loading)
            .and_then(|v| v.aggregate.as_ref());

        let role_tabs = div()
            .flex()
            .flex_wrap()
            .gap(theme::SPACE_1)
            .children(roles.iter().map(|&r| {
                tab(
                    ("champions-detail-role", role_index(Some(r))),
                    role_label(Some(r)),
                    Some(r) == role,
                )
                .on_click(cx.listener(move |page, _, _, cx| page.open(champion_id, Some(r), cx)))
            }));

        let mut header = card().child(
            div()
                .flex()
                .items_center()
                .gap(theme::SPACE_4)
                .child(champion_icon(
                    state.champion_image(champion_id),
                    name,
                    px(64.),
                ))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(theme::SPACE_2)
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .items_baseline()
                                .gap(theme::SPACE_2)
                                .child(
                                    div()
                                        .text_size(theme::TITLE)
                                        .font_weight(theme::SEMIBOLD)
                                        .text_color(theme::TEXT)
                                        .child(name.to_owned()),
                                )
                                .child(
                                    div()
                                        .text_size(theme::BODY)
                                        .text_color(theme::TEXT_SECONDARY)
                                        .child(title.to_owned()),
                                ),
                        )
                        .child(role_tabs),
                )
                .when_some(entry, |d, entry| d.child(tier_badge(entry.tier, px(40.)))),
        );
        if let Some(aggregate) = aggregate {
            let stats = aggregate.stats;
            header = header.child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(theme::SPACE_2)
                    .child(stat_pill("Win rate", format_percent(stats.win_rate)))
                    .child(stat_pill("Pick rate", format_percent(stats.pick_rate)))
                    .child(stat_pill("Ban rate", format_percent(stats.ban_rate)))
                    .child(stat_pill("Games", format_count(u64::from(stats.games))))
                    .child(stat_pill("Patch", aggregate.patch.clone())),
            );
        }
        header
    }

    fn matchups(
        &self,
        name: &str,
        role: Option<Role>,
        matchups: &[Matchup],
        cx: &Context<Self>,
    ) -> Div {
        let state = self.state.read(cx);
        let header = section_header("Matchups").child(meta_text(format!(
            "Lane opponents with {MIN_MATCHUP_GAMES}+ games"
        )));
        if matchups.is_empty() {
            return card()
                .child(header)
                .child(empty_state("No matchup data for this role yet."));
        }
        let (best, worst) = split_matchups(matchups, MIN_MATCHUP_GAMES, MATCHUPS_SHOWN);
        if best.is_empty() {
            return card().child(header).child(empty_state(format!(
                "No lane opponent has {MIN_MATCHUP_GAMES} or more games against {name} yet."
            )));
        }
        let column = |title: &'static str, part: &'static str, list: Vec<Matchup>| {
            div()
                .flex_1()
                .min_w(px(280.))
                .flex()
                .flex_col()
                .gap(theme::SPACE_1)
                .child(
                    div()
                        .text_size(theme::BODY)
                        .font_weight(theme::SEMIBOLD)
                        .text_color(theme::TEXT)
                        .pb(theme::SPACE_1)
                        .child(title),
                )
                .when(list.is_empty(), |d| {
                    d.child(meta_text("Not enough opponents yet."))
                })
                .children(list.into_iter().enumerate().map(|(i, m)| {
                    let opponent = m.opponent_champion_id;
                    let opponent_name = state
                        .champion_name(opponent)
                        .map(str::to_owned)
                        .unwrap_or_else(|| format!("Champion {opponent}"));
                    div()
                        .id((part, i))
                        .flex()
                        .items_center()
                        .gap(theme::SPACE_3)
                        .h(px(44.))
                        .px(theme::SPACE_2)
                        .rounded(theme::RADIUS_SMALL)
                        .cursor_pointer()
                        .hover(|s| s.bg(theme::HOVER))
                        .on_click(cx.listener(move |page, _, _, cx| page.open(opponent, role, cx)))
                        .child(champion_icon(
                            state.champion_image(opponent),
                            &opponent_name,
                            px(32.),
                        ))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_size(theme::BODY)
                                .font_weight(theme::SEMIBOLD)
                                .text_color(theme::TEXT)
                                .child(opponent_name),
                        )
                        .child(
                            div()
                                .flex_none()
                                .text_size(theme::BODY)
                                .font_weight(theme::SEMIBOLD)
                                .text_color(win_rate_color(m.win_rate))
                                .child(format_percent(m.win_rate)),
                        )
                        .child(
                            div()
                                .w(px(80.))
                                .flex_none()
                                .text_right()
                                .text_size(theme::CAPTION)
                                .text_color(theme::TEXT_SECONDARY)
                                .child(format!("{} games", format_count(u64::from(m.games)))),
                        )
                }))
        };
        card().child(header).child(
            div()
                .flex()
                .flex_wrap()
                .gap(theme::SPACE_6)
                .child(column("Best matchups", "champions-matchup-best", best))
                .child(column("Worst matchups", "champions-matchup-worst", worst)),
        )
    }
}

impl Render for ChampionsPage {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.ensure_tier_lists(cx);
        let state = self.state.read(cx);
        // A new request (from this page or another one) reopens the panel.
        if state.champion.loading {
            self.closed = None;
        }
        let selected = state.champion.selected;
        let content = match selected {
            Some(selection) if Some(selection) != self.closed => {
                self.render_detail(selection.0, cx)
            }
            _ => self.render_tier_list(cx),
        };
        div().flex().flex_col().child(content)
    }
}

// ---------------------------------------------------------------- data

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
    (state.patch(), bucket, ended)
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

/// Rows for the table: the role's list (or every role's, ranked by score,
/// for "All"), filtered by `query` and sorted.
fn table_rows(
    state: &AppState,
    role: Option<Role>,
    query: &str,
    sort: SortKey,
    descending: bool,
) -> Vec<Row> {
    let roles: &[Role] = match &role {
        Some(role) => std::slice::from_ref(role),
        None => &Role::ALL,
    };
    let mut rows: Vec<Row> = roles
        .iter()
        .filter_map(|&role| Some((role, state.tier_lists.get(&role)?)))
        .flat_map(|(role, list)| {
            list.entries.iter().map(move |entry| Row {
                rank: entry.rank,
                role,
                entry: *entry,
                name: String::new(),
            })
        })
        .collect();
    if role.is_none() {
        rank_by_score(&mut rows);
    }
    let needle = normalize(query);
    rows.retain_mut(|row| {
        row.name = state
            .champion_name(row.entry.stats.champion_id)
            .map(str::to_owned)
            .unwrap_or_else(|| format!("Champion {}", row.entry.stats.champion_id));
        needle.is_empty() || normalize(&row.name).contains(&needle)
    });
    sort_rows(&mut rows, sort, descending);
    rows
}

/// Sorts by tier score, best first, and renumbers the ranks from 1.
fn rank_by_score(rows: &mut [Row]) {
    rows.sort_by(|a, b| b.entry.score.total_cmp(&a.entry.score));
    for (i, row) in rows.iter_mut().enumerate() {
        row.rank = u32::try_from(i + 1).unwrap_or(u32::MAX);
    }
}

/// Lowercase letters and digits only, so "kaisa" finds "Kai'Sa" and
/// "drmundo" finds "Dr. Mundo".
fn normalize(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// Sorts rows by `key`; ties keep rank order.
fn sort_rows(rows: &mut [Row], key: SortKey, descending: bool) {
    rows.sort_by(|a, b| {
        let (x, y) = (&a.entry, &b.entry);
        let order = match key {
            SortKey::Rank => a.rank.cmp(&b.rank),
            SortKey::Champion => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
            // `TierGrade` orders S+ first; within a grade, higher score first.
            SortKey::Tier => x.tier.cmp(&y.tier).then(y.score.total_cmp(&x.score)),
            SortKey::WinRate => x.stats.win_rate.total_cmp(&y.stats.win_rate),
            SortKey::PickRate => x.stats.pick_rate.total_cmp(&y.stats.pick_rate),
            SortKey::BanRate => x.stats.ban_rate.total_cmp(&y.stats.ban_rate),
            SortKey::Games => x.stats.games.cmp(&y.stats.games),
        };
        let order = if descending { order.reverse() } else { order };
        order.then(a.rank.cmp(&b.rank))
    });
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

// ---------------------------------------------------------------- pieces

/// A role tab: secondary text, raised fill when selected.
fn tab(id: impl Into<gpui::ElementId>, label: &'static str, selected: bool) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .h(px(30.))
        .px(theme::SPACE_3)
        .rounded(theme::RADIUS_SMALL)
        .text_size(theme::META)
        .font_weight(theme::MEDIUM)
        .cursor_pointer()
        .when(selected, |d| d.bg(theme::HOVER).text_color(theme::TEXT))
        .when(!selected, |d| {
            d.text_color(theme::TEXT_SECONDARY)
                .hover(|s| s.bg(theme::RAISED).text_color(theme::TEXT))
        })
        .child(label)
}

fn number_cell(text: String, color: Rgba) -> Div {
    div()
        .w(px(COL_NUMBER))
        .flex_none()
        .text_center()
        .text_size(theme::BODY)
        .text_color(color)
        .child(text)
}

fn meta_text(text: impl Into<SharedString>) -> Div {
    div()
        .text_size(theme::META)
        .text_color(theme::TEXT_SECONDARY)
        .child(text.into())
}

/// Win color at 51% and up, loss color at 49% and below.
fn win_rate_color(win_rate: f64) -> Rgba {
    if win_rate >= 0.51 {
        theme::WIN
    } else if win_rate <= 0.49 {
        theme::LOSS
    } else {
        theme::TEXT
    }
}

fn table_skeleton() -> Div {
    card().children((0..8).map(|_| {
        div()
            .flex()
            .items_center()
            .gap(theme::SPACE_3)
            .child(skeleton(px(32.), px(32.)))
            .child(skeleton(px(180.), px(14.)))
            .child(div().flex_1())
            .child(skeleton(px(320.), px(14.)))
    }))
}

fn detail_skeleton() -> Div {
    div()
        .flex()
        .flex_col()
        .gap(theme::SPACE_4)
        .child(
            card()
                .child(skeleton(px(200.), px(18.)))
                .child(skeleton(px(600.), px(220.)))
                .child(skeleton(px(420.), px(90.))),
        )
        .child(
            card()
                .child(skeleton(px(160.), px(18.)))
                .children((0..5).map(|_| skeleton(px(600.), px(40.)))),
        )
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
        .py(theme::SPACE_1)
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
