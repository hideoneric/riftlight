//! ARAM and ARAM Mayhem: the teammates and bench strip, and the "Pick a
//! Champion" panel while the player chooses between offered champions.

use gpui::{
    AnyElement, Context, Div, IntoElement, ObjectFit, div, linear_color_stop, linear_gradient,
    prelude::*, px,
};
use rl_engine::{ChampSelectView, Command};

use super::{ChampSelectPage, focus_toggle, name_of, panel};
use crate::assets::icons;
use crate::components::{champion_icon, icon, tabular, tooltip};
use crate::sized_image::sized_img;
use crate::state::AppState;
use crate::theme;

/// Size of a strip portrait.
const STRIP_ICON: gpui::Pixels = px(42.);
/// Bench slots in the client.
const BENCH_SLOTS: usize = 10;

/// True once the builds replace the pick panel: when no choice is offered
/// or the pick is locked.
pub(super) fn show_builds(view: &ChampSelectView) -> bool {
    let locked = view.my_pick.as_ref().is_some_and(|p| p.locked);
    locked || view.pickable.len() < 2
}

/// A strip portrait with the champion's win rate over its bottom edge.
fn strip_slot(state: &AppState, view: &ChampSelectView, champion_id: i64, highlight: bool) -> Div {
    let win_rate = (champion_id > 0)
        .then(|| view.meta.win_rate.get(&champion_id).copied())
        .flatten();
    div()
        .relative()
        .p(px(1.))
        .rounded(px(5.))
        .border_2()
        .border_color(if highlight {
            theme::ACCENT
        } else {
            gpui::transparent_black().into()
        })
        .child(if champion_id > 0 {
            champion_icon(
                state.champion_image(champion_id),
                &name_of(state, champion_id),
                STRIP_ICON,
            )
        } else {
            div()
                .size(STRIP_ICON)
                .flex()
                .items_center()
                .justify_center()
                .rounded(theme::RADIUS_SMALL)
                .bg(theme::SHADE7)
                .child(icon(icons::CS_HELMET, px(21.), theme::SHADE5))
                .into_any_element()
        })
        .children(win_rate.map(|wr| {
            div()
                .absolute()
                .left_0()
                .right_0()
                .bottom(px(-4.))
                .flex()
                .justify_center()
                .child(
                    tabular(div())
                        .px(px(2.))
                        .rounded(px(3.))
                        .bg(theme::alpha(theme::SHADE10, 0.7))
                        .text_size(theme::CAPTION)
                        .font_weight(theme::BOLD)
                        .text_color(if wr >= 0.5 { theme::WIN } else { theme::LOSS })
                        .child(format!("{:.0}%", wr * 100.)),
                )
        }))
}

fn strip_label(text: &'static str) -> Div {
    div()
        .text_size(theme::META)
        .font_weight(theme::SEMIBOLD)
        .text_color(theme::TEXT_SECONDARY)
        .child(text)
}

/// "Teammates (Click to trade)" and "Bench Champions (Click to swap)".
pub(super) fn strip(
    page: &ChampSelectPage,
    view: &ChampSelectView,
    cx: &Context<ChampSelectPage>,
) -> Div {
    let state = page.state.read(cx);
    let teammates = view.my_team.iter().enumerate().map(|(i, m)| {
        let trade = view
            .trades
            .iter()
            .find(|t| t.cell_id == m.cell_id && t.state.eq_ignore_ascii_case("AVAILABLE"))
            .is_some();
        let commands = state.commands.clone();
        let cell = m.cell_id;
        let name = name_of(state, m.champion_id);
        div()
            .id(("cs-teammate", i))
            .when(!m.is_local && trade, |d| {
                d.cursor_pointer()
                    .tooltip(tooltip(format!("Ask to trade for {name}")))
                    .on_click(move |_, _, _| commands.send(Command::RequestTrade(cell)))
            })
            .when(!m.is_local && !trade, |d| d.opacity(0.8))
            .child(strip_slot(state, view, m.champion_id, m.is_local))
            .into_any_element()
    });
    let bench = (0..BENCH_SLOTS).map(|i| {
        let Some(&id) = view.bench.get(i) else {
            return strip_slot(state, view, 0, false).into_any_element();
        };
        let commands = state.commands.clone();
        let name = name_of(state, id);
        div()
            .id(("cs-bench", i))
            .cursor_pointer()
            .tooltip(tooltip(format!("Swap for {name}")))
            .on_click(move |_, _, _| commands.send(Command::BenchSwap(id)))
            .child(strip_slot(state, view, id, false))
            .into_any_element()
    });
    div()
        .flex()
        .justify_between()
        .gap(theme::SPACE_4)
        .child(
            div()
                .flex()
                .flex_col()
                .gap(theme::SPACE_1)
                .child(strip_label("Teammates (Click to trade)"))
                .child(div().flex().gap(theme::SPACE_1).children(teammates)),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(theme::SPACE_1)
                .child(strip_label("Bench Champions (Click to swap)"))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(theme::SPACE_1)
                        .when(view.rerolls_remaining > 0, |d| {
                            d.child(
                                div()
                                    .id("cs-rerolls")
                                    .flex()
                                    .flex_col()
                                    .items_center()
                                    .mr(theme::SPACE_1)
                                    .tooltip(tooltip("Rerolls left"))
                                    .child(icon(icons::CS_SWAP, px(12.), theme::TEXT_SECONDARY))
                                    .child(
                                        tabular(div())
                                            .text_size(theme::MICRO)
                                            .text_color(theme::TEXT_SECONDARY)
                                            .child(view.rerolls_remaining.to_string()),
                                    ),
                            )
                        })
                        .children(bench),
                ),
        )
}

/// "Pick a Champion": one art card per offered champion with its win rate.
pub(super) fn pick_panel(
    page: &ChampSelectPage,
    view: &ChampSelectView,
    cx: &Context<ChampSelectPage>,
) -> Div {
    let state = page.state.read(cx);
    let focus = state.settings.champ_select.focus_window;
    let cards = view.pickable.iter().enumerate().map(|(i, &id)| {
        pick_card(
            state,
            i,
            id,
            view.meta.win_rate.get(&id).copied(),
            page.one_click,
        )
    });
    panel()
        .items_center()
        .gap(theme::SPACE_4)
        .pb(theme::SPACE_4)
        .bg(linear_gradient(
            180.,
            linear_color_stop(theme::mix(theme::SHADE8, theme::BLUE, 0.06), 0.),
            linear_color_stop(theme::SHADE8, 1.),
        ))
        .child(div().w_full().flex().justify_end().child(focus_toggle(
            &page.state,
            focus,
            "cs-focus",
            "Focus Riftlight",
        )))
        .child(
            div()
                .text_size(theme::TITLE)
                .font_weight(theme::SEMIBOLD)
                .text_color(theme::TEXT)
                .child("Pick a Champion"),
        )
        .child(
            div()
                .w_full()
                .flex()
                .justify_center()
                .gap(theme::SPACE_3)
                .children(cards),
        )
        .child(focus_toggle(
            &page.state,
            focus,
            "cs-focus-bottom",
            "Focus Riftlight in Champ Select",
        ))
}

fn pick_card(
    state: &AppState,
    index: usize,
    id: i64,
    win_rate: Option<f64>,
    one_click: bool,
) -> AnyElement {
    let name = name_of(state, id);
    let color = match win_rate {
        Some(wr) if wr >= 0.5 => theme::WIN,
        Some(_) => theme::LOSS,
        None => theme::TEXT_SECONDARY,
    };
    let commands = state.commands.clone();
    let art = match state.champion_loading_image(id) {
        Some(path) => sized_img(path)
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .object_fit(ObjectFit::Cover)
            .into_any_element(),
        None => div()
            .absolute()
            .top(px(100.))
            .left_0()
            .right_0()
            .flex()
            .justify_center()
            .child(champion_icon(state.champion_image(id), &name, px(64.)))
            .into_any_element(),
    };
    // Up to 270px wide; narrower when more cards than fit share the row.
    div()
        .id(("cs-aram-pick", index))
        .relative()
        .flex_1()
        .min_w_0()
        .max_w(px(270.))
        .h(px(325.))
        .overflow_hidden()
        .rounded(theme::RADIUS_CARD)
        .border_2()
        .border_color(theme::alpha(color, 0.35))
        .bg(theme::SHADE9)
        .cursor_pointer()
        .hover(|s| s.border_color(theme::ACCENT))
        .on_click(move |_, _, _| {
            commands.send(Command::ChampSelectAction {
                champion_id: id,
                complete: one_click,
            })
        })
        .child(art)
        .child(
            div()
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .flex()
                .flex_col()
                .items_center()
                .justify_end()
                .pb(theme::SPACE_6)
                .bg(linear_gradient(
                    180.,
                    linear_color_stop(theme::alpha(theme::SHADE10, 0.), 0.4),
                    linear_color_stop(
                        theme::alpha(theme::mix(theme::SHADE10, color, 0.25), 0.9),
                        1.,
                    ),
                ))
                .child(
                    div()
                        .text_size(theme::MICRO)
                        .font_weight(theme::BOLD)
                        .text_color(theme::TEXT)
                        .child(name.to_uppercase()),
                )
                .child(
                    tabular(div())
                        .text_size(theme::TITLE)
                        .font_weight(theme::BOLD)
                        .text_color(color)
                        .child(match win_rate {
                            Some(wr) => format!("{:.0}% WR", wr * 100.),
                            None => "-- WR".to_owned(),
                        }),
                ),
        )
        .into_any_element()
}
