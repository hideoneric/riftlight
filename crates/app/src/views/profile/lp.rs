//! The LP History tab and the LP sparkline of the Ranked Solo card.
//!
//! Riftlight records a ranked snapshot after every ranked game while it
//! runs (`rl_engine::lp_history`). The chart shows those snapshots as dots
//! on one scale (100 per division), colored by tier.

use gpui::{
    AnchoredPositionMode, AnyElement, Context, Div, MouseButton, anchored, div, point, prelude::*,
    px, relative,
};
use rl_engine::ddragon::ImageKind;
use rl_engine::lp_history::{LpSnapshot, tier_index};
use rl_engine::profile::ProfileView;

use crate::components::{dropdown_button, empty_state};
use crate::game_art;
use crate::state::AppState;
use crate::theme;
use crate::views::backdrop::card_landscape;
use crate::views::charts::{Grid, Line, Plot, plot};
use crate::views::profile::ProfilePage;
use crate::views::profile::cards::left_card;

/// Solo queue type.
const SOLO: &str = "RANKED_SOLO_5x5";
/// Flex queue type.
const FLEX: &str = "RANKED_FLEX_SR";

/// Snapshots of one queue with a known tier, oldest first.
fn points(history: &[LpSnapshot], queue: &str) -> Vec<(i64, i64, String)> {
    let mut pts: Vec<(i64, i64, String)> = history
        .iter()
        .filter(|s| s.queue == queue)
        .filter_map(|s| Some((s.at_ms, s.absolute_lp()?, s.tier.clone())))
        .collect();
    pts.sort_by_key(|p| p.0);
    pts
}

/// One dot line per run of the same tier, so each dot has its tier color.
fn tier_lines(pts: &[(i64, i64, String)], dot: f32) -> Vec<Line> {
    let mut lines: Vec<Line> = Vec::new();
    let mut last_tier = "";
    for (i, (_, lp, tier)) in pts.iter().enumerate() {
        if tier != last_tier || lines.is_empty() {
            lines.push(Line {
                points: Vec::new(),
                color: theme::rank_colors(tier).text,
                width: 0.0,
                area: None,
                dot,
                dashed: false,
            });
            last_tier = tier;
        }
        if let Some(line) = lines.last_mut() {
            line.points.push((i as f64, *lp as f64));
        }
    }
    lines
}

/// The Ranked Solo sparkline: the last 15 snapshots as tier colored dots
/// on a dim line.
pub fn sparkline(history: &[LpSnapshot]) -> AnyElement {
    let all = points(history, SOLO);
    let pts = &all[all.len().saturating_sub(15)..];
    if pts.len() < 2 {
        return div()
            .size_full()
            .flex()
            .items_center()
            .text_size(theme::META)
            .text_color(theme::TEXT_HINT)
            .child("No LP recorded yet.")
            .into_any_element();
    }
    let min = pts.iter().map(|p| p.1).min().unwrap_or(0) as f64;
    let max = pts.iter().map(|p| p.1).max().unwrap_or(0) as f64;
    let pad = ((max - min) * 0.15).max(5.0);
    let mut lines = vec![Line::stroke(
        pts.iter()
            .enumerate()
            .map(|(i, p)| (i as f64, p.1 as f64))
            .collect(),
        theme::SHADE5,
        2.0,
    )];
    lines.extend(tier_lines(pts, 7.0));
    div()
        .size_full()
        .px(px(4.))
        .child(plot(Plot {
            lines,
            bands: Vec::new(),
            x: (0.0, (pts.len() - 1) as f64),
            y: (min - pad, max + pad),
            grid_rows: 0,
            grid: Grid::Dashed,
            ticks: Vec::new(),
            markers: Vec::new(),
        }))
        .into_any_element()
}

/// Short tier letter: `G` for Gold, `GM` for Grandmaster.
fn tier_letter(index: i64) -> &'static str {
    ["I", "B", "S", "G", "P", "E", "D", "M", "GM", "C"]
        .get(index as usize)
        .copied()
        .unwrap_or("")
}

/// Tier name for an index from [`tier_index`].
fn tier_of(index: i64) -> &'static str {
    [
        "IRON",
        "BRONZE",
        "SILVER",
        "GOLD",
        "PLATINUM",
        "EMERALD",
        "DIAMOND",
        "MASTER",
        "GRANDMASTER",
        "CHALLENGER",
    ]
    .get(index as usize)
    .copied()
    .unwrap_or("")
}

/// Label and color of a division line at absolute LP `v`: `G1` for the
/// bottom of Gold I, `M 200` for 200 LP in Master or above.
fn division_label(v: i64) -> (String, gpui::Rgba) {
    if v >= 2800 {
        let lp = v - 2800;
        let tier = tier_of(7);
        return (format!("M {lp}"), theme::rank_colors(tier).text);
    }
    let index = v.div_euclid(400);
    let division = 4 - v.rem_euclid(400) / 100;
    let tier = tier_of(index);
    debug_assert_eq!(tier_index(tier), Some(index));
    (
        format!("{}{division}", tier_letter(index)),
        theme::rank_colors(tier).text,
    )
}

/// `MM/DD` of epoch milliseconds (UTC).
pub fn month_day(ms: i64) -> String {
    let (_, month, day) = civil_date(ms);
    format!("{month:02}/{day:02}")
}

/// Year, month and day of epoch milliseconds (UTC).
fn civil_date(ms: i64) -> (i64, i64, i64) {
    let days = ms.div_euclid(86_400_000);
    // Civil date from days since 1970-01-01 (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

/// Seasons that start in `snaps` (oldest first): the index of their first
/// snapshot and their year. Wins and losses count from zero again when a
/// season starts.
fn season_starts(snaps: &[&LpSnapshot]) -> Vec<(usize, i64)> {
    (0..snaps.len())
        .filter(|&i| match i {
            0 => snaps[0].games() <= 1,
            _ => snaps[i].games() < snaps[i - 1].games(),
        })
        .map(|i| (i, civil_date(snaps[i].at_ms).0))
        .collect()
}

/// Games played between the first and the last of `snaps` (oldest first).
fn games_between(snaps: &[&LpSnapshot]) -> i64 {
    snaps
        .windows(2)
        .map(|pair| {
            let (before, after) = (pair[0].games(), pair[1].games());
            // A lower count belongs to a new season.
            if after < before {
                after
            } else {
                after - before
            }
        })
        .sum()
}

/// A small dropdown menu of `options` under a 36px trigger. `on_pick`
/// gets the option index.
#[allow(clippy::too_many_arguments)]
pub fn menu<T: 'static>(
    id: &'static str,
    width: gpui::Pixels,
    options: &[&str],
    selected: usize,
    open: bool,
    cx: &Context<T>,
    toggle: fn(&mut T, bool),
    on_pick: fn(&mut T, usize),
) -> Div {
    let label = options.get(selected).copied().unwrap_or("").to_owned();
    let trigger = dropdown_button(id, None, label)
        .w(width)
        .on_click(cx.listener(move |page, _, _, cx| {
            toggle(page, !open);
            cx.notify();
        }));
    let list = div()
        .occlude()
        .w(width)
        .p(px(4.))
        .flex()
        .flex_col()
        .bg(theme::RAISED)
        .border_1()
        .border_color(theme::BORDER)
        .rounded(theme::RADIUS_SMALL)
        .shadow_lg()
        .children(options.iter().enumerate().map(|(i, option)| {
            div()
                .id((id, i))
                .h(px(32.))
                .flex()
                .items_center()
                .px(px(8.))
                .rounded(px(4.))
                .text_size(theme::LABEL)
                .cursor_pointer()
                .text_color(if i == selected {
                    theme::TEXT
                } else {
                    theme::TEXT_SECONDARY
                })
                .when(i == selected, |d| d.bg(theme::HOVER))
                .hover(|s| s.bg(theme::HOVER).text_color(theme::TEXT))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |page, _, _, cx| {
                        toggle(page, false);
                        on_pick(page, i);
                        cx.notify();
                    }),
                )
                .child(option.to_string())
        }));
    div().relative().child(trigger).when(open, |d| {
        d.on_mouse_down_out(cx.listener(move |page, _, _, cx| {
            toggle(page, false);
            cx.notify();
        }))
        .child(crate::components::page_popup(
            anchored()
                .position_mode(AnchoredPositionMode::Local)
                .position(point(px(0.), theme::CONTROL_HEIGHT + px(4.)))
                .snap_to_window_with_margin(px(8.))
                .child(list),
        ))
    })
}

/// The LP History tab: one card with the chart of the chosen queue.
pub fn lp_tab(
    page: &ProfilePage,
    profile: &ProfileView,
    state: &AppState,
    cx: &Context<ProfilePage>,
) -> Div {
    let (queue, name) = if page.lp_flex {
        (FLEX, "Ranked Flex")
    } else {
        (SOLO, "Ranked Solo")
    };
    let pts = points(&profile.lp_history, queue);
    // The same snapshots, in the same order, as `pts`.
    let mut snaps: Vec<&LpSnapshot> = profile
        .lp_history
        .iter()
        .filter(|s| s.queue == queue && s.absolute_lp().is_some())
        .collect();
    snaps.sort_by_key(|s| s.at_ms);
    let games = games_between(&snaps);
    let header = div()
        .flex()
        .items_start()
        .justify_between()
        .px(px(20.))
        .pt(px(22.))
        .pb(px(14.))
        .border_b_1()
        .border_color(theme::SHADE6)
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(
                    div()
                        .text_size(px(22.))
                        .font_weight(theme::BOLD)
                        .text_color(theme::TEXT)
                        .child(format!("{name} LP History")),
                )
                .child(
                    div()
                        .text_size(theme::BODY)
                        .text_color(theme::TEXT_HINT)
                        .child(if games > 0 {
                            format!("LP recorded by Riftlight over the last {games} games")
                        } else {
                            "LP recorded by Riftlight after each ranked game".to_owned()
                        }),
                ),
        )
        .child(menu(
            "profile-lp-queue",
            px(138.),
            &["Ranked Solo", "Ranked Flex"],
            usize::from(page.lp_flex),
            page.lp_menu,
            cx,
            |p, open| p.lp_menu = open,
            |p, i| p.lp_flex = i == 1,
        ));
    let body = if pts.len() < 2 && profile.lookup_errors.ranks.is_some() {
        div()
            .p(theme::SPACE_6)
            .text_color(theme::LOSS)
            .child("Current rank unavailable.")
    } else if pts.len() < 2 {
        div()
            .h(px(300.))
            .flex()
            .items_center()
            .justify_center()
            .child(empty_state(
                "No LP history yet. Riftlight records your rank after each ranked game while \
             it runs, and a looked-up player's rank each time you look them up.",
            ))
    } else {
        chart(&pts, &season_starts(&snaps))
    };
    let art = state.image(ImageKind::ClientAsset, game_art::RIFT_LANDSCAPE);
    left_card()
        .relative()
        .children(art.map(|path| card_landscape(path, px(-260.), true)))
        .child(div().relative().child(header).child(body))
}

/// The dashed line where a season starts, with its label. `at` is its place
/// across the plot, 0 to 1.
fn season_marker(year: i64, at: f32) -> Div {
    let label = div()
        .text_size(theme::META)
        .font_weight(theme::SEMIBOLD)
        .text_color(theme::TEXT_LABEL)
        .whitespace_nowrap()
        .child(format!("Season {year} Start"));
    let line = div()
        .absolute()
        .top_0()
        .bottom_0()
        .left(relative(at))
        .border_l_2()
        .border_dashed()
        .border_color(theme::TEXT_LABEL);
    // The label sits left of a line near the right edge.
    if at < 0.8 {
        line.pl(px(8.)).child(label)
    } else {
        line.child(div().absolute().right(px(9.)).child(label))
    }
}

/// The dot chart with division labels, dates and season starts.
fn chart(pts: &[(i64, i64, String)], seasons: &[(usize, i64)]) -> Div {
    let min = pts.iter().map(|p| p.1).min().unwrap_or(0);
    let max = pts.iter().map(|p| p.1).max().unwrap_or(0);
    let mut lo = min.div_euclid(100) * 100;
    let mut hi = (max + 99).div_euclid(100) * 100;
    if hi <= lo {
        hi = lo + 100;
    }
    // At most 8 labelled rows; widen the step for long climbs.
    let mut step = 100;
    while (hi - lo) / step > 7 {
        step += 100;
    }
    lo = lo.div_euclid(step) * step;
    hi = lo + ((hi - lo + step - 1) / step) * step;
    let rows = ((hi - lo) / step + 1) as usize;
    let y_labels: Vec<(String, gpui::Rgba)> = (0..rows)
        .rev()
        .map(|i| division_label(lo + i as i64 * step))
        .collect();
    // A date under every tenth dot or so, for at most ten dates.
    let ticks: Vec<usize> = (0..pts.len()).step_by(pts.len().div_ceil(10)).collect();
    let slots = pts.len() as f32 + 1.;
    let x_labels = ticks.iter().filter_map(|&i| {
        let at = pts.get(i)?.0;
        Some(
            div()
                .absolute()
                .left(relative((i + 1) as f32 / slots))
                .top(px(318.))
                .ml(px(-25.))
                .w(px(50.))
                .text_center()
                .text_size(theme::MICRO)
                .text_color(theme::TEXT)
                .child(month_day(at)),
        )
    });
    let mut lines = vec![Line {
        dashed: true,
        ..Line::stroke(
            pts.iter()
                .enumerate()
                .map(|(i, p)| (i as f64, p.1 as f64))
                .collect(),
            theme::SHADE4,
            2.0,
        )
    }];
    lines.extend(tier_lines(pts, 8.0));
    let chart = plot(Plot {
        lines,
        bands: Vec::new(),
        x: (-1.0, pts.len() as f64),
        y: (lo as f64, hi as f64),
        grid_rows: rows,
        grid: Grid::Dashed,
        ticks: ticks.iter().map(|&i| i as f64).collect(),
        markers: Vec::new(),
    });
    let label_width = px(46.);
    div().px(px(20.)).pt(px(66.)).pb(px(56.)).child(
        div()
            .relative()
            .h(px(310.))
            .pl(label_width)
            .child(div().relative().size_full().child(chart).children(x_labels))
            .child(
                div()
                    .absolute()
                    .top(px(-6.))
                    .left_0()
                    .w(label_width)
                    .h(px(322.))
                    .flex()
                    .flex_col()
                    .justify_between()
                    .items_end()
                    .pr(px(8.))
                    .children(y_labels.into_iter().map(|(text, color)| {
                        div()
                            .h(px(12.))
                            .text_size(theme::MICRO)
                            .text_color(color)
                            .child(text)
                    })),
            )
            .child(
                div()
                    .absolute()
                    .top(px(-42.))
                    .left(label_width)
                    .right_0()
                    .h(px(352.))
                    .children(
                        seasons
                            .iter()
                            .map(|&(i, year)| season_marker(year, (i as f32 + 0.5) / slots)),
                    ),
            ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates() {
        assert_eq!(month_day(0), "01/01");
        // 2026-11-19 12:00 UTC.
        assert_eq!(month_day(1_795_089_600_000), "11/19");
    }

    fn snapshot(at_ms: i64, wins: i64, losses: i64) -> LpSnapshot {
        LpSnapshot {
            at_ms,
            wins,
            losses,
            ..Default::default()
        }
    }

    #[test]
    fn seasons_start_where_the_record_starts_again() {
        // 2025-11-19, 2025-11-20 and 2026-01-10.
        let old = snapshot(1_763_553_600_000, 40, 38);
        let last = snapshot(1_763_640_000_000, 41, 38);
        let new = snapshot(1_768_046_400_000, 2, 1);
        let snaps = [&old, &last, &new];
        assert_eq!(season_starts(&snaps), [(2, 2026)]);
        assert_eq!(games_between(&snaps), 1 + 3);
        // Recorded from the season's first game on.
        let first = snapshot(1_768_046_400_000, 0, 1);
        assert_eq!(season_starts(&[&first]), [(0, 2026)]);
        assert_eq!(season_starts(&[]), []);
        assert_eq!(games_between(&[]), 0);
    }

    #[test]
    fn division_labels() {
        assert_eq!(division_label(1500).0, "G1");
        assert_eq!(division_label(900).0, "S3");
        assert_eq!(division_label(2800).0, "M 0");
    }
}
