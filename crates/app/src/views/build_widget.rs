//! The build card shared by the Champion Select and Champions pages
//! (docs/UI_REFERENCE.md, "Build card"):
//!
//! ```text
//! row, gap 24
//!   build list      fixed 328px, own inner card (optional, see build_card_full)
//!   column flex 1
//!     row, gap 24
//!       runes           flex 1, centered: title, primary and secondary trees
//!       spells + items  fixed 240px
//!     footer: Ability Max Order block and the level grid
//! ```
//!
//! [`build_card_full`] draws a [`Build`] and its late items, with an
//! optional left column of [`build_list_row`]s for the build variants. It returns a plain
//! `Div` without a card frame, so the caller wraps it in
//! `components::card()` and adds its own header (games, import toggles).
//! The parts are public too ([`rune_page`], [`summoner_spells`],
//! [`item_groups`], [`skill_order_with`]) for pages that lay them out
//! differently.
//!
//! Element ids are built from `id_prefix`, which must be unique on the page
//! (for example `"champions-build"` or `"champ-select-build"`).
//!
//! [`strip_html`] turns Data Dragon descriptions into plain text.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    Animation, AnimationExt, AnyElement, AnyView, App, AppContext, Context, Div, ElementId,
    IntoElement, ParentElement, Pixels, Render, Rgba, SharedString, Stateful, Styled, Window, div,
    linear_color_stop, linear_gradient, prelude::*, px, relative,
};
use rl_engine::blitz::{BuildOptions, RuneStats, Sample};
use rl_engine::ddragon::{RuneTree, STAT_SHARD_ROWS};
use rl_engine::stats::{Build, RunePage, Skill};

use crate::assets::icons;
use crate::components::{count_label, icon, item_icon, rune_icon, wr_chip};
use crate::format::format_count;
use crate::sized_image::sized_img;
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
/// Gap between the two tree columns.
const TREE_GAP: Pixels = px(28.);
/// Width of the whole rune page: the primary column, the gap and the
/// secondary column (three minor runes, 158px).
const RUNE_PAGE_WIDTH: Pixels = px(439.);
/// Room a shrunk rune page leaves free. Runes that fill their space exactly
/// make the page's smallest width equal to its real width. Taffy's size
/// cache then mixes up the two, and the champion page's title wraps.
const RUNE_PAGE_SLACK: Pixels = px(2.);
/// Circle size of stat shards.
const SHARD_SIZE: Pixels = px(30.);
/// Gap between the stat shards of a row (38px pitch).
const SHARD_GAP: Pixels = px(8.);
/// Gap between stat shard rows (42px pitch).
const SHARD_ROW_GAP: Pixels = px(12.);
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
const CELL_W: Pixels = px(18.);
const CELL_H: Pixels = px(18.);
/// Gap between skill grid cells.
const CELL_GAP: Pixels = px(4.);

/// Click handler that gets an option's index.
pub type IndexHandler = Rc<dyn Fn(usize, &mut Window, &mut App)>;

/// Numbers the champion page adds to the build card (Blitz.gg page
/// builds). The default adds nothing, which is the plain card.
#[derive(Default)]
pub struct BuildExtras {
    /// Keystone options as (keystone id, secondary tree id or 0, win rate,
    /// games). Shown as chips above the rune page; the selected one is
    /// outlined.
    pub keystones: Vec<(i64, i64, f64, u64)>,
    /// Index of the selected keystone chip.
    pub selected_keystone: usize,
    /// Called with the clicked keystone chip's index.
    pub on_keystone: Option<IndexHandler>,
    /// Summoner spell pairs as (spells, win rate, games), most played
    /// first. Replaces the build's single pair when not empty.
    pub spells: Vec<([i64; 2], f64, u64)>,
    /// Win rate and games of the skill order.
    pub skill_sample: Option<(f64, u64)>,
    /// Ability and passive icons of the champion, for the skill order.
    pub ability_icons: Option<AbilityIcons>,
    /// Leave the runes out (ARAM Mayhem): items take the wide column and
    /// the spells the side column.
    pub no_runes: bool,
    /// Win rates of single runes and shards, shown in their tooltips.
    pub rune_stats: Option<RuneStats>,
    /// Components bought for each completed item (Blitz.gg builds), for
    /// the full build order. `None` for other sources.
    pub item_orders: Option<HashMap<i64, Vec<i64>>>,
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
                .map(|k| {
                    let sub_style = k.page.as_ref().map_or(0, |p| p.sub_style);
                    (
                        k.keystone_id,
                        sub_style,
                        k.sample.win_rate(),
                        k.sample.games,
                    )
                })
                .collect(),
            spells: options
                .spells
                .iter()
                .filter(|s| s.ids.len() == 2)
                .map(|s| ([s.ids[0], s.ids[1]], s.sample.win_rate(), s.sample.games))
                .collect(),
            skill_sample: (options.skill_order.games > 0)
                .then(|| (options.skill_order.win_rate(), options.skill_order.games)),
            rune_stats: Some(options.runes.clone()),
            item_orders: Some(options.item_orders.clone()),
            ..Self::default()
        }
    }
}

/// The full build: runes, spells and items, and the skill order
/// underneath, with the champion page's [`BuildExtras`]. `late_items`
/// (Blitz.gg builds) get their own group. `list` becomes a fixed 328px
/// column on the left. `viewport` is the width of the window; in a narrow
/// one the runes shrink to fit.
pub fn build_card_full(
    id_prefix: &str,
    list: Option<AnyElement>,
    build: &Build,
    late_items: &[i64],
    extras: BuildExtras,
    viewport: Pixels,
    state: &AppState,
) -> Div {
    let spells = if extras.spells.is_empty() {
        summoner_spells(id_prefix, build.spells, state)
    } else {
        spell_rows(id_prefix, &extras.spells, None, None, state)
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
                    .child(item_groups(
                        id_prefix,
                        build,
                        late_items,
                        extras.item_orders.as_ref(),
                        state,
                    )),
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
            .min_w(px(0.))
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
            .gap(theme::SPACE_4)
            .child(
                runes.child(
                    rune_page_scaled(
                        id_prefix,
                        &build.runes,
                        extras.rune_stats.as_ref(),
                        false,
                        state,
                        rune_scale(runes_width(viewport, theme::SPACE_4)),
                    )
                    .mt(px(9.)),
                ),
            )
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
                    .child(item_groups(
                        id_prefix,
                        build,
                        late_items,
                        extras.item_orders.as_ref(),
                        state,
                    )),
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

/// Win rate change since the last patch from which a build list row shows
/// the rising or falling chart. The threshold is ours: Blitz.gg sends the
/// change but not when its website draws the chart.
const TREND_CHANGE: f64 = 0.02;

/// One 49px row of the build list: the build name over "N GAMES", then
/// the keystone (when `keystone` is set) and the first two core items
/// (24px) and a win rate chip. `change` is the win rate change since the
/// last patch, when known; a build that moved by [`TREND_CHANGE`] gets a
/// small chart after its name. The selected row gets the accent bar and
/// tint.
#[allow(clippy::too_many_arguments)]
pub fn build_list_row(
    id: impl Into<ElementId>,
    lead: Option<AnyElement>,
    name: impl Into<SharedString>,
    build: &Build,
    change: Option<f64>,
    keystone: bool,
    selected: bool,
    state: &AppState,
) -> Stateful<Div> {
    let row = div()
        .id(id)
        .flex()
        .items_center()
        .gap(theme::SPACE_2)
        .h(px(49.))
        .px(theme::SPACE_4)
        .rounded(theme::RADIUS_SMALL)
        .cursor_pointer()
        .when(!selected, |d| d.hover(|s| s.bg(theme::SHADE6)))
        .children(lead)
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w(px(0.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(5.))
                        .text_size(theme::SECTION)
                        .line_height(px(19.))
                        .font_weight(theme::SEMIBOLD)
                        .whitespace_nowrap()
                        .overflow_hidden()
                        .text_color(if selected { theme::TURQ } else { theme::TEXT })
                        .child(name.into())
                        .children(change.filter(|c| c.abs() >= TREND_CHANGE).map(|c| {
                            let (glyph, color) = if c > 0. {
                                (icons::TREND_UP, theme::STAT_GAIN)
                            } else {
                                (icons::TREND_DOWN, theme::LOSS)
                            };
                            icon(glyph, px(14.), color)
                        })),
                )
                .when(build.games > 0, |d| {
                    d.child(count_label(u64::from(build.games)).line_height(px(15.)))
                }),
        )
        .when(keystone, |d| {
            d.child(keystone_icon(
                build.runes.perks[0],
                build.runes.sub_style,
                px(24.),
                state,
            ))
        })
        .child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(4.))
                .children(
                    build
                        .core_items
                        .iter()
                        .take(2)
                        .map(|&item| item_icon(state.item_image(item), px(24.))),
                )
                .when(build.games > 0, |d| d.child(list_wr_chip(build.win_rate))),
        );
    selected_build_row(row, selected)
}

/// The selected build list row: a turquoise tint that fades to nothing at
/// the right and a 2px turquoise bar on the left edge.
pub fn selected_build_row<E: Styled + ParentElement>(row: E, selected: bool) -> E {
    if !selected {
        return row;
    }
    row.relative()
        .rounded(px(0.))
        .bg(linear_gradient(
            90.,
            linear_color_stop(theme::alpha(theme::TURQ, 0.2), 0.),
            linear_color_stop(theme::alpha(theme::TURQ, 0.), 1.),
        ))
        .child(
            div()
                .absolute()
                .left_0()
                .top_0()
                .bottom_0()
                .w(px(2.))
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

/// Keystone option chips: the keystone with its secondary tree badge
/// (28px), a win rate chip and the games under it. The chips that are not
/// selected are dimmed.
pub fn keystone_chips(
    id_prefix: &str,
    options: &[(i64, i64, f64, u64)],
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
                .map(|(i, &(keystone, sub_style, win_rate, games))| {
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
                        .min_w(px(106.))
                        .px(px(9.))
                        .py(px(7.))
                        .rounded(px(8.))
                        .bg(theme::SHADE5)
                        .when(!active, |d| d.opacity(0.6))
                        .when(on_select.is_some(), |d| {
                            d.cursor_pointer().hover(|s| s.opacity(1.))
                        })
                        .tooltip(rich_tooltip(name, ""))
                        .child(
                            div()
                                .flex()
                                .items_start()
                                .justify_between()
                                .gap(theme::SPACE_2)
                                .child(keystone_icon(keystone, sub_style, px(28.), state))
                                .child(list_wr_chip(win_rate)),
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

/// A keystone `size` across with its secondary tree's icon over the bottom
/// right corner. Without a secondary tree (`sub_style` 0)
/// only the keystone shows.
pub fn keystone_icon(keystone: i64, sub_style: i64, size: Pixels, state: &AppState) -> Div {
    let badge = size * 0.6;
    div()
        .relative()
        .flex_none()
        .size(size)
        .child(rune_icon(state.rune_image(keystone), size))
        .when(sub_style > 0, |d| {
            d.child(
                div()
                    .absolute()
                    .right(-size * 0.2)
                    .bottom(-size * 0.1)
                    .size(badge)
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(rune_icon(state.rune_image(sub_style), badge * 0.75)),
            )
        })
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
/// row each. With `on_select`, rows are clickable and the ones that are
/// not `selected` are dimmed.
pub fn spell_rows(
    id_prefix: &str,
    rows: &[([i64; 2], f64, u64)],
    selected: Option<usize>,
    on_select: Option<IndexHandler>,
    state: &AppState,
) -> Div {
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
                    let dimmed = selected.is_some_and(|s| s != row);
                    let color = wr_color(win_rate);
                    let handler = on_select.clone();
                    div()
                        .id(element_id(id_prefix, "spell-pair", row))
                        .flex()
                        .items_center()
                        .gap(px(4.))
                        .h(theme::CONTROL_HEIGHT)
                        .pl(px(4.))
                        .pr(px(14.))
                        .bg(theme::SHADE5)
                        .rounded(px(10.))
                        .when(dimmed, |d| d.opacity(0.7))
                        .when_some(handler, |d, handler| {
                            d.cursor_pointer()
                                .hover(|s| s.opacity(1.))
                                .on_click(move |_, window, cx| handler(row, window, cx))
                        })
                        .child(
                            div()
                                .flex()
                                .gap(px(2.))
                                .children(spells.iter().enumerate().map(|(i, &key)| {
                                    let spell = data.and_then(|d| d.summoner_spell(key));
                                    let name = spell
                                        .map_or_else(|| format!("Spell {key}"), |s| s.name.clone());
                                    let desc = spell
                                        .map(|s| strip_html(&s.description))
                                        .unwrap_or_default();
                                    div()
                                        .id(element_id(id_prefix, "spell-row", row * 2 + i))
                                        .flex_none()
                                        .child(item_icon(state.spell_image(key), SPELL_SIZE))
                                        .tooltip(rich_tooltip(name, desc))
                                })),
                        )
                        .child(wr_chip(chip_percent(win_rate), color).bg(theme::mix(
                            theme::SHADE5,
                            color,
                            0.14,
                        )))
                        .child(
                            div()
                                .text_size(theme::MICRO)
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
/// when static data or a tree is missing. With `stats`, each tooltip
/// shows the rune's win rate, games and pick rate in this build. With
/// `marks`, a dot on a rune outside the page says that `stats` has games
/// with it, so it is an alternative players of this build take.
pub fn rune_page(
    id_prefix: &str,
    page: &RunePage,
    stats: Option<&RuneStats>,
    marks: bool,
    state: &AppState,
) -> Div {
    rune_page_scaled(id_prefix, page, stats, marks, state, 1.)
}

/// Width left for the runes in a page's build card, between the build list
/// and the spells and items. `viewport` is the width of the window,
/// `list_gap` the gap after the build list.
pub fn runes_width(viewport: Pixels, list_gap: Pixels) -> Pixels {
    let page = (viewport - theme::SPACE_4 * 2.).min(theme::PAGE_MAX_WIDTH);
    // The card has 12px padding and a 1px border.
    let card = page - (theme::SPACE_3 + px(1.)) * 2.;
    card - LIST_WIDTH - list_gap - theme::SPACE_4 - SIDE_WIDTH
}

/// The scale for [`rune_page_scaled`] at which both tree columns fit side by
/// side in `width`: full size, or smaller where there is less room.
pub fn rune_scale(width: Pixels) -> f32 {
    ((width - RUNE_PAGE_SLACK) / RUNE_PAGE_WIDTH).clamp(0.5, 1.)
}

/// [`rune_page`] with every size multiplied by `scale`. The columns never
/// wrap; pick a scale that fits with [`rune_scale`].
pub fn rune_page_scaled(
    id_prefix: &str,
    page: &RunePage,
    stats: Option<&RuneStats>,
    marks: bool,
    state: &AppState,
    scale: f32,
) -> Div {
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
    let total = stats.map_or(0, |s| s.total_games);
    div()
        .flex()
        .justify_center()
        .gap(TREE_GAP * scale)
        .child(
            div()
                .flex()
                .flex_col()
                .flex_none()
                .items_center()
                .w(PRIMARY_WIDTH * scale)
                .child(tree_icons(&tree_ids, primary.id, None, state))
                .child(
                    keystone_row(
                        id_prefix,
                        primary,
                        page.perks[0],
                        stats.map(|s| (&s.primary, total)),
                        marks,
                        state,
                        scale,
                    )
                    .my(KEYSTONE_ROW_GAP * scale),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(RUNE_ROW_GAP * scale)
                        .children(minor_rows(
                            id_prefix,
                            primary,
                            &page.perks[1..4],
                            stats.map(|s| (&s.primary, total)),
                            marks,
                            state,
                            scale,
                        )),
                ),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .flex_none()
                .items_center()
                .gap(RUNE_ROW_GAP * scale)
                .child(
                    tree_icons(&tree_ids, secondary.id, Some(primary.id), state).mb(px(9.) * scale),
                )
                .children(minor_rows(
                    id_prefix,
                    secondary,
                    &page.perks[4..6],
                    stats.map(|s| (&s.secondary, total)),
                    marks,
                    state,
                    scale,
                ))
                .child(
                    shard_rows(
                        id_prefix,
                        &page.perks[6..9],
                        stats.map(|s| (&s.shards, total)),
                        marks,
                        state,
                        scale,
                    )
                    .mt(px(2.)),
                ),
        )
}

/// The row of tree icons over a tree column, gray except the `active`
/// tree; `skip` leaves out the primary tree over the secondary column. The icons have the same
/// size at every scale.
fn tree_icons(tree_ids: &[i64], active: i64, skip: Option<i64>, state: &AppState) -> Div {
    div()
        .flex()
        .gap(theme::SPACE_3)
        .children(tree_ids.iter().filter(|&&id| Some(id) != skip).map(|&id| {
            let picked = id == active;
            div()
                .size(TREE_ICON_SIZE)
                .flex_none()
                .when(!picked, |d| d.opacity(0.35))
                .children(state.rune_image(id).map(|path| {
                    sized_img(path)
                        .size(TREE_ICON_SIZE)
                        .rounded_full()
                        .grayscale(!picked)
                }))
        }))
}

/// The keystone row: 52px icons, the chosen one lit.
fn keystone_row(
    id_prefix: &str,
    tree: &RuneTree,
    chosen: i64,
    stats: Option<(&HashMap<i64, Sample>, u64)>,
    marks: bool,
    state: &AppState,
    scale: f32,
) -> Div {
    let Some(slot) = tree.slots.first() else {
        return div();
    };
    div()
        .flex()
        .justify_center()
        .gap(KEYSTONE_GAP * scale)
        .children(slot.runes.iter().map(|rune| {
            let sample = stats.and_then(|(s, _)| s.get(&rune.id).copied());
            let option = rune_option(
                element_id(id_prefix, "rune", rune_index(rune.id)),
                state.rune_image(rune.id),
                rune.id == chosen,
                RuneLook::Keystone,
                KEYSTONE_SIZE * scale,
                rune_tooltip(
                    rune.name.clone(),
                    state.rune_image(rune.id),
                    stats.map(|(_, total)| (sample, total)),
                    rune_text(&rune.long_desc, &rune.short_desc),
                ),
            );
            let marked = marks && rune.id != chosen && sample.is_some_and(|s| s.games > 0);
            marked_option(
                option,
                marked.then(|| theme::rune_tree_color(tree.id)),
                px(1.),
            )
        }))
}

/// A rune option with a 6px dot of the given color at its top right.
/// `inset` is the dot's distance from the option's corner.
fn marked_option(option: AnyElement, dot: Option<Rgba>, inset: Pixels) -> AnyElement {
    let Some(color) = dot else {
        return option;
    };
    div()
        .relative()
        .flex_none()
        .child(option)
        .child(
            div()
                .absolute()
                .top(inset)
                .right(inset)
                .size(px(6.))
                .rounded_full()
                .bg(color),
        )
        .into_any_element()
}

/// Minor rune rows 1 to 3 of `tree` as 46px circles.
fn minor_rows(
    id_prefix: &str,
    tree: &RuneTree,
    chosen: &[i64],
    stats: Option<(&HashMap<i64, Sample>, u64)>,
    marks: bool,
    state: &AppState,
    scale: f32,
) -> Vec<Div> {
    let color = theme::rune_tree_color(tree.id);
    tree.slots
        .iter()
        .skip(1)
        .take(3)
        .map(|slot| {
            div()
                .flex()
                .justify_center()
                .gap(RUNE_ROW_GAP * scale)
                .children(slot.runes.iter().map(|rune| {
                    let sample = stats.and_then(|(s, _)| s.get(&rune.id).copied());
                    let marked =
                        marks && !chosen.contains(&rune.id) && sample.is_some_and(|s| s.games > 0);
                    let option = rune_option(
                        element_id(id_prefix, "rune", rune_index(rune.id)),
                        state.rune_image(rune.id),
                        chosen.contains(&rune.id),
                        RuneLook::Circle(color),
                        RUNE_SIZE * scale,
                        rune_tooltip(
                            rune.name.clone(),
                            state.rune_image(rune.id),
                            stats.map(|(_, total)| (sample, total)),
                            rune_text(&rune.long_desc, &rune.short_desc),
                        ),
                    );
                    marked_option(option, marked.then_some(color), px(2.))
                }))
        })
        .collect()
}

/// Stat shard samples by row and shard id (see `RuneStats::shards`).
type ShardSamples = HashMap<(usize, i64), Sample>;

/// The three stat shard rows; `chosen` holds the offense, flex and defense
/// picks in that order.
fn shard_rows(
    id_prefix: &str,
    chosen: &[i64],
    stats: Option<(&ShardSamples, u64)>,
    marks: bool,
    state: &AppState,
    scale: f32,
) -> Div {
    let data = state.static_data.as_deref();
    div()
        .flex()
        .flex_col()
        .items_center()
        .gap(SHARD_ROW_GAP * scale)
        .children(STAT_SHARD_ROWS.iter().enumerate().map(|(row, options)| {
            let pick = chosen.get(row).copied().unwrap_or(0);
            div()
                .flex()
                .gap(SHARD_GAP * scale)
                .children(options.iter().enumerate().map(|(col, &shard)| {
                    let name = data
                        .and_then(|d| d.rune(shard))
                        .map(|r| (r.name.clone(), rune_text(&r.long_desc, &r.short_desc)))
                        .unwrap_or_else(|| (format!("Stat shard {shard}"), String::new()));
                    let sample = stats.and_then(|(s, _)| s.get(&(row, shard)).copied());
                    let marked = marks && shard != pick && sample.is_some_and(|s| s.games > 0);
                    let option = rune_option(
                        element_id(id_prefix, "shard", row * 3 + col),
                        state.rune_image(shard),
                        shard == pick,
                        RuneLook::Circle(theme::SHARD_RING),
                        SHARD_SIZE * scale,
                        rune_tooltip(
                            name.0,
                            state.rune_image(shard),
                            stats.map(|(_, total)| (sample, total)),
                            name.1,
                        ),
                    );
                    marked_option(option, marked.then_some(theme::YELLOW), px(0.))
                }))
        }))
}

/// Element id index of a rune. Perk ids are small positive numbers; a
/// negative id from bad data maps to 0, which only risks a duplicate id.
fn rune_index(perk_id: i64) -> usize {
    usize::try_from(perk_id).unwrap_or(0)
}

/// How a rune option is drawn.
#[derive(Clone, Copy)]
enum RuneLook {
    /// A keystone: the bare icon.
    Keystone,
    /// A minor rune or stat shard: a dark circle with the icon at 80% and
    /// a 2px ring, in this color when chosen or hovered.
    Circle(Rgba),
}

/// How much of its color a rune that was not picked keeps.
const UNPICKED_COLOR: f32 = 0.25;

/// `color` with its saturation cut to [`UNPICKED_COLOR`]: the ring of a
/// rune that was not picked.
fn unpicked_ring(color: Rgba) -> Rgba {
    let gray = 0.299 * color.r + 0.587 * color.g + 0.114 * color.b;
    let gray = Rgba {
        r: gray,
        g: gray,
        b: gray,
        a: 1.,
    };
    theme::alpha(theme::mix(gray, color, UNPICKED_COLOR), 0.76)
}

/// How long a rune takes to change between its normal and hovered look.
const RUNE_FADE: Duration = Duration::from_millis(150);

/// A rune option `size` across. One that was not picked is nearly gray and
/// dimmed. Under the pointer every option grows by 10%, and one that was
/// not picked gets its color, full opacity and its ring, fading over
/// [`RUNE_FADE`] like blitz.gg (UI_REFERENCE.md, "Rune hover, tooltip and
/// keystone badge").
fn rune_option(
    id: ElementId,
    path: Option<PathBuf>,
    chosen: bool,
    look: RuneLook,
    size: Pixels,
    tooltip: impl Fn(&mut Window, &mut App) -> AnyView + 'static,
) -> AnyElement {
    let fade = rune_fade(&id);
    let tooltip = Rc::new(tooltip);
    // The option with `amount` of the hover look, 0 to 1.
    let build = move |amount: f32| {
        let dim = match look {
            _ if chosen => 1.,
            RuneLook::Keystone => 0.45,
            RuneLook::Circle(_) => 0.5,
        };
        let tooltip = tooltip.clone();
        let hover_id = id.clone();
        let option = div()
            .id(id.clone())
            .flex_none()
            // Grows in place: the negative margin keeps the neighbors
            // still (gpui has no transforms).
            .size(size * (1. + 0.1 * amount))
            .m(-size * (0.05 * amount))
            .opacity(dim + (1. - dim) * amount)
            // An empty hover style makes gpui redraw the view when the
            // pointer enters or leaves, which starts the fade.
            .hover(|s| s)
            .on_hover(move |hovered, _, _| note_rune_hover(&hover_id, *hovered))
            .tooltip(move |window, cx| tooltip(window, cx));
        match look {
            RuneLook::Keystone => option.child(rune_art(path.clone(), !chosen, 1., amount)),
            RuneLook::Circle(ring) => {
                let border = if chosen {
                    ring
                } else {
                    theme::mix(unpicked_ring(ring), ring, amount)
                };
                option
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .bg(theme::SHADE10)
                    .border_2()
                    .border_color(border)
                    .child(rune_art(path.clone(), !chosen, 0.8, amount))
            }
        }
    };
    let animation = || Animation::new(RUNE_FADE).with_easing(|t: f32| 1. - (1. - t) * (1. - t));
    match fade {
        RuneFade::Still => build(0.).into_any_element(),
        RuneFade::In(n) => build(0.)
            .with_animation(("rune-fade", n), animation(), move |_, t| build(t))
            .into_any_element(),
        RuneFade::Out(n) => build(1.)
            .with_animation(("rune-fade", n), animation(), move |_, t| build(1. - t))
            .into_any_element(),
    }
}

/// The last rune the pointer entered and the last one it left, each with a
/// number that changes on every enter and leave, so a new fade starts a
/// new animation. `rune_option` writes it from its hover listener and
/// reads it while rendering; only the UI thread touches it.
#[derive(Default)]
struct RuneHover {
    entered: Option<(ElementId, usize)>,
    left: Option<(ElementId, usize)>,
    count: usize,
}

thread_local! {
    static RUNE_HOVER: RefCell<RuneHover> = RefCell::default();
}

/// Where a rune option is in its hover fade.
enum RuneFade {
    /// Not hovered and not fading out.
    Still,
    /// Hovered: fading in, or done (the animation then stays at its end).
    In(usize),
    /// Left last: fading out, or done.
    Out(usize),
}

fn note_rune_hover(id: &ElementId, hovered: bool) {
    RUNE_HOVER.with(|h| {
        let mut h = h.borrow_mut();
        h.count += 1;
        let n = h.count;
        if hovered {
            h.entered = Some((id.clone(), n));
        } else {
            if h.entered.as_ref().is_some_and(|(e, _)| e == id) {
                h.entered = None;
            }
            h.left = Some((id.clone(), n));
        }
    });
}

fn rune_fade(id: &ElementId) -> RuneFade {
    RUNE_HOVER.with(|h| {
        let h = h.borrow();
        match (&h.entered, &h.left) {
            (Some((e, n)), _) if e == id => RuneFade::In(*n),
            (_, Some((l, n))) if l == id => RuneFade::Out(*n),
            _ => RuneFade::Still,
        }
    })
}

/// A rune icon `fraction` of its parent's size. `gray` draws a rune that
/// was not picked without color, under the colored icon at a quarter of
/// its opacity, which `amount` (the hover fade) raises to all of it. gpui
/// draws images in full color or fully gray, nothing in between.
fn rune_art(path: Option<PathBuf>, gray: bool, fraction: f32, amount: f32) -> Div {
    let icon = |path: PathBuf, gray: bool| {
        sized_img(path)
            .size_full()
            .rounded_full()
            .grayscale(gray)
            .with_fallback(|| {
                div()
                    .size_full()
                    .rounded_full()
                    .bg(theme::SHADE6)
                    .into_any_element()
            })
    };
    let art = div().relative().flex_none().size(relative(fraction));
    match path {
        None => art.rounded_full().bg(theme::SHADE6),
        Some(path) if gray => art.child(icon(path.clone(), true)).child(
            div()
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .opacity(UNPICKED_COLOR + (1. - UNPICKED_COLOR) * amount)
                .child(icon(path, false)),
        ),
        Some(path) => art.child(icon(path, false)),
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

/// The summoner spell pair: a 36px row with both 28px icons and their
/// names.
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
        .gap(px(2.))
        .h(theme::CONTROL_HEIGHT)
        .px(px(4.))
        .bg(theme::SHADE5)
        .rounded(px(10.))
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
                .pl(px(6.))
                .text_size(theme::CAPTION)
                .text_color(theme::TEXT_SECONDARY)
                .child(names.join(" + ")),
        )
}

/// Item groups: Starting Items, Build Order, Completed Items and
/// Situational Items. Each is a label and a wrap of 32px icons. Empty
/// groups are left out.
///
/// With `item_orders` (Blitz.gg builds), Build Order is the full buy order
/// of the website: the components bought for each core item, then the
/// item (see [`build_order`]), and Completed Items are the core items,
/// boots and late items. Without it, Build Order is the core items and
/// boots and Completed Items the late items.
pub fn item_groups(
    id_prefix: &str,
    build: &Build,
    late_items: &[i64],
    item_orders: Option<&HashMap<i64, Vec<i64>>>,
    state: &AppState,
) -> Div {
    let core: Vec<i64> = build
        .core_items
        .iter()
        .copied()
        .chain(build.boots.filter(|b| !build.core_items.contains(b)))
        .collect();
    let (order, completed) = match item_orders {
        Some(orders) => (
            build_order(&core, orders, state),
            core.iter().chain(late_items).copied().collect(),
        ),
        None => (core, late_items.to_vec()),
    };
    let groups: [(&str, &str, &[i64]); 4] = [
        ("start", "Starting Items", &build.starting_items),
        ("core", "Build Order", &order),
        ("late", "Completed Items", &completed),
        ("situational", "Situational Items", &build.situational_items),
    ];
    if groups.iter().all(|(_, _, ids)| ids.is_empty()) {
        return missing("This build has no items.");
    }
    div().flex().flex_col().gap(px(8.)).children(
        groups
            .into_iter()
            .filter(|(_, _, ids)| !ids.is_empty())
            .map(|(part, label, ids)| {
                item_group(&format!("{id_prefix}-{part}"), label, ids, state)
            }),
    )
}

/// Each of `items` after the components bought for it: the most played
/// order from `orders`, else the item's Data Dragon recipe.
pub fn build_order(items: &[i64], orders: &HashMap<i64, Vec<i64>>, state: &AppState) -> Vec<i64> {
    let data = state.static_data.as_deref();
    let mut order = Vec::new();
    for &item in items {
        match orders.get(&item) {
            Some(parts) => order.extend(parts),
            None => {
                if let Some(recipe) = data.and_then(|d| d.item(item)) {
                    order.extend(&recipe.from);
                }
            }
        }
        order.push(item);
    }
    order
}

fn item_group(id_prefix: &str, label: &'static str, ids: &[i64], state: &AppState) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(theme::SPACE_1)
        .child(
            div()
                .text_size(theme::LABEL)
                .line_height(px(16.))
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

/// Icons of a champion's abilities: Q, W, E, R and the passive, in that
/// order. Each is `None` until its file is on disk.
pub type AbilityIcons = [Option<PathBuf>; 5];

/// Index of the passive in [`AbilityIcons`].
const PASSIVE: usize = 4;

/// The footer: the "Ability Max Order" block (three 36px keys joined by
/// chevrons) and, when the build has one, the level grid for levels 1 to
/// 18 16px to its right. The build cards center it under the runes and
/// items with `.justify_center()`, like the reference. The order's win
/// rate and games go under the title. With the champion's ability `icons`
/// they replace the letter keys: framed in the key color with the letter in
/// the corner for the max order, plain in the grid.
pub fn skill_order_with(
    build: &Build,
    sample: Option<(f64, u64)>,
    icons: Option<&AbilityIcons>,
) -> Div {
    let mut max = div().flex().items_center().gap(px(6.));
    for (i, &skill) in build.skill_max.iter().enumerate() {
        if i > 0 {
            max = max.child(icon(icons::CHEVRON_RIGHT, px(14.), theme::TEXT_HINT));
        }
        max = max.child(match icons {
            Some(paths) => max_key(skill, paths[skill_index(skill)].clone(), px(36.)),
            None => skill_key(skill, px(36.)).into_any_element(),
        });
    }
    let max = div()
        .flex()
        .flex_col()
        .flex_none()
        .gap(theme::SPACE_2)
        .child(
            title("Ability Max Order")
                .text_size(theme::TAB)
                .line_height(px(20.))
                .mb(px(-4.)),
        )
        .when_some(sample, |d, (win_rate, games)| {
            d.child(
                div()
                    .flex()
                    .items_center()
                    .gap(theme::SPACE_2)
                    .child(list_wr_chip(win_rate).h(px(19.)).px(px(5.)))
                    .child(count_label(games)),
            )
        })
        .child(max);
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap_x(theme::SPACE_4)
        .gap_y(px(40.))
        .child(max)
        .when(!build.skill_order.is_empty(), |d| {
            d.child(skill_grid(&build.skill_order, icons))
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

/// A max order key: the ability icon in a 2px frame of its key color
/// (dimmed) with the letter in a dark corner tab, like the reference.
fn max_key(skill: Skill, image: Option<PathBuf>, size: Pixels) -> AnyElement {
    let color = key_color(skill);
    let inner = size - px(4.);
    div()
        .relative()
        .flex_none()
        .size(size)
        .p(px(2.))
        .rounded(px(8.))
        .bg(theme::mix(theme::SHADE10, color, 0.6))
        .child(
            div()
                .size(inner)
                .rounded(px(6.))
                .overflow_hidden()
                .child(item_icon(image, inner)),
        )
        .child(
            div()
                .absolute()
                .bottom(px(-1.))
                .right(px(-1.))
                .w(px(16.))
                .h(px(16.))
                .flex()
                .items_center()
                .justify_center()
                .rounded_tl(px(6.))
                .rounded_br(px(8.))
                .bg(theme::SHADE9)
                .text_size(theme::META)
                .font_weight(theme::BOLD)
                .text_color(color)
                .child(skill.as_char().to_string()),
        )
        .into_any_element()
}

/// The level grid alone: a header row with the passive and levels 1 to 18,
/// then rows Q, W, E and R; one 18x18 cell per level with a 4px gap, and
/// the taken ability's cell shows its letter in the key color. Each row
/// starts with the champion's ability icon, or a letter key without
/// `icons`.
pub fn skill_grid(order: &[Skill], icons: Option<&AbilityIcons>) -> Div {
    let levels = order.len().min(18);
    let lead = |image: Option<PathBuf>| {
        div()
            .size(CELL_H)
            .flex_none()
            .rounded(px(3.))
            .overflow_hidden()
            .child(item_icon(image, CELL_H))
    };
    let cell = |content: Option<(char, Rgba)>| {
        let base = div()
            .w(CELL_W)
            .h(CELL_H)
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(3.))
            .bg(theme::SHADE9)
            .text_size(theme::META)
            .font_weight(theme::BOLD);
        match content {
            Some((letter, color)) => base.text_color(color).child(letter.to_string()),
            None => base,
        }
    };
    let header = div()
        .flex()
        .items_center()
        .gap(CELL_GAP)
        .child(match icons {
            Some(paths) => lead(paths[PASSIVE].clone()),
            None => div().w(CELL_W).flex_none(),
        })
        .children((1..=levels).map(|level| {
            div()
                .w(CELL_W)
                .flex_none()
                .text_center()
                .text_size(theme::META)
                .font_weight(theme::SEMIBOLD)
                .text_color(theme::GRID_LEVEL)
                .child(level.to_string())
        }));
    div()
        .flex()
        .flex_col()
        .flex_none()
        .gap(CELL_GAP)
        .child(header)
        .children([Skill::Q, Skill::W, Skill::E, Skill::R].map(|skill| {
            div()
                .flex()
                .gap(CELL_GAP)
                .child(match icons {
                    Some(paths) => lead(paths[skill_index(skill)].clone()),
                    None => skill_key(skill, CELL_H).w(CELL_W),
                })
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
            stat: None,
            body: body.clone(),
        })
        .into()
    }
}

/// A rune's tooltip: the icon and name, the description, and a box with
/// the rune's win rate, games and pick rate in the build. `stats` is `None`
/// without build statistics, and otherwise holds the rune's sample (`None`
/// when the build has no games with it) and the build's total games.
pub fn rune_tooltip(
    title: impl Into<SharedString>,
    icon: Option<PathBuf>,
    stats: Option<(Option<Sample>, u64)>,
    body: impl Into<SharedString>,
) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    let title = title.into();
    let body = body.into();
    let stats = stats.map(|(sample, total)| {
        sample
            .filter(|s| s.games > 0)
            .map(|s| RuneNumbers::new(s, total))
    });
    move |_, cx| {
        cx.new(|_| RuneTooltip {
            title: title.clone(),
            icon: icon.clone(),
            stats: stats.clone(),
            body: body.clone(),
        })
        .into()
    }
}

/// The numbers in a rune tooltip's box, formatted.
#[derive(Clone)]
struct RuneNumbers {
    win_rate: SharedString,
    games: SharedString,
    /// `None` when the build's total is unknown.
    pick_rate: Option<SharedString>,
}

impl RuneNumbers {
    fn new(sample: Sample, total: u64) -> Self {
        let pick_rate = (total > 0).then(|| {
            let rate = (sample.games as f64 / total as f64).min(1.0) * 100.;
            // Rare runes need two decimals to show anything but 0.0%.
            let text = if rate < 1.0 {
                format!("{rate:.2}%")
            } else {
                format!("{rate:.1}%")
            };
            SharedString::from(text)
        });
        RuneNumbers {
            win_rate: format!("{:.1}%", sample.win_rate() * 100.).into(),
            games: format_count(sample.games).into(),
            pick_rate,
        }
    }
}

struct RuneTooltip {
    title: SharedString,
    icon: Option<PathBuf>,
    /// `None`: no statistics; `Some(None)`: no games with this rune.
    stats: Option<Option<RuneNumbers>>,
    body: SharedString,
}

impl Render for RuneTooltip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let number = |label: &'static str, value: SharedString| {
            div()
                .flex()
                .gap(px(4.))
                .child(div().text_color(theme::TEXT_SECONDARY).child(label))
                .child(
                    div()
                        .font_weight(theme::SEMIBOLD)
                        .text_color(theme::TEXT)
                        .child(value),
                )
        };
        div()
            .font_family(theme::FONT_FAMILY)
            .w(px(340.))
            .flex()
            .flex_col()
            .gap(theme::SPACE_2)
            .p(theme::SPACE_3)
            .bg(theme::SHADE6)
            .border_1()
            .border_color(theme::SHADE5)
            .rounded(theme::RADIUS_SMALL)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(theme::SPACE_2)
                    .child(rune_icon(self.icon.clone(), px(32.)))
                    .child(
                        div()
                            .text_size(theme::BODY)
                            .font_weight(theme::SEMIBOLD)
                            .text_color(theme::TEXT)
                            .child(self.title.clone()),
                    ),
            )
            .when(!self.body.is_empty(), |d| {
                d.child(
                    div()
                        .text_size(theme::BODY)
                        .text_color(theme::TEXT_SECONDARY)
                        .child(self.body.clone()),
                )
            })
            .when_some(self.stats.clone(), |d, stats| {
                let row = div()
                    .flex()
                    .flex_wrap()
                    .gap(theme::SPACE_4)
                    .px(theme::SPACE_3)
                    .py(theme::SPACE_2)
                    .bg(theme::SHADE8)
                    .rounded(theme::RADIUS_SMALL)
                    .text_size(theme::BODY);
                d.child(match stats {
                    Some(n) => row
                        .child(number("WR:", n.win_rate))
                        .child(number("Games:", n.games))
                        .when_some(n.pick_rate, |r, pr| r.child(number("PR:", pr))),
                    None => row
                        .text_color(theme::TEXT_HINT)
                        .child("No games in this build"),
                })
            })
    }
}

/// A rune's tooltip text: the long description (it has the cooldown) or
/// the short one, without markup or blank lines.
fn rune_text(long: &str, short: &str) -> String {
    let text = strip_html(if long.trim().is_empty() { short } else { long });
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

struct RichTooltip {
    title: SharedString,
    /// An optional colored line under the title.
    stat: Option<(SharedString, Rgba)>,
    body: SharedString,
}

/// Width of a rich tooltip whose text needs more than one line.
const RICH_TOOLTIP_WIDTH: Pixels = px(300.);
/// Characters of caption text that fit on one line of a rich tooltip.
const RICH_TOOLTIP_LINE_CHARS: usize = 44;

/// True when `title` or `body` has a line too long for one tooltip line.
///
/// gpui lays tooltips out at their min-content size, where text does not
/// wrap. A `max_w` box then clips the background but not the text, so long
/// text ran past it. A tooltip with long text gets a fixed width instead,
/// which makes the text wrap; short ones keep fitting their text.
fn rich_tooltip_wraps(title: &str, body: &str) -> bool {
    title
        .lines()
        .chain(body.lines())
        .any(|line| line.chars().count() > RICH_TOOLTIP_LINE_CHARS)
}

impl Render for RichTooltip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .font_family(theme::FONT_FAMILY)
            .when(rich_tooltip_wraps(&self.title, &self.body), |d| {
                d.w(RICH_TOOLTIP_WIDTH)
            })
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
            .when_some(self.stat.clone(), |d, (text, color)| {
                d.child(
                    div()
                        .text_size(theme::CAPTION)
                        .font_weight(theme::SEMIBOLD)
                        .text_color(color)
                        .child(text),
                )
            })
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
    fn rune_columns_fit_side_by_side() {
        let minor_row = RUNE_SIZE * 3. + RUNE_ROW_GAP * 2.;
        assert_eq!(RUNE_PAGE_WIDTH, PRIMARY_WIDTH + TREE_GAP + minor_row);
        // Champion select and the champion page, from the smallest window
        // to a large one.
        for gap in [theme::SPACE_6, theme::SPACE_4] {
            for viewport in 960..2000 {
                let width = runes_width(px(viewport as f32), gap);
                let scale = rune_scale(width);
                assert!(RUNE_PAGE_WIDTH * scale < width - px(1.), "{viewport}");
                assert!(scale > 0.6, "{viewport}");
            }
            assert_eq!(rune_scale(runes_width(px(1088.), gap)), 1.);
        }
    }

    #[test]
    fn long_tooltip_text_wraps() {
        assert!(!rich_tooltip_wraps(
            "Flash",
            "Teleports you a short distance."
        ));
        assert!(rich_tooltip_wraps(
            "Electrocute",
            "Hitting a champion with 3 separate attacks or abilities deals bonus damage."
        ));
        assert!(!rich_tooltip_wraps("Short", "one line\nanother short line"));
    }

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
