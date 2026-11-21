//! Home: the logged-in player's profile.
//!
//! - Not connected: a "waiting for the League client" card that lists what
//!   Riftlight does once a client is found, with Refresh and Settings
//!   buttons.
//! - Connected: a header with profile icon, Riot ID (`name` primary, `#tag`
//!   secondary) and level. Under it a fixed 320px left column with the
//!   Ranked Solo/Duo and Ranked Flex cards (tier badge, division, LP bar,
//!   W/L, win rate) and a summary of the loaded games (win rate, KDA, CS per
//!   minute, most played champions). The right column shows the last end of
//!   game summary when there is one, then the last 20 games from the LCU
//!   match history, newest first.
//!
//! Everything is computed from `AppState` on each render. The data set is
//! at most 20 games, so there is nothing worth caching.

use std::collections::HashMap;
use std::time::{SystemTime, UNIX_EPOCH};

use gpui::{
    AnyElement, Context, Div, Entity, IntoElement, Render, Rgba, SharedString, Subscription,
    Window, div, prelude::*, px, relative,
};
use rl_engine::Command;
use rl_engine::lcu::models::{
    EogPlayer, EogStatsBlock, MatchHistoryGame, MatchParticipant, RankedQueueStats, Summoner,
};

use crate::assets::icons;
use crate::components::{
    ButtonStyle, avatar, button, card, champion_icon, empty_state, icon, item_icon, rune_icon,
    section_header, skeleton, stat_pill, tooltip,
};
use crate::state::AppState;
use crate::theme;
use crate::views::Page;

/// Width of the left column (ranked cards and summary).
const LEFT_COLUMN: gpui::Pixels = px(320.);
/// Most games listed. The engine loads 20.
const MATCH_LIMIT: usize = 20;
/// Games shorter than this count as remakes: no win or loss, left out of
/// the summary.
const REMAKE_SECONDS: u64 = 300;
/// Champions listed under "Most played".
const MOST_PLAYED: usize = 5;

/// LCU queue type of ranked solo/duo.
const QUEUE_SOLO: &str = "RANKED_SOLO_5x5";
/// LCU queue type of ranked flex.
const QUEUE_FLEX: &str = "RANKED_FLEX_SR";

/// The Home page.
pub struct HomePage {
    state: Entity<AppState>,
    _observe: Subscription,
}

impl HomePage {
    /// Creates the page. Called once by `Pages::new`.
    pub fn new(state: Entity<AppState>, cx: &mut Context<Self>) -> Self {
        let _observe = cx.observe(&state, |_, _, cx| cx.notify());
        Self { state, _observe }
    }
}

impl Render for HomePage {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let entity = self.state.clone();
        let state = self.state.read(cx);

        if !state.connected() {
            return waiting_view(state, &entity);
        }
        let Some(summoner) = &state.summoner else {
            return loading_view(state);
        };

        let now = now_ms();
        let games = my_games(state, summoner);
        let summary = Summary::from_games(&games);

        let left = div()
            .flex()
            .flex_col()
            .flex_none()
            .w(LEFT_COLUMN)
            .gap(theme::SPACE_4)
            .child(ranked_card(state, "Ranked Solo/Duo", QUEUE_SOLO))
            .child(ranked_card(state, "Ranked Flex", QUEUE_FLEX))
            .child(summary_card(state, &entity, &summary));

        let right = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .gap(theme::SPACE_4)
            .when_some(state.end_of_game.as_deref(), |el, eog| {
                el.child(end_of_game_card(state, eog, now))
            })
            .child(match_history_card(state, &games, now));

        div()
            .flex()
            .flex_col()
            .gap(theme::SPACE_4)
            .child(header(state, summoner))
            .child(
                div()
                    .flex()
                    .items_start()
                    .gap(theme::SPACE_4)
                    .child(left)
                    .child(right),
            )
    }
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
                    .child(
                        div()
                            .text_size(theme::MICRO)
                            .font_weight(theme::SEMIBOLD)
                            .text_color(theme::TEXT_LABEL)
                            .child("ONCE CONNECTED, RIFTLIGHT WILL"),
                    )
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

/// Shown while connected but the summoner has not arrived yet.
fn loading_view(state: &AppState) -> Div {
    let commands = state.commands.clone();
    div().flex().flex_col().gap(theme::SPACE_4).child(
        card()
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
                            .gap(theme::SPACE_2)
                            .child(skeleton(px(200.), px(22.)))
                            .child(skeleton(px(120.), px(14.))),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(theme::META)
                            .text_color(theme::TEXT_SECONDARY)
                            .child("Connected to the League client. Loading your profile..."),
                    )
                    .child(
                        button("home-refresh", "Refresh", ButtonStyle::Secondary)
                            .on_click(move |_, _, _| commands.send(Command::Refresh)),
                    ),
            ),
    )
}

// ---------------------------------------------------------------- header

fn header(state: &AppState, summoner: &Summoner) -> Div {
    let commands = state.commands.clone();
    let (name, tag) = if summoner.game_name.is_empty() {
        (summoner.display_name.clone(), String::new())
    } else if summoner.tag_line.is_empty() {
        (summoner.game_name.clone(), String::new())
    } else {
        (
            summoner.game_name.clone(),
            format!("#{}", summoner.tag_line),
        )
    };
    let level_pill = div()
        .absolute()
        .bottom(px(-8.))
        .left_0()
        .right_0()
        .flex()
        .justify_center()
        .child(
            div()
                .px(theme::SPACE_2)
                .rounded(px(9.))
                .bg(theme::SHADE10)
                .border_1()
                .border_color(theme::BORDER)
                .text_size(theme::MICRO)
                .font_weight(theme::SEMIBOLD)
                .text_color(theme::TEXT)
                .child(summoner.summoner_level.to_string()),
        );

    div()
        .flex()
        .items_center()
        .gap(theme::SPACE_4)
        .child(
            div()
                .relative()
                .flex_none()
                .size(px(64.))
                .child(avatar(
                    state.profile_icon_image(summoner.profile_icon_id),
                    &name,
                    px(64.),
                ))
                .child(level_pill),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .gap(theme::SPACE_1)
                .child(
                    div()
                        .flex()
                        .items_baseline()
                        .gap(theme::SPACE_1)
                        .text_size(theme::TITLE)
                        .font_weight(theme::SEMIBOLD)
                        .child(div().text_color(theme::TEXT).child(name))
                        .child(div().text_color(theme::TEXT_HINT).child(tag)),
                )
                .child(
                    div()
                        .text_size(theme::META)
                        .text_color(theme::TEXT_SECONDARY)
                        .child(format!("Level {}", summoner.summoner_level)),
                ),
        )
        .child(
            button("home-refresh", "Refresh", ButtonStyle::Secondary)
                .on_click(move |_, _, _| commands.send(Command::Refresh)),
        )
}

// ---------------------------------------------------------------- ranked

fn ranked_card(state: &AppState, title: &'static str, queue_type: &str) -> Div {
    let card = card().child(section_header(title));
    let Some(ranked) = &state.ranked else {
        return card.child(
            div()
                .flex()
                .items_center()
                .gap(theme::SPACE_3)
                .child(skeleton(px(56.), px(56.)))
                .child(skeleton(px(160.), px(36.))),
        );
    };
    let queue = ranked.queue(queue_type);
    let Some(queue) = queue.filter(|q| q.is_ranked()) else {
        return card.child(unranked_row(queue));
    };

    let colors = theme::rank_colors(&queue.tier);
    let apex = is_apex(&queue.tier);
    let rank = if apex || queue.division.is_empty() || queue.division == "NA" {
        tier_name(&queue.tier)
    } else {
        format!("{} {}", tier_name(&queue.tier), queue.division)
    };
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

    card.child(
        div()
            .flex()
            .items_center()
            .gap(theme::SPACE_3)
            .child(rank_emblem(&queue.tier, px(56.)))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .gap(theme::SPACE_1)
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
                                    .child(rank),
                            )
                            .child(
                                div()
                                    .text_size(theme::META)
                                    .text_color(theme::TEXT)
                                    .child(format!("{} LP", queue.league_points)),
                            ),
                    )
                    .child(
                        div()
                            .h(px(4.))
                            .w_full()
                            .rounded(px(2.))
                            .bg(theme::RAISED)
                            .child(
                                div()
                                    .h_full()
                                    .w(relative(progress))
                                    .rounded(px(2.))
                                    .bg(colors.fill),
                            ),
                    )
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
            ),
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
                        .child(detail),
                ),
        )
}

/// Tier emblem: a rounded badge tinted with the tier fill color, showing
/// the tier's initials. Riftlight has no tier artwork of its own.
fn rank_emblem(tier: &str, size: gpui::Pixels) -> Div {
    let colors = theme::rank_colors(tier);
    div()
        .size(size)
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(theme::RADIUS_CARD)
        .bg(theme::mix(theme::SURFACE, colors.fill, 0.25))
        .border_2()
        .border_color(colors.fill)
        .text_size(size * 0.36)
        .font_weight(theme::BOLD)
        .text_color(colors.text)
        .child(tier_initials(tier))
}

// ---------------------------------------------------------------- summary

/// Per-champion totals over the loaded games.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct ChampionTotals {
    champion_id: i64,
    games: u32,
    wins: u32,
    kills: i64,
    deaths: i64,
    assists: i64,
}

/// Totals over the loaded games, remakes excluded.
#[derive(Debug, Clone, Default, PartialEq)]
struct Summary {
    games: u32,
    wins: u32,
    kills: i64,
    deaths: i64,
    assists: i64,
    cs: i64,
    seconds: u64,
    /// Most played first; ties by more wins, then champion id.
    champions: Vec<ChampionTotals>,
}

impl Summary {
    fn from_games(games: &[(&MatchHistoryGame, &MatchParticipant)]) -> Summary {
        let mut summary = Summary::default();
        let mut champions: HashMap<i64, ChampionTotals> = HashMap::new();
        for (game, me) in games {
            if game.game_duration < REMAKE_SECONDS {
                continue;
            }
            let s = &me.stats;
            summary.games += 1;
            summary.wins += u32::from(s.win);
            summary.kills += s.kills;
            summary.deaths += s.deaths;
            summary.assists += s.assists;
            summary.cs += s.cs();
            summary.seconds += game.game_duration;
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
        }
        let mut champions: Vec<_> = champions.into_values().collect();
        champions.sort_by(|a, b| {
            b.games
                .cmp(&a.games)
                .then(b.wins.cmp(&a.wins))
                .then(a.champion_id.cmp(&b.champion_id))
        });
        summary.champions = champions;
        summary
    }

    fn cs_per_minute(&self) -> Option<f64> {
        (self.seconds > 0).then(|| self.cs as f64 / (self.seconds as f64 / 60.0))
    }
}

fn summary_card(state: &AppState, entity: &Entity<AppState>, summary: &Summary) -> Div {
    let card = card().child(section_header("Recent performance"));
    if state.match_history.is_none() {
        return card.child(skeleton(LEFT_COLUMN - theme::SPACE_4 * 2., px(56.)));
    }
    if summary.games == 0 {
        return card.child(empty_state("No finished games loaded."));
    }

    let losses = summary.games - summary.wins;
    let wr = win_rate(i64::from(summary.wins), i64::from(summary.games)).unwrap_or(0.0);
    let n = f64::from(summary.games);
    let averages = format!(
        "{:.1} / {:.1} / {:.1} average over {} games, {}W {}L",
        summary.kills as f64 / n,
        summary.deaths as f64 / n,
        summary.assists as f64 / n,
        summary.games,
        summary.wins,
        losses,
    );

    let champions = summary
        .champions
        .iter()
        .take(MOST_PLAYED)
        .enumerate()
        .map(|(i, c)| champion_row(state, entity, i, c));

    card.child(
        div()
            .flex()
            .gap(theme::SPACE_2)
            .child(stat_pill("Win rate", format!("{wr:.0}%")).flex_1())
            .child(
                stat_pill(
                    "KDA",
                    kda_text(summary.kills, summary.deaths, summary.assists),
                )
                .flex_1(),
            )
            .child(
                stat_pill(
                    "CS/min",
                    summary
                        .cs_per_minute()
                        .map_or_else(|| "--".to_owned(), |v| format!("{v:.1}")),
                )
                .flex_1(),
            ),
    )
    .child(
        div()
            .text_size(theme::CAPTION)
            .text_color(theme::TEXT_SECONDARY)
            .child(averages),
    )
    .child(
        div()
            .pt(theme::SPACE_1)
            .text_size(theme::MICRO)
            .font_weight(theme::SEMIBOLD)
            .text_color(theme::TEXT_LABEL)
            .child("MOST PLAYED"),
    )
    .child(div().flex().flex_col().children(champions))
}

/// A most played champion. Clicking it opens the champion's build page.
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
    let wr = win_rate(i64::from(c.wins), i64::from(c.games)).unwrap_or(0.0);
    let ratio = kda_ratio(c.kills, c.deaths, c.assists);
    let entity = entity.clone();
    let champion_id = c.champion_id;
    div()
        .id(("home-champ", index))
        .flex()
        .items_center()
        .gap(theme::SPACE_2)
        .py(theme::SPACE_1)
        .px(theme::SPACE_1)
        .rounded(theme::RADIUS_SMALL)
        .cursor_pointer()
        .hover(|s| s.bg(theme::HOVER))
        .tooltip(tooltip(format!("Open the {name} build")))
        .on_click(move |_, _, cx| {
            entity.update(cx, |s, cx| s.open_champion(champion_id, None, cx));
        })
        .child(champion_icon(
            state.champion_image(c.champion_id),
            &name,
            px(32.),
        ))
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .truncate()
                        .text_size(theme::BODY)
                        .font_weight(theme::SEMIBOLD)
                        .text_color(theme::TEXT)
                        .child(name),
                )
                .child(
                    div()
                        .text_size(theme::CAPTION)
                        .text_color(kda_color(ratio))
                        .child(format!("{} KDA", kda_text(c.kills, c.deaths, c.assists))),
                ),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .items_end()
                .child(
                    div()
                        .text_size(theme::BODY)
                        .font_weight(theme::SEMIBOLD)
                        .text_color(win_rate_color(wr))
                        .child(format!("{wr:.0}%")),
                )
                .child(
                    div()
                        .text_size(theme::CAPTION)
                        .text_color(theme::TEXT_SECONDARY)
                        .child(format!("{}W {}L", c.wins, c.games - c.wins)),
                ),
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

fn end_of_game_card(state: &AppState, eog: &EogStatsBlock, now: u64) -> Div {
    let card = card().child(section_header("Last game"));
    let Some(me) = eog_me(eog) else {
        return card.child(empty_state("The client sent no stats for the last game."));
    };
    let seconds = u64::try_from(eog.game_length).unwrap_or(0);
    let outcome = if seconds > 0 && seconds < REMAKE_SECONDS {
        Some(Outcome::Remake)
    } else {
        eog_won(eog, me).map(Outcome::from_win)
    };
    let name = if me.champion_name.is_empty() {
        state
            .champion_name(me.champion_id)
            .unwrap_or("Unknown")
            .to_owned()
    } else {
        me.champion_name.clone()
    };
    let stat = |key: &str| me.stat(key).unwrap_or(0);
    let (kills, deaths, assists) = (
        stat("CHAMPIONS_KILLED"),
        stat("NUM_DEATHS"),
        stat("ASSISTS"),
    );
    let cs = stat("MINIONS_KILLED") + stat("NEUTRAL_MINIONS_KILLED");
    let ratio = kda_ratio(kills, deaths, assists);
    let ended = u64::try_from(eog.end_of_game_timestamp).unwrap_or(0);
    let meta = [
        eog_queue_name(eog),
        format_duration(seconds),
        time_ago(ended, now),
    ]
    .into_iter()
    .filter(|s| !s.is_empty())
    .collect::<Vec<_>>()
    .join("  ·  ");
    let color = outcome.map_or(theme::TEXT_SECONDARY, Outcome::color);

    let items: Vec<i64> = me.items.iter().copied().take(7).collect();

    card.child(
        div()
            .flex()
            .items_center()
            .gap(theme::SPACE_4)
            .child(
                div()
                    .flex_none()
                    .rounded(px(8.))
                    .border_2()
                    .border_color(color)
                    .child(champion_icon(
                        state.champion_image(me.champion_id),
                        &name,
                        px(52.),
                    )),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .gap(theme::SPACE_1)
                    .child(
                        div()
                            .flex()
                            .items_baseline()
                            .gap(theme::SPACE_2)
                            .child(
                                div()
                                    .text_size(theme::HEADING)
                                    .font_weight(theme::SEMIBOLD)
                                    .text_color(color)
                                    .child(outcome.map_or("Game over", Outcome::label)),
                            )
                            .child(
                                div()
                                    .text_size(theme::BODY)
                                    .text_color(theme::TEXT)
                                    .child(name),
                            ),
                    )
                    .child(
                        div()
                            .text_size(theme::META)
                            .text_color(theme::TEXT_SECONDARY)
                            .child(meta),
                    ),
            )
            .child(stat_pair(
                format!("{kills} / {deaths} / {assists}"),
                theme::TEXT,
                format!("{} KDA", kda_text(kills, deaths, assists)),
                kda_color(ratio),
            ))
            .child(stat_pair(
                format!("{cs} CS"),
                theme::TEXT,
                per_minute(cs, seconds).map_or_else(String::new, |v| format!("{v:.1}/min")),
                theme::TEXT_SECONDARY,
            ))
            .child(stat_pair(
                format_thousands(stat("GOLD_EARNED")),
                theme::YELLOW,
                "Gold".to_owned(),
                theme::TEXT_SECONDARY,
            ))
            .child(stat_pair(
                format_thousands(stat("TOTAL_DAMAGE_DEALT_TO_CHAMPIONS")),
                theme::TEXT,
                "Damage".to_owned(),
                theme::TEXT_SECONDARY,
            ))
            .child(items_grid(state, "home-eog-item", 0, &items)),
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

fn match_history_card(
    state: &AppState,
    games: &[(&MatchHistoryGame, &MatchParticipant)],
    now: u64,
) -> Div {
    let title = if games.is_empty() {
        "Recent games".to_owned()
    } else {
        format!("Recent games ({})", games.len())
    };
    let card = card().child(section_header(title));
    if state.match_history.is_none() {
        return card.children((0..3).map(|_| skeleton(px(480.), px(72.)).w_full()));
    }
    if games.is_empty() {
        return card.child(empty_state("No games in your match history yet."));
    }
    card.gap(theme::SPACE_2).children(
        games
            .iter()
            .enumerate()
            .map(|(i, (game, me))| match_row(state, i, game, me, now)),
    )
}

fn match_row(
    state: &AppState,
    index: usize,
    game: &MatchHistoryGame,
    me: &MatchParticipant,
    now: u64,
) -> Div {
    let s = &me.stats;
    let outcome = if game.game_duration < REMAKE_SECONDS {
        Outcome::Remake
    } else {
        Outcome::from_win(s.win)
    };
    let color = outcome.color();
    let name = state
        .champion_name(me.champion_id)
        .unwrap_or("Unknown")
        .to_owned();
    let ratio = kda_ratio(s.kills, s.deaths, s.assists);
    let ended = game.game_creation + game.game_duration * 1000;
    let when = [format_duration(game.game_duration), time_ago(ended, now)]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("  ·  ");

    div()
        .flex()
        .items_center()
        .gap(theme::SPACE_3)
        .py(theme::SPACE_2)
        .pl(theme::SPACE_3)
        .pr(theme::SPACE_3)
        .rounded(theme::RADIUS_SMALL)
        .bg(theme::mix(theme::SURFACE, color, 0.08))
        .border_l_4()
        .border_color(color)
        .child(champion_icon(
            state.champion_image(me.champion_id),
            &name,
            px(48.),
        ))
        // Result, queue, duration and age.
        .child(
            div()
                .flex()
                .flex_col()
                .flex_none()
                .w(px(128.))
                .child(
                    div()
                        .text_size(theme::BODY)
                        .font_weight(theme::SEMIBOLD)
                        .text_color(color)
                        .child(outcome.label()),
                )
                .child(
                    div()
                        .truncate()
                        .text_size(theme::META)
                        .text_color(theme::TEXT_SECONDARY)
                        .child(queue_name(game.queue_id, &game.game_mode)),
                )
                .child(
                    div()
                        .truncate()
                        .text_size(theme::CAPTION)
                        .text_color(theme::TEXT_HINT)
                        .child(when),
                ),
        )
        // Summoner spells and runes.
        .child(
            div()
                .flex()
                .flex_none()
                .gap(px(2.))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .child(square_icon(state.spell_image(me.spell1_id), px(20.)))
                        .child(square_icon(state.spell_image(me.spell2_id), px(20.))),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap(px(2.))
                        .child(rune_icon(
                            (s.perk0 > 0).then(|| state.rune_image(s.perk0)).flatten(),
                            px(20.),
                        ))
                        .child(rune_icon(
                            (s.perk_sub_style > 0)
                                .then(|| state.rune_image(s.perk_sub_style))
                                .flatten(),
                            px(16.),
                        )),
                ),
        )
        // K/D/A and ratio.
        .child(div().flex_1().min_w_0().child(stat_pair(
            format!("{} / {} / {}", s.kills, s.deaths, s.assists),
            theme::TEXT,
            format!("{} KDA", kda_text(s.kills, s.deaths, s.assists)),
            kda_color(ratio),
        )))
        // CS.
        .child(
            div().flex_none().w(px(76.)).child(stat_pair(
                format!("{} CS", s.cs()),
                theme::TEXT,
                per_minute(s.cs(), game.game_duration)
                    .map_or_else(String::new, |v| format!("{v:.1}/min")),
                theme::TEXT_SECONDARY,
            )),
        )
        .child(items_grid(state, "home-item", index * 8 + 8, &s.items()))
}

// ---------------------------------------------------------------- shared pieces

/// A value over a smaller detail line.
fn stat_pair(value: String, value_color: Rgba, detail: String, detail_color: Rgba) -> Div {
    div()
        .flex()
        .flex_col()
        .flex_none()
        .child(
            div()
                .text_size(theme::BODY)
                .font_weight(theme::SEMIBOLD)
                .text_color(value_color)
                .child(value),
        )
        .child(
            div()
                .text_size(theme::CAPTION)
                .text_color(detail_color)
                .child(detail),
        )
}

/// A square (summoner spell) icon with an empty raised slot for `None`.
fn square_icon(path: Option<std::path::PathBuf>, size: gpui::Pixels) -> AnyElement {
    match path {
        Some(path) => gpui::img(path)
            .size(size)
            .flex_none()
            .rounded(px(4.))
            .into_any_element(),
        None => div()
            .size(size)
            .flex_none()
            .rounded(px(4.))
            .bg(theme::RAISED)
            .into_any_element(),
    }
}

/// Items as in game: two rows of three, the trinket (seventh slot) to the
/// right. Each filled slot has its item name as a tooltip. `id_base` keeps
/// element ids unique across rows.
fn items_grid(state: &AppState, id: &'static str, id_base: usize, items: &[i64]) -> Div {
    let size = px(24.);
    let slot = |i: usize| -> AnyElement {
        let item = items.get(i).copied().unwrap_or(0);
        if item <= 0 {
            return item_icon(None, size);
        }
        let name: SharedString = state
            .static_data
            .as_ref()
            .and_then(|d| d.item(item))
            .map_or_else(|| format!("Item {item}"), |it| it.name.clone())
            .into();
        div()
            .id((id, id_base + i))
            .flex_none()
            .tooltip(tooltip(name))
            .child(item_icon(state.item_image(item), size))
            .into_any_element()
    };
    let row = |range: std::ops::Range<usize>| div().flex().gap(px(2.)).children(range.map(slot));
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(4.))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(row(0..3))
                .child(row(3..6)),
        )
        .child(slot(6))
}

/// Result of a game.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Outcome {
    Win,
    Loss,
    Remake,
}

impl Outcome {
    fn from_win(win: bool) -> Outcome {
        if win { Outcome::Win } else { Outcome::Loss }
    }

    fn label(self) -> &'static str {
        match self {
            Outcome::Win => "Victory",
            Outcome::Loss => "Defeat",
            Outcome::Remake => "Remake",
        }
    }

    fn color(self) -> Rgba {
        match self {
            Outcome::Win => theme::WIN,
            Outcome::Loss => theme::LOSS,
            Outcome::Remake => theme::NEUTRAL,
        }
    }
}

// ---------------------------------------------------------------- pure helpers

/// Display name of a queue id, from Riot's `queues.json`
/// (static.developer.riotgames.com/docs/lol/queues.json). Unknown ids fall
/// back to the game mode, then to "Queue <id>".
fn queue_name(queue_id: i64, game_mode: &str) -> String {
    let name = match queue_id {
        0 => "Custom",
        400 => "Normal Draft",
        420 => "Ranked Solo/Duo",
        430 => "Normal Blind",
        440 => "Ranked Flex",
        450 => "ARAM",
        480 => "Swiftplay",
        490 => "Quickplay",
        700 => "Clash",
        720 => "ARAM Clash",
        830 | 870 => "Co-op vs AI Intro",
        840 | 880 => "Co-op vs AI Beginner",
        850 | 890 => "Co-op vs AI Intermediate",
        900 | 1010 => "ARURF",
        920 => "Poro King",
        1020 => "One for All",
        1300 => "Nexus Blitz",
        1400 => "Ultimate Spellbook",
        1700 | 1710 => "Arena",
        1810..=1840 => "Swarm",
        1900 => "Pick URF",
        2000..=2020 => "Tutorial",
        2300 => "Brawl",
        2400 => "ARAM: Mayhem",
        _ => return game_mode_name(game_mode).unwrap_or_else(|| format!("Queue {queue_id}")),
    };
    name.to_owned()
}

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
        QUEUE_SOLO => "Ranked Solo/Duo".to_owned(),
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

fn tier_name(tier: &str) -> String {
    title_case(tier)
}

/// Master and above have no divisions.
fn is_apex(tier: &str) -> bool {
    matches!(
        tier.to_ascii_uppercase().as_str(),
        "MASTER" | "GRANDMASTER" | "CHALLENGER"
    )
}

/// Letters on the tier emblem.
fn tier_initials(tier: &str) -> &'static str {
    match tier.to_ascii_uppercase().as_str() {
        "IRON" => "I",
        "BRONZE" => "B",
        "SILVER" => "S",
        "GOLD" => "G",
        "PLATINUM" => "P",
        "EMERALD" => "E",
        "DIAMOND" => "D",
        "MASTER" => "M",
        "GRANDMASTER" => "GM",
        "CHALLENGER" => "C",
        _ => "--",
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

/// "3.25", or "Perfect" without deaths.
fn kda_text(kills: i64, deaths: i64, assists: i64) -> String {
    kda_ratio(kills, deaths, assists).map_or_else(|| "Perfect".to_owned(), |r| format!("{r:.2}"))
}

/// Gold at 5.0 and above (and perfect), cool accent from 3.0, else primary
/// text.
fn kda_color(ratio: Option<f64>) -> Rgba {
    match ratio {
        None => theme::YELLOW,
        Some(r) if r >= 5.0 => theme::YELLOW,
        Some(r) if r >= 3.0 => theme::TURQ,
        Some(_) => theme::TEXT,
    }
}

/// `value` per minute of a game of `seconds`.
fn per_minute(value: i64, seconds: u64) -> Option<f64> {
    (seconds > 0).then(|| value as f64 * 60.0 / seconds as f64)
}

/// `m:ss`, or empty for zero.
fn format_duration(seconds: u64) -> String {
    if seconds == 0 {
        return String::new();
    }
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

/// `12,345`.
fn format_thousands(value: i64) -> String {
    let digits = value.unsigned_abs().to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3 + 1);
    if value < 0 {
        out.push('-');
    }
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

/// "5 minutes ago" for an epoch-millisecond time. Empty when unknown.
fn time_ago(then_ms: u64, now_ms: u64) -> String {
    if then_ms == 0 || now_ms == 0 {
        return String::new();
    }
    let secs = now_ms.saturating_sub(then_ms) / 1000;
    let (n, unit) = match secs {
        0..60 => return "just now".to_owned(),
        60..3_600 => (secs / 60, "minute"),
        3_600..86_400 => (secs / 3_600, "hour"),
        86_400..2_592_000 => (secs / 86_400, "day"),
        2_592_000..31_536_000 => (secs / 2_592_000, "month"),
        _ => (secs / 31_536_000, "year"),
    };
    if n == 1 {
        format!("1 {unit} ago")
    } else {
        format!("{n} {unit}s ago")
    }
}

/// Current time in epoch milliseconds, 0 if the clock is before 1970.
fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rl_engine::lcu::models::ParticipantStats;

    #[test]
    fn queue_names() {
        assert_eq!(queue_name(420, "CLASSIC"), "Ranked Solo/Duo");
        assert_eq!(queue_name(440, "CLASSIC"), "Ranked Flex");
        assert_eq!(queue_name(1700, "CHERRY"), "Arena");
        assert_eq!(queue_name(9999, "CHERRY"), "Arena");
        assert_eq!(queue_name(9999, "NEWMODE"), "Newmode");
        assert_eq!(queue_name(9999, ""), "Queue 9999");
    }

    #[test]
    fn kda() {
        assert_eq!(kda_text(10, 4, 3), "3.25");
        assert_eq!(kda_text(5, 0, 7), "Perfect");
        assert_eq!(kda_color(Some(5.0)), theme::YELLOW);
        assert_eq!(kda_color(Some(3.0)), theme::TURQ);
        assert_eq!(kda_color(Some(2.9)), theme::TEXT);
    }

    #[test]
    fn formatting() {
        assert_eq!(format_duration(1_865), "31:05");
        assert_eq!(format_duration(0), "");
        assert_eq!(format_thousands(12_345), "12,345");
        assert_eq!(format_thousands(999), "999");
        assert_eq!(format_thousands(1_000_000), "1,000,000");
        assert_eq!(title_case("GRANDMASTER"), "Grandmaster");
        assert_eq!(title_case("RANKED_FLEX_SR"), "Ranked Flex Sr");
    }

    #[test]
    fn ages() {
        let now = 10_000_000_000;
        assert_eq!(time_ago(now - 30_000, now), "just now");
        assert_eq!(time_ago(now - 60_000, now), "1 minute ago");
        assert_eq!(time_ago(now - 7_200_000, now), "2 hours ago");
        assert_eq!(time_ago(now - 3 * 86_400_000, now), "3 days ago");
        assert_eq!(time_ago(0, now), "");
    }

    #[test]
    fn summary_skips_remakes_and_ranks_champions() {
        let game = |duration, champion_id, win, kills, deaths| {
            let me = MatchParticipant {
                champion_id,
                stats: ParticipantStats {
                    win,
                    kills,
                    deaths,
                    assists: 1,
                    total_minions_killed: 100,
                    ..Default::default()
                },
                ..Default::default()
            };
            let game = MatchHistoryGame {
                game_duration: duration,
                ..Default::default()
            };
            (game, me)
        };
        let data = [
            game(1_800, 1, true, 5, 1),
            game(1_200, 2, false, 1, 5),
            game(1_500, 2, true, 3, 3),
            game(200, 3, false, 0, 0),
        ];
        let refs: Vec<_> = data.iter().map(|(g, p)| (g, p)).collect();
        let s = Summary::from_games(&refs);
        assert_eq!(s.games, 3);
        assert_eq!(s.wins, 2);
        assert_eq!(s.kills, 9);
        assert_eq!(s.champions.len(), 2);
        assert_eq!(s.champions[0].champion_id, 2);
        assert_eq!(s.champions[0].games, 2);
        assert_eq!(s.cs_per_minute(), Some(300.0 / 75.0));
    }
}
