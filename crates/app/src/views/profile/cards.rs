//! The left column cards of the profile overview.

use gpui::{
    Context, Div, Entity, Rgba, div, linear_color_stop, linear_gradient, prelude::*, px, relative,
};
use rl_engine::match_analysis::{Totals, champion_totals, recently_played_with, totals};
use rl_engine::profile::{MatchView, ProfileView, QueueRank, queue};

use crate::assets::icons;
use crate::components::{
    champion_icon, divider, icon, progress_bar, rank_crest, rank_emblem, role_icon, tabular,
    truncate_chars,
};
use crate::game_art;
use crate::sized_image::sized_img;
use crate::state::AppState;
use crate::theme;
use crate::views::match_row::kda_text;
use crate::views::profile::{ProfilePage, lp};
use crate::views::{Page, ProfileTab};

/// Rows shown before "Show More".
const COLLAPSED_ROWS: usize = 4;

/// A left column card: surface fill, 1px border, 16px radius.
pub fn left_card() -> Div {
    div()
        .flex()
        .flex_col()
        .bg(theme::SURFACE)
        .border_1()
        .border_color(theme::CARD_BORDER)
        .rounded(theme::RADIUS_CARD)
        .overflow_hidden()
}

/// Card title, 14px semibold.
pub fn card_title(text: impl Into<gpui::SharedString>) -> Div {
    div()
        .text_size(theme::TAB)
        .font_weight(theme::SEMIBOLD)
        .text_color(theme::TEXT)
        .child(text.into())
}

/// "Gold 3", "Master", "Unranked".
pub fn rank_name(rank: &QueueRank) -> String {
    if !rank.is_ranked() {
        return "Unranked".to_owned();
    }
    let tier = title_case(&rank.tier);
    let division = match rank.division.as_str() {
        "I" => "1",
        "II" => "2",
        "III" => "3",
        "IV" => "4",
        _ => "",
    };
    if division.is_empty() {
        tier
    } else {
        format!("{tier} {division}")
    }
}

/// "GOLD" to "Gold".
pub fn title_case(s: &str) -> String {
    let lower = s.to_ascii_lowercase();
    let mut chars = lower.chars();
    match chars.next() {
        Some(c) => c.to_ascii_uppercase().to_string() + chars.as_str(),
        None => String::new(),
    }
}

fn small(text: String, color: Rgba) -> Div {
    tabular(div().text_size(theme::META).text_color(color).child(text))
}

// ---------------------------------------------------------------- ranked solo

/// Ranked Solo: emblem, tier, LP bar, win rate and record; then the LP
/// History sparkline with a link to the LP History tab.
pub fn ranked_solo(profile: &ProfileView, entity: &Entity<AppState>) -> Div {
    let rank = profile.rank("RANKED_SOLO_5x5").cloned().unwrap_or_default();
    let colors = theme::rank_colors(&rank.tier);
    let games = rank.wins + rank.losses;
    let wr = if games > 0 {
        rank.wins as f64 / games as f64
    } else {
        0.0
    };
    let standing = div()
        .flex()
        .items_center()
        .gap(px(14.))
        .child(div().pl(px(4.)).child(rank_emblem(&rank.tier, px(52.))))
        .child(
            div()
                .flex_1()
                .flex()
                .flex_col()
                .gap(px(6.))
                .child(
                    div()
                        .flex()
                        .justify_between()
                        .child(
                            div()
                                .text_size(theme::BODY)
                                .line_height(px(21.))
                                .font_weight(theme::SEMIBOLD)
                                .text_color(if rank.is_ranked() {
                                    colors.text
                                } else {
                                    theme::TEXT_LABEL
                                })
                                .child(rank_name(&rank)),
                        )
                        .when(rank.is_ranked(), |d| {
                            d.child(small(
                                format!("{} LP", rank.league_points),
                                theme::TEXT_LABEL,
                            ))
                        }),
                )
                .child(progress_bar(
                    if rank.is_ranked() {
                        (rank.league_points as f32 / 100.).clamp(0., 1.)
                    } else {
                        0.
                    },
                    colors.text,
                    px(8.),
                ))
                .child(
                    div()
                        .flex()
                        .justify_between()
                        .child(small(
                            if games > 0 {
                                format!("{:.1}% WR", wr * 100.)
                            } else {
                                "No games".to_owned()
                            },
                            theme::TEXT_HINT,
                        ))
                        .child(small(
                            format!("{}W - {}L", rank.wins, rank.losses),
                            theme::TEXT_HINT,
                        )),
                ),
        );
    let entity = entity.clone();
    left_card()
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(6.))
                .px(px(20.))
                .pt(px(20.))
                .pb(px(16.))
                .child(
                    card_title("Ranked Solo")
                        .text_size(theme::HEADING)
                        .line_height(px(20.)),
                )
                .child(if profile.lookup_errors.ranks.is_some() {
                    div()
                        .text_size(theme::META)
                        .text_color(theme::LOSS)
                        .child("Rank unavailable")
                } else {
                    standing
                }),
        )
        .child(divider().bg(theme::SHADE6))
        .child(
            div()
                .flex()
                .flex_col()
                .px(px(24.))
                .pt(px(16.))
                .pb(px(5.))
                .gap(px(10.))
                .child(
                    div()
                        .text_size(theme::BODY)
                        .font_weight(theme::SEMIBOLD)
                        .text_color(theme::TEXT)
                        .child("LP History"),
                )
                .child(div().h(px(46.)).child(lp::sparkline(&profile.lp_history)))
                .child(
                    div()
                        .id("profile-full-history")
                        .flex()
                        .justify_center()
                        .pt(px(16.))
                        .text_size(theme::MICRO)
                        .font_weight(theme::SEMIBOLD)
                        .text_color(theme::TEXT_LABEL)
                        .cursor_pointer()
                        .hover(|s| s.text_color(theme::TEXT))
                        .on_click(move |_, _, cx| {
                            entity.update(cx, |s, cx| {
                                s.navigate(Page::Profile(ProfileTab::LpHistory), cx)
                            })
                        })
                        .child("VIEW FULL HISTORY"),
                ),
        )
}

// ---------------------------------------------------------------- queues

/// Other queues: Ranked Flex standing and the record in the recent games
/// of ARAM Mayhem, ARAM and Arena.
pub fn queues(profile: &ProfileView) -> Div {
    let record = |ids: &[i64]| {
        if super::matches_unavailable(profile) {
            return "Unavailable".to_owned();
        }
        let t = totals(
            profile.matches.iter().filter(|m| ids.contains(&m.queue_id)),
            &profile.puuid,
        );
        format!("{}W - {}L", t.wins, t.losses)
    };
    let flex = profile.rank("RANKED_FLEX_SR").cloned().unwrap_or_default();
    let flex_text = if profile.lookup_errors.ranks.is_some() {
        "Unavailable".to_owned()
    } else if flex.is_ranked() {
        format!("{} {} LP", rank_name(&flex), flex.league_points)
    } else {
        "Unranked".to_owned()
    };
    // Riot's game mode icon of each queue, Riftlight's glyph until it is
    // downloaded.
    let rows = [
        (
            icons::LAYERS,
            Some(game_art::MODE_ARAM),
            "ARAM Mayhem",
            record(&[queue::ARAM_MAYHEM]),
        ),
        // The rank emblem instead of a mode icon.
        (icons::RANK_CREST, None, "Ranked Flex", flex_text),
        (
            icons::GAME_LEAGUE,
            Some(game_art::MODE_ARAM),
            "ARAM",
            record(&[queue::ARAM]),
        ),
        (
            icons::SWORDS,
            Some(game_art::MODE_ARENA),
            "Arena",
            record(&[queue::ARENA, queue::ARENA_3V3]),
        ),
    ];
    left_card().children(
        rows.into_iter()
            .enumerate()
            .map(|(i, (glyph, art, name, value))| {
                let ranked = art.is_none();
                let mode = match art.map(game_art::file) {
                    Some(Some(path)) => {
                        sized_img(path).size(px(22.)).flex_none().into_any_element()
                    }
                    Some(None) => icon(glyph, px(22.), theme::TEXT_HINT).into_any_element(),
                    None => rank_crest(&flex.tier, px(22.), theme::rank_colors(&flex.tier).fill),
                };
                div()
                    .h(px(49.))
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .px(px(20.))
                    .when(i > 0, |d| d.border_t_1().border_color(theme::SHADE6))
                    .child(mode)
                    .child(
                        div()
                            .flex_1()
                            .text_size(theme::LABEL)
                            .text_color(theme::TEXT_LABEL)
                            .child(name),
                    )
                    .child(tabular(
                        div()
                            .text_size(theme::LABEL)
                            .font_weight(if ranked {
                                theme::SEMIBOLD
                            } else {
                                theme::MEDIUM
                            })
                            .text_color(if ranked && flex.is_ranked() {
                                theme::rank_colors(&flex.tier).text
                            } else {
                                theme::TEXT_HINT
                            })
                            .child(value),
                    ))
            }),
    )
}

// ---------------------------------------------------------------- lists

/// A 40px champion portrait with the position it is played in, if known,
/// in the bottom right corner.
fn role_portrait(t: &Totals, name: &str, state: &AppState) -> gpui::AnyElement {
    div()
        .relative()
        .flex_none()
        .size(px(40.))
        .child(champion_icon(
            state.champion_image(t.champion_id),
            name,
            px(40.),
        ))
        .when_some(t.role(), |d, role| {
            d.child(
                div()
                    .absolute()
                    .right(px(-1.))
                    .bottom(px(-1.))
                    .size(px(17.))
                    .rounded_tl(px(5.))
                    .bg(theme::SURFACE)
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(role_icon(Some(role), px(11.), theme::TEXT)),
            )
        })
        .into_any_element()
}

/// A 50px list row: picture, name and detail, then win rate and record.
/// `decimals` is the number of decimals of the win rate.
fn list_row(
    picture: gpui::AnyElement,
    name: String,
    detail: Div,
    wr: f64,
    decimals: usize,
    record: String,
) -> Div {
    div()
        .h(px(50.))
        .flex()
        .items_center()
        .gap(px(12.))
        .child(picture)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .line_height(px(17.))
                .child(
                    div()
                        .text_size(theme::LABEL)
                        .font_weight(theme::SEMIBOLD)
                        .text_color(theme::TEXT)
                        .whitespace_nowrap()
                        .overflow_hidden()
                        .child(name),
                )
                .child(detail),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .items_end()
                .line_height(px(17.))
                .child(tabular(
                    div()
                        .text_size(theme::META)
                        .font_weight(theme::SEMIBOLD)
                        .text_color(theme::win_rate_color(wr))
                        .child(format!("{:.decimals$}% WR", wr * 100.)),
                ))
                .child(small(record, theme::TEXT_HINT)),
        )
}

/// "Show More" / "Show Less" footer with a caret.
fn show_more(id: &'static str, open: bool) -> gpui::Stateful<Div> {
    div()
        .id(id)
        .h(px(40.))
        .flex()
        .items_center()
        .justify_between()
        .px(px(20.))
        .border_t_1()
        .border_color(theme::SHADE6)
        .cursor_pointer()
        .hover(|s| s.bg(theme::SHADE6))
        .child(
            div()
                .text_size(theme::META)
                .text_color(theme::TEXT_HINT)
                .child(if open { "Show Less" } else { "Show More" }),
        )
        .child(icon(
            icons::CARET_DOWN,
            px(16.),
            theme::alpha(theme::SHADE2, 0.85),
        ))
}

/// Champion Performance: per champion win rate, KDA and record.
pub fn champion_performance(
    page: &ProfilePage,
    profile: &ProfileView,
    state: &AppState,
    entity: &Entity<AppState>,
    cx: &Context<ProfilePage>,
) -> Div {
    let all = champion_totals(&profile.matches, &profile.puuid);
    let shown = if page.all_champions {
        all.len()
    } else {
        COLLAPSED_ROWS
    };
    let rows = all.iter().take(shown).enumerate().map(|(i, t)| {
        let name = state.champion_name(t.champion_id).unwrap_or("").to_owned();
        let kda = t.kda();
        let champion_id = t.champion_id;
        let entity = entity.clone();
        div()
            .id(("profile-champion", i))
            .cursor_pointer()
            .on_click(move |_, _, cx| {
                entity.update(cx, |s, cx| s.open_champion(champion_id, None, cx))
            })
            .child(list_row(
                role_portrait(t, &name, state),
                name,
                small(format!("{} KDA", kda_text(kda)), theme::kda_color(kda)),
                t.win_rate(),
                1,
                format!("{}W - {}L", t.wins, t.losses),
            ))
    });
    left_card()
        .child(
            div()
                .flex()
                .flex_col()
                .px(px(20.))
                .pt(px(20.))
                .pb(px(8.))
                .child(card_title("Champion Performance").mb(px(2.)))
                .when(all.is_empty(), |d| {
                    d.child(small("No games yet.".to_owned(), theme::TEXT_HINT))
                })
                .children(rows),
        )
        .when(all.len() > COLLAPSED_ROWS, |d| {
            d.child(
                show_more("profile-more-champions", page.all_champions).on_click(cx.listener(
                    |this, _, _, cx| {
                        this.all_champions = !this.all_champions;
                        cx.notify();
                    },
                )),
            )
        })
}

/// Recently Played With: teammates in two or more of the recent games.
/// `None` when there are none.
pub fn played_with(
    page: &ProfilePage,
    profile: &ProfileView,
    state: &AppState,
    entity: &Entity<AppState>,
    cx: &Context<ProfilePage>,
) -> Option<Div> {
    let mates = recently_played_with(&profile.matches, &profile.puuid);
    if mates.is_empty() {
        return None;
    }
    let shown = if page.all_teammates {
        mates.len()
    } else {
        COLLAPSED_ROWS
    };
    let rows = mates.iter().take(shown).enumerate().map(|(i, m)| {
        let games = m.wins + m.losses;
        let riot_id = m.riot_id.clone();
        let entity = entity.clone();
        let picture = if m.profile_icon_id > 0 {
            champion_icon(
                state.profile_icon_image(m.profile_icon_id),
                &m.riot_id,
                px(40.),
            )
        } else {
            let name = state.champion_name(m.champion_id).unwrap_or("");
            champion_icon(state.champion_image(m.champion_id), name, px(40.))
        };
        div()
            .id(("profile-mate", i))
            .cursor_pointer()
            .on_click(move |_, _, cx| {
                entity.update(cx, |s, cx| {
                    s.lookup_summoner(&riot_id, cx);
                    s.open_profile(true, ProfileTab::Overview, cx);
                })
            })
            .child(list_row(
                picture,
                truncate_chars(&m.riot_id, 16),
                small(format!("{games} Games"), theme::TEXT_HINT),
                m.wins as f64 / games.max(1) as f64,
                0,
                format!("{}W - {}L", m.wins, m.losses),
            ))
    });
    Some(
        left_card()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .px(px(20.))
                    .pt(px(20.))
                    .pb(px(8.))
                    .child(card_title("Recently Played With").mb(px(2.)))
                    .children(rows),
            )
            .when(mates.len() > COLLAPSED_ROWS, |d| {
                d.child(
                    show_more("profile-more-mates", page.all_teammates).on_click(cx.listener(
                        |this, _, _, cx| {
                            this.all_teammates = !this.all_teammates;
                            cx.notify();
                        },
                    )),
                )
            }),
    )
}

/// A 4px bar with a gradient fill from `from` to `to`.
fn gradient_bar(fraction: f32, from: Rgba, to: Rgba) -> Div {
    div().h(px(4.)).rounded(px(2.)).bg(theme::BAR_TRACK).child(
        div()
            .h_full()
            .w(relative(fraction.clamp(0., 1.)))
            .rounded(px(2.))
            .bg(linear_gradient(
                90.,
                linear_color_stop(from, 0.),
                linear_color_stop(to, 1.),
            )),
    )
}

/// A champion portrait with `mark` in a circle of the card's color over
/// its bottom right corner.
fn marked_portrait(
    champion_id: i64,
    size: gpui::Pixels,
    circle: gpui::Pixels,
    mark: impl IntoElement,
    state: &AppState,
) -> Div {
    let name = state.champion_name(champion_id).unwrap_or("");
    div()
        .relative()
        .flex_none()
        .size(size)
        .child(champion_icon(state.champion_image(champion_id), name, size))
        .child(
            div()
                .absolute()
                .right(px(-2.))
                .bottom(px(-2.))
                .size(circle)
                .rounded_full()
                .bg(theme::SURFACE)
                .flex()
                .items_center()
                .justify_center()
                .child(mark),
        )
}

/// ARAM Mayhem (Recent 10): win rate bar and the champions played. "Show
/// more" lists the record per champion over all loaded Mayhem games.
pub fn aram_mayhem(
    page: &ProfilePage,
    profile: &ProfileView,
    state: &AppState,
    cx: &Context<ProfilePage>,
) -> Option<Div> {
    let games: Vec<&MatchView> = profile
        .matches
        .iter()
        .filter(|m| m.queue_id == queue::ARAM_MAYHEM && !m.is_remake())
        .take(10)
        .collect();
    if games.is_empty() {
        return None;
    }
    let t: Totals = totals(games.iter().copied(), &profile.puuid);
    let wr = t.win_rate();
    let champions = if page.all_mayhem {
        champion_totals(
            profile
                .matches
                .iter()
                .filter(|m| m.queue_id == queue::ARAM_MAYHEM),
            &profile.puuid,
        )
    } else {
        Vec::new()
    };
    let rows = champions.iter().map(|t| {
        let name = state.champion_name(t.champion_id).unwrap_or("").to_owned();
        let kda = t.kda();
        list_row(
            role_portrait(t, &name, state),
            name,
            small(format!("{} KDA", kda_text(kda)), theme::kda_color(kda)),
            t.win_rate(),
            1,
            format!("{}W - {}L", t.wins, t.losses),
        )
    });
    let toggle = show_more("profile-more-mayhem", page.all_mayhem).on_click(cx.listener(
        |this, _, _, cx| {
            this.all_mayhem = !this.all_mayhem;
            cx.notify();
        },
    ));
    let list = page
        .all_mayhem
        .then(|| div().px(px(20.)).pb(px(8.)).children(rows));
    Some(
        left_card()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .px(px(20.))
                    .pt(px(20.))
                    .pb(px(12.))
                    .child(card_title(format!("ARAM Mayhem (Recent {})", games.len())))
                    .child(
                        div()
                            .flex()
                            .gap(px(8.))
                            .line_height(px(17.))
                            .child(
                                div()
                                    .text_size(theme::META)
                                    .font_weight(theme::SEMIBOLD)
                                    .text_color(theme::win_rate_color(wr))
                                    .child(format!("{:.1}% WR", wr * 100.)),
                            )
                            .child(small(
                                format!("{}W - {}L", t.wins, t.losses),
                                theme::TEXT_HINT,
                            )),
                    )
                    .child(gradient_bar(
                        wr as f32,
                        theme::RATE_BAR_FROM,
                        theme::RATE_BAR_TO,
                    ))
                    .child(
                        div()
                            .flex()
                            .gap(px(4.))
                            .mt(px(17.))
                            .children(games.iter().filter_map(|g| {
                                let p = g.player(&profile.puuid)?;
                                let result = div().size(px(6.)).rounded_full().bg(if p.win {
                                    theme::ONLINE
                                } else {
                                    theme::RED
                                });
                                Some(marked_portrait(
                                    p.champion_id,
                                    px(23.),
                                    px(10.),
                                    result,
                                    state,
                                ))
                            })),
                    ),
            )
            .children(list)
            .child(toggle),
    )
}

/// Arena God Challenge: how many champions the player has a first place
/// with, and which. `None` when the League client did not report it.
pub fn arena_god(profile: &ProfileView, state: &AppState) -> Option<Div> {
    let god = profile.arena_god.as_ref()?;
    let check = || {
        div()
            .size(px(10.))
            .rounded_full()
            .bg(theme::ONLINE)
            .flex()
            .items_center()
            .justify_center()
            .child(icon(icons::CHECK, px(7.), theme::SURFACE))
    };
    Some(
        left_card().child(
            div()
                .flex()
                .flex_col()
                .px(px(20.))
                .pt(px(20.))
                .pb(px(12.))
                .child(card_title(format!(
                    "Arena God Challenge ({}/{})",
                    god.done, god.goal
                )))
                .child(gradient_bar(
                    god.done as f32 / god.goal.max(1) as f32,
                    theme::CHALLENGE_BAR_FROM,
                    theme::CHALLENGE_BAR_TO,
                ))
                .when(!god.champions.is_empty(), |d| {
                    d.child(
                        div().flex().flex_wrap().gap(px(4.)).mt(px(17.)).children(
                            god.champions
                                .iter()
                                .map(|&id| marked_portrait(id, px(30.), px(16.), check(), state)),
                        ),
                    )
                }),
        ),
    )
}
