//! Home: the logged-in player's profile (UI_REFERENCE "Home / profile").
//!
//! - Not connected: a "waiting for the League client" card that lists what
//!   Riftlight does once a client is found, with Refresh and Settings
//!   buttons.
//! - Connected: a page header (64px round profile icon with the level under
//!   it, Riot ID as `name` primary and `#tag` secondary, a copy button on
//!   the right), then the tabs Overview, Champion Pool and LP History.
//!   - Overview: a fixed 320px left column with the Ranked Solo card (emblem,
//!     LP bar, W/L and an LP History area), a list of the other queues and
//!     Champion Performance; the right column shows the last end of game
//!     summary as a team table (match detail style) when there is one, then
//!     the match cards of the last 20 games, newest first.
//!   - Champion Pool: a sortable table of the champions in the loaded games.
//!   - LP History: a full-width card. The engine reports no LP history, so
//!     it shows the empty state.
//!
//! Everything is computed from `AppState` on each render. The data set is
//! at most 20 games, so there is nothing worth caching. The reference's
//! "Recently Played With" card is left out: the LCU match history lists only
//! the requested player, so teammates are unknown.

use std::collections::HashMap;
use std::rc::Rc;

use gpui::{
    AnyElement, ClipboardItem, Context, Div, Entity, IntoElement, Render, Rgba, Subscription,
    Transformation, WeakEntity, Window, div, prelude::*, px, radians,
};
use rl_engine::lcu::models::{
    EogPlayer, EogStatsBlock, MatchHistoryGame, MatchParticipant, RankedQueueStats, Summoner,
};
use rl_engine::stats::Role;
use rl_engine::{Command, NotificationLevel};

use crate::assets::icons;
use crate::components::{
    ButtonStyle, PageHeader, SortHandler, TableColumn, avatar, button, card, champion_icon,
    divider, empty_state, icon, icon_button, item_icon, micro_text, progress_bar, rank_emblem,
    role_icon, rune_icon, section_header, skeleton, tab_bar, table_header, table_row, tabular,
    tooltip, truncate_chars,
};
use crate::format::format_count;
use crate::state::AppState;
use crate::theme;
use crate::views::Page;
use crate::views::match_row::{
    MatchSummary, Outcome, REMAKE_MAX_SECS, format_duration, kda_color, kda_text, match_row,
    queue_name, time_ago,
};

/// Width of the left column (ranked cards and champion performance).
const LEFT_COLUMN: gpui::Pixels = px(320.);
/// Gap between the two columns and between cards in the left column.
const COLUMN_GAP: gpui::Pixels = px(17.);
/// Inner padding of the left column cards.
const CARD_PAD: gpui::Pixels = px(20.);
/// Most games listed. The engine loads 20.
const MATCH_LIMIT: usize = 20;
/// Games shorter than this count as remakes: no win or loss, left out of
/// the totals.
const REMAKE_SECONDS: u64 = REMAKE_MAX_SECS as u64;
/// Champions listed under Champion Performance before "Show More".
const CHAMPIONS_COLLAPSED: usize = 4;

/// LCU queue type of ranked solo/duo.
const QUEUE_SOLO: &str = "RANKED_SOLO_5x5";
/// LCU queue type of ranked flex.
const QUEUE_FLEX: &str = "RANKED_FLEX_SR";
/// Queue ids of ranked solo and flex; the other queues list shows the rest
/// as W/L from the loaded games.
const RANKED_QUEUE_IDS: [i64; 2] = [420, 440];

/// Tabs under the header.
const TABS: [&str; 3] = ["Overview", "Champion Pool", "LP History"];
const TAB_OVERVIEW: usize = 0;
const TAB_POOL: usize = 1;
const TAB_LP: usize = 2;

/// Columns of the Champion Pool table, in order.
const POOL_CHAMPION: usize = 0;
const POOL_GAMES: usize = 1;
const POOL_WR: usize = 2;
const POOL_KDA: usize = 3;
const POOL_CS: usize = 4;

/// The Home page.
pub struct HomePage {
    state: Entity<AppState>,
    _observe: Subscription,
    /// Selected tab, an index into [`TABS`].
    tab: usize,
    /// Champion Performance shows every champion instead of the first few.
    show_all_champions: bool,
    /// Champion Pool sort: column and descending.
    pool_sort: (usize, bool),
}

impl HomePage {
    /// Creates the page. Called once by `Pages::new`.
    pub fn new(state: Entity<AppState>, cx: &mut Context<Self>) -> Self {
        let _observe = cx.observe(&state, |_, _, cx| cx.notify());
        Self {
            state,
            _observe,
            tab: TAB_OVERVIEW,
            show_all_champions: false,
            pool_sort: (POOL_GAMES, true),
        }
    }
}

impl Render for HomePage {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let page = cx.entity().downgrade();
        let entity = self.state.clone();
        let state = self.state.read(cx);

        if !state.connected() {
            return waiting_view(state, &entity);
        }
        let Some(summoner) = &state.summoner else {
            return loading_view(state);
        };

        let games = my_games(state, summoner);
        let totals = Totals::from_games(&games);

        let content = match self.tab {
            TAB_POOL => pool_card(state, &entity, &page, &totals, self.pool_sort),
            TAB_LP => lp_history_card(),
            _ => {
                let left = div()
                    .flex()
                    .flex_col()
                    .flex_none()
                    .w(LEFT_COLUMN)
                    .gap(COLUMN_GAP)
                    .child(solo_card(state, &page))
                    .child(queues_card(state, &games))
                    .child(champion_card(
                        state,
                        &entity,
                        &page,
                        &totals,
                        self.show_all_champions,
                    ));
                let right = div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .gap(theme::MATCH_CARD_GAP)
                    .when_some(state.end_of_game.as_deref(), |el, eog| {
                        el.child(end_of_game_card(state, eog))
                    })
                    .children(match_cards(state, summoner, &games));
                div()
                    .flex()
                    .items_start()
                    .gap(COLUMN_GAP)
                    .child(left)
                    .child(right)
            }
        };

        let tab_page = page.clone();
        div()
            .flex()
            .flex_col()
            .child(header(state, &entity, summoner))
            .child(
                tab_bar("home-tab", TABS, self.tab, move |i, _, cx| {
                    set_page(&tab_page, cx, |p| p.tab = i);
                })
                .mt(theme::SPACE_6),
            )
            .child(content.mt(px(22.)))
    }
}

/// Changes page-local state from a click handler and re-renders.
fn set_page(page: &WeakEntity<HomePage>, cx: &mut gpui::App, change: impl FnOnce(&mut HomePage)) {
    page.update(cx, |p, cx| {
        change(p);
        cx.notify();
    })
    .ok();
}

// ---------------------------------------------------------------- not connected

/// Shown while no League client is connected.
fn waiting_view(state: &AppState, entity: &Entity<AppState>) -> Div {
    let commands = state.commands.clone();
    let entity = entity.clone();
    let features = [
        "Show your profile, ranked standing and your last 20 games",
        "Accept ready checks for you, when auto-accept is on in Settings",
        "Import runes, item sets and summoner spells for your pick in champion select",
        "Show both teams and their ranks during champion select",
        "Show the live scoreboard and objective timers while you play",
    ];
    div().flex().flex_col().child(
        card()
            .gap(theme::SPACE_4)
            .p(theme::SPACE_6)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(theme::SPACE_3)
                    .child(icon(icons::LOGO, px(40.), theme::PRIMARY))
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
                                    .child("Waiting for the League client"),
                            )
                            .child(
                                div()
                                    .text_size(theme::BODY)
                                    .text_color(theme::TEXT_SECONDARY)
                                    .child(
                                        "Start League of Legends and log in. Riftlight checks \
                                         for the client every few seconds and fills this page \
                                         in by itself.",
                                    ),
                            ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(theme::SPACE_2)
                    .child(micro_text("Once connected, Riftlight will"))
                    .children(features.into_iter().map(|text| {
                        div()
                            .flex()
                            .items_center()
                            .gap(theme::SPACE_2)
                            .child(
                                div()
                                    .size(px(6.))
                                    .flex_none()
                                    .rounded(px(3.))
                                    .bg(theme::PRIMARY),
                            )
                            .child(
                                div()
                                    .text_size(theme::BODY)
                                    .text_color(theme::TEXT)
                                    .child(text),
                            )
                    })),
            )
            .child(
                div()
                    .flex()
                    .gap(theme::SPACE_2)
                    .child(
                        button("home-refresh", "Check again", ButtonStyle::Primary)
                            .on_click(move |_, _, _| commands.send(Command::Refresh)),
                    )
                    .child(
                        button("home-settings", "Open Settings", ButtonStyle::Ghost).on_click(
                            move |_, _, cx| {
                                entity.update(cx, |s, cx| s.navigate(Page::Settings, cx))
                            },
                        ),
                    ),
            ),
    )
}

/// Shown while connected but the summoner has not arrived yet: the header,
/// tabs and columns as skeletons at their final sizes.
fn loading_view(state: &AppState) -> Div {
    let commands = state.commands.clone();
    div()
        .flex()
        .flex_col()
        .child(
            div()
                .flex()
                .items_center()
                .gap(theme::SPACE_3)
                .child(skeleton(px(64.), px(64.)).rounded(px(32.)))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .gap(theme::SPACE_2)
                        .child(skeleton(px(220.), px(22.)))
                        .child(
                            div()
                                .text_size(theme::META)
                                .text_color(theme::TEXT_SECONDARY)
                                .child("Connected to the League client. Loading your profile..."),
                        ),
                )
                .child(
                    button("home-refresh", "Refresh", ButtonStyle::Secondary)
                        .on_click(move |_, _, _| commands.send(Command::Refresh)),
                ),
        )
        .child(
            div()
                .mt(theme::SPACE_6)
                .h(px(40.))
                .border_b_1()
                .border_color(theme::BORDER),
        )
        .child(
            div()
                .mt(px(22.))
                .flex()
                .gap(COLUMN_GAP)
                .child(skeleton(LEFT_COLUMN, px(265.)))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .gap(theme::MATCH_CARD_GAP)
                        .children((0..3).map(|_| skeleton(px(480.), px(140.)).w_full())),
                ),
        )
}

// ---------------------------------------------------------------- header

/// Riot ID split into the name and `#tag` (empty when unknown).
fn riot_id(summoner: &Summoner) -> (String, String) {
    if summoner.game_name.is_empty() {
        (summoner.display_name.clone(), String::new())
    } else if summoner.tag_line.is_empty() {
        (summoner.game_name.clone(), String::new())
    } else {
        (
            summoner.game_name.clone(),
            format!("#{}", summoner.tag_line),
        )
    }
}

fn header(state: &AppState, entity: &Entity<AppState>, summoner: &Summoner) -> impl IntoElement {
    let (name, tag) = riot_id(summoner);
    let copy_text = format!("{name}{tag}");
    let entity = entity.clone();

    // 64px round profile icon; the level sits on its bottom edge.
    let portrait = div()
        .relative()
        .flex_none()
        .size(px(64.))
        .child(avatar(
            state.profile_icon_image(summoner.profile_icon_id),
            &name,
            px(64.),
        ))
        .child(
            div()
                .absolute()
                .bottom(px(-7.))
                .left_0()
                .right_0()
                .flex()
                .justify_center()
                .child(
                    tabular(div())
                        .px(px(6.))
                        .rounded(px(7.))
                        .bg(theme::SHADE9)
                        .text_size(theme::MICRO)
                        .font_weight(theme::SEMIBOLD)
                        .text_color(theme::TEXT)
                        .child(summoner.summoner_level.to_string()),
                ),
        );

    let copy = icon_button("home-copy-id", icons::LINK, px(36.))
        .rounded(px(18.))
        .bg(theme::RAISED)
        .tooltip(tooltip("Copy Riot ID"))
        .on_click(move |_, _, cx| {
            cx.write_to_clipboard(ClipboardItem::new_string(copy_text.clone()));
            let message = format!("Copied {copy_text}");
            entity.update(cx, |s, cx| {
                s.notify_user(NotificationLevel::Info, message, cx);
            });
        });

    PageHeader::new(name)
        .title_rest(tag)
        .portrait(portrait)
        .action(copy)
}

// ---------------------------------------------------------------- ranked

/// The Ranked Solo card: standing with LP bar and W/L on top, the LP
/// History area under a divider.
fn solo_card(state: &AppState, page: &WeakEntity<HomePage>) -> Div {
    let top = div()
        .flex()
        .flex_col()
        .gap(theme::SPACE_2)
        .p(CARD_PAD)
        .child(section_header("Ranked Solo"));
    let top = match &state.ranked {
        None => top.child(
            div()
                .flex()
                .items_center()
                .gap(theme::SPACE_3)
                .child(skeleton(px(56.), px(56.)))
                .child(skeleton(px(200.), px(44.))),
        ),
        Some(ranked) => match ranked.queue(QUEUE_SOLO).filter(|q| q.is_ranked()) {
            Some(queue) => top.child(standing_row(queue)),
            None => top.child(unranked_row(ranked.queue(QUEUE_SOLO))),
        },
    };

    let page = page.clone();
    let history = div()
        .flex()
        .flex_col()
        .px(CARD_PAD)
        .pt(theme::SPACE_4)
        .pb(theme::SPACE_4)
        .child(
            div()
                .text_size(theme::META)
                .font_weight(theme::SEMIBOLD)
                .text_color(theme::TEXT)
                .child("LP History"),
        )
        .child(
            div()
                .h(px(72.))
                .flex()
                .items_center()
                .justify_center()
                .text_size(theme::META)
                .text_color(theme::TEXT_HINT)
                .child("No LP history yet"),
        )
        .child(
            div().flex().justify_center().child(
                div()
                    .id("home-lp-full")
                    .cursor_pointer()
                    .text_color(theme::TEXT_LABEL)
                    .hover(|s| s.text_color(theme::TEXT))
                    .on_click(move |_, _, cx| set_page(&page, cx, |p| p.tab = TAB_LP))
                    .child(
                        div()
                            .text_size(theme::MICRO)
                            .font_weight(theme::SEMIBOLD)
                            .child("VIEW FULL HISTORY"),
                    ),
            ),
        );

    card()
        .p_0()
        .gap_0()
        .child(top)
        .child(divider())
        .child(history)
}

/// Emblem, tier and LP, the LP bar toward the next division, WR and W/L.
fn standing_row(queue: &RankedQueueStats) -> Div {
    let colors = theme::rank_colors(&queue.tier);
    let apex = is_apex(&queue.tier);
    // LP toward the next division; apex tiers have no cap, so the bar is full.
    let progress = if apex {
        1.0
    } else {
        (queue.league_points.clamp(0, 100) as f32) / 100.0
    };
    let games = queue.wins + queue.losses;
    let wr_line = match win_rate(queue.wins, games) {
        Some(wr) => format!("{wr:.1}% WR"),
        None => "No games".to_owned(),
    };

    div()
        .flex()
        .items_center()
        .gap(theme::SPACE_4)
        .child(rank_emblem(&queue.tier, px(56.)))
        .child(
            tabular(div())
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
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
                                .child(rank_text(queue)),
                        )
                        .child(
                            div()
                                .text_size(theme::META)
                                .text_color(theme::TEXT)
                                .child(format!("{} LP", queue.league_points)),
                        ),
                )
                .child(progress_bar(progress, colors.fill, px(4.)))
                .child(
                    div()
                        .flex()
                        .justify_between()
                        .text_size(theme::META)
                        .text_color(theme::TEXT_SECONDARY)
                        .child(wr_line)
                        .child(format!("{}W - {}L", queue.wins, queue.losses)),
                )
                .when(queue.is_provisional, |el| {
                    el.child(
                        div()
                            .text_size(theme::CAPTION)
                            .text_color(theme::TEXT_HINT)
                            .child(format!(
                                "Placements: {} games left",
                                queue.provisional_games_remaining
                            )),
                    )
                }),
        )
}

/// The row of a queue without a placed tier: "Unranked", plus the season's
/// W/L when the client reports games (placements in progress).
fn unranked_row(queue: Option<&RankedQueueStats>) -> Div {
    let detail = match queue {
        Some(q) if q.is_provisional && q.provisional_games_remaining > 0 => {
            format!("Placements: {} games left", q.provisional_games_remaining)
        }
        Some(q) if q.wins + q.losses > 0 => format!("{}W - {}L", q.wins, q.losses),
        _ => "No placed games this season".to_owned(),
    };
    div()
        .flex()
        .items_center()
        .gap(theme::SPACE_4)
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
                        .child(detail),
                ),
        )
}

/// The other queues: Ranked Flex from the client's ranked stats, then every
/// other queue in the loaded games with its W/L there.
fn queues_card(state: &AppState, games: &[(&MatchHistoryGame, &MatchParticipant)]) -> Div {
    let mut rows: Vec<Div> = Vec::new();

    let flex = state
        .ranked
        .as_ref()
        .and_then(|r| r.queue(QUEUE_FLEX))
        .filter(|q| q.is_ranked());
    let flex_value = match flex {
        Some(q) => div()
            .text_color(theme::rank_colors(&q.tier).text)
            .font_weight(theme::SEMIBOLD)
            .child(format!("{} {} LP", rank_text(q), q.league_points)),
        None if state.ranked.is_none() => skeleton(px(90.), px(14.)),
        None => div().text_color(theme::TEXT_HINT).child("Unranked"),
    };
    rows.push(queue_row(
        rank_emblem(flex.map_or("", |q| q.tier.as_str()), px(20.)).into_any_element(),
        "Ranked Flex",
        flex_value,
    ));

    for record in queue_records(games) {
        rows.push(queue_row(
            icon(icons::SWORDS, px(18.), theme::TEXT_LABEL)
                .mx(px(1.))
                .into_any_element(),
            queue_name(record.queue_id),
            div()
                .text_color(theme::TEXT_SECONDARY)
                .child(format!("{}W - {}L", record.wins, record.losses)),
        ));
    }

    let last = rows.len().saturating_sub(1);
    card().p_0().gap_0().children(
        rows.into_iter()
            .enumerate()
            .map(|(i, row)| row.when(i < last, |r| r.border_b_1().border_color(theme::BORDER))),
    )
}

/// A 49px row of the other queues card.
fn queue_row(glyph: AnyElement, name: &'static str, value: Div) -> Div {
    div()
        .flex()
        .items_center()
        .h(px(49.))
        .px(CARD_PAD)
        .gap(theme::SPACE_3)
        .child(glyph)
        .child(
            div()
                .flex_1()
                .text_size(theme::BODY)
                .text_color(theme::TEXT_SECONDARY)
                .child(name),
        )
        .child(tabular(value).text_size(theme::BODY))
}

/// W/L of one queue in the loaded games.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct QueueRecord {
    queue_id: i64,
    wins: u32,
    losses: u32,
}

/// W/L per queue in the loaded games, ranked queues and remakes left out,
/// most played first (ties by queue id).
fn queue_records(games: &[(&MatchHistoryGame, &MatchParticipant)]) -> Vec<QueueRecord> {
    let mut by_queue: HashMap<i64, QueueRecord> = HashMap::new();
    for (game, me) in games {
        if game.game_duration < REMAKE_SECONDS || RANKED_QUEUE_IDS.contains(&game.queue_id) {
            continue;
        }
        let r = by_queue.entry(game.queue_id).or_insert(QueueRecord {
            queue_id: game.queue_id,
            wins: 0,
            losses: 0,
        });
        if me.stats.win {
            r.wins += 1;
        } else {
            r.losses += 1;
        }
    }
    let mut records: Vec<_> = by_queue.into_values().collect();
    records.sort_by(|a, b| {
        (b.wins + b.losses)
            .cmp(&(a.wins + a.losses))
            .then(a.queue_id.cmp(&b.queue_id))
    });
    records
}

// ---------------------------------------------------------------- champions

/// Per-champion totals over the loaded games.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct ChampionTotals {
    champion_id: i64,
    games: u32,
    wins: u32,
    kills: i64,
    deaths: i64,
    assists: i64,
    cs: i64,
    seconds: u64,
    /// The role played most often, when the client reported lanes.
    role: Option<Role>,
}

impl ChampionTotals {
    fn win_rate(&self) -> f64 {
        win_rate(i64::from(self.wins), i64::from(self.games)).unwrap_or(0.0)
    }

    fn kda(&self) -> Option<f64> {
        kda_ratio(self.kills, self.deaths, self.assists)
    }

    fn cs_per_minute(&self) -> f64 {
        per_minute(self.cs, self.seconds).unwrap_or(0.0)
    }
}

/// Totals over the loaded games, remakes excluded.
#[derive(Debug, Clone, Default, PartialEq)]
struct Totals {
    games: u32,
    /// Most played first; ties by more wins, then champion id.
    champions: Vec<ChampionTotals>,
}

impl Totals {
    fn from_games(games: &[(&MatchHistoryGame, &MatchParticipant)]) -> Totals {
        let mut totals = Totals::default();
        let mut champions: HashMap<i64, ChampionTotals> = HashMap::new();
        let mut roles: HashMap<(i64, Role), u32> = HashMap::new();
        for (game, me) in games {
            if game.game_duration < REMAKE_SECONDS {
                continue;
            }
            let s = &me.stats;
            totals.games += 1;
            let c = champions
                .entry(me.champion_id)
                .or_insert_with(|| ChampionTotals {
                    champion_id: me.champion_id,
                    ..ChampionTotals::default()
                });
            c.games += 1;
            c.wins += u32::from(s.win);
            c.kills += s.kills;
            c.deaths += s.deaths;
            c.assists += s.assists;
            c.cs += s.cs();
            c.seconds += game.game_duration;
            if let Some(role) = lane_role(&me.timeline.lane, &me.timeline.role) {
                *roles.entry((me.champion_id, role)).or_default() += 1;
            }
        }
        let mut champions: Vec<_> = champions.into_values().collect();
        for c in &mut champions {
            c.role = Role::ALL
                .into_iter()
                .filter_map(|r| roles.get(&(c.champion_id, r)).map(|n| (r, *n)))
                .max_by_key(|(_, n)| *n)
                .map(|(r, _)| r);
        }
        champions.sort_by(|a, b| {
            b.games
                .cmp(&a.games)
                .then(b.wins.cmp(&a.wins))
                .then(a.champion_id.cmp(&b.champion_id))
        });
        totals.champions = champions;
        totals
    }
}

/// Role from the LCU match history timeline (`lane` `MIDDLE`, `role`
/// `DUO_SUPPORT`, ...). `None` for `NONE` and unknown values.
fn lane_role(lane: &str, role: &str) -> Option<Role> {
    match lane.to_ascii_uppercase().as_str() {
        "TOP" => Some(Role::Top),
        "JUNGLE" => Some(Role::Jungle),
        "MID" | "MIDDLE" => Some(Role::Middle),
        "BOT" | "BOTTOM" if role.to_ascii_uppercase().contains("SUPPORT") => Some(Role::Utility),
        "BOT" | "BOTTOM" => Some(Role::Bottom),
        _ => None,
    }
}

/// The Champion Performance card: 50px rows and a "Show More" footer that
/// expands the list in place.
fn champion_card(
    state: &AppState,
    entity: &Entity<AppState>,
    page: &WeakEntity<HomePage>,
    totals: &Totals,
    show_all: bool,
) -> Div {
    let title = div()
        .px(CARD_PAD)
        .pt(CARD_PAD)
        .pb(theme::SPACE_2)
        .child(section_header("Champion Performance"));
    let card = card().p_0().gap_0().child(title);
    if state.match_history.is_none() {
        return card.child(
            div()
                .flex()
                .flex_col()
                .gap(theme::SPACE_2)
                .px(CARD_PAD)
                .pb(CARD_PAD)
                .children((0..CHAMPIONS_COLLAPSED).map(|_| skeleton(px(280.), px(42.)))),
        );
    }
    if totals.champions.is_empty() {
        return card.child(empty_state("No finished games loaded."));
    }

    let shown = if show_all {
        totals.champions.len()
    } else {
        CHAMPIONS_COLLAPSED
    };
    let more = totals.champions.len() > CHAMPIONS_COLLAPSED;
    let page = page.clone();
    let footer = div()
        .id("home-champ-more")
        .flex()
        .items_center()
        .justify_between()
        .h(px(34.))
        .px(CARD_PAD)
        .border_t_1()
        .border_color(theme::BORDER)
        .cursor_pointer()
        .text_size(theme::META)
        .text_color(theme::TEXT_SECONDARY)
        .hover(|s| s.bg(theme::RAISED).text_color(theme::TEXT))
        .on_click(move |_, _, cx| {
            set_page(&page, cx, |p| p.show_all_champions = !p.show_all_champions)
        })
        .child(if show_all { "Show Less" } else { "Show More" })
        .child(
            icon(icons::CARET_DOWN, px(14.), theme::TEXT_LABEL).when(show_all, |s| {
                s.with_transformation(Transformation::rotate(radians(std::f32::consts::PI)))
            }),
        );

    card.child(
        div().flex().flex_col().pb(theme::SPACE_2).children(
            totals
                .champions
                .iter()
                .take(shown)
                .enumerate()
                .map(|(i, c)| champion_row(state, entity, i, c)),
        ),
    )
    .when(more, |el| el.child(footer))
}

/// One Champion Performance row. Clicking it opens the champion's build.
fn champion_row(
    state: &AppState,
    entity: &Entity<AppState>,
    index: usize,
    c: &ChampionTotals,
) -> impl IntoElement {
    let name = state
        .champion_name(c.champion_id)
        .unwrap_or("Unknown")
        .to_owned();
    let wr = c.win_rate();
    let entity = entity.clone();
    let (champion_id, role) = (c.champion_id, c.role);

    let portrait = div()
        .relative()
        .flex_none()
        .size(px(40.))
        .child(champion_icon(
            state.champion_image(c.champion_id),
            &name,
            px(40.),
        ))
        .when_some(role, |el, role| {
            el.child(
                div()
                    .absolute()
                    .right(px(-2.))
                    .bottom(px(-2.))
                    .size(px(16.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(4.))
                    .bg(theme::SHADE10)
                    .child(role_icon(Some(role), px(12.), theme::TEXT)),
            )
        });

    div()
        .id(("home-champ", index))
        .flex()
        .items_center()
        .gap(theme::SPACE_3)
        .h(theme::LIST_ROW_HEIGHT)
        .px(CARD_PAD)
        .cursor_pointer()
        .hover(|s| s.bg(theme::RAISED))
        .tooltip(tooltip(format!("Open the {name} build")))
        .on_click(move |_, _, cx| {
            entity.update(cx, |s, cx| s.open_champion(champion_id, role, cx));
        })
        .child(portrait)
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .text_size(theme::BODY)
                        .font_weight(theme::SEMIBOLD)
                        .text_color(theme::TEXT)
                        .child(truncate_chars(&name, 18)),
                )
                .child(
                    div()
                        .text_size(theme::CAPTION)
                        .text_color(theme::TEXT_SECONDARY)
                        .child(format!("{} KDA", kda_text(c.kda()))),
                ),
        )
        .child(
            tabular(div())
                .flex()
                .flex_col()
                .items_end()
                .text_size(theme::CAPTION)
                .child(
                    div()
                        .font_weight(theme::SEMIBOLD)
                        .text_color(win_rate_color(wr))
                        .child(format!("{wr:.1}% WR")),
                )
                .child(div().text_color(theme::TEXT_SECONDARY).child(format!(
                    "{}W - {}L",
                    c.wins,
                    c.games - c.wins
                ))),
        )
}

// ---------------------------------------------------------------- champion pool

/// The Champion Pool tab: champions of the loaded games as a sortable table.
fn pool_card(
    state: &AppState,
    entity: &Entity<AppState>,
    page: &WeakEntity<HomePage>,
    totals: &Totals,
    sort: (usize, bool),
) -> Div {
    let title = div()
        .flex()
        .items_center()
        .justify_between()
        .p(theme::SPACE_4)
        .child(section_header("Champion Pool"))
        .when(totals.games > 0, |el| {
            el.child(micro_text(format!("Last {} games", totals.games)))
        });
    let card = card().p_0().gap_0().child(title);
    if state.match_history.is_none() {
        return card.child(
            div()
                .flex()
                .flex_col()
                .gap(theme::SPACE_2)
                .p(theme::SPACE_4)
                .children((0..5).map(|_| skeleton(px(480.), px(43.)).w_full())),
        );
    }
    if totals.champions.is_empty() {
        return card.child(empty_state("No finished games loaded."));
    }

    let columns = [
        TableColumn::flex("Champion"),
        TableColumn::fixed("Games", px(110.)),
        TableColumn::fixed("Win Rate", px(130.)),
        TableColumn::fixed("KDA", px(130.)),
        TableColumn::fixed("CS/Min", px(110.)),
    ];
    let page = page.clone();
    let on_sort: SortHandler = Rc::new(move |column, _, cx| {
        set_page(&page, cx, |p| {
            p.pool_sort = if p.pool_sort.0 == column {
                (column, !p.pool_sort.1)
            } else {
                (column, column != POOL_CHAMPION)
            };
        })
    });

    let mut champions = totals.champions.clone();
    sort_pool(&mut champions, sort, |id| {
        state.champion_name(id).unwrap_or("").to_owned()
    });

    let last = champions.len().saturating_sub(1);
    let rows = champions.iter().enumerate().map(|(i, c)| {
        let name = state
            .champion_name(c.champion_id)
            .unwrap_or("Unknown")
            .to_owned();
        let wr = c.win_rate();
        let kda = c.kda();
        let entity = entity.clone();
        let (champion_id, role) = (c.champion_id, c.role);
        let cells: [AnyElement; 5] = [
            div()
                .flex()
                .items_center()
                .gap(theme::SPACE_3)
                .child(champion_icon(
                    state.champion_image(c.champion_id),
                    &name,
                    px(32.),
                ))
                .child(
                    div()
                        .text_size(theme::BODY)
                        .font_weight(theme::SEMIBOLD)
                        .text_color(theme::TEXT)
                        .child(name),
                )
                .into_any_element(),
            cell_text(c.games.to_string(), theme::TEXT),
            cell_text(format!("{wr:.1}%"), win_rate_color(wr)),
            cell_text(kda_text(kda), kda_color(kda)),
            cell_text(format!("{:.1}", c.cs_per_minute()), theme::TEXT),
        ];
        table_row(("home-pool-row", i), &columns, cells)
            .when(i == last, |r| r.border_b_0())
            .cursor_pointer()
            .on_click(move |_, _, cx| {
                entity.update(cx, |s, cx| s.open_champion(champion_id, role, cx));
            })
    });

    card.child(table_header(
        "home-pool-head",
        &columns,
        Some(sort),
        Some(on_sort),
    ))
    .children(rows)
}

/// A `body` table cell.
fn cell_text(text: String, color: Rgba) -> AnyElement {
    div()
        .text_size(theme::BODY)
        .text_color(color)
        .child(text)
        .into_any_element()
}

/// Sorts Champion Pool rows by `(column, descending)`. Ties keep the most
/// played order. `name` looks up a champion name for the name column.
fn sort_pool(
    champions: &mut [ChampionTotals],
    (column, descending): (usize, bool),
    name: impl Fn(i64) -> String,
) {
    let key = |c: &ChampionTotals| -> f64 {
        match column {
            POOL_GAMES => f64::from(c.games),
            POOL_WR => c.win_rate(),
            // A deathless record sorts above every ratio.
            POOL_KDA => c.kda().unwrap_or(f64::MAX),
            POOL_CS => c.cs_per_minute(),
            _ => 0.0,
        }
    };
    champions.sort_by(|a, b| {
        let order = if column == POOL_CHAMPION {
            name(a.champion_id).cmp(&name(b.champion_id))
        } else {
            key(a).total_cmp(&key(b))
        };
        if descending { order.reverse() } else { order }
    });
}

// ---------------------------------------------------------------- lp history

/// The LP History tab. The client reports only the current standing, so
/// there is no history to draw yet.
fn lp_history_card() -> Div {
    card().child(section_header("LP History")).child(
        empty_state("No LP history yet. Riftlight only has your current standing.").min_h(px(280.)),
    )
}

// ---------------------------------------------------------------- end of game

/// The local player in the end of game stats. Team entries carry the full
/// stat map, so they win over `localPlayer`.
fn eog_me(eog: &EogStatsBlock) -> Option<&EogPlayer> {
    eog.teams
        .iter()
        .flat_map(|t| &t.players)
        .find(|p| p.is_local_player)
        .or(eog.local_player.as_ref())
}

/// True when the local player's team won, `None` when the block does not say.
fn eog_won(eog: &EogStatsBlock, me: &EogPlayer) -> Option<bool> {
    eog.teams
        .iter()
        .find(|t| t.is_player_team)
        .or_else(|| eog.teams.iter().find(|t| t.team_id == me.team_id))
        .map(|t| t.is_winning_team)
}

/// K/D/A, gold and damage of one end of game player.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct EogLine {
    kills: i64,
    deaths: i64,
    assists: i64,
    cs: i64,
    gold: i64,
    damage: i64,
}

impl EogLine {
    fn of(p: &EogPlayer) -> EogLine {
        let stat = |key: &str| p.stat(key).unwrap_or(0);
        EogLine {
            kills: stat("CHAMPIONS_KILLED"),
            deaths: stat("NUM_DEATHS"),
            assists: stat("ASSISTS"),
            cs: stat("MINIONS_KILLED") + stat("NEUTRAL_MINIONS_KILLED"),
            gold: stat("GOLD_EARNED"),
            damage: stat("TOTAL_DAMAGE_DEALT_TO_CHAMPIONS"),
        }
    }

    fn add(self, o: EogLine) -> EogLine {
        EogLine {
            kills: self.kills + o.kills,
            deaths: self.deaths + o.deaths,
            assists: self.assists + o.assists,
            cs: self.cs + o.cs,
            gold: self.gold + o.gold,
            damage: self.damage + o.damage,
        }
    }
}

/// Kill participation in percent: the player's kills and assists over the
/// team's kills. `None` when the team has no kills.
fn kill_participation(me: EogLine, team: EogLine) -> Option<f64> {
    (team.kills > 0).then(|| (me.kills + me.assists) as f64 * 100.0 / team.kills as f64)
}

/// Column widths of the end of game team table.
const EOG_CHAMP: gpui::Pixels = px(72.);
const EOG_ITEMS: gpui::Pixels = px(166.);
const EOG_KDA: gpui::Pixels = px(88.);
const EOG_CS: gpui::Pixels = px(72.);
const EOG_DAMAGE: gpui::Pixels = px(96.);

/// The last game in the match detail style: a header with the portrait,
/// result and queue line, then a table per team.
fn end_of_game_card(state: &AppState, eog: &EogStatsBlock) -> Div {
    let card = card().p_0().gap_0();
    let Some(me) = eog_me(eog) else {
        return card.child(
            div()
                .p(theme::SPACE_4)
                .child(section_header("Last game"))
                .child(empty_state("The client sent no stats for the last game.")),
        );
    };
    let outcome = eog_won(eog, me).map(|won| Outcome::new(won, eog.game_length));
    let color = outcome.map_or(theme::NEUTRAL, Outcome::color);
    let name = eog_champion_name(state, me);

    let mut meta = div()
        .flex()
        .items_center()
        .gap(theme::SPACE_2)
        .text_size(theme::BODY)
        .text_color(theme::TEXT_SECONDARY);
    let parts = [
        eog_queue_name(eog),
        format_duration(eog.game_length),
        time_ago(eog.end_of_game_timestamp),
    ];
    for (i, part) in parts.into_iter().filter(|s| !s.is_empty()).enumerate() {
        if i > 0 {
            meta = meta.child(div().size(px(4.)).rounded_full().bg(theme::TEXT_HINT));
        }
        meta = meta.child(part);
    }

    let header = div()
        .flex()
        .items_center()
        .gap(theme::SPACE_4)
        .p(theme::SPACE_4)
        .child(
            div()
                .flex_none()
                .size(px(68.))
                .rounded(px(8.))
                .border_2()
                .border_color(color)
                .overflow_hidden()
                .child(champion_icon(
                    state.champion_image(me.champion_id),
                    &name,
                    px(64.),
                )),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .gap(px(2.))
                .child(
                    div()
                        .text_size(theme::TITLE)
                        .font_weight(theme::SEMIBOLD)
                        .text_color(theme::TEXT)
                        .child(outcome.map_or("Game over", Outcome::label)),
                )
                .child(meta),
        )
        .child(micro_text("Last game"));

    let mut teams: Vec<_> = eog.teams.iter().filter(|t| !t.players.is_empty()).collect();
    teams.sort_by_key(|t| t.team_id);
    let max_damage = teams
        .iter()
        .flat_map(|t| &t.players)
        .map(|p| EogLine::of(p).damage)
        .max()
        .unwrap_or(0);

    card.child(header).children(teams.into_iter().map(|team| {
        let lines: Vec<EogLine> = team.players.iter().map(EogLine::of).collect();
        let total = lines.iter().fold(EogLine::default(), |a, l| a.add(*l));
        let side = if team.team_id == 200 {
            theme::RED
        } else {
            theme::BLUE
        };
        let label = if team.team_id == 200 {
            "Red Team"
        } else {
            "Blue Team"
        };
        div()
            .flex()
            .flex_col()
            .child(eog_team_header(label, side, total))
            .children(
                team.players
                    .iter()
                    .zip(lines)
                    .enumerate()
                    .map(|(i, (p, line))| {
                        eog_player_row(state, team.team_id, i, p, line, total, max_damage, side)
                            .when(i + 1 == team.players.len(), |r| r.border_b_0())
                    }),
            )
    }))
}

/// Champion name of an end of game player, from the block or static data.
fn eog_champion_name(state: &AppState, p: &EogPlayer) -> String {
    if p.champion_name.is_empty() {
        state
            .champion_name(p.champion_id)
            .unwrap_or("Unknown")
            .to_owned()
    } else {
        p.champion_name.clone()
    }
}

/// The 34px header of a team table: team name in the side color, then
/// total gold, K/D/A and damage over their columns.
fn eog_team_header(label: &'static str, side: Rgba, total: EogLine) -> Div {
    tabular(div())
        .flex()
        .items_center()
        .h(theme::TABLE_HEADER_HEIGHT)
        .px(theme::SPACE_4)
        .gap(theme::SPACE_3)
        .bg(theme::RAISED)
        .text_size(theme::META)
        .text_color(theme::TEXT_SECONDARY)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_size(theme::BODY)
                .font_weight(theme::SEMIBOLD)
                .text_color(side)
                .child(label),
        )
        .child(
            div()
                .w(EOG_ITEMS)
                .flex_none()
                .text_color(theme::YELLOW)
                .child(format!("{} gold", format_count(total.gold))),
        )
        .child(
            div()
                .w(EOG_KDA)
                .flex_none()
                .flex()
                .justify_center()
                .child(format!(
                    "{} / {} / {}",
                    total.kills, total.deaths, total.assists
                )),
        )
        .child(div().w(EOG_CS).flex_none())
        .child(
            div()
                .w(EOG_DAMAGE)
                .flex_none()
                .flex()
                .justify_end()
                .child(format!("{} DMG", format_count(total.damage))),
        )
}

/// A 47px player row of a team table.
#[allow(clippy::too_many_arguments)]
fn eog_player_row(
    state: &AppState,
    team_id: i64,
    index: usize,
    p: &EogPlayer,
    line: EogLine,
    team: EogLine,
    max_damage: i64,
    side: Rgba,
) -> Div {
    let champion = eog_champion_name(state, p);
    let name = [&p.riot_id_game_name, &p.summoner_name]
        .into_iter()
        .find(|n| !n.is_empty())
        .cloned()
        .unwrap_or_else(|| champion.clone());
    let ratio = kda_ratio(line.kills, line.deaths, line.assists);
    let kp = kill_participation(line, team).map_or_else(|| "--".to_owned(), |v| format!("{v:.0}%"));
    let damage_share = if max_damage > 0 {
        line.damage as f32 / max_damage as f32
    } else {
        0.0
    };
    let small = px(16.);
    let perk = |key: &str| p.stat(key).unwrap_or(0);

    let portrait = div()
        .id(("home-eog-champ", team_id as usize * 10 + index))
        .relative()
        .flex_none()
        .size(px(30.))
        .tooltip(tooltip(champion.clone()))
        .child(avatar(
            state.champion_image(p.champion_id),
            &champion,
            px(30.),
        ))
        .child(
            tabular(div())
                .absolute()
                .left(px(-4.))
                .bottom(px(-3.))
                .px(px(3.))
                .rounded(px(4.))
                .bg(theme::SHADE10)
                .text_size(px(10.))
                .font_weight(theme::SEMIBOLD)
                .text_color(theme::TEXT)
                .child(p.level.to_string()),
        );
    let loadout = div()
        .flex()
        .flex_col()
        .gap(px(2.))
        .child(
            div()
                .flex()
                .gap(px(2.))
                .child(item_icon(state.spell_image(p.spell1_id), small))
                .child(rune_icon(state.rune_image(perk("PERK0")), small)),
        )
        .child(
            div()
                .flex()
                .gap(px(2.))
                .child(item_icon(state.spell_image(p.spell2_id), small))
                .child(rune_icon(state.rune_image(perk("PERK_SUB_STYLE")), small)),
        );

    let items = div().flex().gap(px(2.)).children((0..7).map(|i| {
        let id = p.items.get(i).copied().unwrap_or(0);
        item_icon(state.item_image(id), px(22.))
    }));

    let two_line = |top: String, top_color: Rgba, bottom: String, bottom_color: Rgba| {
        tabular(div())
            .flex()
            .flex_col()
            .items_center()
            .child(
                div()
                    .text_size(theme::BODY)
                    .text_color(top_color)
                    .child(top),
            )
            .child(
                div()
                    .text_size(theme::CAPTION)
                    .text_color(bottom_color)
                    .child(bottom),
            )
    };

    div()
        .flex()
        .items_center()
        .h(px(47.))
        .px(theme::SPACE_4)
        .gap(theme::SPACE_3)
        .border_b_1()
        .border_color(theme::BORDER)
        .when(p.is_local_player, |el| {
            el.bg(theme::mix(theme::SURFACE, theme::YELLOW, 0.06))
        })
        .child(
            div()
                .w(EOG_CHAMP)
                .flex_none()
                .flex()
                .items_center()
                .gap(theme::SPACE_2)
                .child(portrait)
                .child(loadout),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_size(theme::BODY)
                .font_weight(theme::SEMIBOLD)
                .text_color(if p.is_local_player {
                    theme::YELLOW
                } else {
                    theme::TEXT
                })
                .child(truncate_chars(&name, 16)),
        )
        .child(div().w(EOG_ITEMS).flex_none().child(items))
        .child(div().w(EOG_KDA).flex_none().child(two_line(
            format!("{} / {} / {}", line.kills, line.deaths, line.assists),
            theme::TEXT,
            format!("{} KDA", kda_text(ratio)),
            if ratio.is_none_or(|k| k >= 5.0) {
                theme::YELLOW
            } else {
                theme::TEXT_SECONDARY
            },
        )))
        .child(div().w(EOG_CS).flex_none().child(two_line(
            format!("{} CS", line.cs),
            theme::TEXT,
            format!("{kp} KP"),
            theme::TEXT_SECONDARY,
        )))
        .child(
            tabular(div())
                .w(EOG_DAMAGE)
                .flex_none()
                .flex()
                .flex_col()
                .items_end()
                .gap(px(4.))
                .child(
                    div()
                        .text_size(theme::BODY)
                        .font_weight(theme::SEMIBOLD)
                        .text_color(theme::TEXT)
                        .child(format_count(line.damage)),
                )
                .child(
                    div()
                        .w(px(70.))
                        .child(progress_bar(damage_share, side, px(4.))),
                ),
        )
}

// ---------------------------------------------------------------- match history

/// The player's games, newest first, at most [`MATCH_LIMIT`]. The LCU lists
/// only the requested player in each game; the PUUID match is checked
/// first in case that ever changes.
fn my_games<'a>(
    state: &'a AppState,
    summoner: &Summoner,
) -> Vec<(&'a MatchHistoryGame, &'a MatchParticipant)> {
    let Some(history) = &state.match_history else {
        return Vec::new();
    };
    let mut games: Vec<_> = history
        .games
        .games
        .iter()
        .filter_map(|g| {
            g.participant_by_puuid(&summoner.puuid)
                .or_else(|| g.participants.first())
                .map(|p| (g, p))
        })
        .collect();
    games.sort_by_key(|(g, _)| std::cmp::Reverse(g.game_creation));
    games.truncate(MATCH_LIMIT);
    games
}

/// The match cards of the right column: skeleton cards while loading, an
/// empty card without games.
fn match_cards(
    state: &AppState,
    summoner: &Summoner,
    games: &[(&MatchHistoryGame, &MatchParticipant)],
) -> Vec<AnyElement> {
    if state.match_history.is_none() {
        return (0..3)
            .map(|_| {
                skeleton(px(480.), px(140.))
                    .w_full()
                    .rounded(theme::RADIUS_CARD)
                    .into_any_element()
            })
            .collect();
    }
    let cards: Vec<AnyElement> = games
        .iter()
        .filter_map(|(game, _)| MatchSummary::from_lcu(game, &summoner.puuid))
        .enumerate()
        .map(|(i, m)| match_row(("home-match", i), &m, state).into_any_element())
        .collect();
    if cards.is_empty() {
        return vec![
            card()
                .child(empty_state("No games in your match history yet."))
                .into_any_element(),
        ];
    }
    cards
}

// ---------------------------------------------------------------- pure helpers

/// Display name of a game mode (`CLASSIC`, `ARAM`, `CHERRY`, ...).
fn game_mode_name(mode: &str) -> Option<String> {
    let name = match mode {
        "" => return None,
        "CLASSIC" => "Summoner's Rift",
        "ARAM" => "ARAM",
        "CHERRY" => "Arena",
        "URF" => "URF",
        "ONEFORALL" => "One for All",
        "NEXUSBLITZ" => "Nexus Blitz",
        "ULTBOOK" => "Ultimate Spellbook",
        "PRACTICETOOL" => "Practice Tool",
        "TUTORIAL" => "Tutorial",
        "SWIFTPLAY" => "Swiftplay",
        other => return Some(title_case(other)),
    };
    Some(name.to_owned())
}

/// Queue name of an end of game block, which has a queue type string
/// instead of a queue id.
fn eog_queue_name(eog: &EogStatsBlock) -> String {
    match eog.queue_type.as_str() {
        QUEUE_SOLO => "Ranked Solo".to_owned(),
        QUEUE_FLEX => "Ranked Flex".to_owned(),
        _ => game_mode_name(&eog.game_mode).unwrap_or_default(),
    }
}

/// `"GRANDMASTER"` becomes `"Grandmaster"`; underscores become spaces.
fn title_case(s: &str) -> String {
    s.split(['_', ' '])
        .filter(|w| !w.is_empty())
        .map(|w| {
            let lower = w.to_lowercase();
            let mut chars = lower.chars();
            match chars.next() {
                Some(first) => first.to_uppercase().chain(chars).collect(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Master and above have no divisions.
fn is_apex(tier: &str) -> bool {
    matches!(
        tier.to_ascii_uppercase().as_str(),
        "MASTER" | "GRANDMASTER" | "CHALLENGER"
    )
}

/// Tier and division as the reference writes them: "Gold 2", "Master".
fn rank_text(queue: &RankedQueueStats) -> String {
    let tier = title_case(&queue.tier);
    let division = match queue.division.as_str() {
        "I" => "1",
        "II" => "2",
        "III" => "3",
        "IV" => "4",
        _ => "",
    };
    if is_apex(&queue.tier) || division.is_empty() {
        tier
    } else {
        format!("{tier} {division}")
    }
}

/// Win rate in percent, `None` without games.
fn win_rate(wins: i64, games: i64) -> Option<f64> {
    (games > 0).then(|| wins as f64 * 100.0 / games as f64)
}

fn win_rate_color(wr: f64) -> Rgba {
    if wr >= 50.0 { theme::WIN } else { theme::LOSS }
}

/// (K + A) / D, `None` for a deathless game ("Perfect").
fn kda_ratio(kills: i64, deaths: i64, assists: i64) -> Option<f64> {
    (deaths > 0).then(|| (kills + assists) as f64 / deaths as f64)
}

/// `value` per minute of a game of `seconds`.
fn per_minute(value: i64, seconds: u64) -> Option<f64> {
    (seconds > 0).then(|| value as f64 * 60.0 / seconds as f64)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rl_engine::lcu::models::{EogTeam, ParticipantStats, ParticipantTimeline};

    fn game(
        duration: u64,
        queue_id: i64,
        champion_id: i64,
        win: bool,
        lane: &str,
    ) -> (MatchHistoryGame, MatchParticipant) {
        let me = MatchParticipant {
            champion_id,
            stats: ParticipantStats {
                win,
                kills: 4,
                deaths: 2,
                assists: 6,
                total_minions_killed: 100,
                ..Default::default()
            },
            timeline: ParticipantTimeline {
                lane: lane.to_owned(),
                role: String::new(),
            },
            ..Default::default()
        };
        let game = MatchHistoryGame {
            game_duration: duration,
            queue_id,
            ..Default::default()
        };
        (game, me)
    }

    #[test]
    fn kda() {
        assert_eq!(kda_ratio(10, 4, 3), Some(3.25));
        assert_eq!(kda_ratio(5, 0, 7), None);
    }

    #[test]
    fn formatting() {
        assert_eq!(title_case("GRANDMASTER"), "Grandmaster");
        assert_eq!(title_case("RANKED_FLEX_SR"), "Ranked Flex Sr");
        assert_eq!(game_mode_name("CHERRY").as_deref(), Some("Arena"));
        assert_eq!(game_mode_name("NEWMODE").as_deref(), Some("Newmode"));
        assert_eq!(game_mode_name(""), None);
        let q = |tier: &str, division: &str| RankedQueueStats {
            tier: tier.to_owned(),
            division: division.to_owned(),
            ..Default::default()
        };
        assert_eq!(rank_text(&q("GOLD", "II")), "Gold 2");
        assert_eq!(rank_text(&q("MASTER", "I")), "Master");
        assert_eq!(rank_text(&q("PLATINUM", "NA")), "Platinum");
    }

    #[test]
    fn lanes() {
        assert_eq!(lane_role("MIDDLE", "SOLO"), Some(Role::Middle));
        assert_eq!(lane_role("BOTTOM", "DUO_SUPPORT"), Some(Role::Utility));
        assert_eq!(lane_role("BOTTOM", "DUO_CARRY"), Some(Role::Bottom));
        assert_eq!(lane_role("NONE", ""), None);
    }

    #[test]
    fn totals_skip_remakes_and_rank_champions() {
        let data = [
            game(1_800, 420, 1, true, "TOP"),
            game(1_200, 420, 2, false, "MIDDLE"),
            game(1_500, 450, 2, true, "MIDDLE"),
            game(200, 420, 3, false, ""),
        ];
        let refs: Vec<_> = data.iter().map(|(g, p)| (g, p)).collect();
        let t = Totals::from_games(&refs);
        assert_eq!(t.games, 3);
        assert_eq!(t.champions.len(), 2);
        assert_eq!(t.champions[0].champion_id, 2);
        assert_eq!(t.champions[0].games, 2);
        assert_eq!(t.champions[0].role, Some(Role::Middle));
        assert_eq!(t.champions[0].cs_per_minute(), 200.0 / 45.0);
        assert_eq!(t.champions[1].role, Some(Role::Top));
    }

    #[test]
    fn queue_records_leave_out_ranked_and_remakes() {
        let data = [
            game(1_800, 420, 1, true, ""),
            game(1_200, 450, 2, false, ""),
            game(1_500, 450, 2, true, ""),
            game(1_500, 400, 2, true, ""),
            game(200, 450, 3, false, ""),
        ];
        let refs: Vec<_> = data.iter().map(|(g, p)| (g, p)).collect();
        let r = queue_records(&refs);
        assert_eq!(
            r,
            vec![
                QueueRecord {
                    queue_id: 450,
                    wins: 1,
                    losses: 1
                },
                QueueRecord {
                    queue_id: 400,
                    wins: 1,
                    losses: 0
                },
            ]
        );
    }

    #[test]
    fn pool_sorting() {
        let c = |champion_id, games, wins| ChampionTotals {
            champion_id,
            games,
            wins,
            deaths: 1,
            ..Default::default()
        };
        let mut rows = vec![c(1, 3, 1), c(2, 5, 2), c(3, 2, 2)];
        sort_pool(&mut rows, (POOL_GAMES, true), |_| String::new());
        assert_eq!(
            rows.iter().map(|r| r.champion_id).collect::<Vec<_>>(),
            [2, 1, 3]
        );
        sort_pool(&mut rows, (POOL_WR, true), |_| String::new());
        assert_eq!(rows[0].champion_id, 3);
        sort_pool(&mut rows, (POOL_CHAMPION, false), |id| {
            ["", "Zed", "Ahri", "Lux"][id as usize].to_owned()
        });
        assert_eq!(
            rows.iter().map(|r| r.champion_id).collect::<Vec<_>>(),
            [2, 3, 1]
        );
    }

    #[test]
    fn end_of_game_totals() {
        let player = |kills: i64, assists: i64, local: bool| {
            let mut p = EogPlayer {
                is_local_player: local,
                team_id: 100,
                ..Default::default()
            };
            p.stats.insert("CHAMPIONS_KILLED".into(), kills.into());
            p.stats.insert("ASSISTS".into(), assists.into());
            p.stats.insert("NUM_DEATHS".into(), 2.into());
            p.stats
                .insert("TOTAL_DAMAGE_DEALT_TO_CHAMPIONS".into(), 1000.5.into());
            p
        };
        let team = EogTeam {
            team_id: 100,
            is_winning_team: true,
            players: vec![player(6, 4, true), player(4, 1, false)],
            ..Default::default()
        };
        let eog = EogStatsBlock {
            teams: vec![team],
            ..Default::default()
        };
        let me = eog_me(&eog).map(EogLine::of).unwrap_or_default();
        assert_eq!(me.damage, 1000);
        let total = eog.teams[0]
            .players
            .iter()
            .map(EogLine::of)
            .fold(EogLine::default(), EogLine::add);
        assert_eq!(total.kills, 10);
        assert_eq!(kill_participation(me, total), Some(100.0));
        assert_eq!(kill_participation(me, EogLine::default()), None);
        assert_eq!(eog_me(&eog).and_then(|p| eog_won(&eog, p)), Some(true));
    }
}
