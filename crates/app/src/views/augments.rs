//! Augment pages (`Page::Augments`): the ARAM Mayhem and Arena augment tier
//! lists, and the ARAM Mayhem update (new and removed augments, headliners,
//! audition missions).

use crate::format::display_patch;
use crate::sized_image::sized_img;
use gpui::{
    AnyElement, AppContext, Context, Entity, InteractiveElement, IntoElement, ParentElement,
    Render, SharedString, StatefulInteractiveElement, Styled, StyledImage, Subscription, Window,
    div, prelude::FluentBuilder, px,
};
use rl_engine::content::{
    Augment, AugmentMode, AugmentRarity, Band, ContentRequest, Headliner, Milestone, markup,
};

use crate::assets::icons;
use crate::components::{TextInput, TextInputEvent, champion_icon, empty_state, icon, segmented};
use crate::content::Slot;
use crate::state::AppState;
use crate::theme;
use crate::views::content_ui::{header, markup_text, skeleton_grid, slot_state};
use crate::views::{AugmentsTab, ChampionTab, GameMode, Page};

/// Card width: four cards and three 16px gaps fill the 1056px column.
const CARD_WIDTH: f32 = 252.;
const CARD_GAP: f32 = 16.;

/// The augment pages.
pub struct AugmentsPage {
    state: Entity<AppState>,
    _observe: Subscription,
    search: Entity<TextInput>,
    _search_events: Subscription,
    /// Rarity filter of the Arena list; `None` is every rarity.
    rarity: Option<AugmentRarity>,
    /// Update page section shown alone; `None` shows every section.
    section: Option<usize>,
}

impl AugmentsPage {
    /// Creates the page.
    pub fn new(state: Entity<AppState>, cx: &mut Context<Self>) -> Self {
        let _observe = cx.observe(&state, |_, _, cx| cx.notify());
        let search = cx.new(|cx| {
            TextInput::new(
                "Search Augment Names, Descriptions ('Crit', 'Burn', etc), and Champion names",
                cx,
            )
            .borderless()
        });
        let _search_events = cx.subscribe(&search, |_, _, _: &TextInputEvent, cx| cx.notify());
        // Demo only: open the update page on the Audition Missions section.
        let section = (crate::demo::enabled()
            && std::env::var("RIFTLIGHT_DEMO_STATE").is_ok_and(|v| v.trim() == "missions"))
        .then_some(3);
        Self {
            state,
            _observe,
            search,
            _search_events,
            rarity: None,
            section,
        }
    }
}

impl Render for AugmentsPage {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tab = match self.state.read(cx).page {
            Page::Augments(tab) => tab,
            _ => AugmentsTab::AramMayhem,
        };
        let body = match tab {
            AugmentsTab::AramMayhem => self.tier_list(AugmentMode::AramMayhem, cx),
            AugmentsTab::Arena => self.tier_list(AugmentMode::Arena, cx),
            AugmentsTab::AramMayhemUpdate => self.update(cx),
        };
        div()
            .flex()
            .flex_col()
            .gap(px(16.))
            .pb(px(40.))
            .mt(crate::demo::profile::scroll_margin())
            .child(body)
    }
}

// ---------------------------------------------------------------- shared

fn mode_name(mode: AugmentMode) -> &'static str {
    match mode {
        AugmentMode::AramMayhem => "ARAM Mayhem",
        AugmentMode::Arena => "Arena",
    }
}

/// Heading color of a rarity section.
fn rarity_color(rarity: AugmentRarity) -> gpui::Rgba {
    match rarity {
        AugmentRarity::Prismatic => theme::AUGMENT_PRISMATIC,
        AugmentRarity::Gold => theme::AUGMENT_GOLD,
        AugmentRarity::Silver => theme::AUGMENT_SILVER,
    }
}

/// Tier letter of tier 1 to 5.
fn tier_letter(tier: u8) -> &'static str {
    match tier {
        1 => "S",
        2 => "A",
        3 => "B",
        4 => "C",
        _ => "D",
    }
}

fn tier_color(tier: u8) -> gpui::Rgba {
    match tier {
        1 => theme::TIER_1,
        2 => theme::TIER_2,
        3 => theme::TIER_3,
        4 => theme::TIER_4,
        _ => theme::TIER_5,
    }
}

/// The shield-shaped tier badge with a chevron below; the letter sits in
/// the shield part.
fn tier_shield(tier: u8) -> gpui::Div {
    div()
        .relative()
        .size(px(26.))
        .flex()
        .items_center()
        .justify_center()
        .child(div().absolute().inset_0().child(icon(
            icons::SHIELD_SOLID,
            px(26.),
            tier_color(tier),
        )))
        .child(
            div()
                .relative()
                .pb(px(7.))
                .text_size(theme::CAPTION)
                .font_weight(theme::BOLD)
                .text_color(theme::SHADE10)
                .child(tier_letter(tier)),
        )
}

/// A small colored label ("NEW", "REMOVED", "MISSIONS").
fn label_badge(text: &'static str, color: gpui::Rgba) -> gpui::Div {
    div()
        .px(px(7.))
        .py(px(3.))
        .rounded(px(4.))
        .bg(theme::alpha(color, 0.2))
        .text_size(theme::META)
        .font_weight(theme::BOLD)
        .text_color(color)
        .child(text)
}

/// A section title and its description. Rarity titles are colored and
/// medium weight; update page titles are white and semibold.
fn section_title(
    title: impl Into<SharedString>,
    text: impl Into<SharedString>,
    color: gpui::Rgba,
) -> gpui::Div {
    let weight = if color == theme::TEXT {
        theme::SEMIBOLD
    } else {
        theme::MEDIUM
    };
    div()
        .flex()
        .flex_col()
        .child(
            div()
                .text_size(px(18.))
                .line_height(px(24.))
                .font_weight(weight)
                .text_color(color)
                .child(title.into()),
        )
        .child(
            div()
                .text_size(theme::BODY)
                .line_height(px(18.))
                .text_color(theme::TEXT_LABEL)
                .child(text.into()),
        )
}

fn card_grid(cards: impl IntoIterator<Item = AnyElement>) -> gpui::Div {
    div().flex().flex_wrap().gap(px(CARD_GAP)).children(cards)
}

// ---------------------------------------------------------------- tier list

impl AugmentsPage {
    fn tier_list(&self, mode: AugmentMode, cx: &mut Context<Self>) -> AnyElement {
        let name = mode_name(mode);
        let state = self.state.read(cx);
        let slot = state.content.augments(&state.commands, mode).clone();
        let updated = match &slot {
            Slot::Ready(list) => Some(format!("Data for patch {}.", display_patch(&list.patch))),
            _ => None,
        };
        let mut page = div().flex().flex_col().gap(px(16.)).child(header(
            icons::DIAMOND,
            format!("{name} Augments Tier List"),
            format!(
                "Tierlist of the best and most versatile {name} augments for League of Legends."
            ),
            updated,
        ));
        let filters = div()
            .flex()
            .gap(px(8.))
            .mt(px(3.))
            .child(
                div()
                    // Arena puts the rarity filter right after a fixed width field.
                    .when(mode == AugmentMode::Arena, |d| d.w(px(505.)))
                    .when(mode != AugmentMode::Arena, |d| d.flex_1())
                    .h(px(36.))
                    .px(px(12.))
                    .flex()
                    .items_center()
                    .rounded(theme::RADIUS_SMALL)
                    .border_1()
                    .border_color(theme::MENU_HOVER)
                    .bg(theme::AUGMENT_CARD)
                    .text_color(theme::TEXT)
                    .child(self.search.clone()),
            )
            .when(mode == AugmentMode::Arena, |d| {
                let selected = match self.rarity {
                    None => 0,
                    Some(r) => AugmentRarity::ALL.iter().position(|x| *x == r).unwrap_or(0) + 1,
                };
                let entity = cx.entity();
                d.child(segmented(
                    "augments-rarity",
                    ["All Augments", "Prismatic", "Gold", "Silver"],
                    selected,
                    move |i, _, cx| {
                        entity.update(cx, |this, cx| {
                            this.rarity = i
                                .checked_sub(1)
                                .and_then(|i| AugmentRarity::ALL.get(i).copied());
                            cx.notify();
                        });
                    },
                ))
            });
        page = page.child(filters);
        if let Some(other) = slot_state(&slot, &self.state, ContentRequest::Augments(mode), || {
            skeleton_grid(8, px(CARD_WIDTH), px(200.), px(CARD_GAP))
        }) {
            return page.child(other).into_any_element();
        }
        let Slot::Ready(list) = slot else {
            return page.into_any_element();
        };
        let query = self.search.read(cx).text().trim().to_lowercase();
        let matches = |a: &Augment| {
            query.is_empty()
                || a.name.to_lowercase().contains(&query)
                || markup::plain_text(&a.description)
                    .to_lowercase()
                    .contains(&query)
                || a.top_champions.iter().any(|id| {
                    state
                        .champion_name(*id)
                        .is_some_and(|n| n.to_lowercase().contains(&query))
                })
        };
        let sections: Vec<(AugmentRarity, Vec<Augment>)> = AugmentRarity::ALL
            .into_iter()
            .filter(|rarity| self.rarity.is_none_or(|r| r == *rarity))
            .map(|rarity| {
                let augments = list
                    .augments
                    .iter()
                    .filter(|a| a.rarity == rarity && matches(a))
                    .cloned()
                    .collect::<Vec<_>>();
                (rarity, augments)
            })
            .filter(|(_, a)| !a.is_empty())
            .collect();
        let shown: usize = sections.iter().map(|(_, a)| a.len()).sum();
        for (rarity, augments) in sections {
            let rarity_name = rarity.name();
            page = page.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .mt(px(2.))
                    .child(section_title(
                        format!("{rarity_name} {name} Augments"),
                        format!(
                            "Tierlist of the best and most versatile {rarity_name} augments for League of Legends {name}."
                        ),
                        rarity_color(rarity),
                    ))
                    .child(card_grid(
                        augments.iter().map(|a| self.augment_card(a, None, cx)),
                    )),
            );
        }
        if shown == 0 {
            page = page.child(empty_state("No augments match your search."));
        }
        page.into_any_element()
    }

    /// An augment card. `badge` replaces the tier shield ("NEW").
    fn augment_card(
        &self,
        augment: &Augment,
        badge: Option<(&'static str, gpui::Rgba)>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let state = self.state.read(cx);
        let path = state.content.image(&state.commands, &augment.icon_url);
        let corner = match (badge, augment.tier) {
            (Some((text, color)), _) => Some(label_badge(text, color).into_any_element()),
            (None, Some(tier)) => Some(tier_shield(tier).into_any_element()),
            (None, None) => None,
        };
        let corner_inset = if badge.is_some() { 12. } else { 28. };
        let icon_image = match path.clone() {
            Some(p) => sized_img(p, px(64.), px(64.))
                .size(px(64.))
                .into_any_element(),
            None => div()
                .size(px(64.))
                .rounded(px(32.))
                .bg(theme::SHADE6)
                .into_any_element(),
        };
        div()
            .relative()
            .w(px(CARD_WIDTH))
            .flex()
            .flex_col()
            .items_center()
            .px(px(14.))
            .pt(px(24.))
            .pb(px(20.))
            .rounded(theme::RADIUS_CARD)
            .bg(theme::AUGMENT_CARD)
            .border_1()
            .border_color(theme::SHADE6)
            .overflow_hidden()
            // A large faded copy of the icon behind the top of the card.
            .when_some(path, |d, p| {
                d.child(
                    div()
                        .absolute()
                        .top(px(-24.))
                        .left(px((CARD_WIDTH - 2. - 160.) / 2.))
                        .opacity(0.05)
                        .child(
                            sized_img(p, px(160.), px(160.))
                                .size(px(160.))
                                .grayscale(true),
                        ),
                )
            })
            .when_some(corner, |d, c| {
                d.child(
                    div()
                        .absolute()
                        .top(px(corner_inset))
                        .right(px(corner_inset))
                        .child(c),
                )
            })
            .child(icon_image)
            .child(
                div()
                    .mt(px(14.))
                    .text_size(theme::HEADING)
                    .line_height(px(20.))
                    .font_weight(theme::SEMIBOLD)
                    .text_color(theme::TEXT)
                    .text_center()
                    .child(augment.name.clone()),
            )
            .child(
                // Update page cards use smaller, grey text.
                markup_text(
                    &augment.description,
                    if badge.is_some() {
                        theme::TEXT_LABEL
                    } else {
                        theme::TEXT
                    },
                )
                .mt(px(1.))
                .items_center()
                .text_center()
                .text_size(if badge.is_some() {
                    theme::META
                } else {
                    theme::BODY
                })
                .font_weight(theme::MEDIUM)
                .line_height(px(16.)),
            )
            .when(!augment.top_champions.is_empty(), |d| {
                d.child(div().flex().gap(px(8.)).mt(px(11.)).children(
                    augment.top_champions.iter().take(5).map(|&id| {
                        let name = state.champion_name(id).unwrap_or("").to_owned();
                        let page_state = self.state.clone();
                        let mode = match self.state.read(cx).page {
                            Page::Augments(AugmentsTab::Arena) => GameMode::Arena,
                            _ => GameMode::AramMayhem,
                        };
                        div()
                            .id(SharedString::from(format!(
                                "augment-{}-champ-{id}",
                                augment.id
                            )))
                            .cursor_pointer()
                            .tooltip(crate::components::tooltip(name.clone()))
                            .on_click(move |_, _, cx| {
                                page_state.update(cx, |s, cx| {
                                    s.open_champion_on(id, None, ChampionTab::Build(mode), cx)
                                })
                            })
                            .child(champion_icon(state.champion_image(id), &name, px(32.)))
                    }),
                ))
            })
            .into_any_element()
    }
}

// ---------------------------------------------------------------- update

const SECTIONS: [&str; 4] = [
    "New Augments",
    "Removed Augments",
    "Headliners",
    "Audition Missions",
];

impl AugmentsPage {
    fn update(&self, cx: &mut Context<Self>) -> AnyElement {
        let state = self.state.read(cx);
        state
            .content
            .ensure(&state.commands, ContentRequest::MayhemUpdate);
        let slot = state.content.mayhem_update.clone();
        let description = match &slot {
            Slot::Ready(u) => format!(
                "ARAM Mayhem changes in patch {} compared with {}: {} new and {} removed augments, Audition Missions with rewards, and {} Headliner stages.",
                display_patch(&u.patch),
                display_patch(&u.previous_patch),
                u.new_augments.len(),
                u.removed_augments.len(),
                u.headliners.len()
            ),
            _ => {
                "New and removed ARAM Mayhem augments, Headliners and Audition Missions.".to_owned()
            }
        };
        let mut page = div().flex().flex_col().gap(px(16.)).child(header(
            icons::DIAMOND,
            "ARAM Mayhem Update",
            description,
            None,
        ));
        let entity = cx.entity();
        let selected = self.section;
        page = page.child(div().flex().gap(px(8.)).mb(px(12.)).children(
            SECTIONS.iter().enumerate().map(|(i, label)| {
                let entity = entity.clone();
                let active = selected.unwrap_or(0) == i;
                div()
                    .id(("augments-section", i))
                    .flex_1()
                    .h(px(42.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(theme::RADIUS_CARD)
                    .border_1()
                    .border_color(if active { theme::SHADE4 } else { theme::SHADE6 })
                    .bg(if active { theme::SHADE5 } else { theme::SHADE7 })
                    .text_size(theme::TAB)
                    .font_weight(theme::SEMIBOLD)
                    .text_color(if active {
                        theme::TEXT
                    } else {
                        theme::TEXT_LABEL
                    })
                    .cursor_pointer()
                    .hover(|s| s.text_color(theme::TEXT))
                    .on_click(move |_, _, cx| {
                        entity.update(cx, |this, cx| {
                            // Clicking the shown section again shows them all.
                            this.section = if this.section == Some(i) {
                                None
                            } else {
                                Some(i)
                            };
                            cx.notify();
                        })
                    })
                    .child(*label)
            }),
        ));
        if let Some(other) = slot_state(&slot, &self.state, ContentRequest::MayhemUpdate, || {
            skeleton_grid(8, px(CARD_WIDTH), px(160.), px(CARD_GAP))
        }) {
            return page.child(other).into_any_element();
        }
        let Slot::Ready(update) = slot else {
            return page.into_any_element();
        };
        let show = |i: usize| selected.is_none_or(|s| s == i);
        if show(0) {
            page =
                page.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(12.))
                        .mt(px(2.))
                        .child(section_title(
                            "New ARAM Mayhem Augments",
                            format!(
                                "List of new ARAM Mayhem augments for League of Legends patch {}.",
                                display_patch(&update.patch)
                            ),
                            theme::TEXT,
                        ))
                        .child(if update.new_augments.is_empty() {
                            empty_state("No new augments this patch.").into_any_element()
                        } else {
                            card_grid(update.new_augments.iter().map(|a| {
                                self.augment_card(a, Some(("NEW", theme::STAT_ORANGE)), cx)
                            }))
                            .into_any_element()
                        }),
                );
        }
        if show(1) {
            page = page.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .mt(px(2.))
                    .child(section_title(
                        "Removed ARAM Mayhem Augments",
                        "List of removed ARAM Mayhem augments for League of Legends.",
                        theme::TEXT,
                    ))
                    .child(if update.removed_augments.is_empty() {
                        empty_state("No augments were removed this patch.").into_any_element()
                    } else {
                        card_grid(
                            update
                                .removed_augments
                                .iter()
                                .map(|a| self.augment_card(a, Some(("REMOVED", theme::LOSS)), cx)),
                        )
                        .into_any_element()
                    }),
            );
        }
        if show(2) {
            page = page.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .mt(px(2.))
                    .child(section_title(
                        "Headliners",
                        "A different band takes the stage each game, changing the rules of the match.",
                        theme::TEXT,
                    ))
                    .child(card_grid(
                        update.headliners.iter().map(|h| self.headliner_card(h, cx)),
                    )),
            );
        }
        if show(3) {
            page = page.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .mt(px(2.))
                    .child(section_title(
                        "Audition Missions",
                        "Each band has missions that must be completed within a single game. Every completed mission tier counts towards the band's reward track, no matter which mission it was. Tier 2 of a mission unlocks once tier 1 is done.",
                        theme::TEXT,
                    ))
                    .when(!update.superstar.is_empty(), |d| {
                        d.child(self.superstar(&update.superstar, cx))
                    })
                    .children(update.bands.iter().map(|b| self.band_card(b, cx))),
            );
        }
        page.into_any_element()
    }

    fn small_icon(&self, url: Option<&str>, size: f32, cx: &mut Context<Self>) -> AnyElement {
        let state = self.state.read(cx);
        match url.and_then(|u| state.content.image(&state.commands, u)) {
            Some(p) => sized_img(p, px(size), px(size))
                .size(px(size))
                .flex_none()
                .into_any_element(),
            None => div()
                .size(px(size))
                .flex_none()
                .rounded(px(size / 2.))
                .bg(theme::SHADE6)
                .into_any_element(),
        }
    }

    fn headliner_card(&self, h: &Headliner, cx: &mut Context<Self>) -> AnyElement {
        div()
            .relative()
            .w(px(CARD_WIDTH))
            .flex()
            .flex_col()
            .p(px(20.))
            .rounded(theme::RADIUS_CARD)
            .bg(theme::AUGMENT_CARD)
            .border_1()
            .border_color(theme::SHADE6)
            .when(h.has_missions, |d| {
                d.child(
                    div()
                        .absolute()
                        .top(px(12.))
                        .right(px(12.))
                        .child(label_badge("MISSIONS", theme::STAT_ORANGE)),
                )
            })
            .child(self.small_icon(h.icon_url.as_deref(), 48., cx))
            .child(
                div()
                    .mt(px(14.))
                    .text_size(theme::SECTION)
                    .line_height(px(22.))
                    .font_weight(theme::SEMIBOLD)
                    .text_color(theme::TEXT)
                    .child(h.name.clone()),
            )
            .child(
                div()
                    .mt(px(10.))
                    .text_size(theme::META)
                    .line_height(px(17.))
                    .font_weight(theme::BOLD)
                    .text_color(theme::TEXT)
                    .child(h.short.clone()),
            )
            .child(
                markup_text(&h.description, theme::TEXT_LABEL)
                    .mt(px(8.))
                    .text_size(theme::META)
                    .line_height(px(16.)),
            )
            .into_any_element()
    }

    fn reward_line(
        &self,
        name: &str,
        url: Option<&str>,
        size: f32,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        div()
            .flex()
            .items_center()
            .gap(px(12.))
            .child(self.small_icon(url, size, cx))
            .child(
                div()
                    .text_size(theme::BODY)
                    .font_weight(theme::SEMIBOLD)
                    .text_color(theme::TEXT)
                    .child(name.to_owned()),
            )
    }

    fn superstar(&self, milestones: &[Milestone], cx: &mut Context<Self>) -> AnyElement {
        let max: u32 = milestones.iter().map(|m| m.threshold).max().unwrap_or(0);
        div()
            .flex()
            .flex_col()
            .gap(px(16.))
            .p(px(20.))
            .rounded(theme::RADIUS_CARD)
            .bg(theme::AUGMENT_CARD)
            .border_1()
            .border_color(theme::alpha(theme::STAT_ORANGE, 0.35))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(20.))
                    .child(icon(icons::STAR, px(40.), theme::TIER_1))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(2.))
                            .child(
                                div()
                                    .text_size(theme::HEADING)
                                    .font_weight(theme::SEMIBOLD)
                                    .text_color(theme::TEXT)
                                    .child("Superstar Rank"),
                            )
                            .child(
                                div()
                                    .text_size(theme::META)
                                    .text_color(theme::TEXT_LABEL)
                                    .child(format!(
                                        "Earn Fame to increase your Superstar Rank. Every band milestone awards Fame, up to {} Fame for the top rank.",
                                        crate::format::format_count(max)
                                    )),
                            ),
                    ),
            )
            .child(div().flex().gap(px(8.)).children(milestones.iter().enumerate().map(
                |(i, m)| {
                    div()
                        .flex_1()
                        .flex()
                        .flex_col()
                        .gap(px(12.))
                        .p(px(12.))
                        .rounded(theme::RADIUS_SMALL)
                        .bg(theme::SHADE8)
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(14.))
                                .child(number_badge(i + 1))
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(6.))
                                        .child(icon(icons::STAR, px(16.), theme::TIER_1))
                                        .child(
                                            div()
                                                .text_size(theme::BODY)
                                                .font_weight(theme::SEMIBOLD)
                                                .text_color(theme::STAT_ORANGE)
                                                .child(crate::format::format_count(m.threshold)),
                                        ),
                                ),
                        )
                        .children(m.rewards.iter().map(|r| {
                            self.reward_line(&r.name, r.icon_url.as_deref(), 24., cx)
                        }))
                },
            )))
            .into_any_element()
    }

    fn band_card(&self, band: &Band, cx: &mut Context<Self>) -> AnyElement {
        let column_label = |text: String| {
            div()
                .text_size(theme::CAPTION)
                .font_weight(theme::SEMIBOLD)
                .text_color(theme::TEXT_LABEL)
                .mb(px(2.))
                .child(text)
        };
        let missions = div()
            .flex_1()
            .flex()
            .flex_col()
            .gap(px(4.))
            .child(column_label(format!(
                "MISSIONS · {} TO COMPLETE",
                band.tiers_to_complete()
            )))
            .children(band.missions.iter().map(|m| {
                let tiers = m.tiers.len();
                let description = m
                    .tiers
                    .iter()
                    .rev()
                    .map(|t| t.description.clone())
                    .find(|d| !d.trim().is_empty())
                    .unwrap_or_default();
                div()
                    .relative()
                    .flex()
                    .flex_col()
                    .gap(px(3.))
                    .px(px(12.))
                    .py(px(10.))
                    .rounded(theme::RADIUS_SMALL)
                    .bg(theme::SHADE6)
                    .when(tiers > 1, |d| {
                        d.child(
                            div()
                                .absolute()
                                .top(px(10.))
                                .right(px(10.))
                                .size(px(20.))
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded(px(3.))
                                .border_1()
                                .border_color(theme::SHADE4)
                                .text_size(theme::META)
                                .font_weight(theme::SEMIBOLD)
                                .text_color(theme::TEXT)
                                .child(tiers.to_string()),
                        )
                    })
                    .children(m.tiers.iter().enumerate().map(|(i, t)| {
                        markup_text(
                            &t.name,
                            if i == 0 {
                                theme::TEXT
                            } else {
                                theme::TEXT_SECONDARY
                            },
                        )
                        .text_size(theme::BODY)
                        .font_weight(theme::SEMIBOLD)
                    }))
                    .when(!description.is_empty(), |d| {
                        d.child(markup_text(&description, theme::TEXT_LABEL).text_size(theme::META))
                    })
            }));
        let rewards = div()
            .flex_1()
            .flex()
            .flex_col()
            .gap(px(9.))
            .child(column_label(format!(
                "REWARDS · {} FAME",
                band.fame_total()
            )))
            .children(band.milestones.iter().map(|m| {
                let fame: u32 = m
                    .rewards
                    .iter()
                    .filter(|r| r.kind == "fame")
                    .map(|r| r.quantity)
                    .sum();
                div()
                    .flex()
                    .items_center()
                    .gap(px(16.))
                    .child(number_badge(m.threshold as usize))
                    .child(
                        div().flex_1().flex().flex_col().gap(px(4.)).children(
                            m.rewards
                                .iter()
                                .filter(|r| r.kind != "fame")
                                .map(|r| self.reward_line(&r.name, r.icon_url.as_deref(), 32., cx)),
                        ),
                    )
                    .when(fame > 0, |d| {
                        d.child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.))
                                .child(icon(icons::STAR, px(16.), theme::TIER_1))
                                .child(
                                    div()
                                        .text_size(theme::BODY)
                                        .font_weight(theme::BOLD)
                                        .text_color(theme::STAT_ORANGE)
                                        .child(format!("+{fame}")),
                                ),
                        )
                    })
            }));
        div()
            .flex()
            .flex_col()
            .gap(px(16.))
            .p(px(20.))
            .rounded(theme::RADIUS_CARD)
            .bg(theme::AUGMENT_CARD)
            .border_1()
            .border_color(theme::SHADE6)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .child(self.small_icon(band.icon_url.as_deref(), 48., cx))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(2.))
                            .child(
                                div()
                                    .text_size(theme::HEADING)
                                    .font_weight(theme::SEMIBOLD)
                                    .text_color(theme::TEXT)
                                    .child(band.name.clone()),
                            )
                            .child(
                                div()
                                    .text_size(theme::META)
                                    .text_color(theme::TEXT_LABEL)
                                    .child(band.short.clone()),
                            ),
                    ),
            )
            .child(div().flex().gap(px(28.)).child(missions).child(rewards))
            .into_any_element()
    }
}

/// A 24px round badge with a rank or milestone number.
fn number_badge(n: usize) -> gpui::Div {
    div()
        .size(px(24.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(12.))
        .bg(theme::SHADE6)
        .text_size(theme::BODY)
        .font_weight(theme::SEMIBOLD)
        .text_color(theme::TEXT)
        .child(n.to_string())
}
