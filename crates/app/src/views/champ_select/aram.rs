//! ARAM and ARAM Mayhem: the teammates and bench strip, and the "Pick a
//! Champion" panel while the player chooses between offered champions.

use std::collections::HashMap;

use gpui::{
    AnyElement, Context, Div, IntoElement, ObjectFit, div, linear_color_stop, linear_gradient,
    prelude::*, px,
};
use rl_engine::blitz::{MetaQuery, MetaRows};
use rl_engine::champ_select::SelectMode;
use rl_engine::ddragon::ImageKind;
use rl_engine::stats::TierGrade;
use rl_engine::{ChampSelectView, Command};

use super::{ChampSelectPage, focus_toggle, name_of, panel};
use crate::assets::icons;
use crate::components::{champion_icon, icon, tabular, tooltip};
use crate::game_art;
use crate::sized_image::sized_img;
use crate::state::AppState;
use crate::theme;
use crate::views::GameMode;
use crate::views::backdrop::card_landscape;
use crate::views::stats_common::{self as common, tier_shield_on_icon};
use crate::views::tier_list::table_of;

/// Size of a strip portrait.
const STRIP_ICON: gpui::Pixels = px(42.);
/// Size of a strip slot with its frame.
const STRIP_SLOT: gpui::Pixels = px(48.);
/// Bench slots in the client.
const BENCH_SLOTS: usize = 10;

/// True once the builds replace the pick panel: when no choice is offered
/// or the pick is locked.
pub(super) fn show_builds(view: &ChampSelectView) -> bool {
    let locked = view.my_pick.as_ref().is_some_and(|p| p.locked);
    locked || view.pickable.len() < 2
}

/// The tiers of the strip's champions, from the mode's tier list.
fn tiers(
    page: &ChampSelectPage,
    view: &ChampSelectView,
    cx: &mut Context<ChampSelectPage>,
) -> HashMap<i64, TierGrade> {
    let mode = match view.mode {
        SelectMode::AramMayhem => GameMode::AramMayhem,
        _ => GameMode::Aram,
    };
    let state = page.state.read(cx);
    let query = MetaQuery::new(table_of(mode), state.meta_rank, state.meta_region);
    let meta = common::request(&page.state, query, cx);
    match common::ready(&meta).map(|(stats, _)| &stats.rows) {
        Some(MetaRows::Champions(rows)) => rows
            .iter()
            .map(|r| (r.champion_id, common::grade(r.tier)))
            .collect(),
        Some(MetaRows::Tiers(rows)) => rows
            .iter()
            .map(|r| (r.champion_id, common::grade(r.tier)))
            .collect(),
        _ => HashMap::new(),
    }
}

/// What the strip shows on its portraits.
struct StripLook<'a> {
    state: &'a AppState,
    view: &'a ChampSelectView,
    tiers: HashMap<i64, TierGrade>,
    /// Win rates instead of tier shields.
    rates: bool,
}

impl StripLook<'_> {
    /// A 48px framed portrait in its tier color, with the tier shield or
    /// the win rate over its bottom edge. Champion 0 draws an empty slot.
    fn slot(&self, champion_id: i64, own: bool) -> Div {
        let tier = self.tiers.get(&champion_id).copied();
        let frame = match tier {
            _ if own => theme::YELLOW,
            Some(tier) => theme::tier_color(tier),
            None => theme::SHADE6,
        };
        let portrait = if champion_id > 0 {
            champion_icon(
                self.state.champion_image(champion_id),
                &name_of(self.state, champion_id),
                STRIP_ICON,
            )
        } else {
            icon(icons::CS_HELMET, px(24.), theme::SHADE5).into_any_element()
        };
        let label = if champion_id <= 0 {
            None
        } else if self.rates {
            let rate = self.view.meta.win_rate.get(&champion_id);
            rate.map(|&wr| rate_label(wr).into_any_element())
        } else {
            tier.map(|t| tier_shield_on_icon(t, 15.).into_any_element())
        };
        div()
            .relative()
            .flex_none()
            .size(STRIP_SLOT)
            // gpui paints a border after the children, so the frame is its
            // own element and the label comes after it.
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .size_full()
                    .rounded(px(6.))
                    .border_2()
                    .border_color(theme::alpha(frame, 0.85))
                    .bg(theme::alpha(theme::SHADE10, 0.6))
                    .child(portrait),
            )
            .children(label.map(|label| {
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .bottom(if self.rates { px(-4.) } else { px(-13.) })
                    .flex()
                    .justify_center()
                    .child(label)
            }))
    }
}

fn rate_label(win_rate: f64) -> Div {
    tabular(div())
        .px(px(2.))
        .rounded(px(3.))
        .bg(theme::alpha(theme::SHADE10, 0.7))
        .text_size(theme::CAPTION)
        .font_weight(theme::BOLD)
        .text_color(if win_rate >= 0.5 {
            theme::WIN
        } else {
            theme::LOSS
        })
        .child(format!("{:.0}%", win_rate * 100.))
}

/// The switch left of the bench: a shield for tiers, "%" for win rates.
fn strip_switch(rates: bool, cx: &Context<ChampSelectPage>) -> Div {
    let color = |on: bool| {
        if on { theme::TEXT } else { theme::TEXT_HINT }
    };
    let choice = |id: &'static str, value: bool, tip: &'static str| {
        div()
            .id(id)
            .flex()
            .items_center()
            .justify_center()
            .size(px(22.))
            .rounded(px(4.))
            .cursor_pointer()
            .hover(|s| s.bg(theme::SHADE6))
            .tooltip(tooltip(tip))
            .on_click(cx.listener(move |page, _, _, cx| {
                page.strip_rates = value;
                cx.notify();
            }))
    };
    div()
        .flex()
        .flex_col()
        .gap(px(2.))
        .child(
            choice("cs-strip-tiers", false, "Show tiers").child(
                div()
                    .relative()
                    .flex()
                    .justify_center()
                    .child(icon(icons::TIER_SHIELD_SMALL, px(15.), color(!rates)))
                    .child(div().absolute().top(px(2.)).child(icon(
                        icons::STAR,
                        px(7.),
                        theme::SHADE9,
                    ))),
            ),
        )
        .child(
            choice("cs-strip-rates", true, "Show win rates")
                .text_size(theme::LABEL)
                .font_weight(theme::SEMIBOLD)
                .text_color(color(rates))
                .child("%"),
        )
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
    cx: &mut Context<ChampSelectPage>,
) -> Div {
    let tiers = tiers(page, view, cx);
    let state = page.state.read(cx);
    let look = StripLook {
        state,
        view,
        tiers,
        rates: page.strip_rates,
    };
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
            .child(look.slot(m.champion_id, m.is_local))
            .into_any_element()
    });
    let bench = (0..BENCH_SLOTS).map(|i| {
        let Some(&id) = view.bench.get(i) else {
            return look.slot(0, false).into_any_element();
        };
        let commands = state.commands.clone();
        let name = name_of(state, id);
        div()
            .id(("cs-bench", i))
            .cursor_pointer()
            .tooltip(tooltip(format!("Swap for {name}")))
            .on_click(move |_, _, _| commands.send(Command::BenchSwap(id)))
            .child(look.slot(id, false))
            .into_any_element()
    });
    let rerolls = (view.rerolls_remaining > 0).then(|| {
        div()
            .id("cs-rerolls")
            .flex()
            .items_center()
            .gap(theme::SPACE_1)
            .tooltip(tooltip("Rerolls left"))
            .child(icon(icons::REFRESH, px(11.), theme::TEXT_SECONDARY))
            .child(
                tabular(div())
                    .text_size(theme::META)
                    .font_weight(theme::SEMIBOLD)
                    .text_color(theme::TEXT_SECONDARY)
                    .child(view.rerolls_remaining.to_string()),
            )
    });
    div()
        .flex()
        .justify_between()
        .gap(theme::SPACE_4)
        // Room for the shields, which hang below the slots.
        .when(!look.tiers.is_empty(), |d| d.pb(px(12.)))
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
                .items_end()
                .gap(px(6.))
                .child(strip_switch(look.rates, cx))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(theme::SPACE_1)
                        .child(
                            div()
                                .flex()
                                .justify_between()
                                .child(strip_label("Bench Champions (Click to swap)"))
                                .children(rerolls),
                        )
                        .child(div().flex().gap(theme::SPACE_1).children(bench)),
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
    let art = state.image(ImageKind::ClientAsset, game_art::ABYSS_LANDSCAPE);
    panel()
        .items_center()
        .children(art.map(|path| card_landscape(path, px(-260.), false)))
        .child(
            div()
                .absolute()
                .top(theme::SPACE_3)
                .right(theme::SPACE_3)
                .child(focus_toggle(
                    &page.state,
                    focus,
                    "cs-focus",
                    "Focus Riftlight",
                )),
        )
        .child(
            div()
                .pt(px(26.))
                .text_size(px(22.))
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
        .child(div().py(theme::SPACE_3).child(focus_toggle(
            &page.state,
            focus,
            "cs-focus-bottom",
            "Focus Riftlight in Champ Select",
        )))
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
    let art = match state.champion_centered_splash(id) {
        Some(path) => sized_img(path)
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .rounded(theme::RADIUS_INNER)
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
    // Up to 272px wide with the frame; narrower when more cards than fit
    // share the row.
    div()
        .id(("cs-aram-pick", index))
        .flex()
        .flex_1()
        .min_w_0()
        .max_w(px(272.))
        .h(px(333.))
        .p(px(4.))
        .rounded(theme::RADIUS_CARD)
        .border_2()
        .border_color(theme::alpha(color, 0.35))
        .cursor_pointer()
        .hover(|s| s.border_color(theme::ACCENT))
        .on_click(move |_, _, _| {
            commands.send(Command::ChampSelectAction {
                champion_id: id,
                complete: one_click,
            })
        })
        .child(
            div()
                .relative()
                .flex_1()
                .min_w_0()
                .h_full()
                .overflow_hidden()
                .rounded(theme::RADIUS_INNER)
                .bg(theme::SHADE9)
                .child(art)
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .rounded(theme::RADIUS_INNER)
                        .flex()
                        .flex_col()
                        .items_center()
                        .justify_end()
                        .pb(px(42.))
                        .gap(theme::SPACE_1)
                        // Dark at the top, with more of the win rate's
                        // color towards the text.
                        .bg(linear_gradient(
                            180.,
                            linear_color_stop(theme::alpha(theme::SHADE10, 0.3), 0.),
                            linear_color_stop(
                                theme::alpha(theme::mix(theme::SHADE10, color, 0.18), 0.88),
                                1.,
                            ),
                        ))
                        .child(
                            div()
                                .text_size(theme::META)
                                .font_weight(theme::BOLD)
                                .text_color(theme::TEXT)
                                .child(name.to_uppercase()),
                        )
                        .child(
                            tabular(div())
                                .text_size(px(22.))
                                .font_weight(theme::SEMIBOLD)
                                .text_color(color)
                                .child(match win_rate {
                                    Some(wr) => format!("{:.0}% WR", wr * 100.),
                                    None => "-- WR".to_owned(),
                                }),
                        ),
                ),
        )
        .into_any_element()
}
