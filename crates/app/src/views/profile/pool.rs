//! The Champion Pool tab: the recent games grouped by role, one card per
//! role with its LP change and record, then a grid of champion tiles.

use gpui::{Context, Div, Entity, Rgba, div, prelude::*, px};
use rl_engine::match_analysis::Totals;
use rl_engine::profile::{ProfileView, queue};
use rl_engine::stats::Role;

use crate::components::{champion_icon, empty_state, role_icon, role_name, tabular};
use crate::state::AppState;
use crate::theme;
use crate::views::match_row::kda_text;
use crate::views::profile::cards::left_card;
use crate::views::profile::{ProfilePage, lp};

/// Queue filter options and their queue ids (`None` for all).
const QUEUES: [(&str, Option<i64>); 7] = [
    ("All Queues", None),
    ("Ranked Solo", Some(queue::RANKED_SOLO)),
    ("Ranked Flex", Some(queue::RANKED_FLEX)),
    ("Normal Draft", Some(400)),
    ("ARAM", Some(queue::ARAM)),
    ("ARAM Mayhem", Some(queue::ARAM_MAYHEM)),
    ("Arena", Some(queue::ARENA)),
];

/// Tiles per row.
const COLUMNS: usize = 6;

/// One role group: the role totals and per-champion totals.
struct Group {
    role: Option<Role>,
    total: Totals,
    champions: Vec<Totals>,
}

/// Groups the games of `puuid` by role, most games first. Games without a
/// role (ARAM, Arena) form one group at the end.
fn groups(profile: &ProfileView, filter: Option<i64>) -> Vec<Group> {
    let mut out: Vec<Group> = Vec::new();
    for m in profile.matches.iter().filter(|m| {
        !m.is_remake()
            && match filter {
                Some(queue::ARENA) => m.is_arena(),
                Some(q) => m.queue_id == q,
                None => true,
            }
    }) {
        let Some(p) = m.player(&profile.puuid) else {
            continue;
        };
        let i = match out.iter().position(|g| g.role == p.role) {
            Some(i) => i,
            None => {
                out.push(Group {
                    role: p.role,
                    total: Totals::default(),
                    champions: Vec::new(),
                });
                out.len() - 1
            }
        };
        let group = &mut out[i];
        group.total.add(m, p);
        let j = match group
            .champions
            .iter()
            .position(|c| c.champion_id == p.champion_id)
        {
            Some(j) => j,
            None => {
                group.champions.push(Totals {
                    champion_id: p.champion_id,
                    ..Totals::default()
                });
                group.champions.len() - 1
            }
        };
        group.champions[j].add(m, p);
    }
    for g in &mut out {
        g.champions.sort_by(|a, b| {
            b.games()
                .cmp(&a.games())
                .then(b.wins.cmp(&a.wins))
                .then(a.champion_id.cmp(&b.champion_id))
        });
    }
    out.sort_by(|a, b| {
        a.role
            .is_none()
            .cmp(&b.role.is_none())
            .then(b.total.games().cmp(&a.total.games()))
    });
    out
}

/// "+832 LP" or "-15 LP".
fn lp_label(lp: i64) -> String {
    if lp >= 0 {
        format!("+{lp} LP")
    } else {
        format!("{lp} LP")
    }
}

fn line(text: String, color: Rgba, bold: bool) -> Div {
    tabular(
        div()
            .h(px(17.))
            .text_size(theme::META)
            .when(bold, |d| d.font_weight(theme::SEMIBOLD))
            .text_color(color)
            .child(text),
    )
}

/// One champion tile: portrait, win rate, record, KDA and LP change.
fn tile(t: &Totals, state: &AppState, entity: &Entity<AppState>, id: usize) -> impl IntoElement {
    let name = state.champion_name(t.champion_id).unwrap_or("").to_owned();
    let kda = t.kda();
    let champion_id = t.champion_id;
    let entity = entity.clone();
    div()
        .id(("pool-champion", id))
        .w(px(117.))
        .flex()
        .flex_col()
        .items_center()
        .pt(px(20.))
        .pb(px(16.))
        .bg(theme::SHADE6)
        .rounded(theme::RADIUS_SMALL)
        .cursor_pointer()
        .hover(|s| s.bg(theme::SHADE5))
        .on_click(move |_, _, cx| entity.update(cx, |s, cx| s.open_champion(champion_id, None, cx)))
        .child(div().mb(px(8.)).child(champion_icon(
            state.champion_image(t.champion_id),
            &name,
            px(48.),
        )))
        .child(line(
            format!("{:.0}% WR", t.win_rate() * 100.),
            theme::win_rate_color(t.win_rate()),
            true,
        ))
        .child(line(
            format!("{}W - {}L", t.wins, t.losses),
            theme::TEXT,
            true,
        ))
        .child(line(
            format!("{} KDA", kda_text(kda)),
            theme::kda_color(kda),
            false,
        ))
        .when(t.has_lp && t.lp != 0, |d| {
            d.child(
                div()
                    .mt(px(8.))
                    .text_size(theme::LABEL)
                    .text_color(theme::TEXT_LABEL)
                    .child(lp_label(t.lp)),
            )
        })
}

/// The Champion Pool tab.
pub fn pool_tab(
    page: &ProfilePage,
    profile: &ProfileView,
    state: &AppState,
    entity: &Entity<AppState>,
    cx: &Context<ProfilePage>,
) -> Div {
    if super::matches_unavailable(profile) {
        return div();
    }
    let selected = QUEUES
        .iter()
        .position(|(_, q)| *q == page.pool_queue)
        .unwrap_or(0);
    let labels: Vec<&str> = QUEUES.iter().map(|(name, _)| *name).collect();
    let filter = lp::menu(
        "profile-pool-queue",
        px(130.),
        &labels,
        selected,
        page.pool_menu,
        cx,
        |p, open| p.pool_menu = open,
        |p, i| p.pool_queue = QUEUES.get(i).and_then(|(_, q)| *q),
    );
    let groups = groups(profile, page.pool_queue);
    div()
        .flex()
        .flex_col()
        .gap(px(16.))
        .child(div().flex().mb(px(4.)).child(filter))
        .when(groups.is_empty(), |d| {
            d.child(
                left_card()
                    .h(px(200.))
                    .items_center()
                    .justify_center()
                    .child(empty_state(
                        "No games in this queue among the loaded matches.",
                    )),
            )
        })
        .children(groups.into_iter().enumerate().map(|(gi, g)| {
            let rows: Vec<Div> =
                g.champions
                    .chunks(COLUMNS)
                    .enumerate()
                    .map(|(ri, chunk)| {
                        div().flex().gap(px(8.)).children(
                            chunk.iter().enumerate().map(|(ci, t)| {
                                tile(t, state, entity, gi * 1000 + ri * COLUMNS + ci)
                            }),
                        )
                    })
                    .collect();
            left_card().child(
                div()
                    .flex()
                    .p(px(24.))
                    .child(
                        div()
                            .w(px(266.))
                            .flex_none()
                            .flex()
                            .gap(px(23.))
                            .child(
                                div()
                                    .size(px(52.))
                                    .flex_none()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded_full()
                                    .bg(theme::STATS_CARD)
                                    .border_1()
                                    .border_color(theme::STATS_BORDER)
                                    .child(role_icon(g.role, px(20.), theme::TEXT)),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .child(
                                        div()
                                            .text_size(px(24.))
                                            .line_height(px(30.))
                                            .text_color(theme::TEXT)
                                            .child(match g.role {
                                                Some(_) => role_name(g.role),
                                                None => "No Role",
                                            }),
                                    )
                                    .when(g.total.has_lp, |d| {
                                        d.child(
                                            div()
                                                .text_size(px(22.))
                                                .line_height(px(32.))
                                                .font_weight(theme::SEMIBOLD)
                                                .text_color(theme::TEXT_LABEL)
                                                .child(lp_label(g.total.lp)),
                                        )
                                    })
                                    .child(
                                        div()
                                            .text_size(theme::LABEL)
                                            .line_height(px(17.))
                                            .text_color(theme::TEXT_HINT)
                                            .child(format!(
                                                "{}W - {}L",
                                                g.total.wins, g.total.losses
                                            )),
                                    ),
                            ),
                    )
                    .child(div().flex().flex_col().gap(px(8.)).children(rows)),
            )
        }))
}
