//! The match details page (`Page::MatchDetail(MatchTab)`): one game of
//! the profile's player, opened from a match card (`AppState::open_match`).
//!
//! - Header: 64px champion portrait framed in the result color, the result
//!   (or Arena placement), the LP change, queue, length and age, then up
//!   to three badges and a button that copies the match id.
//! - Summoner's Rift and ARAM games: the performance analysis panel
//!   ([`analysis`]) that compares the player with Blitz.gg averages.
//! - Arena and ARAM Mayhem games: a summary card ([`hero`]) instead.
//! - Tabs: Overview ([`scoreboard`]), Stats ([`stats`]), Timeline,
//!   Graphs and Win Probability ([`timeline`]). Arena and ARAM Mayhem have
//!   Overview and Stats only.
//!
//! The page shows the listed game at once and fills in the timeline parts
//! when `Command::LoadMatch` answers. States: no match selected, loading
//! (skeletons), a failed load with Retry, and a missing timeline.
//!
//! The post-game page embeds the same view ([`MatchDetailPage::embedded`])
//! for the game that just ended, like the reference; its tabs switch in
//! place instead of navigating.

mod analysis;
pub(crate) mod hero;
pub(crate) mod scoreboard;
mod stats;
mod timeline;

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    Bounds, ClipboardItem, Context, Div, Entity, IntoElement, Pixels, Render, Subscription, Window,
    div, point, prelude::*, px,
};
use rl_engine::NotificationLevel;
use rl_engine::match_analysis::{badges, performance_ranks, rank_label};
use rl_engine::profile::{BenchmarkTier, MatchView, PlayerStats, queue};

use crate::assets::icons;
use crate::components::{
    ButtonStyle, button, card, empty_state, error_state, icon_button, rounded_image, skeleton,
    tab_bar, tooltip,
};
use crate::state::AppState;
use crate::theme;
use crate::views::match_row::{
    BADGES_SHOWN, Outcome, badge_pill, dot, format_duration, lp_color, lp_text, more_pill,
    portrait_glow, queue_name, time_ago,
};
use crate::views::{MatchTab, Page, ProfileTab};
use crate::window_image;

/// Time for the window to show the summary card without its buttons before
/// the card is copied.
const SHARE_DELAY: Duration = Duration::from_millis(120);

/// Which half of the analysis panel is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnalysisTab {
    /// Damage, deaths and kill participation.
    Combat,
    /// CS against the benchmark.
    Farming,
}

/// Graphs tab series.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GraphKind {
    /// Damage to champions.
    DamageDealt,
    /// Damage taken.
    DamageTaken,
    /// Creep score.
    Cs,
    /// Total gold.
    Gold,
    /// Champion level.
    Level,
    /// Gold lead of the player's team.
    TeamGoldLead,
}

impl GraphKind {
    /// Every series, in tab order.
    pub const ALL: [GraphKind; 6] = [
        GraphKind::DamageDealt,
        GraphKind::DamageTaken,
        GraphKind::Cs,
        GraphKind::Gold,
        GraphKind::Level,
        GraphKind::TeamGoldLead,
    ];

    /// Tab label.
    pub fn label(self) -> &'static str {
        match self {
            GraphKind::DamageDealt => "Damage Dealt",
            GraphKind::DamageTaken => "Damage Taken",
            GraphKind::Cs => "CS",
            GraphKind::Gold => "Gold",
            GraphKind::Level => "Level",
            GraphKind::TeamGoldLead => "Team Gold Lead",
        }
    }
}

/// The match details page.
pub struct MatchDetailPage {
    state: Entity<AppState>,
    _observe: Subscription,
    /// Analysis half picked by the user; `None` shows the weaker one.
    pub(crate) analysis: Option<AnalysisTab>,
    /// Rank the analysis compares with.
    pub(crate) tier: BenchmarkTier,
    /// The Rank menu is open.
    pub(crate) tier_menu: bool,
    /// Scroll position of the Rank menu.
    pub(crate) tier_scroll: gpui::ScrollHandle,
    /// Death shown on the deaths map; `None` is the most impactful one.
    pub(crate) death: Option<usize>,
    /// The breakdown of the shown death is open.
    pub(crate) death_details: bool,
    /// Graphs tab series.
    pub(crate) graph: GraphKind,
    /// Shows the kill participation breakdown (demo screenshots).
    pub(crate) breakdown: bool,
    /// The user hid the analysis panel (or summary card).
    pub(crate) top_hidden: bool,
    /// Where the summary card was last drawn, for the Share button.
    hero_area: Rc<Cell<Bounds<Pixels>>>,
    /// The summary card is being copied, so it draws no buttons.
    sharing: bool,
    /// Game the page state belongs to; a new game resets it.
    game_id: u64,
    /// The tab of an embedded view, which keeps its own tab instead of the
    /// route's. `None` for the match details page.
    embedded: Option<MatchTab>,
}

impl MatchDetailPage {
    /// Creates the page. Called once by `Pages::new`.
    pub fn new(state: Entity<AppState>, cx: &mut Context<Self>) -> Self {
        let _observe = cx.observe(&state, |_, _, cx| cx.notify());
        let has = crate::demo::profile::has_state;
        let graph = GraphKind::ALL
            .into_iter()
            .find(|g| {
                has(&format!(
                    "graph-{}",
                    g.label().to_ascii_lowercase().replace(' ', "-")
                ))
            })
            .unwrap_or(GraphKind::DamageDealt);
        Self {
            state,
            _observe,
            analysis: if has("farming") {
                Some(AnalysisTab::Farming)
            } else if has("combat") {
                Some(AnalysisTab::Combat)
            } else {
                None
            },
            tier: BenchmarkTier::Emerald,
            tier_menu: has("rank-menu"),
            tier_scroll: gpui::ScrollHandle::new(),
            death: None,
            death_details: has("death-details"),
            graph,
            breakdown: has("breakdown"),
            top_hidden: has("hide-analysis"),
            hero_area: Rc::default(),
            sharing: false,
            game_id: 0,
            embedded: None,
        }
    }

    /// The view for another page (the post-game summary): it shows
    /// `state.selected_match` and switches tabs in place.
    pub fn embedded(state: Entity<AppState>, cx: &mut Context<Self>) -> Self {
        Self {
            embedded: Some(MatchTab::Overview),
            ..Self::new(state, cx)
        }
    }
}

/// True for games that get the summary card instead of the analysis.
fn has_hero(game: &MatchView) -> bool {
    game.is_arena() || game.queue_id == queue::ARAM_MAYHEM
}

impl Render for MatchDetailPage {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.ensure_benchmark(cx);
        let entity = self.state.clone();
        let state = self.state.read(cx);
        let tab = self.embedded.unwrap_or_else(|| {
            state
                .route(|p| match p {
                    Page::MatchDetail(tab) => Some(tab),
                    _ => None,
                })
                .unwrap_or(MatchTab::Overview)
        });
        let selected = &state.selected_match;
        let Some(game) = selected.game() else {
            let back = entity.clone();
            return div().child(
                card()
                    .items_center()
                    .child(empty_state(
                        "No match selected. Open a match from the profile.",
                    ))
                    .child(
                        button("match-back", "Go to profile", ButtonStyle::Secondary).on_click(
                            move |_, _, cx| {
                                back.update(cx, |s, cx| {
                                    s.navigate(Page::Profile(ProfileTab::Overview), cx)
                                })
                            },
                        ),
                    ),
            );
        };
        if self.game_id != game.game_id {
            self.game_id = game.game_id;
            self.death = None;
            self.tier_menu = self.tier_menu && self.game_id != 0;
            if self.embedded.is_some() {
                self.embedded = Some(MatchTab::Overview);
            }
        }
        let puuid = selected.puuid.as_str();
        let Some(index) = game.player_index(puuid) else {
            return div().child(card().child(empty_state("This player is not in the match.")));
        };
        let Some(player) = game.players.get(index) else {
            return div();
        };
        let view = selected.view();

        let simple = has_hero(game);
        let tabs: &[(MatchTab, &str)] = if simple {
            &[(MatchTab::Overview, "Overview"), (MatchTab::Stats, "Stats")]
        } else {
            &[
                (MatchTab::Overview, "Overview"),
                (MatchTab::Stats, "Stats"),
                (MatchTab::Timeline, "Timeline"),
                (MatchTab::Graphs, "Graphs"),
                (MatchTab::WinProbability, "Win Probability"),
            ]
        };
        let tab = if tabs.iter().any(|(t, _)| *t == tab) {
            tab
        } else {
            MatchTab::Overview
        };
        let tab_index = tabs.iter().position(|(t, _)| *t == tab).unwrap_or(0);
        let tab_list: Vec<MatchTab> = tabs.iter().map(|(t, _)| *t).collect();
        let nav = entity.clone();
        let this = cx.entity().downgrade();
        let embedded = self.embedded.is_some();
        let tab_row = div()
            .flex()
            .items_center()
            .justify_between()
            .pt(px(4.))
            .pl(px(12.))
            .pr(px(8.))
            .child(
                tab_bar(
                    "match-tab",
                    tabs.iter().map(|(_, label)| *label),
                    tab_index,
                    move |i, _, cx| {
                        let tab = tab_list.get(i).copied().unwrap_or(MatchTab::Overview);
                        if embedded {
                            // Fails only when the view is gone.
                            let _ = this.update(cx, |page, cx| {
                                page.embedded = Some(tab);
                                cx.notify();
                            });
                        } else {
                            nav.update(cx, |s, cx| s.navigate(Page::MatchDetail(tab), cx));
                        }
                    },
                )
                .border_b_0()
                .gap(px(6.))
                .h(px(43.)),
            )
            .when(!game.is_arena(), |d| d.child(scoreboard::bans(game, state)));

        let content: Div = match tab {
            MatchTab::Overview => scoreboard::overview(game, puuid, view, state, &entity),
            MatchTab::Stats => stats::stats_tab(game, puuid, state),
            MatchTab::Timeline => self.needs_timeline(state, &entity, |v| {
                timeline::timeline_tab(&v.game, index, v.timeline.as_ref(), state)
            }),
            MatchTab::Graphs => self.needs_timeline(state, &entity, |v| {
                timeline::graphs_tab(self, &v.game, index, v.timeline.as_ref(), state, cx)
            }),
            MatchTab::WinProbability => self.needs_timeline(state, &entity, |v| {
                timeline::win_probability_tab(&v.game, index, v.timeline.as_ref())
            }),
        };

        let top = if simple {
            let share = (window_image::SUPPORTED && !self.sharing).then(|| {
                hero::share_button()
                    .on_click(cx.listener(|page, _, window, cx| page.share(window, cx)))
                    .into_any_element()
            });
            hero::hero(game, index, view, state, &self.hero_area, share)
        } else {
            analysis::panel(self, game, index, view, state, &entity, cx)
        };

        div()
            .flex()
            .flex_col()
            .gap(px(15.))
            .mt(crate::demo::profile::scroll_margin())
            .child(header(game, index, player, state, &entity))
            .when(game.is_remake(), |d| {
                d.child(card().child(empty_state(
                    "This game ended in a remake. It does not count for stats or LP.",
                )))
            })
            .when(!game.is_remake() && !self.top_hidden, |d| d.child(top))
            .when(!game.is_remake(), |d| {
                let hidden = self.top_hidden;
                d.child(
                    div().flex().justify_end().child(
                        div()
                            .id("match-hide-top")
                            .text_size(theme::META)
                            .text_color(theme::TEXT_HINT)
                            .cursor_pointer()
                            .hover(|s| s.text_color(theme::TEXT))
                            .on_click(cx.listener(move |page, _, _, cx| {
                                page.top_hidden = !hidden;
                                cx.notify();
                            }))
                            .child(match (hidden, simple) {
                                (false, false) => "Hide analysis",
                                (true, false) => "Show analysis",
                                (false, true) => "Hide summary",
                                (true, true) => "Show summary",
                            }),
                    ),
                )
            })
            .when_some(load_error(state), |d, error| {
                let retry = entity.clone();
                d.child(card().child(error_state(
                    "match-retry",
                    format!("Could not load the match details: {error}"),
                    move |_, _, cx| retry.update(cx, |s, cx| s.reload_match(cx)),
                )))
            })
            .child(
                div()
                    .flex()
                    .flex_col()
                    .bg(theme::SURFACE)
                    .border_1()
                    .border_color(theme::CARD_BORDER)
                    .rounded(theme::RADIUS_CARD)
                    .child(tab_row)
                    .child(content),
            )
    }
}

impl MatchDetailPage {
    /// Copies the summary card as an image: draws it once without the
    /// buttons and in view, then copies that part of the window.
    fn share(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.sharing {
            return;
        }

        self.sharing = true;
        let scroll = self.state.read(cx).page_scroll.clone();
        let before = scroll.offset();
        let hidden = scroll.bounds().top() - self.hero_area.get().top();
        if hidden > px(0.) {
            scroll.set_offset(point(before.x, before.y + hidden));
        }
        cx.notify();
        cx.spawn_in(window, async move |page, cx| {
            cx.background_executor().timer(SHARE_DELAY).await;
            let shot = page
                .update_in(cx, |page, window, _| {
                    let number = window_image::number(window)?;
                    Some((number, page.hero_area.get(), window.scale_factor()))
                })
                .ok()
                .flatten();
            let png = match shot {
                Some((number, area, scale)) => {
                    cx.background_spawn(async move { window_image::png(number, area, scale) })
                        .await
                }
                None => None,
            };
            // Fails only when the page is gone.
            let _ = page.update(cx, |page, cx| {
                page.sharing = false;
                if hidden > px(0.) {
                    scroll.set_offset(before);
                }
                let (level, message) = match png {
                    Some(bytes) => {
                        let image = gpui::Image::from_bytes(gpui::ImageFormat::Png, bytes);
                        cx.write_to_clipboard(ClipboardItem::new_image(&image));
                        (NotificationLevel::Info, "Copied the card as an image")
                    }
                    None => (NotificationLevel::Warning, "Could not copy the card"),
                };
                page.state
                    .update(cx, |s, cx| s.notify_user(level, message.to_owned(), cx));
                cx.notify();
            });
        })
        .detach();
    }

    /// Requests the averages the analysis panel compares with, outside
    /// render (updating the state notifies observers).
    fn ensure_benchmark(&self, cx: &mut Context<Self>) {
        let key = {
            let s = self.state.read(cx);
            let Some(game) = s.selected_match.game() else {
                return;
            };
            if has_hero(game) || game.is_remake() {
                return;
            }
            let Some(p) = game.player(&s.selected_match.puuid) else {
                return;
            };
            let key = analysis::key_of(game, p, self.tier);
            if s.benchmarks.contains_key(&key) {
                return;
            }
            key
        };
        let state = self.state.clone();
        cx.defer(move |cx| state.update(cx, |s, cx| s.load_benchmark(key, cx)));
    }

    /// Tab content that needs the loaded details: a skeleton while they
    /// load, nothing extra when they failed (the error card shows above).
    fn needs_timeline(
        &self,
        state: &AppState,
        _entity: &Entity<AppState>,
        body: impl FnOnce(&rl_engine::profile::MatchDetailView) -> Div,
    ) -> Div {
        match state.selected_match.view() {
            Some(view) => body(view),
            None if state.selected_match.loading => div()
                .p(px(16.))
                .flex()
                .flex_col()
                .gap(px(8.))
                .children((0..6).map(|_| skeleton(px(1022.), px(40.)))),
            None => div().child(empty_state("The match details could not be loaded.")),
        }
    }
}

/// A bordered panel inside the details card.
pub(crate) fn inner_panel() -> Div {
    div()
        .flex()
        .flex_col()
        .bg(theme::SHADE8)
        .border_1()
        .border_color(theme::STATS_BORDER)
        .rounded(px(16.))
}

/// The load error, if the details failed.
fn load_error(state: &AppState) -> Option<String> {
    match &state.selected_match.detail {
        Some(Err(e)) => Some(e.clone()),
        _ => None,
    }
}

/// "Victory", "Defeat", "Remake", or "5th Place" in Arena.
pub fn result_title(game: &MatchView, p: &PlayerStats) -> String {
    if game.is_arena() && p.placement > 0 {
        format!(
            "{} Place",
            rank_label(p.placement as usize).replace("MVP", "1st")
        )
    } else {
        Outcome::of(game, p).label().to_owned()
    }
}

/// Result color, with Arena placements 1 to 4 counted as wins.
pub fn result_color(game: &MatchView, p: &PlayerStats) -> gpui::Rgba {
    Outcome::of(game, p).color()
}

/// The page header.
fn header(
    game: &MatchView,
    index: usize,
    p: &PlayerStats,
    state: &AppState,
    entity: &Entity<AppState>,
) -> Div {
    let color = result_color(game, p);
    let state_entity = entity.clone();
    let all = badges(game, index);
    let shown = all.len().min(BADGES_SHOWN);
    let match_id = game.match_id();
    let meta = |text: String| {
        div()
            .text_size(theme::TAB)
            .line_height(px(20.))
            .text_color(theme::TEXT_LABEL)
            .child(text)
    };
    let copy = icon_button("match-copy-id", icons::LINK, px(32.))
        .rounded(px(8.))
        .bg(theme::TITLE_FIELD)
        .tooltip(tooltip("Copy match id"))
        .on_click(move |_, _, cx| {
            cx.write_to_clipboard(ClipboardItem::new_string(match_id.clone()));
            let message = format!("Copied {match_id}");
            state_entity.update(cx, |s, cx| {
                s.notify_user(NotificationLevel::Info, message, cx)
            });
        });
    let portrait = div()
        .size(px(68.))
        .flex_none()
        .rounded(px(16.))
        .border_2()
        .border_color(color)
        .shadow(portrait_glow(color))
        .child(rounded_image(
            state.champion_image(p.champion_id),
            state.champion_name(p.champion_id).unwrap_or(""),
            px(64.),
            px(14.),
        ));
    div()
        .flex()
        .items_center()
        .gap(px(12.))
        .child(portrait)
        .child(
            div()
                .flex_1()
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(
                    div()
                        .text_size(px(22.))
                        .line_height(px(28.))
                        .font_weight(theme::BOLD)
                        .text_color(theme::TEXT)
                        .child(result_title(game, p)),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .when_some(game.lp_change, |d, lp| {
                            d.child(
                                div()
                                    .text_size(theme::TAB)
                                    .line_height(px(20.))
                                    .font_weight(theme::SEMIBOLD)
                                    .text_color(lp_color(lp))
                                    .child(lp_text(lp)),
                            )
                            .child(dot())
                        })
                        .child(meta(queue_name(game.queue_id).to_owned()))
                        .child(dot())
                        .child(meta(format!(
                            "{} mins",
                            format_duration(game.duration_secs)
                        )))
                        .child(dot())
                        .child(meta(time_ago(game.ended_ms()))),
                ),
        )
        .children(all.iter().take(shown).map(|b| badge_pill(b, px(32.))))
        .when(all.len() > shown, |d| {
            d.child(more_pill(&all[shown..], px(32.)))
        })
        .child(copy)
}

/// Performance rank labels of every player ("MVP", "2nd", ...).
pub fn rank_labels(game: &MatchView) -> Vec<String> {
    performance_ranks(game)
        .into_iter()
        .map(rank_label)
        .collect()
}
