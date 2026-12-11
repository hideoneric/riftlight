//! The Builds tab: the build variants on the left (sorted by Best, Win
//! Rate or Common), and the chosen build with its auto-import switches.

use std::rc::Rc;

use gpui::{AnyElement, Context, Div, IntoElement, SharedString, div, prelude::*, px};
use rl_engine::blitz::KeystoneOption;
use rl_engine::champ_select::SelectMode;
use rl_engine::stats::RunePage;
use rl_engine::{
    BuildOrigin, BuildSource, ChampSelectView, Command, ImportReport, Settings, SourcedBuild,
};

use super::{BuildSort, ChampSelectPage, LEFT_WIDTH, LIST_BG, mini_toggle};
use crate::assets::icons;
use crate::components::{ButtonStyle, button, empty_state, icon, role_name, tooltip};
use crate::state::{AppState, Commands};
use crate::theme;
use crate::views::build_widget::{
    BuildExtras, IndexHandler, build_list_row, item_groups, keystone_chips, rune_page,
    skill_order_with, spell_rows, summoner_spells,
};

const PREFIX: &str = "cs-build";

/// A keystone or spell pair the user picked from the shown variant's
/// Blitz.gg options, for one champion and variant.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct BuildChoice {
    champion_id: i64,
    variant: SharedString,
    /// Index into the variant's keystone options.
    keystone: Option<usize>,
    /// Index into the variant's two-spell pairs.
    spells: Option<usize>,
}

/// `sourced` with the picked keystone page and spell pair.
fn customized(
    sourced: &SourcedBuild,
    keystone: Option<usize>,
    spells: Option<usize>,
) -> SourcedBuild {
    let mut out = sourced.clone();
    let Some(options) = sourced.options.as_deref() else {
        return out;
    };
    if let Some(KeystoneOption { page: Some(p), .. }) =
        keystone.and_then(|i| options.keystones.get(i))
    {
        out.build.runes = RunePage {
            primary_style: p.primary_style,
            sub_style: p.sub_style,
            perks: p.perk_ids,
        };
    }
    if let Some(pair) =
        spells.and_then(|i| options.spells.iter().filter(|s| s.ids.len() == 2).nth(i))
    {
        out.build.spells = [pair.ids[0], pair.ids[1]];
    }
    out
}

/// The variants in the chosen order. Falls back to the single build.
pub(super) fn variants(view: &ChampSelectView, sort: BuildSort) -> Vec<SourcedBuild> {
    let mut list = if view.my_variants.is_empty() {
        view.my_build.iter().cloned().collect()
    } else {
        view.my_variants.clone()
    };
    match sort {
        BuildSort::Best => {}
        BuildSort::WinRate => list.sort_by(|a, b| b.build.win_rate.total_cmp(&a.build.win_rate)),
        BuildSort::Common => list.sort_by_key(|b| std::cmp::Reverse(b.build.games)),
    }
    list
}

/// The name of a variant in the list: its playstyle tags, or the role.
pub(super) fn variant_name(view: &ChampSelectView, build: &SourcedBuild) -> SharedString {
    if build.origin == BuildOrigin::Override {
        "Override".into()
    } else if build.name_tags.is_empty() {
        view.my_role
            .map_or("Recommended", |r| role_name(Some(r)))
            .into()
    } else {
        build.name_tags.join(" / ").into()
    }
}

/// The build on screen: the variant the user clicked, else the engine's.
fn selected(
    page: &ChampSelectPage,
    view: &ChampSelectView,
    list: &[SourcedBuild],
) -> Option<SourcedBuild> {
    page.variant
        .as_ref()
        .and_then(|name| list.iter().find(|b| &variant_name(view, b) == name))
        .or(view.my_build.as_ref())
        .or(list.first())
        .cloned()
}

/// The tab body.
pub(super) fn body(
    page: &ChampSelectPage,
    view: &ChampSelectView,
    cx: &Context<ChampSelectPage>,
) -> Div {
    let state = page.state.read(cx);
    let list = variants(view, page.sort);
    let current = selected(page, view, &list);
    let main = match (&view.my_pick, &current) {
        (None, _) => empty_state("Hover or lock in a champion to see its build."),
        (Some(pick), None) => {
            let champion = state.champion_name(pick.champion_id).unwrap_or("this pick");
            empty_state(format!(
                "No build for {champion} yet. {}",
                no_build_hint(state)
            ))
        }
        (Some(pick), Some(sourced)) => {
            let name = variant_name(view, sourced);
            let choice = page
                .build_choice
                .as_ref()
                .filter(|c| c.champion_id == pick.champion_id && c.variant == name);
            let shown = customized(
                sourced,
                choice.and_then(|c| c.keystone),
                choice.and_then(|c| c.spells),
            );
            let choose = Chooser {
                page: cx.entity().downgrade(),
                commands: state.commands.clone(),
                sourced: sourced.clone(),
                choice: choice.cloned().unwrap_or(BuildChoice {
                    champion_id: pick.champion_id,
                    variant: name,
                    keystone: None,
                    spells: None,
                }),
            };
            build_columns(page, view, state, &shown, &choose)
        }
    };
    div()
        .flex()
        .gap(theme::SPACE_6)
        .min_h(px(420.))
        .child(variant_list(page, view, state, &list, current.as_ref(), cx))
        .child(div().flex_1().min_w(px(0.)).flex().flex_col().child(main))
}

fn no_build_hint(state: &AppState) -> &'static str {
    match state.settings.build_source {
        BuildSource::Blitz => {
            "Neither Blitz.gg nor your local statistics have one for this pick. \
             A build override file always works."
        }
        BuildSource::LocalStats => {
            "Builds come from crawled ranked matches (add a Riot API key in \
             Settings) or from a build override file."
        }
        BuildSource::OverridesOnly => {
            "Only build override files are used. Choose another build source in \
             Settings to get builds from Blitz.gg or local statistics."
        }
    }
}

/// The left column: sort switch, the variants, and the last import.
fn variant_list(
    page: &ChampSelectPage,
    view: &ChampSelectView,
    state: &AppState,
    list: &[SourcedBuild],
    current: Option<&SourcedBuild>,
    cx: &Context<ChampSelectPage>,
) -> Div {
    let sorts = [
        (BuildSort::Best, "Best"),
        (BuildSort::WinRate, "Win Rate"),
        (BuildSort::Common, "Common"),
    ];
    let switch = div()
        .flex()
        .gap(px(2.))
        .mx(px(10.))
        .mt(px(11.))
        .p(px(2.))
        .bg(theme::SHADE8)
        .rounded(theme::RADIUS_SMALL)
        .children(sorts.into_iter().enumerate().map(|(i, (sort, label))| {
            let active = page.sort == sort;
            div()
                .id(("cs-build-sort", i))
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .h(px(28.))
                .rounded(px(4.))
                .cursor_pointer()
                .text_size(theme::TAB)
                .font_weight(theme::SEMIBOLD)
                .text_color(if active {
                    theme::SHADE10
                } else {
                    theme::TEXT_SECONDARY
                })
                .when(active, |d| d.bg(theme::TEXT))
                .when(!active, |d| d.hover(|s| s.text_color(theme::TEXT)))
                .on_click(cx.listener(move |page, _, _, cx| {
                    page.sort = sort;
                    cx.notify();
                }))
                .child(label)
        }));
    // Blitz.gg ranked builds come from the build tier setting's pool; the
    // label takes that rank's colors.
    let tier = state.settings.blitz_build_tier;
    let pool = match tier {
        rl_engine::BlitzBuildTier::Standard => "PLATINUM",
        rl_engine::BlitzBuildTier::Pro => "MASTER",
    };
    let ranked_blitz =
        current.is_some_and(|b| b.origin == BuildOrigin::Blitz) && !view.mode.is_aram();
    let group_color = match current.map(|b| b.origin) {
        Some(BuildOrigin::Blitz) => theme::rank_colors(pool).text,
        _ => theme::ONLINE,
    };
    let group: SharedString = match current.map(|b| b.origin) {
        Some(BuildOrigin::Blitz) if view.mode.is_aram() => "Playstyle Builds".into(),
        Some(BuildOrigin::Blitz) => format!("{} Builds", tier.label()).into(),
        Some(BuildOrigin::LocalStats) => "Local Builds".into(),
        Some(BuildOrigin::Override) => "Your Builds".into(),
        None => "Builds".into(),
    };
    let selected_name = current.map(|b| variant_name(view, b));
    let rows: Vec<AnyElement> = list
        .iter()
        .enumerate()
        .map(|(i, sourced)| {
            let name = variant_name(view, sourced);
            let is_selected = selected_name.as_ref() == Some(&name);
            let commands = state.commands.clone();
            let import = sourced.clone();
            let pick = name.clone();
            build_list_row(
                ("cs-build-row", i),
                name,
                &sourced.build,
                true,
                is_selected,
                state,
            )
            .flex_none()
            .h(px(49.))
            .px(theme::SPACE_4)
            .tooltip(tooltip(format!(
                "{}\nClick to show and import this build.",
                sourced.label
            )))
            .on_click(cx.listener(move |page, _, _, cx| {
                page.variant = Some(pick.clone());
                page.build_choice = None;
                commands.send(Command::ImportBuild(Box::new(import.clone())));
                cx.notify();
            }))
            .into_any_element()
        })
        .collect();
    let empty = rows.is_empty();
    div()
        .flex()
        .flex_col()
        .flex_none()
        .w(LEFT_WIDTH)
        .pb(theme::SPACE_2)
        .bg(LIST_BG)
        .rounded(theme::RADIUS_CARD)
        .overflow_hidden()
        .child(switch)
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .h(px(26.))
                .mt(px(16.))
                .mb(px(2.))
                .px(theme::SPACE_4)
                .text_size(theme::TAB)
                .font_weight(theme::SEMIBOLD)
                .text_color(group_color)
                // Rank wings with a "+" for "Emerald+".
                .child(
                    div()
                        .relative()
                        .size(px(18.))
                        .child(icon(
                            icons::CS_WINGS,
                            px(18.),
                            theme::alpha(group_color, 0.6),
                        ))
                        .when(ranked_blitz, |d| {
                            d.child(div().absolute().right(px(-1.)).bottom_0().child(icon(
                                icons::CS_PLUS,
                                px(9.),
                                theme::TEXT,
                            )))
                        }),
                )
                .child(group),
        )
        .children(rows)
        .when(empty, |d| {
            d.child(
                div()
                    .px(theme::SPACE_4)
                    .text_size(theme::META)
                    .text_color(theme::TEXT_HINT)
                    .child(if view.my_pick.is_some() {
                        "No build for this pick."
                    } else {
                        "Waiting for your pick."
                    }),
            )
        })
        .when_some(current.and_then(|b| b.fallback.clone()), |d, note| {
            d.child(
                div()
                    .px(theme::SPACE_4)
                    .text_size(theme::CAPTION)
                    .text_color(theme::YELLOW)
                    .child(note),
            )
        })
        .child(div().flex_1())
        .child(import_row(state))
}

/// The last import result and the "Import now" button.
fn import_row(state: &AppState) -> Div {
    let (text, color, problems) = import_summary(state.last_import.as_ref());
    let commands = state.commands.clone();
    div()
        .flex()
        .items_center()
        .gap(theme::SPACE_2)
        .mx(theme::SPACE_2)
        .pt(theme::SPACE_2)
        .border_t_1()
        .border_color(theme::SHADE5)
        .child(
            div()
                .id("cs-import-status")
                .flex_1()
                .min_w(px(0.))
                .overflow_hidden()
                .whitespace_nowrap()
                .text_size(theme::CAPTION)
                .text_color(color)
                .child(text)
                .when(!problems.is_empty(), |d| d.tooltip(tooltip(problems))),
        )
        .child(
            button("cs-import-now", "Import now", ButtonStyle::Primary)
                .h(theme::CONTROL_HEIGHT_SMALL)
                .px(theme::SPACE_3)
                .text_size(theme::META)
                .on_click(move |_, _, _| commands.send(Command::ImportNow)),
        )
}

/// One line about the last import, its color, and the problems joined for
/// a tooltip.
pub(super) fn import_summary(report: Option<&ImportReport>) -> (String, gpui::Rgba, String) {
    let Some(report) = report else {
        return ("No import yet".to_owned(), theme::TEXT_HINT, String::new());
    };
    let mut parts = Vec::new();
    if report.runes {
        parts.push("runes");
    }
    if report.items {
        parts.push("item set");
    }
    if report.spells {
        parts.push("spells");
    }
    let problems = report.problems.join("\n");
    let (text, color) = match (parts.is_empty(), report.problems.is_empty()) {
        (false, true) => (format!("Imported {}", join_words(&parts)), theme::WIN),
        (false, false) => (
            format!("Imported {}, with problems", join_words(&parts)),
            theme::YELLOW,
        ),
        (true, false) => ("Import failed".to_owned(), theme::LOSS),
        (true, true) => ("Nothing to import".to_owned(), theme::TEXT_HINT),
    };
    (text, color, problems)
}

/// `["a", "b", "c"]` as `"a, b and c"`.
pub(super) fn join_words(words: &[&str]) -> String {
    match words {
        [] => String::new(),
        [one] => (*one).to_owned(),
        [init @ .., last] => format!("{} and {last}", init.join(", ")),
    }
}

/// Applies a keystone or spell pick: remembers it and imports the build
/// with it.
struct Chooser {
    page: gpui::WeakEntity<ChampSelectPage>,
    commands: Commands,
    sourced: SourcedBuild,
    choice: BuildChoice,
}

impl Chooser {
    /// A click handler that changes the choice with `set`.
    fn handler(&self, set: fn(&mut BuildChoice, usize)) -> IndexHandler {
        let page = self.page.clone();
        let commands = self.commands.clone();
        let sourced = self.sourced.clone();
        let base = self.choice.clone();
        Rc::new(move |index, _, cx| {
            let mut choice = base.clone();
            set(&mut choice, index);
            let build = customized(&sourced, choice.keystone, choice.spells);
            commands.send(Command::ImportBuild(Box::new(build)));
            // Fails only when the page is gone.
            let _ = page.update(cx, |page, cx| {
                page.build_choice = Some(choice);
                cx.notify();
            });
        })
    }
}

/// Runes | spells and items, then the skill order. ARAM Mayhem has no
/// rune page in the reference, so it shows items and spells side by side.
/// Keystone chips and spell pairs switch the shown build and import it.
fn build_columns(
    page: &ChampSelectPage,
    view: &ChampSelectView,
    state: &AppState,
    sourced: &SourcedBuild,
    choose: &Chooser,
) -> Div {
    let build = &sourced.build;
    let extras = BuildExtras::from_options(sourced.options.as_deref());
    let ability_icons = view
        .my_pick
        .as_ref()
        .and_then(|p| state.ability_icons(p.champion_id));
    // The spell pairs with their numbers, like the reference; the plain
    // pair without Blitz.gg numbers.
    let spell_list = || {
        if extras.spells.is_empty() {
            summoner_spells(PREFIX, build.spells, state)
        } else {
            let selected = extras.spells.iter().position(|(pair, _, _)| {
                *pair == build.spells || [pair[1], pair[0]] == build.spells
            });
            spell_rows(
                PREFIX,
                &extras.spells,
                selected,
                Some(choose.handler(|c, i| c.spells = Some(i))),
                state,
            )
        }
    };
    let settings = &state.settings;
    let patch = sourced.patch.clone().or_else(|| state.patch());
    let entity = &page.state;
    let runes = import_title(
        entity,
        "Runes",
        "cs-auto-runes",
        settings.auto_import_runes,
        |s, v| s.auto_import_runes = v,
    );
    let spells = import_title(
        entity,
        "Summoner Spells",
        "cs-auto-spells",
        settings.auto_import_spells,
        |s, v| s.auto_import_spells = v,
    );
    let items = import_title(
        entity,
        "Items",
        "cs-auto-items",
        settings.auto_import_items,
        |s, v| s.auto_import_items = v,
    );
    let columns = if view.mode == SelectMode::AramMayhem {
        div()
            .flex()
            .gap(theme::SPACE_6)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .gap(theme::SPACE_3)
                    .child(items)
                    .child(item_groups(PREFIX, build, &sourced.late_items, state)),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_none()
                    .w(px(220.))
                    .gap(theme::SPACE_3)
                    .child(spells)
                    .child(spell_list()),
            )
    } else {
        // The shared rune page is 451px wide; the side column gives up room
        // so it stays on one row. Blitz.gg keystone options sit between the
        // title and the page; they only show the numbers here.
        let keystone = keystone_chip(&extras.keystones, &build.runes);
        let chips = (!extras.keystones.is_empty()).then(|| {
            keystone_chips(
                PREFIX,
                &extras.keystones,
                keystone,
                Some(choose.handler(|c, i| c.keystone = Some(i))),
                state,
            )
        });
        let rune_gap = if chips.is_some() { px(12.) } else { px(0.) };
        div()
            .flex()
            .flex_wrap()
            .gap(theme::SPACE_4)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .flex_1()
                    .min_w(px(300.))
                    .gap(theme::SPACE_3)
                    .child(runes)
                    .children(chips)
                    .child(
                        rune_page(PREFIX, &build.runes, extras.rune_stats.as_ref(), state)
                            .mt(rune_gap),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_none()
                    .w(px(200.))
                    .gap(theme::SPACE_3)
                    .child(spells)
                    .child(spell_list())
                    .child(items.mt(theme::SPACE_2))
                    .child(item_groups(PREFIX, build, &sourced.late_items, state)),
            )
    };
    div()
        .flex()
        .flex_col()
        .gap(theme::SPACE_4)
        .child(
            div()
                .flex()
                .flex_col()
                .gap(theme::SPACE_1)
                .child(
                    div()
                        .flex()
                        .justify_end()
                        .h(px(14.))
                        .text_size(theme::CAPTION)
                        .text_color(theme::TEXT_HINT)
                        .children(
                            patch.map(|p| format!("Patch: {}", crate::format::display_patch(&p))),
                        ),
                )
                .child(columns),
        )
        .child(
            skill_order_with(build, extras.skill_sample, ability_icons.as_ref()).justify_center(),
        )
}

/// A section title in the win color with its auto-import switch.
fn import_title(
    entity: &gpui::Entity<AppState>,
    title: &'static str,
    id: &'static str,
    on: bool,
    set: fn(&mut Settings, bool),
) -> Div {
    let entity = entity.clone();
    div()
        .flex()
        .items_center()
        .gap(theme::SPACE_2)
        .child(
            div()
                .text_size(theme::BODY)
                .font_weight(theme::SEMIBOLD)
                .text_color(if on { theme::WIN } else { theme::TEXT })
                .child(title),
        )
        .child(
            div()
                .id(id)
                .cursor_pointer()
                .tooltip(tooltip(format!(
                    "Import {} automatically",
                    title.to_lowercase()
                )))
                .on_click(move |_, _, cx| {
                    entity.update(cx, |s, cx| s.update_settings(|st| set(st, !on), cx));
                })
                .child(mini_toggle(on)),
        )
}

/// The keystone chip that matches `page`, else the first. One keystone can
/// come with several secondary trees, so both must match.
fn keystone_chip(keystones: &[(i64, i64, f64, u64)], page: &RunePage) -> usize {
    keystones
        .iter()
        .position(|k| k.0 == page.perks[0] && (k.1 == 0 || k.1 == page.sub_style))
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keystone_chip_matches_the_secondary_tree() {
        let chips = [
            (8010, 8100, 0.52, 900),
            (8010, 8400, 0.55, 300),
            (8021, 0, 0.5, 100),
        ];
        let page = |keystone, sub_style| RunePage {
            primary_style: 8000,
            sub_style,
            perks: [keystone, 0, 0, 0, 0, 0, 0, 0, 0],
        };
        assert_eq!(keystone_chip(&chips, &page(8010, 8100)), 0);
        assert_eq!(keystone_chip(&chips, &page(8010, 8400)), 1);
        assert_eq!(keystone_chip(&chips, &page(8021, 8200)), 2);
        assert_eq!(keystone_chip(&chips, &page(9999, 8200)), 0);
    }

    #[test]
    fn joins_words() {
        assert_eq!(join_words(&[]), "");
        assert_eq!(join_words(&["runes"]), "runes");
        assert_eq!(join_words(&["runes", "spells"]), "runes and spells");
        assert_eq!(join_words(&["a", "b", "c"]), "a, b and c");
    }

    #[test]
    fn summarizes_imports() {
        let (text, _, _) = import_summary(None);
        assert_eq!(text, "No import yet");
        let report = ImportReport {
            runes: true,
            items: true,
            spells: false,
            problems: vec![],
            ..ImportReport::default()
        };
        assert_eq!(
            import_summary(Some(&report)).0,
            "Imported runes and item set"
        );
    }
}
