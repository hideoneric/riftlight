//! The Timeline, Graphs and Win Probability tabs. All three need the
//! match timeline; without it they say so.

use gpui::{Context, Div, Rgba, div, linear_color_stop, linear_gradient, prelude::*, px};
use rl_engine::match_analysis::{team_gold_lead, win_probability};
use rl_engine::profile::{EventKind, MatchTimeline, MatchView};

use crate::components::{avatar, champion_icon, item_icon, tabular, tooltip};
use crate::state::AppState;
use crate::theme;
use crate::views::charts::{Bar, Grid, Line, Plot, bar_chart, framed, grid, nice_max, plot};
use crate::views::match_detail::scoreboard::team_color;
use crate::views::match_detail::stats::short_number;
use crate::views::match_detail::{GraphKind, MatchDetailPage, inner_panel};
use crate::views::match_row::format_duration;

/// Shown when the game has no timeline.
fn no_timeline() -> Div {
    div()
        .h(px(240.))
        .flex()
        .items_center()
        .justify_center()
        .text_size(theme::BODY)
        .text_color(theme::TEXT_SECONDARY)
        .child("The timeline of this game is not available.")
}

// ---------------------------------------------------------------- timeline

/// The Timeline tab: the player's kills, deaths, assists, wards and
/// objectives in time order.
pub fn timeline_tab(
    game: &MatchView,
    index: usize,
    timeline: Option<&MatchTimeline>,
    state: &AppState,
) -> Div {
    let Some(timeline) = timeline else {
        return no_timeline();
    };
    let face = |i: usize| -> gpui::AnyElement {
        match game.players.get(i) {
            Some(p) => champion_icon(
                state.champion_image(p.champion_id),
                state.champion_name(p.champion_id).unwrap_or(""),
                px(24.),
            ),
            None => div().size(px(24.)).into_any_element(),
        }
    };
    let name = |i: usize| {
        game.players
            .get(i)
            .map_or(String::new(), |p| p.game_name.clone())
    };
    let hint = |s: &str| div().text_color(theme::TEXT_HINT).child(s.to_owned());
    let strong = |s: String| div().text_color(theme::TEXT).child(s);
    let entries: Vec<(i64, bool, Div)> = timeline
        .events
        .iter()
        .filter_map(|e| {
            let line = div().flex().items_center().gap(px(8.)).child(face(index));
            let (bad, line) = match &e.kind {
                EventKind::Kill {
                    killer,
                    victim,
                    assists,
                    ..
                } => {
                    if *victim == index {
                        let line = match killer {
                            Some(k) => div()
                                .flex()
                                .items_center()
                                .gap(px(8.))
                                .child(face(*k))
                                .child(strong(name(*k)))
                                .child(hint("killed"))
                                .child(strong("you".to_owned())),
                            None => line.child(strong("Executed".to_owned())),
                        };
                        (true, line)
                    } else if *killer == Some(index) {
                        (
                            false,
                            line.child(hint("Killed"))
                                .child(strong(name(*victim)))
                                .child(face(*victim)),
                        )
                    } else if assists.contains(&index) {
                        (
                            false,
                            line.child(strong("Assisted with".to_owned()))
                                .child(hint("killing"))
                                .child(strong(name(*victim)))
                                .child(face(*victim)),
                        )
                    } else {
                        return None;
                    }
                }
                EventKind::WardPlaced { player, ward_type } if *player == index => {
                    let (what, item) = match ward_type.as_str() {
                        "CONTROL_WARD" => ("Placed a control ward", 2055),
                        "YELLOW_TRINKET" => ("Placed a trinket", 3340),
                        "BLUE_TRINKET" => ("Placed a farsight ward", 3363),
                        _ => ("Placed a ward", 0),
                    };
                    let ward = (item > 0).then(|| item_icon(state.item_image(item), px(24.)));
                    (false, line.child(strong(what.to_owned())).children(ward))
                }
                EventKind::WardKilled { player } if *player == index => {
                    (false, line.child(strong("Destroyed a ward".to_owned())))
                }
                EventKind::Building {
                    killer, inhibitor, ..
                } if *killer == Some(index) => (
                    false,
                    line.child(strong(
                        if *inhibitor {
                            "Destroyed an inhibitor"
                        } else {
                            "Destroyed a turret"
                        }
                        .to_owned(),
                    )),
                ),
                EventKind::Monster {
                    killer, monster, ..
                } if *killer == Some(index) => {
                    let what = match monster.as_str() {
                        "DRAGON" => "Slew a dragon",
                        "BARON_NASHOR" => "Slew Baron Nashor",
                        "RIFTHERALD" => "Slew the Rift Herald",
                        "HORDE" => "Slew a Voidgrub",
                        "ATAKHAN" => "Slew Atakhan",
                        _ => "Slew an epic monster",
                    };
                    (false, line.child(strong(what.to_owned())))
                }
                _ => return None,
            };
            Some((e.timestamp_ms, bad, line))
        })
        .collect();
    if entries.is_empty() {
        return div()
            .h(px(240.))
            .flex()
            .items_center()
            .justify_center()
            .text_size(theme::LABEL)
            .text_color(theme::TEXT_SECONDARY)
            .child("No kills, deaths, wards or objectives for this player.");
    }
    let list = div()
        .id("match-timeline")
        .size_full()
        .overflow_y_scroll()
        .px(px(29.))
        .py(px(26.))
        .children(entries.into_iter().map(|(at, bad, line)| {
            let color = if bad { theme::RED } else { theme::BLUE };
            div()
                .relative()
                .h(px(62.))
                .pl(px(14.))
                .flex()
                .flex_col()
                .gap(px(4.))
                .child(
                    div()
                        .absolute()
                        .left_0()
                        .top(px(6.))
                        .size(px(5.))
                        .rounded_full()
                        .bg(color),
                )
                // The line down to the next dot, with a gap at both.
                .child(
                    div()
                        .absolute()
                        .left(px(1.5))
                        .top(px(14.))
                        .bottom(px(-3.))
                        .w(px(2.))
                        .bg(theme::mix(theme::SHADE8, color, 0.2)),
                )
                .child(
                    div()
                        .text_size(theme::META)
                        .line_height(px(17.))
                        .font_weight(theme::SEMIBOLD)
                        .text_color(theme::TEXT_LABEL)
                        .child(format!("{} mins", format_duration(at / 1000))),
                )
                .child(line.text_size(theme::TAB).font_weight(theme::SEMIBOLD))
        }));
    let fade = div()
        .absolute()
        .bottom_0()
        .left_0()
        .right_0()
        .h(px(70.))
        .rounded_b(px(15.))
        .bg(linear_gradient(
            180.,
            linear_color_stop(theme::alpha(theme::SHADE8, 0.), 0.),
            linear_color_stop(theme::SHADE8, 1.),
        ));
    div()
        .p(px(8.))
        .child(inner_panel().relative().h(px(560.)).child(list).child(fade))
}

// ---------------------------------------------------------------- graphs

/// The value of `kind` for one player in one frame.
fn frame_value(kind: GraphKind, p: &rl_engine::profile::FramePlayer) -> Option<i64> {
    match kind {
        GraphKind::DamageDealt => p.damage_to_champions,
        GraphKind::DamageTaken => p.damage_taken,
        GraphKind::Cs => Some(p.cs),
        GraphKind::Gold => Some(p.total_gold),
        GraphKind::Level => Some(p.level),
        GraphKind::TeamGoldLead => None,
    }
}

/// The Graphs tab: a series picker, the chart and a per-player legend.
pub fn graphs_tab(
    page: &MatchDetailPage,
    game: &MatchView,
    index: usize,
    timeline: Option<&MatchTimeline>,
    state: &AppState,
    cx: &Context<MatchDetailPage>,
) -> Div {
    let picker = div()
        .flex()
        .gap(px(18.))
        .px(px(12.))
        .pt(px(14.))
        .pb(px(10.))
        .border_b_1()
        .border_color(theme::SHADE6)
        .children(GraphKind::ALL.into_iter().map(|kind| {
            let active = kind == page.graph;
            div()
                .id(kind.label())
                .text_size(theme::META)
                .font_weight(if active { theme::BOLD } else { theme::MEDIUM })
                .text_color(if active {
                    theme::TEXT
                } else {
                    theme::TEXT_HINT
                })
                .cursor_pointer()
                .hover(|s| s.text_color(theme::TEXT))
                .on_click(cx.listener(move |page, _, _, cx| {
                    page.graph = kind;
                    cx.notify();
                }))
                .child(kind.label())
        }));
    let Some(timeline) = timeline else {
        return div().child(picker).child(no_timeline());
    };
    let body = if page.graph == GraphKind::TeamGoldLead {
        gold_lead(game, index, timeline)
    } else {
        player_lines(page.graph, game, index, timeline, state)
    };
    div().child(picker).child(body)
}

/// Height of the plot of [`player_lines`].
const GRAPH_HEIGHT: f32 = 352.;
/// Size of a portrait at the end of a line.
const FACE: f32 = 22.;
/// Space between the plot and the portraits.
const FACE_LEFT: f32 = 30.;

/// Moves `wanted` centers apart so boxes of `size` do not overlap, within 0
/// to `height`. Keeps their order; without enough room they overlap evenly.
fn spread(wanted: &[f32], size: f32, height: f32) -> Vec<f32> {
    let count = wanted.len();
    let pitch = if count > 1 {
        size.min((height - size) / (count - 1) as f32)
    } else {
        size
    };
    let mut order: Vec<usize> = (0..count).collect();
    order.sort_by(|&a, &b| wanted[a].total_cmp(&wanted[b]));
    let mut centers = wanted.to_vec();
    let mut lowest = size / 2.;
    for &i in &order {
        centers[i] = centers[i].max(lowest);
        lowest = centers[i] + pitch;
    }
    let mut highest = height - size / 2.;
    for &i in order.iter().rev() {
        centers[i] = centers[i].min(highest);
        highest = centers[i] - pitch;
    }
    centers
}

fn player_lines(
    kind: GraphKind,
    game: &MatchView,
    index: usize,
    timeline: &MatchTimeline,
    state: &AppState,
) -> Div {
    let series: Vec<Vec<(f64, f64)>> = (0..game.players.len())
        .map(|i| {
            timeline
                .frames
                .iter()
                .filter_map(|f| {
                    let v = frame_value(kind, f.players.get(i)?)?;
                    Some((f.timestamp_ms as f64 / 60_000.0, v as f64))
                })
                .collect()
        })
        .collect();
    if series.iter().all(|s| s.len() < 2) {
        return div()
            .h(px(240.))
            .flex()
            .items_center()
            .justify_center()
            .text_size(theme::BODY)
            .text_color(theme::TEXT_SECONDARY)
            .child(format!(
                "{} per minute is not in this game's timeline. The League client leaves it out; \
                 the Riot API has it.",
                kind.label()
            ));
    }
    let max = series.iter().flatten().map(|p| p.1).fold(0.0, f64::max);
    // The reference picks a round step and ends the axis at the first step
    // above the data, so it has four or five steps (0 to 20 for levels).
    let (_, step) = nice_max(max, 5);
    let steps = (max / step).ceil().max(1.0) as usize;
    let top = step * steps as f64;
    // Round the end up to an even minute so the labels sit on the grid.
    let last = (series.iter().flatten().map(|p| p.0).fold(2.0, f64::max) / 2.0).ceil() * 2.0;
    let arena = game.is_arena();
    let my_team = game.players.get(index).map_or(100, |p| p.team(arena));
    let mut lines: Vec<Line> = series
        .iter()
        .enumerate()
        .filter(|(i, _)| *i != index)
        .map(|(i, pts)| {
            let team = game.players.get(i).map_or(100, |p| p.team(arena));
            let color = if team == my_team {
                theme::alpha(theme::AP, 0.22)
            } else {
                theme::alpha(theme::LOSS, 0.2)
            };
            Line::stroke(pts.clone(), color, 1.0)
        })
        .collect();
    if let Some(mine) = series.get(index) {
        lines.push(Line::stroke(mine.clone(), theme::YELLOW, 2.0));
    }
    // A column of portraits right of the plot, each joined to the end of
    // its line.
    let ends: Vec<(usize, f32, f32)> = series
        .iter()
        .enumerate()
        .filter_map(|(i, pts)| {
            let &(x, y) = pts.last()?;
            Some((i, (x / last) as f32, (1.0 - y / top) as f32 * GRAPH_HEIGHT))
        })
        .collect();
    let wanted: Vec<f32> = ends.iter().map(|e| e.2).collect();
    let centers = spread(&wanted, FACE, GRAPH_HEIGHT);
    let color = |i: usize| {
        let team = game.players.get(i).map_or(100, |p| p.team(arena));
        if i == index {
            theme::YELLOW
        } else if team == my_team {
            theme::BLUE
        } else {
            theme::RED
        }
    };
    let faces: Vec<Div> = ends
        .iter()
        .zip(&centers)
        .filter_map(|(&(i, ..), &center)| {
            let p = game.players.get(i)?;
            let me = i == index;
            Some(
                div()
                    .absolute()
                    .left(gpui::relative(1.))
                    .ml(px(FACE_LEFT))
                    .top(px(center - FACE / 2.))
                    .size(px(FACE))
                    .rounded(px(5.))
                    .border_1()
                    .border_color(theme::alpha(color(i), if me { 1. } else { 0.6 }))
                    .child(div().when(!me, |d| d.opacity(0.7)).child(champion_icon(
                        state.champion_image(p.champion_id),
                        state.champion_name(p.champion_id).unwrap_or(""),
                        px(FACE - 2.),
                    ))),
            )
        })
        .collect();
    let links: Vec<(f32, f32, f32, Rgba)> = ends
        .iter()
        .zip(&centers)
        .map(|(&(i, x, y), &center)| {
            let alpha = if i == index { 1. } else { 0.5 };
            (x, y, center, theme::alpha(color(i), alpha))
        })
        .collect();
    let links = gpui::canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            for &(x, y, center, color) in &links {
                let at = |x: gpui::Pixels, y: f32| {
                    gpui::point(bounds.origin.x + x, bounds.origin.y + px(y))
                };
                let knee = at(bounds.size.width + px(FACE_LEFT - 9.), center);
                let mut path = gpui::PathBuilder::stroke(px(1.));
                path.move_to(at(bounds.size.width * x, y));
                path.line_to(knee);
                path.line_to(at(bounds.size.width + px(FACE_LEFT), center));
                if let Ok(path) = path.build() {
                    window.paint_path(path, color);
                }
                let dot = gpui::Bounds::centered_at(knee, gpui::size(px(4.), px(4.)));
                window.paint_quad(gpui::fill(dot, color).corner_radii(px(2.)));
            }
        },
    )
    .absolute()
    .inset_0();
    let chart = div()
        .relative()
        .size_full()
        .child(plot(Plot {
            lines,
            bands: Vec::new(),
            x: (0.0, last),
            y: (0.0, top),
            grid_rows: steps + 1,
            grid: Grid::Solid,
            ticks: Vec::new(),
            markers: Vec::new(),
        }))
        .child(links)
        .children(faces)
        .into_any_element();
    let fmt = |v: f64| {
        if kind == GraphKind::Level {
            format!("{v:.0}")
        } else {
            short_number(v as i64).replace(".0k", "k")
        }
    };
    let y_labels = (0..=steps).rev().map(|i| fmt(i as f64 * step)).collect();
    let x_labels = (0..=((last as i64) / 2))
        .map(|i| format!("{}'", i * 2))
        .collect();
    let final_value = |i: usize| series.get(i).and_then(|s| s.last()).map_or(0.0, |p| p.1);
    let legend_team = |team: i64, label: &str, color: Rgba| {
        let members: Vec<usize> = (0..game.players.len())
            .filter(|&i| game.players.get(i).is_some_and(|p| p.team(arena) == team))
            .collect();
        let total: f64 = members.iter().map(|&i| final_value(i)).sum();
        div()
            .flex()
            .flex_col()
            .child(
                div()
                    .h(px(22.))
                    .flex()
                    .items_center()
                    .justify_between()
                    .px(px(6.))
                    .text_size(theme::CAPTION)
                    .font_weight(theme::BOLD)
                    .child(div().text_color(color).child(label.to_owned()))
                    .when(kind != GraphKind::Level, |d| {
                        d.child(
                            tabular(div())
                                .text_color(theme::TEXT_LABEL)
                                .child(fmt(total)),
                        )
                    }),
            )
            .children(members.into_iter().map(|i| {
                let p = &game.players[i];
                let me = i == index;
                div()
                    .h(px(32.))
                    .mb(px(2.))
                    .flex()
                    .items_center()
                    .justify_between()
                    .px(px(6.))
                    .rounded(px(4.))
                    .bg(if me {
                        theme::alpha(theme::YELLOW, 0.18)
                    } else {
                        theme::BUILD_LIST_BG
                    })
                    .child(avatar(
                        state.champion_image(p.champion_id),
                        state.champion_name(p.champion_id).unwrap_or(""),
                        px(20.),
                    ))
                    .child(
                        tabular(div())
                            .text_size(theme::META)
                            .font_weight(theme::SEMIBOLD)
                            .text_color(if me { theme::YELLOW } else { theme::TEXT_LABEL })
                            .child(fmt(final_value(i))),
                    )
            }))
    };
    let teams: Vec<i64> = if arena {
        let mut t: Vec<i64> = game.players.iter().map(|p| p.team(true)).collect();
        t.sort_unstable();
        t.dedup();
        t
    } else {
        vec![100, 200]
    };
    div()
        .flex()
        .gap(px(16.))
        .p(px(20.))
        .child(
            div()
                .flex_1()
                .pt(px(12.))
                .pr(px(FACE_LEFT + FACE))
                .child(framed(
                    chart,
                    y_labels,
                    x_labels,
                    px(GRAPH_HEIGHT),
                    px(36.),
                    |label| {
                        label
                            .text_size(theme::META)
                            .font_weight(theme::SEMIBOLD)
                            .text_color(theme::TEXT_LABEL)
                    },
                )),
        )
        .child(
            div()
                .id("graph-legend")
                .w(px(130.))
                .max_h(px(440.))
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .gap(px(6.))
                .children(teams.into_iter().map(|t| {
                    let (label, color) = if arena {
                        (
                            crate::views::match_detail::scoreboard::subteam_name(t),
                            theme::TEXT_LABEL,
                        )
                    } else if t == 100 {
                        ("BLUE", theme::BLUE)
                    } else {
                        ("RED", theme::RED)
                    };
                    legend_team(t, label, color)
                })),
        )
}

fn gold_lead(game: &MatchView, index: usize, timeline: &MatchTimeline) -> Div {
    let arena = game.is_arena();
    let team = game.players.get(index).map_or(100, |p| p.team(arena));
    let lead = team_gold_lead(game, timeline, team);
    if lead.is_empty() {
        return no_timeline();
    }
    let max = lead.iter().map(|p| p.value.abs()).fold(1.0, f64::max);
    let (top, _) = nice_max(max, 2);
    let bars: Vec<Bar> = lead
        .iter()
        .map(|p| Bar {
            label: format!("{}:00", p.minute),
            value: (p.value / top) as f32,
        })
        .collect();
    let best = lead.iter().map(|p| p.value).fold(f64::MIN, f64::max);
    let worst = lead.iter().map(|p| p.value).fold(f64::MAX, f64::min);
    div().p(px(20.)).child(lead_chart(
        &bars,
        team_color(team),
        team_color(if team == 100 { 200 } else { 100 }),
        (best > 0.0).then(|| format!("+{}", short_number(best as i64))),
        (worst < 0.0).then(|| short_number(worst as i64)),
    ))
}

/// A bar chart over a grid with a line every 22px, 190px per half.
fn lead_chart(
    bars: &[Bar],
    up: Rgba,
    down: Rgba,
    top: Option<String>,
    bottom: Option<String>,
) -> Div {
    let half = px(190.);
    div()
        .relative()
        .child(grid(19, half * 2. + px(16.)))
        .child(bar_chart(bars, up, down, half, top, bottom))
}

// ---------------------------------------------------------------- win probability

/// The Win Probability tab: the estimated win chance of the player's team
/// each minute, above the middle line when favored.
pub fn win_probability_tab(
    game: &MatchView,
    index: usize,
    timeline: Option<&MatchTimeline>,
) -> Div {
    let Some(timeline) = timeline else {
        return no_timeline();
    };
    let arena = game.is_arena();
    let team = game.players.get(index).map_or(100, |p| p.team(arena));
    let series = win_probability(game, timeline, team);
    if series.is_empty() {
        return no_timeline();
    }
    let bars: Vec<Bar> = series
        .iter()
        .map(|p| Bar {
            label: format!("{}:00", p.minute),
            value: ((p.value - 0.5) * 2.0) as f32,
        })
        .collect();
    let best = series.iter().map(|p| p.value).fold(0.0, f64::max);
    let worst = series.iter().map(|p| p.value).fold(1.0, f64::min);
    div()
        .flex()
        .flex_col()
        .gap(px(8.))
        .p(px(20.))
        .child(
            div()
                .id("win-probability-note")
                .flex()
                .justify_end()
                .text_size(theme::CAPTION)
                .text_color(theme::TEXT_HINT)
                .tooltip(tooltip(
                    "Riftlight's estimate from the gold lead, towers, dragons, barons and \
                     inhibitors at each minute. Riot does not report a win probability.",
                ))
                .child("Estimate"),
        )
        .child(lead_chart(
            &bars,
            theme::TURQ,
            theme::RED,
            (best > 0.5).then(|| format!("+{:.0}%", best * 100.0)),
            (worst < 0.5).then(|| format!("{:.0}%", worst * 100.0)),
        ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn close_portraits_move_apart_and_stay_inside() {
        assert_eq!(spread(&[50., 100.], 20., 200.), [50., 100.]);
        assert_eq!(spread(&[105., 100.], 20., 200.), [120., 100.]);
        assert_eq!(spread(&[198., 199., 0.], 20., 200.), [170., 190., 10.]);
        // Too many for the height: an even overlap.
        assert_eq!(spread(&[0., 0., 0.], 20., 40.), [10., 20., 30.]);
        assert!(spread(&[], 20., 40.).is_empty());
    }
}
