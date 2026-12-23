//! The list tabs: Pro Builds, One Tricks, Counters, Synergies, and the
//! Abilities tab.

use std::collections::HashMap;

use gpui::{
    AnyElement, Context, Div, HighlightStyle, IntoElement, StyledText, div, prelude::*, px,
};
use rl_engine::blitz::{MatchupStats, ProMatch};
use rl_engine::builds::stats_role;
use rl_engine::ddragon::ImageKind;
use rl_engine::stats::Role;
use rl_engine::{ChampionPart, PartKey};

use super::build::{max_order, skills};
use super::{
    ChampionPage, Ctx, ROLES, block_skeleton, filter_row, patch_label, tier_cell, time_ago,
    value_with_bar,
};
use crate::components::{
    TableColumn, card, champion_icon, empty_state, item_icon, rank_emblem, role_icon,
    role_segmented, rune_icon, table_header, table_row, tabular, toggle, truncate_chars,
};
use crate::format::{format_count, format_percent};
use crate::sized_image::sized_img;
use crate::theme;
use crate::views::build_widget::{key_color, strip_html};

/// Rows shown in the counters tables.
const COUNTER_ROWS: usize = 20;

impl ChampionPage {
    /// The Pro Builds tab: role filter, a summary row and one row per game.
    pub(super) fn pro_builds(&self, ctx: &Ctx, cx: &Context<Self>) -> Div {
        let list = ctx.show(
            PartKey::ProMatches,
            || block_skeleton(500.),
            |part| {
                let ChampionPart::ProMatches(matches) = part else {
                    return div();
                };
                if matches.is_empty() {
                    return card().child(empty_state(format!(
                        "No recent pro games on {} in this role.",
                        ctx.name
                    )));
                }
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(pro_summary(ctx, matches).mb(px(4.)))
                    .children(
                        matches
                            .iter()
                            .enumerate()
                            .map(|(i, m)| pro_match_row(ctx, i, m)),
                    )
            },
        );
        div()
            .flex()
            .flex_col()
            .gap(px(super::BLOCK_GAP))
            .child(filter_row().child(self.role_filter(ctx, cx)))
            .child(list)
    }

    /// The One Tricks tab: role and region filters and the player table.
    pub(super) fn one_tricks(&self, ctx: &Ctx, cx: &Context<Self>) -> Div {
        let table = ctx.show(
            PartKey::OneTricks,
            || block_skeleton(600.),
            |part| {
                let ChampionPart::OneTricks(players) = part else {
                    return div();
                };
                if players.is_empty() {
                    return card().child(empty_state(format!(
                        "No one-trick players found for {} in this role.",
                        ctx.name
                    )));
                }
                let (column, desc) = self.ui.otp_sort;
                let mut players = players.clone();
                players.sort_by(|a, b| {
                    let key = |p: &rl_engine::blitz::OtpPlayer| match column {
                        4 => p.games as f64,
                        5 => p.champion_share,
                        6 => p.win_rate,
                        _ => p.otp_score,
                    };
                    let order = key(a).total_cmp(&key(b));
                    if desc { order.reverse() } else { order }
                });
                let columns = [
                    TableColumn::flex("Player"),
                    TableColumn {
                        label: "Rank".into(),
                        width: Some(px(236.)),
                        centered: false,
                        info: false,
                    },
                    TableColumn::fixed("Favorite Keystone", px(159.)),
                    TableColumn::fixed("OTP Score", px(109.)),
                    TableColumn::fixed("Games", px(86.)),
                    TableColumn::fixed("Pick Rate", px(101.)),
                    TableColumn::fixed("Win Rate", px(90.)),
                ];
                let sort = Self::on_index(cx, |ui, i| {
                    if i >= 3 {
                        ui.otp_sort = if ui.otp_sort.0 == i {
                            (i, !ui.otp_sort.1)
                        } else {
                            (i, true)
                        };
                    }
                });
                let max_score = players.iter().map(|p| p.otp_score).fold(1.0, f64::max);
                let max_games = players.iter().map(|p| p.games).max().unwrap_or(1).max(1);
                card()
                    .p_0()
                    .overflow_hidden()
                    .gap_0()
                    .child(table_header(
                        "champion-otp-header",
                        &columns,
                        Some((column, desc)),
                        Some(sort),
                    ))
                    .children(players.iter().enumerate().map(|(i, p)| {
                        let colors = theme::rank_colors(&p.rank_tier);
                        let tier = title_case(&p.rank_tier);
                        let apex = matches!(
                            p.rank_tier.as_str(),
                            "MASTER" | "GRANDMASTER" | "CHALLENGER"
                        );
                        let rank_text = if apex {
                            format!("{} LP", format_count(p.league_points))
                        } else {
                            p.rank_division.clone()
                        };
                        let wr_color = if p.win_rate >= 0.5 {
                            theme::WIN
                        } else {
                            theme::LOSS
                        };
                        table_row(
                            ("champion-otp-row", i),
                            &columns,
                            [
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(theme::SPACE_3)
                                    .child(super::player_avatar(
                                        ctx.champion_image(ctx.id),
                                        &p.game_name,
                                        &p.region,
                                        px(40.),
                                        theme::SHADE0,
                                    ))
                                    .child(
                                        div()
                                            .flex()
                                            .flex_col()
                                            .child(
                                                div()
                                                    .text_size(px(15.))
                                                    .font_weight(theme::BOLD)
                                                    .text_color(theme::TEXT)
                                                    .child(truncate_chars(&p.game_name, 20)),
                                            )
                                            .child(
                                                div()
                                                    .text_size(theme::CAPTION)
                                                    .text_color(theme::TEXT_HINT)
                                                    .child(format!("#{}", p.tag_line)),
                                            ),
                                    )
                                    .into_any_element(),
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(theme::SPACE_2)
                                    .child(rank_emblem(&p.rank_tier, px(20.)))
                                    .child(
                                        div()
                                            .text_size(theme::BODY)
                                            .font_weight(theme::SEMIBOLD)
                                            .text_color(colors.text)
                                            .child(tier),
                                    )
                                    .child(
                                        tabular(div())
                                            .text_size(theme::BODY)
                                            .text_color(theme::TEXT_SECONDARY)
                                            .child(rank_text),
                                    )
                                    .into_any_element(),
                                rune_icon(ctx.state.rune_image(p.keystone_id), px(24.)),
                                value_with_bar(
                                    format!("{:.0}", p.otp_score),
                                    theme::STATS_LABEL,
                                    (p.otp_score / max_score) as f32,
                                ),
                                value_with_bar(
                                    format_count(p.games),
                                    theme::STATS_LABEL,
                                    p.games as f32 / max_games as f32,
                                ),
                                value_with_bar(
                                    format!("{:.0}%", p.champion_share * 100.),
                                    theme::STATS_LABEL,
                                    p.champion_share as f32,
                                ),
                                value_with_bar(
                                    format!("{:.0}%", p.win_rate * 100.),
                                    wr_color,
                                    p.win_rate as f32,
                                ),
                            ],
                        )
                    }))
            },
        );
        div()
            .flex()
            .flex_col()
            .gap(px(super::BLOCK_GAP))
            .child(
                filter_row()
                    .child(self.role_filter(ctx, cx))
                    .child(self.region_filter()),
            )
            .child(table)
    }

    /// The Counters tab: the "strong against" and "weak against" tables.
    pub(super) fn counters(&self, ctx: &Ctx, cx: &Context<Self>) -> Div {
        let laning = self.ui.laning_only;
        let patch = ctx.ranked_stats().map(|s| s.stats.patch);
        let filters = filter_row()
            .child(self.role_filter(ctx, cx))
            .child(self.rank_filter(ctx, cx))
            .child(self.region_filter())
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(theme::SPACE_2)
                    .px(theme::SPACE_2)
                    .text_size(theme::BODY)
                    .text_color(theme::TEXT_SECONDARY)
                    .child("Laning Only")
                    .child(toggle("champion-laning-only", laning, {
                        let page = cx.weak_entity();
                        move |on, _, cx| {
                            page.update(cx, |page, cx| {
                                page.ui.laning_only = on;
                                cx.notify();
                            })
                            .ok();
                        }
                    })),
            )
            .when_some(patch, |d, p| d.child(patch_label(&p)));
        let tables = ctx.show(
            PartKey::Matchups,
            || block_skeleton(600.),
            |part| {
                let ChampionPart::Matchups(rows) = part else {
                    return div();
                };
                // Percentage points: the win rate against this opponent minus
                // the champion's overall win rate; with "Laning Only", the lane
                // win rate minus 50%.
                let pp = |m: &MatchupStats| {
                    if laning {
                        m.lane_win_rate.map_or(0., |wr| wr - 0.5)
                    } else {
                        m.pp()
                    }
                };
                let wr = |m: &MatchupStats| {
                    if laning {
                        m.lane_win_rate.unwrap_or(m.win_rate)
                    } else {
                        m.win_rate
                    }
                };
                let mut strong: Vec<&MatchupStats> = rows.iter().filter(|m| pp(m) > 0.).collect();
                strong.sort_by(|a, b| pp(b).total_cmp(&pp(a)));
                let mut weak: Vec<&MatchupStats> = rows.iter().filter(|m| pp(m) < 0.).collect();
                weak.sort_by(|a, b| pp(a).total_cmp(&pp(b)));
                if strong.is_empty() && weak.is_empty() {
                    return card().child(empty_state(format!(
                        "Not enough matchup data for {} in this role yet.",
                        ctx.name
                    )));
                }
                let table = |id: &'static str,
                             title: String,
                             rows: &[&MatchupStats],
                             desc: bool| {
                    let columns = [
                        TableColumn::flex("Champion"),
                        TableColumn::fixed("Tier", px(86.)),
                        TableColumn::fixed("PP", px(84.)).with_info(),
                        TableColumn::fixed("Win Rate", px(98.)),
                        TableColumn::fixed("Games", px(80.)),
                    ];
                    let max_pp = rows.iter().map(|m| pp(m).abs()).fold(0.001, f64::max);
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .flex()
                        .flex_col()
                        .gap(theme::SPACE_2)
                        .child(
                            div()
                                .text_size(theme::SECTION)
                                .font_weight(theme::SEMIBOLD)
                                .text_color(theme::TEXT)
                                .child(title),
                        )
                        .child(
                            card()
                                .p_0()
                                .overflow_hidden()
                                .gap_0()
                                .child(table_header(id, &columns, Some((2, desc)), None))
                                .children(rows.iter().take(COUNTER_ROWS).enumerate().map(
                                    |(i, m)| {
                                        let value = pp(m);
                                        let color = if value >= 0. {
                                            theme::ONLINE
                                        } else {
                                            theme::LOSS
                                        };
                                        let win = wr(m);
                                        let wr_color =
                                            if win >= 0.5 { theme::WIN } else { theme::LOSS };
                                        let name = ctx.champion_name(m.opponent_id);
                                        let entity = ctx.entity.clone();
                                        let opponent = m.opponent_id;
                                        let role = ctx.role;
                                        table_row(
                                            gpui::ElementId::named_usize(id, i),
                                            &columns,
                                            [
                                                div()
                                                    .flex()
                                                    .items_center()
                                                    .gap(theme::SPACE_2)
                                                    .child(
                                                        div()
                                                            .rounded(px(4.))
                                                            .border_1()
                                                            .border_color(color)
                                                            .child(champion_icon(
                                                                ctx.champion_image(m.opponent_id),
                                                                &name,
                                                                px(30.),
                                                            )),
                                                    )
                                                    .child(
                                                        div()
                                                            .text_size(theme::BODY)
                                                            .font_weight(theme::SEMIBOLD)
                                                            .text_color(theme::TEXT)
                                                            .child(truncate_chars(&name, 14)),
                                                    )
                                                    .into_any_element(),
                                                tier_cell(m.tier, px(20.)),
                                                value_with_bar(
                                                    format!(
                                                        "{}{:.1} pp",
                                                        if value >= 0. { "+" } else { "" },
                                                        value * 100.
                                                    ),
                                                    color,
                                                    (value.abs() / max_pp) as f32,
                                                ),
                                                value_with_bar(
                                                    format!("{:.0}%", win * 100.),
                                                    wr_color,
                                                    win as f32,
                                                ),
                                                tabular(div())
                                                    .text_size(theme::TAB)
                                                    .font_weight(theme::SEMIBOLD)
                                                    .text_color(theme::STATS_LABEL)
                                                    .child(format_count(m.games))
                                                    .into_any_element(),
                                            ],
                                        )
                                        .cursor_pointer()
                                        .on_click(
                                            move |_, _, cx| {
                                                entity.update(cx, |state, cx| {
                                                    state.open_champion(opponent, role, cx)
                                                });
                                            },
                                        )
                                    },
                                )),
                        )
                };
                div()
                    .flex()
                    .gap(theme::SPACE_4)
                    .child(table(
                        "champion-strong",
                        format!("{} is strong against", ctx.name),
                        &strong,
                        true,
                    ))
                    .child(table(
                        "champion-weak",
                        format!("{} is weak against", ctx.name),
                        &weak,
                        false,
                    ))
            },
        );
        div()
            .flex()
            .flex_col()
            .gap(px(super::BLOCK_GAP))
            .child(filters)
            .child(tables)
    }

    /// The Synergies tab: search, own role, ally role, rank and region,
    /// then the duo table.
    pub(super) fn synergies(&self, ctx: &Ctx, cx: &Context<Self>) -> Div {
        let ally = self.ui.ally;
        let page = cx.weak_entity();
        let ally_roles: Vec<Option<Role>> =
            ROLES.iter().copied().filter(|r| *r != ctx.role).collect();
        // Neither group offers the role picked in the other one.
        let own_roles: Vec<Option<Role>> = ROLES
            .iter()
            .copied()
            .filter(|r| *r != Some(ally) || *r == ctx.role)
            .collect();
        let filters = filter_row()
            .child(div().w(px(201.)).child(self.search.clone()))
            .child(self.role_filter_of(ctx, &own_roles, cx))
            .child(
                div()
                    .px(theme::SPACE_1)
                    .text_size(theme::BODY)
                    .text_color(theme::TEXT_SECONDARY)
                    .child("with"),
            )
            .child(role_segmented(
                "champion-ally-role",
                &ally_roles,
                Some(ally),
                move |role, _, cx| {
                    if let Some(role) = role {
                        page.update(cx, |page, cx| {
                            page.ui.ally = role;
                            cx.notify();
                        })
                        .ok();
                    }
                },
            ))
            .child(self.rank_filter(ctx, cx))
            .child(self.region_filter());
        let query = self.search.read(cx).text().trim().to_lowercase();
        let table = ctx.show(
            PartKey::Synergies(ally),
            || block_skeleton(600.),
            |part| {
                let ChampionPart::Synergies(rows) = part else {
                    return div();
                };
                let rows: Vec<_> = rows
                    .iter()
                    .filter(|s| {
                        query.is_empty()
                            || ctx.champion_name(s.ally_id).to_lowercase().contains(&query)
                    })
                    .collect();
                if rows.is_empty() {
                    return card().child(empty_state(if query.is_empty() {
                        format!("No duo data for {} with this role yet.", ctx.name)
                    } else {
                        "No champion matches the search.".to_owned()
                    }));
                }
                let columns = [
                    TableColumn::fixed("Rank", px(94.)),
                    TableColumn::flex("Champion"),
                    TableColumn::fixed("Tier", px(84.)),
                    TableColumn::fixed("Win Rate", px(130.)),
                    TableColumn::fixed("Win Rate Delta", px(190.)),
                    TableColumn::fixed("Games", px(128.)),
                ];
                let max_games = rows.iter().map(|s| s.games).max().unwrap_or(1).max(1);
                let max_delta = rows
                    .iter()
                    .map(|s| s.win_rate_delta.abs())
                    .fold(0.001, f64::max);
                card()
                    .p_0()
                    .overflow_hidden()
                    .gap_0()
                    .child(table_header(
                        "champion-syn-header",
                        &columns,
                        Some((2, true)),
                        None,
                    ))
                    .children(rows.iter().enumerate().map(|(i, s)| {
                        let name = ctx.champion_name(s.ally_id);
                        let ally_role = s.ally_role.map(stats_role);
                        table_row(
                            ("champion-syn-row", i),
                            &columns,
                            [
                                tabular(div())
                                    .text_size(theme::TAB)
                                    .font_weight(theme::SEMIBOLD)
                                    .text_color(theme::STATS_LABEL)
                                    .child((i + 1).to_string())
                                    .into_any_element(),
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(theme::SPACE_2)
                                    .child(own_portrait(ctx))
                                    .child(
                                        role_icon(ctx.role, px(17.), theme::TEXT_HINT).mr(px(11.)),
                                    )
                                    .child(champion_icon(
                                        ctx.champion_image(s.ally_id),
                                        &name,
                                        px(40.),
                                    ))
                                    .child(role_icon(ally_role, px(18.), theme::TEXT))
                                    .child(
                                        div()
                                            .text_size(theme::BODY)
                                            .font_weight(theme::SEMIBOLD)
                                            .text_color(theme::TEXT)
                                            .child(name),
                                    )
                                    .into_any_element(),
                                tier_cell(s.tier, px(20.)),
                                value_with_bar(
                                    format_percent(s.win_rate),
                                    theme::WIN,
                                    s.win_rate as f32,
                                ),
                                value_with_bar(
                                    format!(
                                        "{}{:.1}%",
                                        if s.win_rate_delta >= 0. { "+" } else { "" },
                                        s.win_rate_delta * 100.
                                    ),
                                    theme::STATS_LABEL,
                                    (s.win_rate_delta.abs() / max_delta) as f32,
                                ),
                                value_with_bar(
                                    format_count(s.games),
                                    theme::STATS_LABEL,
                                    s.games as f32 / max_games as f32,
                                ),
                            ],
                        )
                    }))
            },
        );
        div()
            .flex()
            .flex_col()
            .gap(px(super::BLOCK_GAP))
            .child(filters)
            .child(table)
    }

    /// The Abilities tab: the five ability icons and the selected ability's
    /// name, cooldown, cost, range and description from Data Dragon.
    pub(super) fn abilities(&self, ctx: &Ctx, cx: &Context<Self>) -> Div {
        let Some(detail) = ctx.detail else {
            let loading = ctx.state.champion.loading();
            return if loading {
                block_skeleton(300.)
            } else {
                card().child(empty_state(
                    "Ability details are not available. Data Dragon could not be reached.",
                ))
            };
        };
        let selected = self.ui.ability.min(detail.spells.len());
        let mut keys: Vec<(&str, Option<std::path::PathBuf>)> = vec![(
            "P",
            ctx.state
                .image(ImageKind::Passive, &detail.passive.image.full),
        )];
        keys.extend(
            detail
                .spells
                .iter()
                .zip(["Q", "W", "E", "R"])
                .map(|(s, k)| (k, ctx.state.image(ImageKind::Spell, &s.image.full))),
        );
        // Each key letter sits left of its 32px icon, as in the reference.
        let icons = div()
            .flex()
            .gap(px(8.))
            .children(keys.into_iter().enumerate().map(|(i, (key, image))| {
                let active = i == selected;
                div()
                    .id(("champion-ability", i))
                    .flex()
                    .items_start()
                    .gap(px(2.))
                    .cursor_pointer()
                    .on_click(Self::on(cx, move |ui| ui.ability = i))
                    .child(
                        div()
                            .text_size(theme::META)
                            .font_weight(theme::BOLD)
                            .text_color(theme::TEXT)
                            .child(key),
                    )
                    .child(
                        div()
                            .rounded(px(4.))
                            .border_2()
                            .border_color(if active {
                                theme::AP
                            } else {
                                gpui::transparent_black().into()
                            })
                            .when(!active, |d| d.opacity(0.8).hover(|s| s.opacity(1.)))
                            .child(item_icon(image, px(32.))),
                    )
            }));
        let (title, rows, description) = if selected == 0 {
            (
                format!("{} (Passive)", detail.passive.name),
                Vec::new(),
                detail.passive.description.clone(),
            )
        } else {
            let spell = &detail.spells[selected - 1];
            let key = ["Q", "W", "E", "R"][selected - 1];
            let cost = if spell.cost_burn.is_empty() || spell.cost_burn == "0" {
                "0".to_owned()
            } else {
                spell.cost_burn.replace('/', " / ")
            };
            let mut rows = vec![
                ("Cooldown", spell.cooldown_burn.replace('/', " / ")),
                ("Cost", cost),
            ];
            if !spell.range_burn.is_empty() && spell.range_burn != "25000" {
                rows.push(("Range", spell.range_burn.replace('/', " / ")));
            }
            (
                format!("{} ({key})", spell.name),
                rows,
                spell.description.clone(),
            )
        };
        card()
            .gap_0()
            .p(px(24.))
            .min_h(px(420.))
            .child(icons)
            .child(div().flex_1().min_h(px(160.)))
            .child(
                div()
                    .mb(px(10.))
                    .text_size(px(18.))
                    .font_weight(theme::BOLD)
                    .text_color(theme::TEXT)
                    .child(title),
            )
            .children(rows.into_iter().map(|(label, value)| {
                div()
                    .flex()
                    .gap(theme::SPACE_1)
                    .text_size(theme::BODY)
                    .line_height(px(23.))
                    .child(
                        div()
                            .font_weight(theme::BOLD)
                            .text_color(theme::TEXT)
                            .child(format!("{label}:")),
                    )
                    .child(
                        tabular(div())
                            .font_weight(theme::SEMIBOLD)
                            .text_color(theme::BLUE)
                            .child(value),
                    )
            }))
            .child(
                div()
                    .mt(px(12.))
                    .max_w(px(640.))
                    .text_size(theme::BODY)
                    .text_color(theme::TEXT_SECONDARY)
                    .child(ability_text(&description)),
            )
    }
}

/// The page's champion in a synergy row: small, gray and dimmed, since it
/// is the same in every row.
fn own_portrait(ctx: &Ctx) -> Div {
    div()
        .size(px(28.))
        .flex_none()
        .opacity(0.35)
        .children(ctx.champion_image(ctx.id).map(|path| {
            sized_img(path)
                .size(px(28.))
                .rounded(px(4.))
                .grayscale(true)
        }))
}

/// Game terms of an ability description that name no color of their own.
const KEYWORD: gpui::Rgba = theme::hex(0xFFF673);

/// An ability description from Data Dragon. The game terms it marks with
/// `<font color='#FFF673'>` are bold in that color.
fn ability_text(description: &str) -> StyledText {
    let (text, terms) = marked_terms(description);
    StyledText::new(text).with_highlights(terms.into_iter().map(|(range, color)| {
        (
            range,
            HighlightStyle {
                color: Some(color.into()),
                font_weight: Some(theme::BOLD),
                ..HighlightStyle::default()
            },
        )
    }))
}

/// A description as plain text, with the byte range and color of every
/// `<font>` part.
fn marked_terms(description: &str) -> (String, Vec<(std::ops::Range<usize>, gpui::Rgba)>) {
    // Control characters stand in for the tags while strip_html removes
    // the other markup.
    const OPEN: char = '\u{1}';
    const CLOSE: char = '\u{2}';
    let mut colors = Vec::new();
    let mut marked = String::with_capacity(description.len());
    let mut rest = description;
    while let Some(start) = rest.find("<font") {
        let Some(len) = rest[start..].find('>') else {
            break;
        };
        let tag = &rest[start..start + len];
        colors.push(
            tag.split_once('#')
                .and_then(|(_, hex)| u32::from_str_radix(hex.get(..6)?, 16).ok())
                .map_or(KEYWORD, theme::hex),
        );
        marked.push_str(&rest[..start]);
        marked.push(OPEN);
        rest = &rest[start + len + 1..];
    }
    marked.push_str(rest);
    let plain = strip_html(&marked.replace("</font>", &CLOSE.to_string()));

    let mut colors = colors.into_iter();
    let mut text = String::with_capacity(plain.len());
    let mut open = None;
    let mut terms = Vec::new();
    for c in plain.chars() {
        match c {
            OPEN => open = colors.next().map(|color| (text.len(), color)),
            CLOSE => {
                if let Some((start, color)) = open.take()
                    && start < text.len()
                {
                    terms.push((start..text.len(), color));
                }
            }
            c => text.push(c),
        }
    }
    (text, terms)
}

/// "Grandmaster" from "GRANDMASTER".
fn title_case(text: &str) -> String {
    let lower = text.to_lowercase();
    let mut chars = lower.chars();
    chars
        .next()
        .map(|c| c.to_uppercase().collect::<String>() + chars.as_str())
        .unwrap_or_default()
}

/// The summary over the listed pro games: win rate, KDA, keystones,
/// starting items, common items and skill order.
fn pro_summary(ctx: &Ctx, matches: &[ProMatch]) -> Div {
    let games = matches.len().max(1) as f64;
    let wins = matches.iter().filter(|m| m.win).count() as f64;
    let (k, d, a) = matches.iter().fold((0, 0, 0), |(k, d, a), m| {
        (k + m.kills, d + m.deaths, a + m.assists)
    });
    let kda = (k + a) as f64 / (d.max(1)) as f64;
    let top = |ids: &mut dyn Iterator<Item = i64>, n: usize| -> Vec<i64> {
        let mut counts: HashMap<i64, usize> = HashMap::new();
        let mut order = Vec::new();
        for id in ids.filter(|&id| id > 0) {
            let c = counts.entry(id).or_insert(0);
            if *c == 0 {
                order.push(id);
            }
            *c += 1;
        }
        order.sort_by(|a, b| counts[b].cmp(&counts[a]));
        order.truncate(n);
        order
    };
    let keystones = top(
        &mut matches.iter().filter_map(|m| m.runes.first().copied()),
        4,
    );
    let common = top(&mut matches.iter().flat_map(|m| m.items.iter().copied()), 6);
    let first = top(
        &mut matches.iter().filter_map(|m| m.build_path.first().copied()),
        2,
    );
    let order = matches
        .first()
        .map(|m| max_order(&skills(&m.skill_order)))
        .unwrap_or([
            rl_engine::stats::Skill::Q,
            rl_engine::stats::Skill::W,
            rl_engine::stats::Skill::E,
        ]);
    let block = |label: &'static str, content: AnyElement| {
        div()
            .flex()
            .flex_col()
            .gap(theme::SPACE_1)
            .child(
                div()
                    .text_size(theme::MICRO)
                    .font_weight(theme::SEMIBOLD)
                    .text_color(theme::TEXT_LABEL)
                    .child(label.to_uppercase()),
            )
            .child(content)
    };
    let icons = |ids: &[i64], rune: bool| -> AnyElement {
        div()
            .flex()
            .gap(px(3.))
            .children(ids.iter().map(|&id| {
                if rune {
                    rune_icon(ctx.state.rune_image(id), px(28.))
                } else {
                    item_icon(ctx.state.item_image(id), px(28.))
                }
            }))
            .into_any_element()
    };
    let big = |text: String| -> AnyElement {
        tabular(div())
            .text_size(px(18.))
            .font_weight(theme::BOLD)
            .text_color(theme::TEXT)
            .child(text)
            .into_any_element()
    };
    div()
        .flex()
        .flex_wrap()
        .justify_between()
        .gap(theme::SPACE_4)
        .px(theme::SPACE_1)
        .pb(theme::SPACE_2)
        .child(block("Win Rate", big(format_percent(wins / games))))
        .child(block("KDA", big(format!("{kda:.2}"))))
        .child(block("Keystones", icons(&keystones, true)))
        .child(block("Starting Items", icons(&first, false)))
        .child(block("Common Items", icons(&common, false)))
        .child(block(
            "Skill Order",
            div()
                .flex()
                .gap(theme::SPACE_2)
                .children(order.iter().map(|&s| {
                    div()
                        .size(px(28.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(4.))
                        .bg(theme::alpha(key_color(s), 0.12))
                        .text_size(theme::TAB)
                        .font_weight(theme::BOLD)
                        .text_color(key_color(s))
                        .child(s.as_char().to_string())
                }))
                .into_any_element(),
        ))
}

/// One pro game, 76px: result bar, time, player, role, champion vs
/// opponent, KDA, runes, spells and items, at the reference's x offsets.
fn pro_match_row(ctx: &Ctx, i: usize, m: &ProMatch) -> AnyElement {
    let bar = if m.win {
        theme::STAT_LIME
    } else {
        theme::PRIMARY
    };
    let minutes = m.duration_secs / 60;
    let seconds = m.duration_secs % 60;
    let role = match m.lane.as_str() {
        "TOP" => Some(Role::Top),
        "JUNGLE" => Some(Role::Jungle),
        "MID" | "MIDDLE" => Some(Role::Middle),
        "BOT" | "BOTTOM" | "ADC" => Some(Role::Bottom),
        "SUPPORT" | "UTILITY" => Some(Role::Utility),
        _ => ctx.role,
    };
    let mut items = m.items.clone();
    items.resize(6, 0);
    div()
        .id(("champion-pro-match", i))
        .flex()
        .items_center()
        .h(px(76.))
        .pr(theme::SPACE_4)
        .bg(gpui::linear_gradient(
            90.,
            gpui::linear_color_stop(theme::mix(theme::SURFACE, bar, 0.08), 0.),
            gpui::linear_color_stop(theme::SURFACE, 1.),
        ))
        .rounded(px(16.))
        .overflow_hidden()
        .child(
            div()
                .flex_none()
                .w(px(4.))
                .h(px(56.))
                .ml(px(10.))
                .rounded(px(2.))
                .bg(bar),
        )
        .child(
            div()
                .flex_none()
                .w(px(113.))
                .ml(px(25.))
                .flex()
                .flex_col()
                .child(
                    div()
                        .text_size(theme::BODY)
                        .font_weight(theme::BOLD)
                        .text_color(theme::TEXT)
                        .child(time_ago(m.timestamp_ms)),
                )
                .child(
                    tabular(div())
                        .text_size(theme::META)
                        .font_weight(theme::SEMIBOLD)
                        .text_color(theme::TEXT_HINT)
                        .child(format!("{minutes}:{seconds:02}")),
                ),
        )
        .child(super::player_avatar(
            None,
            &m.player,
            &m.region,
            px(52.),
            theme::WIN,
        ))
        .child(
            div()
                .flex_none()
                .w(px(130.))
                .ml(px(16.))
                .flex()
                .flex_col()
                .child(
                    div()
                        .text_size(px(15.))
                        .font_weight(theme::BOLD)
                        .text_color(theme::TEXT)
                        .child(truncate_chars(&m.player, 14)),
                )
                .child(
                    div()
                        .text_size(theme::BODY)
                        .text_color(theme::TEXT_LABEL)
                        .child(truncate_chars(&m.team, 16)),
                ),
        )
        .child(
            div()
                .ml(px(2.))
                .child(role_icon(role, px(18.), theme::TEXT)),
        )
        .child(
            div()
                .flex_none()
                .flex()
                .items_center()
                .gap(px(8.))
                .ml(px(37.))
                .child(champion_icon(
                    ctx.champion_image(m.champion_id),
                    &ctx.name,
                    px(32.),
                ))
                .child(
                    div()
                        .text_size(theme::MICRO)
                        .text_color(theme::TEXT_HINT)
                        .child("vs"),
                )
                .child(champion_icon(
                    ctx.champion_image(m.opponent_id),
                    &ctx.champion_name(m.opponent_id),
                    px(32.),
                )),
        )
        .child(
            tabular(div())
                .flex_none()
                .w(px(160.))
                .text_center()
                .text_size(theme::HEADING)
                .font_weight(theme::BOLD)
                .text_color(theme::TEXT)
                .child(format!("{} / {} / {}", m.kills, m.deaths, m.assists)),
        )
        .child(
            div()
                .flex_none()
                .flex()
                .items_end()
                .child(rune_icon(
                    ctx.state.rune_image(m.runes.first().copied().unwrap_or(0)),
                    px(34.),
                ))
                .child(rune_icon(ctx.state.rune_image(m.secondary_tree), px(16.))),
        )
        .child(
            div().flex_none().flex().gap(px(2.)).ml(px(22.)).children(
                m.spells
                    .iter()
                    .take(2)
                    .map(|&s| item_icon(ctx.state.spell_image(s), px(26.))),
            ),
        )
        .child(div().flex_1())
        .child(
            div().flex().flex_none().gap(px(4.)).children(
                items
                    .iter()
                    .map(|&id| item_icon(ctx.state.item_image(id).filter(|_| id > 0), px(32.))),
            ),
        )
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marked_terms_keep_their_color() {
        let (text, terms) = marked_terms(
            "She throws a <font color='#FFF673'>Dagger</font> at a foe.<br>It deals \
             <magicDamage>magic damage</magicDamage> and leaves <font>Venom</font>.",
        );
        assert_eq!(
            text,
            "She throws a Dagger at a foe.\nIt deals magic damage and leaves Venom."
        );
        let found: Vec<_> = terms.iter().map(|(r, c)| (&text[r.clone()], *c)).collect();
        assert_eq!(found, vec![("Dagger", KEYWORD), ("Venom", KEYWORD)]);
        assert_eq!(marked_terms("a < b").1, vec![]);
    }
}
