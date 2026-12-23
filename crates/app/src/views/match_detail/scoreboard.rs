//! The Overview tab: both teams' scoreboards (or the Arena teams by
//! placement), and the bans next to the tabs.
//!
//! A row is 47px: champion with level, spells and runes, name, the
//! performance rank pill, the solo queue rank, items (augments in modes
//! that have them), KDA, CS and kill participation, and damage to
//! champions with a bar scaled to the game's highest damage. Modes with
//! augments leave out spells and runes, and Arena the pill too.

use gpui::{Div, Entity, Rgba, div, prelude::*, px};
use rl_engine::profile::{MatchDetailView, MatchView, PlayerStats};

use crate::assets::icons;
use crate::components::{
    Objective, avatar, champion_icon, icon, item_icon, objective_icon, outlined_text, rank_emblem,
    rune_icon, tabular, tooltip, truncate_chars,
};
use crate::format::format_count;
use crate::state::AppState;
use crate::theme;
use crate::views::match_detail::rank_labels;
use crate::views::profile::cards::title_case;

/// Riot's Arena subteam names by subteam id.
pub fn subteam_name(id: i64) -> &'static str {
    match id {
        1 => "Poro",
        2 => "Minion",
        3 => "Scuttle",
        4 => "Krug",
        5 => "Raptor",
        6 => "Sentinel",
        7 => "Wolf",
        8 => "Gromp",
        _ => "Team",
    }
}

/// Color of an Arena team header by placement.
fn placement_color(place: i64) -> Rgba {
    match place {
        1 => theme::RED,
        2 => theme::ARENA_SECOND,
        3 => theme::TURQ,
        4 => theme::YELLOW,
        _ => theme::TEXT_LABEL,
    }
}

/// Team color: blue side blue, red side red.
pub fn team_color(team_id: i64) -> Rgba {
    if team_id == 200 {
        theme::RED
    } else {
        theme::BLUE
    }
}

/// "S2", "G3", "M" for a rank, "-" when unranked.
fn short_rank(tier: &str, division: &str) -> String {
    let letter = match tier.to_ascii_uppercase().as_str() {
        "IRON" => "I",
        "BRONZE" => "B",
        "SILVER" => "S",
        "GOLD" => "G",
        "PLATINUM" => "P",
        "EMERALD" => "E",
        "DIAMOND" => "D",
        "MASTER" => "M",
        "GRANDMASTER" => "GM",
        "CHALLENGER" => "C",
        _ => return "-".to_owned(),
    };
    let n = match division {
        "I" => "1",
        "II" => "2",
        "III" => "3",
        "IV" => "4",
        _ => "",
    };
    format!("{letter}{n}")
}

/// The ten bans next to the tabs: blue side, "BANS", red side.
pub fn bans(game: &MatchView, state: &AppState) -> Div {
    let side = |team_id: i64| {
        let bans = game
            .team(team_id)
            .map(|t| t.bans.clone())
            .unwrap_or_default();
        div()
            .flex()
            .gap(px(2.))
            .children(bans.into_iter().map(|id| {
                let name = state.champion_name(id).unwrap_or("");
                div()
                    .size(px(24.))
                    .rounded(px(4.))
                    .overflow_hidden()
                    .child(champion_icon(state.champion_image(id), name, px(24.)))
            }))
    };
    let any = game.teams.iter().any(|t| !t.bans.is_empty());
    div().when(any, |d| {
        d.flex()
            .items_center()
            .gap(px(8.))
            .child(side(100))
            .child(
                div()
                    .text_size(theme::CAPTION)
                    .text_color(theme::TEXT_HINT)
                    .child("BANS"),
            )
            .child(side(200))
    })
}

/// Column widths, left to right.
const W_CHAMP: f32 = 86.;
const W_NAME: f32 = 136.;
const W_PILL: f32 = 70.;
const W_RANK: f32 = 82.;
const W_KDA: f32 = 188.;
const W_CS: f32 = 90.;
const W_DMG: f32 = 120.;

/// The Overview tab.
pub fn overview(
    game: &MatchView,
    puuid: &str,
    view: Option<&MatchDetailView>,
    state: &AppState,
    entity: &Entity<AppState>,
) -> Div {
    let labels = rank_labels(game);
    let max_damage = game
        .players
        .iter()
        .map(|p| p.damage_to_champions.total)
        .max()
        .unwrap_or(1)
        .max(1);
    let augments = game.players.iter().any(|p| !p.augments.is_empty());
    let ctx = Rows {
        game,
        puuid,
        view,
        state,
        entity,
        labels: &labels,
        max_damage,
        augments,
    };
    let mut body = div().flex().flex_col().p(px(8.)).gap(px(8.));
    if game.is_arena() {
        let mut teams: Vec<(i64, i64)> = game
            .players
            .iter()
            .map(|p| (p.placement, p.team(true)))
            .collect();
        teams.sort_unstable();
        teams.dedup_by_key(|t| t.1);
        for (place, team) in teams {
            let color = placement_color(place);
            let title = if place > 0 {
                format!(
                    "{} Place - {}",
                    rl_engine::match_analysis::ordinal(place as usize),
                    subteam_name(team)
                )
            } else {
                subteam_name(team).to_owned()
            };
            body = body.child(ctx.team_block(team, title, color, true));
        }
    } else {
        for team in [100, 200] {
            let title = if team == 100 { "Blue Team" } else { "Red Team" };
            body = body.child(ctx.team_block(team, title.to_owned(), team_color(team), false));
        }
    }
    body
}

/// Shared inputs of the rows.
struct Rows<'a> {
    game: &'a MatchView,
    puuid: &'a str,
    view: Option<&'a MatchDetailView>,
    state: &'a AppState,
    entity: &'a Entity<AppState>,
    labels: &'a [String],
    max_damage: i64,
    augments: bool,
}

impl Rows<'_> {
    fn team_block(&self, team: i64, title: String, color: Rgba, arena: bool) -> Div {
        let players: Vec<(usize, &PlayerStats)> = self
            .game
            .players
            .iter()
            .enumerate()
            .filter(|(_, p)| p.team(arena) == team)
            .collect();
        let (k, d, a) = players.iter().fold((0, 0, 0), |(k, d, a), (_, p)| {
            (k + p.kills, d + p.deaths, a + p.assists)
        });
        let gold: i64 = players.iter().map(|(_, p)| p.gold_earned).sum();
        let damage: i64 = players
            .iter()
            .map(|(_, p)| p.damage_to_champions.total)
            .sum();
        let blue = team == 100;
        let stat = |objective: Objective, value: i64, hint: &'static str| {
            div()
                .id(hint)
                .flex()
                .items_center()
                .gap(px(3.))
                .tooltip(tooltip(hint))
                .child(objective_icon(objective, px(18.)))
                .child(value.to_string())
        };
        // Structures, then epic monsters, like the reference.
        let objectives = (!arena).then(|| self.game.team(team)).flatten().map(|t| {
            div()
                .flex()
                .items_center()
                .child(
                    div()
                        .flex()
                        .gap(px(13.))
                        .child(stat(
                            Objective::Tower,
                            t.towers,
                            if blue { "Blue towers" } else { "Red towers" },
                        ))
                        .child(stat(
                            Objective::Inhibitor,
                            t.inhibitors,
                            if blue {
                                "Blue inhibitors"
                            } else {
                                "Red inhibitors"
                            },
                        )),
                )
                .child(
                    div()
                        .ml(px(135.))
                        .flex()
                        .gap(px(14.))
                        .child(stat(
                            Objective::Baron,
                            t.barons,
                            if blue { "Blue barons" } else { "Red barons" },
                        ))
                        .child(stat(
                            Objective::Dragon,
                            t.dragons,
                            if blue { "Blue dragons" } else { "Red dragons" },
                        ))
                        .child(stat(
                            Objective::Herald,
                            t.heralds,
                            if blue { "Blue heralds" } else { "Red heralds" },
                        )),
                )
        });
        let kda = format!("{k} / {d} / {a}");
        let header = div()
            .relative()
            .h(px(35.))
            .flex()
            .items_center()
            .px(px(16.))
            .bg(theme::STATS_CARD)
            // gpui does not clip children to the panel's round corners.
            .rounded_t(px(15.))
            .border_b_1()
            .border_color(theme::SHADE6)
            .text_size(theme::META)
            .text_color(theme::TEXT_LABEL)
            .child(
                div()
                    .w(px(W_CHAMP + W_NAME + 20.))
                    .font_weight(theme::SEMIBOLD)
                    .text_color(color)
                    .child(title),
            )
            .map(|d| {
                if arena {
                    // In the middle of the row; Arena has no objectives.
                    d.child(tabular(div()).flex_1().flex().justify_center().child(kda))
                        .child(div().w(px(W_CHAMP + W_NAME + 20. - W_DMG)))
                } else {
                    d.child(tabular(div()).w(px(150.)).child(kda))
                        .child(div().flex_1().children(objectives))
                }
            })
            .when(!arena, |d| {
                d.child(
                    div()
                        .w(px(194.))
                        .flex()
                        .items_center()
                        .justify_end()
                        .gap(px(4.))
                        .child(icon(icons::COIN, px(13.), theme::TEXT_LABEL))
                        .child(tabular(div()).child(format_count(gold))),
                )
            })
            .child(
                tabular(div())
                    .w(px(W_DMG))
                    .flex()
                    .justify_end()
                    .child(format!("{} DMG", format_count(damage))),
            );
        super::inner_panel().child(header).children(
            players
                .iter()
                .enumerate()
                .map(|(row, (i, p))| self.row(*i, p, color, row > 0)),
        )
    }

    fn row(&self, index: usize, p: &PlayerStats, color: Rgba, border: bool) -> impl IntoElement {
        let state = self.state;
        let me = !self.puuid.is_empty() && p.puuid == self.puuid;
        let label = self.labels.get(index).cloned().unwrap_or_default();
        let (pill, pill_text) = match label.as_str() {
            "MVP" => (theme::PLACE_MVP, theme::MVP),
            "2nd" => (theme::PLACE_SECOND, theme::BADGE_SILVER),
            "3rd" => (theme::PLACE_THIRD, theme::BADGE_BRONZE),
            _ => (theme::PLACE_REST, theme::TEXT_HINT),
        };
        let champion = state.champion_name(p.champion_id).unwrap_or("");
        let portrait = div()
            .relative()
            .size(px(32.))
            .child(
                div()
                    .size_full()
                    .rounded_full()
                    .border_2()
                    .border_color(color)
                    .overflow_hidden()
                    .child(avatar(
                        state.champion_image(p.champion_id),
                        champion,
                        px(28.),
                    )),
            )
            .child(
                div().absolute().bottom(px(-2.)).right_0().child(
                    outlined_text(p.champion_level.to_string())
                        .text_size(theme::CAPTION)
                        .line_height(px(14.))
                        .font_weight(theme::BOLD),
                ),
            );
        let small = |path, round: bool| {
            if round {
                rune_icon(path, px(16.))
            } else {
                div()
                    .size(px(16.))
                    .rounded(px(3.))
                    .overflow_hidden()
                    .child(item_icon(path, px(16.)))
                    .into_any_element()
            }
        };
        let loadout = div()
            .flex()
            .gap(px(2.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(small(state.spell_image(p.spells[0]), false))
                    .child(small(state.spell_image(p.spells[1]), false)),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(small(state.rune_image(p.keystone), true))
                    .child(small(state.rune_image(p.secondary_style), true)),
            );
        let rank = self.view.and_then(|v| v.ranks.get(&p.puuid));
        let rank_cell = div()
            .w(px(if self.augments { 57. } else { W_RANK }))
            .flex()
            .flex_col()
            .items_center()
            .gap(px(1.))
            .text_size(theme::MICRO)
            .text_color(theme::TEXT_HINT)
            .map(|d| match rank.filter(|r| r.is_ranked()) {
                Some(r) => d
                    .id(("score-rank", index))
                    .tooltip(tooltip(format!(
                        "{} {} {} LP",
                        title_case(&r.tier),
                        r.division,
                        r.league_points
                    )))
                    .child(rank_emblem(&r.tier, px(16.)))
                    .child(short_rank(&r.tier, &r.division))
                    .into_any_element(),
                None => d.child("-").into_any_element(),
            });
        // The role quest's slot exists on Summoner's Rift only.
        let quest = (!self.augments && !self.game.is_aram()).then_some(p.quest_item);
        let items =
            div()
                .flex_1()
                .pl(px(30.))
                .flex()
                .items_center()
                .gap(px(2.))
                .children(
                    p.items.iter().copied().chain(quest).map(|id| {
                        item_icon((id > 0).then(|| state.item_image(id)).flatten(), px(24.))
                    }),
                )
                .when(self.augments, |d| {
                    let list = super::hero::augments(self.game, &p.augments, state);
                    d.child(
                        div()
                            .ml(px(44.))
                            .w(px(4. * 26.))
                            .flex()
                            .flex_wrap()
                            .gap(px(2.))
                            .children(list.iter().enumerate().map(|(j, a)| {
                                super::hero::augment_icon(a, px(24.))
                                    .id(("augment", index * 10 + j))
                                    .tooltip(tooltip(a.name.clone()))
                            })),
                    )
                });
        let kda = p.kda();
        let kp = self
            .game
            .kill_participation(p)
            .map_or("-".to_owned(), |k| format!("{:.0}% KP", k * 100.0));
        let fraction = p.damage_to_champions.total as f32 / self.max_damage as f32;
        let player = p.clone();
        let entity = self.entity.clone();
        let lookup_id = p.riot_id();
        // Without spells and runes the name moves next to the portrait.
        let champ_w = if self.augments { 39. } else { W_CHAMP };
        // Without the pill the name gets part of its room.
        let name_w = W_NAME + if self.game.is_arena() { 28. } else { 0. };
        let kda_w = if self.augments { 170. } else { W_KDA };
        let cs_w = if self.augments { 70. } else { W_CS };
        div()
            .id(("score-row", index))
            .h(px(match (self.augments, p.augments.len()) {
                (true, 5..) => 59.,
                (true, _) => 42.,
                _ => 47.,
            }))
            .flex()
            .items_center()
            .px(px(12.))
            .when(border, |d| d.border_t_1().border_color(theme::SHADE6))
            .text_size(theme::META)
            .line_height(px(16.))
            .child(
                div()
                    .w(px(champ_w))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(portrait)
                    // Augment modes show no spells or runes in the reference.
                    .when(!self.augments, |d| d.child(loadout)),
            )
            .child(
                div()
                    .id(("score-name", index))
                    .w(px(name_w))
                    .font_weight(theme::SEMIBOLD)
                    .text_color(if me { theme::YELLOW } else { theme::TEXT })
                    // A lookup needs the full Riot ID.
                    .when(!me && !player.tag_line.is_empty(), |d| {
                        d.cursor_pointer()
                            .hover(|s| s.underline())
                            .on_click(move |_, _, cx| {
                                entity.update(cx, |s, cx| {
                                    s.lookup_summoner(&lookup_id, cx);
                                    s.open_profile(true, crate::views::ProfileTab::Overview, cx);
                                })
                            })
                    })
                    .child(truncate_chars(&player.game_name, 16)),
            )
            .when(!self.game.is_arena(), |d| {
                d.child(
                    div().w(px(W_PILL)).child(
                        div()
                            .w(px(40.))
                            .h(px(20.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(5.))
                            .bg(pill)
                            .font_weight(theme::SEMIBOLD)
                            .text_color(pill_text)
                            .child(label),
                    ),
                )
            })
            .child(rank_cell)
            .child(items)
            .child(
                div()
                    .w(px(kda_w))
                    .flex()
                    .flex_col()
                    .items_center()
                    .child(
                        tabular(div())
                            .font_weight(theme::SEMIBOLD)
                            .text_color(theme::TEXT)
                            .child(format!("{} / {} / {}", p.kills, p.deaths, p.assists)),
                    )
                    .child(
                        tabular(div())
                            .font_weight(theme::SEMIBOLD)
                            .text_color(theme::kda_color(kda))
                            .child(match kda {
                                Some(k) => format!("{k:.2} KDA"),
                                None => "Perfect KDA".to_owned(),
                            }),
                    ),
            )
            .child(
                div()
                    .w(px(cs_w))
                    .flex()
                    .flex_col()
                    .items_center()
                    .child(
                        tabular(div())
                            .font_weight(theme::SEMIBOLD)
                            .text_color(theme::TEXT)
                            .child(format!("{} CS", p.cs())),
                    )
                    .child(tabular(div()).text_color(theme::TEXT_LABEL).child(kp)),
            )
            .child(
                div()
                    .w(px(W_DMG))
                    .flex()
                    .flex_col()
                    .items_end()
                    .gap(px(3.))
                    .child(
                        tabular(div())
                            .font_weight(theme::BOLD)
                            .text_color(theme::TEXT)
                            .child(format!("{} DMG", format_count(p.damage_to_champions.total))),
                    )
                    .child(
                        div()
                            .w(px(70.))
                            .h(px(4.))
                            .rounded(px(2.))
                            .bg(theme::SHADE5)
                            .child(
                                div()
                                    .h_full()
                                    .rounded(px(2.))
                                    .bg(color)
                                    .w(gpui::relative(fraction.clamp(0.0, 1.0))),
                            ),
                    ),
            )
    }
}
