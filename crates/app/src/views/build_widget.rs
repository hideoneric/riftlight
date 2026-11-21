//! The build card shared by the Champion Select and Champions pages
//! (docs/UI_REFERENCE.md, "Build card"):
//!
//! ```text
//! row, gap 24
//!   build list      fixed 328px, own inner card (optional, see build_card_with_list)
//!   column flex 1
//!     row, gap 24
//!       runes           flex 1, centered: title, primary and secondary trees
//!       spells + items  fixed 240px
//!     footer: Ability Max Order block and the level grid
//! ```
//!
//! [`build_card_with_list`] draws a [`Build`] and its late items, with an
//! optional left column, usually a [`build_list`] of [`build_list_row`]s
//! for the build variants. It returns a plain
//! `Div` without a card frame, so the caller wraps it in
//! `components::card()` and adds its own header (games, import toggles).
//! The parts are public too ([`rune_page`], [`summoner_spells`],
//! [`item_groups`], [`skill_order`]) for pages that lay them out
//! differently.
//!
//! Element ids are built from `id_prefix`, which must be unique on the page
//! (for example `"champions-build"` or `"champ-select-build"`).
//!
//! [`strip_html`] turns Data Dragon descriptions into plain text.

use std::path::PathBuf;

use gpui::{
    AnyElement, AnyView, App, AppContext, Context, Div, ElementId, Hsla, IntoElement,
    ParentElement, Pixels, Render, Rgba, SharedString, Stateful, Styled, Window, div, prelude::*,
    px,
};
use rl_engine::SourcedBuild;
use rl_engine::ddragon::{RuneTree, STAT_SHARD_ROWS};
use rl_engine::stats::{Build, RunePage, Skill};

use crate::assets::icons;
use crate::components::{count_label, icon, item_icon, rune_icon, selected_row, wr_chip};
use crate::format::format_percent;
use crate::state::AppState;
use crate::theme;

/// Icon size of keystones.
const KEYSTONE_SIZE: Pixels = px(48.);
/// Circle size of minor runes.
const RUNE_SIZE: Pixels = px(44.);
/// Gap between minor rune rows (58px pitch).
const RUNE_ROW_GAP: Pixels = px(14.);
/// Circle size of stat shards.
const SHARD_SIZE: Pixels = px(32.);
/// Gap between stat shard rows (42px pitch).
const SHARD_ROW_GAP: Pixels = px(10.);
/// Size of the tree icons above each tree.
const TREE_ICON_SIZE: Pixels = px(16.);
/// Icon size of items.
const ITEM_SIZE: Pixels = px(32.);
/// Icon size of summoner spells.
const SPELL_SIZE: Pixels = px(26.);
/// Width of the build list column.
const LIST_WIDTH: Pixels = px(328.);
/// Width of the spells and items column.
const SIDE_WIDTH: Pixels = px(240.);
/// Width and height of a skill grid cell.
const CELL_W: Pixels = px(20.);
const CELL_H: Pixels = px(18.);

/// Where a build came from ("Blitz.gg · Platinum+ · ..."), and in yellow
/// why the preferred source was skipped.
pub fn build_source(build: &SourcedBuild) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(2.))
        .child(
            div()
                .text_size(theme::META)
                .text_color(theme::TEXT_SECONDARY)
                .child(build.label.clone()),
        )
        .when_some(build.fallback.clone(), |d, note| {
            d.child(
                div()
                    .text_size(theme::META)
                    .text_color(theme::YELLOW)
                    .child(note),
            )
        })
}

/// The full build: runes, spells and items, and the skill order
/// underneath. `late_items` (Blitz.gg builds) get their own group. `list`
/// (usually [`build_list`]) becomes a fixed 328px column on the left.
pub fn build_card_with_list(
    id_prefix: &str,
    list: Option<AnyElement>,
    build: &Build,
    late_items: &[i64],
    state: &AppState,
) -> Div {
    let main = div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w(px(0.))
        .gap(theme::SPACE_6)
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap(theme::SPACE_6)
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .items_center()
                        .flex_1()
                        .min_w(px(360.))
                        .gap(theme::SPACE_4)
                        .child(title("Runes"))
                        .child(rune_page(id_prefix, &build.runes, state)),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_none()
                        .w(SIDE_WIDTH)
                        .gap(theme::SPACE_3)
                        .child(title("Summoner Spells"))
                        .child(summoner_spells(id_prefix, build.spells, state))
                        .child(title("Items").mt(theme::SPACE_3))
                        .child(item_groups(id_prefix, build, late_items, state)),
                ),
        )
        .child(skill_order(build));
    div()
        .flex()
        .gap(theme::SPACE_6)
        .when_some(list, |d, list| {
            d.child(div().flex_none().w(LIST_WIDTH).child(list))
        })
        .child(main)
}

// The pages adopt the build list when they show variants in it; until
// then it is unused.
/// The build list column: its own inner card (raised border, 10px radius,
/// 8px padding) holding `rows`, usually [`build_list_row`]s, under an
/// optional group label.
#[allow(dead_code)]
pub fn build_list(
    group_label: Option<SharedString>,
    rows: impl IntoIterator<Item = AnyElement>,
) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(theme::SPACE_1)
        .p(theme::SPACE_2)
        .bg(theme::SHADE9)
        .border_1()
        .border_color(theme::BORDER)
        .rounded(theme::RADIUS_CARD)
        .when_some(group_label, |d, label| {
            d.child(
                div()
                    .px(theme::SPACE_2)
                    .py(theme::SPACE_2)
                    .text_size(theme::BODY)
                    .font_weight(theme::SEMIBOLD)
                    .text_color(theme::WIN)
                    .child(label),
            )
        })
        .children(rows)
}

/// One 50px row of the build list: the build name over "N GAMES", then
/// the keystone and the first two core items (26px) and a win rate chip.
/// The selected row gets the accent bar and tint.
#[allow(dead_code)]
pub fn build_list_row(
    id: impl Into<ElementId>,
    name: impl Into<SharedString>,
    build: &Build,
    selected: bool,
    state: &AppState,
) -> Stateful<Div> {
    let wr_color = if build.win_rate >= 0.5 {
        theme::WIN
    } else {
        theme::TEXT
    };
    let row = div()
        .id(id)
        .flex()
        .items_center()
        .gap(theme::SPACE_2)
        .h(theme::LIST_ROW_HEIGHT)
        .px(theme::SPACE_3)
        .rounded(theme::RADIUS_SMALL)
        .cursor_pointer()
        .when(!selected, |d| d.hover(|s| s.bg(theme::SHADE6)))
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w(px(0.))
                .child(
                    div()
                        .text_size(theme::BODY)
                        .font_weight(theme::SEMIBOLD)
                        .text_color(if selected { theme::WIN } else { theme::TEXT })
                        .child(name.into()),
                )
                .when(build.games > 0, |d| {
                    d.child(count_label(u64::from(build.games)))
                }),
        )
        .child(rune_icon(state.rune_image(build.runes.perks[0]), px(26.)))
        .children(
            build
                .core_items
                .iter()
                .take(2)
                .map(|&item| item_icon(state.item_image(item), px(26.))),
        )
        .when(build.games > 0, |d| {
            d.child(wr_chip(format_percent(build.win_rate), wr_color))
        });
    selected_row(row, selected)
}

/// A `section` title.
fn title(text: &'static str) -> Div {
    div()
        .text_size(theme::SECTION)
        .font_weight(theme::SEMIBOLD)
        .text_color(theme::TEXT)
        .child(text)
}

/// A hint line for a part of the build that has no data.
fn missing(text: &'static str) -> Div {
    div()
        .text_size(theme::META)
        .text_color(theme::TEXT_HINT)
        .child(text)
}

fn element_id(prefix: &str, part: &str, index: usize) -> ElementId {
    ElementId::named_usize(format!("{prefix}-{part}"), index)
}

// ---------------------------------------------------------------- runes

/// The rune page: two tree columns 40px apart. Each starts with a row of
/// tree icons (the active tree lit). The primary column shows the keystone
/// row (48px) and three rows of minor runes (44px circles); the secondary
/// column shows its three minor rows and the three stat shard rows (32px
/// circles). Chosen runes are lit with a ring in the tree color (gold for
/// shards), the others dimmed. Falls back to a plain row of the nine icons
/// when static data or a tree is missing.
pub fn rune_page(id_prefix: &str, page: &RunePage, state: &AppState) -> Div {
    if page.perks.iter().all(|&perk| perk == 0) {
        return missing("This build has no rune page.");
    }
    let Some(data) = state.static_data.as_deref() else {
        return flat_runes(id_prefix, page, state);
    };
    let (Some(primary), Some(secondary)) = (
        data.rune_tree(page.primary_style),
        data.rune_tree(page.sub_style),
    ) else {
        return flat_runes(id_prefix, page, state);
    };
    let tree_ids: Vec<i64> = data.rune_trees.iter().map(|t| t.id).collect();
    div()
        .flex()
        .flex_wrap()
        .justify_center()
        .gap(px(40.))
        .child(
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap(RUNE_ROW_GAP)
                .child(tree_icons(&tree_ids, primary.id, None, state))
                .child(keystone_row(id_prefix, primary, page.perks[0], state))
                .children(minor_rows(id_prefix, primary, &page.perks[1..4], state)),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap(RUNE_ROW_GAP)
                .child(tree_icons(&tree_ids, secondary.id, Some(primary.id), state))
                .children(minor_rows(id_prefix, secondary, &page.perks[4..6], state))
                .child(shard_rows(id_prefix, &page.perks[6..9], state)),
        )
}

/// The row of tree icons over a tree column; `skip` leaves out the primary
/// tree over the secondary column.
fn tree_icons(tree_ids: &[i64], active: i64, skip: Option<i64>, state: &AppState) -> Div {
    div()
        .flex()
        .gap(theme::SPACE_3)
        .children(tree_ids.iter().filter(|&&id| Some(id) != skip).map(|&id| {
            div()
                .when(id != active, |d| d.opacity(0.3))
                .child(rune_icon(state.rune_image(id), TREE_ICON_SIZE))
        }))
}

/// The keystone row: three 48px icons, the chosen one lit.
fn keystone_row(id_prefix: &str, tree: &RuneTree, chosen: i64, state: &AppState) -> Div {
    let Some(slot) = tree.slots.first() else {
        return div();
    };
    div()
        .flex()
        .justify_center()
        .gap(theme::SPACE_4)
        .children(slot.runes.iter().map(|rune| {
            div()
                .id(element_id(id_prefix, "rune", rune_index(rune.id)))
                .flex_none()
                .when(rune.id != chosen, |d| d.opacity(0.3))
                .child(rune_icon(state.rune_image(rune.id), KEYSTONE_SIZE))
                .tooltip(rich_tooltip(
                    rune.name.clone(),
                    strip_html(&rune.short_desc),
                ))
        }))
}

/// Minor rune rows 1 to 3 of `tree` as 44px circles.
fn minor_rows(id_prefix: &str, tree: &RuneTree, chosen: &[i64], state: &AppState) -> Vec<Div> {
    let color = theme::rune_tree_color(tree.id);
    tree.slots
        .iter()
        .skip(1)
        .take(3)
        .map(|slot| {
            div()
                .flex()
                .justify_center()
                .gap(theme::SPACE_3)
                .children(slot.runes.iter().map(|rune| {
                    rune_choice(
                        element_id(id_prefix, "rune", rune_index(rune.id)),
                        state.rune_image(rune.id),
                        chosen.contains(&rune.id),
                        color,
                        RUNE_SIZE,
                    )
                    .tooltip(rich_tooltip(
                        rune.name.clone(),
                        strip_html(&rune.short_desc),
                    ))
                }))
        })
        .collect()
}

/// The three stat shard rows; `chosen` holds the offense, flex and defense
/// picks in that order.
fn shard_rows(id_prefix: &str, chosen: &[i64], state: &AppState) -> Div {
    let data = state.static_data.as_deref();
    div()
        .flex()
        .flex_col()
        .items_center()
        .gap(SHARD_ROW_GAP)
        .children(STAT_SHARD_ROWS.iter().enumerate().map(|(row, options)| {
            let pick = chosen.get(row).copied().unwrap_or(0);
            div()
                .flex()
                .gap(theme::SPACE_2)
                .children(options.iter().enumerate().map(|(col, &shard)| {
                    let name = data
                        .and_then(|d| d.rune(shard))
                        .map(|r| (r.name.clone(), strip_html(&r.short_desc)))
                        .unwrap_or_else(|| (format!("Stat shard {shard}"), String::new()));
                    rune_choice(
                        element_id(id_prefix, "shard", row * 3 + col),
                        state.rune_image(shard),
                        shard == pick,
                        theme::YELLOW,
                        SHARD_SIZE,
                    )
                    .tooltip(rich_tooltip(name.0, name.1))
                }))
        }))
}

/// Element id index of a rune. Perk ids are small positive numbers; a
/// negative id from bad data maps to 0, which only risks a duplicate id.
fn rune_index(perk_id: i64) -> usize {
    usize::try_from(perk_id).unwrap_or(0)
}

/// A rune option: a dark circle `size` across with the icon inside; a 2px
/// ring in `ring` when chosen, dimmed otherwise.
fn rune_choice(
    id: ElementId,
    path: Option<PathBuf>,
    chosen: bool,
    ring: Rgba,
    size: Pixels,
) -> Stateful<Div> {
    let border: Hsla = if chosen {
        ring.into()
    } else {
        theme::SHADE5.into()
    };
    div()
        .id(id)
        .size(size)
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .bg(theme::SHADE10)
        .border_2()
        .border_color(border)
        .when(!chosen, |d| d.opacity(0.35))
        .child(rune_icon(path, size * 0.8))
}

/// The nine runes in a row, for when the trees are unknown.
fn flat_runes(id_prefix: &str, page: &RunePage, state: &AppState) -> Div {
    let data = state.static_data.as_deref();
    div()
        .flex()
        .flex_wrap()
        .gap(theme::SPACE_2)
        .children(page.perks.iter().enumerate().map(|(i, &perk)| {
            let (name, desc) = data
                .and_then(|d| d.rune(perk))
                .map(|r| (r.name.clone(), strip_html(&r.short_desc)))
                .unwrap_or_else(|| (format!("Rune {perk}"), String::new()));
            let size = if i == 0 { KEYSTONE_SIZE } else { RUNE_SIZE };
            div()
                .id(element_id(id_prefix, "flat-rune", i))
                .child(rune_icon(state.rune_image(perk), size))
                .tooltip(rich_tooltip(name, desc))
        }))
}

// ---------------------------------------------------------------- spells and items

/// The summoner spell pair: a 36px raised row with both 26px icons and
/// their names.
pub fn summoner_spells(id_prefix: &str, spells: [i64; 2], state: &AppState) -> Div {
    if spells.iter().all(|&key| key <= 0) {
        return missing("This build has no summoner spells.");
    }
    let data = state.static_data.as_deref();
    let names: Vec<String> = spells
        .iter()
        .filter(|&&key| key > 0)
        .map(|&key| {
            data.and_then(|d| d.summoner_spell(key))
                .map_or_else(|| format!("Spell {key}"), |s| s.name.clone())
        })
        .collect();
    div()
        .flex()
        .items_center()
        .gap(theme::SPACE_2)
        .h(theme::CONTROL_HEIGHT)
        .px(px(5.))
        .bg(theme::RAISED)
        .rounded(theme::RADIUS_SMALL)
        .children(
            spells
                .iter()
                .enumerate()
                .filter(|(_, key)| **key > 0)
                .map(|(i, &key)| {
                    let spell = data.and_then(|d| d.summoner_spell(key));
                    let name = spell.map_or_else(|| format!("Spell {key}"), |s| s.name.clone());
                    let desc = spell
                        .map(|s| strip_html(&s.description))
                        .unwrap_or_default();
                    div()
                        .id(element_id(id_prefix, "spell", i))
                        .flex_none()
                        .child(item_icon(state.spell_image(key), SPELL_SIZE))
                        .tooltip(rich_tooltip(name, desc))
                }),
        )
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .text_size(theme::CAPTION)
                .text_color(theme::TEXT_SECONDARY)
                .child(names.join(" + ")),
        )
}

/// Item groups: Starting Items, Build Order (core items, then boots),
/// Completed Items (late items) and Situational Items. Each is a label and
/// a wrap of 32px icons. Empty groups are left out.
pub fn item_groups(id_prefix: &str, build: &Build, late_items: &[i64], state: &AppState) -> Div {
    let order: Vec<i64> = build
        .core_items
        .iter()
        .copied()
        .chain(build.boots)
        .collect();
    let groups: [(&str, &str, &[i64]); 4] = [
        ("start", "Starting Items", &build.starting_items),
        ("core", "Build Order", &order),
        ("late", "Completed Items", late_items),
        ("situational", "Situational Items", &build.situational_items),
    ];
    if groups.iter().all(|(_, _, ids)| ids.is_empty()) {
        return missing("This build has no items.");
    }
    div().flex().flex_col().gap(theme::SPACE_3).children(
        groups
            .into_iter()
            .filter(|(_, _, ids)| !ids.is_empty())
            .map(|(part, label, ids)| {
                item_group(&format!("{id_prefix}-{part}"), label, ids, state)
            }),
    )
}

fn item_group(id_prefix: &str, label: &'static str, ids: &[i64], state: &AppState) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(theme::SPACE_1)
        .child(
            div()
                .text_size(theme::META)
                .font_weight(theme::SEMIBOLD)
                .text_color(theme::TEXT_LABEL)
                .child(label),
        )
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap(px(3.))
                .children(ids.iter().enumerate().map(|(i, &item)| {
                    item_with_tooltip(element_id(id_prefix, "item", i), item, state)
                })),
        )
}

fn item_with_tooltip(id: ElementId, item_id: i64, state: &AppState) -> AnyElement {
    let item = state.static_data.as_deref().and_then(|d| d.item(item_id));
    let name = item.map_or_else(|| format!("Item {item_id}"), |i| i.name.clone());
    let body = item
        .map(|i| {
            let text = strip_html(&i.plaintext);
            if i.gold.total > 0 {
                format!("{} gold. {text}", i.gold.total).trim().to_owned()
            } else {
                text
            }
        })
        .unwrap_or_default();
    div()
        .id(id)
        .child(item_icon(state.item_image(item_id), ITEM_SIZE))
        .tooltip(rich_tooltip(name, body))
        .into_any_element()
}

// ---------------------------------------------------------------- skills

/// Color of an ability key.
pub fn key_color(skill: Skill) -> Rgba {
    match skill {
        Skill::Q => theme::KEY_Q,
        Skill::W => theme::KEY_W,
        Skill::E => theme::KEY_E,
        Skill::R => theme::KEY_R,
    }
}

/// A square with the ability letter in its key color.
fn skill_key(skill: Skill, size: Pixels) -> Div {
    let color = key_color(skill);
    div()
        .size(size)
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(4.))
        .border_1()
        .border_color(color)
        .bg(theme::RAISED)
        .text_size(size * 0.45)
        .font_weight(theme::BOLD)
        .text_color(color)
        .child(skill.as_char().to_string())
}

/// The footer: the "Ability Max Order" block (three 36px keys joined by
/// chevrons) and, when the build has one, the level grid for levels 1 to
/// 18 to its right.
pub fn skill_order(build: &Build) -> Div {
    let mut max = div().flex().items_center().gap(theme::SPACE_2);
    for (i, &skill) in build.skill_max.iter().enumerate() {
        if i > 0 {
            max = max.child(icon(icons::CHEVRON_RIGHT, px(14.), theme::TEXT_HINT));
        }
        max = max.child(skill_key(skill, px(36.)));
    }
    let max = div()
        .flex()
        .flex_col()
        .flex_none()
        .gap(theme::SPACE_3)
        .child(title("Ability Max Order"))
        .child(max);
    div()
        .flex()
        .flex_wrap()
        .items_end()
        .gap(px(40.))
        .child(max)
        .when(!build.skill_order.is_empty(), |d| {
            d.child(skill_grid(&build.skill_order))
        })
}

/// Rows Q, W, E, R; one 20x18 cell per level with a 2px gap; the taken
/// ability's cell shows its letter.
fn skill_grid(order: &[Skill]) -> Div {
    let levels = order.len().min(18);
    let cell = |content: Option<(char, Rgba)>| {
        let base = div()
            .w(CELL_W)
            .h(CELL_H)
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(2.))
            .bg(theme::RAISED)
            .text_size(theme::CAPTION)
            .font_weight(theme::BOLD);
        match content {
            Some((letter, color)) => base.text_color(color).child(letter.to_string()),
            None => base,
        }
    };
    let header = div()
        .flex()
        .gap(px(2.))
        .child(div().w(CELL_W).flex_none())
        .children((1..=levels).map(|level| {
            div()
                .w(CELL_W)
                .flex_none()
                .text_center()
                .text_size(theme::CAPTION)
                .text_color(theme::TEXT_SECONDARY)
                .child(level.to_string())
        }));
    div()
        .flex()
        .flex_col()
        .flex_none()
        .gap(px(2.))
        .child(header)
        .children([Skill::Q, Skill::W, Skill::E, Skill::R].map(|skill| {
            div()
                .flex()
                .gap(px(2.))
                .child(skill_key(skill, CELL_W).h(CELL_H))
                .children(order[..levels].iter().map(|&taken| {
                    cell((taken == skill).then(|| (skill.as_char(), key_color(skill))))
                }))
        }))
}

// ---------------------------------------------------------------- tooltip

/// Builder for `.tooltip(..)` with a bold title and a wrapped description,
/// at most 300px wide. An empty `body` shows only the title.
pub fn rich_tooltip(
    title: impl Into<SharedString>,
    body: impl Into<SharedString>,
) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    let title = title.into();
    let body = body.into();
    move |_, cx| {
        cx.new(|_| RichTooltip {
            title: title.clone(),
            body: body.clone(),
        })
        .into()
    }
}

struct RichTooltip {
    title: SharedString,
    body: SharedString,
}

impl Render for RichTooltip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .font_family(theme::FONT_FAMILY)
            .max_w(px(300.))
            .flex()
            .flex_col()
            .gap(px(2.))
            .px(theme::SPACE_2)
            .py(theme::SPACE_1)
            .bg(theme::SHADE6)
            .border_1()
            .border_color(theme::SHADE4)
            .rounded(theme::RADIUS_SMALL)
            .child(
                div()
                    .text_size(theme::CAPTION)
                    .font_weight(theme::SEMIBOLD)
                    .text_color(theme::TEXT)
                    .child(self.title.clone()),
            )
            .when(!self.body.is_empty(), |d| {
                d.child(
                    div()
                        .text_size(theme::CAPTION)
                        .text_color(theme::TEXT_SECONDARY)
                        .child(self.body.clone()),
                )
            })
    }
}

// ---------------------------------------------------------------- text helpers

/// Removes HTML-like tags from Data Dragon text (`<br>`, `<font ...>`,
/// `<magicDamage>`, `<lol-uikit-tooltipped-keyword ...>`), turns `<br>`,
/// `<li>` and `<p>` into line breaks, decodes the common entities, and
/// collapses whitespace (at most one blank line in a row).
pub fn strip_html(text: &str) -> String {
    let mut plain = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('<') {
        plain.push_str(&rest[..start]);
        let Some(len) = rest[start..].find('>') else {
            // A lone '<' is text, not a tag.
            plain.push_str(&rest[start..]);
            rest = "";
            break;
        };
        let tag = &rest[start + 1..start + len];
        let name = tag
            .trim_start_matches('/')
            .split(|c: char| c.is_whitespace() || c == '/')
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase();
        if matches!(name.as_str(), "br" | "li" | "p") {
            plain.push('\n');
        }
        rest = &rest[start + len + 1..];
    }
    plain.push_str(rest);
    let plain = plain
        .replace("&nbsp;", " ")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&amp;", "&");

    let mut lines: Vec<String> = Vec::new();
    for line in plain.lines() {
        let line = line.split_whitespace().collect::<Vec<_>>().join(" ");
        if line.is_empty() && lines.last().is_none_or(|l| l.is_empty()) {
            continue;
        }
        lines.push(line);
    }
    while lines.last().is_some_and(|l| l.is_empty()) {
        lines.pop();
    }
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strip_html_removes_tags_and_keeps_breaks() {
        let text = "Ahri heals.<br><br>After a <font color='#FF0000'>takedown</font>, \
                    she deals <magicDamage>40&nbsp;magic damage</magicDamage> &amp; more.";
        assert_eq!(
            strip_html(text),
            "Ahri heals.\n\nAfter a takedown, she deals 40 magic damage & more."
        );
    }

    #[test]
    fn strip_html_handles_lone_angle_bracket_and_blank_lines() {
        assert_eq!(strip_html("a < b"), "a < b");
        assert_eq!(strip_html("<br><br>x<br><br><br><br>y<br>"), "x\n\ny");
        assert_eq!(strip_html(""), "");
    }
}
