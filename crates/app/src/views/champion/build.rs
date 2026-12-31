//! The Build tab and its relatives: ARAM, URF and the ARAM Mayhem build
//! card, plus the damage breakdown, item performance, item builder, key
//! insights and similar champions blocks.

use gpui::{
    AnyElement, Context, Div, IntoElement, Pixels, SharedString, div, prelude::*, px, relative,
};
use rl_engine::blitz::{BuildFilter, BuildTier, PageBuild, PageStats, ProMatch, Queue};
use rl_engine::champion_page::item_builder_choices;
use rl_engine::ddragon::ImageKind;
use rl_engine::stats::{Build, RunePage};
use rl_engine::{ChampionPart, PartKey, SourcedBuild};

use super::{
    ChampionPage, Ctx, Menu, Shown, block_skeleton, filter_row, patch_label, queue_strip,
    ranked_strip, strip_skeleton, time_ago,
};
use crate::assets::icons;
use crate::components::{
    TableColumn, card, champion_icon, empty_state, icon, item_icon, rank_emblem, skeleton,
    small_toggle, table_card, table_header, table_row, tabular, truncate_chars,
};
use crate::format::{format_count, format_percent};
use crate::state::PartState;
use crate::theme;
use crate::views::build_widget::{self, BuildExtras, build_list_row, rich_tooltip, strip_html};
use crate::views::{ChampionTab, GameMode};

/// Variant sort labels.
const SORTS: [&str; 3] = ["Best", "Win Rate", "Common"];
/// Items picked in fewer games than this share are hidden by "Min pick rate".
const MIN_PICK_RATE: f64 = 0.01;
/// Pro builds listed in the build card.
const PRO_ROWS: usize = 5;
/// Height of a one-trick or pro row of the build list.
const PLAYER_ROW_HEIGHT: Pixels = px(52.);

/// A build ready for the card: the build, its late items and extras.
struct ShownBuild {
    build: Build,
    late_items: Vec<i64>,
    extras: BuildExtras,
}

impl ChampionPage {
    /// The ranked Build tab. `item_builder` opens the Item Builder table.
    pub(super) fn ranked_build(&self, ctx: &Ctx, item_builder: bool, cx: &Context<Self>) -> Div {
        let stats_key = PartKey::Stats(Queue::RankedSolo);
        let stats = ctx.ranked_stats();
        let patch = stats.as_ref().map(|s| s.stats.patch.clone());
        let filters = filter_row()
            .child(self.role_filter(ctx, cx))
            .child(self.rank_filter(ctx, cx))
            .child(self.region_filter())
            .child(self.matchup_filter(ctx, cx))
            .when_some(patch, |d, p| d.child(patch_label(&p)));
        let strip = ctx.show(
            stats_key,
            || strip_skeleton(7),
            |_| match &stats {
                Some(stats) => ranked_strip(stats),
                None => card().child(empty_state(format!(
                    "Blitz.gg has no ranked statistics for {} yet.",
                    ctx.name
                ))),
            },
        );
        div()
            .flex()
            .flex_col()
            .gap(px(super::BLOCK_GAP))
            .child(filters)
            .child(strip)
            .child(self.build_card(ctx, Queue::RankedSolo, false, cx))
            .when_some(stats.as_ref(), |d, s| d.children(damage_breakdown(s)))
            .child(self.item_tables(ctx, item_builder, cx))
            .child(insights_card(ctx))
            .child(similar_champions(ctx))
    }

    /// The ARAM or URF tab: region and patch, stat strip, build card,
    /// damage breakdown and similar champions.
    pub(super) fn queue_build(&self, ctx: &Ctx, queue: Queue, cx: &Context<Self>) -> Div {
        let key = PartKey::Stats(queue);
        let stats = match ctx.part(key) {
            PartState::Ready(part, _) => match &*part {
                ChampionPart::Stats(rows) => rows.first().cloned(),
                _ => None,
            },
            _ => None,
        };
        let filters = filter_row()
            .child(self.region_filter())
            .when_some(stats.as_ref().map(|s| s.stats.patch.clone()), |d, p| {
                d.child(patch_label(&p))
            });
        let mode = if queue == Queue::Urf { "URF" } else { "ARAM" };
        let strip = ctx.show(
            key,
            || strip_skeleton(4),
            |_| match &stats {
                Some(stats) => queue_strip(stats),
                None => card().child(empty_state(format!(
                    "Blitz.gg has no {mode} statistics for {} right now.",
                    ctx.name
                ))),
            },
        );
        div()
            .flex()
            .flex_col()
            .gap(px(super::BLOCK_GAP))
            .child(filters)
            .child(strip)
            .child(self.build_card(ctx, queue, false, cx))
            .when_some(stats.as_ref(), |d, s| d.children(damage_breakdown(s)))
            .child(similar_champions(ctx))
    }

    /// "Select Matchup": builds against one lane opponent.
    fn matchup_filter(&self, ctx: &Ctx, cx: &Context<Self>) -> Div {
        let opponents: Vec<i64> = match ctx.part(PartKey::Matchups) {
            PartState::Ready(part, _) => match &*part {
                ChampionPart::Matchups(rows) => {
                    let mut rows = rows.clone();
                    rows.sort_by_key(|r| std::cmp::Reverse(r.games));
                    rows.iter().take(30).map(|r| r.opponent_id).collect()
                }
                _ => Vec::new(),
            },
            _ => Vec::new(),
        };
        let current = self.ui.matchup;
        let mut items: Vec<(Option<AnyElement>, SharedString, bool)> =
            vec![(None, "Any opponent".into(), current.is_none())];
        items.extend(opponents.iter().map(|&id| {
            (
                Some(champion_icon(
                    ctx.champion_image(id),
                    &ctx.champion_name(id),
                    px(20.),
                )),
                SharedString::from(ctx.champion_name(id)),
                current == Some(id),
            )
        }));
        let label: SharedString = match current {
            Some(id) => format!("vs {}", ctx.champion_name(id)).into(),
            None => "Select Matchup".into(),
        };
        let leading = current
            .map(|id| champion_icon(ctx.champion_image(id), &ctx.champion_name(id), px(20.)));
        let page = cx.weak_entity();
        self.menu_dropdown(
            Menu::Matchup,
            "champion-matchup",
            leading,
            label,
            px(160.),
            items,
            std::rc::Rc::new(move |i, _, cx| {
                let matchup = i.checked_sub(1).and_then(|i| opponents.get(i).copied());
                page.update(cx, |page, cx| {
                    page.ui.matchup = matchup;
                    page.ui.shown = Shown::Variant(0);
                    page.ui.keystone = 0;
                    cx.notify();
                })
                .ok();
            }),
            cx,
        )
    }

    // ------------------------------------------------------------ build card

    /// The build card for `queue`: the build list on the left (variants,
    /// one-trick builds and pro builds) and the shown build. `no_runes`
    /// leaves the runes out (ARAM Mayhem).
    pub(super) fn build_card(
        &self,
        ctx: &Ctx,
        queue: Queue,
        no_runes: bool,
        cx: &Context<Self>,
    ) -> Div {
        let ranked = queue == Queue::RankedSolo;
        let filter = BuildFilter {
            otp: false,
            vs: if ranked { self.ui.matchup } else { None },
        };
        let key = PartKey::Builds { queue, filter };
        let loading = || card().h(px(560.)).child(skeleton(px(328.), px(520.)));
        ctx.show(key, loading, |part| {
            let ChampionPart::Builds(variants) = part else {
                return div();
            };
            let otp = if ranked && self.ui.matchup.is_none() {
                builds_of(
                    ctx,
                    PartKey::Builds {
                        queue,
                        filter: BuildFilter {
                            otp: true,
                            vs: None,
                        },
                    },
                )
            } else {
                Vec::new()
            };
            let pros = if queue != Queue::Urf {
                pro_matches(ctx)
            } else {
                Vec::new()
            };
            if variants.is_empty() && otp.is_empty() && pros.is_empty() {
                let text = match self.ui.matchup {
                    Some(id) => format!(
                        "Not enough games of {} against {} for a build yet.",
                        ctx.name,
                        ctx.champion_name(id)
                    ),
                    None => format!("Blitz.gg has no builds for {} in this mode yet.", ctx.name),
                };
                // The other build pool may have builds.
                return card().child(empty_state(text)).when(ranked, |d| {
                    d.child(div().flex().justify_center().child(crown_button(ctx, cx)))
                });
            }
            let shown = match self.ui.shown {
                Shown::Otp(i) if i < otp.len() => self.page_build(ctx, &otp[i], no_runes, cx),
                Shown::Pro(i) if i < pros.len() => pro_build(ctx, &pros[i], no_runes),
                Shown::Variant(i) if i < variants.len() => {
                    self.page_build(ctx, &variants[i], no_runes, cx)
                }
                _ => match variants.first().or(otp.first()) {
                    Some(b) => self.page_build(ctx, b, no_runes, cx),
                    None => match pros.first() {
                        Some(p) => pro_build(ctx, p, no_runes),
                        None => return card().child(empty_state("No build to show.")),
                    },
                },
            };
            let list = self.build_list(ctx, variants, &otp, &pros, no_runes, cx);
            let patch = variants.first().map(|b| b.build.patch.clone());
            card()
                .relative()
                .p(theme::SPACE_3)
                .when_some(patch.filter(|p| !p.is_empty()), |d, patch| {
                    d.child(
                        div()
                            .absolute()
                            .top(px(4.))
                            .right(theme::SPACE_3)
                            .text_size(theme::CAPTION)
                            .text_color(theme::TEXT_HINT)
                            .child(format!("Patch: {}", crate::format::display_patch(&patch))),
                    )
                })
                .child(build_widget::build_card_full(
                    "champion-build",
                    Some(list.into_any_element()),
                    &shown.build,
                    &shown.late_items,
                    shown.extras,
                    ctx.viewport,
                    ctx.state,
                ))
        })
    }

    /// A Blitz.gg page build with its keystone, spell and skill numbers.
    fn page_build(
        &self,
        ctx: &Ctx,
        page: &PageBuild,
        no_runes: bool,
        cx: &Context<Self>,
    ) -> ShownBuild {
        let sourced = SourcedBuild::from_blitz(&page.build);
        let mut build = sourced.build;
        let options = &page.options;
        let keystone = self
            .ui
            .keystone
            .min(options.keystones.len().saturating_sub(1));
        if let Some(rl_engine::blitz::KeystoneOption { page: Some(p), .. }) =
            options.keystones.get(keystone)
        {
            build.runes = RunePage {
                primary_style: p.primary_style,
                sub_style: p.sub_style,
                perks: p.perk_ids,
            };
        }
        let extras = BuildExtras {
            selected_keystone: keystone,
            on_keystone: Some(Self::on_index(cx, |ui, i| ui.keystone = i)),
            ability_icons: ctx.ability_icons(),
            no_runes,
            ..BuildExtras::from_options(Some(options))
        };
        ShownBuild {
            build,
            late_items: sourced.late_items,
            extras,
        }
    }

    /// The build list column: sort pills, variants, one-trick builds and
    /// pro builds. `no_runes` leaves the keystones out (ARAM Mayhem).
    #[allow(clippy::too_many_arguments)]
    fn build_list(
        &self,
        ctx: &Ctx,
        variants: &[PageBuild],
        otp: &[PageBuild],
        pros: &[ProMatch],
        no_runes: bool,
        cx: &Context<Self>,
    ) -> Div {
        let mut order: Vec<usize> = (0..variants.len()).collect();
        match self.ui.sort {
            1 => order.sort_by(|&a, &b| {
                variants[b]
                    .build
                    .win_rate
                    .total_cmp(&variants[a].build.win_rate)
            }),
            2 => order.sort_by(|&a, &b| variants[b].build.games.cmp(&variants[a].build.games)),
            _ => {}
        }
        let shown = self.ui.shown;
        let ranked = variants
            .first()
            .or(otp.first())
            .is_some_and(|b| b.build.queue == Queue::RankedSolo);
        let group = if ranked {
            format!("{} Builds", ctx.build_pool().0)
        } else {
            "Playstyle Builds".to_owned()
        };
        let mut list = div()
            .flex()
            .flex_col()
            .min_h(relative(1.))
            .pt(theme::SPACE_2)
            .pb(theme::SPACE_2)
            .bg(theme::BUILD_LIST_BG)
            .rounded(theme::RADIUS_INNER)
            .child(
                div()
                    .flex()
                    .gap(px(4.))
                    .px(theme::SPACE_2)
                    .pb(theme::SPACE_1)
                    .child(sort_pills(self.ui.sort, cx))
                    .when(ranked, |d| d.child(crown_button(ctx, cx))),
            );
        if !variants.is_empty() {
            list = list.child(group_label(
                ranked.then(|| rank_emblem(ctx.build_pool().1, px(18.)).into_any_element()),
                group,
                if ranked {
                    theme::rank_colors(ctx.build_pool().1).text
                } else {
                    theme::STATS_LABEL
                },
            ));
        }
        for i in order {
            let sourced = SourcedBuild::from_blitz(&variants[i].build);
            let name = sourced
                .variant_name()
                .unwrap_or_else(|| format!("Build {}", i + 1));
            list = list.child(
                build_list_row(
                    ("champion-variant", i),
                    None,
                    name,
                    &sourced.build,
                    variants[i].options.win_rate_change,
                    !no_runes,
                    shown == Shown::Variant(i),
                    ctx.state,
                )
                .on_click(Self::on(cx, move |ui| {
                    ui.shown = Shown::Variant(i);
                    ui.keystone = 0;
                })),
            );
        }
        if !otp.is_empty() {
            list = list.child(group_label(
                Some(icon(icons::CROWN, px(18.), theme::BADGE_GOLD).into_any_element()),
                format!("{} OTP Builds", ctx.name),
                theme::OTP_TITLE,
            ));
            for (i, b) in otp.iter().enumerate() {
                list = list.child(self.otp_row(ctx, i, b, shown == Shown::Otp(i), !no_runes, cx));
            }
        }
        if !pros.is_empty() {
            list = list.child(group_label(
                None,
                "Pro Builds".to_owned(),
                theme::STATS_LABEL,
            ));
            for (i, m) in pros.iter().take(PRO_ROWS).enumerate() {
                list = list.child(self.pro_row(ctx, i, m, shown == Shown::Pro(i), !no_runes, cx));
            }
        }
        list
    }

    /// A one-trick build row: initials, player, rank and LP, keystone (when
    /// `keystone` is set) and the first two core items.
    fn otp_row(
        &self,
        ctx: &Ctx,
        i: usize,
        b: &PageBuild,
        selected: bool,
        keystone: bool,
        cx: &Context<Self>,
    ) -> AnyElement {
        let player = b.players.first();
        let name = player.map_or_else(
            || format!("Build {}", i + 1),
            |p| format!("{}#{}", p.game_name, p.tag_line),
        );
        let rank = player.map(|p| {
            let colors = theme::rank_colors(&p.rank_tier);
            div()
                .flex()
                .items_center()
                .gap(theme::SPACE_1)
                .text_size(theme::MICRO)
                .font_weight(theme::SEMIBOLD)
                .text_color(colors.text)
                .child(rank_emblem(&p.rank_tier, px(14.)))
                .child(format!(
                    "{} {} LP",
                    p.rank_tier.to_ascii_uppercase(),
                    format_count(p.league_points)
                ))
        });
        let region = player.map(|p| p.region.as_str()).unwrap_or("");
        let row = div()
            .id(("champion-otp", i))
            .flex()
            .items_center()
            .gap(theme::SPACE_2)
            .h(PLAYER_ROW_HEIGHT)
            .px(theme::SPACE_3)
            .rounded(theme::RADIUS_SMALL)
            .cursor_pointer()
            .when(!selected, |d| d.hover(|s| s.bg(theme::SHADE6)))
            .on_click(Self::on(cx, move |ui| {
                ui.shown = Shown::Otp(i);
                ui.keystone = 0;
            }))
            .child(super::player_avatar(
                ctx.champion_image(ctx.id),
                &name,
                region,
                px(36.),
                theme::SHADE0,
            ))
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
                            .text_color(if selected { theme::TURQ } else { theme::TEXT })
                            .child(truncate_chars(&name, 18)),
                    )
                    .children(rank),
            )
            .when(keystone, |d| {
                d.child(build_widget::keystone_icon(
                    b.build.rune_page.perk_ids[0],
                    b.build.rune_page.sub_style,
                    px(24.),
                    ctx.state,
                ))
            })
            .child(row_items(ctx, b.build.core_items.iter().copied()));
        build_widget::selected_build_row(row, selected).into_any_element()
    }

    /// A pro build row: initials, player, time ago, keystone (when
    /// `keystone` is set), two items and the lane opponent.
    fn pro_row(
        &self,
        ctx: &Ctx,
        i: usize,
        m: &ProMatch,
        selected: bool,
        keystone: bool,
        cx: &Context<Self>,
    ) -> AnyElement {
        let row = div()
            .id(("champion-pro", i))
            .flex()
            .items_center()
            .gap(theme::SPACE_2)
            .h(PLAYER_ROW_HEIGHT)
            .px(theme::SPACE_3)
            .rounded(theme::RADIUS_SMALL)
            .cursor_pointer()
            .when(!selected, |d| d.hover(|s| s.bg(theme::SHADE6)))
            .on_click(Self::on(cx, move |ui| {
                ui.shown = Shown::Pro(i);
                ui.keystone = 0;
            }))
            .child(super::player_avatar(
                None,
                &m.player,
                &m.region,
                px(36.),
                theme::AP,
            ))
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
                            .text_color(if selected { theme::TURQ } else { theme::TEXT })
                            .child(truncate_chars(&m.player, 14)),
                    )
                    .child(
                        div()
                            .text_size(theme::MICRO)
                            .text_color(theme::TEXT_HINT)
                            .child(time_ago(m.timestamp_ms).to_ascii_uppercase()),
                    ),
            )
            .when(keystone, |d| {
                d.child(build_widget::keystone_icon(
                    m.runes.first().copied().unwrap_or(0),
                    m.secondary_tree,
                    px(24.),
                    ctx.state,
                ))
            })
            .child(row_items(
                ctx,
                SourcedBuild::from_pro(m, [0; 3], ctx.state.static_data.as_deref())
                    .build
                    .core_items
                    .into_iter(),
            ))
            .child(
                div()
                    .text_size(theme::MICRO)
                    .text_color(theme::TEXT_HINT)
                    .child("vs"),
            )
            .child(champion_icon(
                ctx.champion_image(m.opponent_id),
                &ctx.champion_name(m.opponent_id),
                px(20.),
            ));
        build_widget::selected_build_row(row, selected).into_any_element()
    }

    // ------------------------------------------------------------ items

    /// The Item Performance and Item Builder tables under one tab row.
    fn item_tables(&self, ctx: &Ctx, item_builder: bool, cx: &Context<Self>) -> Div {
        let tabs = div()
            .flex()
            .items_center()
            .h(px(40.))
            .border_b_1()
            .border_color(theme::SHADE6)
            .child(
                sub_tab("champion-items-perf", "Item Performance", !item_builder).on_click(
                    cx.listener(|page, _, _, cx| page.go(ChampionTab::Build(GameMode::Ranked), cx)),
                ),
            )
            .child(
                sub_tab("champion-items-builder", "Item Builder", item_builder)
                    .on_click(cx.listener(|page, _, _, cx| page.go(ChampionTab::ItemBuilder, cx))),
            )
            .child(div().flex_1())
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(theme::SPACE_2)
                    .text_size(theme::META)
                    .text_color(theme::TEXT_LABEL)
                    .child("Min pick rate")
                    .child(small_toggle("champion-min-pick", self.ui.min_pick_rate, {
                        let page = cx.weak_entity();
                        move |on, _, cx| {
                            page.update(cx, |page, cx| {
                                page.ui.min_pick_rate = on;
                                cx.notify();
                            })
                            .ok();
                        }
                    })),
            );
        let body = if item_builder {
            self.item_builder(ctx, cx)
        } else {
            self.item_performance(ctx, cx)
        };
        div()
            .flex()
            .flex_col()
            .gap(theme::SPACE_3)
            .child(tabs)
            .child(body)
    }

    fn item_performance(&self, ctx: &Ctx, cx: &Context<Self>) -> Div {
        ctx.show(
            PartKey::ItemStats,
            || block_skeleton(400.),
            |part| {
                let ChampionPart::ItemStats(rows) = part else {
                    return div();
                };
                let mut rows: Vec<_> = rows
                    .iter()
                    .filter(|r| !self.ui.min_pick_rate || r.pick_rate >= MIN_PICK_RATE)
                    .cloned()
                    .collect();
                if rows.is_empty() {
                    return card().child(empty_state("No item statistics for this role yet."));
                }
                let (column, desc) = self.ui.item_sort;
                rows.sort_by(|a, b| {
                    let key = |r: &rl_engine::blitz::ItemStat| match column {
                        1 => r.impact(),
                        2 => r.pre_buy_win_rate,
                        3 => r.win_rate,
                        5 => r.games as f64,
                        _ => r.pick_rate,
                    };
                    let order = key(a).total_cmp(&key(b));
                    if desc { order.reverse() } else { order }
                });
                let rows: Vec<ItemRow> = rows
                    .iter()
                    .map(|r| ItemRow {
                        item_id: r.item_id,
                        impact: r.impact(),
                        pre_buy: r.pre_buy_win_rate,
                        win_rate: r.win_rate,
                        pick_rate: r.pick_rate,
                        games: r.games,
                    })
                    .collect();
                let sort = Self::on_index(cx, |ui, i| {
                    if i == 0 {
                        return;
                    }
                    ui.item_sort = if ui.item_sort.0 == i {
                        (i, !ui.item_sort.1)
                    } else {
                        (i, true)
                    };
                });
                item_table(
                    ctx,
                    "champion-item-perf",
                    &rows,
                    Some((column, desc)),
                    Some(sort),
                    None,
                )
            },
        )
    }

    fn item_builder(&self, ctx: &Ctx, cx: &Context<Self>) -> Div {
        let key = PartKey::Builds {
            queue: Queue::RankedSolo,
            filter: BuildFilter::default(),
        };
        ctx.show(
            key,
            || block_skeleton(240.),
            |part| {
                let ChampionPart::Builds(variants) = part else {
                    return div();
                };
                let Some(first) = variants.first() else {
                    return card().child(empty_state("No build paths for this role yet."));
                };
                let chosen = &self.ui.builder;
                let choices = item_builder_choices(&first.options, chosen);
                let step = chosen.len() + 1;
                let header = div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(theme::SPACE_2)
                    .px(theme::SPACE_4)
                    .pt(px(14.))
                    .pb(theme::SPACE_2)
                    .text_size(theme::TAB)
                    .children(chosen.iter().enumerate().map(|(i, &item)| {
                        div()
                            .id(("champion-builder-chosen", i))
                            .cursor_pointer()
                            .tooltip(crate::components::tooltip("Remove this and later items"))
                            .on_click(Self::on(cx, move |ui| ui.builder.truncate(i)))
                            .child(item_icon(ctx.state.item_image(item), px(28.)))
                    }))
                    .child(
                        div()
                            .mr(px(4.))
                            .font_weight(theme::SEMIBOLD)
                            .text_color(theme::TEXT)
                            .child(format!("Item {step}")),
                    )
                    .child(
                        div()
                            .font_weight(theme::MEDIUM)
                            .text_color(theme::TEXT_LABEL)
                            .child(if choices.is_empty() {
                                "No more data for this path."
                            } else {
                                "Select an item below"
                            }),
                    );
                let rows: Vec<ItemRow> = choices
                    .iter()
                    .filter(|c| !self.ui.min_pick_rate || c.pick_rate >= MIN_PICK_RATE)
                    .map(|c| ItemRow {
                        item_id: c.item_id,
                        impact: c.win_rate - c.pre_buy_win_rate,
                        pre_buy: c.pre_buy_win_rate,
                        win_rate: c.win_rate,
                        pick_rate: c.pick_rate,
                        games: c.games,
                    })
                    .collect();
                let page = cx.weak_entity();
                let pick: ItemHandler = std::rc::Rc::new(move |item, _, cx| {
                    page.update(cx, |page, cx| {
                        page.ui.builder.push(item);
                        cx.notify();
                    })
                    .ok();
                });
                item_table(
                    ctx,
                    "champion-item-builder",
                    &rows,
                    Some((4, true)),
                    None,
                    Some((header, pick)),
                )
            },
        )
    }
}

/// Click handler that gets an item id.
type ItemHandler = std::rc::Rc<dyn Fn(i64, &mut gpui::Window, &mut gpui::App)>;

/// A row of the item tables.
struct ItemRow {
    item_id: i64,
    impact: f64,
    pre_buy: f64,
    win_rate: f64,
    pick_rate: f64,
    games: u64,
}

/// The item table card: ITEM, WRI, PRE-BUY WR, WIN RATE, PICK RATE and
/// PURCHASES. Behind each name a bar grows with the pick rate, measured
/// against the most picked item.
///
/// `builder` makes it the Item Builder: its header row goes on top, a click
/// on a row picks the item, and the bar spans the whole row, as long as the
/// pick rate itself.
fn item_table(
    ctx: &Ctx,
    id: &'static str,
    rows: &[ItemRow],
    sorted: Option<(usize, bool)>,
    on_sort: Option<crate::components::SortHandler>,
    builder: Option<(Div, ItemHandler)>,
) -> Div {
    let columns = [
        TableColumn::flex("Item"),
        TableColumn::fixed("WRI", px(140.)).with_info(),
        TableColumn::fixed("Pre-Buy WR", px(140.)),
        TableColumn::fixed("Win Rate", px(140.)),
        TableColumn::fixed("Pick Rate", px(140.)),
        TableColumn::fixed("Purchases", px(140.)),
    ];
    let data = ctx.state.static_data.as_deref();
    let max_pick = rows.iter().map(|r| r.pick_rate).fold(0.0, f64::max);
    let header = table_header(id, &columns, sorted, on_sort);
    let (title, on_pick) = match builder {
        Some((title, pick)) => (Some(title), Some(pick)),
        None => (None, None),
    };
    let in_builder = on_pick.is_some();
    table_card()
        .children(title)
        .when(!rows.is_empty(), |d| d.child(header))
        .children(rows.iter().enumerate().map(|(i, r)| {
            let item = data.and_then(|d| d.item(r.item_id));
            let name = item.map_or_else(|| format!("Item {}", r.item_id), |i| i.name.clone());
            let body = item.map(|i| strip_html(&i.plaintext)).unwrap_or_default();
            let impact_color = if r.impact >= 0. {
                theme::ONLINE
            } else {
                theme::LOSS
            };
            let sign = if r.impact >= 0. { "+" } else { "" };
            let pick_fraction = if max_pick > 0. {
                (r.pick_rate / max_pick) as f32
            } else {
                0.
            };
            let bar = div()
                .absolute()
                .left_0()
                .top(px(9.))
                .h(px(41.))
                .map(|d| {
                    if in_builder {
                        d.w(relative(r.pick_rate.clamp(0., 1.) as f32))
                    } else {
                        d.w(px(ITEM_BAR_WIDTH * pick_fraction))
                    }
                })
                .rounded_r(px(8.))
                .bg(gpui::linear_gradient(
                    90.,
                    gpui::linear_color_stop(theme::alpha(theme::ITEM_BAR, 0.), 0.),
                    gpui::linear_color_stop(theme::ITEM_BAR, 1.),
                ));
            let item_id = r.item_id;
            let row = table_row(
                gpui::ElementId::named_usize(id, i),
                i,
                i + 1 == rows.len(),
                &columns,
                [
                    div()
                        .id(gpui::ElementId::named_usize(format!("{id}-name"), i))
                        .w_full()
                        .h(px(40.))
                        .when(in_builder, |d| d.pl(theme::SPACE_4))
                        .flex()
                        .items_center()
                        .gap(theme::SPACE_3)
                        .child(item_icon(ctx.state.item_image(r.item_id), px(32.)))
                        .child(
                            div()
                                .text_size(theme::TAB)
                                .font_weight(theme::MEDIUM)
                                .text_color(theme::STATS_LABEL)
                                .child(name.clone()),
                        )
                        .tooltip(rich_tooltip(name, body))
                        .into_any_element(),
                    tabular(div())
                        .text_size(theme::TAB)
                        .font_weight(theme::SEMIBOLD)
                        .text_color(impact_color)
                        .child(format!("{sign}{:.2}", r.impact * 100.))
                        .into_any_element(),
                    item_number(format_percent(r.pre_buy)),
                    item_number(format_percent(r.win_rate)),
                    if in_builder {
                        item_number(format_percent(r.pick_rate))
                    } else {
                        super::over_bar(
                            item_number(format_percent(r.pick_rate)),
                            pick_fraction,
                            theme::STAT_LIME,
                        )
                    },
                    item_number(format_count(r.games)),
                ],
            );
            div()
                .relative()
                .child(bar)
                .child(row.when_some(on_pick.clone(), |row, pick| {
                    row.cursor_pointer()
                        .on_click(move |_, window, cx| pick(item_id, window, cx))
                }))
        }))
}

/// Width of the pick rate bar behind the most picked item's name.
const ITEM_BAR_WIDTH: f32 = 292.;

/// A centered number of the item tables: 14px semibold in the label grey.
fn item_number(text: String) -> AnyElement {
    tabular(div())
        .text_size(theme::TAB)
        .font_weight(theme::SEMIBOLD)
        .text_color(theme::STATS_LABEL)
        .child(text)
        .into_any_element()
}

/// The first two items of a one-trick or pro row.
fn row_items(ctx: &Ctx, items: impl Iterator<Item = i64>) -> Div {
    div().flex().flex_none().gap(px(4.)).children(
        items
            .take(2)
            .map(|item| item_icon(ctx.state.item_image(item), px(24.))),
    )
}

/// The crown button next to the sort pills: switches the build list
/// between the Platinum+ and the Master+ builds.
fn crown_button(ctx: &Ctx, cx: &Context<ChampionPage>) -> Div {
    let on = BuildTier::for_rank(ctx.build_rank) == BuildTier::Pro;
    div()
        .flex_none()
        .p(px(4.))
        .bg(theme::SHADE8)
        .rounded(theme::RADIUS_SMALL)
        .child(
            div()
                .id("champion-high-elo")
                .w(px(40.))
                .h(px(32.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(4.))
                .border_1()
                .border_color(theme::alpha(theme::ACCENT, if on { 0.8 } else { 0. }))
                .bg(theme::alpha(theme::ACCENT, 0.2))
                .cursor_pointer()
                .hover(|s| s.bg(theme::alpha(theme::ACCENT, 0.3)))
                .tooltip(crate::components::tooltip(if on {
                    "Show Platinum+ builds"
                } else {
                    "Show Master+ builds"
                }))
                .on_click(ChampionPage::on(cx, move |ui| {
                    ui.high_elo = Some(!on);
                    ui.shown = Shown::Variant(0);
                    ui.keystone = 0;
                    ui.builder.clear();
                }))
                .child(icon(icons::CROWN, px(22.), theme::BADGE_GOLD)),
        )
}

/// The build list's sort control: three equal 32px pills (the selected one
/// light with dark text) in a 40px dark frame. It takes the width the crown
/// button leaves.
fn sort_pills(selected: usize, cx: &Context<ChampionPage>) -> Div {
    let on_sort = ChampionPage::on_index(cx, |ui, i| ui.sort = i);
    div()
        .flex()
        .flex_1()
        .h(px(40.))
        .p(px(4.))
        .bg(theme::SHADE8)
        .rounded(theme::RADIUS_SMALL)
        .children(SORTS.iter().enumerate().map(|(i, label)| {
            let on_sort = on_sort.clone();
            let active = i == selected;
            div()
                .id(("champion-variant-sort", i))
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .rounded(theme::RADIUS_SMALL)
                .cursor_pointer()
                .text_size(theme::TAB)
                .font_weight(theme::SEMIBOLD)
                .when(active, |d| d.bg(theme::SHADE0).text_color(theme::SHADE9))
                .when(!active, |d| {
                    d.text_color(theme::TEXT_SECONDARY)
                        .hover(|s| s.text_color(theme::TEXT))
                })
                .on_click(move |_, window, cx| on_sort(i, window, cx))
                .child(*label)
        }))
}

/// A text tab of a sub tab row (Item Performance, Item Builder).
fn sub_tab(id: &'static str, label: &'static str, active: bool) -> gpui::Stateful<Div> {
    div()
        .id(id)
        .relative()
        .h_full()
        .flex()
        .items_center()
        .px(theme::SPACE_3)
        .text_size(theme::BODY)
        .font_weight(if active {
            theme::SEMIBOLD
        } else {
            theme::MEDIUM
        })
        .text_color(if active {
            theme::TEXT
        } else {
            theme::TEXT_SECONDARY
        })
        .cursor_pointer()
        .hover(|s| s.text_color(theme::TEXT))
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
                    .child(div().w(px(22.)).h(px(3.)).rounded(px(2.)).bg(theme::ACCENT)),
            )
        })
}

/// A group label in the build list.
fn group_label(leading: Option<AnyElement>, text: String, color: gpui::Rgba) -> Div {
    div()
        .flex()
        .items_center()
        .gap(theme::SPACE_2)
        .px(theme::SPACE_3)
        .pt(theme::SPACE_3)
        .pb(theme::SPACE_2)
        .text_size(theme::TAB)
        .font_weight(theme::MEDIUM)
        .text_color(color)
        .children(leading)
        .child(text)
}

/// The page builds of a part, when loaded.
fn builds_of(ctx: &Ctx, key: PartKey) -> Vec<PageBuild> {
    match ctx.part(key) {
        PartState::Ready(part, _) => match &*part {
            ChampionPart::Builds(b) => b.clone(),
            _ => Vec::new(),
        },
        _ => Vec::new(),
    }
}

/// Recent pro games on the champion, when loaded.
pub(super) fn pro_matches(ctx: &Ctx) -> Vec<ProMatch> {
    match ctx.part(PartKey::ProMatches) {
        PartState::Ready(part, _) => match &*part {
            ChampionPart::ProMatches(m) => m.clone(),
            _ => Vec::new(),
        },
        _ => Vec::new(),
    }
}

pub(super) use rl_engine::builds::{max_order, skills_from_slots as skills};

/// The build of one pro game. The champion page shows the six runes the
/// game lists, without stat shards.
fn pro_build(ctx: &Ctx, m: &ProMatch, no_runes: bool) -> ShownBuild {
    let sourced = SourcedBuild::from_pro(m, [0; 3], ctx.state.static_data.as_deref());
    ShownBuild {
        build: sourced.build,
        late_items: Vec::new(),
        extras: BuildExtras {
            ability_icons: ctx.ability_icons(),
            no_runes,
            ..BuildExtras::default()
        },
    }
}

// ---------------------------------------------------------------- blocks

/// "Damage Breakdown": the physical, magic and true damage shares as one
/// segmented bar. `None` without damage numbers.
fn damage_breakdown(stats: &PageStats) -> Option<Div> {
    let [physical, magic, true_damage] = stats.damage.as_ref()?.shares()?;
    let segment = |share: f64, label: &str, color: gpui::Rgba| {
        let full = format!("{:.0}% {label}", share * 100.);
        div()
            .id(SharedString::from(format!("damage-{label}")))
            .flex_grow()
            .flex_basis(relative(share as f32))
            .min_w(px(40.))
            .h(px(29.))
            .flex()
            .items_center()
            .px(theme::SPACE_2)
            .rounded(px(8.))
            .border_1()
            .border_color(theme::mix(theme::SURFACE, color, 0.35))
            .bg(theme::mix(theme::SURFACE, color, 0.09))
            .text_size(theme::TAB)
            .font_weight(theme::SEMIBOLD)
            .text_color(color)
            // A thin segment has no room for text; its tooltip has it.
            .when(share >= 0.08, |d| d.child(full.clone()))
            .tooltip(rich_tooltip(full, ""))
    };
    Some(
        card()
            .gap(theme::SPACE_2)
            .child(
                div()
                    .text_size(theme::TAB)
                    .font_weight(theme::MEDIUM)
                    .text_color(theme::alpha(theme::SHADE2, 0.6))
                    .child("Damage Breakdown"),
            )
            .child(
                div()
                    .flex()
                    .gap(px(4.))
                    .child(segment(physical, "AD", theme::AD))
                    .child(segment(magic, "AP", theme::AP))
                    .child(segment(true_damage, "True", theme::SHADE2)),
            ),
    )
}

/// "Key Insights", "Strengths" and "Weaknesses" with ability icons in
/// place of the `@spell_Q@` tokens.
fn insights_card(ctx: &Ctx) -> Div {
    ctx.show(
        PartKey::Insights,
        || block_skeleton(160.),
        |part| {
            let ChampionPart::Insights(Some(insights)) = part else {
                return div();
            };
            let section = |title: &'static str, color: gpui::Rgba, lines: &[String]| {
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(
                        div()
                            .text_size(theme::HEADING)
                            .font_weight(theme::MEDIUM)
                            .text_color(color)
                            .child(title),
                    )
                    .children(lines.iter().map(|line| {
                        div()
                            .flex()
                            .items_start()
                            .gap(px(11.))
                            .pl(px(14.))
                            .child(
                                div()
                                    .mt(px(10.))
                                    .size(px(7.))
                                    .flex_none()
                                    .rounded(px(4.))
                                    .border_1()
                                    .border_color(theme::TEXT),
                            )
                            .child(insight_line(ctx, line))
                    }))
            };
            card()
                .p(theme::SPACE_6)
                .gap(theme::SPACE_2)
                .when(!insights.insights.is_empty(), |d| {
                    d.child(section("Key Insights", theme::TURQ, &insights.insights))
                })
                .when(!insights.strengths.is_empty(), |d| {
                    d.child(section("Strengths", theme::ONLINE, &insights.strengths))
                })
                .when(!insights.weaknesses.is_empty(), |d| {
                    d.child(section("Weaknesses", theme::LOSS, &insights.weaknesses))
                })
        },
    )
}

/// One insight: words and inline 24px ability icons in a wrapping row.
fn insight_line(ctx: &Ctx, line: &str) -> Div {
    let mut row = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap_x(px(4.))
        .flex_1()
        .min_w(px(0.))
        .text_size(theme::HEADING)
        .text_color(theme::TEXT);
    for (i, part) in line.split('@').enumerate() {
        // Odd parts sit between two '@': "spell_Q" and friends.
        if i % 2 == 1
            && let Some(key) = part.strip_prefix("spell_")
        {
            let color = match key {
                "Q" => theme::KEY_Q,
                "W" => theme::KEY_W,
                "R" => theme::KEY_R,
                _ => theme::TEXT,
            };
            let (image, letter) = match key {
                "P" => (
                    ctx.detail
                        .and_then(|d| ctx.state.image(ImageKind::Passive, &d.passive.image.full)),
                    "P",
                ),
                "Q" | "W" | "E" | "R" => {
                    let index = "QWER".find(key).unwrap_or(0);
                    (
                        ctx.detail
                            .and_then(|d| d.spells.get(index))
                            .and_then(|s| ctx.state.image(ImageKind::Spell, &s.image.full)),
                        key,
                    )
                }
                _ => (None, ""),
            };
            row = row.child(
                div().relative().child(item_icon(image, px(24.))).child(
                    div()
                        .absolute()
                        .top_0()
                        .right_0()
                        .px(px(1.))
                        .rounded(px(3.))
                        .bg(theme::alpha(theme::SHADE10, 0.55))
                        .text_size(theme::MICRO)
                        .line_height(px(11.))
                        .font_weight(theme::BOLD)
                        .text_color(color)
                        .child(letter.to_owned()),
                ),
            );
            continue;
        }
        for word in part.split_whitespace() {
            row = row.child(word.to_owned());
        }
    }
    row
}

/// "Similar Champions": up to six champions with the same Data Dragon
/// class tags.
pub(super) fn similar_champions(ctx: &Ctx) -> Div {
    let Some(data) = ctx.state.static_data.as_deref() else {
        return div();
    };
    let Some(me) = data.champion(ctx.id) else {
        return div();
    };
    let mut same: Vec<&rl_engine::ddragon::Champion> = data
        .champions
        .values()
        .filter(|c| c.key != ctx.id && c.tags == me.tags)
        .collect();
    if same.len() < 6 {
        let mut more: Vec<_> = data
            .champions
            .values()
            .filter(|c| {
                c.key != ctx.id
                    && c.tags.first() == me.tags.first()
                    && !same.iter().any(|s| s.key == c.key)
            })
            .collect();
        more.sort_by(|a, b| a.name.cmp(&b.name));
        same.extend(more);
    }
    same.sort_by_key(|c| (c.tags != me.tags, c.name.clone()));
    same.truncate(6);
    if same.is_empty() {
        return div();
    }
    card()
        .p_0()
        .gap_0()
        .child(
            div()
                .flex()
                .flex_col()
                .px(px(20.))
                .pt(theme::SPACE_4)
                .pb(theme::SPACE_2)
                .border_b_1()
                .border_color(theme::CARD_BORDER)
                .child(
                    div()
                        .text_size(theme::HEADING)
                        .font_weight(theme::SEMIBOLD)
                        .text_color(theme::TEXT)
                        .child("Similar Champions"),
                )
                .child(
                    div()
                        .text_size(theme::META)
                        .font_weight(theme::MEDIUM)
                        .text_color(theme::TEXT_SECONDARY)
                        .child(format!(
                            "A few champions with a playstyle similar to {}.",
                            ctx.name
                        )),
                ),
        )
        .child(
            div()
                .p(theme::SPACE_6)
                .flex()
                .gap(theme::SPACE_2)
                .children(same.into_iter().map(|c| {
                    let key = c.key;
                    let entity = ctx.entity.clone();
                    let role = ctx.role;
                    div()
                        .id(("champion-similar", key as usize))
                        .flex_1()
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap(px(6.))
                        .py(px(21.))
                        .bg(theme::RAISED)
                        .rounded(theme::RADIUS_SMALL)
                        .cursor_pointer()
                        .hover(|s| s.bg(theme::SHADE5))
                        .on_click(move |_, _, cx| {
                            entity.update(cx, |state, cx| state.open_champion(key, role, cx));
                        })
                        .child(champion_icon(ctx.champion_image(key), &c.name, px(62.)))
                        .child(
                            div()
                                .text_size(theme::BODY)
                                .font_weight(theme::SEMIBOLD)
                                .text_color(theme::TEXT)
                                .child(c.name.clone()),
                        )
                })),
        )
}
