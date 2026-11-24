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
use std::rc::Rc;

use gpui::{
    AnyElement, AnyView, App, AppContext, Context, Div, ElementId, Hsla, IntoElement,
    ParentElement, Pixels, Render, Rgba, SharedString, Stateful, Styled, Window, div, img,
    linear_color_stop, linear_gradient, prelude::*, px,
};
use rl_engine::SourcedBuild;
use rl_engine::blitz::BuildOptions;
use rl_engine::ddragon::{RuneTree, STAT_SHARD_ROWS};
use rl_engine::stats::{Build, RunePage, Skill};

use crate::assets::icons;
use crate::components::{count_label, icon, item_icon, rune_icon, wr_chip};
use crate::format::format_count;
use crate::state::AppState;
use crate::theme;

/// Icon size of keystones.
const KEYSTONE_SIZE: Pixels = px(52.);
/// Gap between keystones (67px pitch).
const KEYSTONE_GAP: Pixels = px(15.);
/// Gap above and below the keystone row.
const KEYSTONE_ROW_GAP: Pixels = px(22.);
/// Circle size of minor runes.
const RUNE_SIZE: Pixels = px(46.);
/// Gap between minor runes, in a row and between rows (56px pitch).
const RUNE_ROW_GAP: Pixels = px(10.);
/// Width of the primary tree column (four keystones).
const PRIMARY_WIDTH: Pixels = px(253.);
/// Circle size of stat shards.
const SHARD_SIZE: Pixels = px(30.);
/// Gap between stat shards, in a row and between rows (38px pitch).
const SHARD_ROW_GAP: Pixels = px(8.);
/// Size of the tree icons above each tree.
const TREE_ICON_SIZE: Pixels = px(16.);
/// Icon size of items.
const ITEM_SIZE: Pixels = px(32.);
/// Icon size of summoner spells.
const SPELL_SIZE: Pixels = px(28.);
/// Width of the build list column.
const LIST_WIDTH: Pixels = px(328.);
/// Width of the spells and items column.
const SIDE_WIDTH: Pixels = px(220.);
/// Width and height of a skill grid cell.
const CELL_W: Pixels = px(20.);
const CELL_H: Pixels = px(18.);

/// Where a build came from ("Blitz.gg · Platinum+ · ..."), and in yellow
/// why the preferred source was skipped.
// Champion Select shows the source line; kept public for that page.
#[allow(dead_code)]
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

/// Click handler that gets an option's index.
pub type IndexHandler = Rc<dyn Fn(usize, &mut Window, &mut App)>;

/// Numbers the champion page adds to the build card (Blitz.gg page
/// builds). The default adds nothing, which is the plain card.
#[derive(Default)]
pub struct BuildExtras {
    /// Keystone options as (keystone id, win rate, games). Shown as chips
    /// above the rune page; the selected one is outlined.
    pub keystones: Vec<(i64, f64, u64)>,
    /// Index of the selected keystone chip.
    pub selected_keystone: usize,
    /// Called with the clicked keystone chip's index.
    pub on_keystone: Option<IndexHandler>,
    /// Summoner spell pairs as (spells, win rate, games), most played
    /// first. Replaces the build's single pair when not empty.
    pub spells: Vec<([i64; 2], f64, u64)>,
    /// Win rate and games of the skill order.
    pub skill_sample: Option<(f64, u64)>,
    /// Q, W, E and R icons of the champion, for the skill order.
    pub ability_icons: Option<[Option<PathBuf>; 4]>,
    /// Leave the runes out (ARAM Mayhem): items take the wide column and
    /// the spells the side column.
    pub no_runes: bool,
}

impl BuildExtras {
    /// The keystone, spell and skill order numbers of a Blitz.gg variant;
    /// empty for builds from other sources.
    pub fn from_options(options: Option<&BuildOptions>) -> Self {
        let Some(options) = options else {
            return Self::default();
        };
        Self {
            keystones: options
                .keystones
                .iter()
                .map(|k| (k.keystone_id, k.sample.win_rate(), k.sample.games))
                .collect(),
            spells: options
                .spells
                .iter()
                .filter(|s| s.ids.len() == 2)
                .map(|s| ([s.ids[0], s.ids[1]], s.sample.win_rate(), s.sample.games))
                .collect(),
            skill_sample: (options.skill_order.games > 0)
                .then(|| (options.skill_order.win_rate(), options.skill_order.games)),
            ..Self::default()
        }
    }
}

/// The full build: runes, spells and items, and the skill order
/// underneath. `late_items` (Blitz.gg builds) get their own group. `list`
/// (usually [`build_list`]) becomes a fixed 328px column on the left.
// The Champion Select build panel uses the plain card.
#[allow(dead_code)]
pub fn build_card_with_list(
    id_prefix: &str,
    list: Option<AnyElement>,
    build: &Build,
    late_items: &[i64],
    state: &AppState,
) -> Div {
    build_card_full(
        id_prefix,
        list,
        build,
        late_items,
        BuildExtras::default(),
        state,
    )
}

/// [`build_card_with_list`] with the champion page's [`BuildExtras`].
pub fn build_card_full(
    id_prefix: &str,
    list: Option<AnyElement>,
    build: &Build,
    late_items: &[i64],
    extras: BuildExtras,
    state: &AppState,
) -> Div {
    let spells = if extras.spells.is_empty() {
        summoner_spells(id_prefix, build.spells, state)
    } else {
        spell_rows(id_prefix, &extras.spells, state)
    };
    let top = if extras.no_runes {
        div()
            .flex()
            .flex_wrap()
            .gap(theme::SPACE_6)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w(px(300.))
                    .gap(theme::SPACE_3)
                    .child(title("Items"))
                    .child(item_groups(id_prefix, build, late_items, state)),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_none()
                    .w(SIDE_WIDTH)
                    .gap(theme::SPACE_3)
                    .child(title("Summoner Spells"))
                    .child(spells),
            )
    } else {
        let mut runes = div()
            .flex()
            .flex_col()
            .items_center()
            .flex_1()
            .min_w(px(360.))
            .gap(px(10.))
            .child(title("Runes"));
        if !extras.keystones.is_empty() {
            runes = runes.child(keystone_chips(
                id_prefix,
                &extras.keystones,
                extras.selected_keystone,
                extras.on_keystone.clone(),
                state,
            ));
        }
        div()
            .flex()
            .flex_wrap()
            .gap(theme::SPACE_4)
            .child(runes.child(rune_page(id_prefix, &build.runes, state).mt(px(9.))))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_none()
                    .w(SIDE_WIDTH)
                    .gap(px(8.))
                    .child(title("Summoner Spells"))
                    .child(spells)
                    .child(title("Items").mt(px(12.)))
                    .child(item_groups(id_prefix, build, late_items, state)),
            )
    };
    let main = div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w(px(0.))
        .pt(px(14.))
        .gap(theme::SPACE_6)
        .child(top)
        .child(
            skill_order_with(build, extras.skill_sample, extras.ability_icons.as_ref())
                .justify_center(),
        );
    div()
        .flex()
        .gap(theme::SPACE_4)
        .when_some(list, |d, list| {
            // The list does not grow the card: it fills the column the
            // build sets and scrolls when it is longer.
            d.child(
                div().relative().flex_none().w(LIST_WIDTH).child(
                    div()
                        .id(SharedString::from(format!("{id_prefix}-list")))
                        .absolute()
                        .inset_0()
                        .overflow_y_scroll()
                        .child(list),
                ),
            )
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
/// the keystone (when `keystone` is set) and the first two core items
/// (26px) and a win rate chip. The selected row gets the accent bar and
/// tint.
pub fn build_list_row(
    id: impl Into<ElementId>,
    name: impl Into<SharedString>,
    build: &Build,
    keystone: bool,
    selected: bool,
    state: &AppState,
) -> Stateful<Div> {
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
                        .text_size(theme::SECTION)
                        .font_weight(theme::SEMIBOLD)
                        .text_color(if selected { theme::TURQ } else { theme::TEXT })
                        .child(name.into()),
                )
                .when(build.games > 0, |d| {
                    d.child(count_label(u64::from(build.games)))
                }),
        )
        .when(keystone, |d| {
            d.child(rune_icon(state.rune_image(build.runes.perks[0]), px(26.)))
        })
        .children(
            build
                .core_items
                .iter()
                .take(2)
                .map(|&item| item_icon(state.item_image(item), px(26.))),
        )
        .when(build.games > 0, |d| d.child(list_wr_chip(build.win_rate)));
    selected_build_row(row, selected)
}

/// The selected build list row: a turquoise tint that fades to the right
/// and a 3px turquoise bar on the left edge.
pub fn selected_build_row<E: Styled + ParentElement>(row: E, selected: bool) -> E {
    if !selected {
        return row;
    }
    row.relative()
        .rounded(px(0.))
        .bg(linear_gradient(
            90.,
            linear_color_stop(theme::alpha(theme::TURQ, 0.18), 0.),
            linear_color_stop(theme::alpha(theme::TURQ, 0.04), 1.),
        ))
        .child(
            div()
                .absolute()
                .left_0()
                .top_0()
                .bottom_0()
                .w(px(3.))
                .bg(theme::TURQ),
        )
}

/// A `section` title.
fn title(text: &'static str) -> Div {
    div()
        .text_size(theme::SECTION)
        .font_weight(theme::SEMIBOLD)
        .text_color(theme::TEXT)
        .child(text)
}

/// Keystone option chips: the keystone (26px), a win rate chip and the
/// games under it. The selected chip has the raised fill and a border.
pub fn keystone_chips(
    id_prefix: &str,
    options: &[(i64, f64, u64)],
    selected: usize,
    on_select: Option<IndexHandler>,
    state: &AppState,
) -> Div {
    div()
        .flex()
        .flex_wrap()
        .justify_center()
        .gap(theme::SPACE_2)
        .children(
            options
                .iter()
                .enumerate()
                .map(|(i, &(keystone, win_rate, games))| {
                    let active = i == selected;
                    let name = state
                        .static_data
                        .as_deref()
                        .and_then(|d| d.rune(keystone))
                        .map(|r| r.name.clone())
                        .unwrap_or_default();
                    let chip = div()
                        .id(element_id(id_prefix, "keystone", i))
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .min_w(px(104.))
                        .px(px(10.))
                        .py(px(6.))
                        .rounded(theme::RADIUS_SMALL)
                        .bg(theme::SHADE5)
                        .border_1()
                        .border_color(if active { theme::SHADE3 } else { theme::SHADE5 })
                        .when(!active, |d| d.opacity(0.8))
                        .when(on_select.is_some(), |d| {
                            d.cursor_pointer().hover(|s| s.opacity(1.))
                        })
                        .tooltip(rich_tooltip(name, ""))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(theme::SPACE_2)
                                .child(rune_icon(state.rune_image(keystone), px(28.)))
                                .child(wr_chip(chip_percent(win_rate), wr_color(win_rate))),
                        )
                        .child(count_label(games));
                    match on_select.clone() {
                        Some(handler) => chip
                            .on_click(move |_, window, cx| handler(i, window, cx))
                            .into_any_element(),
                        None => chip.into_any_element(),
                    }
                }),
        )
}

/// A win rate chip's text: a whole percent ("52%").
pub fn chip_percent(ratio: f64) -> String {
    format!("{:.0}%", ratio * 100.)
}

/// Win rate chip color: the win color at 50% and above, else the loss
/// color.
pub fn wr_color(win_rate: f64) -> Rgba {
    if win_rate >= 0.5 {
        theme::WIN
    } else {
        theme::LOSS
    }
}

/// A build list win rate chip. Its text and fill fade from neutral at
/// 50% to the loss color at 47% and below and to the win color at 53% and
/// above, like the reference.
pub fn list_wr_chip(win_rate: f64) -> Div {
    let delta = (win_rate - 0.5) as f32;
    let strength = (delta.abs() / 0.03).min(1.);
    let target = if delta < 0. { theme::LOSS } else { theme::WIN };
    let neutral = theme::mix(theme::TEXT, theme::TEXT_SECONDARY, 0.5);
    let text = theme::mix(neutral, target, strength);
    let tint = theme::mix(theme::SHADE10, target, 0.2);
    wr_chip(chip_percent(win_rate), text).bg(theme::mix(theme::SHADE5, tint, strength * 0.5))
}

/// Summoner spell pairs with their win rate chip and games, one 36px
/// raised row each.
pub fn spell_rows(id_prefix: &str, rows: &[([i64; 2], f64, u64)], state: &AppState) -> Div {
    let data = state.static_data.as_deref();
    div()
        .flex()
        .flex_col()
        .items_start()
        .gap(theme::SPACE_2)
        .children(
            rows.iter()
                .take(2)
                .enumerate()
                .map(|(row, &(spells, win_rate, games))| {
                    div()
                        .flex()
                        .items_center()
                        .gap(theme::SPACE_2)
                        .h(theme::CONTROL_HEIGHT)
                        .px(px(5.))
                        .bg(theme::RAISED)
                        .rounded(theme::RADIUS_SMALL)
                        .children(spells.iter().enumerate().map(|(i, &key)| {
                            let spell = data.and_then(|d| d.summoner_spell(key));
                            let name =
                                spell.map_or_else(|| format!("Spell {key}"), |s| s.name.clone());
                            let desc = spell
                                .map(|s| strip_html(&s.description))
                                .unwrap_or_default();
                            div()
                                .id(element_id(id_prefix, "spell-row", row * 2 + i))
                                .flex_none()
                                .child(item_icon(state.spell_image(key), SPELL_SIZE))
                                .tooltip(rich_tooltip(name, desc))
                        }))
                        .child(wr_chip(chip_percent(win_rate), wr_color(win_rate)))
                        .child(
                            div()
                                .pr(theme::SPACE_2)
                                .text_size(theme::CAPTION)
                                .font_weight(theme::BOLD)
                                .text_color(theme::TEXT)
                                .child(format!("{} GAMES", format_count(games))),
                        )
                }),
        )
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

/// The rune page: two tree columns 28px apart. Each starts with a row of
/// tree icons (the active tree lit). The primary column (253px) shows the
/// keystone row (52px) and three rows of minor runes (46px circles); the
/// secondary column shows its three minor rows and the three stat shard rows
/// (30px circles). Chosen runes are lit with a ring in the tree color (gold for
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
        .gap(px(28.))
        .child(
            div()
                .flex()
                .flex_col()
                .items_center()
                .w(PRIMARY_WIDTH)
                .child(tree_icons(&tree_ids, primary.id, None, state))
                .child(keystone_row(id_prefix, primary, page.perks[0], state).my(KEYSTONE_ROW_GAP))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(RUNE_ROW_GAP)
                        .children(minor_rows(id_prefix, primary, &page.perks[1..4], state)),
                ),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap(RUNE_ROW_GAP)
                .child(tree_icons(&tree_ids, secondary.id, Some(primary.id), state).mb(px(9.)))
                .children(minor_rows(id_prefix, secondary, &page.perks[4..6], state))
                .child(shard_rows(id_prefix, &page.perks[6..9], state).mt(px(2.))),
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

/// The keystone row: 52px icons, the chosen one lit.
fn keystone_row(id_prefix: &str, tree: &RuneTree, chosen: i64, state: &AppState) -> Div {
    let Some(slot) = tree.slots.first() else {
        return div();
    };
    div()
        .flex()
        .justify_center()
        .gap(KEYSTONE_GAP)
        .children(slot.runes.iter().map(|rune| {
            div()
                .id(element_id(id_prefix, "rune", rune_index(rune.id)))
                .flex_none()
                .when(rune.id != chosen, |d| d.opacity(0.45))
                .child(rune_art(
                    state.rune_image(rune.id),
                    KEYSTONE_SIZE,
                    rune.id != chosen,
                ))
                .tooltip(rich_tooltip(
                    rune.name.clone(),
                    strip_html(&rune.short_desc),
                ))
        }))
}

/// Minor rune rows 1 to 3 of `tree` as 46px circles.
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
                .gap(RUNE_ROW_GAP)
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
                .gap(SHARD_ROW_GAP)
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
        theme::SHADE4.into()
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
        .when(!chosen, |d| d.opacity(0.5))
        .child(rune_art(path, size * 0.8, !chosen))
}

/// A rune icon; `gray` draws the runes that were not picked without color.
fn rune_art(path: Option<PathBuf>, size: Pixels, gray: bool) -> AnyElement {
    match path {
        Some(path) if gray => img(path)
            .size(size)
            .flex_none()
            .rounded(size / 2.)
            .grayscale(true)
            .into_any_element(),
        path => rune_icon(path, size),
    }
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
    div().flex().flex_col().gap(px(10.)).children(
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
                .text_size(theme::BODY)
                .font_weight(theme::SEMIBOLD)
                .text_color(theme::SHADE4)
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
/// 18 16px to its right. The build cards center it under the runes and
/// items with `.justify_center()`, like the reference.
pub fn skill_order(build: &Build) -> Div {
    skill_order_with(build, None, None)
}

/// [`skill_order`] with the order's win rate and games under the title, and
/// the champion's ability icons (Q, W, E, R) instead of letter keys.
pub fn skill_order_with(
    build: &Build,
    sample: Option<(f64, u64)>,
    icons: Option<&[Option<PathBuf>; 4]>,
) -> Div {
    let key = |skill: Skill, size: Pixels| -> AnyElement {
        match icons {
            Some(paths) => ability_key(skill, paths[skill_index(skill)].clone(), size),
            None => skill_key(skill, size).into_any_element(),
        }
    };
    let mut max = div().flex().items_center().gap(theme::SPACE_2);
    for (i, &skill) in build.skill_max.iter().enumerate() {
        if i > 0 {
            max = max.child(icon(icons::CHEVRON_RIGHT, px(14.), theme::TEXT_HINT));
        }
        max = max.child(key(skill, px(36.)));
    }
    let max = div()
        .flex()
        .flex_col()
        .flex_none()
        .gap(theme::SPACE_2)
        .child(title("Ability Max Order"))
        .when_some(sample, |d, (win_rate, games)| {
            d.child(
                div()
                    .flex()
                    .items_center()
                    .gap(theme::SPACE_2)
                    .child(wr_chip(chip_percent(win_rate), wr_color(win_rate)))
                    .child(count_label(games)),
            )
        })
        .child(max);
    div()
        .flex()
        .flex_wrap()
        .items_end()
        .gap_x(theme::SPACE_4)
        .gap_y(px(40.))
        .child(max)
        .when(!build.skill_order.is_empty(), |d| {
            d.child(skill_grid_with(&build.skill_order, &key))
        })
}

fn skill_index(skill: Skill) -> usize {
    match skill {
        Skill::Q => 0,
        Skill::W => 1,
        Skill::E => 2,
        Skill::R => 3,
    }
}

/// An ability icon with its key letter in the bottom right corner.
pub fn ability_key(skill: Skill, image: Option<PathBuf>, size: Pixels) -> AnyElement {
    let color = key_color(skill);
    div()
        .relative()
        .flex_none()
        .size(size)
        .child(item_icon(image, size))
        .child(
            div()
                .absolute()
                .bottom(px(-2.))
                .right(px(-2.))
                .px(px(2.))
                .rounded(px(3.))
                .bg(theme::SHADE10)
                .text_size(if size >= px(30.) {
                    theme::MICRO
                } else {
                    px(8.)
                })
                .font_weight(theme::BOLD)
                .text_color(color)
                .child(skill.as_char().to_string()),
        )
        .into_any_element()
}

/// The level grid alone: rows Q, W, E, R; one 20x18 cell per level with
/// a 2px gap; the taken ability's cell shows its letter. Each row starts
/// with the champion's ability icon, or a letter key without `icons`.
pub fn skill_grid(order: &[Skill], icons: Option<&[Option<PathBuf>; 4]>) -> Div {
    skill_grid_with(order, &|skill, size| match icons {
        Some(paths) => ability_key(skill, paths[skill_index(skill)].clone(), size),
        None => skill_key(skill, size).h(CELL_H).into_any_element(),
    })
}

/// [`skill_grid`] with `key` drawing each row's leading key.
fn skill_grid_with(order: &[Skill], key: &dyn Fn(Skill, Pixels) -> AnyElement) -> Div {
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
                .child(
                    div()
                        .w(CELL_W)
                        .h(CELL_H)
                        .flex_none()
                        .child(key(skill, CELL_H)),
                )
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
