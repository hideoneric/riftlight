//! The performance analysis panel of the match details page.
//!
//! It compares the player with Blitz.gg's average for the same champion,
//! role and rank (`Command::LoadBenchmark`). The scores and the win chance
//! numbers are Riftlight's own estimates (`rl_engine::match_analysis`), and
//! the info tooltip says so.
//!
//! Left: a score card with a 0 to 100 gauge, three bars and a Combat /
//! Farming switch. Right: Farming shows CS per minute against the average
//! with the weakest (or strongest) phase hatched; Combat shows the deaths
//! on a map sketch, starting with the most impactful one.

use gpui::{
    AnchoredPositionMode, Bounds, Context, Div, Entity, HighlightStyle, MouseButton, PathBuilder,
    Rgba, StyledText, anchored, div, fill, pattern_slash, point, prelude::*, px, size,
};
use rl_engine::match_analysis::{
    CombatAnalysis, FarmingAnalysis, LANE_PHASE_END, MID_GAME_END, combat, farming, score_label,
};
use rl_engine::profile::{
    Benchmark, BenchmarkKey, BenchmarkTier, MatchDetailView, MatchView, PlayerStats,
};

use crate::assets::icons;
use crate::components::{champion_icon, error_state, icon, rank_crest, skeleton, tabular, tooltip};
use crate::state::{AppState, BenchmarkState};
use crate::theme;
use crate::views::charts::{Band, Grid, Line, Plot, framed, nice_max, plot};
use crate::views::live_game::splash_art_faded;
use crate::views::match_detail::{AnalysisTab, MatchDetailPage};
use crate::views::match_row::format_duration;

/// Height of the panel body (score card and chart side).
const BODY_HEIGHT: f32 = 410.;

/// What the info tooltip says about the numbers.
const ESTIMATE_NOTE: &str = "Averages from Blitz.gg. Scores and win chances are Riftlight's \
                             estimates: 50 is the average, gold leads are converted with a \
                             simple model.";

/// Text with colored parts, for the headlines.
fn rich(parts: &[(String, Option<Rgba>)]) -> StyledText {
    let mut text = String::new();
    let mut highlights = Vec::new();
    for (part, color) in parts {
        let start = text.len();
        text.push_str(part);
        if let Some(color) = color {
            highlights.push((
                start..text.len(),
                HighlightStyle {
                    color: Some((*color).into()),
                    ..HighlightStyle::default()
                },
            ));
        }
    }
    StyledText::new(text).with_highlights(highlights)
}

fn plain(s: impl Into<String>) -> (String, Option<Rgba>) {
    (s.into(), None)
}

fn colored(s: impl Into<String>, c: Rgba) -> (String, Option<Rgba>) {
    (s.into(), Some(c))
}

/// Gauge and bar color of a score: green from the average (50) up.
fn score_color(score: u8) -> Rgba {
    if score >= 50 {
        theme::ONLINE
    } else {
        theme::TIER_4
    }
}

/// The benchmark key for the player.
pub(super) fn key_of(game: &MatchView, p: &PlayerStats, tier: BenchmarkTier) -> BenchmarkKey {
    let aram = game.is_aram();
    BenchmarkKey {
        champion_id: p.champion_id,
        role: if aram { None } else { p.role },
        aram,
        tier,
    }
}

/// The panel.
pub fn panel(
    page: &MatchDetailPage,
    game: &MatchView,
    index: usize,
    view: Option<&MatchDetailView>,
    state: &AppState,
    entity: &Entity<AppState>,
    cx: &Context<MatchDetailPage>,
) -> Div {
    let Some(p) = game.players.get(index) else {
        return div();
    };
    let key = key_of(game, p, page.tier);
    // `MatchDetailPage::ensure_benchmark` requests it.
    let bench_state = state.benchmarks.get(&key).cloned();
    let champion = state
        .champion_name(p.champion_id)
        .unwrap_or("this champion");
    let tier_color = theme::rank_colors(page.tier.name()).text;
    let group = format!("{} {champion}", page.tier.label());
    let top = div()
        .flex()
        .items_center()
        .gap(px(16.))
        .child(rank_menu(page, cx))
        .child(
            div()
                .flex_1()
                .text_size(theme::HEADING)
                .font_weight(theme::MEDIUM)
                .text_color(theme::TEXT)
                .child(rich(&[
                    plain("Your performance compared to other "),
                    colored(group.clone(), tier_color),
                    plain(" players"),
                ])),
        )
        .child(
            div()
                .id("match-analysis-info")
                .child(icon(icons::INFO, px(16.), theme::TEXT_HINT))
                .tooltip(tooltip(ESTIMATE_NOTE)),
        );

    let body = match bench_state {
        None | Some(BenchmarkState::Loading) => loading_body(),
        Some(BenchmarkState::Failed(error)) => {
            let retry = entity.clone();
            div()
                .h(px(BODY_HEIGHT))
                .flex()
                .items_center()
                .justify_center()
                .child(error_state(
                    "match-benchmark-retry",
                    format!("Could not load the {} averages: {error}", page.tier.label()),
                    move |_, _, cx| retry.update(cx, |s, cx| s.load_benchmark(key, cx)),
                ))
        }
        Some(BenchmarkState::Ready(None)) => div()
            .h(px(160.))
            .flex()
            .items_center()
            .justify_center()
            .text_size(theme::BODY)
            .text_color(theme::TEXT_SECONDARY)
            .child(format!(
                "Blitz.gg has no {group} games to compare with. Try another rank."
            )),
        Some(BenchmarkState::Ready(Some(bench))) => {
            let timeline = view.and_then(|v| v.timeline.as_ref());
            let farm = timeline.and_then(|t| farming(game, t, index, &bench));
            let fight = combat(game, timeline, index, &bench);
            let tab = page.analysis.unwrap_or(match (&farm, &fight) {
                (Some(f), Some(c)) if f.score < c.score => AnalysisTab::Farming,
                (Some(_), None) => AnalysisTab::Farming,
                _ => AnalysisTab::Combat,
            });
            let loading = view.is_none() && state.selected_match.loading;
            let right = match tab {
                AnalysisTab::Farming => match &farm {
                    Some(f) => farming_side(f, &group),
                    None if loading => loading_side(),
                    None => missing_side(
                        "CS per minute needs the match timeline, which is not available for this game.",
                    ),
                },
                AnalysisTab::Combat => match &fight {
                    Some(c) => combat_side(
                        page,
                        game,
                        c,
                        &bench,
                        &group,
                        tier_color,
                        p.deaths,
                        timeline.is_some(),
                        loading,
                        state,
                        cx,
                    ),
                    None => missing_side("No combat numbers for this game."),
                },
            };
            div()
                .flex()
                .gap(px(24.))
                .child(score_card(
                    page,
                    tab,
                    farm.as_ref(),
                    fight.as_ref(),
                    &group,
                    tier_color,
                    cx,
                ))
                .child(div().flex_1().min_w_0().child(right))
        }
    };

    div()
        .flex()
        .flex_col()
        .gap(px(14.))
        .p(px(24.))
        .bg(theme::SURFACE)
        .border_1()
        .border_color(theme::CARD_BORDER)
        .rounded(theme::RADIUS_CARD)
        .relative()
        .overflow_hidden()
        .children(
            // Mostly gone behind the chart, so bright art does not compete
            // with its lines.
            state
                .champion_splash_image(p.champion_id)
                .map(|path| splash_art_faded(path, 0.19, (0.3, 0.52), (0.18, 0.71))),
        )
        .child(div().relative().child(top))
        .child(div().relative().child(body))
}

/// Width of the Rank menu list.
const RANK_MENU_WIDTH: f32 = 184.;
/// Height of the Rank menu; it scrolls.
const RANK_MENU_HEIGHT: f32 = 318.;
/// Height of a row of the Rank menu.
const RANK_ROW: f32 = 36.;
/// Space above and below the scrollbar of the Rank menu, so it stays clear
/// of the round corners.
const RANK_MENU_INSET: f32 = 14.;
/// Width of the Rank button.
const RANK_BUTTON_WIDTH: f32 = 92.;

/// The "Rank" button and its menu of tiers, each with a crest in the tier
/// color. The list is centered under the button.
fn rank_menu(page: &MatchDetailPage, cx: &Context<MatchDetailPage>) -> Div {
    let open = page.tier_menu;
    let trigger = div()
        .id("match-rank")
        .w(px(RANK_BUTTON_WIDTH))
        .h(theme::CONTROL_HEIGHT)
        .flex()
        .items_center()
        .justify_center()
        .gap(px(14.))
        .rounded(theme::RADIUS_SMALL)
        .border_1()
        .border_color(theme::MENU_HOVER)
        .bg(if open {
            theme::MENU_HOVER
        } else {
            theme::RAISED
        })
        .text_size(theme::LABEL)
        .font_weight(theme::MEDIUM)
        .text_color(theme::TEXT)
        .cursor_pointer()
        .hover(|s| s.bg(theme::MENU_HOVER))
        .on_click(cx.listener(move |page, _, _, cx| {
            page.tier_menu = !open;
            let selected = BenchmarkTier::ALL.iter().position(|t| *t == page.tier);
            page.tier_scroll.scroll_to_item(selected.unwrap_or(0));
            cx.notify();
        }))
        .child("Rank")
        .child(icon(
            if open {
                icons::CARET_UP
            } else {
                icons::CARET_DOWN
            },
            px(16.),
            theme::TEXT,
        ));
    // The part of the list that shows, for the scrollbar.
    let content = BenchmarkTier::ALL.len() as f32 * RANK_ROW + 12.;
    let track = RANK_MENU_HEIGHT - 2. - 2. * RANK_MENU_INSET;
    let thumb = track * (RANK_MENU_HEIGHT - 2.) / content;
    let scrolled = -f32::from(page.tier_scroll.offset().y) / (content - RANK_MENU_HEIGHT + 2.);
    let bar = div()
        .absolute()
        .right(px(2.))
        .top(px(
            RANK_MENU_INSET + (track - thumb) * scrolled.clamp(0., 1.)
        ))
        .w(px(6.))
        .h(px(thumb))
        .rounded(px(3.))
        .bg(theme::RAISED);
    let list = div()
        .id("match-rank-list")
        .size_full()
        .overflow_y_scroll()
        .track_scroll(&page.tier_scroll)
        .p(px(6.))
        .pr(px(14.))
        .flex()
        .flex_col()
        .children(BenchmarkTier::ALL.into_iter().enumerate().map(|(i, tier)| {
            let selected = tier == page.tier;
            div()
                .id(("match-rank", i))
                .h(px(RANK_ROW))
                .flex_none()
                .flex()
                .items_center()
                .gap(px(10.))
                .px(px(8.))
                .rounded(px(6.))
                .text_size(theme::LABEL)
                .font_weight(theme::SEMIBOLD)
                .text_color(theme::TEXT)
                .cursor_pointer()
                .when(selected, |d| d.bg(theme::SHADE6))
                .hover(|s| s.bg(theme::SHADE6))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |page, _, _, cx| {
                        page.tier_menu = false;
                        page.tier = tier;
                        cx.notify();
                    }),
                )
                .child(rank_crest(
                    tier.name(),
                    px(18.),
                    theme::rank_colors(tier.name()).fill,
                ))
                .child(tier.name())
        }));
    let list = div()
        .occlude()
        .relative()
        .w(px(RANK_MENU_WIDTH))
        .h(px(RANK_MENU_HEIGHT))
        .bg(theme::SHADE9)
        .border_1()
        .border_color(theme::SHADE6)
        .rounded(px(16.))
        .shadow_lg()
        .child(list)
        .child(bar);
    div().relative().child(trigger).when(open, |d| {
        d.on_mouse_down_out(cx.listener(|page, _, _, cx| {
            page.tier_menu = false;
            cx.notify();
        }))
        .child(crate::components::page_popup(
            anchored()
                .position_mode(AnchoredPositionMode::Local)
                // The anchor sits under the trigger already.
                .position(point(
                    px((RANK_BUTTON_WIDTH - RANK_MENU_WIDTH) / 2.),
                    px(4.),
                ))
                .snap_to_window_with_margin(px(8.))
                .child(list),
        ))
    })
}

fn loading_body() -> Div {
    div()
        .flex()
        .gap(px(24.))
        .child(skeleton(px(302.), px(BODY_HEIGHT)))
        .child(div().flex_1().child(loading_side()))
}

fn loading_side() -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(12.))
        .child(skeleton(px(180.), px(18.)))
        .child(skeleton(px(560.), px(60.)))
        .child(skeleton(px(660.), px(290.)))
}

fn missing_side(text: &str) -> Div {
    div()
        .h(px(BODY_HEIGHT))
        .flex()
        .items_center()
        .justify_center()
        .text_size(theme::BODY)
        .text_color(theme::TEXT_SECONDARY)
        .child(text.to_owned())
}

// ---------------------------------------------------------------- score card

/// Size of the gauge's arc, and its stroke width.
const GAUGE_WIDTH: f32 = 124.;
const GAUGE_HEIGHT: f32 = 88.;
const GAUGE_STROKE: f32 = 9.;

/// A 230 degree gauge with the score in the middle. Ticks fill the space
/// between a lower score and the average, a small gap marks the average,
/// and a score above it glows with a spark at its end.
fn gauge(score: u8) -> Div {
    let color = score_color(score);
    let good = score >= 50;
    let value = f32::from(score.min(100));
    div()
        .relative()
        .w(px(GAUGE_WIDTH))
        .h(px(GAUGE_HEIGHT))
        .child(
            gpui::canvas(
                |_, _, _| {},
                move |bounds, _, window, _| {
                    let radius = (GAUGE_WIDTH - GAUGE_STROKE) / 2.;
                    let center = bounds.origin + point(px(GAUGE_WIDTH / 2.), px(GAUGE_WIDTH / 2.));
                    // A score's angle: 0 is at the bottom left, 50 on top.
                    let angle = |score: f32| (205. - 2.3 * score).to_radians();
                    let at = |score: f32, radius: f32| {
                        let angle = angle(score);
                        point(
                            center.x + px(radius * angle.cos()),
                            center.y - px(radius * angle.sin()),
                        )
                    };
                    let mut arc = |from: f32, to: f32, width: f32, color: Rgba| {
                        if to <= from {
                            return;
                        }
                        let steps = (to - from).ceil() as usize;
                        let mut path = PathBuilder::stroke(px(width));
                        path.move_to(at(from, radius));
                        for i in 1..=steps {
                            let score = from + (to - from) * i as f32 / steps as f32;
                            path.line_to(at(score, radius));
                        }
                        if let Ok(path) = path.build() {
                            window.paint_path(path, color);
                        }
                    };
                    let track = theme::MENU_HOVER;
                    // Half the gap at the average, in score points.
                    let gap = 0.5;
                    if good {
                        // The glow: wider and fainter strokes under the arc.
                        for i in 1..=6 {
                            let width = GAUGE_STROKE + 3. * i as f32;
                            arc(0., value, width, theme::alpha(color, 0.07));
                        }
                        arc(50. + gap, 100., GAUGE_STROKE, track);
                        arc(0., 50. - gap, GAUGE_STROKE, color);
                        arc(50. + gap, value, GAUGE_STROKE, color);
                    } else {
                        arc(50. + gap, 100., GAUGE_STROKE, track);
                        let mut tick = 49. - gap;
                        while tick > value {
                            arc(tick, tick + 1., GAUGE_STROKE, track);
                            tick -= 2.;
                        }
                        arc(0., value, GAUGE_STROKE, color);
                    }
                    if !good {
                        return;
                    }
                    // The spark: a soft light around a bright line that
                    // crosses the arc.
                    let end = at(value, radius);
                    for i in 1..=14 {
                        let r = px(2. * i as f32);
                        let quad = fill(
                            Bounds::centered_at(end, size(r * 2., r * 2.)),
                            theme::alpha(color, 0.03),
                        );
                        window.paint_quad(quad.corner_radii(r));
                    }
                    for (reach, width, alpha) in [(9., 3., 0.35), (7., 1.5, 0.95)] {
                        let mut spark = PathBuilder::stroke(px(width));
                        spark.move_to(at(value, radius - reach));
                        spark.line_to(at(value, radius + reach));
                        if let Ok(path) = spark.build() {
                            window.paint_path(path, theme::alpha(theme::TEXT, alpha));
                        }
                    }
                },
            )
            .size_full(),
        )
        .child(
            div()
                .absolute()
                .top_0()
                .left_0()
                .right_0()
                .h(px(115.))
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(36.))
                .font_weight(theme::BOLD)
                .text_color(theme::TEXT)
                .child(score.to_string()),
        )
}

/// One labelled bar of the score card. `marker` draws a tick at that
/// fraction (the average).
fn stat_bar(label: &str, value: String, fraction: f32, color: Rgba, marker: Option<f32>) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(6.))
        .child(
            div()
                .flex()
                .justify_between()
                .text_size(theme::BODY)
                .font_weight(theme::SEMIBOLD)
                .text_color(theme::TEXT)
                .child(label.to_owned())
                .child(tabular(div()).child(value)),
        )
        .child(
            div()
                .relative()
                .h(px(6.))
                .rounded(px(3.))
                .bg(theme::SHADE5)
                .child(
                    div()
                        .h_full()
                        .rounded(px(3.))
                        .bg(color)
                        .w(gpui::relative(fraction.clamp(0.0, 1.0))),
                )
                .when_some(marker, |d, m| {
                    d.child(
                        div()
                            .absolute()
                            .top(px(-3.))
                            .left(gpui::relative(m.clamp(0.0, 1.0)))
                            .w(px(2.))
                            .h(px(12.))
                            .bg(theme::TEXT),
                    )
                }),
        )
}

/// Bar color: that of a score of 50 at or above the average, else that of
/// a lower one.
fn vs(value: f64, expected: f64) -> Rgba {
    score_color(if value >= expected { 50 } else { 0 })
}

#[allow(clippy::too_many_arguments)]
/// The kill participation breakdown: how the player compares with the
/// average of `group`.
fn kp_breakdown(c: &CombatAnalysis, group: &str, tier_color: Rgba) -> Div {
    let relative = if c.expected_kill_participation > 0.0 {
        (c.kill_participation / c.expected_kill_participation - 1.0) * 100.0
    } else {
        0.0
    };
    let row = |label: String, value: String, color: Rgba| {
        div()
            .flex()
            .justify_between()
            .child(div().text_color(color).child(label))
            .child(tabular(div()).text_color(theme::TEXT).child(value))
    };
    div()
        .occlude()
        .flex()
        .flex_col()
        .gap(px(4.))
        .p(px(10.))
        .rounded(theme::RADIUS_SMALL)
        .bg(theme::SHADE9)
        .border_1()
        .border_color(theme::SHADE6)
        .shadow_lg()
        .text_size(theme::CAPTION)
        .font_weight(theme::SEMIBOLD)
        .child(div().mb(px(2.)).text_color(theme::TEXT).child(format!(
            "You did {:.0}% {} than the average {group}",
            relative.abs(),
            if relative >= 0.0 { "better" } else { "worse" }
        )))
        .child(row(
            format!("{group} Avg:"),
            format!("{:.0}%", c.expected_kill_participation * 100.0),
            tier_color,
        ))
        .child(row(
            "You:".to_owned(),
            format!("{:.0}%", c.kill_participation * 100.0),
            theme::TEXT,
        ))
}

fn score_card(
    page: &MatchDetailPage,
    tab: AnalysisTab,
    farm: Option<&FarmingAnalysis>,
    fight: Option<&CombatAnalysis>,
    group: &str,
    tier_color: Rgba,
    cx: &Context<MatchDetailPage>,
) -> Div {
    let (score, name, bars): (u8, &str, Vec<Div>) = match (tab, farm, fight) {
        (AnalysisTab::Farming, Some(f), _) => {
            let names = [
                "CS Gained - Lane Phase",
                "CS Gained - Mid Game",
                "CS Gained - Late Game",
            ];
            let scale = f.expected.iter().cloned().fold(1.0, f64::max) * 1.6;
            let bars = (0..3)
                .map(|i| {
                    stat_bar(
                        names[i],
                        f.phases[i].to_string(),
                        (f.phases[i] as f64 / scale) as f32,
                        score_color(f.score),
                        None,
                    )
                })
                .collect();
            (f.score, "Farming", bars)
        }
        (_, _, Some(c)) => {
            let damage = stat_bar(
                "Damage Dealt",
                crate::format::format_count(c.damage),
                (c.damage as f64 / (c.expected_damage * 2.0).max(1.0)) as f32,
                vs(c.damage as f64, c.expected_damage),
                None,
            );
            let per_death_expected = c.expected_damage / c.expected_deaths.max(1.0);
            let per_death = stat_bar(
                "Damage Dealt / Death",
                crate::format::format_count(c.damage_per_death),
                (c.damage_per_death as f64 / (per_death_expected * 2.0).max(1.0)) as f32,
                vs(c.damage_per_death as f64, per_death_expected),
                None,
            );
            let kp_note = format!(
                "Kill participation: you {:.0}%, {group} average about {:.0}%",
                c.kill_participation * 100.0,
                c.expected_kill_participation * 100.0
            );
            let kp = stat_bar(
                "Kill Participation",
                format!("{:.0}%", c.kill_participation * 100.0),
                c.kill_participation as f32,
                vs(c.kill_participation, c.expected_kill_participation),
                Some(c.expected_kill_participation as f32),
            );
            if page.breakdown {
                // The breakdown floats under the Kill Participation bar like
                // a tooltip and dims the bar above it.
                let tip = kp_breakdown(c, group, tier_color);
                let kp = div()
                    .relative()
                    .child(kp)
                    .child(crate::components::page_popup(
                        tip.absolute().top(px(34.)).left(px(-12.)).w(px(278.)),
                    ));
                (c.score, "Combat", vec![damage.opacity(0.25), kp, per_death])
            } else {
                let third = match c.ability_uses {
                    Some(uses) => stat_bar(
                        "Ability Uses",
                        uses.to_string(),
                        (uses as f64 / (c.expected_ability_uses * 2.0).max(1.0)) as f32,
                        vs(uses as f64, c.expected_ability_uses),
                        None,
                    ),
                    None => {
                        div().child(div().id("analysis-kp").tooltip(tooltip(kp_note)).child(kp))
                    }
                };
                (c.score, "Combat", vec![damage, per_death, third])
            }
        }
        _ => (0, "Combat", Vec::new()),
    };
    let switch = |id: &'static str, glyph: &'static str, label: &'static str, this: AnalysisTab| {
        let active = this == tab;
        div()
            .id(id)
            .flex()
            .items_center()
            .gap(px(5.))
            .cursor_pointer()
            .text_size(theme::META)
            .font_weight(theme::MEDIUM)
            .text_color(if active {
                theme::TEXT
            } else {
                theme::TEXT_HINT
            })
            .hover(|s| s.text_color(theme::TEXT))
            .on_click(cx.listener(move |page, _, _, cx| {
                page.analysis = Some(this);
                cx.notify();
            }))
            .child(icon(
                glyph,
                px(14.),
                if active {
                    theme::TEXT
                } else {
                    theme::TEXT_HINT
                },
            ))
            .child(label)
    };
    div()
        .w(px(302.))
        .flex_none()
        .flex()
        .flex_col()
        .gap(px(16.))
        .child(
            div()
                .min_h(px(BODY_HEIGHT))
                .pb(px(16.))
                .flex()
                .flex_col()
                .items_center()
                .px(px(24.))
                .pt(px(20.))
                .bg(theme::SHADE8)
                .border_1()
                .border_color(theme::CARD_BORDER)
                .rounded(theme::RADIUS_CARD)
                .child(
                    div()
                        .text_size(theme::CAPTION)
                        .font_weight(theme::BOLD)
                        .text_color(theme::TEXT_HINT)
                        .child("ESTIMATED SCORE"),
                )
                .child(div().mt(px(14.)).child(gauge(score)))
                .child(
                    div()
                        .mt(px(14.))
                        .text_size(px(22.))
                        .font_weight(theme::SEMIBOLD)
                        .text_color(theme::TEXT)
                        .child(name),
                )
                .child(
                    div()
                        .mt(px(8.))
                        .text_size(theme::TAB)
                        .text_color(theme::TEXT_HINT)
                        .child(score_label(score)),
                )
                .child(
                    div()
                        .w_full()
                        .mt(px(22.))
                        .flex()
                        .flex_col()
                        .gap(px(16.))
                        .children(bars),
                ),
        )
        .child(
            div()
                .flex()
                .justify_center()
                .gap(px(22.))
                .child(switch(
                    "analysis-combat",
                    icons::COMBAT,
                    "Combat",
                    AnalysisTab::Combat,
                ))
                .child(switch(
                    "analysis-farming",
                    icons::CS_HELMET,
                    "Farming",
                    AnalysisTab::Farming,
                )),
        )
}

// ---------------------------------------------------------------- farming

fn phase_name(from: i64) -> &'static str {
    if from < LANE_PHASE_END {
        "lane phase"
    } else if from < MID_GAME_END {
        "mid game"
    } else {
        "late game"
    }
}

fn side_title(text: &str) -> Div {
    div()
        .text_size(theme::HEADING)
        .text_color(theme::TEXT_LABEL)
        .child(text.to_owned())
}

fn headline(text: StyledText) -> Div {
    div()
        .text_size(px(24.))
        .font_weight(theme::SEMIBOLD)
        .line_height(px(32.))
        .text_color(theme::TEXT)
        .child(text)
}

fn farming_side(f: &FarmingAnalysis, group: &str) -> Div {
    let (from, to, gap) = f.key_window;
    let gold = f.key_gold().abs();
    let chance = format!("{:.1}%", f.key_win_chance().abs() * 100.0);
    let phase = phase_name(from);
    let text = if gap < 0 {
        rich(&[
            plain(format!("Low {phase} farming. You missed ")),
            colored(format!("{gold} gold"), theme::YELLOW),
            plain(format!(
                " worth of minions ({}) lowering your chance to win by ",
                gap.abs()
            )),
            colored(chance, theme::YELLOW),
            plain("."),
        ])
    } else {
        rich(&[
            plain(format!("Strong {phase} farming. You earned ")),
            colored(format!("{gold} gold"), theme::YELLOW),
            plain(format!(
                " more from minions ({gap}) than average, raising your chance to win by "
            )),
            colored(chance, theme::YELLOW),
            plain("."),
        ])
    };
    // Round the end up to an even minute so the labels sit on the grid.
    let last = (f.cs.last().map_or(2, |p| p.minute).max(2) + 1) / 2 * 2;
    let max =
        f.cs.iter()
            .chain(&f.benchmark)
            .map(|p| p.value)
            .fold(0.0, f64::max);
    let (top, step) = nice_max(max, 7);
    let green = theme::rank_colors("EMERALD").text;
    let hatch = if gap < 0 { theme::LOSS } else { green };
    let pts = |s: &[rl_engine::match_analysis::SeriesPoint]| -> Vec<(f64, f64)> {
        s.iter().map(|p| (p.minute as f64, p.value)).collect()
    };
    let chart = plot(Plot {
        lines: vec![
            Line {
                points: pts(&f.benchmark),
                color: green,
                width: 2.0,
                area: Some(gpui::linear_gradient(
                    180.,
                    gpui::linear_color_stop(theme::alpha(green, 0.25), 0.),
                    gpui::linear_color_stop(theme::alpha(green, 0.0), 1.),
                )),
                dot: 0.0,
                dashed: false,
            },
            Line::stroke(pts(&f.cs), theme::TEXT, 2.0),
        ],
        bands: vec![Band {
            from: from as f64,
            to: to as f64,
            fill: pattern_slash(theme::alpha(hatch, 0.18).into(), 1.0, 5.0),
        }],
        x: (0.0, last as f64),
        y: (0.0, top),
        grid_rows: 8,
        grid: Grid::Dashed,
        ticks: Vec::new(),
        markers: Vec::new(),
    });
    let y_labels = (0..=7)
        .rev()
        .map(|i| format!("{}", (i as f64 * step) as i64))
        .collect();
    let x_labels = (0..=last).step_by(2).map(|m| m.to_string()).collect();
    let legend = |color: Rgba, text: String| {
        div()
            .flex()
            .items_center()
            .gap(px(5.))
            .child(div().w(px(12.)).h(px(8.)).rounded_full().bg(color))
            .child(text)
    };
    div()
        .flex()
        .flex_col()
        .gap(px(8.))
        .child(side_title("Farming/CS Performance"))
        .child(headline(text))
        .child(
            div()
                .flex()
                .justify_end()
                .gap(px(14.))
                .text_size(theme::META)
                .font_weight(theme::MEDIUM)
                .text_color(theme::TEXT)
                .child(legend(
                    green,
                    format!("{} CS", group.split(' ').next().unwrap_or("")),
                ))
                .child(legend(theme::TEXT, "Your CS".to_owned())),
        )
        .child(framed(
            chart,
            y_labels,
            x_labels,
            px(236.),
            px(32.),
            |label| {
                label
                    .text_size(theme::MICRO)
                    .font_weight(theme::BOLD)
                    .text_color(theme::alpha(theme::SHADE3, 0.75))
            },
        ))
        .child(
            div()
                .flex()
                .justify_center()
                .pl(px(32.))
                .text_size(theme::META)
                .text_color(theme::TEXT_HINT)
                .child("CS at every minute of the game"),
        )
}

// ---------------------------------------------------------------- combat

/// Summoner's Rift and Howling Abyss map size in game units.
fn map_size(game: &MatchView) -> f64 {
    if game.is_aram() { 12_988.0 } else { 14_870.0 }
}

#[allow(clippy::too_many_arguments)]
fn combat_side(
    page: &MatchDetailPage,
    game: &MatchView,
    c: &CombatAnalysis,
    bench: &Benchmark,
    group: &str,
    tier_color: Rgba,
    p_deaths: i64,
    has_timeline: bool,
    loading: bool,
    state: &AppState,
    cx: &Context<MatchDetailPage>,
) -> Div {
    let deaths = c.deaths.len() as i64;
    let expected = c.expected_deaths.round() as i64;
    let diff = deaths - expected;
    let shown_deaths = if has_timeline { deaths } else { p_deaths };
    let diff = if has_timeline {
        diff
    } else {
        p_deaths - expected
    };
    let text = rich(&[
        plain(format!("You died {shown_deaths} time(s), ")),
        colored(diff.abs().to_string(), theme::YELLOW),
        plain(if diff > 0 {
            " more than the average "
        } else {
            " less than the average "
        }),
        colored(group.to_owned(), tier_color),
        plain(format!(
            " ({:.0}) in a game this long.",
            bench.deaths * game.minutes() / bench.minutes.max(1.0)
        )),
    ]);
    let map = if loading {
        div().child(skeleton(px(660.), px(290.)))
    } else if !has_timeline {
        div()
            .h(px(290.))
            .flex()
            .items_center()
            .justify_center()
            .text_size(theme::BODY)
            .text_color(theme::TEXT_SECONDARY)
            .child("Death locations need the match timeline, which is not available.")
    } else if c.deaths.is_empty() {
        div()
            .h(px(290.))
            .flex()
            .items_center()
            .justify_center()
            .text_size(theme::BODY)
            .text_color(theme::TEXT_SECONDARY)
            .child("No deaths this game.")
    } else {
        death_map(page, game, c, state, cx)
    };
    div()
        .flex()
        .flex_col()
        .gap(px(8.))
        .child(side_title("Deaths Performance"))
        .child(headline(text))
        .child(div().mt(px(6.)).child(map))
}

fn death_map(
    page: &MatchDetailPage,
    game: &MatchView,
    c: &CombatAnalysis,
    state: &AppState,
    cx: &Context<MatchDetailPage>,
) -> Div {
    let impactful = c.most_impactful().unwrap_or(0);
    let current = page.death.unwrap_or(impactful).min(c.deaths.len() - 1);
    let death = &c.deaths[current];
    let size = map_size(game);
    let (w, h) = (268.0f32, 268.0f32);
    let marker = death.position.map(|(x, y)| {
        let fx = (x as f64 / size).clamp(0.03, 0.97) as f32;
        let fy = 1.0 - (y as f64 / size).clamp(0.03, 0.97) as f32;
        let killer = death.killer.and_then(|k| game.players.get(k));
        let picture = match killer {
            Some(k) => champion_icon(
                state.champion_image(k.champion_id),
                state.champion_name(k.champion_id).unwrap_or(""),
                px(26.),
            ),
            None => div().size(px(26.)).into_any_element(),
        };
        div()
            .absolute()
            .left(px(fx * w - 15.))
            .top(px(fy * h - 15.))
            .size(px(30.))
            .rounded_full()
            .border_2()
            .border_color(theme::LOSS)
            .overflow_hidden()
            .child(picture)
    });
    let title = format!(
        "{}{}: {} @{}",
        if current == impactful {
            "Most Impactful Death"
        } else {
            "Death"
        },
        "",
        if death.solo { "Solo Killed" } else { "Killed" },
        format_duration(death.timestamp_ms / 1000)
    );
    let info = div()
        .flex()
        .flex_col()
        .gap(px(2.))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(4.))
                .text_size(theme::META)
                .font_weight(theme::BOLD)
                .text_color(theme::TEXT)
                .child(icon(icons::TRIANGLE, px(12.), theme::TEXT))
                .child(title),
        )
        .child(
            div()
                .text_size(px(20.))
                .line_height(px(26.))
                .font_weight(theme::SEMIBOLD)
                .text_color(theme::PRIMARY)
                .child(format!("-{} Gold Swing", death.gold_swing)),
        )
        .child(
            div()
                .text_size(theme::META)
                .font_weight(theme::BOLD)
                .text_color(theme::TEXT)
                .child(format!(
                    "{:.1}% Win Probability Change (estimate)",
                    death.win_chance * 100.0
                )),
        )
        .child(
            div()
                .id("death-details")
                .flex()
                .items_center()
                .gap(px(4.))
                .text_size(theme::META)
                .font_weight(theme::BOLD)
                .text_color(theme::TEXT)
                .cursor_pointer()
                .on_click(cx.listener(|page, _, _, cx| {
                    page.death_details = !page.death_details;
                    cx.notify();
                }))
                .child(icon(
                    if page.death_details {
                        icons::CARET_DOWN
                    } else {
                        icons::CARET_RIGHT
                    },
                    px(14.),
                    theme::TEXT,
                ))
                .child("Death Details Breakdown"),
        )
        .when(page.death_details, |d| {
            let assist_gold = death.gold_swing - death.kill_gold;
            let killer = death
                .killer
                .and_then(|k| game.players.get(k))
                .map(|k| ("Killed by", k.game_name.clone()));
            let assists = (assist_gold > 0).then(|| ("Assist gold", assist_gold.to_string()));
            let rows = killer
                .into_iter()
                .chain([("Kill gold", death.kill_gold.to_string())])
                .chain(assists);
            d.children(rows.map(|(label, value)| {
                div()
                    .flex()
                    .justify_between()
                    .gap(px(12.))
                    .pl(px(18.))
                    .text_size(theme::META)
                    .child(div().text_color(theme::TEXT_LABEL).child(label))
                    .child(div().text_color(theme::TEXT).child(value))
            }))
        });
    let count = c.deaths.len();
    let nav = |id: &'static str, glyph: &'static str, to: usize, enabled: bool| {
        div()
            .id(id)
            .w(px(34.))
            .h(px(26.))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(4.))
            .bg(theme::BAR_TRACK)
            .when(enabled, |d| {
                d.cursor_pointer()
                    .hover(|s| s.bg(theme::SHADE5))
                    .on_click(cx.listener(move |page, _, _, cx| {
                        page.death = Some(to);
                        cx.notify();
                    }))
            })
            .child(icon(
                glyph,
                px(17.),
                if enabled {
                    theme::TEXT_HINT
                } else {
                    theme::alpha(theme::TEXT_HINT, 0.4)
                },
            ))
    };
    div()
        .flex()
        .flex_col()
        .gap(px(8.))
        .child(
            div()
                .relative()
                .h(px(h + 22.))
                .rounded(theme::RADIUS_CARD)
                .border_1()
                .border_color(theme::SHADE5)
                .bg(theme::SHADE8)
                .overflow_hidden()
                .child(
                    div()
                        .absolute()
                        .top(px(11.))
                        .left(px(11.))
                        .w(px(w))
                        .h(px(h))
                        .child(map_sketch())
                        .children(marker),
                )
                .child(div().absolute().top(px(14.)).right(px(16.)).child(info)),
        )
        .child(
            div()
                .flex()
                .justify_end()
                .gap(px(8.))
                .text_size(theme::META)
                .text_color(theme::TEXT_LABEL)
                .child(
                    div()
                        .h(px(26.))
                        .flex()
                        .items_center()
                        .child("View Deaths This Game"),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(6.))
                        .child(
                            div()
                                .flex()
                                .gap(px(4.))
                                .child(nav(
                                    "death-prev",
                                    icons::CHEVRON_LEFT,
                                    current.saturating_sub(1),
                                    current > 0,
                                ))
                                .child(nav(
                                    "death-next",
                                    icons::CHEVRON_RIGHT,
                                    (current + 1).min(count - 1),
                                    current + 1 < count,
                                )),
                        )
                        // One dash per death, the shown one lit.
                        .child(div().w(px(72.)).px(px(4.)).flex().gap(px(2.)).children(
                            (0..count).map(|i| {
                                div()
                                    .flex_1()
                                    .h(px(2.))
                                    .rounded(px(1.))
                                    .bg(if i == current {
                                        theme::TEXT
                                    } else {
                                        theme::SHADE4
                                    })
                            }),
                        )),
                ),
        )
}

/// A plain map sketch: the outline, the river and the three lanes.
fn map_sketch() -> gpui::AnyElement {
    gpui::canvas(
        |_, _, _| {},
        |bounds, _, window, _| {
            let o = bounds.origin;
            let (w, h) = (bounds.size.width, bounds.size.height);
            let at = |fx: f32, fy: f32| point(o.x + w * fx, o.y + h * fy);
            let color = theme::alpha(theme::SHADE4, 0.8);
            let mut edge = PathBuilder::stroke(px(1.));
            edge.move_to(at(0.0, 0.0));
            edge.line_to(at(1.0, 0.0));
            edge.line_to(at(1.0, 1.0));
            edge.line_to(at(0.0, 1.0));
            edge.close();
            if let Ok(path) = edge.build() {
                window.paint_path(path, theme::alpha(theme::SHADE5, 0.8));
            }
            for (fx, fy, base) in [(0.08, 0.92, theme::BLUE), (0.92, 0.08, theme::RED)] {
                let r = w * 0.05;
                let c = at(fx, fy);
                let mut dot = PathBuilder::fill();
                dot.move_to(point(c.x + r, c.y));
                dot.arc_to(point(r, r), px(0.), false, false, point(c.x - r, c.y));
                dot.arc_to(point(r, r), px(0.), false, false, point(c.x + r, c.y));
                dot.close();
                if let Ok(path) = dot.build() {
                    window.paint_path(path, theme::alpha(base, 0.5));
                }
            }
            let mut lanes = PathBuilder::stroke(px(2.));
            // Top lane, bottom lane, mid lane.
            lanes.move_to(at(0.08, 0.92));
            lanes.line_to(at(0.08, 0.08));
            lanes.line_to(at(0.92, 0.08));
            lanes.move_to(at(0.08, 0.92));
            lanes.line_to(at(0.92, 0.92));
            lanes.line_to(at(0.92, 0.08));
            lanes.move_to(at(0.08, 0.92));
            lanes.line_to(at(0.92, 0.08));
            if let Ok(path) = lanes.build() {
                window.paint_path(path, color);
            }
            let mut river = PathBuilder::stroke(px(1.)).dash_array(&[px(4.), px(4.)]);
            river.move_to(at(0.2, 0.2));
            river.line_to(at(0.8, 0.8));
            if let Ok(path) = river.build() {
                window.paint_path(path, theme::alpha(theme::BLUE, 0.35));
            }
        },
    )
    .size_full()
    .into_any_element()
}
