//! The Stats tab: one column per player (blue side first), rows grouped
//! into Combat, Damage Dealt, Damage Taken and Healed, Vision, Income and
//! Objectives. The highest value of a row is bold white, even in the page
//! player's column; the player's other values are yellow.

use gpui::{Div, div, prelude::*, px};
use rl_engine::profile::{MatchView, PlayerStats};

use crate::components::{avatar, tabular};
use crate::state::AppState;
use crate::theme;
use crate::views::match_detail::inner_panel;

/// Width of the label column.
const LABEL_WIDTH: f32 = 190.;

/// "12.8k" from 1,000, else the number.
pub fn short_number(n: i64) -> String {
    if n.abs() >= 1000 {
        format!("{:.1}k", n as f64 / 1000.0)
    } else {
        n.to_string()
    }
}

type Getter = fn(&PlayerStats) -> i64;

/// The row groups: title and (label, value) rows.
fn groups() -> Vec<(&'static str, Vec<(&'static str, Getter)>)> {
    vec![
        (
            "Combat",
            vec![
                ("Largest Killing Spree", |p| p.largest_spree),
                ("Largest Multi Kill", |p| p.largest_multi_kill),
                ("Crowd Control Score", |p| p.cc_score),
            ],
        ),
        (
            "Damage Dealt",
            vec![
                ("Total Dmg To Champions", |p| p.damage_to_champions.total),
                ("Physical Dmg To Champions", |p| {
                    p.damage_to_champions.physical
                }),
                ("Magic Dmg To Champions", |p| p.damage_to_champions.magic),
                ("True Dmg To Champions", |p| {
                    p.damage_to_champions.true_damage
                }),
                ("Total Dmg", |p| p.damage_total.total),
                ("Physical Dmg", |p| p.damage_total.physical),
                ("Magic Dmg", |p| p.damage_total.magic),
                ("True Dmg", |p| p.damage_total.true_damage),
                ("Largest Critical Strike", |p| p.largest_crit),
                ("Total Dmg To Objectives", |p| p.damage_to_objectives),
                ("Total Dmg To Turrets", |p| p.damage_to_turrets),
            ],
        ),
        (
            "Damage Taken and Healed",
            vec![
                ("Dmg Healed", |p| p.healed),
                ("Ally Healing", |p| p.ally_healing),
                ("Ally Shielding", |p| p.ally_shielding),
                ("Dmg Taken", |p| p.damage_taken.total),
                ("Physical Dmg Taken", |p| p.damage_taken.physical),
                ("Magic Dmg Taken", |p| p.damage_taken.magic),
                ("True Dmg Taken", |p| p.damage_taken.true_damage),
                ("Self Mitigated Dmg", |p| p.self_mitigated),
            ],
        ),
        (
            "Vision",
            vec![
                ("Vision Score", |p| p.vision_score),
                ("Wards Placed", |p| p.wards_placed),
                ("Wards Destroyed", |p| p.wards_killed),
                ("Control Wards Purchased", |p| p.control_wards),
            ],
        ),
        (
            "Income",
            vec![
                ("Gold Earned", |p| p.gold_earned),
                ("Gold Spent", |p| p.gold_spent),
                ("Minions Killed", |p| p.minions),
                ("Neutral Minions Killed", |p| p.neutral_minions),
            ],
        ),
        (
            "Objectives",
            vec![
                ("Towers Destroyed", |p| p.turrets),
                ("Inhibitors Destroyed", |p| p.inhibitors),
            ],
        ),
    ]
}

fn cell(text: String, color: gpui::Rgba, bold: bool) -> Div {
    tabular(div())
        .flex_1()
        .flex()
        .justify_center()
        .text_size(theme::META)
        .when(bold, |d| d.font_weight(theme::BOLD))
        .text_color(color)
        .child(text)
}

fn row(label: &str, cells: Vec<Div>) -> Div {
    div()
        .min_h(px(28.))
        .flex()
        .items_center()
        .px(px(12.))
        .child(
            div()
                .w(px(LABEL_WIDTH))
                .flex_none()
                .text_size(theme::META)
                .font_weight(theme::SEMIBOLD)
                .text_color(theme::TEXT_LABEL)
                .child(label.to_owned()),
        )
        .children(cells)
}

/// The Stats tab.
pub fn stats_tab(game: &MatchView, puuid: &str, state: &AppState) -> Div {
    let arena = game.is_arena();
    let mut players: Vec<&PlayerStats> = game.players.iter().collect();
    players.sort_by_key(|p| (p.team(arena), p.placement));
    let me = players.iter().position(|p| p.puuid == puuid);
    let values = |get: Getter| -> Vec<Div> {
        let vals: Vec<i64> = players.iter().map(|p| get(p)).collect();
        let max = vals.iter().copied().max().unwrap_or(0);
        vals.iter()
            .enumerate()
            .map(|(i, &v)| {
                let top = v == max && max > 0;
                let color = if top {
                    theme::TEXT
                } else if Some(i) == me {
                    theme::YELLOW
                } else {
                    theme::SHADE4
                };
                cell(short_number(v), color, top)
            })
            .collect()
    };
    // A deathless game counts as one with a single death.
    let kda = |p: &PlayerStats| p.kda().unwrap_or((p.kills + p.assists) as f64);
    let best_kda = players.iter().map(|p| kda(p)).fold(0.0, f64::max);
    let mut kda_cells: Option<Vec<Div>> = Some(
        players
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let top = best_kda > 0.0 && kda(p) == best_kda;
                cell(
                    format!("{}/{}/{}", p.kills, p.deaths, p.assists),
                    if top {
                        theme::TEXT
                    } else if Some(i) == me {
                        theme::YELLOW
                    } else {
                        theme::SHADE4
                    },
                    top,
                )
            })
            .collect(),
    );
    let mut portraits: Option<Vec<Div>> = Some(
        players
            .iter()
            .map(|p| {
                let name = state.champion_name(p.champion_id).unwrap_or("");
                div().flex_1().flex().justify_center().child(avatar(
                    state.champion_image(p.champion_id),
                    name,
                    px(22.),
                ))
            })
            .collect(),
    );
    let group_header = |title: &str, extra: Vec<Div>| {
        div()
            .h(px(30.))
            .flex()
            .items_center()
            .px(px(12.))
            .bg(theme::STATS_CARD)
            // gpui does not clip children to the panel's round corners.
            .rounded_t(px(15.))
            .child(
                div()
                    .w(px(LABEL_WIDTH))
                    .flex_none()
                    .text_size(theme::META)
                    .font_weight(theme::BOLD)
                    .text_color(theme::TEXT)
                    .child(title.to_owned()),
            )
            .children(extra)
    };
    let mut body = div().flex().flex_col().p(px(8.)).gap(px(7.));
    for (title, rows) in groups() {
        // Only the first group has the portraits and the KDA.
        let mut panel = inner_panel()
            .child(group_header(title, portraits.take().unwrap_or_default()))
            .children(kda_cells.take().map(|cells| row("KDA", cells)));
        for (label, get) in rows {
            panel = panel.child(row(label, values(get)));
        }
        body = body.child(panel);
    }
    body
}
