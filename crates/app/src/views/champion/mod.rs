//! A champion's page (docs/UI_REFERENCE.md "Champion page"): the page
//! header, the tab row and the tab's content.
//!
//! - Header: breadcrumb, portrait with the tier badge, two-tone title,
//!   description and the data source line.
//! - Tabs: Build, ARAM Mayhem, Classic, ARAM, URF (greyed out while Blitz.gg
//!   has no URF data), Arena, Pro Builds, One Tricks, Counters, Synergies,
//!   Abilities. Every tab is a [`ChampionTab`] route, so back and forward
//!   work across tabs.
//! - Data: each block asks `AppState::champion_part` for one
//!   [`PartKey`]. The first ask sends `Command::LoadChampionPart`; the
//!   block shows a skeleton until the answer arrives and an error with
//!   Retry when it fails.
//!
//! The tabs live in submodules: [`build`] (Build, ARAM, URF, ARAM Mayhem
//! and the item tables), [`modes`] (ARAM Mayhem augments, Arena and League
//! Classic) and [`lists`] (Pro Builds, One Tricks, Counters, Synergies and
//! Abilities).

mod build;
mod lists;
mod modes;

use crate::format::display_patch;
use std::rc::Rc;

use gpui::{
    AnchoredPositionMode, AnyElement, App, Context, Div, ElementId, Entity, IntoElement,
    MouseButton, Render, Rgba, SharedString, Stateful, Subscription, Window, anchored, div, point,
    prelude::*, px,
};
use rl_engine::blitz::{BuildTier, RankFilter};
use rl_engine::blitz::{PageStats, Queue};
use rl_engine::builds::{blitz_grade, stats_role};
use rl_engine::ddragon::{ChampionDetail, ImageKind};
use rl_engine::stats::{Role, TierGrade};
use rl_engine::{BuildSource, ChampionPart, PartKey, PartRequest};

use crate::assets::icons;
use crate::components::{
    TextInput, TextInputEvent, card, champion_icon, dashed_bar, delayed, dropdown_button,
    empty_state, error_state, icon, item_icon, rank_filter_emblem, role_name, role_segmented,
    rounded_image, skeleton, stat_cell, stat_strip, stat_value, tabular,
};
use crate::format::{format_count, format_percent};
use crate::state::{AppState, PartState};
use crate::theme;
use crate::views::build_widget::IndexHandler;
use crate::views::{ChampionTab, GameMode, Page};

/// The five lane roles for the role filters.
const ROLES: [Option<Role>; 5] = [
    Some(Role::Top),
    Some(Role::Jungle),
    Some(Role::Middle),
    Some(Role::Bottom),
    Some(Role::Utility),
];

/// The tab row, in order.
const TABS: [(&str, ChampionTab); 11] = [
    ("Build", ChampionTab::Build(GameMode::Ranked)),
    ("ARAM Mayhem", ChampionTab::Build(GameMode::AramMayhem)),
    ("Classic", ChampionTab::Build(GameMode::LeagueClassic)),
    ("ARAM", ChampionTab::Build(GameMode::Aram)),
    ("URF", ChampionTab::Build(GameMode::Urf)),
    ("Arena", ChampionTab::Build(GameMode::Arena)),
    ("Pro Builds", ChampionTab::ProBuilds),
    ("One Tricks", ChampionTab::OneTricks),
    ("Counters", ChampionTab::Counters),
    ("Synergies", ChampionTab::Synergies),
    ("Abilities", ChampionTab::Abilities),
];

/// Gap between the page's blocks.
const BLOCK_GAP: f32 = 20.;

/// Which open menu, if any.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Menu {
    Rank,
    Matchup,
}

/// Which build the build card shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Shown {
    /// A build variant, by index into the variant list.
    Variant(usize),
    /// A one-trick build, by index.
    Otp(usize),
    /// A pro match's build, by index.
    Pro(usize),
}

/// Page-local UI state. Reset when the champion, role or tab changes.
#[derive(Debug, Clone)]
struct Ui {
    shown: Shown,
    /// Variant sort: 0 Best, 1 Win Rate, 2 Common.
    sort: usize,
    /// The crown button's pick: Master+ builds or not. `None` follows the
    /// rank filter.
    high_elo: Option<bool>,
    keystone: usize,
    matchup: Option<i64>,
    menu: Option<Menu>,
    /// Item Builder: the chosen items so far.
    builder: Vec<i64>,
    /// Hide items picked in under 1% of games.
    min_pick_rate: bool,
    /// Item performance sort: column and descending.
    item_sort: (usize, bool),
    laning_only: bool,
    ally: Role,
    ability: usize,
    all_augments: bool,
    classic_build: usize,
    /// One-tricks sort: column and descending.
    otp_sort: (usize, bool),
}

impl Default for Ui {
    fn default() -> Self {
        Ui {
            shown: Shown::Variant(0),
            sort: 0,
            high_elo: None,
            keystone: 0,
            matchup: None,
            menu: None,
            builder: Vec::new(),
            min_pick_rate: true,
            item_sort: (4, true),
            laning_only: false,
            ally: Role::Jungle,
            ability: 1,
            all_augments: false,
            classic_build: 0,
            otp_sort: (3, true),
        }
    }
}

/// The champion page.
pub struct ChampionPage {
    state: Entity<AppState>,
    _observe: Subscription,
    ui: Ui,
    /// Champion, role and tab the UI state belongs to.
    key: Option<(i64, Option<Role>, ChampionTab)>,
    search: Entity<TextInput>,
    _search_events: Subscription,
}

/// What every block of the page needs: the state, the champion and role.
pub(super) struct Ctx<'a> {
    state: &'a AppState,
    entity: Entity<AppState>,
    id: i64,
    role: Option<Role>,
    /// Rank the builds are asked for: the rank filter, unless the crown
    /// button picked another build pool.
    build_rank: RankFilter,
    name: String,
    detail: Option<&'a ChampionDetail>,
    /// Width of the window.
    viewport: gpui::Pixels,
}

impl<'a> Ctx<'a> {
    /// A part for this champion and role.
    fn part(&self, key: PartKey) -> PartState {
        self.state.champion_part(self.request(key))
    }

    fn request(&self, key: PartKey) -> PartRequest {
        PartRequest {
            champion_id: self.id,
            role: self.role,
            key,
            rank: match key {
                PartKey::Builds { .. } => self.build_rank,
                _ => self.state.meta_rank,
            },
        }
        .normalized()
    }

    /// Renders a part: `loading` while it loads, an error with Retry when
    /// it failed, and `ready` with the answer. `loading` is built only while
    /// the part loads: a skeleton marks the page as loading when built.
    fn show(
        &self,
        key: PartKey,
        loading: impl FnOnce() -> Div,
        ready: impl FnOnce(&ChampionPart) -> Div,
    ) -> Div {
        match self.part(key) {
            PartState::Loading => div().child(delayed("part-loading", loading())),
            PartState::Ready(part, _) => ready(&part),
            PartState::Failed(e) => card().child(self.error(key, e)),
        }
    }

    /// The error state of a part, with a Retry button.
    fn error(&self, key: PartKey, message: String) -> Div {
        let entity = self.entity.clone();
        let request = self.request(key);
        error_state(
            ElementId::Name(format!("champion-retry-{key:?}").into()),
            message,
            move |_, _, cx| {
                entity.update(cx, |state, cx| state.retry_champion_part(request, cx));
            },
        )
    }

    /// Ranked stats of the shown role, when loaded.
    fn ranked_stats(&self) -> Option<PageStats> {
        let PartState::Ready(part, _) = self.part(PartKey::Stats(Queue::RankedSolo)) else {
            return None;
        };
        let ChampionPart::Stats(rows) = &*part else {
            return None;
        };
        let role = self.role;
        rows.iter()
            .find(|r| role.is_some() && r.stats.role.map(stats_role) == role)
            .or_else(|| rows.iter().find(|r| r.stats.is_most_popular_role))
            .or(rows.first())
            .cloned()
    }

    fn champion_image(&self, id: i64) -> Option<std::path::PathBuf> {
        self.state.champion_image(id)
    }

    fn champion_name(&self, id: i64) -> String {
        self.state
            .champion_name(id)
            .map_or_else(|| format!("Champion {id}"), str::to_owned)
    }

    /// Icons of Q, W, E and R from Data Dragon, when the detail is loaded.
    fn ability_icons(&self) -> Option<crate::views::build_widget::AbilityIcons> {
        let detail = self.detail?;
        let icon = |i: usize| {
            detail
                .spells
                .get(i)
                .and_then(|s| self.state.image(ImageKind::Spell, &s.image.full))
        };
        let passive = self
            .state
            .image(ImageKind::Passive, &detail.passive.image.full);
        Some([icon(0), icon(1), icon(2), icon(3), passive])
    }

    /// The rank filter label ("Emerald+") of the statistics.
    fn rank_label(&self) -> &'static str {
        self.state.meta_rank.label()
    }

    /// Label and emblem of the build pool used for the rank filter. The
    /// data API has Platinum+ and Master+ builds only.
    fn build_pool(&self) -> (&'static str, &'static str) {
        match BuildTier::for_rank(self.build_rank) {
            BuildTier::Standard => ("Platinum+", "PLATINUM"),
            BuildTier::Pro => ("Master+", "MASTER"),
        }
    }
}

impl ChampionPage {
    /// Creates the page. Called once by `Pages::new`.
    pub fn new(state: Entity<AppState>, cx: &mut Context<Self>) -> Self {
        let _observe = cx.observe(&state, |_, _, cx| cx.notify());
        let search = cx.new(|cx| TextInput::new("Search Champions", cx));
        let _search_events = cx.subscribe(&search, |_, _, event, cx| {
            if matches!(event, TextInputEvent::Changed) {
                cx.notify();
            }
        });
        // Demo only: `RIFTLIGHT_DEMO_STATE=rank-menu` opens the rank menu.
        let demo_menu = (crate::demo::enabled()
            && std::env::var("RIFTLIGHT_DEMO_STATE").is_ok_and(|s| s == "rank-menu"))
        .then_some(Menu::Rank);
        ChampionPage {
            state,
            _observe,
            ui: Ui {
                menu: demo_menu,
                ..Ui::default()
            },
            key: None,
            search,
            _search_events,
        }
    }

    /// Switches the tab through navigation, so back and forward work.
    fn go(&mut self, tab: ChampionTab, cx: &mut Context<Self>) {
        self.state
            .update(cx, |state, cx| state.navigate(Page::Champion(tab), cx));
    }

    /// Opens the same champion in another role on the current tab.
    fn switch_role(&mut self, champion_id: i64, role: Role, cx: &mut Context<Self>) {
        let tab = self
            .state
            .read(cx)
            .route(|p| match p {
                Page::Champion(tab) => Some(tab),
                _ => None,
            })
            .unwrap_or(ChampionTab::Build(GameMode::Ranked));
        self.state.update(cx, |state, cx| {
            state.open_champion_on(champion_id, Some(role), tab, cx)
        });
    }

    fn set_rank(&mut self, rank: RankFilter, cx: &mut Context<Self>) {
        self.ui.menu = None;
        self.ui.high_elo = None;
        self.state.update(cx, |state, cx| {
            let region = state.meta_region;
            state.set_meta_filters(rank, region, cx)
        });
    }

    /// A click handler that updates the UI state and re-renders.
    fn on<E: ?Sized + 'static>(
        cx: &Context<Self>,
        f: impl Fn(&mut Ui) + 'static,
    ) -> impl Fn(&E, &mut Window, &mut App) + 'static {
        cx.listener(move |page, _: &E, _, cx| {
            f(&mut page.ui);
            cx.notify();
        })
    }

    /// An index handler that updates the UI state and re-renders.
    fn on_index(cx: &Context<Self>, f: impl Fn(&mut Ui, usize) + 'static) -> IndexHandler {
        let page = cx.weak_entity();
        Rc::new(move |i, _, cx| {
            page.update(cx, |page, cx| {
                f(&mut page.ui, i);
                cx.notify();
            })
            .ok();
        })
    }

    // ------------------------------------------------------------ header

    fn header(&self, ctx: &Ctx, tab: ChampionTab) -> Div {
        let name = &ctx.name;
        let role = ctx.role.map(|r| role_name(Some(r))).unwrap_or("");
        let rank = ctx.rank_label();
        let stats = ctx.ranked_stats();
        let patch = stats
            .as_ref()
            .map(|s| s.stats.patch.clone())
            .or_else(|| ctx.state.patch())
            .map(|p| display_patch(&p))
            .unwrap_or_default();
        let (crumb, rest, description) = match tab {
            ChampionTab::Build(GameMode::Ranked) | ChampionTab::ItemBuilder => (
                format!("{name} {role} Build"),
                format!(" {role} Build, Runes, Items, and Stats - Patch {patch} ({rank})"),
                format!(
                    "Recommended {name} {role} runes, items, skill order, and build stats for \
                     {rank} on Patch {patch}."
                ),
            ),
            ChampionTab::Build(GameMode::AramMayhem) => (
                format!("{name} ARAM Mayhem"),
                " ARAM Mayhem Build, Augments, Items, and Stats".to_owned(),
                format!("{name} ARAM Mayhem highest win rate build, augments, items and stats."),
            ),
            ChampionTab::Build(GameMode::LeagueClassic) => (
                format!("{name} Classic"),
                format!(" League Classic Builds, Runes, Masteries, and Abilities - Patch {patch}"),
                format!(
                    "{name} builds, item paths, runes, masteries, skill order, and abilities \
                     for League Classic."
                ),
            ),
            ChampionTab::Build(GameMode::Aram) => (
                format!("{name} ARAM"),
                format!(" ARAM Build, Runes, Items, and Stats for Patch {patch}"),
                format!("{name} ARAM highest win rate build, runes, stats, and abilities."),
            ),
            ChampionTab::Build(GameMode::Urf) => (
                format!("{name} URF"),
                format!(" URF Build, Runes, Items, and Stats for Patch {patch}"),
                format!("{name} URF highest win rate build, runes, stats, and abilities."),
            ),
            ChampionTab::Build(GameMode::Arena | GameMode::Arena3v3) => (
                format!("{name} Arena"),
                " Arena Build, Augments, Prismatics, and Stats".to_owned(),
                format!("{name} Arena highest win rate build, augments, prismatics, and stats."),
            ),
            ChampionTab::ProBuilds => (
                format!("{name} Pro Builds"),
                format!(
                    " Pro Builds for {}",
                    if role.is_empty() { "All Roles" } else { role }
                ),
                format!("{name} builds, runes and items from recent games of pro players."),
            ),
            ChampionTab::OneTricks => (
                format!("{name} One Tricks"),
                " OTP Builds, Runes, Items, and Stats".to_owned(),
                format!(
                    "{name} players that have one-tricked their way to the top of the ranked \
                     ladder."
                ),
            ),
            ChampionTab::Counters => (
                format!("{name} Counters"),
                format!(" {role} Counters for {rank}"),
                format!("{name} {role} counters, matchups, and head-to-head stats."),
            ),
            ChampionTab::Synergies => (
                format!("{name} Synergies"),
                format!(" {role} Synergies for {rank}"),
                format!(
                    "{name} {role} + {} synergies and duo pairings for ranked.",
                    role_name(Some(self.ui.ally))
                ),
            ),
            ChampionTab::Abilities => (
                format!("{name} Abilities"),
                " Abilities, Skill Order, and Ability Details".to_owned(),
                format!("{name} ability descriptions, cooldowns, costs and ranges."),
            ),
        };
        let blitz = ctx.state.settings.build_source == BuildSource::Blitz;
        let grade = stats
            .as_ref()
            .and_then(|s| s.stats.tier)
            .map(|t| blitz_grade(Some(t)));
        crate::components::PageHeader::new(name.clone())
            .title_rest(rest.trim_start().to_owned())
            .breadcrumb(format!("League of Legends / Champions / {crumb}"))
            .portrait(header_portrait(ctx.champion_image(ctx.id), name, grade))
            .description(description)
            .updated(if blitz {
                match ctx.part(PartKey::Stats(Queue::RankedSolo)) {
                    PartState::Ready(_, at) => crate::views::stats_common::updated_text(at),
                    _ => String::new(),
                }
            } else {
                "Choose Blitz.gg as the build source in Settings for this page's data.".to_owned()
            })
            .pipe(|h| div().w_full().child(h))
    }

    /// The tab row; URF is greyed out and inert while it has no data.
    fn tab_row(&self, ctx: &Ctx, tab: ChampionTab, cx: &Context<Self>) -> Div {
        let urf_available = match ctx.part(PartKey::Stats(Queue::Urf)) {
            PartState::Ready(part, _) => {
                matches!(&*part, ChampionPart::Stats(rows) if !rows.is_empty())
            }
            _ => false,
        };
        let active_tab = match tab {
            ChampionTab::ItemBuilder => ChampionTab::Build(GameMode::Ranked),
            ChampionTab::Build(GameMode::Arena3v3) => ChampionTab::Build(GameMode::Arena),
            other => other,
        };
        div()
            .flex()
            .flex_wrap()
            .h(px(40.))
            .border_b_1()
            .border_color(theme::SHADE6)
            .children(TABS.iter().enumerate().map(|(i, &(label, target))| {
                let active = target == active_tab;
                let disabled = target == ChampionTab::Build(GameMode::Urf) && !urf_available;
                div()
                    .id(("champion-tab", i))
                    .relative()
                    .h_full()
                    .flex()
                    .items_center()
                    .px(theme::SPACE_3)
                    .text_size(theme::TAB)
                    .font_weight(if active {
                        theme::SEMIBOLD
                    } else {
                        theme::MEDIUM
                    })
                    .text_color(if active {
                        theme::TEXT
                    } else if disabled {
                        theme::SHADE4
                    } else {
                        theme::TEXT_SECONDARY
                    })
                    .when(!disabled && !active, |d| {
                        d.cursor_pointer()
                            .hover(|s| s.text_color(theme::TEXT))
                            .on_click(cx.listener(move |page, _, _, cx| page.go(target, cx)))
                    })
                    .when(disabled, |d| {
                        d.tooltip(crate::components::tooltip("No URF data right now"))
                    })
                    .child(label)
                    .when(active, |d| {
                        d.child(
                            div()
                                .absolute()
                                .left_0()
                                .right_0()
                                .bottom(px(-1.))
                                .flex()
                                .justify_center()
                                .child(
                                    div().w(px(22.)).h(px(3.)).rounded(px(2.)).bg(theme::ACCENT),
                                ),
                        )
                    })
            }))
    }

    // ------------------------------------------------------------ filters

    /// The role group; picking a role reopens the champion in that role.
    fn role_filter(&self, ctx: &Ctx, cx: &Context<Self>) -> Div {
        self.role_filter_of(ctx, &ROLES, cx)
    }

    /// [`Self::role_filter`] with only `roles`.
    fn role_filter_of(&self, ctx: &Ctx, roles: &[Option<Role>], cx: &Context<Self>) -> Div {
        let page = cx.weak_entity();
        let id = ctx.id;
        role_segmented("champion-role", roles, ctx.role, move |role, _, cx| {
            if let Some(role) = role {
                page.update(cx, |page, cx| page.switch_role(id, role, cx))
                    .ok();
            }
        })
    }

    /// The rank filter dropdown, shared with the stats tables. Ranked
    /// statistics use it as is; builds come from the closest build pool.
    fn rank_filter(&self, ctx: &Ctx, cx: &Context<Self>) -> Div {
        let current = ctx.state.meta_rank;
        let options = RankFilter::ALL;
        let items = options
            .iter()
            .map(|&rank| {
                (
                    Some(
                        rank_filter_emblem(rank.emblem(), rank.label(), px(20.)).into_any_element(),
                    ),
                    SharedString::from(rank.label()),
                    rank == current,
                )
            })
            .collect();
        let page = cx.weak_entity();
        self.menu_dropdown(
            Menu::Rank,
            "champion-rank",
            Some(rank_filter_emblem(current.emblem(), current.label(), px(20.)).into_any_element()),
            current.label().into(),
            px(144.),
            items,
            Rc::new(move |i, _, cx| {
                if let Some(&rank) = options.get(i) {
                    page.update(cx, |page, cx| page.set_rank(rank, cx)).ok();
                }
            }),
            cx,
        )
    }

    /// "World": the only region the data covers.
    fn region_filter(&self) -> Stateful<Div> {
        dropdown_button(
            "champion-region",
            Some(icon(icons::GLOBE, px(18.), theme::TEXT).into_any_element()),
            "World",
        )
        .min_w(px(124.))
        .tooltip(crate::components::tooltip("Statistics from every region"))
    }

    /// A dropdown with a menu of `items` (leading element, label,
    /// selected). `on_pick` gets the clicked index.
    #[allow(clippy::too_many_arguments)]
    fn menu_dropdown(
        &self,
        menu: Menu,
        id: &'static str,
        leading: Option<AnyElement>,
        label: SharedString,
        width: gpui::Pixels,
        items: Vec<(Option<AnyElement>, SharedString, bool)>,
        on_pick: IndexHandler,
        cx: &Context<Self>,
    ) -> Div {
        let open = self.ui.menu == Some(menu);
        let trigger = dropdown_button(id, leading, label)
            .min_w(width)
            .on_click(Self::on(cx, move |ui| {
                ui.menu = if ui.menu == Some(menu) {
                    None
                } else {
                    Some(menu)
                };
            }));
        let list = div()
            .id(SharedString::from(format!("{id}-menu")))
            .min_w(width.max(px(180.)))
            .max_h(px(460.))
            .overflow_y_scroll()
            .occlude()
            .p(theme::SPACE_1)
            .bg(theme::RAISED)
            .border_1()
            .border_color(theme::SHADE4)
            .rounded(theme::RADIUS_SMALL)
            .children(
                items
                    .into_iter()
                    .enumerate()
                    .map(|(i, (leading, label, selected))| {
                        let on_pick = on_pick.clone();
                        let page = cx.weak_entity();
                        div()
                            .id(ElementId::named_usize(format!("{id}-option"), i))
                            .flex()
                            .items_center()
                            .gap(theme::SPACE_2)
                            .h(px(32.))
                            .px(theme::SPACE_2)
                            .rounded(px(4.))
                            .text_size(theme::LABEL)
                            .cursor_pointer()
                            .text_color(if selected {
                                theme::TEXT
                            } else {
                                theme::TEXT_SECONDARY
                            })
                            .when(selected, |d| d.bg(theme::HOVER))
                            .hover(|s| s.bg(theme::HOVER).text_color(theme::TEXT))
                            // Mouse down, not click: the outside handler closes the
                            // menu on the same mouse down.
                            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                                page.update(cx, |page, cx| {
                                    page.ui.menu = None;
                                    cx.notify();
                                })
                                .ok();
                                on_pick(i, window, cx);
                            })
                            .children(leading)
                            .child(label)
                    }),
            );
        div().relative().child(trigger).when(open, |d| {
            d.on_mouse_down_out(cx.listener(move |page, _, _, cx| {
                if page.ui.menu == Some(menu) {
                    page.ui.menu = None;
                    cx.notify();
                }
            }))
            .child(crate::components::page_popup(
                anchored()
                    .position_mode(AnchoredPositionMode::Local)
                    .position(point(px(0.), theme::CONTROL_HEIGHT + theme::SPACE_1))
                    .snap_to_window_with_margin(theme::SPACE_2)
                    .child(list),
            ))
        })
    }
}

impl Render for ChampionPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (tab, selected, view_role) = {
            let state = self.state.read(cx);
            let tab = state
                .route(|p| match p {
                    Page::Champion(tab) => Some(tab),
                    _ => None,
                })
                .unwrap_or(ChampionTab::Build(GameMode::Ranked));
            let view_role = state.champion.build.as_ref().and_then(|v| {
                state
                    .champion
                    .selected
                    .filter(|(id, _)| *id == v.champion_id)
                    .and(v.role)
            });
            (tab, state.champion.selected, view_role)
        };
        let Some((id, requested_role)) = selected else {
            return div().child(card().child(empty_state(
                "Pick a champion from the tier list or the search to see its page.",
            )));
        };
        let role = requested_role.or(view_role);
        let key = (id, role, tab);
        // The hidden copy of the next tab (see `AppState::route`) leaves the
        // filters and menus alone; they reset when the tab goes on screen.
        if !crate::components::drawing_hidden() {
            if self
                .key
                .is_some_and(|(kid, krole, _)| kid != id || krole != role)
            {
                self.ui = Ui::default();
            } else if let Some((_, _, old_tab)) = self.key
                && old_tab != tab
            {
                let keep = self.ui.clone();
                self.ui = Ui {
                    ally: keep.ally,
                    min_pick_rate: keep.min_pick_rate,
                    ..Ui::default()
                };
            }
            self.key = Some(key);
        }

        let state = self.state.read(cx);
        let detail = state
            .champion
            .build
            .as_ref()
            .filter(|v| v.champion_id == id)
            .and_then(|v| v.detail.as_deref());
        let ctx = Ctx {
            state,
            entity: self.state.clone(),
            id,
            role,
            build_rank: build_rank(state.meta_rank, self.ui.high_elo),
            name: state
                .champion_name(id)
                .map_or_else(|| format!("Champion {id}"), str::to_owned),
            detail,
            viewport: window.viewport_size().width,
        };
        let content = match tab {
            ChampionTab::Build(GameMode::Ranked) => self.ranked_build(&ctx, false, cx),
            ChampionTab::ItemBuilder => self.ranked_build(&ctx, true, cx),
            ChampionTab::Build(GameMode::Aram) => self.queue_build(&ctx, Queue::Aram, cx),
            ChampionTab::Build(GameMode::Urf) => self.queue_build(&ctx, Queue::Urf, cx),
            ChampionTab::Build(GameMode::AramMayhem) => self.mayhem(&ctx, cx),
            ChampionTab::Build(GameMode::Arena | GameMode::Arena3v3) => self.arena(&ctx, cx),
            ChampionTab::Build(GameMode::LeagueClassic) => self.classic(&ctx, cx),
            ChampionTab::ProBuilds => self.pro_builds(&ctx, cx),
            ChampionTab::OneTricks => self.one_tricks(&ctx, cx),
            ChampionTab::Counters => self.counters(&ctx, cx),
            ChampionTab::Synergies => self.synergies(&ctx, cx),
            ChampionTab::Abilities => self.abilities(&ctx, cx),
        };
        div()
            .flex()
            .flex_col()
            .gap(px(BLOCK_GAP))
            .pb(theme::SPACE_6)
            .mt(crate::demo::profile::scroll_margin())
            .child(self.header(&ctx, tab))
            .child(self.tab_row(&ctx, tab, cx))
            .child(content)
    }
}

// ---------------------------------------------------------------- pieces

/// The rank to ask builds for. `high_elo` moves between the Master+ and
/// the Platinum+ build pool; a rank already in the picked pool stays.
fn build_rank(rank: RankFilter, high_elo: Option<bool>) -> RankFilter {
    let pro = BuildTier::for_rank(rank) == BuildTier::Pro;
    match high_elo {
        Some(true) if !pro => RankFilter::MasterPlus,
        Some(false) if pro => RankFilter::PlatinumPlus,
        _ => rank,
    }
}

/// Small extension to chain a closure on an element.
trait Pipe: Sized {
    fn pipe<R>(self, f: impl FnOnce(Self) -> R) -> R {
        f(self)
    }
}

impl<T> Pipe for T {}

/// A 68px champion portrait with a tier-colored frame and the tier shield
/// over its bottom edge.
fn header_portrait(path: Option<std::path::PathBuf>, name: &str, grade: Option<TierGrade>) -> Div {
    let frame = grade.map_or(theme::BORDER, theme::tier_color);
    div()
        .relative()
        .flex_none()
        .size(px(68.))
        .child(
            div()
                .size_full()
                .rounded(px(14.))
                .border_2()
                .border_color(frame)
                .overflow_hidden()
                .child(rounded_image(path, name, px(64.), px(12.))),
        )
        .when_some(grade, |d, grade| {
            d.child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .bottom(px(-9.))
                    .flex()
                    .justify_center()
                    .child(tier_shield(grade, px(16.))),
            )
        })
}

/// An ability icon with its key letter in a 20px tab in the top left
/// corner. The selected one has a blue tab and frame.
fn ability_icon(
    path: Option<std::path::PathBuf>,
    key: &'static str,
    size: gpui::Pixels,
    selected: bool,
) -> Div {
    div()
        .relative()
        .size(size)
        .child(item_icon(path, size))
        .child(
            div()
                .absolute()
                .top_0()
                .left_0()
                .size(px(20.))
                .flex()
                .items_center()
                .justify_center()
                .rounded_tl(px(4.))
                .rounded_br(px(4.))
                .bg(if selected {
                    theme::AP
                } else {
                    theme::alpha(theme::SHADE10, 0.8)
                })
                .text_size(theme::BODY)
                .font_weight(theme::BOLD)
                .text_color(theme::TEXT)
                .child(key),
        )
        .when(selected, |d| {
            d.child(
                div()
                    .absolute()
                    .inset_0()
                    .rounded(px(4.))
                    .border_2()
                    .border_color(theme::AP),
            )
        })
}

/// A player picture for one-trick and pro rows: a `size` rounded square
/// with a 2px `frame` and the region tag ("KR", "EUW") in its bottom right
/// corner, on the frame's color.
fn player_avatar(
    path: Option<std::path::PathBuf>,
    name: &str,
    region: &str,
    size: gpui::Pixels,
    frame: Rgba,
) -> Div {
    let tag = region
        .trim_end_matches(|c: char| c.is_ascii_digit())
        .to_ascii_uppercase();
    div()
        .relative()
        .flex_none()
        .size(size)
        .child(
            div()
                .size_full()
                .rounded(px(6.))
                .border_2()
                .border_color(frame)
                .overflow_hidden()
                .child(champion_icon(path, name, size - px(4.))),
        )
        .when(!tag.is_empty(), |d| {
            d.child(
                div()
                    .absolute()
                    .bottom_0()
                    .right_0()
                    .px(px(6.))
                    .rounded_tl(px(6.))
                    .rounded_br(px(6.))
                    .bg(frame)
                    .text_size(px(9.))
                    .line_height(px(12.))
                    .font_weight(theme::BOLD)
                    .text_color(theme::SHADE10)
                    .child(tag),
            )
        })
}

/// The tier shield (the shared one from `stats_common`), `size` wide.
fn tier_shield(grade: TierGrade, size: gpui::Pixels) -> Div {
    crate::views::stats_common::tier_shield(grade, size / px(1.))
}

/// A tier shield from a Blitz.gg tier number, or a dash without one.
fn tier_cell(tier: Option<u8>, size: gpui::Pixels) -> AnyElement {
    match tier {
        Some(tier) => tier_shield(blitz_grade(Some(tier)), size).into_any_element(),
        None => hint_dash().into_any_element(),
    }
}

/// "Patch: 26.23" in `body` secondary, as in the filter rows.
fn patch_label(patch: &str) -> Div {
    div()
        .px(theme::SPACE_1)
        .text_size(theme::BODY)
        .font_weight(theme::MEDIUM)
        .text_color(theme::TEXT_SECONDARY)
        .child(format!("Patch: {}", display_patch(patch)))
}

/// "--" in the hint color, for a value with no data.
fn hint_dash() -> Div {
    div()
        .text_size(theme::BODY)
        .text_color(theme::TEXT_HINT)
        .child("--")
}

/// A filter row: controls in a wrapping row with 8px gaps.
fn filter_row() -> Div {
    div().flex().flex_wrap().items_center().gap(theme::SPACE_2)
}

/// A centered table value in `color`, with a six-dash micro bar in `bar`
/// near the bottom of the row. Each column has its own bar color.
fn value_with_bar(text: String, color: Rgba, fraction: f32, bar: Rgba) -> AnyElement {
    over_bar(
        tabular(div())
            .text_size(theme::BODY)
            .font_weight(theme::SEMIBOLD)
            .text_color(color)
            .child(text),
        fraction,
        bar,
    )
}

/// `value` in the middle of a table row, over a micro bar 5px above the
/// row's divider.
fn over_bar(value: impl IntoElement, fraction: f32, bar: Rgba) -> AnyElement {
    div()
        .relative()
        .h(theme::TABLE_ROW_HEIGHT - px(1.))
        .w_full()
        .flex()
        .items_center()
        .justify_center()
        .child(value)
        .child(
            div()
                .absolute()
                .left_0()
                .right_0()
                .bottom(px(5.))
                .flex()
                .justify_center()
                .child(dashed_bar(fraction, bar)),
        )
        .into_any_element()
}

/// Skeleton of a stat strip with `cells` cells.
fn strip_skeleton(cells: usize) -> Div {
    stat_strip((0..cells).map(|_| {
        div()
            .flex_1()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(theme::SPACE_2)
            .child(skeleton(px(48.), px(10.)))
            .child(skeleton(px(64.), px(22.)))
            .into_any_element()
    }))
}

/// Skeleton of a card `height` tall.
fn block_skeleton(height: f32) -> Div {
    card().child(skeleton(px(240.), px(14.))).child(
        div()
            .mt(theme::SPACE_3)
            .w_full()
            .h(px(height))
            .bg(theme::RAISED)
            .rounded(theme::RADIUS_SMALL),
    )
}

/// A stat strip value with a caret, a sign and the gain or loss color.
fn signed_value(delta: f64, suffix: &str) -> Div {
    let up = delta >= 0.;
    let color = if up { theme::STAT_GAIN } else { theme::LOSS };
    let sign = if up { "+" } else { "" };
    div()
        .flex()
        .items_center()
        .gap(theme::SPACE_2)
        .child(icon(icons::CHEVRON_UP, px(18.), color).when(!up, |s| {
            s.with_transformation(gpui::Transformation::rotate(gpui::radians(
                std::f32::consts::PI,
            )))
        }))
        .child(stat_value(
            format!("{sign}{:.1}{suffix}", delta * 100.),
            color,
        ))
}

/// The ranked stat strip: Tier, Win Rate, Win Rate Change, Pick rate, Ban
/// rate, Lane WR, Matches.
fn ranked_strip(stats: &PageStats) -> Div {
    let s = &stats.stats;
    let change = stats.previous.as_ref().map(|p| s.win_rate - p.win_rate);
    stat_strip([
        stat_cell("Tier", tier_cell(s.tier, px(24.))),
        stat_cell(
            "Win Rate",
            stat_value(
                format_percent(s.win_rate),
                if s.win_rate >= 0.5 {
                    theme::WIN
                } else {
                    theme::LOSS
                },
            ),
        ),
        stat_cell(
            "Win Rate Change",
            match change {
                Some(delta) => signed_value(delta, "%").into_any_element(),
                None => hint_dash().into_any_element(),
            },
        ),
        stat_cell(
            "Pick rate",
            stat_value(format_percent(s.pick_rate), theme::TEXT),
        ),
        stat_cell(
            "Ban rate",
            stat_value(format_percent(s.ban_rate), theme::TEXT),
        ),
        stat_cell(
            "Lane WR",
            match stats.lane_win_rate {
                Some(wr) => stat_value(format_percent(wr), theme::TEXT).into_any_element(),
                None => hint_dash().into_any_element(),
            },
        ),
        stat_cell("Matches", stat_value(format_count(s.games), theme::TEXT)),
    ])
}

/// The ARAM and URF stat strip: Tier, Win rate, Pick rate, Matches.
fn queue_strip(stats: &PageStats) -> Div {
    let s = &stats.stats;
    stat_strip([
        stat_cell("Tier", tier_cell(s.tier, px(24.))),
        stat_cell(
            "Win rate",
            stat_value(format_percent(s.win_rate), theme::TEXT),
        ),
        stat_cell(
            "Pick rate",
            stat_value(format_percent(s.pick_rate), theme::TEXT),
        ),
        stat_cell("Matches", stat_value(format_count(s.games), theme::TEXT)),
    ])
}

/// Time since a Unix millisecond timestamp ("7 days ago", "last month").
fn time_ago(timestamp_ms: i64) -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(0));
    let days = (now - timestamp_ms).max(0) / 86_400_000;
    match days {
        0 => "today".to_owned(),
        1 => "yesterday".to_owned(),
        2..=29 => format!("{days} days ago"),
        30..=59 => "last month".to_owned(),
        60..=364 => format!("{} months ago", days / 30),
        _ => format!("{} years ago", days / 365),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crown_switches_the_build_pool() {
        use RankFilter::{Challenger, Emerald, MasterPlus, PlatinumPlus};
        assert_eq!(build_rank(Emerald, None), Emerald);
        assert_eq!(build_rank(Emerald, Some(false)), Emerald);
        assert_eq!(build_rank(Emerald, Some(true)), MasterPlus);
        assert_eq!(build_rank(Challenger, Some(true)), Challenger);
        assert_eq!(build_rank(Challenger, Some(false)), PlatinumPlus);
    }

    #[test]
    fn time_ago_reads_naturally() {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0);
        let day = 86_400_000;
        assert_eq!(time_ago(now - day / 2), "today");
        assert_eq!(time_ago(now - 7 * day), "7 days ago");
        assert_eq!(time_ago(now - 40 * day), "last month");
        assert_eq!(time_ago(now - 95 * day), "3 months ago");
    }
}
