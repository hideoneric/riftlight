//! Arena: favorite picks, champion lists, teammate synergies and best 3v3
//! teams on the Suggestions tab, and the augment-free Arena build
//! (prismatic, common and starting items, skill order) on the Builds tab.
//!
//! The engine fills [`ArenaData`] from Blitz.gg (`rl_engine::arena`) when
//! Blitz.gg is the build source. These are general tiers and placements,
//! not the augments or items the game will offer.

use gpui::{AnyElement, Context, Div, IntoElement, MouseButton, div, prelude::*, px};
use rl_engine::champ_select::{ArenaChampion, ArenaData, ArenaItem};
use rl_engine::settings::BuildSource;
use rl_engine::stats::{Build, Skill};
use rl_engine::{ChampSelectView, Command};

use super::{ChampSelectPage, Hover, name_of, tier_shield};
use crate::components::{champion_icon, empty_state, item_icon, skeleton, tabular, truncate_chars};
use crate::state::AppState;
use crate::theme;
use crate::views::build_widget::skill_order;

/// Favorite slots in the Arena row.
const FAVORITES: usize = 12;
/// Height of an Arena list row.
const ROW_HEIGHT: gpui::Pixels = px(46.);

const NEEDS_BLITZ: &str = "Arena statistics come from Blitz.gg. Choose Blitz.gg as the build \
                           source in Settings to see them.";
const NO_LIST: &str = "Blitz.gg has no Arena statistics right now.";

/// Hint text in a list column.
fn hint(text: impl Into<gpui::SharedString>) -> Div {
    div()
        .text_size(theme::META)
        .text_color(theme::TEXT_HINT)
        .child(text.into())
}

/// Skeleton rows at the size of [`champion_list`] rows.
fn rows_skeleton(rows: usize) -> Div {
    div().flex().flex_col().children((0..rows).map(|_| {
        div()
            .flex()
            .items_center()
            .gap(theme::SPACE_2)
            .h(ROW_HEIGHT)
            .child(skeleton(px(36.), px(36.)))
            .child(skeleton(px(120.), px(14.)))
    }))
}

/// What a tab shows without [`ArenaData`]: the source hint when Blitz.gg is
/// not the build source, else a loading skeleton.
fn no_data(state: &AppState, rows: usize) -> Div {
    if state.settings.build_source == BuildSource::Blitz {
        rows_skeleton(rows)
    } else {
        empty_state(NEEDS_BLITZ)
    }
}

fn section_title(text: &'static str) -> Div {
    div()
        .text_size(theme::SECTION)
        .font_weight(theme::SEMIBOLD)
        .text_color(theme::TEXT)
        .child(text)
}

/// A section title with a divider line to its right.
fn ruled_title(text: &'static str) -> Div {
    div()
        .flex()
        .items_center()
        .gap(theme::SPACE_3)
        .child(section_title(text))
        .child(div().flex_1().h(px(1.)).bg(theme::SHADE5))
}

/// "1st. Place 16%" over "Avg. Place 3.3".
fn place_stats(first_rate: f64, avg_place: f64) -> Div {
    let line = |label: &'static str, value: String, color| {
        div()
            .flex()
            .justify_end()
            .gap(theme::SPACE_1)
            .child(div().text_color(theme::TEXT_SECONDARY).child(label))
            .child(
                tabular(div())
                    .w(px(36.))
                    .flex()
                    .justify_end()
                    .font_weight(theme::SEMIBOLD)
                    .text_color(color)
                    .child(value),
            )
    };
    div()
        .flex()
        .flex_col()
        .flex_none()
        .text_size(theme::LABEL)
        .line_height(px(18.))
        .child(line(
            "1st. Place",
            format!("{:.0}%", first_rate * 100.),
            if first_rate >= 0.125 {
                theme::WIN
            } else {
                theme::LOSS
            },
        ))
        .child(line("Avg. Place", format!("{avg_place:.1}"), theme::WIN))
}

/// The Suggestions tab in Arena.
pub(super) fn suggestions(
    page: &ChampSelectPage,
    view: &ChampSelectView,
    cx: &Context<ChampSelectPage>,
) -> Div {
    let state = page.state.read(cx);
    let favorites = favorites(page, state);
    let Some(data) = &view.arena else {
        return div()
            .flex()
            .flex_col()
            .gap(theme::SPACE_4)
            .child(favorites)
            .child(no_data(state, 6));
    };
    let list = |i: usize, champions: &[ArenaChampion]| {
        if champions.is_empty() {
            hint(NO_LIST)
        } else {
            champion_list(page, state, i, champions, cx)
        }
    };
    let synergies = match data.teammate {
        None => hint("Shows once your teammate picks."),
        Some(_) if data.synergies_loading => rows_skeleton(4),
        Some(mate) if data.synergies.is_empty() => hint(format!(
            "Blitz.gg has no duo statistics for {}.",
            name_of(state, mate)
        )),
        Some(_) => champion_list(page, state, 2, &data.synergies, cx),
    };
    div()
        .flex()
        .flex_col()
        .gap(theme::SPACE_4)
        .child(favorites)
        .child(
            div()
                .flex()
                .gap(theme::SPACE_6)
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .gap(theme::SPACE_2)
                        .child(section_title("Crowd Favorites"))
                        .child(list(0, &data.crowd_favorites))
                        .child(section_title("Best Arena Champions").mt(theme::SPACE_2))
                        .child(list(1, &data.best_champions)),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .gap(theme::SPACE_2)
                        .child(section_title("Best Synergies with Teammate"))
                        .child(synergies),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .gap(theme::SPACE_2)
                        .child(section_title("Best Arena 3v3"))
                        .child(if data.trios.is_empty() {
                            hint(NO_LIST)
                        } else {
                            trios(state, data)
                        }),
                ),
        )
}

/// "Your Favorite Arena Picks (Click to Pick)". Right click forgets one.
fn favorites(page: &ChampSelectPage, state: &AppState) -> Div {
    let list = &state.settings.champ_select.favorite_arena;
    let slots = (0..FAVORITES).map(|i| match list.get(i) {
        Some(&id) => {
            let commands = state.commands.clone();
            let one_click = page.one_click;
            let entity = page.state.clone();
            div()
                .id(("cs-arena-favorite", i))
                .cursor_pointer()
                .on_click(move |_, _, _| {
                    commands.send(Command::ChampSelectAction {
                        champion_id: id,
                        complete: one_click,
                    })
                })
                .on_mouse_down(MouseButton::Right, move |_, _, cx| {
                    entity.update(cx, |s, cx| {
                        s.update_settings(
                            |st| st.champ_select.favorite_arena.retain(|&c| c != id),
                            cx,
                        )
                    })
                })
                .child(champion_icon(
                    state.champion_image(id),
                    &name_of(state, id),
                    px(40.),
                ))
                .into_any_element()
        }
        None => div()
            .size(px(40.))
            .rounded(theme::RADIUS_SMALL)
            .bg(theme::SHADE7)
            .into_any_element(),
    });
    div()
        .flex()
        .flex_col()
        .gap(theme::SPACE_2)
        .child(
            div()
                .text_size(theme::BODY)
                .font_weight(theme::SEMIBOLD)
                .text_color(theme::TEXT_SECONDARY)
                .child("Your Favorite Arena Picks (Click to Pick)"),
        )
        .child(div().flex().gap(theme::SPACE_1).children(slots))
}

/// A list of Arena champions with tier, games and placement.
fn champion_list(
    page: &ChampSelectPage,
    state: &AppState,
    list: usize,
    champions: &[ArenaChampion],
    cx: &Context<ChampSelectPage>,
) -> Div {
    div()
        .flex()
        .flex_col()
        .children(champions.iter().take(8).enumerate().map(|(i, c)| {
            let id = c.champion_id;
            let name = name_of(state, id);
            let target = Hover::ArenaRow(list, id);
            let commands = state.commands.clone();
            let one_click = page.one_click;
            let row = div()
                .id(("cs-arena-row", list * 100 + i))
                .flex()
                .items_center()
                .gap(theme::SPACE_2)
                .h(ROW_HEIGHT)
                .cursor_pointer()
                .on_hover(
                    cx.listener(move |page, on: &bool, _, cx| page.set_hover(target, *on, cx)),
                )
                .on_click(move |_, _, _| {
                    commands.send(Command::ChampSelectAction {
                        champion_id: id,
                        complete: one_click,
                    })
                })
                .child(champion_icon(state.champion_image(id), &name, px(36.)))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w(px(0.))
                        .child(
                            div()
                                .text_size(theme::LABEL)
                                .font_weight(theme::SEMIBOLD)
                                .text_color(theme::TEXT)
                                .child(truncate_chars(&name, 14)),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(4.))
                                .child(tier_shield(c.tier, px(14.)))
                                .child(
                                    tabular(div())
                                        .text_size(theme::CAPTION)
                                        .font_weight(theme::SEMIBOLD)
                                        .text_color(theme::TEXT_LABEL)
                                        .child(format!(
                                            "{} GAMES",
                                            crate::format::format_count(c.games)
                                        )),
                                ),
                        ),
                )
                .child(place_stats(c.first_rate, c.avg_place));
            let hovered = page.hover == Some(target);
            let other_hovered = !hovered && matches!(page.hover, Some(Hover::ArenaRow(..)));
            div()
                .relative()
                .child(row.when(other_hovered, |d| d.opacity(0.35)))
                .when(hovered, |d| {
                    d.child(lock_in_bar(state, id, &name, page.one_click))
                })
        }))
}

/// The yellow "Click to Lock In X" bar under a hovered row. It paints over
/// the next row.
fn lock_in_bar(state: &AppState, id: i64, name: &str, one_click: bool) -> AnyElement {
    let verb = if one_click { "Lock In" } else { "Hover" };
    crate::components::page_popup(
        div()
            .absolute()
            .top(ROW_HEIGHT - px(2.))
            .left_0()
            .right_0()
            .h(px(26.))
            .flex()
            .items_center()
            .justify_center()
            .gap(px(6.))
            .rounded(theme::RADIUS_SMALL)
            .bg(theme::YELLOW)
            .text_size(theme::TAB)
            .font_weight(theme::SEMIBOLD)
            .text_color(theme::SHADE10)
            .child(champion_icon(state.champion_image(id), name, px(18.)))
            .child(format!("Click to {verb} {name}")),
    )
    .into_any_element()
}

/// The best three-champion teams.
fn trios(state: &AppState, data: &ArenaData) -> Div {
    div()
        .flex()
        .flex_col()
        .children(data.trios.iter().take(13).map(|t| {
            div()
                .flex()
                .items_center()
                .gap(px(3.))
                .h(ROW_HEIGHT)
                .children(
                    t.champions.iter().map(|&c| {
                        champion_icon(state.champion_image(c), &name_of(state, c), px(34.))
                    }),
                )
                .child(div().ml(theme::SPACE_2).child(tier_shield(t.tier, px(20.))))
                .child(div().flex_1())
                .child(place_stats(t.first_rate, t.avg_place))
        }))
}

/// The Builds tab in Arena.
pub(super) fn builds(
    page: &ChampSelectPage,
    view: &ChampSelectView,
    cx: &Context<ChampSelectPage>,
) -> Div {
    let state = page.state.read(cx);
    let Some(pick) = view.my_pick.as_ref().filter(|p| p.champion_id > 0) else {
        return div().child(empty_state("Hover or lock in a champion to see its build."));
    };
    let Some(data) = &view.arena else {
        return no_data(state, 3);
    };
    let Some(build) = &data.build else {
        if data.build_loading {
            return rows_skeleton(3);
        }
        return div().child(empty_state(format!(
            "Blitz.gg has no Arena build for {} right now.",
            name_of(state, pick.champion_id)
        )));
    };
    let mut skills = Build {
        skill_order: build.skill_order.clone(),
        ..Build::default()
    };
    skills.skill_max = skill_max(&build.skill_order);
    let grid = |title: &'static str, items: &[ArenaItem]| {
        div()
            .flex()
            .flex_col()
            .gap(theme::SPACE_3)
            .child(ruled_title(title))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_y(theme::SPACE_4)
                    .mx(px(-4.))
                    .children(items.iter().map(|item| item_cell(state, item))),
            )
    };
    div()
        .flex()
        .gap(theme::SPACE_6)
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .gap(theme::SPACE_4)
                .child(grid("Prismatics", &build.prismatics))
                .child(grid("Starting & Boots", &build.starting)),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .gap(theme::SPACE_4)
                .child(grid("Common Items", &build.common))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(theme::SPACE_2)
                        .child(skill_order(&skills)),
                ),
        )
}

/// An item with its tier shield and pick rate.
fn item_cell(state: &AppState, item: &ArenaItem) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .items_center()
        .w(px(73.))
        .child(
            div()
                .relative()
                .p(px(1.))
                .rounded(px(7.))
                .border_1()
                .border_color(theme::alpha(theme::tier_color(item.tier), 0.7))
                .child(item_icon(state.item_image(item.item_id), px(46.)))
                .child(
                    div()
                        .absolute()
                        .bottom(px(-8.))
                        .left(px(16.))
                        .child(tier_shield(item.tier, px(20.))),
                ),
        )
        .child(
            tabular(div())
                .mt(px(10.))
                .text_size(theme::LABEL)
                .font_weight(theme::SEMIBOLD)
                .text_color(theme::TEXT_SECONDARY)
                .child(format!("{:.1}%", item.pick_rate * 100.)),
        )
        .child(
            div()
                .text_size(theme::META)
                .font_weight(theme::SEMIBOLD)
                .text_color(theme::TEXT_HINT)
                .child("PR"),
        )
        .into_any_element()
}

/// Q, W and E in the order they reach five points.
fn skill_max(order: &[Skill]) -> [Skill; 3] {
    let mut counts = [0u8; 3];
    let mut maxed = Vec::new();
    for skill in order {
        let i = match skill {
            Skill::Q => 0,
            Skill::W => 1,
            Skill::E => 2,
            _ => continue,
        };
        counts[i] += 1;
        if counts[i] == 5 {
            maxed.push(*skill);
        }
    }
    for skill in [Skill::Q, Skill::W, Skill::E] {
        if !maxed.contains(&skill) {
            maxed.push(skill);
        }
    }
    [maxed[0], maxed[1], maxed[2]]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skill_max_follows_the_order() {
        use Skill::*;
        let order = [Q, W, E, Q, Q, R, Q, Q, E, E, R, E, E, W, W, R, W, W];
        assert_eq!(skill_max(&order), [Q, E, W]);
        assert_eq!(skill_max(&[]), [Q, W, E]);
    }
}
