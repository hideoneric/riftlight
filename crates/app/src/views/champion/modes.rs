//! The mode tabs with their own data: ARAM Mayhem (augments and the build
//! card without runes), Arena (stat strip, item and augment grids, skill
//! order) and League Classic (the parchment build card with masteries,
//! runes and the skill table, then the abilities).

use std::collections::HashMap;
use std::path::PathBuf;

use gpui::{
    AnyElement, Context, Div, IntoElement, ObjectFit, Rgba, div, linear_color_stop,
    linear_gradient, prelude::*, px,
};
use rl_engine::arena::{ItemGroup, item_group};
use rl_engine::blitz::{
    ArenaPick, Augment, AugmentMode, ClassicBuild, ClassicRune, Mastery, MasteryTree, Queue,
};
use rl_engine::builds::blitz_grade;
use rl_engine::content::ContentRequest;
use rl_engine::content::parse::mastery_icon;
use rl_engine::ddragon::ImageKind;
use rl_engine::stats::Skill;
use rl_engine::{ChampionPart, PartKey};

use super::build::skills;
use super::{ChampionPage, Ctx, ability_icon, block_skeleton, strip_skeleton, tier_cell};
use crate::components::{
    ButtonStyle, button, card, champion_icon, empty_state, item_icon, role_icon, stat_cell,
    stat_strip, stat_value, tabular, tooltip,
};
use crate::content::Slot;
use crate::format::{format_count, format_percent};
use crate::game_art;
use crate::sized_image::sized_img;
use crate::theme;
use crate::views::build_widget::{self, key_color, rich_tooltip, strip_html};
use crate::views::stats_common::tier_shield_on_icon;

/// Augments shown per rarity before "Show All Augments".
const AUGMENTS_SHOWN: usize = 6;

impl ChampionPage {
    /// The ARAM Mayhem tab: augments by rarity, then the ARAM build card
    /// without runes.
    pub(super) fn mayhem(&self, ctx: &Ctx, cx: &Context<Self>) -> Div {
        let augments = ctx.show(
            PartKey::Mayhem,
            || block_skeleton(220.),
            |part| {
                let ChampionPart::Mayhem { champion, augments } = part else {
                    return div();
                };
                let Some(champion) = champion.as_ref().filter(|c| !c.augments.is_empty()) else {
                    return card().child(empty_state(format!(
                        "Blitz.gg has no ARAM Mayhem augment data for {} yet.",
                        ctx.name
                    )));
                };
                let by_id: HashMap<i64, &Augment> = augments.iter().map(|a| (a.id, a)).collect();
                let mut picks: Vec<(i64, u8)> = champion.augments.clone();
                picks.sort_by_key(|&(_, tier)| tier);
                let groups = [
                    (2u8, "Prismatic Augments"),
                    (1, "Gold Augments"),
                    (0, "Silver Augments"),
                ];
                // Six 166px tiles with 6px gaps fill a row.
                let mut body = card().px(px(14.)).gap(theme::SPACE_3);
                for (rarity, title) in groups {
                    let list: Vec<(&Augment, u8)> = picks
                        .iter()
                        .filter_map(|(id, tier)| by_id.get(id).map(|a| (*a, *tier)))
                        .filter(|(a, _)| a.rarity == rarity)
                        .take(if self.ui.all_augments {
                            usize::MAX
                        } else {
                            AUGMENTS_SHOWN
                        })
                        .collect();
                    if list.is_empty() {
                        continue;
                    }
                    body = body.child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(1.))
                            .child(
                                div()
                                    .pl(px(9.))
                                    .text_size(theme::TAB)
                                    .font_weight(theme::SEMIBOLD)
                                    .text_color(match rarity {
                                        2 => theme::AUGMENT_PRISMATIC,
                                        1 => theme::AUGMENT_GOLD,
                                        _ => theme::AUGMENT_SILVER,
                                    })
                                    .child(title),
                            )
                            .child(div().flex().flex_wrap().gap(px(6.)).children(
                                list.into_iter().map(|(augment, tier)| {
                                    augment_tile(ctx, augment, tier, AugmentMode::AramMayhem)
                                }),
                            )),
                    );
                }
                body.child(
                    button(
                        "champion-all-augments",
                        if self.ui.all_augments {
                            "Show Fewer Augments"
                        } else {
                            "Show All Augments"
                        },
                        ButtonStyle::Secondary,
                    )
                    .w_full()
                    .mt(theme::SPACE_2)
                    .on_click(Self::on(cx, |ui| ui.all_augments = !ui.all_augments)),
                )
            },
        );
        div()
            .flex()
            .flex_col()
            .gap(px(super::BLOCK_GAP))
            .child(augments)
            .child(self.build_card(ctx, Queue::Aram, true, cx))
            .child(super::build::similar_champions(ctx))
    }

    /// The Arena tab: stat strip, Prismatics, Common Items, Starting &
    /// Boots, Skill Order and Augments.
    pub(super) fn arena(&self, ctx: &Ctx, _cx: &Context<Self>) -> Div {
        let loading = || {
            div()
                .flex()
                .flex_col()
                .gap(px(super::BLOCK_GAP))
                .child(strip_skeleton(7))
                .child(block_skeleton(420.))
        };
        ctx.show(PartKey::Arena, loading, |part| {
            let ChampionPart::Arena { champion, augments } = part else {
                return div();
            };
            let Some(arena) = champion else {
                return card().child(empty_state(format!(
                    "Blitz.gg has no Arena data for {} right now.",
                    ctx.name
                )));
            };
            let strip = stat_strip([
                stat_cell("Tier", tier_cell(arena.tier, px(24.))),
                stat_cell(
                    "Patch",
                    stat_value(crate::format::display_patch(&arena.patch), theme::TEXT),
                ),
                stat_cell(
                    "Avg. Place",
                    stat_value(format!("{:.1}", arena.avg_place), theme::TEXT),
                ),
                stat_cell(
                    "1st Place",
                    stat_value(format_percent0(arena.top1), theme::TEXT),
                ),
                stat_cell(
                    "Top 4",
                    stat_value(format_percent0(arena.top4), theme::TEXT),
                ),
                stat_cell(
                    "Pick Rate",
                    stat_value(format_percent(arena.pick_rate), theme::TEXT),
                ),
                stat_cell(
                    "Appearances",
                    stat_value(format_count(arena.games), theme::TEXT),
                ),
            ]);
            let data = ctx.state.static_data.as_deref();
            let (mut prismatic, mut common, mut starting) = (Vec::new(), Vec::new(), Vec::new());
            for pick in &arena.items {
                match item_group(pick.id, data) {
                    ItemGroup::Prismatic => prismatic.push(pick),
                    ItemGroup::Common => common.push(pick),
                    ItemGroup::Starting => starting.push(pick),
                }
            }
            let item_grid = |title: &'static str, picks: &[&ArenaPick]| {
                section(
                    title,
                    picks
                        .iter()
                        .enumerate()
                        .map(|(i, p)| {
                            let name = data
                                .and_then(|d| d.item(p.id))
                                .map(|i| i.name.clone())
                                .unwrap_or_default();
                            pick_cell(
                                ("champion-arena-item", p.id as usize * 8 + i % 8),
                                item_icon(ctx.state.item_image(p.id), px(48.)),
                                name,
                                p,
                            )
                        })
                        .collect(),
                )
            };
            let by_id: HashMap<i64, &Augment> = augments.iter().map(|a| (a.id, a)).collect();
            let augment_cells: Vec<AnyElement> = arena
                .augments
                .iter()
                .map(|p| {
                    let augment = by_id.get(&p.id);
                    let image = augment.and_then(|a| {
                        ctx.state
                            .image(ImageKind::CommunityDragon, &a.icon_path(AugmentMode::Arena))
                    });
                    let name = augment.map(|a| a.name.clone()).unwrap_or_default();
                    pick_cell(
                        ("champion-arena-augment", p.id as usize),
                        item_icon(image, px(48.)),
                        name,
                        p,
                    )
                })
                .collect();
            let order = skills(&arena.skill_order);
            div()
                .flex()
                .flex_col()
                .gap(px(super::BLOCK_GAP))
                .child(strip)
                .child(
                    div()
                        .flex()
                        .gap(px(40.))
                        .child(div().flex_1().child(item_grid("Prismatics", &prismatic)))
                        .child(div().flex_1().child(item_grid("Common Items", &common))),
                )
                .child(
                    div()
                        .flex()
                        .gap(px(40.))
                        .child(
                            div()
                                .flex_1()
                                .child(item_grid("Starting & Boots", &starting)),
                        )
                        .child(
                            div()
                                .flex_1()
                                .flex()
                                .flex_col()
                                .gap(theme::SPACE_2)
                                .child(section_title("Skill Order"))
                                .when(!order.is_empty(), |d| {
                                    d.child(build_widget::skill_grid(
                                        &order,
                                        ctx.ability_icons().as_ref(),
                                    ))
                                }),
                        ),
                )
                .when(!augment_cells.is_empty(), |d| {
                    d.child(section("Augments", augment_cells))
                })
        })
    }

    /// The League Classic tab: the parchment build card and the abilities.
    pub(super) fn classic(&self, ctx: &Ctx, cx: &Context<Self>) -> Div {
        let builds = ctx.show(
            PartKey::Classic,
            || block_skeleton(560.),
            |part| {
                let ChampionPart::Classic {
                    builds,
                    masteries,
                    runes,
                } = part
                else {
                    return div();
                };
                if builds.is_empty() {
                    return card().child(empty_state(format!(
                        "Blitz.gg has no League Classic builds for {}.",
                        ctx.name
                    )));
                }
                let index = self.ui.classic_build.min(builds.len() - 1);
                let build = &builds[index];
                let tabs = div()
                    .flex()
                    .gap(theme::SPACE_2)
                    .children(builds.iter().enumerate().map(|(i, b)| {
                        let active = i == index;
                        let fill = |top, bottom, at| {
                            linear_gradient(
                                180.,
                                linear_color_stop(top, 0.),
                                linear_color_stop(bottom, at),
                            )
                        };
                        let role = b.role.map(rl_engine::builds::stats_role);
                        div()
                            .id(("champion-classic-build", i))
                            .flex()
                            .items_center()
                            .gap(theme::SPACE_2)
                            .h(px(34.))
                            .px(px(18.))
                            .rounded(px(2.))
                            .border_1()
                            .border_color(theme::CLASSIC_LINE)
                            // The open build looks pressed into the paper,
                            // the others stand out of it.
                            .bg(if active {
                                fill(theme::CLASSIC_TAB_SHADE, theme::CLASSIC_TAB, 0.2)
                            } else {
                                fill(theme::CLASSIC_TAB_LIGHT, theme::CLASSIC_TAB_DARK, 1.)
                            })
                            .text_size(theme::TAB)
                            .font_weight(theme::MEDIUM)
                            .text_color(theme::SHADE10)
                            .cursor_pointer()
                            .on_click(Self::on(cx, move |ui| ui.classic_build = i))
                            .when(role.is_some(), |d| {
                                d.child(role_icon(role, px(18.), theme::SHADE10))
                            })
                            .child(classic_build_name(b))
                    }))
                    .child(div().flex_1())
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(theme::SPACE_2)
                            .h(px(34.))
                            .pl(theme::SPACE_2)
                            .pr(px(5.))
                            .rounded(px(2.))
                            .border_1()
                            .border_color(theme::alpha(theme::CLASSIC_LINE, 0.5))
                            .bg(theme::alpha(theme::CLASSIC_TAB_LIGHT, 0.4))
                            .text_size(theme::SECTION)
                            .font_weight(theme::MEDIUM)
                            .text_color(theme::CLASSIC_TITLE)
                            .child(format!("{} Classic Builds", ctx.name))
                            .child(champion_icon(
                                ctx.champion_image(ctx.id),
                                &ctx.name,
                                px(24.),
                            )),
                    );
                div()
                    .p(px(14.))
                    .rounded(theme::RADIUS_SMALL)
                    .bg(theme::CLASSIC_PARCHMENT)
                    .border_4()
                    .border_color(theme::CLASSIC_FRAME)
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .text_color(theme::CLASSIC_INK)
                    .child(tabs)
                    .child(classic_title(format!("{} Classic Items", ctx.name)))
                    .child(classic_items(ctx, build))
                    .child(classic_title(format!(
                        "{} Classic Runes & Masteries",
                        ctx.name
                    )))
                    .child(
                        div()
                            .flex()
                            .gap(theme::SPACE_3)
                            .child(classic_runes(ctx, build, runes))
                            .child(mastery_trees(ctx, build, masteries)),
                    )
                    .child(classic_title(format!("{} Classic Skill Order", ctx.name)))
                    .child(classic_skill_table(ctx, &build.skill_order))
            },
        );
        div()
            .flex()
            .flex_col()
            .gap(px(super::BLOCK_GAP))
            .child(heading(format!("{} League Classic builds", ctx.name)))
            .child(builds)
            .child(heading(format!("{} League Classic abilities", ctx.name)))
            .child(classic_abilities(ctx))
    }
}

// ---------------------------------------------------------------- augments

/// An augment tile: icon with the tier shield, and the name.
fn augment_tile(ctx: &Ctx, augment: &Augment, tier: u8, mode: AugmentMode) -> AnyElement {
    let image = ctx
        .state
        .image(ImageKind::CommunityDragon, &augment.icon_path(mode));
    div()
        .id(("champion-augment", augment.id as usize))
        .flex()
        .items_center()
        .gap(theme::SPACE_2)
        .w(px(166.))
        .h(px(56.))
        .px(px(4.))
        .bg(theme::AUGMENT_CARD)
        .border_1()
        .border_color(theme::STATS_BORDER)
        .rounded(theme::RADIUS_SMALL)
        .tooltip(rich_tooltip(
            augment.name.clone(),
            strip_html(&augment.description),
        ))
        .child(
            div()
                .relative()
                .flex_none()
                .size(px(46.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(4.))
                .border_1()
                .border_color(theme::alpha(
                    theme::tier_color(rl_engine::builds::blitz_grade(Some(tier))),
                    0.35,
                ))
                .child(item_icon(image, px(40.)))
                .child(
                    div()
                        .absolute()
                        .bottom(px(-12.))
                        .left_0()
                        .right_0()
                        .flex()
                        .justify_center()
                        .child(tier_cell(Some(tier), px(16.))),
                ),
        )
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .text_size(theme::META)
                .line_height(px(16.))
                .font_weight(theme::SEMIBOLD)
                .text_color(theme::TEXT)
                .child(augment.name.clone()),
        )
        .into_any_element()
}

// ---------------------------------------------------------------- arena

/// A grid cell: a 48px icon in a 1px frame of its tier color with a 3px
/// gap, the tier shield over the bottom edge, and the pick rate under it.
fn pick_cell(
    id: (&'static str, usize),
    image: AnyElement,
    name: String,
    pick: &ArenaPick,
) -> AnyElement {
    let frame = pick
        .tier
        .map_or(theme::BORDER, |t| theme::tier_color(blitz_grade(Some(t))));
    div()
        .id(id)
        .flex()
        .flex_col()
        .items_center()
        .w(px(56.))
        .tooltip(tooltip(format!(
            "{name}: {} games, average place {:.1}",
            format_count(pick.games),
            pick.avg_place
        )))
        .child(
            div()
                .relative()
                .child(
                    div()
                        .p(px(3.))
                        .rounded(theme::RADIUS_SMALL)
                        .border_1()
                        .border_color(frame)
                        .bg(theme::SHADE9)
                        .child(image),
                )
                .child(
                    div()
                        .absolute()
                        .bottom(px(-6.))
                        .left_0()
                        .right_0()
                        .flex()
                        .justify_center()
                        .children(
                            pick.tier
                                .map(|t| tier_shield_on_icon(blitz_grade(Some(t)), 17.)),
                        ),
                ),
        )
        .child(
            tabular(div())
                .mt(px(12.))
                .text_size(theme::META)
                .line_height(px(16.))
                .font_weight(theme::SEMIBOLD)
                .text_color(theme::TEXT_LABEL)
                .child(format_percent(pick.pick_rate)),
        )
        .child(
            div()
                .text_size(theme::META)
                .line_height(px(16.))
                .font_weight(theme::SEMIBOLD)
                .text_color(theme::TEXT_LABEL)
                .child("PR"),
        )
        .into_any_element()
}

/// A section title and a wrapping grid of cells.
fn section(title: &'static str, cells: Vec<AnyElement>) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(theme::SPACE_3)
        .child(section_title(title))
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap_x(px(19.))
                .gap_y(theme::SPACE_4)
                .children(cells),
        )
}

/// A section title with a divider line filling the rest of the row.
fn section_title(title: &'static str) -> Div {
    div()
        .flex()
        .items_center()
        .gap(theme::SPACE_3)
        .child(
            div()
                .text_size(theme::SECTION)
                .font_weight(theme::BOLD)
                .text_color(theme::TEXT)
                .child(title),
        )
        .child(div().flex_1().h(px(1.)).bg(theme::BORDER))
}

/// "16%" for whole-number shares.
fn format_percent0(ratio: f64) -> String {
    format!("{:.0}%", ratio * 100.)
}

// ---------------------------------------------------------------- classic

fn heading(text: String) -> Div {
    div()
        .text_size(px(22.))
        .font_weight(theme::BOLD)
        .text_color(theme::TEXT)
        .child(text)
}

fn classic_title(text: String) -> Div {
    div()
        .mt(theme::SPACE_2)
        .text_size(theme::HEADING)
        .line_height(px(20.))
        .font_weight(theme::MEDIUM)
        .text_color(theme::CLASSIC_TITLE)
        .child(text)
}

/// "AP Mid" style name of a League Classic build.
fn classic_build_name(build: &ClassicBuild) -> String {
    let role = build
        .role
        .map(|r| crate::components::role_name(Some(rl_engine::builds::stats_role(r))));
    let tags = build.name_tags.join(" / ");
    match role {
        Some(role) if !tags.is_empty() => format!("{tags} {role}"),
        Some(role) => role.to_owned(),
        None => tags,
    }
}

/// A framed parchment box with a label and icons.
fn classic_box(label: &'static str, icons: Vec<AnyElement>) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(4.))
        .px(px(8.))
        .pt(px(6.))
        .pb(px(8.))
        .rounded(px(2.))
        .border_1()
        .border_color(theme::alpha(theme::CLASSIC_LINE, 0.6))
        .bg(theme::mix(theme::CLASSIC_PARCHMENT, hex_white(), 0.3))
        .child(
            div()
                .text_size(theme::TAB)
                .line_height(px(20.))
                .font_weight(theme::MEDIUM)
                .text_color(theme::CLASSIC_TITLE)
                .child(label),
        )
        .child(div().flex().gap(px(4.)).children(icons))
}

fn hex_white() -> Rgba {
    theme::hex(0xFFFFFF)
}

fn classic_items(ctx: &Ctx, build: &ClassicBuild) -> Div {
    let items = |ids: &[i64]| -> Vec<AnyElement> {
        ids.iter()
            .map(|&id| item_icon(ctx.state.item_image(id), px(40.)))
            .collect()
    };
    div()
        .flex()
        .flex_wrap()
        .gap(theme::SPACE_2)
        .child(classic_box("Starting Items", items(&build.starting_items)))
        .child(classic_box("Core Items", items(&build.core_items)))
        .child(classic_box(
            "Optional / Flexible Items",
            items(&build.optional_items),
        ))
        .child(classic_box(
            "Summoner Spells",
            build
                .spells
                .iter()
                .map(|&s| item_icon(ctx.state.spell_image(s), px(40.)))
                .collect(),
        ))
}

/// Rune color by League Classic rune type.
fn rune_kind_color(kind: &str) -> Rgba {
    match kind.trim_start_matches('k').to_ascii_lowercase().as_str() {
        "mark" => theme::AD,
        "seal" => theme::ACCENT,
        "glyph" => theme::BLUE,
        _ => theme::AP,
    }
}

/// The rune list (count, type badge, stat) and the stat totals.
fn classic_runes(ctx: &Ctx, build: &ClassicBuild, runes: &[ClassicRune]) -> Div {
    let content = &ctx.state.content;
    content.ensure(&ctx.state.commands, ContentRequest::ClassicRunes);
    let icon_of = |id: i64| {
        let Slot::Ready(icons) = &content.runes else {
            return None;
        };
        let url = &icons.iter().find(|r| r.id == id)?.icon_url;
        content.image(&ctx.state.commands, url)
    };
    let by_id: HashMap<i64, &ClassicRune> = runes.iter().map(|r| (r.id, r)).collect();
    let mut totals: Vec<(String, f64)> = Vec::new();
    let mut rows = div().flex().flex_col().gap(px(4.));
    for (slot, ids) in &build.runes {
        let Some(&first) = ids.first() else { continue };
        let rune = by_id.get(&first);
        let stat = rune.map_or_else(|| slot.clone(), |r| r.stat_name.clone());
        if let Some(r) = rune {
            let amount = r.amount * ids.len() as f64;
            match totals.iter_mut().find(|(name, _)| *name == r.stat_name) {
                Some(total) => total.1 += amount,
                None => totals.push((r.stat_name.clone(), amount)),
            }
        }
        let color = rune_kind_color(rune.map_or(slot.as_str(), |r| r.kind.as_str()));
        let badge = match icon_of(first) {
            Some(path) => sized_img(path).size(px(36.)).into_any_element(),
            None => div()
                .size(px(30.))
                .rounded(px(15.))
                .border_2()
                .border_color(color)
                .bg(theme::mix(theme::CLASSIC_NAVY, color, 0.3))
                .into_any_element(),
        };
        rows = rows.child(
            rune_box()
                .flex()
                .items_center()
                .gap(px(4.))
                .h(px(46.))
                .child(
                    div()
                        .text_size(theme::LABEL)
                        .font_weight(theme::SEMIBOLD)
                        .text_color(theme::CLASSIC_INK)
                        .child(format!("x{}", ids.len())),
                )
                .child(
                    div()
                        .size(px(36.))
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(18.))
                        // The icon's glow.
                        .shadow(vec![gpui::BoxShadow {
                            color: theme::alpha(color, 0.45).into(),
                            offset: gpui::point(px(0.), px(0.)),
                            blur_radius: px(8.),
                            spread_radius: px(0.),
                        }])
                        .child(badge),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .min_w_0()
                        .child(
                            div()
                                .text_size(theme::LABEL)
                                .line_height(px(17.))
                                .font_weight(theme::SEMIBOLD)
                                .child(stat),
                        )
                        .child(
                            div()
                                .text_size(theme::CAPTION)
                                .line_height(px(14.))
                                .font_weight(theme::MEDIUM)
                                .opacity(0.65)
                                .child(slot.to_ascii_uppercase()),
                        ),
                ),
        );
    }
    for (name, total) in totals {
        rows = rows.child(
            rune_box()
                .py(px(4.))
                .child(
                    div()
                        .text_size(theme::LABEL)
                        .line_height(px(17.))
                        .child(name),
                )
                .child(
                    div()
                        .text_size(theme::BODY)
                        .line_height(px(18.))
                        .font_weight(theme::BOLD)
                        .child(format!("{total:.2}")),
                ),
        );
    }
    rows.w(px(196.)).flex_none()
}

/// A light bordered box of the rune list.
fn rune_box() -> Div {
    div()
        .px(px(8.))
        .rounded(px(4.))
        .border_1()
        .border_color(theme::alpha(theme::CLASSIC_FRAME, 0.4))
        .bg(theme::mix(theme::CLASSIC_PARCHMENT, hex_white(), 0.3))
}

/// Size of a mastery icon with its frame.
const MASTERY: f32 = 48.;
/// Space between two mastery rows.
const MASTERY_GAP: f32 = 20.;

/// The three mastery trees over the client's painted panel. Chosen
/// masteries are lit, with "rank / max".
fn mastery_trees(ctx: &Ctx, build: &ClassicBuild, trees: &[MasteryTree]) -> Div {
    let chosen: HashMap<i64, u8> = build.masteries.iter().copied().collect();
    let colors = [
        theme::MASTERY_OFFENSE,
        theme::MASTERY_DEFENSE,
        theme::MASTERY_UTILITY,
    ];
    let art = |name| ctx.state.image(ImageKind::ClientAsset, name);
    let painted = art(game_art::MASTERY_TREES);
    let flat = painted.is_none();
    div()
        .relative()
        .flex()
        .flex_1()
        .h(px(470.))
        .children(painted.map(|path| {
            sized_img(path)
                .absolute()
                .inset_0()
                .size_full()
                .object_fit(ObjectFit::Fill)
        }))
        .children(trees.iter().zip(colors).map(|(tree, color)| {
            let spent: u32 = tree
                .rows
                .iter()
                .flatten()
                .flatten()
                .filter_map(|m| chosen.get(&m.id))
                .map(|&r| u32::from(r))
                .sum();
            div()
                .relative()
                .flex_1()
                .flex()
                .flex_col()
                .justify_between()
                .pt(px(19.))
                .pb(px(16.))
                .px(px(18.))
                // The fill until the painted panel is on disk.
                .when(flat, |d| {
                    d.rounded(px(6.)).bg(linear_gradient(
                        180.,
                        linear_color_stop(color, 0.),
                        linear_color_stop(theme::mix(color, theme::CLASSIC_NAVY, 0.55), 1.),
                    ))
                })
                .child(div().flex().flex_col().gap(px(MASTERY_GAP)).children(
                    tree.rows.iter().enumerate().map(|(r, row)| {
                        div()
                            .flex()
                            .justify_between()
                            .children(row.iter().map(|m| match m {
                                Some(m) => {
                                    let link = m
                                        .requires
                                        .and_then(|id| mastery_link(tree, r, id, &chosen, &art));
                                    mastery_cell(ctx, m, &chosen).children(link)
                                }
                                None => div().size(px(MASTERY)),
                            }))
                    }),
                ))
                .child(
                    div()
                        .text_size(theme::BODY)
                        .font_weight(theme::SEMIBOLD)
                        .text_color(theme::TEXT)
                        .child(format!("{} ({spent})", tree.name)),
                )
        }))
}

/// The bar from the mastery in row `row` up to the one it needs.
fn mastery_link(
    tree: &MasteryTree,
    row: usize,
    requires: i64,
    chosen: &HashMap<i64, u8>,
    art: &dyn Fn(&'static str) -> Option<PathBuf>,
) -> Option<Div> {
    let (above, needed) = tree
        .rows
        .iter()
        .enumerate()
        .take(row)
        .find_map(|(r, row)| Some((r, row.iter().flatten().find(|m| m.id == requires)?)))?;
    let reached = chosen.get(&requires) == Some(&needed.max_rank);
    let path = art(if reached {
        game_art::MASTERY_LINK
    } else {
        game_art::MASTERY_LINK_OFF
    })?;
    let height = (row - above) as f32 * (MASTERY + MASTERY_GAP) - MASTERY;
    Some(
        div()
            .absolute()
            .top(px(-height))
            .left(px((MASTERY - 12.) / 2.))
            .child(
                sized_img(path)
                    .w(px(12.))
                    .h(px(height))
                    .object_fit(ObjectFit::Cover),
            ),
    )
}

/// One mastery: its icon in a frame with metal corners, gray unless it is
/// chosen.
fn mastery_cell(ctx: &Ctx, m: &Mastery, chosen: &HashMap<i64, u8>) -> Div {
    let rank = chosen.get(&m.id).copied();
    let frame = match rank {
        Some(rank) if rank >= m.max_rank => theme::YELLOW,
        Some(_) => theme::ONLINE,
        None => theme::SHADE3,
    };
    let mut url = mastery_icon(m.id);
    if rank.is_none() {
        url = url.replace("_on.png", "_off.png");
    }
    let size = px(MASTERY - 4.);
    let icon = match ctx.state.content.image(&ctx.state.commands, &url) {
        Some(path) => sized_img(path)
            .size(size)
            .when(rank.is_none(), |i| i.opacity(0.6))
            .into_any_element(),
        None => div()
            .size(size)
            .flex()
            .items_center()
            .justify_center()
            .text_size(theme::BODY)
            .font_weight(theme::BOLD)
            .text_color(if rank.is_some() {
                theme::TEXT
            } else {
                theme::SHADE3
            })
            .child(crate::components::initials(&m.name))
            .into_any_element(),
    };
    let corner = || {
        div()
            .absolute()
            .size(px(6.))
            .bg(theme::mix(frame, theme::SHADE10, 0.25))
            .border_1()
            .border_color(theme::alpha(theme::SHADE10, 0.6))
    };
    div().relative().size(px(MASTERY)).flex_none().child(
        div()
            .id(("champion-mastery", m.id as usize))
            .size_full()
            .tooltip(rich_tooltip(m.name.clone(), m.description.clone()))
            .child(
                div()
                    .size_full()
                    .bg(theme::SHADE10)
                    .border_2()
                    .border_color(theme::mix(frame, theme::SHADE10, 0.35))
                    .child(icon),
            )
            .child(corner().top_0().left_0())
            .child(corner().top_0().right_0())
            .child(corner().bottom_0().left_0())
            .child(corner().bottom_0().right_0())
            .when_some(rank, |d, rank| {
                d.child(
                    div()
                        .absolute()
                        .bottom(px(-4.))
                        .right(px(-3.))
                        .h(px(17.))
                        .px(px(5.))
                        .rounded(px(3.))
                        .border_1()
                        .border_color(frame)
                        .bg(theme::SHADE10)
                        .text_size(theme::CAPTION)
                        .line_height(px(15.))
                        .font_weight(theme::BOLD)
                        .text_color(frame)
                        .child(format!("{rank} / {}", m.max_rank)),
                )
            }),
    )
}

/// The skill table: LEVEL 1 to 18; each ability row numbers the points put
/// into it.
fn classic_skill_table(ctx: &Ctx, order: &[u8]) -> Div {
    let order = skills(order);
    let icons = ctx.ability_icons();
    let names: Vec<String> = ctx
        .detail
        .map(|d| d.spells.iter().map(|s| s.name.clone()).collect())
        .unwrap_or_default();
    let cell = |content: Option<(String, Rgba)>, header: bool| {
        div()
            .flex_1()
            .h(if header { px(28.) } else { px(44.) })
            .flex()
            .items_center()
            .justify_center()
            .border_1()
            .border_color(theme::alpha(theme::CLASSIC_TABLE_LINE, 0.6))
            .text_size(if header { theme::CAPTION } else { theme::BODY })
            .font_weight(theme::BOLD)
            .when(header, |d| d.bg(theme::CLASSIC_NAVY))
            .when_some(content, |d, (text, color)| {
                d.when(!header, |d| d.bg(theme::CLASSIC_NAVY))
                    .text_color(color)
                    .child(text)
            })
    };
    let label_w = px(140.);
    let header = div()
        .flex()
        .child(
            div()
                .w(label_w)
                .h(px(28.))
                .flex()
                .items_center()
                .justify_center()
                .border_1()
                .border_color(theme::alpha(theme::CLASSIC_TABLE_LINE, 0.6))
                .bg(theme::CLASSIC_NAVY)
                .text_size(theme::CAPTION)
                .font_weight(theme::BOLD)
                .text_color(theme::CLASSIC_HEADER)
                .child("LEVEL"),
        )
        .children((1..=18).map(|l| cell(Some((l.to_string(), theme::CLASSIC_HEADER)), true)));
    let rows = [Skill::Q, Skill::W, Skill::E, Skill::R]
        .into_iter()
        .enumerate()
        .map(|(i, skill)| {
            let mut count = 0;
            let cells: Vec<Div> = (0..18)
                .map(|level| match order.get(level) {
                    Some(&s) if s == skill => {
                        count += 1;
                        cell(Some((count.to_string(), key_color(skill))), false)
                    }
                    _ => cell(None, false),
                })
                .collect();
            div()
                .flex()
                .child(
                    div()
                        .w(label_w)
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .px(px(4.))
                        .border_1()
                        .border_color(theme::alpha(theme::CLASSIC_TABLE_LINE, 0.6))
                        .child(item_icon(
                            icons.as_ref().and_then(|i| i[i_index(skill)].clone()),
                            px(32.),
                        ))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .child(
                                    div()
                                        .text_size(theme::BODY)
                                        .font_weight(theme::BOLD)
                                        .child(skill.as_char().to_string()),
                                )
                                .child(
                                    div().text_size(px(9.)).child(
                                        crate::components::truncate_chars(
                                            &names.get(i).cloned().unwrap_or_default(),
                                            14,
                                        )
                                        .to_ascii_uppercase(),
                                    ),
                                ),
                        ),
                )
                .children(cells)
        });
    div().flex().flex_col().child(header).children(rows)
}

fn i_index(skill: Skill) -> usize {
    match skill {
        Skill::Q => 0,
        Skill::W => 1,
        Skill::E => 2,
        Skill::R => 3,
    }
}

/// The ability list of the League Classic tab: passive and Q, W, E, R.
fn classic_abilities(ctx: &Ctx) -> Div {
    let Some(detail) = ctx.detail else {
        return card().child(empty_state("Ability details are not loaded yet."));
    };
    let passive = (
        "P",
        ctx.state
            .image(ImageKind::Passive, &detail.passive.image.full),
        detail.passive.name.clone(),
        detail.passive.description.clone(),
    );
    let spells = detail
        .spells
        .iter()
        .zip(["Q", "W", "E", "R"])
        .map(|(s, key)| {
            (
                key,
                ctx.state.image(ImageKind::Spell, &s.image.full),
                s.name.clone(),
                s.description.clone(),
            )
        });
    div().flex().flex_col().gap(theme::SPACE_2).children(
        std::iter::once(passive)
            .chain(spells)
            .map(|(key, image, name, description)| {
                card()
                    .flex_row()
                    .items_start()
                    .gap(theme::SPACE_4)
                    .child(ability_icon(image, key, px(56.), false).flex_none())
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .flex()
                            .flex_col()
                            .gap(theme::SPACE_2)
                            .child(
                                div()
                                    .pb(theme::SPACE_1)
                                    .border_b_1()
                                    .border_color(theme::BORDER)
                                    .text_size(theme::HEADING)
                                    .font_weight(theme::BOLD)
                                    .text_color(theme::TEXT)
                                    .child(name),
                            )
                            .child(
                                div()
                                    .text_size(theme::BODY)
                                    .text_color(theme::TEXT)
                                    .child(strip_html(&description)),
                            ),
                    )
            }),
    )
}
