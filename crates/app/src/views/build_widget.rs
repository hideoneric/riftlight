//! The build card shared by the Champion Select and Champions pages.
//!
//! [`build_card`] draws a [`Build`]: the rune page, summoner spells, item
//! groups and skill order (docs/UI_REFERENCE.md, "Build card"). It returns a
//! plain `Div` without a card frame, so the caller wraps it in
//! `components::card()` and adds its own header (games, import toggles).
//! The parts are public too ([`rune_page`], [`summoner_spells`],
//! [`item_groups`], [`skill_order`]) for pages that lay them out
//! differently.
//!
//! Element ids are built from `id_prefix`, which must be unique on the page
//! (for example `"champions-build"` or `"champ-select-build"`).
//!
//! Text helpers used by both pages also live here: [`strip_html`] for Data
//! Dragon descriptions, [`format_count`] and [`format_percent`].

use std::path::PathBuf;

use gpui::{
    AnyElement, AnyView, App, AppContext, Context, Div, ElementId, Hsla, IntoElement,
    ParentElement, Pixels, Render, Rgba, SharedString, Stateful, Styled, Window, div, prelude::*,
    px, transparent_black,
};
use rl_engine::ddragon::{RuneTree, STAT_SHARD_ROWS};
use rl_engine::stats::{Build, RunePage, Skill};

use crate::assets::icons;
use crate::components::{icon, item_icon, rune_icon};
use crate::state::AppState;
use crate::theme;

/// Icon size of keystones.
const KEYSTONE_SIZE: Pixels = px(40.);
/// Icon size of minor runes.
const RUNE_SIZE: Pixels = px(30.);
/// Icon size of stat shards.
const SHARD_SIZE: Pixels = px(22.);
/// Icon size of items and summoner spells.
const ITEM_SIZE: Pixels = px(32.);

/// The full build: runes on the left, spells and items on the right, skill
/// order underneath.
pub fn build_card(id_prefix: &str, build: &Build, state: &AppState) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(theme::SPACE_6)
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap(theme::SPACE_6)
                .child(block("Runes").flex_1().min_w(px(320.)).child(rune_page(
                    id_prefix,
                    &build.runes,
                    state,
                )))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_none()
                        .w(px(260.))
                        .gap(theme::SPACE_4)
                        .child(block("Summoner spells").child(summoner_spells(
                            id_prefix,
                            build.spells,
                            state,
                        )))
                        .child(block("Items").child(item_groups(id_prefix, build, state))),
                ),
        )
        .child(block("Skill order").child(skill_order(build)))
}

/// A titled block inside the build card.
fn block(title: &'static str) -> Div {
    div().flex().flex_col().gap(theme::SPACE_3).child(
        div()
            .text_size(theme::BODY)
            .font_weight(theme::SEMIBOLD)
            .text_color(theme::TEXT)
            .child(title),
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

/// The rune page: both trees with every option, the chosen runes lit and
/// ringed in the tree color, the others dimmed; then the three stat shard
/// rows. Falls back to a plain row of the nine icons when static data or a
/// tree is missing.
pub fn rune_page(id_prefix: &str, page: &RunePage, state: &AppState) -> Div {
    if page.perks.iter().all(|&perk| perk == 0) {
        return missing("This build has no rune page.");
    }
    let trees = state.static_data.as_deref().and_then(|data| {
        Some((
            data.rune_tree(page.primary_style)?,
            data.rune_tree(page.sub_style)?,
        ))
    });
    let Some((primary, secondary)) = trees else {
        return flat_runes(id_prefix, page, state);
    };
    div()
        .flex()
        .flex_wrap()
        .justify_center()
        .gap(px(40.))
        .child(tree_column(
            id_prefix,
            primary,
            0..4,
            &page.perks[0..4],
            state,
        ))
        .child(
            tree_column(id_prefix, secondary, 1..4, &page.perks[4..6], state).child(shard_rows(
                id_prefix,
                &page.perks[6..9],
                state,
            )),
        )
}

/// One tree: header (icon and name in the tree color), then its rune rows
/// in `slots` (0 is the keystone row).
fn tree_column(
    id_prefix: &str,
    tree: &RuneTree,
    slots: std::ops::Range<usize>,
    chosen: &[i64],
    state: &AppState,
) -> Div {
    let color = theme::rune_tree_color(tree.id);
    div()
        .flex()
        .flex_col()
        .items_center()
        .gap(theme::SPACE_2)
        .child(
            div()
                .flex()
                .items_center()
                .gap(theme::SPACE_2)
                .pb(theme::SPACE_1)
                .child(rune_icon(state.rune_image(tree.id), px(20.)))
                .child(
                    div()
                        .text_size(theme::META)
                        .font_weight(theme::SEMIBOLD)
                        .text_color(color)
                        .child(tree.name.clone()),
                ),
        )
        .children(
            tree.slots
                .iter()
                .enumerate()
                .filter(|(i, _)| slots.contains(i))
                .map(|(i, slot)| {
                    let size = if i == 0 { KEYSTONE_SIZE } else { RUNE_SIZE };
                    div().flex().justify_center().gap(theme::SPACE_2).children(
                        slot.runes.iter().map(|rune| {
                            rune_choice(
                                element_id(id_prefix, "rune", rune_index(rune.id)),
                                state.rune_image(rune.id),
                                chosen.contains(&rune.id),
                                color,
                                size,
                            )
                            .tooltip(rich_tooltip(
                                rune.name.clone(),
                                strip_html(&rune.short_desc),
                            ))
                        }),
                    )
                }),
        )
}

/// The three stat shard rows; `chosen` holds the offense, flex and defense
/// picks in that order.
fn shard_rows(id_prefix: &str, chosen: &[i64], state: &AppState) -> Div {
    let data = state.static_data.as_deref();
    div()
        .flex()
        .flex_col()
        .items_center()
        .gap(theme::SPACE_1)
        .pt(theme::SPACE_2)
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

/// A rune option: ringed when chosen, dimmed otherwise.
fn rune_choice(
    id: ElementId,
    path: Option<PathBuf>,
    chosen: bool,
    ring: Rgba,
    size: Pixels,
) -> Stateful<Div> {
    let ring: Hsla = if chosen {
        ring.into()
    } else {
        transparent_black()
    };
    div()
        .id(id)
        .flex_none()
        .p(px(2.))
        .rounded_full()
        .border_2()
        .border_color(ring)
        .when(!chosen, |d| d.opacity(0.3))
        .child(rune_icon(path, size))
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

/// The two summoner spells with their names.
pub fn summoner_spells(id_prefix: &str, spells: [i64; 2], state: &AppState) -> Div {
    if spells.iter().all(|&key| key <= 0) {
        return missing("This build has no summoner spells.");
    }
    let data = state.static_data.as_deref();
    div().flex().flex_col().gap(theme::SPACE_2).children(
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
                    .flex()
                    .items_center()
                    .gap(theme::SPACE_2)
                    .p(theme::SPACE_1)
                    .bg(theme::RAISED)
                    .rounded(theme::RADIUS_SMALL)
                    .child(item_icon(state.spell_image(key), px(28.)))
                    .child(
                        div()
                            .text_size(theme::META)
                            .text_color(theme::TEXT)
                            .child(name.clone()),
                    )
                    .tooltip(rich_tooltip(name, desc))
            }),
    )
}

/// Item groups: starting items, core build (with arrows), boots and
/// situational items. Empty groups are left out.
pub fn item_groups(id_prefix: &str, build: &Build, state: &AppState) -> Div {
    let boots: Vec<i64> = build.boots.into_iter().collect();
    let groups: [(&str, &str, &[i64], bool); 4] = [
        ("start", "Starting items", &build.starting_items, false),
        ("core", "Core build", &build.core_items, true),
        ("boots", "Boots", &boots, false),
        (
            "situational",
            "Situational",
            &build.situational_items,
            false,
        ),
    ];
    if groups.iter().all(|(_, _, ids, _)| ids.is_empty()) {
        return missing("This build has no items.");
    }
    div().flex().flex_col().gap(theme::SPACE_3).children(
        groups
            .into_iter()
            .filter(|(_, _, ids, _)| !ids.is_empty())
            .map(|(part, label, ids, arrows)| {
                item_group(&format!("{id_prefix}-{part}"), label, ids, arrows, state)
            }),
    )
}

fn item_group(
    id_prefix: &str,
    label: &'static str,
    ids: &[i64],
    arrows: bool,
    state: &AppState,
) -> Div {
    let mut cells: Vec<AnyElement> = Vec::with_capacity(ids.len() * 2);
    for (i, &item) in ids.iter().enumerate() {
        if arrows && i > 0 {
            cells.push(icon(icons::CHEVRON_RIGHT, px(12.), theme::TEXT_HINT).into_any_element());
        }
        cells.push(item_with_tooltip(
            element_id(id_prefix, "item", i),
            item,
            state,
        ));
    }
    div()
        .flex()
        .flex_col()
        .gap(theme::SPACE_1)
        .child(
            div()
                .text_size(theme::CAPTION)
                .text_color(theme::TEXT_SECONDARY)
                .child(label),
        )
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(3.))
                .children(cells),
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

/// Max order (three keys joined by chevrons) and, when the build has one,
/// the level-by-level grid for levels 1 to 18.
pub fn skill_order(build: &Build) -> Div {
    let mut max = div().flex().items_center().gap(theme::SPACE_1);
    for (i, &skill) in build.skill_max.iter().enumerate() {
        if i > 0 {
            max = max.child(icon(icons::CHEVRON_RIGHT, px(14.), theme::TEXT_HINT));
        }
        max = max.child(skill_key(skill, px(36.)));
    }
    let max = div()
        .flex()
        .flex_col()
        .gap(theme::SPACE_2)
        .child(
            div()
                .text_size(theme::CAPTION)
                .text_color(theme::TEXT_SECONDARY)
                .child("Max order"),
        )
        .child(max);
    div()
        .flex()
        .flex_wrap()
        .items_start()
        .gap(theme::SPACE_6)
        .child(max)
        .when(!build.skill_order.is_empty(), |d| {
            d.child(skill_grid(&build.skill_order))
        })
}

/// Rows Q, W, E, R; one column per level; the taken ability's cell shows
/// its letter.
fn skill_grid(order: &[Skill]) -> Div {
    let levels = order.len().min(18);
    let cell = |content: Option<(char, Rgba)>| {
        let base = div()
            .w(px(20.))
            .h(px(18.))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(3.))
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
        .child(div().w(px(20.)).flex_none())
        .children((1..=levels).map(|level| {
            div()
                .w(px(20.))
                .flex_none()
                .text_center()
                .text_size(theme::CAPTION)
                .text_color(theme::TEXT_SECONDARY)
                .child(level.to_string())
        }));
    div().flex().flex_col().gap(px(2.)).child(header).children(
        [Skill::Q, Skill::W, Skill::E, Skill::R].map(|skill| {
            div()
                .flex()
                .gap(px(2.))
                .child(skill_key(skill, px(20.)))
                .children(order[..levels].iter().map(|&taken| {
                    cell((taken == skill).then(|| (skill.as_char(), key_color(skill))))
                }))
        }),
    )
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

/// `12345` as `"12,345"`.
pub fn format_count(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// A 0..=1 ratio as `"52.3%"`.
pub fn format_percent(ratio: f64) -> String {
    format!("{:.1}%", ratio * 100.0)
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

    #[test]
    fn format_count_groups_thousands() {
        assert_eq!(format_count(0), "0");
        assert_eq!(format_count(999), "999");
        assert_eq!(format_count(1000), "1,000");
        assert_eq!(format_count(1_234_567), "1,234,567");
    }

    #[test]
    fn format_percent_rounds_to_one_decimal() {
        assert_eq!(format_percent(0.5234), "52.3%");
        assert_eq!(format_percent(0.0), "0.0%");
    }
}
