//! The Suggestions tab: the bans or picks tier list and synergy lists on
//! the left, favorites and the suggestion grid on the right, and the
//! suggestion weights popover.

use std::collections::HashSet;

use gpui::{
    AnchoredPositionMode, AnyElement, Context, Corner, Div, FontWeight, HighlightStyle,
    IntoElement, MouseButton, Rgba, SharedString, Stateful, StyledText, anchored, div, point,
    prelude::*, px, relative,
};
use rl_engine::champ_select::{
    Candidate, SuggestionContext, TurnKind, WeightKind, WeightPreset, ban_score, pick_score,
    rank_candidates,
};
use rl_engine::stats::TierEntry;
use rl_engine::{ChampSelectView, Command};

use super::{
    CARD_RADIUS, ChampSelectPage, Hover, LEFT_WIDTH, LIST_BG, Menu, champion_tint, champions,
    float, name_of, popup, tier_shield, title_block,
};
use crate::assets::icons;
use crate::components::{
    champion_icon, empty_state, icon, role_icon, skeleton, tabular, truncate_chars,
};
use crate::format::{format_count, format_percent};
use crate::state::{AppState, TierList};
use crate::theme;
use crate::views::stats_common::tier_shield_on_icon;

/// Height of a tier list row.
const ROW_HEIGHT: gpui::Pixels = px(48.);
/// Rows of the tier list before "Show More".
const ROWS: usize = 5;
/// Rows of a synergy list before "Show More".
const SYNERGY_ROWS: usize = 3;
/// Favorite champions shown.
const FAVORITES: usize = 6;
/// Suggestion cards (two rows of three).
const CARDS: usize = 6;
/// Mastery floors of the comfort part, percent of the top champion.
pub(super) const MASTERY_FLOORS: [u32; 6] = [0, 10, 25, 50, 75, 90];

/// True while the local player's next action is a ban.
pub(super) fn ban_turn(view: &ChampSelectView) -> bool {
    view.my_action.is_some_and(|a| a.kind == TurnKind::Ban)
}

/// Bans and locked picks: champions nobody can pick any more.
pub(super) fn unavailable(view: &ChampSelectView) -> HashSet<i64> {
    view.my_bans
        .iter()
        .chain(&view.their_bans)
        .copied()
        .chain(
            view.my_team
                .iter()
                .chain(&view.their_team)
                .filter(|m| m.locked && m.champion_id > 0)
                .map(|m| m.champion_id),
        )
        .collect()
}

/// Tier list entries with their suggestion score, best score first.
pub(super) fn scored(
    page: &ChampSelectPage,
    view: &ChampSelectView,
    list: &TierList,
) -> Vec<(TierEntry, f64)> {
    let gone = unavailable(view);
    let total = list.entries.len().max(1) as f64;
    let candidates: Vec<Candidate> = list
        .entries
        .iter()
        .enumerate()
        .filter(|(_, e)| !gone.contains(&e.stats.champion_id))
        .map(|(i, e)| {
            let counters = list.counters.get(&e.stats.champion_id);
            Candidate {
                champion_id: e.stats.champion_id,
                meta: 1.0 - i as f64 / total,
                strong_against: counters
                    .map(|c| c.strong_against.clone())
                    .unwrap_or_default(),
                weak_against: counters.map(|c| c.weak_against.clone()).unwrap_or_default(),
            }
        })
        .collect();
    let local = view.my_team.iter().find(|m| m.is_local).map(|m| m.cell_id);
    let mut ctx = SuggestionContext {
        enemies: champions(&view.their_team),
        lane_opponent: page.matchup(view),
        allies: champions(
            &view
                .my_team
                .iter()
                .filter(|m| Some(m.cell_id) != local)
                .cloned()
                .collect::<Vec<_>>(),
        ),
        damage: view.meta.damage.clone(),
        ..SuggestionContext::default()
    };
    if let Some(insight) = &view.local_insight {
        let top = insight.masteries.values().copied().max().unwrap_or(0);
        let floor = MASTERY_FLOORS.get(page.mastery_floor).copied().unwrap_or(0);
        for c in &candidates {
            let level = insight.masteries.get(&c.champion_id).copied().unwrap_or(0);
            let enough = top == 0 || level * 100 >= top * i64::from(floor);
            let comfort = insight.comfort(c.champion_id);
            if enough && comfort > 0.0 {
                ctx.comfort.insert(c.champion_id, comfort);
            }
        }
    }
    let ban = ban_turn(view);
    let ranked = rank_candidates(&candidates, |c| {
        if ban {
            ban_score(c, &ctx, &page.weights)
        } else {
            pick_score(c, &ctx, &page.weights)
        }
    });
    ranked
        .into_iter()
        .filter_map(|(c, score)| {
            list.entries
                .iter()
                .find(|e| e.stats.champion_id == c.champion_id)
                .map(|e| (*e, score))
        })
        .collect()
}

/// True when a click on a champion also confirms the action. Picks lock in
/// with "1-Click Champion Picks" on. Bans never do: the click hovers the
/// ban in the client, and the header's "Ban X" button confirms it.
fn click_completes(ban: bool, one_click: bool) -> bool {
    !ban && one_click
}

/// What a click on a champion does in this turn.
fn click_label(ban: bool, one_click: bool) -> &'static str {
    match (ban, one_click) {
        (true, _) => "Click to Hover Ban",
        (false, true) => "Click to Lock In",
        (false, false) => "Click to Hover",
    }
}

/// Sends the ban or pick of `champion_id` to the client.
fn act(state: &AppState, champion_id: i64, complete: bool) -> impl Fn(&mut gpui::Window) + 'static {
    let commands = state.commands.clone();
    move |_| {
        commands.send(Command::ChampSelectAction {
            champion_id,
            complete,
        })
    }
}

/// The tab body.
pub(super) fn body(
    page: &ChampSelectPage,
    view: &ChampSelectView,
    cx: &Context<ChampSelectPage>,
) -> Div {
    let state = page.state.read(cx);
    let role = page.role(view);
    let ban = ban_turn(view);
    let list = state.tier_lists.get(&role);
    let loading = list.is_none() || state.tier_lists_loading.contains(&role);
    let ranked = list.map(|l| scored(page, view, l)).unwrap_or_default();

    // The right column sets the panel height; the lists scroll inside it.
    let mut left = div()
        .id("cs-left-lists")
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .gap(theme::SPACE_3)
        .child(tier_list(
            page, view, state, list, &ranked, loading, ban, cx,
        ));
    if !ban {
        for (i, synergy) in view.synergies.iter().enumerate() {
            left = left.child(synergy_list(page, state, i, synergy, cx));
        }
    }

    let right = div()
        .relative()
        .flex()
        .flex_col()
        .flex_1()
        .min_w(px(0.))
        .pt(px(22.))
        .pr(theme::SPACE_6)
        .child(favorites(page, view, state, ban, cx))
        .child(suggestion_header(page, ban, cx).mt(px(28.)))
        .child(div().mt(px(14.)).child(suggestion_grid(
            page, state, list, &ranked, loading, ban, cx,
        )))
        .child(
            div()
                .mt(theme::SPACE_4)
                .flex()
                .justify_end()
                .text_size(theme::META)
                .font_weight(theme::SEMIBOLD)
                .text_color(theme::SHADE4)
                .children(
                    list.and_then(|l| l.patch.clone())
                        .or_else(|| state.patch())
                        .map(|p| format!("Patch {}", crate::format::display_patch(&p))),
                ),
        );
    div()
        .flex()
        .gap(theme::SPACE_6)
        .child(div().relative().flex_none().w(LEFT_WIDTH).child(left))
        .child(right)
}

// ---------------------------------------------------------------- tier list

/// The tier list card: title, five rows (ten with "Show More").
#[allow(clippy::too_many_arguments)]
fn tier_list(
    page: &ChampSelectPage,
    view: &ChampSelectView,
    state: &AppState,
    list: Option<&TierList>,
    ranked: &[(TierEntry, f64)],
    loading: bool,
    ban: bool,
    cx: &Context<ChampSelectPage>,
) -> Div {
    let (title, color) = if ban {
        ("Bans Tier List", theme::RED)
    } else {
        ("Picks Tier List", theme::ONLINE)
    };
    let card = list_card().child(
        list_header()
            .child(icon(icons::CS_BADGE, px(22.), color))
            .child(
                div()
                    .text_size(theme::TAB)
                    .font_weight(theme::SEMIBOLD)
                    .text_color(color)
                    .child(title),
            ),
    );
    if loading && ranked.is_empty() {
        return card.children((0..ROWS).map(|_| {
            div()
                .flex()
                .items_center()
                .gap(theme::SPACE_2)
                .h(ROW_HEIGHT)
                .pl(px(15.))
                .child(skeleton(px(40.), px(40.)))
                .child(skeleton(px(120.), px(14.)))
        }));
    }
    if ranked.is_empty() {
        let note = list
            .and_then(|l| l.note.clone())
            .unwrap_or_else(|| "No tier list for this role yet.".to_owned());
        return card.child(div().p(theme::SPACE_3).child(empty_state(note)));
    }
    let gone = unavailable(view);
    let mut rows: Vec<&TierEntry> = if page.weights_on_lists {
        ranked.iter().map(|(e, _)| e).collect()
    } else {
        list.map(|l| {
            l.entries
                .iter()
                .filter(|e| !gone.contains(&e.stats.champion_id))
                .collect()
        })
        .unwrap_or_default()
    };
    rows.truncate(if page.tier_more { ROWS * 2 } else { ROWS });
    let total = list.map_or(0, |l| l.entries.len());
    card.children(
        rows.into_iter()
            .enumerate()
            .map(|(i, entry)| tier_row(page, view, state, list, i, entry, total, ban, cx)),
    )
    .child(show_more("cs-tier-more", page.tier_more, cx, |page| {
        page.tier_more = !page.tier_more
    }))
}

/// The card of the tier and synergy lists. Rows and "Show More" bring their
/// own side padding so the divider spans the card.
fn list_card() -> Div {
    div()
        .flex()
        .flex_col()
        .pt(px(10.))
        .bg(LIST_BG)
        .border_1()
        .border_color(theme::STATS_BORDER)
        .rounded(px(8.))
}

/// The 28px title row of a list card.
fn list_header() -> Div {
    div()
        .flex()
        .items_center()
        .gap(theme::SPACE_1)
        .h(px(28.))
        .mb(px(5.))
        .px(px(18.))
}

/// "Show More" with a caret, under a divider.
fn show_more(
    id: impl Into<gpui::ElementId>,
    open: bool,
    cx: &Context<ChampSelectPage>,
    toggle: impl Fn(&mut ChampSelectPage) + 'static,
) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_between()
        .mt(theme::SPACE_2)
        .h(px(36.))
        .pl(px(20.))
        .pr(px(18.))
        .border_t_1()
        .border_color(theme::STATS_BORDER)
        .cursor_pointer()
        .text_size(theme::META)
        .font_weight(theme::MEDIUM)
        .text_color(theme::TEXT_LABEL)
        .hover(|s| s.text_color(theme::TEXT))
        .on_click(cx.listener(move |page, _, _, cx| {
            toggle(page);
            cx.notify();
        }))
        .child(if open { "Show Less" } else { "Show More" })
        .child(icon(
            if open {
                icons::CARET_UP
            } else {
                icons::CARET_DOWN
            },
            px(16.),
            theme::alpha(theme::SHADE2, 0.9),
        ))
}

/// Color of a win rate given as a fraction.
pub(super) fn wr_color(win_rate: f64) -> Rgba {
    theme::win_rate_color(win_rate)
}

/// A 48px row: portrait, name over tier and games, win rate. While hovered
/// the row shows what a click does and a details popup opens beside it.
#[allow(clippy::too_many_arguments)]
fn tier_row(
    page: &ChampSelectPage,
    view: &ChampSelectView,
    state: &AppState,
    list: Option<&TierList>,
    index: usize,
    entry: &TierEntry,
    total: usize,
    ban: bool,
    cx: &Context<ChampSelectPage>,
) -> AnyElement {
    let id = entry.stats.champion_id;
    let name = name_of(state, id);
    let hovered = page.hover == Some(Hover::TierRow(id));
    let target = Hover::TierRow(id);
    let action = act(state, id, click_completes(ban, page.one_click));
    let row = champion_row(
        ("cs-tier-row", index),
        state,
        id,
        div()
            .flex()
            .items_center()
            .gap(px(7.))
            .child(tier_shield(entry.tier, px(10.5)))
            .child(games_text(u64::from(entry.stats.games))),
        "WR",
        entry.stats.win_rate,
    )
    .on_hover(cx.listener(move |page, on: &bool, _, cx| page.set_hover(target, *on, cx)))
    .on_click(move |_, window, _| action(window));
    let mut wrap = div().relative().child(row);
    if hovered {
        wrap = wrap.child(click_overlay(state, id, &name, ban, page.one_click));
        wrap = wrap.child(float(
            point(LEFT_WIDTH + px(6.), px(-176.)),
            champion_popup(page, view, state, list, entry, total),
        ));
    }
    wrap.into_any_element()
}

/// The common layout of tier and synergy rows.
fn champion_row(
    id: impl Into<gpui::ElementId>,
    state: &AppState,
    champion_id: i64,
    detail: Div,
    wr_label: &'static str,
    win_rate: f64,
) -> Stateful<Div> {
    let name = name_of(state, champion_id);
    div()
        .id(id)
        .flex()
        .items_center()
        .gap(theme::SPACE_2)
        .h(ROW_HEIGHT)
        .pl(px(15.))
        .pr(px(20.))
        .cursor_pointer()
        .child(champion_icon(
            state.champion_image(champion_id),
            &name,
            px(40.),
        ))
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w(px(0.))
                .gap(px(2.))
                .child(
                    div()
                        .text_size(theme::LABEL)
                        .line_height(px(16.))
                        .font_weight(theme::SEMIBOLD)
                        .text_color(theme::TEXT)
                        .child(truncate_chars(&name, 16)),
                )
                .child(detail),
        )
        .child(
            div()
                .flex()
                .flex_none()
                .items_baseline()
                .gap(theme::SPACE_2)
                .child(
                    div()
                        .text_size(theme::META)
                        .text_color(theme::TEXT_LABEL)
                        .child(wr_label),
                )
                .child(
                    tabular(div())
                        .w(px(40.))
                        .flex()
                        .justify_end()
                        .text_size(theme::META)
                        .font_weight(theme::SEMIBOLD)
                        .text_color(wr_color(win_rate))
                        .child(format_percent(win_rate)),
                ),
        )
}

fn games_text(games: u64) -> Div {
    tabular(div())
        .line_height(px(16.))
        .text_size(theme::CAPTION)
        .font_weight(theme::SEMIBOLD)
        .text_color(theme::TEXT_LABEL)
        .child(format!("{} GAMES", format_count(games)))
}

/// The hover state of a row: dimmed, with "Click to Hover Ban X" or
/// "Click to Lock In X" over it.
fn click_overlay(state: &AppState, id: i64, name: &str, ban: bool, one_click: bool) -> Div {
    let color = if ban { theme::RED } else { theme::ONLINE };
    div()
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .gap(theme::SPACE_2)
        .bg(theme::alpha(LIST_BG, 0.94))
        .child(
            div()
                .p(px(1.))
                .rounded(px(4.))
                .border_1()
                .border_color(color)
                .child(champion_icon(state.champion_image(id), name, px(18.))),
        )
        .child(
            div()
                .text_size(theme::LABEL)
                .font_weight(theme::BOLD)
                .text_color(color)
                .child(format!("{} {name}", click_label(ban, one_click))),
        )
}

/// A dotted line that leads the eye from a label to its value.
fn leader_dots() -> impl IntoElement {
    gpui::canvas(
        |_, _, _| {},
        |bounds, _, window, _| {
            let y = bounds.origin.y + px(15.5);
            let mut dots = gpui::PathBuilder::stroke(px(1.)).dash_array(&[px(1.), px(2.)]);
            dots.move_to(point(bounds.left(), y));
            dots.line_to(point(bounds.right(), y));
            if let Ok(path) = dots.build() {
                window.paint_path(path, theme::SHADE3);
            }
        },
    )
    .flex_1()
    .h_full()
}

/// The champion details popup: tier, role, rates and counters.
fn champion_popup(
    page: &ChampSelectPage,
    view: &ChampSelectView,
    state: &AppState,
    list: Option<&TierList>,
    entry: &TierEntry,
    total: usize,
) -> Div {
    let id = entry.stats.champion_id;
    let name = name_of(state, id);
    let role = page.role(view);
    let change = view.meta.win_rate_change(id, Some(role));
    let counters = list.and_then(|l| l.counters.get(&id));
    let line = |label: &'static str, value: AnyElement| {
        div()
            .flex()
            .items_center()
            .gap(theme::SPACE_2)
            .h(px(22.))
            .child(
                div()
                    .text_size(theme::LABEL)
                    .font_weight(theme::SEMIBOLD)
                    .text_color(theme::TEXT)
                    .child(label),
            )
            .child(leader_dots())
            .child(value)
    };
    let value = |text: String, color: Rgba| {
        tabular(div())
            .text_size(theme::LABEL)
            .font_weight(theme::SEMIBOLD)
            .text_color(color)
            .child(text)
            .into_any_element()
    };
    let icons_row = |title: &'static str, ids: &[i64]| {
        div()
            .flex()
            .flex_col()
            .gap(theme::SPACE_2)
            .child(
                div()
                    .text_size(theme::CAPTION)
                    .font_weight(theme::SEMIBOLD)
                    .text_color(theme::TEXT_SECONDARY)
                    .child(title),
            )
            .child(if ids.is_empty() {
                div()
                    .text_size(theme::META)
                    .text_color(theme::TEXT_HINT)
                    .child("No data yet")
            } else {
                div().flex().gap(px(9.)).children(
                    ids.iter().take(5).map(|&c| {
                        champion_icon(state.champion_image(c), &name_of(state, c), px(42.))
                    }),
                )
            })
    };
    // A dim glow in the champion's colors that fades out downwards.
    let glow = state.champion_image(id).map(|path| {
        div()
            .absolute()
            .top_0()
            .left_0()
            .w_full()
            .h(px(110.))
            .child(
                // Absolute: in the flow the image keeps its own aspect
                // ratio and sticks out below the fade.
                crate::sized_image::sized_img(path)
                    .blurred()
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full()
                    .rounded_t(px(11.))
                    .opacity(0.4),
            )
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full()
                    .bg(gpui::linear_gradient(
                        180.,
                        gpui::linear_color_stop(theme::alpha(theme::SHADE10, 0.), 0.),
                        gpui::linear_color_stop(theme::SHADE10, 1.),
                    )),
            )
    });
    popup()
        .relative()
        .w(px(270.))
        .gap(theme::SPACE_3)
        .bg(theme::SHADE10)
        .children(glow)
        .child(
            div()
                .flex()
                .items_center()
                .gap(theme::SPACE_2)
                .child(tier_shield(entry.tier, px(18.)))
                .child(champion_icon(state.champion_image(id), &name, px(20.)))
                .child(role_icon(Some(role), px(16.), theme::TEXT))
                .child(
                    div()
                        .flex_1()
                        .text_size(theme::LABEL)
                        .font_weight(theme::SEMIBOLD)
                        .text_color(theme::TEXT)
                        .child(name.clone()),
                )
                .children(list.and_then(|l| l.patch.clone()).map(|p| {
                    div()
                        .text_size(theme::CAPTION)
                        .text_color(theme::TEXT_HINT)
                        .child(format!("Patch {}", crate::format::display_patch(&p)))
                })),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .child(line(
                    "Win Rate",
                    div()
                        .flex()
                        .items_center()
                        .gap(theme::SPACE_2)
                        .child(
                            tabular(div())
                                .text_size(theme::CAPTION)
                                .text_color(theme::TEXT_SECONDARY)
                                .child(format!("({}/{total})", entry.rank)),
                        )
                        .child(value(
                            format_percent(entry.stats.win_rate),
                            wr_color(entry.stats.win_rate),
                        ))
                        .into_any_element(),
                ))
                .child(line(
                    "WR Change",
                    match change {
                        Some(delta) => value(
                            format!(
                                "{}{}",
                                if delta >= 0.0 { "+" } else { "-" },
                                format_percent(delta.abs())
                            ),
                            theme::TEXT,
                        ),
                        None => value("--".to_owned(), theme::TEXT_HINT),
                    },
                ))
                .child(line(
                    "Ban Rate",
                    value(format_percent(entry.stats.ban_rate), theme::TEXT),
                ))
                .child(line(
                    "Pick Rate",
                    value(format_percent(entry.stats.pick_rate), theme::TEXT),
                )),
        )
        .child(icons_row(
            "STRONG AGAINST",
            counters.map_or(&[][..], |c| &c.strong_against),
        ))
        .child(icons_row(
            "WEAK AGAINST",
            counters.map_or(&[][..], |c| &c.weak_against),
        ))
}

// ---------------------------------------------------------------- synergies

/// "`<Champion> Synergies (N)`": champions that pair with an ally's pick.
fn synergy_list(
    page: &ChampSelectPage,
    state: &AppState,
    index: usize,
    list: &rl_engine::champ_select::SynergyList,
    cx: &Context<ChampSelectPage>,
) -> Div {
    let more = page.synergy_more.contains(&index);
    let with = name_of(state, list.with_champion);
    let rows = list
        .entries
        .iter()
        .take(if more { SYNERGY_ROWS * 3 } else { SYNERGY_ROWS })
        .enumerate()
        .map(|(i, e)| {
            let target = Hover::Synergy(index, e.champion_id);
            let hovered = page.hover == Some(target);
            let action = act(state, e.champion_id, page.one_click);
            let row = champion_row(
                ("cs-synergy-row", index * 100 + i),
                state,
                e.champion_id,
                games_text(e.games),
                "Game WR",
                e.win_rate,
            )
            .on_hover(cx.listener(move |page, on: &bool, _, cx| page.set_hover(target, *on, cx)))
            .on_click(move |_, window, _| action(window));
            let name = name_of(state, e.champion_id);
            div().relative().child(row).when(hovered, |d| {
                d.child(click_overlay(
                    state,
                    e.champion_id,
                    &name,
                    false,
                    page.one_click,
                ))
            })
        });
    list_card()
        .child(
            list_header()
                .child(champion_icon(
                    state.champion_image(list.with_champion),
                    &with,
                    px(23.),
                ))
                .child(
                    div()
                        .text_size(theme::TAB)
                        .font_weight(theme::SEMIBOLD)
                        .text_color(theme::ONLINE)
                        .child(format!("{with} Synergies ({})", list.entries.len())),
                ),
        )
        .children(rows)
        .when(list.entries.len() > SYNERGY_ROWS, |d| {
            d.child(show_more(
                ("cs-synergy-more", index),
                more,
                cx,
                move |page| {
                    if let Some(pos) = page.synergy_more.iter().position(|&i| i == index) {
                        page.synergy_more.remove(pos);
                    } else {
                        page.synergy_more.push(index);
                    }
                },
            ))
        })
}

// ---------------------------------------------------------------- favorites

/// "Your Favorite Bans/Picks": the champions the player banned or picked
/// with Riftlight open. Left click bans or picks, right click forgets.
fn favorites(
    page: &ChampSelectPage,
    view: &ChampSelectView,
    state: &AppState,
    ban: bool,
    cx: &Context<ChampSelectPage>,
) -> Div {
    let (title, description, list) = if ban {
        (
            "Your Favorite Bans",
            "As you ban with Riftlight open we will save them here.",
            &state.settings.champ_select.favorite_bans,
        )
    } else {
        (
            "Your Favorite Picks",
            "As you pick with Riftlight open we will save them here.",
            &state.settings.champ_select.favorite_picks,
        )
    };
    let gone = unavailable(view);
    // Picks are drawn a step larger than bans.
    let size = if ban { px(40.) } else { px(44.) };
    let shown: Vec<i64> = list.iter().copied().take(FAVORITES).collect();
    let slots = (0..FAVORITES).map(|i| {
        let Some(&id) = shown.get(i) else {
            return div()
                .size(size)
                .rounded(theme::RADIUS_SMALL)
                .bg(theme::SHADE9)
                .into_any_element();
        };
        let name = name_of(state, id);
        let target = Hover::Favorite(id);
        let action = act(state, id, click_completes(ban, page.one_click));
        let taken = gone.contains(&id);
        let entity = page.state.clone();
        let hovered = page.hover == Some(target);
        let mut slot = div().relative().child(
            div()
                .id(("cs-favorite", i))
                .cursor_pointer()
                .rounded(theme::RADIUS_SMALL)
                .when(taken, |d| d.opacity(0.35))
                .on_hover(
                    cx.listener(move |page, on: &bool, _, cx| page.set_hover(target, *on, cx)),
                )
                .on_click(move |_, window, _| {
                    if !taken {
                        action(window)
                    }
                })
                .on_mouse_down(MouseButton::Right, move |_, _, cx| {
                    entity.update(cx, |s, cx| {
                        s.update_settings(
                            |st| {
                                let list = if ban {
                                    &mut st.champ_select.favorite_bans
                                } else {
                                    &mut st.champ_select.favorite_picks
                                };
                                list.retain(|&c| c != id);
                            },
                            cx,
                        )
                    })
                })
                .child(champion_icon(state.champion_image(id), &name, size)),
        );
        if hovered {
            let hint = if ban {
                format!("to hover {name} as your ban")
            } else {
                format!("to pick {name}")
            };
            let ring = if ban { theme::RED } else { theme::ONLINE };
            // A 2px ring 3px outside the portrait, and the hint centered
            // above it.
            slot = slot.child(
                div()
                    .absolute()
                    .top(px(-3.))
                    .left(px(-3.))
                    .size(size + px(6.))
                    .rounded(px(8.))
                    .border_2()
                    .border_color(theme::alpha(ring, 0.45)),
            );
            slot = slot.child(
                crate::components::page_popup(
                    anchored()
                        .position_mode(AnchoredPositionMode::Local)
                        .anchor(Corner::BottomLeft)
                        // The origin is under the portrait.
                        .position(point(size / 2. - px(146.), -size - px(5.)))
                        .snap_to_window_with_margin(theme::SPACE_2)
                        .child(
                            popup()
                                .w(px(292.))
                                .gap(theme::SPACE_2)
                                .px(px(18.))
                                .py(px(14.))
                                .bg(theme::SHADE10)
                                .border_color(theme::SHADE10)
                                .rounded(theme::RADIUS_INNER)
                                .child(mouse_hint(icons::CS_MOUSE_LEFT, "[Left Click]", hint))
                                .child(mouse_hint(
                                    icons::CS_MOUSE_RIGHT,
                                    "[Right Click]",
                                    format!("to remove {name} from favorites"),
                                )),
                        ),
                )
                .with_priority(1),
            );
        }
        slot.into_any_element()
    });
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(theme::SPACE_3)
        .child(title_block(title, description))
        .child(div().flex().flex_none().gap(theme::SPACE_2).children(slots))
}

/// One line of a mouse hint popup: icon, bold key, text.
pub(super) fn mouse_hint(path: &'static str, key: &'static str, text: String) -> Div {
    div()
        .flex()
        .items_start()
        .gap(theme::SPACE_2)
        .child(icon(path, px(14.), theme::TEXT))
        .child(
            div()
                .flex_1()
                .text_size(theme::META)
                .line_height(px(17.))
                .text_color(theme::TEXT)
                .child(StyledText::new(format!("{key} {text}")).with_highlights([(
                    0..key.len(),
                    HighlightStyle {
                        font_weight: Some(FontWeight::BOLD),
                        ..HighlightStyle::default()
                    },
                )])),
        )
}

// ---------------------------------------------------------------- suggestions

/// Title of the grid with the preset pill and the weights button.
fn suggestion_header(page: &ChampSelectPage, ban: bool, cx: &Context<ChampSelectPage>) -> Div {
    let (title, description) = if ban {
        (
            "Ban Suggestions",
            "Ranks threats using the meta and counters to declared allies.",
        )
    } else {
        (
            "Personalized Pick Suggestions",
            "Updates in real time based on the meta, your stats, teammate picks, and lane opponent.",
        )
    };
    let preset = page.weights.preset();
    let pill_label = preset.map_or("Custom", WeightPreset::label);
    let open = page.menu == Some(Menu::Weights);
    let gear = div()
        .id("cs-weights")
        .relative()
        .child(
            div()
                .size(px(36.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(8.))
                .bg(if open {
                    theme::SHADE5
                } else {
                    theme::mix(theme::SHADE6, theme::SHADE5, 0.6)
                })
                .hover(|s| s.bg(theme::SHADE5))
                .child(icon(
                    icons::GEAR,
                    px(18.),
                    theme::alpha(theme::SHADE1, 0.85),
                )),
        )
        .cursor_pointer()
        .on_click(cx.listener(|page, _, _, cx| page.toggle_menu(Menu::Weights, cx)))
        .when(open, |d| {
            d.child(float(point(px(-266.), px(2.)), weights_popover(page, cx)))
        });
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(theme::SPACE_3)
        .child(title_block(title, description).flex_1().min_w(px(0.)))
        .child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap(theme::SPACE_2)
                .child(
                    div()
                        .id("cs-preset")
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .h(px(28.))
                        .px(px(10.))
                        .rounded(px(14.))
                        .bg(theme::mix(theme::SHADE8, theme::BLUE, 0.2))
                        .cursor_pointer()
                        .text_size(theme::LABEL)
                        .font_weight(theme::SEMIBOLD)
                        .text_color(theme::BLUE)
                        .on_click(cx.listener(|page, _, _, cx| page.toggle_menu(Menu::Weights, cx)))
                        .child(icon(
                            preset.map_or(icons::CS_HOURGLASS, preset_icon),
                            px(14.),
                            theme::BLUE,
                        ))
                        .child(pill_label),
                )
                .child(gear),
        )
}

fn preset_icon(preset: WeightPreset) -> &'static str {
    match preset {
        WeightPreset::Balanced => icons::CS_HOURGLASS,
        WeightPreset::OneTrick => icons::CS_STAR,
        WeightPreset::MetaFollower => icons::CS_TREND,
        WeightPreset::HardCounter => icons::CS_CROSSHAIR,
        WeightPreset::LaneBully => icons::CS_SWORD,
        WeightPreset::TeamPlayer => icons::CS_USERS,
        WeightPreset::Climber => icons::CS_CLIMB,
    }
}

/// The 3 x 2 grid of suggestion cards.
#[allow(clippy::too_many_arguments)]
fn suggestion_grid(
    page: &ChampSelectPage,
    state: &AppState,
    list: Option<&TierList>,
    ranked: &[(TierEntry, f64)],
    loading: bool,
    ban: bool,
    cx: &Context<ChampSelectPage>,
) -> Div {
    if ranked.is_empty() {
        if loading {
            return grid((0..CARDS).map(|_| {
                card_frame()
                    .child(skeleton(px(56.), px(56.)))
                    .child(skeleton(px(90.), px(16.)))
                    .into_any_element()
            }));
        }
        let note = list
            .and_then(|l| l.note.clone())
            .unwrap_or_else(|| "No suggestions for this role yet.".to_owned());
        return div().child(empty_state(note));
    }
    let hovered = match page.hover {
        Some(Hover::Suggestion(i)) => Some(i),
        _ => None,
    };
    grid(
        ranked
            .iter()
            .take(CARDS)
            .enumerate()
            .map(|(i, (entry, score))| {
                suggestion_card(page, state, i, entry, *score, ban, hovered, cx)
            }),
    )
}

fn grid(cards: impl Iterator<Item = AnyElement>) -> Div {
    let mut cards: Vec<AnyElement> = cards.collect();
    let mut rows = Vec::new();
    while !cards.is_empty() {
        let rest = cards.split_off(cards.len().min(3));
        let mut row: Vec<AnyElement> = std::mem::replace(&mut cards, rest);
        while row.len() < 3 {
            row.push(div().flex_1().into_any_element());
        }
        rows.push(div().flex().gap(theme::SPACE_3).children(row));
    }
    div().flex().flex_col().gap(theme::SPACE_3).children(rows)
}

/// Corner radius inside a suggestion card's 2px border.
const CARD_INNER_RADIUS: gpui::Pixels = px(14.);

fn card_frame() -> Div {
    div()
        .relative()
        .flex()
        .flex_col()
        .items_center()
        .flex_1()
        .min_w(px(0.))
        .h(px(202.))
        .pt(px(30.))
        .gap(theme::SPACE_1)
        .bg(LIST_BG)
        .border_2()
        .border_color(LIST_BG)
        .rounded(CARD_RADIUS)
}

/// One suggestion: score, portrait with the tier shield, name, place and
/// what a click does. The hovered card gets the accent border, the others
/// dim.
#[allow(clippy::too_many_arguments)]
fn suggestion_card(
    page: &ChampSelectPage,
    state: &AppState,
    index: usize,
    entry: &TierEntry,
    score: f64,
    ban: bool,
    hovered: Option<usize>,
    cx: &Context<ChampSelectPage>,
) -> AnyElement {
    let id = entry.stats.champion_id;
    let name = name_of(state, id);
    let action = act(state, id, click_completes(ban, page.one_click));
    let target = Hover::Suggestion(index);
    card_frame()
        .id(("cs-suggestion", index))
        .cursor_pointer()
        .when(hovered == Some(index), |d| d.border_color(theme::ACCENT))
        .when(hovered.is_some_and(|h| h != index), |d| d.opacity(0.35))
        .on_hover(cx.listener(move |page, on: &bool, _, cx| page.set_hover(target, *on, cx)))
        .on_click(move |_, window, _| action(window))
        .children(champion_tint(state.champion_image(id), CARD_INNER_RADIUS))
        .child(
            div()
                .absolute()
                .top(px(8.))
                .right(px(10.))
                .flex()
                .items_center()
                .gap(px(4.))
                .child(
                    tabular(div())
                        .text_size(theme::CAPTION)
                        .font_weight(theme::SEMIBOLD)
                        .text_color(if hovered == Some(index) {
                            theme::TEXT
                        } else {
                            theme::TEXT_HINT
                        })
                        .child(format!("{}", score.round() as i64)),
                )
                .child(icon(icons::CS_RING, px(14.), theme::TEXT_HINT)),
        )
        .child(
            div()
                .relative()
                .mb(px(10.))
                .child(card_portrait(state, id, &name, entry.tier))
                .child(
                    div()
                        .absolute()
                        .left(px(19.))
                        .top(px(41.))
                        .child(tier_shield_on_icon(entry.tier, 18.)),
                ),
        )
        .child(
            div()
                .line_height(px(20.))
                .text_size(theme::HEADING)
                .font_weight(theme::SEMIBOLD)
                .text_color(theme::TEXT)
                .child(truncate_chars(&name, 14)),
        )
        .child(
            div()
                .mt(theme::SPACE_1)
                .text_size(theme::META)
                .text_color(theme::TEXT_LABEL)
                .child(format!("#{} Suggestion", index + 1)),
        )
        .child(
            div()
                .mt(theme::SPACE_1)
                .text_size(theme::TAB)
                .text_color(theme::SHADE4)
                .child(click_label(ban, page.one_click)),
        )
        .into_any_element()
}

/// The 56px card portrait: 10px corners and a 1px border in the tier color.
fn card_portrait(
    state: &AppState,
    id: i64,
    name: &str,
    tier: rl_engine::stats::TierGrade,
) -> AnyElement {
    let inner = px(54.);
    let image = match state.champion_image(id) {
        Some(path) => crate::sized_image::sized_img(path)
            .crop_edges()
            .size(inner)
            .rounded(px(9.))
            .into_any_element(),
        None => champion_icon(None, name, inner),
    };
    div()
        .size(px(56.))
        .flex_none()
        .rounded(px(10.))
        .border_1()
        .border_color(theme::alpha(theme::tier_color(tier), 0.7))
        .child(image)
        .into_any_element()
}

// ---------------------------------------------------------------- weights

/// The suggestion weights popover: presets, four locked or free sliders
/// that always total 100, the counter balance, list options and the
/// mastery floor.
fn weights_popover(page: &ChampSelectPage, cx: &Context<ChampSelectPage>) -> Stateful<Div> {
    let w = page.weights;
    let current = w.preset();
    let presets = WeightPreset::ALL
        .into_iter()
        .enumerate()
        .map(|(i, preset)| {
            let active = current == Some(preset);
            div()
                .id(("cs-preset-option", i))
                .flex()
                .items_center()
                .gap(px(6.))
                .h(px(26.))
                .px(theme::SPACE_2)
                .rounded_full()
                .cursor_pointer()
                .text_size(theme::META)
                .font_weight(theme::SEMIBOLD)
                .text_color(if active {
                    theme::BLUE
                } else {
                    theme::TEXT_SECONDARY
                })
                .bg(if active {
                    theme::mix(theme::SHADE9, theme::BLUE, 0.2)
                } else {
                    theme::SHADE6
                })
                .hover(|s| s.text_color(theme::TEXT))
                .on_click(cx.listener(move |page, _, _, cx| {
                    page.weights = preset.weights();
                    cx.notify();
                }))
                .child(icon(
                    preset_icon(preset),
                    px(14.),
                    if active {
                        theme::BLUE
                    } else {
                        theme::TEXT_SECONDARY
                    },
                ))
                .child(preset.label())
        });
    let sliders = WeightKind::ALL.into_iter().enumerate().map(|(i, kind)| {
        let label = match kind {
            WeightKind::Meta => "Meta",
            WeightKind::Counter => "Counter",
            WeightKind::TeamFit => "Team fit",
            WeightKind::Comfort => "Comfort",
        };
        let locked = w.is_locked(kind);
        div()
            .flex()
            .flex_col()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(theme::SPACE_2)
                    .h(px(20.))
                    .child(
                        div()
                            .flex_1()
                            .text_size(theme::LABEL)
                            .font_weight(theme::MEDIUM)
                            .text_color(theme::TEXT_LABEL)
                            .child(label),
                    )
                    .child(
                        div()
                            .id(("cs-weight-lock", i))
                            .cursor_pointer()
                            .on_click(cx.listener(move |page, _, _, cx| {
                                page.weights.toggle_lock(kind);
                                cx.notify();
                            }))
                            .child(icon(
                                if locked {
                                    icons::CS_LOCK
                                } else {
                                    icons::CS_UNLOCK
                                },
                                px(14.),
                                if locked {
                                    theme::ACCENT
                                } else {
                                    theme::TEXT_HINT
                                },
                            )),
                    )
                    .child(percent_text(w.get(kind))),
            )
            .child(slider(("cs-weight", i), w.get(kind), cx, move |page, v| {
                page.weights.set(kind, v)
            }))
    });
    popup()
        .id("cs-weights-popover")
        .occlude()
        .w(px(302.))
        .gap(px(10.))
        .on_mouse_down_out(cx.listener(|page, _, _, cx| {
            if page.menu == Some(Menu::Weights) {
                page.menu = None;
                cx.notify();
            }
        }))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .text_size(theme::SECTION)
                                .font_weight(theme::SEMIBOLD)
                                .text_color(theme::TEXT)
                                .child("Suggestion Weights"),
                        )
                        .child(
                            div()
                                .text_size(theme::LABEL)
                                .text_color(theme::TEXT_SECONDARY)
                                .child("Categories always total 100%."),
                        ),
                )
                .child(
                    div()
                        .id("cs-weights-reset")
                        .flex()
                        .items_center()
                        .h(px(28.))
                        .px(px(10.))
                        .rounded(theme::RADIUS_SMALL)
                        .bg(theme::SHADE6)
                        .cursor_pointer()
                        .text_size(theme::LABEL)
                        .font_weight(theme::SEMIBOLD)
                        .text_color(theme::TEXT_SECONDARY)
                        .hover(|s| s.text_color(theme::TEXT))
                        .on_click(cx.listener(|page, _, _, cx| {
                            page.weights = WeightPreset::Balanced.weights();
                            cx.notify();
                        }))
                        .child("Reset"),
                ),
        )
        .child(div().flex().flex_wrap().gap(px(5.)).children(presets))
        .child(div().flex().flex_col().gap(px(2.)).children(sliders))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(2.))
                .p(theme::SPACE_2)
                .rounded(px(8.))
                .bg(theme::SHADE6)
                .child(
                    div()
                        .text_size(theme::CAPTION)
                        .font_weight(theme::SEMIBOLD)
                        .text_color(theme::TEXT_LABEL)
                        .child("COUNTER BALANCE"),
                )
                .child(labelled_slider(
                    "Game win rate",
                    ("cs-game-share", 0usize),
                    w.game_share,
                    cx,
                    |page, v| page.weights.game_share = v,
                ))
                .child(labelled_slider(
                    "Lane win rate",
                    ("cs-game-share", 1usize),
                    100 - w.game_share.min(100),
                    cx,
                    |page, v| page.weights.game_share = 100 - v.min(100),
                )),
        )
        .child(checkbox_row(
            "cs-apply-lists",
            "Apply weights to sidebar lists",
            page.weights_on_lists,
            cx,
            |page| page.weights_on_lists = !page.weights_on_lists,
        ))
        .child(checkbox_row(
            "cs-one-click",
            "1-Click Champion Picks",
            page.one_click,
            cx,
            |page| page.one_click = !page.one_click,
        ))
        .child(
            div()
                .text_size(theme::LABEL)
                .text_color(theme::TEXT_SECONDARY)
                .child("Mastery vs. your top champion"),
        )
        .child(
            div()
                .flex()
                .gap(px(2.))
                .children(MASTERY_FLOORS.iter().enumerate().map(|(i, floor)| {
                    let active = page.mastery_floor == i;
                    div()
                        .id(("cs-mastery-floor", i))
                        .flex_1()
                        .flex()
                        .justify_center()
                        .items_center()
                        .h(px(26.))
                        .rounded(theme::RADIUS_SMALL)
                        .cursor_pointer()
                        .text_size(theme::LABEL)
                        .font_weight(theme::SEMIBOLD)
                        .text_color(if active {
                            theme::BLUE
                        } else {
                            theme::TEXT_SECONDARY
                        })
                        .when(active, |d| {
                            d.bg(theme::mix(theme::SHADE9, theme::BLUE, 0.2))
                        })
                        .on_click(cx.listener(move |page, _, _, cx| {
                            page.mastery_floor = i;
                            cx.notify();
                        }))
                        .child(format!("{floor}%+"))
                })),
        )
}

fn percent_text(value: u32) -> Div {
    tabular(div())
        .w(px(36.))
        .flex()
        .justify_end()
        .text_size(theme::LABEL)
        .font_weight(theme::BOLD)
        .text_color(theme::TEXT)
        .child(format!("{value}%"))
}

fn labelled_slider(
    label: &'static str,
    id: (&'static str, usize),
    value: u32,
    cx: &Context<ChampSelectPage>,
    set: impl Fn(&mut ChampSelectPage, u32) + Copy + 'static,
) -> Div {
    div()
        .flex()
        .flex_col()
        .child(
            div()
                .flex()
                .items_center()
                .h(px(20.))
                .child(
                    div()
                        .flex_1()
                        .text_size(theme::LABEL)
                        .font_weight(theme::MEDIUM)
                        .text_color(theme::TEXT_LABEL)
                        .child(label),
                )
                .child(percent_text(value)),
        )
        .child(slider(id, value, cx, set))
}

/// A 0 to 100 slider: a 3px track with a blue fill and knob. It has no
/// drag; 21 click zones set the value in steps of 5.
fn slider(
    id: (&'static str, usize),
    value: u32,
    cx: &Context<ChampSelectPage>,
    set: impl Fn(&mut ChampSelectPage, u32) + Copy + 'static,
) -> Div {
    let fraction = value.min(100) as f32 / 100.;
    div()
        .relative()
        .h(px(14.))
        .mx(px(6.))
        .child(
            div()
                .absolute()
                .top(px(5.))
                .left_0()
                .w_full()
                .h(px(4.))
                .rounded(px(2.))
                .bg(theme::SHADE4),
        )
        .child(
            div()
                .absolute()
                .top(px(5.))
                .left_0()
                .w(relative(fraction))
                .h(px(4.))
                .rounded(px(2.))
                .bg(theme::BLUE),
        )
        .child(
            // The outer ring has the panel's color and cuts the track.
            div()
                .absolute()
                .top(px(-2.))
                .left(relative(fraction))
                .ml(px(-9.))
                .size(px(18.))
                .p(px(2.))
                .rounded_full()
                .bg(theme::SHADE8)
                .child(
                    div()
                        .size_full()
                        .rounded_full()
                        .border_3()
                        .border_color(theme::BLUE)
                        .bg(theme::TEXT),
                ),
        )
        .child(
            div()
                .absolute()
                .top_0()
                .left(px(-5.))
                .right(px(-5.))
                .h_full()
                .flex()
                .children((0..=20u32).map(|step| {
                    div()
                        .id(SharedString::from(format!("{}-{}-{step}", id.0, id.1)))
                        .flex_1()
                        .h_full()
                        .cursor_pointer()
                        .on_click(cx.listener(move |page, _, _, cx| {
                            set(page, step * 5);
                            cx.notify();
                        }))
                })),
        )
}

fn checkbox_row(
    id: &'static str,
    label: &'static str,
    on: bool,
    cx: &Context<ChampSelectPage>,
    toggle: impl Fn(&mut ChampSelectPage) + 'static,
) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .gap(theme::SPACE_2)
        .h(px(32.))
        .px(theme::SPACE_2)
        .rounded(theme::RADIUS_SMALL)
        .bg(theme::SHADE6)
        .cursor_pointer()
        .on_click(cx.listener(move |page, _, _, cx| {
            toggle(page);
            cx.notify();
        }))
        .child(
            div()
                .size(px(16.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(3.))
                .border_1()
                .border_color(if on { theme::BLUE } else { theme::SHADE4 })
                .when(on, |d| {
                    d.bg(theme::BLUE)
                        .child(icon(icons::CS_CHECK, px(10.), theme::SHADE10))
                }),
        )
        .child(
            div()
                .text_size(theme::LABEL)
                .text_color(theme::TEXT)
                .child(label),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ban_clicks_only_hover() {
        // A ban is never confirmed by the click on a suggestion, tier list
        // row or favorite, whatever "1-Click Champion Picks" says.
        assert!(!click_completes(true, true));
        assert!(!click_completes(true, false));
        assert_eq!(click_label(true, true), "Click to Hover Ban");
        // Picks lock in only with 1-Click Champion Picks on.
        assert!(click_completes(false, true));
        assert!(!click_completes(false, false));
        assert_eq!(click_label(false, false), "Click to Hover");
    }
}
