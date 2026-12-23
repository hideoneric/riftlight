//! The player profile: the logged-in player (from the League client, or the
//! saved profile of the last one while it is closed) or the last looked-up
//! player (Riot API), with one layout for all.
//!
//! - Header: 64px round profile icon with the level under it, `Name #TAG`,
//!   a copy button on the right. Tabs Overview, Champion Pool, LP History
//!   (routes `Page::Profile(ProfileTab)`).
//! - Overview: a 308px left column (Ranked Solo with an LP sparkline, the
//!   other queues, Champion Performance, Recently Played With, ARAM Mayhem
//!   recent games) and the match list grouped into play sessions, each
//!   with a header (when, W/L, KDA, LP) and its champions.
//! - Champion Pool ([`pool`]): champions grouped by role.
//! - LP History ([`lp`]): the recorded LP over time.
//!
//! States: waiting for the League client (no saved profile yet), loading
//! skeletons, a failed lookup or partial result with Retry, and an empty
//! match list.

pub mod cards;
pub mod lp;
mod pool;

use gpui::{
    AnyElement, ClipboardItem, Context, Div, Entity, IntoElement, Render, Subscription, Window,
    div, prelude::*, px,
};
use rl_engine::match_analysis::{sessions, totals};
use rl_engine::profile::{MatchView, ProfileSource, ProfileView};
use rl_engine::{Command, NotificationLevel};

use crate::assets::icons;
use crate::components::{
    ButtonStyle, avatar, button, card, champion_icon, empty_state, error_state, icon_button,
    micro_text, outlined_text, skeleton, skeleton_rounded, tab_bar, tabular, tooltip,
};
use crate::state::{AppState, LookupState};
use crate::theme;
use crate::views::match_row::{dot, kda_text, lp_color, lp_text, match_card, time_ago_title};
use crate::views::{Page, ProfileTab, SettingsTab};

/// Width of the left column.
pub const LEFT_COLUMN: gpui::Pixels = px(308.);
/// Gap between the columns and between left column cards.
pub const COLUMN_GAP: gpui::Pixels = px(15.);

/// The profile page.
pub struct ProfilePage {
    state: Entity<AppState>,
    _observe: Subscription,
    /// Champion Performance shows every champion.
    pub(crate) all_champions: bool,
    /// Recently Played With shows everyone.
    pub(crate) all_teammates: bool,
    /// ARAM Mayhem lists the record per champion.
    pub(crate) all_mayhem: bool,
    /// Champion Pool queue filter (`None` for all queues).
    pub(crate) pool_queue: Option<i64>,
    /// The Champion Pool queue menu is open.
    pub(crate) pool_menu: bool,
    /// LP History shows ranked flex instead of solo.
    pub(crate) lp_flex: bool,
    /// The LP History queue menu is open.
    pub(crate) lp_menu: bool,
}

impl ProfilePage {
    /// Creates the page. Called once by `Pages::new`.
    pub fn new(state: Entity<AppState>, cx: &mut Context<Self>) -> Self {
        let _observe = cx.observe(&state, |_, _, cx| cx.notify());
        Self {
            state,
            _observe,
            all_champions: false,
            all_teammates: false,
            all_mayhem: crate::demo::profile::has_state("mayhem-list"),
            pool_queue: None,
            pool_menu: crate::demo::profile::has_state("pool-menu"),
            lp_flex: false,
            lp_menu: crate::demo::profile::has_state("lp-menu"),
        }
    }
}

impl Render for ProfilePage {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let entity = self.state.clone();
        let state = self.state.read(cx);
        let tab = state
            .route(|p| match p {
                Page::Profile(tab) => Some(tab),
                _ => None,
            })
            .unwrap_or(ProfileTab::Overview);

        let profile = match (state.profile_looked_up, &state.lookup) {
            (true, LookupState::Found(profile)) => profile.as_ref(),
            (
                true,
                LookupState::Loading {
                    stale: Some(profile),
                    ..
                },
            ) => profile.as_ref(),
            (true, LookupState::Loading { .. }) => return loading_view(Some(&state.last_lookup)),
            (true, LookupState::Failed(error)) => return lookup_failed(error, &entity),
            (true, LookupState::Idle) => {
                return div().child(card().child(empty_state(
                    "Search for a player by Riot ID (Name#TAG) with the search box above.",
                )));
            }
            (false, _) => match state.profile.as_deref() {
                Some(profile) => profile,
                None if state.connected() => return loading_view(None),
                None => return waiting_view(&entity),
            },
        };

        let warning = lookup_warning(profile).map(|message| lookup_failed(&message, &entity));
        let content = match tab {
            ProfileTab::Overview => self.overview(profile, state, &entity, warning, cx),
            ProfileTab::ChampionPool | ProfileTab::LpHistory => div()
                .flex()
                .flex_col()
                .gap(px(20.))
                .children(warning)
                .child(if tab == ProfileTab::ChampionPool {
                    pool::pool_tab(self, profile, state, &entity, cx)
                } else {
                    lp::lp_tab(self, profile, state, cx)
                }),
        };
        let index = match tab {
            ProfileTab::Overview => 0,
            ProfileTab::ChampionPool => 1,
            ProfileTab::LpHistory => 2,
        };
        let tabs_state = entity.clone();
        div()
            .flex()
            .flex_col()
            .mt(crate::demo::profile::scroll_margin())
            .child(header(profile, state, &entity))
            .child(
                tab_bar(
                    "profile-tab",
                    ["Overview", "Champion Pool", "LP History"],
                    index,
                    move |i, _, cx| {
                        let tab = [
                            ProfileTab::Overview,
                            ProfileTab::ChampionPool,
                            ProfileTab::LpHistory,
                        ][i];
                        tabs_state.update(cx, |s, cx| s.navigate(Page::Profile(tab), cx));
                    },
                )
                .mt(px(21.)),
            )
            .child(content.mt(px(20.)))
    }
}

impl ProfilePage {
    fn overview(
        &self,
        profile: &ProfileView,
        state: &AppState,
        entity: &Entity<AppState>,
        warning: Option<Div>,
        cx: &Context<Self>,
    ) -> Div {
        let left = div()
            .flex()
            .flex_col()
            .flex_none()
            .w(LEFT_COLUMN)
            .gap(COLUMN_GAP)
            .child(cards::ranked_solo(profile, entity))
            .child(cards::queues(profile))
            .when(!matches_unavailable(profile), |d| {
                d.child(cards::champion_performance(
                    self, profile, state, entity, cx,
                ))
            })
            .children(cards::played_with(self, profile, state, entity, cx))
            .children(cards::aram_mayhem(self, profile, state, cx))
            .children(cards::arena_god(profile, state));
        let right = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .gap(px(20.))
            .children(warning)
            .children(match_sessions(profile, state, entity));
        div()
            .flex()
            .items_start()
            .gap(COLUMN_GAP)
            .child(left)
            .child(right)
    }
}

// ---------------------------------------------------------------- header

fn header(profile: &ProfileView, state: &AppState, entity: &Entity<AppState>) -> Div {
    let name = profile.game_name.clone();
    let copy_text = profile.riot_id();
    let entity = entity.clone();
    let portrait = div()
        .relative()
        .flex_none()
        .size(px(68.))
        // The ring is its own element: gpui paints a border over the
        // children, which would cut through the level.
        .child(
            div()
                .size_full()
                .p(px(2.))
                .rounded_full()
                .border_2()
                .border_color(theme::SHADE5)
                .bg(theme::SHADE10)
                .child(avatar(
                    state.profile_icon_image(profile.profile_icon_id),
                    &name,
                    px(60.),
                )),
        )
        .child(
            div()
                .absolute()
                .bottom(px(-5.))
                .left_0()
                .right_0()
                .flex()
                .justify_center()
                .child(
                    tabular(div())
                        .h(px(18.))
                        .px(px(8.))
                        .flex()
                        .items_center()
                        .rounded(px(7.))
                        .bg(theme::SHADE9)
                        .text_size(theme::META)
                        .font_weight(theme::BOLD)
                        .text_color(theme::TEXT)
                        .child(profile.level.to_string()),
                ),
        );
    let copy = icon_button("profile-copy-id", icons::LINK, px(32.))
        .rounded(px(8.))
        .bg(theme::TITLE_FIELD)
        .tooltip(tooltip("Copy Riot ID"))
        .on_click(move |_, _, cx| {
            cx.write_to_clipboard(ClipboardItem::new_string(copy_text.clone()));
            let message = format!("Copied {copy_text}");
            entity.update(cx, |s, cx| {
                s.notify_user(NotificationLevel::Info, message, cx)
            });
        });
    let tag = if profile.tag_line.is_empty() {
        String::new()
    } else {
        format!(" #{}", profile.tag_line)
    };
    div()
        .flex()
        .items_center()
        .gap(px(12.))
        .child(portrait)
        .child(
            div()
                .flex_1()
                .flex()
                .items_baseline()
                .text_size(px(22.))
                .font_weight(theme::BOLD)
                .child(div().text_color(theme::TEXT).child(name))
                .child(div().text_color(theme::TEXT_HINT).child(tag)),
        )
        .child(copy)
}

// ---------------------------------------------------------------- sessions

/// The match list: one block per play session, newest first.
fn match_sessions(
    profile: &ProfileView,
    state: &AppState,
    entity: &Entity<AppState>,
) -> Vec<AnyElement> {
    if matches_unavailable(profile) {
        return Vec::new();
    }
    if profile.matches.is_empty() {
        let text = match profile.source {
            ProfileSource::Client => "No recent games. Play a game and it shows up here.",
            ProfileSource::RiotApi => "No recent games found for this player.",
        };
        return vec![card().child(empty_state(text)).into_any_element()];
    }
    sessions(&profile.matches)
        .into_iter()
        .enumerate()
        .map(|(s, indexes)| {
            let games: Vec<&MatchView> = indexes.iter().map(|&i| &profile.matches[i]).collect();
            div()
                .relative()
                .flex()
                .flex_col()
                .gap(px(10.))
                // The bracket: from the middle of the header down the left
                // side, curving in under the last card.
                .child(
                    div()
                        .absolute()
                        .left_0()
                        .top(px(15.))
                        .bottom(px(-8.))
                        .w(px(8.))
                        .border_l_1()
                        .border_t_1()
                        .border_b_1()
                        .border_color(theme::SHADE6)
                        .rounded_l(px(8.)),
                )
                .child(session_header(&games, &profile.puuid, state))
                .child(div().flex().flex_col().gap(px(9.)).pl(px(13.)).children(
                    indexes.iter().map(|&i| {
                        match_card(
                            ("profile-match", s * 1000 + i),
                            &profile.matches[i],
                            &profile.puuid,
                            state,
                            entity,
                        )
                    }),
                ))
                .into_any_element()
        })
        .collect()
}

/// "10 Hours Ago  5W 0L (100%) • 3.7 KDA • +133 LP" and the champions of
/// the session with their records.
fn session_header(games: &[&MatchView], puuid: &str, state: &AppState) -> Div {
    let t = totals(games.iter().copied(), puuid);
    let when = games
        .first()
        .map_or(String::new(), |g| time_ago_title(g.ended_ms()));
    let wr = t.win_rate();
    let wr_color = theme::win_rate_color(wr);
    let meta = |text: String, color| div().text_size(theme::META).text_color(color).child(text);

    let mut champions: Vec<(i64, i64, i64)> = Vec::new();
    for g in games.iter().filter(|g| !g.is_remake()) {
        if let Some(p) = g.player(puuid) {
            match champions.iter_mut().find(|c| c.0 == p.champion_id) {
                Some(c) => {
                    if p.win {
                        c.1 += 1
                    } else {
                        c.2 += 1
                    }
                }
                None => champions.push((p.champion_id, i64::from(p.win), i64::from(!p.win))),
            }
        }
    }
    div()
        .flex()
        .items_center()
        .gap(px(10.))
        .pl(px(21.))
        .child(
            div()
                .text_size(theme::TAB)
                .font_weight(theme::SEMIBOLD)
                .text_color(theme::TEXT)
                .child(when),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .child(
                    div()
                        .flex()
                        .gap(px(3.))
                        .child(meta(
                            format!("{}W {}L", t.wins, t.losses),
                            theme::TEXT_LABEL,
                        ))
                        .when(t.games() > 0, |d| {
                            d.child(
                                div()
                                    .text_size(theme::META)
                                    .font_weight(theme::SEMIBOLD)
                                    .text_color(wr_color)
                                    .child(format!("({:.0}%)", wr * 100.)),
                            )
                        }),
                )
                .child(dot())
                .child(meta(
                    format!("{} KDA", kda_text(t.kda())),
                    theme::TEXT_LABEL,
                ))
                .when(t.has_lp, |d| {
                    d.child(dot()).child(
                        div()
                            .text_size(theme::META)
                            .font_weight(theme::SEMIBOLD)
                            .text_color(lp_color(t.lp))
                            .child(lp_text(t.lp)),
                    )
                }),
        )
        .child(div().flex_1())
        .child(
            div()
                .flex()
                .gap(px(7.))
                .children(champions.into_iter().take(6).map(|(champion_id, w, l)| {
                    let name = state.champion_name(champion_id).unwrap_or("");

                    div()
                        .flex()
                        .flex_col()
                        .items_center()
                        .child(champion_icon(
                            state.champion_image(champion_id),
                            name,
                            px(29.),
                        ))
                        .child(
                            outlined_text(format!("{w}W {l}L"))
                                .mt(px(-8.))
                                .mx(px(-4.))
                                .text_size(theme::MICRO)
                                .line_height(px(12.))
                                .font_weight(theme::BOLD),
                        )
                })),
        )
}

// ---------------------------------------------------------------- states

fn waiting_view(entity: &Entity<AppState>) -> Div {
    let commands = entity.clone();
    let settings = entity.clone();
    div().child(
        card()
            .gap(theme::SPACE_4)
            .p(theme::SPACE_6)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(theme::SPACE_3)
                    .child(gpui::img(icons::LOGO).size(px(40.)))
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
                                        "Start League of Legends and log in. Your profile, \
                                         ranks and recent games show up here by themselves. \
                                         To see another player, search for their Riot ID.",
                                    ),
                            ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .gap(theme::SPACE_2)
                    .child(
                        button("profile-refresh", "Check again", ButtonStyle::Primary).on_click(
                            move |_, _, cx| {
                                commands.read(cx).commands.send(Command::Refresh);
                            },
                        ),
                    )
                    .child(
                        button("profile-settings", "Open Settings", ButtonStyle::Ghost).on_click(
                            move |_, _, cx| {
                                settings
                                    .update(cx, |s, cx| s.open_settings(SettingsTab::League, cx))
                            },
                        ),
                    ),
            ),
    )
}

/// Skeletons at the final sizes of header, tabs, left cards and match cards.
fn loading_view(riot_id: Option<&String>) -> Div {
    let left = div()
        .flex()
        .flex_col()
        .flex_none()
        .w(LEFT_COLUMN)
        .gap(COLUMN_GAP)
        .child(skeleton(LEFT_COLUMN, px(265.)))
        .child(skeleton(LEFT_COLUMN, px(196.)))
        .child(skeleton(LEFT_COLUMN, px(300.)));
    let right = div()
        .flex()
        .flex_col()
        .flex_1()
        .gap(px(10.))
        .child(skeleton(px(300.), px(24.)))
        .children((0..4).map(|_| skeleton(px(719.), px(155.))));
    div()
        .flex()
        .flex_col()
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(16.))
                .child(skeleton_rounded(px(64.), px(64.), px(32.)))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(6.))
                        .child(skeleton(px(220.), px(24.)))
                        .when_some(riot_id, |d, id| {
                            d.child(micro_text(format!("Looking up {id}")))
                        }),
                ),
        )
        .child(
            div()
                .mt(px(18.))
                .h(px(40.))
                .border_b_1()
                .border_color(theme::SHADE6),
        )
        .child(
            div()
                .mt(px(20.))
                .flex()
                .items_start()
                .gap(COLUMN_GAP)
                .child(left)
                .child(right),
        )
}

fn matches_unavailable(profile: &ProfileView) -> bool {
    profile.matches.is_empty()
        && (profile.lookup_errors.match_list.is_some() || !profile.lookup_errors.matches.is_empty())
}

fn lookup_warning(profile: &ProfileView) -> Option<String> {
    let errors = &profile.lookup_errors;
    let mut messages = Vec::new();
    if errors.ranks.is_some() {
        messages.push("Could not load ranks.".to_owned());
    }
    if errors.match_list.is_some() {
        messages.push("Could not load the recent match list.".to_owned());
    } else if !errors.matches.is_empty() {
        let missing = errors.matches.len();
        let total = profile.matches.len() + missing;
        messages.push(if total == 1 {
            "Could not load the most recent match.".to_owned()
        } else {
            format!("Could not load {missing} of {total} recent matches.")
        });
    }
    (!messages.is_empty()).then(|| messages.join(" "))
}

fn lookup_failed(error: &str, entity: &Entity<AppState>) -> Div {
    let retry = entity.clone();
    let settings = entity.clone();
    let key_problem = error.to_ascii_lowercase().contains("api key");
    div().child(
        card()
            .child(error_state(
                "profile-retry",
                error.to_owned(),
                move |_, _, cx| {
                    retry.update(cx, |s, cx| {
                        let riot_id = s.last_lookup.clone();
                        s.lookup_summoner(&riot_id, cx);
                    })
                },
            ))
            .when(key_problem, |d| {
                d.child(div().flex().justify_center().child(
                    button("profile-key", "Add an API key", ButtonStyle::Primary).on_click(
                        move |_, _, cx| {
                            settings.update(cx, |s, cx| s.open_settings(SettingsTab::League, cx))
                        },
                    ),
                ))
            }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partial_lookup_warns_without_hiding_successful_matches() {
        let mut profile = crate::demo::profile::searched_profile("Player#TAG");
        assert!(lookup_warning(&profile).is_none());
        profile.lookup_errors.ranks = Some("failed".into());
        profile
            .lookup_errors
            .matches
            .push(("EUW1_1".into(), "failed".into()));
        assert_eq!(
            lookup_warning(&profile).unwrap(),
            "Could not load ranks. Could not load 1 of 11 recent matches."
        );
        assert!(!matches_unavailable(&profile));
        profile.matches.clear();
        assert!(matches_unavailable(&profile));
        assert_eq!(
            lookup_warning(&profile).unwrap(),
            "Could not load ranks. Could not load the most recent match."
        );
        profile.lookup_errors.matches.clear();
        profile.lookup_errors.match_list = Some("failed".into());
        assert!(matches_unavailable(&profile));
        assert_eq!(
            lookup_warning(&profile).unwrap(),
            "Could not load ranks. Could not load the recent match list."
        );
        profile.lookup_errors = Default::default();
        assert!(!matches_unavailable(&profile));
        assert!(lookup_warning(&profile).is_none());
    }
}
