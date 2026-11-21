//! Summoner Search: look up any player by Riot ID.
//!
//! The page has three parts, top to bottom:
//! - The search card: a platform picker (the platform is the
//!   `settings.platform` the engine uses for lookups, so changing it here
//!   also changes it in Settings), the Riot ID input (`Name#TAG`) and the
//!   Search button. Enter in the input also searches. Without a Riot API key
//!   the card says so and links to Settings.
//! - Recent searches: chips of the last players found in this session,
//!   newest first. They are page-local and not saved.
//! - The result, from `state.lookup`: a hint while idle, skeletons while
//!   loading, the error with Retry (and an API key hint for 401, 403 and
//!   missing key errors), or the profile: header (profile icon, Riot ID,
//!   level, platform), ranked entries, top champion masteries and the last
//!   matches drawn with the shared [`match_row`](super::match_row) card.

// The shared match card lives next to the pages. It is declared here so this
// page does not have to edit `views/mod.rs`; the integrator should move this
// to `pub mod match_row;` in `views/mod.rs` so Home can use it too.
#[path = "match_row.rs"]
pub mod match_row;

use gpui::{
    Context, Div, Entity, IntoElement, Render, Subscription, Transformation, Window, div,
    prelude::*, px, radians, relative,
};
use rl_engine::riot_api::Platform;
use rl_engine::riot_api::dto::{AccountDto, ChampionMasteryDto, LeagueEntryDto};
use rl_engine::{RankView, SummonerProfile};

use self::match_row::{MatchSummary, kda_color, kda_text, match_row};
use crate::assets::icons;
use crate::components::{
    ButtonStyle, TextInput, TextInputEvent, avatar, button, card, champion_icon, empty_state, icon,
    icon_button, rank_label, section_header, skeleton,
};
use crate::state::{AppState, LookupState};
use crate::theme;
use crate::views::Page;

/// Most recent searches kept on the page.
const MAX_RECENT: usize = 8;

/// Most masteries listed.
const MAX_MASTERIES: usize = 7;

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

/// What the last lookup attempt is waiting for, checked when the state
/// changes.
enum LookupOutcome {
    Pending,
    Found(RecentSearch),
    Failed,
}

/// The Summoner Search page.
pub struct SearchPage {
    state: Entity<AppState>,
    input: Entity<TextInput>,
    /// The platform chip list is expanded.
    platform_picker_open: bool,
    /// Players found in this session, newest first.
    recent: Vec<RecentSearch>,
    /// Riot ID of the last lookup, for Retry and Refresh.
    last_query: String,
    /// Platform the last lookup ran on.
    searched_platform: Option<Platform>,
    /// A lookup was sent and its result has not been seen yet.
    awaiting_result: bool,
    _subscriptions: Vec<Subscription>,
}

impl SearchPage {
    /// Creates the page. Called once by `Pages::new`.
    pub fn new(state: Entity<AppState>, cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| TextInput::new("Riot ID, e.g. Name#TAG", cx));
        let _subscriptions = vec![
            cx.observe(&state, |page, _, cx| {
                page.record_result(cx);
                cx.notify();
            }),
            cx.subscribe(&input, |page, _, event, cx| {
                if *event == TextInputEvent::Submitted {
                    page.search(cx);
                }
            }),
        ];
        Self {
            state,
            input,
            platform_picker_open: false,
            recent: Vec::new(),
            last_query: String::new(),
            searched_platform: None,
            awaiting_result: false,
            _subscriptions,
        }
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
        self.searched_platform = Some(self.state.read(cx).settings.platform);
        self.awaiting_result = true;
        self.platform_picker_open = false;
        self.state
            .update(cx, |state, cx| state.lookup_summoner(&riot_id, cx));
        self.last_query = riot_id;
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

    /// Adds a found player to the recent list once per lookup.
    fn record_result(&mut self, cx: &mut Context<Self>) {
        if !self.awaiting_result {
            return;
        }
        let state = self.state.read(cx);
        let outcome = match &state.lookup {
            LookupState::Idle | LookupState::Loading(_) => LookupOutcome::Pending,
            LookupState::Failed(_) => LookupOutcome::Failed,
            LookupState::Found(profile) => LookupOutcome::Found(RecentSearch {
                riot_id: riot_id_text(&profile.account).unwrap_or_else(|| self.last_query.clone()),
                platform: self.searched_platform.unwrap_or(state.settings.platform),
                profile_icon_id: profile.summoner.profile_icon_id,
            }),
        };
        match outcome {
            LookupOutcome::Pending => {}
            LookupOutcome::Failed => self.awaiting_result = false,
            LookupOutcome::Found(entry) => {
                self.awaiting_result = false;
                self.recent.retain(|r| {
                    !(r.platform == entry.platform
                        && r.riot_id.eq_ignore_ascii_case(&entry.riot_id))
                });
                self.recent.insert(0, entry);
                self.recent.truncate(MAX_RECENT);
            }
        }
    }

    fn open_settings(&mut self, cx: &mut Context<Self>) {
        self.state
            .update(cx, |state, cx| state.navigate(Page::Settings, cx));
    }

    // ------------------------------------------------------------ search card

    fn search_card(&self, state: &AppState, has_key: bool, cx: &Context<Self>) -> Div {
        let platform = state.settings.platform;
        let chevron = icon(icons::CHEVRON_RIGHT, px(14.), theme::TEXT_LABEL).with_transformation(
            Transformation::rotate(radians(if self.platform_picker_open {
                -std::f32::consts::FRAC_PI_2
            } else {
                std::f32::consts::FRAC_PI_2
            })),
        );
        let picker_button = div()
            .id("search-platform")
            .flex()
            .flex_none()
            .items_center()
            .justify_between()
            .gap(theme::SPACE_2)
            .w(px(96.))
            .h(theme::CONTROL_HEIGHT)
            .px(theme::SPACE_3)
            .bg(theme::RAISED)
            .border_1()
            .border_color(if self.platform_picker_open {
                theme::PRIMARY
            } else {
                theme::BORDER
            })
            .rounded(theme::RADIUS_SMALL)
            .cursor_pointer()
            .hover(|s| s.bg(theme::HOVER))
            .text_size(theme::BODY)
            .font_weight(theme::SEMIBOLD)
            .text_color(theme::TEXT)
            .child(platform_short(platform))
            .child(chevron)
            .on_click(cx.listener(|page, _, _, cx| {
                page.platform_picker_open = !page.platform_picker_open;
                cx.notify();
            }));

        card()
            .child(section_header("Summoner Search"))
            .child(
                div()
                    .flex()
                    .gap(theme::SPACE_2)
                    .child(picker_button)
                    .child(div().flex_1().child(self.input.clone()))
                    .child(
                        button("search-submit", "Search", ButtonStyle::Primary)
                            .on_click(cx.listener(|page, _, _, cx| page.search(cx))),
                    ),
            )
            .when(self.platform_picker_open, |card| {
                card.child(self.platform_picker(platform, cx))
            })
            .child(if has_key {
                div()
                    .text_size(theme::META)
                    .text_color(theme::TEXT_HINT)
                    .child(format!(
                        "Searching {}. Riot IDs look like Name#TAG; the tag is shown under the name in the League client.",
                        platform_name(platform)
                    ))
            } else {
                api_key_notice(
                    "Summoner search uses the Riot API and needs your API key.",
                    "Add one in Settings, or set the RIOT_API_KEY environment variable.",
                    "search-key-settings",
                    cx,
                )
            })
    }

    /// The expanded platform list: one chip per platform.
    fn platform_picker(&self, selected: Platform, cx: &Context<Self>) -> Div {
        div()
            .flex()
            .flex_wrap()
            .gap(theme::SPACE_2)
            .p(theme::SPACE_3)
            .bg(theme::SHADE10)
            .rounded(theme::RADIUS_SMALL)
            .children(Platform::ALL.into_iter().enumerate().map(|(i, platform)| {
                let active = platform == selected;
                div()
                    .id(("search-platform-option", i))
                    .flex()
                    .items_center()
                    .gap(theme::SPACE_2)
                    .h(px(30.))
                    .px(theme::SPACE_3)
                    .rounded(theme::RADIUS_SMALL)
                    .border_1()
                    .border_color(if active {
                        theme::PRIMARY
                    } else {
                        theme::BORDER
                    })
                    .bg(if active { theme::SHADE5 } else { theme::RAISED })
                    .cursor_pointer()
                    .hover(|s| s.bg(theme::HOVER))
                    .child(
                        div()
                            .text_size(theme::META)
                            .font_weight(theme::SEMIBOLD)
                            .text_color(theme::TEXT)
                            .child(platform_short(platform)),
                    )
                    .child(
                        div()
                            .text_size(theme::CAPTION)
                            .text_color(theme::TEXT_SECONDARY)
                            .child(platform_name(platform)),
                    )
                    .on_click(cx.listener(move |page, _, _, cx| {
                        page.platform_picker_open = false;
                        page.set_platform(platform, cx);
                        cx.notify();
                    }))
            }))
    }

    // ------------------------------------------------------------ recent searches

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
                    .h(px(32.))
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

    // ------------------------------------------------------------ states

    fn loading(&self, riot_id: &str) -> Div {
        let block = |h: f32| {
            div()
                .w_full()
                .h(px(h))
                .bg(theme::RAISED)
                .rounded(theme::RADIUS_CARD)
        };
        div()
            .flex()
            .flex_col()
            .gap(theme::SPACE_4)
            .child(
                card().child(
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
                                .child(skeleton(px(220.), px(22.)))
                                .child(
                                    div()
                                        .text_size(theme::META)
                                        .text_color(theme::TEXT_SECONDARY)
                                        .child(format!("Looking up {riot_id}...")),
                                ),
                        ),
                ),
            )
            .child(
                div()
                    .flex()
                    .gap(theme::SPACE_4)
                    .child(div().flex_1().child(block(150.)))
                    .child(div().flex_1().child(block(150.))),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(theme::SPACE_2)
                    .children((0..3).map(|_| block(120.))),
            )
    }

    fn failed(&self, error: &str, has_key: bool, cx: &Context<Self>) -> Div {
        let key_problem = !has_key || is_api_key_error(error);
        card()
            .child(section_header("Lookup failed"))
            .child(
                div()
                    .text_size(theme::META)
                    .text_color(theme::LOSS)
                    .child(error.to_owned()),
            )
            .when(key_problem && has_key, |card| {
                card.child(api_key_notice(
                    "Your Riot API key was rejected.",
                    "Development keys expire every 24 hours. Generate a new one at developer.riotgames.com and paste it in Settings.",
                    "search-error-settings",
                    cx,
                ))
            })
            .when(!self.last_query.is_empty(), |card| {
                card.child(
                    div().child(
                        button("search-retry", "Retry", ButtonStyle::Ghost).on_click(
                            cx.listener(|page, _, _, cx| {
                                let query = page.last_query.clone();
                                page.lookup(query, cx);
                            }),
                        ),
                    ),
                )
            })
    }

    // ------------------------------------------------------------ result

    fn profile(&self, profile: &SummonerProfile, state: &AppState, cx: &Context<Self>) -> Div {
        div()
            .flex()
            .flex_col()
            .gap(theme::SPACE_4)
            .child(self.profile_header(profile, state, cx))
            .child(
                div()
                    .flex()
                    .items_start()
                    .gap(theme::SPACE_4)
                    .child(ranked_card(&profile.league_entries).flex_1().min_w(px(0.)))
                    .child(
                        masteries_card(&profile.masteries, state, cx)
                            .flex_1()
                            .min_w(px(0.)),
                    ),
            )
            .child(matches_section(profile, state))
    }

    fn profile_header(
        &self,
        profile: &SummonerProfile,
        state: &AppState,
        cx: &Context<Self>,
    ) -> Div {
        let full = riot_id_text(&profile.account).unwrap_or_else(|| self.last_query.clone());
        let (name, tag) = split_riot_id(&full);
        let platform = self.searched_platform.unwrap_or(state.settings.platform);
        card().child(
            div()
                .flex()
                .items_center()
                .gap(theme::SPACE_3)
                .child(avatar(
                    state.profile_icon_image(profile.summoner.profile_icon_id),
                    name,
                    px(64.),
                ))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .flex()
                        .flex_col()
                        .gap(theme::SPACE_1)
                        .child(
                            div()
                                .flex()
                                .items_baseline()
                                .text_size(theme::TITLE)
                                .font_weight(theme::SEMIBOLD)
                                .child(div().text_color(theme::TEXT).child(name.to_owned()))
                                .child(
                                    div()
                                        .text_color(theme::TEXT_SECONDARY)
                                        .child(tag.to_owned()),
                                ),
                        )
                        .child(
                            div()
                                .text_size(theme::META)
                                .text_color(theme::TEXT_SECONDARY)
                                .child(format!(
                                    "Level {} \u{b7} {}",
                                    profile.summoner.summoner_level,
                                    platform_name(platform)
                                )),
                        ),
                )
                .child(
                    button("search-refresh", "Refresh", ButtonStyle::Secondary).on_click(
                        cx.listener(|page, _, _, cx| {
                            let query = page.last_query.clone();
                            if let Some(platform) = page.searched_platform {
                                page.set_platform(platform, cx);
                            }
                            page.lookup(query, cx);
                        }),
                    ),
                ),
        )
    }
}

impl Render for SearchPage {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let state = self.state.read(cx);
        let has_key = state.settings.api_key().is_some();
        let body = match &state.lookup {
            LookupState::Idle => card()
                .child(empty_state(if has_key {
                    "Enter a Riot ID to see a player's ranks, masteries and recent matches."
                } else {
                    "Add a Riot API key in Settings to search for players."
                }))
                .into_any_element(),
            LookupState::Loading(riot_id) => self.loading(riot_id).into_any_element(),
            LookupState::Failed(error) => self.failed(error, has_key, cx).into_any_element(),
            LookupState::Found(profile) => self.profile(profile, state, cx).into_any_element(),
        };
        div()
            .flex()
            .flex_col()
            .gap(theme::SPACE_4)
            .child(self.search_card(state, has_key, cx))
            .when(!self.recent.is_empty(), |page| {
                page.child(self.recent_searches(state, cx))
            })
            .child(body)
    }
}

// ---------------------------------------------------------------- cards

/// Ranked entries, solo queue first.
fn ranked_card(entries: &[LeagueEntryDto]) -> Div {
    let mut entries: Vec<&LeagueEntryDto> = entries.iter().collect();
    entries.sort_by_key(|e| queue_order(&e.queue_type));
    card()
        .child(section_header("Ranked"))
        .when(entries.is_empty(), |card| {
            card.child(empty_state("No ranked games this split."))
        })
        .children(entries.into_iter().map(ranked_row))
}

fn ranked_row(entry: &LeagueEntryDto) -> Div {
    let tier = entry.tier.clone().unwrap_or_default();
    let colors = theme::rank_colors(&tier);
    let apex = matches!(tier.as_str(), "MASTER" | "GRANDMASTER" | "CHALLENGER");
    let rank = RankView {
        tier: tier.clone(),
        division: if apex {
            String::new()
        } else {
            entry.rank.clone().unwrap_or_default()
        },
        league_points: i64::from(entry.league_points),
        wins: i64::from(entry.wins),
        losses: i64::from(entry.losses),
    };
    let games = entry.wins + entry.losses;
    let win_rate = if games > 0 {
        f64::from(entry.wins) / f64::from(games) * 100.0
    } else {
        0.0
    };
    let progress = if apex {
        1.0
    } else {
        (entry.league_points.clamp(0, 100) as f32) / 100.0
    };
    div()
        .flex()
        .items_center()
        .gap(theme::SPACE_3)
        .child(
            div()
                .size(px(44.))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .rounded(theme::RADIUS_SMALL)
                .bg(theme::alpha(colors.fill, 0.2))
                .border_1()
                .border_color(colors.fill)
                .text_size(theme::SECTION)
                .font_weight(theme::BOLD)
                .text_color(colors.text)
                .child(tier.chars().next().map(String::from).unwrap_or_default()),
        )
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .flex()
                .flex_col()
                .gap(px(4.))
                .child(
                    div()
                        .text_size(theme::CAPTION)
                        .text_color(theme::TEXT_LABEL)
                        .child(queue_label(&entry.queue_type)),
                )
                .child(rank_label(Some(&rank)))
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
                        .child(
                            div()
                                .text_color(if win_rate >= 50.0 {
                                    theme::WIN
                                } else {
                                    theme::LOSS
                                })
                                .child(format!("{win_rate:.1}% WR")),
                        )
                        .child(
                            div()
                                .text_color(theme::TEXT_SECONDARY)
                                .child(format!("{}W - {}L", entry.wins, entry.losses)),
                        ),
                ),
        )
}

/// Top champion masteries. A row opens that champion's build page.
fn masteries_card(
    masteries: &[ChampionMasteryDto],
    state: &AppState,
    cx: &Context<SearchPage>,
) -> Div {
    card()
        .child(section_header("Top champions"))
        .when(masteries.is_empty(), |card| {
            card.child(empty_state("No champion mastery yet."))
        })
        .children(
            masteries
                .iter()
                .take(MAX_MASTERIES)
                .enumerate()
                .map(|(i, m)| {
                    let name = state
                        .champion_name(m.champion_id)
                        .unwrap_or("Unknown")
                        .to_owned();
                    let champion_id = m.champion_id;
                    div()
                        .id(("search-mastery", i))
                        .flex()
                        .items_center()
                        .gap(theme::SPACE_3)
                        .px(theme::SPACE_2)
                        .py(px(4.))
                        .rounded(theme::RADIUS_SMALL)
                        .cursor_pointer()
                        .hover(|s| s.bg(theme::HOVER))
                        .on_click(cx.listener(move |page, _, _, cx| {
                            page.state
                                .update(cx, |state, cx| state.open_champion(champion_id, None, cx));
                        }))
                        .child(champion_icon(
                            state.champion_image(m.champion_id),
                            &name,
                            px(32.),
                        ))
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.))
                                .flex()
                                .flex_col()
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
                                        .text_color(theme::TEXT_SECONDARY)
                                        .child(format!("Mastery {}", m.champion_level)),
                                ),
                        )
                        .child(
                            div()
                                .text_size(theme::META)
                                .text_color(theme::TEXT_SECONDARY)
                                .child(format!("{} pts", thousands(m.champion_points))),
                        )
                }),
        )
}

/// The last matches, with a W-L and KDA summary in the header.
fn matches_section(profile: &SummonerProfile, state: &AppState) -> Div {
    let summaries: Vec<MatchSummary> = profile
        .matches
        .iter()
        .filter_map(|m| MatchSummary::from_match_v5(m, &profile.account.puuid))
        .collect();
    let wins = summaries
        .iter()
        .filter(|m| m.outcome == match_row::Outcome::Win)
        .count();
    let losses = summaries
        .iter()
        .filter(|m| m.outcome == match_row::Outcome::Loss)
        .count();
    let (k, d, a) = summaries.iter().fold((0, 0, 0), |(k, d, a), m| {
        (k + m.kills, d + m.deaths, a + m.assists)
    });
    let kda = (d > 0).then(|| (k + a) as f64 / d as f64);

    let header = section_header("Recent matches").when(!summaries.is_empty(), |header| {
        header.child(
            div()
                .flex()
                .items_center()
                .gap(theme::SPACE_3)
                .text_size(theme::META)
                .child(
                    div()
                        .text_color(theme::TEXT_SECONDARY)
                        .child(format!("{wins}W - {losses}L")),
                )
                .child(
                    div()
                        .font_weight(theme::SEMIBOLD)
                        .text_color(kda_color(kda))
                        .child(format!("{} KDA", kda_text(kda))),
                ),
        )
    });

    div()
        .flex()
        .flex_col()
        .gap(theme::SPACE_2)
        .child(header)
        .when(summaries.is_empty(), |list| {
            list.child(card().child(empty_state("No recent matches found.")))
        })
        .children(
            summaries
                .iter()
                .enumerate()
                .map(|(i, m)| match_row(("search-match", i), m, state)),
        )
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
        "RANKED_SOLO_5x5" => "Ranked Solo/Duo".to_owned(),
        "RANKED_FLEX_SR" => "Ranked Flex".to_owned(),
        "RANKED_FLEX_TT" => "Ranked Flex 3v3".to_owned(),
        other => other.to_owned(),
    }
}

/// The region name players use for a platform (as in the League client).
fn platform_short(platform: Platform) -> &'static str {
    match platform {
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
    }
}

/// Full region name of a platform.
fn platform_name(platform: Platform) -> &'static str {
    match platform {
        Platform::Na1 => "North America",
        Platform::Euw1 => "Europe West",
        Platform::Eun1 => "Europe Nordic & East",
        Platform::Kr => "Korea",
        Platform::Jp1 => "Japan",
        Platform::Br1 => "Brazil",
        Platform::La1 => "Latin America North",
        Platform::La2 => "Latin America South",
        Platform::Oc1 => "Oceania",
        Platform::Tr1 => "Turkey",
        Platform::Ru => "Russia",
        Platform::Ph2 => "Philippines",
        Platform::Sg2 => "Southeast Asia",
        Platform::Th2 => "Thailand",
        Platform::Tw2 => "Taiwan",
        Platform::Vn2 => "Vietnam",
        Platform::Me1 => "Middle East",
    }
}

/// `1234567` as "1,234,567".
fn thousands(n: i64) -> String {
    let digits = n.unsigned_abs().to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3 + 1);
    if n < 0 {
        out.push('-');
    }
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn key_errors_and_numbers() {
        assert!(is_api_key_error(
            "Add a Riot API key in settings to use this feature."
        ));
        assert!(is_api_key_error(
            "Riot API refused the key for x (403). ..."
        ));
        assert!(!is_api_key_error("No player named A#B was found."));
        assert_eq!(thousands(1_234_567), "1,234,567");
        assert_eq!(thousands(999), "999");
        assert_eq!(thousands(-1000), "-1,000");
    }
}
