//! League Classic pages (`Page::Classic`): the champion grid, the item
//! grid with hover cards, the mastery calculator and the rune page
//! calculator.
//!
//! Champions, masteries and runes come from the engine
//! (`ContentRequest::Classic*`); items come from Data Dragon static data
//! (League Classic items have ids 770000 to 779999).

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use gpui::{
    AnyElement, AppContext, Context, Entity, InteractiveElement, IntoElement, MouseButton,
    ObjectFit, ParentElement, Pixels, Render, SharedString, StatefulInteractiveElement, Styled,
    Subscription, TextRun, Window, div, prelude::FluentBuilder, px,
};
use rl_engine::content::{
    ClassicChampion, ClassicRune, ContentRequest, Mastery, MasteryTree, RuneSlot,
};
use rl_engine::ddragon::{ImageKind, Item, StaticData};

use crate::assets::icons;
use crate::components::{
    ButtonStyle, TextInput, TextInputEvent, button, empty_state, icon, skeleton,
};
use crate::content::Slot;
use crate::game_art;
use crate::sized_image::{SizedImg, sized_img};
use crate::state::AppState;
use crate::theme;
use crate::views::content_ui::{RichTooltip, gold_frame, header, skeleton_grid, slot_state};
use crate::views::{ChampionTab, ClassicTab, GameMode, Page};

/// Mastery points a page may spend.
const MASTERY_POINTS: u32 = 30;
/// Rune page slots: 9 marks, 9 seals, 9 glyphs, 3 quintessences.
const RUNE_SLOTS: usize = 30;

/// The League Classic page.
pub struct ClassicPage {
    state: Entity<AppState>,
    _observe: Subscription,
    mastery_search: Entity<TextInput>,
    rune_search: Entity<TextInput>,
    _search_events: [Subscription; 2],
    /// Points per mastery id.
    mastery_points: HashMap<i64, u32>,
    /// Rune id per page slot.
    rune_page: [Option<i64>; RUNE_SLOTS],
    rune_filter: Option<RuneSlot>,
    rune_menu_open: bool,
    /// Demo only: pin the hover card of the first item.
    pinned_tooltip: bool,
}

impl ClassicPage {
    /// Creates the page.
    pub fn new(state: Entity<AppState>, cx: &mut Context<Self>) -> Self {
        let _observe = cx.observe(&state, |_, _, cx| cx.notify());
        let mastery_search = cx.new(|cx| TextInput::new("Search masteries", cx).borderless());
        let rune_search = cx.new(|cx| TextInput::new("Search", cx).borderless());
        let notify = |_: &mut Self, _, _: &TextInputEvent, cx: &mut Context<Self>| cx.notify();
        let _search_events = [
            cx.subscribe(&mastery_search, notify),
            cx.subscribe(&rune_search, notify),
        ];
        let pinned_tooltip = crate::demo::enabled()
            && std::env::var("RIFTLIGHT_DEMO_STATE").is_ok_and(|v| v.trim() == "item-tooltip");
        let mut rune_page = [None; RUNE_SLOTS];
        if crate::demo::enabled() {
            // A partly filled page so the demo shows slots and statistics.
            for (i, slot) in rune_page.iter_mut().enumerate() {
                *slot = match i {
                    0..=5 => Some(DEMO_MARK),
                    9..=11 => Some(DEMO_SEAL),
                    18..=20 => Some(DEMO_GLYPH),
                    27 => Some(DEMO_QUINT),
                    _ => None,
                };
            }
        }
        Self {
            state,
            _observe,
            mastery_search,
            rune_search,
            _search_events,
            mastery_points: HashMap::new(),
            rune_page,
            rune_filter: None,
            rune_menu_open: false,
            pinned_tooltip,
        }
    }
}

/// Demo rune page entries (League Classic rune ids).
const DEMO_MARK: i64 = 775247;
const DEMO_SEAL: i64 = 775317;
const DEMO_GLYPH: i64 = 775295;
const DEMO_QUINT: i64 = 775337;

impl Render for ClassicPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tab = self
            .state
            .read(cx)
            .route(|p| match p {
                Page::Classic(tab) => Some(tab),
                _ => None,
            })
            .unwrap_or(ClassicTab::Champions);
        let state = self.state.read(cx);
        let patch = state
            .patch()
            .map(|p| format!(" - Patch {p}"))
            .unwrap_or_default();
        let (title, description) = match tab {
            ClassicTab::Champions => (
                "League Classic Champions",
                "Browse every champion and open their League Classic builds, abilities, runes, masteries, and item paths.",
            ),
            ClassicTab::Items => (
                "League Classic Items",
                "Browse item stats, costs, and tooltips for the current League Classic patch.",
            ),
            ClassicTab::Masteries => (
                "League Classic Masteries",
                "Create a mastery page using every mastery tree available in the current League Classic patch.",
            ),
            ClassicTab::Runes => (
                "League Classic Runes",
                "Create a rune page using every rune available in the current League Classic patch.",
            ),
        };
        let body = match tab {
            ClassicTab::Champions => self.champions(cx),
            ClassicTab::Items => self.items(window, cx),
            ClassicTab::Masteries => self.masteries(cx),
            ClassicTab::Runes => self.runes(cx),
        };
        div()
            .flex()
            .flex_col()
            .gap(px(28.))
            .pb(px(40.))
            .child(header(
                icons::COLUMNS,
                format!("{title}{patch}"),
                description,
                None,
            ))
            .child(body)
    }
}

// ---------------------------------------------------------------- champions

const CHAMPION_CELL: f32 = 96.;

impl ClassicPage {
    fn champions(&self, cx: &mut Context<Self>) -> AnyElement {
        let state = self.state.read(cx);
        state
            .content
            .ensure(&state.commands, ContentRequest::ClassicChampions);
        if let Some(other) = slot_state(
            &state.content.classic_champions,
            &self.state,
            ContentRequest::ClassicChampions,
            || skeleton_grid(33, px(82.), px(106.), px(14.)),
        ) {
            return other;
        }
        let Slot::Ready(list) = &state.content.classic_champions else {
            return div().into_any_element();
        };
        if list.is_empty() {
            return empty_state("No League Classic champions this patch.").into_any_element();
        }
        div()
            .flex()
            .flex_wrap()
            .gap_y(px(15.))
            .children(
                list.iter().map(|c| {
                    self.champion_cell(c, state.content.image(&state.commands, &c.icon_url))
                }),
            )
            .into_any_element()
    }

    fn champion_cell(&self, champion: &ClassicChampion, path: Option<PathBuf>) -> AnyElement {
        let state = self.state.clone();
        let id = champion.champion_id;
        div()
            .id(("classic-champion", champion.classic_id as u64))
            .w(px(CHAMPION_CELL))
            .flex()
            .flex_col()
            .items_center()
            .gap(px(8.))
            .cursor_pointer()
            .on_click(move |_, _, cx| {
                state.update(cx, |s, cx| {
                    s.open_champion_on(id, None, ChampionTab::Build(GameMode::LeagueClassic), cx)
                })
            })
            .child(gold_tile(path.map(|p| sized_img(p).crop_edges()), px(82.)))
            .child(
                div()
                    .w_full()
                    .text_center()
                    .text_size(theme::META)
                    .font_weight(theme::SEMIBOLD)
                    .text_color(theme::TEXT)
                    .line_height(px(16.))
                    .child(champion.name.clone()),
            )
            .into_any_element()
    }
}

/// [`content_ui::gold_frame`] of a clickable tile.
///
/// [`content_ui::gold_frame`]: crate::views::content_ui::gold_frame
fn gold_tile(image: Option<SizedImg>, size: gpui::Pixels) -> gpui::Div {
    gold_frame(image, size).hover(|s| s.border_color(theme::ACCENT))
}

// ---------------------------------------------------------------- items

const ITEM_CELL: f32 = 66.;
/// Data Dragon map id of League Classic.
const CLASSIC_MAP: u32 = 453;

/// League Classic items, most expensive first, one per name.
fn classic_items(data: &StaticData) -> Vec<&Item> {
    let mut items: Vec<&Item> = data
        .items
        .values()
        .filter(|i| (770_000..780_000).contains(&i.id) && i.on_map(CLASSIC_MAP))
        .filter(|i| {
            i.gold.purchasable
                && i.in_store
                && i.gold.total > 0
                && !i.name.trim().is_empty()
                && i.required_champion.is_none()
                && i.required_ally.is_none()
        })
        .collect();
    items.sort_by(|a, b| {
        b.gold
            .total
            .cmp(&a.gold.total)
            .then_with(|| a.name.cmp(&b.name))
            .then_with(|| a.id.cmp(&b.id))
    });
    let mut seen = HashSet::new();
    items.retain(|i| seen.insert(i.name.clone()));
    items
}

/// Width of an item's name under its picture.
const ITEM_LABEL: f32 = ITEM_CELL - 2.;

/// Cuts the words that are wider than `max` to fit it on one line
/// ("Ohmwrecker" to "Ohmwr..."). `width` measures a text.
fn cell_label(name: &str, max: Pixels, width: impl Fn(&str) -> Pixels) -> String {
    name.split_whitespace()
        .map(|word| {
            if width(word) <= max {
                return word.to_owned();
            }
            let mut cut = word;
            while let Some((end, _)) = cut.char_indices().next_back() {
                cut = &cut[..end];
                let short = format!("{cut}...");
                if width(&short) <= max {
                    return short;
                }
            }
            word.to_owned()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Width of `text` in the style of the item names. The text system keeps
/// what it measured, so asking again in the next frame is cheap.
fn item_label_width(text: &str, window: &Window) -> Pixels {
    let mut font = window.text_style().font();
    font.weight = theme::SEMIBOLD;
    let run = TextRun {
        len: text.len(),
        font,
        color: theme::TEXT.into(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    window
        .text_system()
        .shape_line(text.to_owned().into(), theme::META, &[run], None)
        .width
}

fn item_tooltip(state: &AppState, data: &StaticData, item: &Item) -> RichTooltip {
    let mut from: Vec<i64> = Vec::new();
    for id in &item.from {
        if !from.contains(id) {
            from.push(*id);
        }
    }
    RichTooltip {
        icon: state.item_image(item.id),
        title: item.name.clone().into(),
        subtitle: Some((format!("{}g", item.gold.total).into(), theme::CLASSIC_PRICE)),
        body: item.description.clone(),
        footer_label: "Builds from".into(),
        footer: from
            .iter()
            .filter_map(|id| data.item(*id))
            .map(|c| (state.item_image(c.id), SharedString::from(c.name.clone())))
            .collect(),
    }
}

impl ClassicPage {
    fn items(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let state = self.state.read(cx);
        let Some(data) = state.static_data.clone() else {
            return skeleton_grid(48, px(60.), px(98.), px(6.));
        };
        let items = classic_items(&data);
        if items.is_empty() {
            return empty_state("No League Classic items in this patch's data.").into_any_element();
        }
        let pinned = self
            .pinned_tooltip
            .then(|| items.first().map(|i| item_tooltip(state, &data, i)))
            .flatten();
        div()
            .relative()
            .flex()
            .flex_wrap()
            .gap_y(px(8.))
            .children(items.iter().map(|item| {
                let tooltip = item_tooltip(state, &data, item);
                let path = state.item_image(item.id);
                div()
                    .id(("classic-item", item.id as u64))
                    .w(px(ITEM_CELL))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(6.))
                    .child(gold_tile(path.map(sized_img), px(60.)))
                    .child(
                        div()
                            .w(px(ITEM_LABEL))
                            .text_center()
                            .text_size(theme::META)
                            .font_weight(theme::SEMIBOLD)
                            .text_color(theme::TEXT)
                            .line_height(px(16.))
                            .child(cell_label(&item.name, px(ITEM_LABEL), |text| {
                                item_label_width(text, window)
                            })),
                    )
                    .tooltip(move |_, cx| {
                        let t = RichTooltip {
                            icon: tooltip.icon.clone(),
                            title: tooltip.title.clone(),
                            subtitle: tooltip.subtitle.clone(),
                            body: tooltip.body.clone(),
                            footer_label: tooltip.footer_label.clone(),
                            footer: tooltip.footer.clone(),
                        };
                        cx.new(|_| t).into()
                    })
            }))
            .when_some(pinned, |d, t| {
                d.child(
                    crate::components::page_popup(
                        div()
                            .absolute()
                            .left(px(-146.))
                            .top(px(136.))
                            .child(t.card()),
                    )
                    .with_priority(1),
                )
            })
            .into_any_element()
    }
}

// ---------------------------------------------------------------- masteries

/// Tree background colors (offense, defense, utility).
const TREE_COLORS: [u32; 3] = [0x8A1A14, 0x14408A, 0x3F6A14];

impl ClassicPage {
    fn tree_points(&self, tree: &MasteryTree) -> u32 {
        tree.rows
            .iter()
            .flat_map(|r| r.slots.iter().flatten())
            .map(|m| self.mastery_points.get(&m.id).copied().unwrap_or(0))
            .sum()
    }

    fn total_points(&self) -> u32 {
        self.mastery_points.values().sum()
    }

    /// Points in rows above `row` of `tree`.
    fn points_before(&self, tree: &MasteryTree, row: usize) -> u32 {
        tree.rows[..row]
            .iter()
            .flat_map(|r| r.slots.iter().flatten())
            .map(|m| self.mastery_points.get(&m.id).copied().unwrap_or(0))
            .sum()
    }

    fn can_add(&self, tree: &MasteryTree, row: usize, mastery: &Mastery) -> bool {
        let rank = self.mastery_points.get(&mastery.id).copied().unwrap_or(0);
        rank < mastery.max_rank
            && self.total_points() < MASTERY_POINTS
            && self.points_before(tree, row) >= tree.rows[row].points_required
    }

    /// Whether removing one point from `mastery` keeps every lower row's
    /// requirement met.
    fn can_remove(&mut self, tree: &MasteryTree, mastery: &Mastery) -> bool {
        let rank = self.mastery_points.get(&mastery.id).copied().unwrap_or(0);
        if rank == 0 {
            return false;
        }
        self.mastery_points.insert(mastery.id, rank - 1);
        let ok = (0..tree.rows.len()).all(|r| {
            let row_points: u32 = tree.rows[r]
                .slots
                .iter()
                .flatten()
                .map(|m| self.mastery_points.get(&m.id).copied().unwrap_or(0))
                .sum();
            row_points == 0 || self.points_before(tree, r) >= tree.rows[r].points_required
        });
        self.mastery_points.insert(mastery.id, rank);
        ok
    }

    fn masteries(&self, cx: &mut Context<Self>) -> AnyElement {
        let state = self.state.read(cx);
        state
            .content
            .ensure(&state.commands, ContentRequest::ClassicMasteries);
        if let Some(other) = slot_state(
            &state.content.masteries,
            &self.state,
            ContentRequest::ClassicMasteries,
            || skeleton(px(1056.), px(520.)).into_any_element(),
        ) {
            return other;
        }
        let Slot::Ready(trees) = &state.content.masteries else {
            return div().into_any_element();
        };
        let query = self.mastery_search.read(cx).text().trim().to_lowercase();
        let entity = cx.entity();
        let available = MASTERY_POINTS.saturating_sub(self.total_points());
        let left = div()
            .w(px(212.))
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(light_search(self.mastery_search.clone(), px(36.)))
            .child(div().flex().justify_center().gap(px(14.)).children(
                trees.iter().enumerate().map(|(i, t)| {
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .child(
                            div()
                                .size(px(22.))
                                .rounded(px(4.))
                                .bg(gpui::rgb(TREE_COLORS[i % 3])),
                        )
                        .child(
                            div()
                                .text_size(theme::HEADING)
                                .font_weight(theme::SEMIBOLD)
                                .text_color(theme::SHADE10)
                                .child(self.tree_points(t).to_string()),
                        )
                }),
            ))
            .child(
                div()
                    .text_center()
                    .text_size(theme::HEADING)
                    .font_weight(theme::BOLD)
                    .text_color(theme::SHADE10)
                    .child(format!("Points Available: {available}")),
            )
            .child(
                button("classic-mastery-reset", "Reset", ButtonStyle::Secondary)
                    .bg(gpui::rgb(0x8C9895))
                    .text_color(theme::SHADE0)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.mastery_points.clear();
                        cx.notify();
                    })),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .p(px(10.))
                    .border_1()
                    .border_color(theme::PARCHMENT_EDGE)
                    .rounded(px(4.))
                    .text_color(theme::SHADE9)
                    .child(
                        div()
                            .text_size(theme::BODY)
                            .font_weight(theme::SEMIBOLD)
                            .child("Mastery Points"),
                    )
                    .child(
                        div()
                            .text_size(theme::META)
                            .child("Assign mastery points by left-clicking."),
                    )
                    .child(
                        div()
                            .text_size(theme::META)
                            .child("Remove mastery points by right-clicking."),
                    ),
            );
        let columns =
            div()
                .flex_1()
                .flex()
                .gap(px(6.))
                .p(px(3.))
                .rounded(px(12.))
                .bg(gpui::rgb(0x07090E))
                .children(trees.iter().enumerate().map(|(t_index, tree)| {
                    let points = self.tree_points(tree);
                    let color = gpui::rgb(TREE_COLORS[t_index % 3]);
                    let dark = gpui::Hsla::from(color).blend(gpui::black().opacity(0.7));
                    div()
                        .flex_1()
                        .flex()
                        .flex_col()
                        .justify_between()
                        .h(px(446.))
                        .pt(px(14.))
                        .pb(px(12.))
                        .px(px(15.))
                        .rounded(px(10.))
                        .bg(gpui::linear_gradient(
                            180.,
                            gpui::linear_color_stop(dark, 0.),
                            gpui::linear_color_stop(color, 0.55),
                        ))
                        .child(div().flex().flex_col().gap(px(20.)).children(
                            tree.rows.iter().enumerate().map(|(r, row)| {
                                div()
                                    .flex()
                                    .justify_between()
                                    .children(row.slots.iter().map(|slot| match slot {
                                        Some(m) => self.mastery_cell(
                                            &entity, t_index, r, tree, m, &query, state,
                                        ),
                                        None => div().size(px(48.)).into_any_element(),
                                    }))
                            }),
                        ))
                        .child(
                            div()
                                .text_size(theme::BODY)
                                .font_weight(theme::SEMIBOLD)
                                .text_color(theme::TEXT_SECONDARY)
                                .child(format!("{} ({points})", tree.name)),
                        )
                }));
        parchment()
            .child(div().flex().gap(px(10.)).child(left).child(columns))
            .into_any_element()
    }

    #[allow(clippy::too_many_arguments)]
    fn mastery_cell(
        &self,
        entity: &Entity<Self>,
        tree_index: usize,
        row: usize,
        tree: &MasteryTree,
        m: &Mastery,
        query: &str,
        state: &AppState,
    ) -> AnyElement {
        let rank = self.mastery_points.get(&m.id).copied().unwrap_or(0);
        let open = self.can_add(tree, row, m) || rank > 0;
        let url = if rank > 0 || open {
            m.icon_url.clone()
        } else {
            m.icon_url.replace("_on.png", "_off.png")
        };
        let path = state.content.image(&state.commands, &url);
        let matches = query.is_empty()
            || m.name.to_lowercase().contains(query)
            || m.description.to_lowercase().contains(query);
        let add = entity.clone();
        let remove = entity.clone();
        let tooltip = RichTooltip {
            icon: path.clone(),
            title: m.name.clone().into(),
            subtitle: Some((format!("Rank {rank}/{}", m.max_rank).into(), theme::ONLINE)),
            body: m.description.clone(),
            footer_label: SharedString::default(),
            footer: Vec::new(),
        };
        let (t, r) = (tree_index, row);
        let id = m.id;
        div()
            .id(("classic-mastery", m.id as u64))
            .relative()
            .size(px(48.))
            .when(!matches, |d| d.opacity(0.25))
            .cursor_pointer()
            // gpui paints a border after the children, so the frame is its
            // own element and the badge comes after it.
            .child(
                div()
                    .size_full()
                    .border_2()
                    .border_color(if open {
                        theme::ONLINE
                    } else {
                        gpui::rgb(0x303030)
                    })
                    .bg(theme::SHADE10)
                    .child(match path {
                        // Locked masteries are dimmed.
                        Some(p) => sized_img(p)
                            .size(px(44.))
                            .opacity(if open { 1. } else { 0.5 })
                            .into_any_element(),
                        None => div().size(px(44.)).bg(theme::SHADE7).into_any_element(),
                    }),
            )
            .child(
                div()
                    .absolute()
                    .right_0()
                    .bottom(px(-4.))
                    .h(px(17.))
                    .w(px(33.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(3.))
                    .bg(theme::SHADE10)
                    .border_1()
                    .border_color(theme::ONLINE)
                    .text_size(theme::CAPTION)
                    .line_height(px(14.))
                    .font_weight(theme::SEMIBOLD)
                    .text_color(theme::ONLINE)
                    .child(format!("{rank} / {}", m.max_rank)),
            )
            .tooltip(move |_, cx| {
                let t = RichTooltip {
                    icon: tooltip.icon.clone(),
                    title: tooltip.title.clone(),
                    subtitle: tooltip.subtitle.clone(),
                    body: tooltip.body.clone(),
                    footer_label: SharedString::default(),
                    footer: Vec::new(),
                };
                cx.new(|_| t).into()
            })
            .on_click(move |_, _, cx| {
                add.update(cx, |this, cx| this.change_mastery(t, r, id, true, cx));
            })
            .on_mouse_down(MouseButton::Right, move |_, _, cx| {
                remove.update(cx, |this, cx| this.change_mastery(t, r, id, false, cx));
            })
            .into_any_element()
    }

    fn change_mastery(
        &mut self,
        tree_index: usize,
        row: usize,
        id: i64,
        add: bool,
        cx: &mut Context<Self>,
    ) {
        let Slot::Ready(trees) = self.state.read(cx).content.masteries.clone() else {
            return;
        };
        let Some(tree) = trees.get(tree_index) else {
            return;
        };
        let Some(m) = tree
            .rows
            .get(row)
            .and_then(|r| r.slots.iter().flatten().find(|m| m.id == id))
        else {
            return;
        };
        let rank = self.mastery_points.get(&id).copied().unwrap_or(0);
        if add && self.can_add(tree, row, m) {
            self.mastery_points.insert(id, rank + 1);
        } else if !add && self.can_remove(tree, m) {
            self.mastery_points.insert(id, rank - 1);
        }
        cx.notify();
    }
}

/// A search field drawn light on the parchment (the input itself is
/// borderless and takes the dark text color from here).
fn light_search(input: Entity<TextInput>, height: gpui::Pixels) -> gpui::Div {
    div()
        .h(height)
        .px(px(10.))
        .flex()
        .items_center()
        .rounded(px(2.))
        .border_1()
        .border_color(gpui::rgb(0xC9BFA6))
        .bg(gpui::rgb(0xF0F0F0))
        .text_color(theme::SHADE10)
        .child(input)
}

/// The parchment panel of the mastery and rune calculators.
fn parchment() -> gpui::Div {
    div()
        .p(px(24.))
        .rounded(px(4.))
        .border_2()
        .border_color(theme::PARCHMENT_EDGE)
        .bg(theme::PARCHMENT)
}

// ---------------------------------------------------------------- runes

/// Slot centers on the 656x437 board, by page slot index.
const RUNE_POSITIONS: [(f32, f32); RUNE_SLOTS] = [
    // Marks.
    (104., 238.),
    (64., 288.),
    (129., 292.),
    (36., 337.),
    (96., 337.),
    (152., 347.),
    (51., 394.),
    (110., 394.),
    (178., 395.),
    // Seals.
    (65., 210.),
    (137., 205.),
    (93., 163.),
    (145., 138.),
    (183., 97.),
    (235., 66.),
    (296., 47.),
    (369., 30.),
    (399., 78.),
    // Glyphs.
    (427., 30.),
    (490., 33.),
    (574., 33.),
    (531., 67.),
    (620., 67.),
    (458., 83.),
    (506., 108.),
    (578., 108.),
    (601., 160.),
    // Quintessences.
    (78., 82.),
    (236., 267.),
    (456., 210.),
];

fn slot_range(slot: RuneSlot) -> std::ops::Range<usize> {
    match slot {
        RuneSlot::Mark => 0..9,
        RuneSlot::Seal => 9..18,
        RuneSlot::Glyph => 18..27,
        RuneSlot::Quintessence => 27..30,
    }
}

fn slot_color(slot: RuneSlot) -> u32 {
    match slot {
        RuneSlot::Mark => 0x7A3424,
        RuneSlot::Seal => 0x707428,
        RuneSlot::Glyph => 0x2E4F7A,
        RuneSlot::Quintessence => 0x6B5AA8,
    }
}

fn slot_of(index: usize) -> RuneSlot {
    match index {
        0..9 => RuneSlot::Mark,
        9..18 => RuneSlot::Seal,
        18..27 => RuneSlot::Glyph,
        _ => RuneSlot::Quintessence,
    }
}

/// Totals per stat of the runes on a page: (stat, text).
fn rune_totals(page: &[Option<i64>], runes: &[ClassicRune]) -> Vec<(String, String)> {
    let mut totals: Vec<(String, f64, bool, bool)> = Vec::new();
    for id in page.iter().flatten() {
        let Some(rune) = runes.iter().find(|r| r.id == *id) else {
            continue;
        };
        let percent = rune.tooltip.contains('%');
        match totals.iter_mut().find(|t| t.0 == rune.stat_name) {
            Some(t) => t.1 += rune.amount,
            None => totals.push((rune.stat_name.clone(), rune.amount, percent, rune.per_level)),
        }
    }
    totals
        .into_iter()
        .map(|(name, amount, percent, per_level)| {
            let n = trim_number(amount);
            let unit = if percent { "%" } else { "" };
            let text = if per_level {
                format!(
                    "{n}{unit} per level ({}{unit} at 18)",
                    trim_number(amount * 18.)
                )
            } else {
                format!("{n}{unit}")
            };
            (name, text)
        })
        .collect()
}

fn trim_number(value: f64) -> String {
    let s = format!("{value:.2}");
    s.trim_end_matches('0').trim_end_matches('.').to_owned()
}

impl ClassicPage {
    fn runes(&self, cx: &mut Context<Self>) -> AnyElement {
        let state = self.state.read(cx);
        state
            .content
            .ensure(&state.commands, ContentRequest::ClassicRunes);
        if let Some(other) = slot_state(
            &state.content.runes,
            &self.state,
            ContentRequest::ClassicRunes,
            || skeleton(px(1056.), px(470.)).into_any_element(),
        ) {
            return other;
        }
        let Slot::Ready(runes) = state.content.runes.clone() else {
            return div().into_any_element();
        };
        let query = self.rune_search.read(cx).text().trim().to_lowercase();
        let listed: Vec<&ClassicRune> = runes
            .iter()
            .filter(|r| self.rune_filter.is_none_or(|f| r.slot == f))
            .filter(|r| {
                query.is_empty()
                    || r.title.to_lowercase().contains(&query)
                    || r.tooltip.to_lowercase().contains(&query)
            })
            .collect();
        let filter_label = self.rune_filter.map_or("All Runes", |f| f.plural());
        let menu_open = self.rune_menu_open;
        let list = div()
            .id("classic-rune-list")
            .h(px(352.))
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .border_1()
            .border_color(theme::PARCHMENT_EDGE)
            .children(listed.iter().map(|rune| {
                let id = rune.id;
                let slot = rune.slot;
                let path = state.content.image(&state.commands, &rune.icon_url);
                div()
                    .id(("classic-rune", id as u64))
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(8.))
                    .min_h(px(50.))
                    .px(px(4.))
                    .border_b_1()
                    .border_color(theme::PARCHMENT_EDGE)
                    .bg(gpui::rgb(0xE8DEC1))
                    .cursor_pointer()
                    .hover(|s| s.bg(gpui::rgb(0xF4ECD6)))
                    .tooltip(crate::components::tooltip(rune.title.clone()))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let range = slot_range(slot);
                        if let Some(free) = this.rune_page[range].iter_mut().find(|s| s.is_none()) {
                            *free = Some(id);
                        }
                        cx.notify();
                    }))
                    .child(match path {
                        Some(p) => sized_img(p).size(px(32.)).flex_none().into_any_element(),
                        None => div().size(px(32.)).bg(theme::SHADE8).into_any_element(),
                    })
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(theme::META)
                            .font_weight(theme::SEMIBOLD)
                            .text_color(theme::SHADE10)
                            .child(rune.tooltip.clone()),
                    )
            }))
            .when(listed.is_empty(), |d| {
                d.child(
                    div()
                        .p(px(10.))
                        .text_size(theme::META)
                        .text_color(theme::SHADE9)
                        .child("No runes match."),
                )
            });
        let filter = div()
            .relative()
            .child(
                div()
                    .id("classic-rune-filter")
                    .flex()
                    .items_center()
                    .justify_between()
                    .w(px(120.))
                    .h(px(34.))
                    .px(px(12.))
                    .rounded(px(3.))
                    .bg(gpui::rgb(0x0F3F8C))
                    .text_size(theme::META)
                    .font_weight(theme::SEMIBOLD)
                    .text_color(theme::TEXT)
                    .cursor_pointer()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.rune_menu_open = !this.rune_menu_open;
                        cx.notify();
                    }))
                    .child(filter_label)
                    .child(icon(icons::CARET_DOWN, px(16.), theme::TEXT)),
            )
            .when(menu_open, |d| {
                let options: [Option<RuneSlot>; 5] = [
                    None,
                    Some(RuneSlot::Mark),
                    Some(RuneSlot::Seal),
                    Some(RuneSlot::Glyph),
                    Some(RuneSlot::Quintessence),
                ];
                d.child(
                    crate::components::page_popup(
                        div()
                            .absolute()
                            .top(px(36.))
                            .left_0()
                            .w(px(160.))
                            .flex()
                            .flex_col()
                            .py(px(4.))
                            .rounded(px(4.))
                            .bg(theme::SHADE7)
                            .border_1()
                            .border_color(theme::BORDER)
                            .occlude()
                            .children(options.into_iter().enumerate().map(|(i, option)| {
                                div()
                                    .id(("classic-rune-filter-option", i))
                                    .px(px(12.))
                                    .py(px(6.))
                                    .text_size(theme::META)
                                    .text_color(theme::TEXT)
                                    .cursor_pointer()
                                    .hover(|s| s.bg(theme::HOVER))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.rune_filter = option;
                                        this.rune_menu_open = false;
                                        cx.notify();
                                    }))
                                    .child(option.map_or("All Runes", |o| o.plural()))
                            })),
                    )
                    .with_priority(1),
                )
            });
        let left = div()
            .w(px(166.))
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(filter)
            .child(light_search(self.rune_search.clone(), px(30.)))
            .child(list);
        let art = |name| state.image(ImageKind::ClientAsset, name);
        let board = div()
            .relative()
            .w(px(656.))
            .h(px(437.))
            .flex_none()
            .rounded(px(4.))
            .border_1()
            .border_color(theme::PARCHMENT_EDGE)
            .bg(gpui::rgb(0xD9B36E))
            .children(art(game_art::RUNE_BOARD).map(|path| {
                sized_img(path)
                    .absolute()
                    .inset_0()
                    .size_full()
                    .rounded(px(3.))
                    .object_fit(ObjectFit::Fill)
            }))
            .children(RUNE_POSITIONS.iter().enumerate().map(|(i, &(x, y))| {
                let slot = slot_of(i);
                let quint = slot == RuneSlot::Quintessence;
                let size = if quint { 62. } else { 53. };
                let filled = self.rune_page[i];
                let rune = filled.and_then(|id| runes.iter().find(|r| r.id == id));
                let path = rune.and_then(|r| state.content.image(&state.commands, &r.icon_url));
                let base = div()
                    .id(("classic-rune-slot", i))
                    .absolute()
                    .left(px(x - size / 2.))
                    .top(px(y - size / 2.))
                    .size(px(size))
                    .flex()
                    .items_center()
                    .justify_center();
                let slot_art = art(match slot {
                    RuneSlot::Mark => game_art::RUNE_SLOTS[0],
                    RuneSlot::Seal => game_art::RUNE_SLOTS[1],
                    RuneSlot::Glyph => game_art::RUNE_SLOTS[2],
                    RuneSlot::Quintessence => game_art::QUINTESSENCE_SLOT,
                });
                let base = if let Some(path) = slot_art {
                    // The quintessence glyph has a wide glow around it.
                    let (w, h) = if quint { (116., 105.) } else { (46., 53.) };
                    base.child(
                        sized_img(path)
                            .absolute()
                            .left(px((size - w) / 2.))
                            .top(px((size - h) / 2.))
                            .w(px(w))
                            .h(px(h))
                            .when(quint && filled.is_some(), |i| i.opacity(0.5)),
                    )
                } else if quint {
                    base.rounded(px(size / 2.))
                        .bg(gpui::rgb(slot_color(slot)))
                        .border_2()
                        .border_color(gpui::rgb(0x3A2A55))
                } else {
                    // A darker hexagon behind draws the slot's 3px rim.
                    let color = gpui::Hsla::from(gpui::rgb(slot_color(slot)));
                    let rim = color.blend(gpui::black().opacity(0.45));
                    base.child(div().absolute().inset_0().child(icon(
                        icons::HEXAGON,
                        px(size),
                        rim,
                    )))
                    .child(
                        div().absolute().top(px(3.)).left(px(3.)).child(icon(
                            icons::HEXAGON,
                            px(size - 6.),
                            color,
                        )),
                    )
                };
                base.when_some(rune, |d, r| {
                    d.cursor_pointer()
                        .tooltip(crate::components::tooltip(r.title.clone()))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.rune_page[i] = None;
                            cx.notify();
                        }))
                })
                .when(filled.is_some(), |d| {
                    d.child(match path {
                        Some(p) => sized_img(p)
                            .size(px(size * 0.72))
                            .rounded(px(size))
                            .into_any_element(),
                        None => div().into_any_element(),
                    })
                })
            }))
            .child(
                div().absolute().right(px(8.)).bottom(px(8.)).child(
                    button("classic-rune-clear", "Clear Runes", ButtonStyle::Secondary)
                        .h(px(34.))
                        .bg(gpui::rgb(0xC9772E))
                        .text_color(theme::SHADE0)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.rune_page = [None; RUNE_SLOTS];
                            cx.notify();
                        })),
                ),
            );
        let totals = rune_totals(&self.rune_page, &runes);
        let stats = div()
            .flex_1()
            .flex()
            .flex_col()
            .gap(px(4.))
            .child(
                div()
                    .text_size(theme::TITLE)
                    .line_height(px(22.))
                    .font_weight(theme::BOLD)
                    .text_color(theme::SHADE10)
                    .child("Statistics"),
            )
            .when(!totals.is_empty(), |d| {
                d.child(
                    div()
                        .flex()
                        .flex_col()
                        .border_1()
                        .border_color(gpui::rgb(0xB8985F))
                        .children(totals.into_iter().enumerate().map(|(i, (name, value))| {
                            div()
                                .flex()
                                .flex_col()
                                .justify_center()
                                .min_h(px(44.))
                                .px(px(5.))
                                .py(px(3.))
                                .bg(gpui::rgb(0xD5BC8A))
                                .when(i > 0, |d| d.border_t_1().border_color(gpui::rgb(0xB8985F)))
                                .text_size(theme::LABEL)
                                .line_height(px(18.))
                                .text_color(theme::SHADE10)
                                .child(name)
                                .child(
                                    div()
                                        .text_size(theme::BODY)
                                        .font_weight(theme::SEMIBOLD)
                                        .child(value),
                                )
                        })),
                )
            });
        parchment()
            .child(
                div()
                    .flex()
                    .gap(px(6.))
                    .child(left)
                    .child(board)
                    .child(stats),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_words_are_shortened() {
        // Every character is 8px wide, so eight fit.
        let label = |name| cell_label(name, px(64.), |t| px(8. * t.chars().count() as f32));
        assert_eq!(label("Madred's Bloodrazor"), "Madred's Blood...");
        assert_eq!(label("Infinity Edge"), "Infinity Edge");
        assert_eq!(cell_label("Edge", px(1.), |_| px(9.)), "Edge");
    }

    #[test]
    fn rune_totals_add_up() {
        let rune = |id, stat: &str, tip: &str, amount, per_level| ClassicRune {
            id,
            slot: RuneSlot::Mark,
            title: String::new(),
            tooltip: tip.to_owned(),
            stat_name: stat.to_owned(),
            amount,
            per_level,
            low_quality: false,
            icon_url: String::new(),
        };
        let runes = vec![
            rune(1, "Attack Speed", "+1.75% Attack Speed", 1.75, false),
            rune(2, "Armor", "+0.1 Armor per level", 0.1, true),
        ];
        let page = [Some(1), Some(1), Some(2), None];
        assert_eq!(
            rune_totals(&page, &runes),
            vec![
                ("Attack Speed".to_owned(), "3.5%".to_owned()),
                ("Armor".to_owned(), "0.1 per level (1.8 at 18)".to_owned()),
            ]
        );
    }

    #[test]
    fn rune_slots_cover_the_page() {
        assert_eq!(slot_range(RuneSlot::Quintessence).end, RUNE_SLOTS);
        assert_eq!(slot_of(8), RuneSlot::Mark);
        assert_eq!(slot_of(27), RuneSlot::Quintessence);
    }
}
