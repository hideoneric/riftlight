//! The summary card of Arena and ARAM Mayhem games: mode, result and
//! length, one big number, five smaller ones, then augments and items,
//! over the champion's loading screen art.
//!
//! Augment names, descriptions and icons come from the augment list of the
//! mode (`ContentStore::augments`). Hovering the augments shows all of them
//! with their descriptions; demo state `augments` pins that card open.

use std::cell::Cell;
use std::path::PathBuf;
use std::rc::Rc;

use gpui::{
    AnyElement, Bounds, Context, Div, IntoElement, ObjectFit, Pixels, Render, Rgba, Stateful,
    Window, canvas, div, linear_color_stop, linear_gradient, prelude::*, px,
};
use rl_engine::content::{AugmentList, AugmentMode};
use rl_engine::profile::{MatchDetailView, MatchView};

use crate::assets::icons;
use crate::components::{icon, item_icon};
use crate::content::Slot;
use crate::format::format_count;
use crate::sized_image::sized_img;
use crate::state::AppState;
use crate::theme;
use crate::views::content_ui::markup_text;
use crate::views::match_detail::{rank_labels, result_color, result_title};
use crate::views::match_row::{format_duration, queue_name};

/// Height of the card.
const HEIGHT: f32 = 500.;

/// An augment as the match views show it.
#[derive(Clone)]
pub struct AugmentInfo {
    /// Name, or "`Augment <id>`" when the list does not have it.
    pub name: String,
    /// Description markup (empty when unknown).
    pub description: String,
    /// Icon on disk, once downloaded.
    pub icon: Option<PathBuf>,
}

/// The augments `ids` of a game, looked up in the augment list of its mode.
pub fn augments(game: &MatchView, ids: &[i64], state: &AppState) -> Vec<AugmentInfo> {
    let mode = if game.is_arena() {
        AugmentMode::Arena
    } else {
        AugmentMode::AramMayhem
    };
    augments_of(mode, ids, state)
}

/// The augments `ids` looked up in the augment list of `mode`.
pub fn augments_of(mode: AugmentMode, ids: &[i64], state: &AppState) -> Vec<AugmentInfo> {
    let list = match state.content.augments(&state.commands, mode) {
        Slot::Ready(list) => Some(list.clone()),
        _ => None,
    };
    ids.iter()
        .map(|&id| {
            augment_info(list.as_deref(), id, |url| {
                state.content.image(&state.commands, url)
            })
        })
        .collect()
}

/// Augment `id` in `list`, or "`Augment <id>`" without text or icon when
/// the list is missing or does not have it. `icon` finds an icon file by
/// URL.
fn augment_info(
    list: Option<&AugmentList>,
    id: i64,
    icon: impl Fn(&str) -> Option<PathBuf>,
) -> AugmentInfo {
    match list.and_then(|l| l.augments.iter().find(|a| a.id == id)) {
        Some(a) => AugmentInfo {
            name: a.name.clone(),
            description: a.description.clone(),
            icon: icon(&a.icon_url),
        },
        None => AugmentInfo {
            name: format!("Augment {id}"),
            description: String::new(),
            icon: None,
        },
    }
}

/// An augment icon of `size`; a glyph on a circle until the icon is on
/// disk.
pub fn augment_icon(a: &AugmentInfo, size: gpui::Pixels) -> Div {
    let frame = div()
        .size(size)
        .flex_none()
        .flex()
        .items_center()
        .justify_center();
    match &a.icon {
        Some(path) => frame.child(sized_img(path.clone()).size(size)),
        None => frame.rounded_full().bg(theme::SHADE6).child(icon(
            icons::LAYERS,
            size * 0.45,
            theme::TEXT_SECONDARY,
        )),
    }
}

/// The list of augments with names and descriptions (the hover card).
pub fn augment_card(list: &[AugmentInfo]) -> Div {
    div()
        .occlude()
        .w(px(360.))
        .flex()
        .flex_col()
        .gap(px(12.))
        .p(px(12.))
        .bg(theme::SHADE10)
        .border_1()
        .border_color(theme::STATS_CARD)
        .rounded(px(16.))
        .shadow_lg()
        .font_family(theme::FONT_FAMILY)
        .children(list.iter().map(|a| {
            div()
                .flex()
                .gap(px(10.))
                .child(augment_icon(a, px(24.)))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(4.))
                        .child(
                            div()
                                .text_size(theme::TAB)
                                .line_height(px(18.))
                                .font_weight(theme::BOLD)
                                .text_color(theme::TEXT)
                                .child(a.name.clone()),
                        )
                        .when(!a.description.is_empty(), |d| {
                            d.child(
                                markup_text(&a.description, theme::TEXT_LABEL)
                                    .text_size(theme::META)
                                    .line_height(px(16.)),
                            )
                        }),
                )
        }))
}

/// The hover view behind the augments row.
struct AugmentTip(Vec<AugmentInfo>);

impl Render for AugmentTip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        augment_card(&self.0)
    }
}

/// The last known value of a frame stat of player `index`.
fn last_frame(
    view: Option<&MatchDetailView>,
    index: usize,
    get: fn(&rl_engine::profile::FramePlayer) -> Option<i64>,
) -> Option<i64> {
    view?
        .timeline
        .as_ref()?
        .frames
        .iter()
        .rev()
        .find_map(|f| get(f.players.get(index)?))
}

fn stat(glyph: &'static str, color: Rgba, value: String, label: &str) -> Div {
    div()
        .flex()
        .child(
            div()
                .w(px(30.))
                .flex_none()
                .pt(px(5.))
                .child(icon(glyph, px(20.), color)),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .child(
                    div()
                        .text_size(px(24.))
                        .line_height(px(30.))
                        .font_weight(theme::BOLD)
                        .text_color(theme::TEXT)
                        .child(value),
                )
                .child(
                    div()
                        .text_size(px(16.))
                        .line_height(px(24.))
                        .text_color(theme::TEXT_LABEL)
                        .child(label.to_owned()),
                ),
        )
}

fn or_dash(v: Option<i64>) -> String {
    v.map_or("-".to_owned(), format_count)
}

/// The white Share button in the card's bottom right corner.
pub fn share_button() -> Stateful<Div> {
    div()
        .id("hero-share")
        .absolute()
        .right(px(34.))
        .bottom(px(34.))
        .flex()
        .items_center()
        .gap(theme::SPACE_2)
        .h(px(36.))
        .px(px(12.))
        .rounded(px(8.))
        .bg(theme::TEXT)
        .cursor_pointer()
        .text_size(px(14.))
        .font_weight(theme::SEMIBOLD)
        .text_color(theme::SHADE9)
        .hover(|s| s.bg(theme::SHADE1))
        .tooltip(crate::components::tooltip("Copy this card as an image"))
        .child(icon(icons::SHARE, px(16.), theme::SHADE9))
        .child("Share")
}

/// The card. `area` takes the place it is drawn at, and `share` is the
/// button to draw over it.
pub fn hero(
    game: &MatchView,
    index: usize,
    view: Option<&MatchDetailView>,
    state: &AppState,
    area: &Rc<Cell<Bounds<Pixels>>>,
    share: Option<AnyElement>,
) -> Div {
    let Some(p) = game.players.get(index) else {
        return div();
    };
    let color = result_color(game, p);
    let mvp = rank_labels(game).get(index).is_some_and(|l| l == "MVP");
    let kda = format!("{} / {} / {}", p.kills, p.deaths, p.assists);
    let (big_glyph, big_color, big_value, big_label, stats) = if game.is_arena() {
        let health = last_frame(view, index, |f| f.health_max);
        (
            icons::HEART,
            theme::STAT_HEALTH,
            or_dash(health),
            "Max Health",
            vec![
                stat(
                    icons::SHIELD,
                    theme::BADGE_GOLD,
                    format_count(p.damage_taken.total),
                    "Damage Taken",
                ),
                stat(
                    icons::SHIELD,
                    theme::BADGE_GOLD,
                    or_dash(last_frame(view, index, |f| f.armor)),
                    "Armor",
                ),
                stat(
                    icons::MAGIC_RESIST,
                    theme::STAT_MR,
                    or_dash(last_frame(view, index, |f| f.magic_resist)),
                    "Magic Resist",
                ),
                stat(
                    icons::COMBAT,
                    theme::TEXT,
                    format_count(p.damage_to_champions.total),
                    "Damage",
                ),
                stat(icons::COMBAT, theme::TEXT, kda, "KDA"),
            ],
        )
    } else {
        (
            icons::COMBAT,
            theme::TEXT,
            format_count(p.damage_to_champions.total),
            "Damage",
            vec![
                stat(
                    icons::STAT_AD,
                    theme::ACCENT,
                    or_dash(last_frame(view, index, |f| f.attack_damage)),
                    "Attack Damage",
                ),
                stat(icons::COMBAT, theme::TEXT, p.kills.to_string(), "Kills"),
                stat(icons::COMBAT, theme::TEXT, kda, "KDA"),
                stat(
                    icons::STAT_CRIT,
                    theme::RED,
                    format_count(p.largest_crit),
                    "Largest Critical Strike",
                ),
                stat(
                    icons::HEART,
                    theme::STAT_HEALTH,
                    or_dash(last_frame(view, index, |f| f.health_max)),
                    "Max Health",
                ),
            ],
        )
    };
    let dot = || div().size(px(5.)).rounded_full().bg(theme::SHADE4);
    let title = div()
        .flex()
        .items_center()
        .gap(px(10.))
        .text_size(px(18.))
        .font_weight(theme::BOLD)
        .italic()
        .child({
            // Riot's game mode icon, Riftlight's glyph until it is
            // downloaded.
            let (art, glyph) = if game.is_arena() {
                (crate::game_art::MODE_ARENA, icons::MODE_ARENA)
            } else if game.is_aram() {
                (crate::game_art::MODE_ARAM, icons::MODE_BRIDGE)
            } else {
                (crate::game_art::MODE_RIFT, icons::MODE_RIFT)
            };
            match crate::game_art::file(art) {
                Some(path) => sized_img(path).size(px(32.)).flex_none().into_any_element(),
                None => icon(glyph, px(24.), theme::BLUE).into_any_element(),
            }
        })
        .child(
            div()
                .text_color(theme::TEXT)
                .child(queue_name(game.queue_id).to_uppercase()),
        )
        .child(dot())
        .child(
            div()
                .text_color(color)
                .child(result_title(game, p).to_uppercase()),
        )
        .when(mvp && !game.is_arena(), |d| {
            d.child(dot())
                .child(div().text_color(theme::MVP).child("MVP"))
        })
        .child(dot())
        .child(
            div()
                .font_weight(theme::MEDIUM)
                .text_color(theme::TEXT_HINT)
                .child(format_duration(game.duration_secs)),
        );

    let list = augments(game, &p.augments, state);
    let pinned = crate::demo::profile::has_state("augments");
    let tip = list.clone();
    let augment_row = div()
        .id("hero-augments")
        .relative()
        .flex()
        .gap(px(10.))
        .children(list.iter().map(|a| augment_icon(a, px(42.))))
        .when(!list.is_empty() && !pinned, |d| {
            d.tooltip(move |_, cx| cx.new(|_| AugmentTip(tip.clone())).into())
        })
        .when(!list.is_empty() && pinned, |d| {
            d.child(crate::components::page_popup(
                augment_card(&list).absolute().top(px(-200.)).left(px(190.)),
            ))
        });
    let items = div()
        .flex()
        .gap(px(6.))
        .children(p.items.iter().filter(|&&id| id > 0).map(|&id| {
            div()
                .rounded(px(4.))
                .overflow_hidden()
                .child(item_icon(state.item_image(id), px(40.)))
        }));

    let art: Option<AnyElement> = state.champion_loading_image(p.champion_id).map(|path| {
        div()
            .absolute()
            .top_0()
            .bottom_0()
            .right_0()
            .w(px(600.))
            .child(
                sized_img(path)
                    .size_full()
                    .object_fit(ObjectFit::Cover)
                    .opacity(0.8),
            )
            // Fades the art into the card from its left edge.
            .child(div().absolute().inset_0().left(px(-1.)).bg(linear_gradient(
                90.,
                linear_color_stop(theme::SHADE8, 0.),
                linear_color_stop(theme::alpha(theme::SHADE8, 0.), 0.55),
            )))
            .into_any_element()
    });
    // Fades the art into the card at the bottom.
    let fade_bottom = div().absolute().inset_0().bg(linear_gradient(
        180.,
        linear_color_stop(theme::alpha(theme::SHADE8, 0.), 0.45),
        linear_color_stop(theme::SHADE8, 0.95),
    ));

    let area = area.clone();
    div()
        .relative()
        .h(px(HEIGHT))
        .rounded(theme::RADIUS_CARD)
        .border_1()
        .border_color(theme::SHADE6)
        .overflow_hidden()
        .bg(theme::SHADE8)
        .child(
            canvas(move |bounds, _, _| area.set(bounds), |_, _, _, _| {})
                .absolute()
                .size_full(),
        )
        .children(art)
        .child(fade_bottom)
        .child(
            div()
                .absolute()
                .inset_0()
                .flex()
                .flex_col()
                .justify_between()
                .pt(px(44.))
                .pb(px(44.))
                .px(px(46.))
                .child(title)
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(12.))
                                .child(icon(big_glyph, px(52.), big_color))
                                .child(
                                    div()
                                        .text_size(px(58.))
                                        .line_height(px(58.))
                                        .font_weight(theme::BOLD)
                                        .italic()
                                        .text_color(theme::TEXT)
                                        .child(big_value),
                                ),
                        )
                        .child(
                            div()
                                .pl(px(64.))
                                .text_size(px(24.))
                                .line_height(px(32.))
                                .font_weight(theme::MEDIUM)
                                .italic()
                                .text_color(theme::TEXT_SECONDARY)
                                .child(big_label),
                        )
                        .child(div().mt(px(28.)).flex().gap(px(30.)).children(stats))
                        .child(
                            div()
                                .mt(px(30.))
                                .flex()
                                .items_center()
                                .gap(px(36.))
                                .child(augment_row)
                                .child(items),
                        ),
                ),
        )
        .children(share)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rl_engine::content::{Augment, AugmentRarity};

    #[test]
    fn unknown_augments_fall_back_to_their_id() {
        let list = AugmentList {
            patch: "16.24".into(),
            augments: vec![Augment {
                id: 7,
                name: "Quiet Genius".into(),
                description: "Gain haste.".into(),
                rarity: AugmentRarity::Prismatic,
                tier: Some(1),
                top_champions: Vec::new(),
                icon_url: "https://example.invalid/eureka_large.png".into(),
            }],
        };
        let icon = |url: &str| Some(PathBuf::from(url.rsplit('/').next().unwrap_or(url)));

        let known = augment_info(Some(&list), 7, icon);
        assert_eq!(known.name, "Quiet Genius");
        assert_eq!(known.description, "Gain haste.");
        assert_eq!(known.icon, Some(PathBuf::from("eureka_large.png")));

        for unknown in [
            augment_info(Some(&list), 99, icon),
            augment_info(None, 99, icon),
        ] {
            assert_eq!(unknown.name, "Augment 99");
            assert!(unknown.description.is_empty());
            assert_eq!(unknown.icon, None);
        }
    }
}
