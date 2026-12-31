//! The Builds tab: the build list on the left (the pick's variants sorted
//! by Best, Win Rate or Common, then builds against the chosen matchup,
//! one-trick builds and pro builds), and the chosen build with its
//! auto-import switches.
//!
//! The extra groups use the champion page's Blitz.gg parts
//! ([`PartRequest`]), so each answer lands under its own champion, role,
//! matchup and rank. A click on any row shows that build and imports it;
//! the engine keeps it as the pick's build for the import on lock-in.

use std::rc::Rc;

use gpui::{AnyElement, Context, Div, IntoElement, Pixels, SharedString, div, prelude::*, px};
use rl_engine::blitz::{BuildFilter, KeystoneOption, ProMatch, Queue};
use rl_engine::builds::stat_shards_or_default;
use rl_engine::champ_select::SelectMode;
use rl_engine::ddragon::StaticData;
use rl_engine::stats::{Role, RunePage};
use rl_engine::{
    BuildOrigin, BuildSource, ChampSelectView, ChampionPart, Command, ImportReport, PartKey,
    PartRequest, Settings, SourcedBuild,
};

use super::{BuildSort, ChampSelectPage, LEFT_WIDTH, LIST_BG, mini_toggle, name_of};
use crate::assets::icons;
use crate::components::{
    ButtonStyle, avatar, button, empty_state, icon, outlined_text, role_name, skeleton, tooltip,
    truncate_chars,
};
use crate::state::{AppState, Commands, PartState};
use crate::theme;
use crate::views::build_widget::{
    BuildExtras, IndexHandler, build_list_row, item_groups, keystone_chips, rune_page_scaled,
    rune_scale, runes_width, skill_order_with, spell_rows, summoner_spells,
};

const PREFIX: &str = "cs-build";
/// One-trick builds listed.
const OTP_ROWS: usize = 5;
/// Pro builds listed.
const PRO_ROWS: usize = 5;
/// Characters of a player name in a list row.
const NAME_CHARS: usize = 18;

/// The group of the build list a row is in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Group {
    /// The pick's own builds, from the engine's lookup.
    Variant,
    /// Builds against one lane opponent.
    Matchup(i64),
    /// Builds of one-trick players.
    OneTrick,
    /// Builds of recent pro games.
    Pro,
}

/// One row of the build list.
#[derive(Debug, Clone)]
struct Row {
    group: Group,
    /// Tells the row apart from the others in its group.
    key: SharedString,
    /// The name on the row.
    name: SharedString,
    sourced: SourcedBuild,
}

/// The build row the user clicked, with the build it imported. It stays on
/// screen for its champion while the list reloads.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Picked {
    champion_id: i64,
    /// The assigned role; the engine keys the choice by it as well.
    assigned_role: Option<Role>,
    group: Group,
    key: SharedString,
    build: SourcedBuild,
}

/// A keystone or spell pair the user picked from the shown build's
/// Blitz.gg options, for one champion and row.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct BuildChoice {
    champion_id: i64,
    group: Group,
    key: SharedString,
    /// Index into the build's keystone options.
    keystone: Option<usize>,
    /// Index into the build's two-spell pairs.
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

/// Sorts rows by the chosen order. Best keeps the given order.
fn sort_rows(rows: &mut [Row], sort: BuildSort) {
    match sort {
        BuildSort::Best => {}
        BuildSort::WinRate => rows.sort_by(|a, b| {
            b.sourced
                .build
                .win_rate
                .total_cmp(&a.sourced.build.win_rate)
        }),
        BuildSort::Common => rows.sort_by_key(|r| std::cmp::Reverse(r.sourced.build.games)),
    }
}

/// The pick's own builds in the chosen order. Falls back to the single
/// build.
fn default_rows(view: &ChampSelectView, sort: BuildSort) -> Vec<Row> {
    let list = if view.my_variants.is_empty() {
        view.my_build.iter().cloned().collect()
    } else {
        view.my_variants.clone()
    };
    // Keyed by the engine's order, so two variants with the same name stay
    // apart.
    let mut rows: Vec<Row> = list
        .into_iter()
        .enumerate()
        .map(|(i, sourced)| {
            let name = variant_name(view, &sourced);
            Row {
                group: Group::Variant,
                key: format!("{i} {name}").into(),
                name,
                sourced,
            }
        })
        .collect();
    sort_rows(&mut rows, sort);
    rows
}

/// The name of a variant in the list: its playstyle tags, or the role.
fn variant_name(view: &ChampSelectView, build: &SourcedBuild) -> SharedString {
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

/// The build on screen and its row: the row the user clicked for this
/// champion, else the engine's build.
fn selected(
    page: &ChampSelectPage,
    view: &ChampSelectView,
    defaults: &[Row],
) -> Option<(Group, SharedString, SourcedBuild)> {
    let pick = view.my_pick.as_ref()?;
    if let Some(p) = page
        .picked
        .as_ref()
        .filter(|p| p.champion_id == pick.champion_id && p.assigned_role == pick.assigned_role)
    {
        return Some((p.group, p.key.clone(), p.build.clone()));
    }
    let row = match &view.my_build {
        Some(build) => defaults.iter().find(|r| r.sourced == *build),
        None => defaults.first(),
    };
    match (row, &view.my_build) {
        (Some(row), _) => Some((Group::Variant, row.key.clone(), row.sourced.clone())),
        (None, Some(build)) => Some((Group::Variant, variant_name(view, build), build.clone())),
        (None, None) => None,
    }
}

/// What an extra group of the list shows.
enum Body {
    /// Waiting for the answer: one skeleton row.
    Loading,
    /// The request failed: the reason and a retry link.
    Failed(PartRequest, String),
    /// A short note instead of rows.
    Note(String),
    Rows(Vec<Row>),
}

/// A group of the list after the pick's own builds.
struct Section {
    title: String,
    leading: Option<AnyElement>,
    color: gpui::Rgba,
    body: Body,
}

/// The body of a group from a champion page part, `None` to leave the
/// group out (no rows and no `empty` note).
fn part_body(
    state: &AppState,
    request: PartRequest,
    rows: impl FnOnce(&ChampionPart) -> Vec<Row>,
    empty: Option<String>,
) -> Option<Body> {
    match state.champion_part(request) {
        PartState::Loading => Some(Body::Loading),
        PartState::Failed(e) => Some(Body::Failed(request, e)),
        PartState::Ready(part, _) => {
            let rows = rows(&part);
            if rows.is_empty() {
                empty.map(Body::Note)
            } else {
                Some(Body::Rows(rows))
            }
        }
    }
}

/// Rows of a build part. One-trick rows are named after their best player.
fn page_rows(group: Group, part: &ChampionPart) -> Vec<Row> {
    let ChampionPart::Builds(list) = part else {
        return Vec::new();
    };
    let limit = if group == Group::OneTrick {
        OTP_ROWS
    } else {
        usize::MAX
    };
    list.iter()
        .take(limit)
        .enumerate()
        .map(|(i, b)| {
            let sourced = SourcedBuild::from_page(b);
            let name = match (group, b.players.first()) {
                (Group::OneTrick, Some(p)) => format!("{}#{}", p.game_name, p.tag_line),
                (Group::OneTrick, None) => format!("One-Trick Build {}", i + 1),
                _ => sourced
                    .variant_name()
                    .unwrap_or_else(|| format!("Build {}", i + 1)),
            };
            Row {
                group,
                key: format!("{i} {name}").into(),
                name: truncate_chars(&name, NAME_CHARS).into(),
                sourced,
            }
        })
        .collect()
}

/// Rows of recent pro games. Pro games list no stat shards, so the import
/// takes them from `shards_from` (the pick's recommended build).
fn pro_rows(
    part: &ChampionPart,
    shards_from: Option<&RunePage>,
    static_data: Option<&StaticData>,
) -> Vec<Row> {
    let ChampionPart::ProMatches(games) = part else {
        return Vec::new();
    };
    let shards = stat_shards_or_default(shards_from);
    games
        .iter()
        .filter(|m| !m.runes.is_empty())
        .take(PRO_ROWS)
        .map(|m: &ProMatch| Row {
            group: Group::Pro,
            key: format!("{} {}", m.player, m.timestamp_ms).into(),
            name: truncate_chars(&m.player, NAME_CHARS).into(),
            sourced: SourcedBuild::from_pro(m, shards, static_data),
        })
        .collect()
}

/// The groups after the pick's own builds: builds against the matchup
/// (draft queues only), one-trick builds and pro builds. Only in draft
/// queues and ARAM with Blitz.gg as the build source, for the pick's
/// champion and role and the build pool of the settings. ARAM has no
/// roles, so its one-trick builds are those of the champion's most played
/// role and its pro builds come from every role, like the reference. They
/// are Summoner's Rift builds: the import skips spells the mode lacks.
fn extra_sections(
    page: &ChampSelectPage,
    view: &ChampSelectView,
    state: &AppState,
    sort: BuildSort,
) -> Vec<Section> {
    let Some(pick) = &view.my_pick else {
        return Vec::new();
    };
    let draft = view.mode == SelectMode::Classic;
    if !(draft || view.mode.is_aram()) || state.settings.build_source != BuildSource::Blitz {
        return Vec::new();
    }
    let request = |key| PartRequest {
        champion_id: pick.champion_id,
        role: view.my_role,
        key,
        rank: state.settings.blitz_build_tier.rank_filter(),
    };
    let builds = |filter| {
        request(PartKey::Builds {
            queue: Queue::RankedSolo,
            filter,
        })
    };
    let mut sections = Vec::new();
    if let Some(opponent) = page.matchup(view).filter(|_| draft) {
        let name = name_of(state, opponent);
        let group = Group::Matchup(opponent);
        let body = part_body(
            state,
            builds(BuildFilter {
                otp: false,
                vs: Some(opponent),
            }),
            |part| {
                let mut rows = page_rows(group, part);
                sort_rows(&mut rows, sort);
                rows
            },
            Some(format!("Not enough games against {name} for a build yet.")),
        );
        if let Some(body) = body {
            sections.push(Section {
                title: format!("Matchup Builds (vs {name})"),
                leading: None,
                color: theme::TEXT_LABEL,
                body,
            });
        }
    }
    let otp = part_body(
        state,
        builds(BuildFilter {
            otp: true,
            vs: None,
        }),
        |part| page_rows(Group::OneTrick, part),
        None,
    );
    if let Some(body) = otp {
        sections.push(Section {
            title: format!("{} OTP Builds", name_of(state, pick.champion_id)),
            leading: Some(icon(icons::CROWN, px(18.), theme::BADGE_GOLD).into_any_element()),
            color: theme::ACCENT,
            body,
        });
    }
    let shards_from = view.my_build.as_ref().map(|b| &b.build.runes);
    let pros = part_body(
        state,
        request(PartKey::ProMatches),
        |part| pro_rows(part, shards_from, state.static_data.as_deref()),
        None,
    );
    if let Some(body) = pros {
        sections.push(Section {
            title: "Pro Builds".to_owned(),
            leading: None,
            color: theme::TEXT_LABEL,
            body,
        });
    }
    sections
}

/// The tab body. `viewport` is the width of the window.
pub(super) fn body(
    page: &ChampSelectPage,
    view: &ChampSelectView,
    viewport: Pixels,
    cx: &Context<ChampSelectPage>,
) -> Div {
    let state = page.state.read(cx);
    let defaults = default_rows(view, page.sort);
    let sections = extra_sections(page, view, state, page.sort);
    let current = selected(page, view, &defaults);
    let main = match (&view.my_pick, &current) {
        (None, _) => empty_state("Hover or lock in a champion to see its build."),
        (Some(pick), None) => {
            let champion = state.champion_name(pick.champion_id).unwrap_or("this pick");
            empty_state(format!(
                "No build for {champion} yet. {}",
                no_build_hint(state)
            ))
        }
        (Some(pick), Some((group, key, sourced))) => {
            let choice = page.build_choice.as_ref().filter(|c| {
                c.champion_id == pick.champion_id && c.group == *group && c.key == *key
            });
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
                    group: *group,
                    key: key.clone(),
                    keystone: None,
                    spells: None,
                }),
            };
            build_columns(page, view, viewport, state, &shown, &choose)
        }
    };
    let shown_row = current
        .as_ref()
        .map(|(group, key, _)| (*group, key.clone()));
    div()
        .flex()
        .gap(theme::SPACE_6)
        .min_h(px(420.))
        .child(variant_list(
            page, view, state, defaults, sections, shown_row, cx,
        ))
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

/// The opponent of a matchup build: a 36px round portrait with "VS" over
/// its lower edge.
fn versus_portrait(state: &AppState, opponent: i64) -> AnyElement {
    div()
        .relative()
        .flex_none()
        .size(px(36.))
        // The ring is an element of its own: gpui draws a border over the
        // children, so it would cover the "VS".
        .child(
            div()
                .size_full()
                .rounded_full()
                .border_2()
                .border_color(theme::SHADE4)
                .child(avatar(
                    state.champion_image(opponent),
                    &name_of(state, opponent),
                    px(32.),
                )),
        )
        .child(
            div()
                .absolute()
                .bottom(px(-4.))
                .left_0()
                .w_full()
                .flex()
                .justify_center()
                .text_size(theme::CAPTION)
                .line_height(px(14.))
                .font_weight(theme::BOLD)
                .text_color(theme::TEXT)
                .child(outlined_text("VS")),
        )
        .into_any_element()
}

/// A group label: an 18px icon and the title in the group color. Groups
/// without an icon have a regular weight title.
fn group_label(
    leading: Option<AnyElement>,
    title: impl Into<SharedString>,
    color: gpui::Rgba,
) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(6.))
        .h(px(26.))
        .mt(px(16.))
        .mb(px(2.))
        .px(theme::SPACE_4)
        .text_size(theme::TAB)
        .font_weight(if leading.is_some() {
            theme::SEMIBOLD
        } else {
            theme::REGULAR
        })
        .text_color(color)
        .children(leading)
        .child(title.into())
}

/// A caption line in the list.
fn list_note(text: impl Into<SharedString>, color: gpui::Rgba) -> Div {
    div()
        .flex_none()
        .px(theme::SPACE_4)
        .text_size(theme::CAPTION)
        .text_color(color)
        .child(text.into())
}

/// The left column: sort switch, the build groups (scrolling inside the
/// card), and the last import.
fn variant_list(
    page: &ChampSelectPage,
    view: &ChampSelectView,
    state: &AppState,
    defaults: Vec<Row>,
    sections: Vec<Section>,
    shown: Option<(Group, SharedString)>,
    cx: &Context<ChampSelectPage>,
) -> Div {
    let sorts = [
        (BuildSort::Best, "Best"),
        (BuildSort::WinRate, "Win Rate"),
        (BuildSort::Common, "Common"),
    ];
    let switch = div()
        .flex()
        .flex_none()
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
                .h(px(32.))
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
    let origin = defaults.first().map(|r| r.sourced.origin);
    let ranked_blitz = origin == Some(BuildOrigin::Blitz) && !view.mode.is_aram();
    // ARAM builds get the reference's plain gray label, without wings.
    let aram_blitz = origin == Some(BuildOrigin::Blitz) && view.mode.is_aram();
    let group_color = match origin {
        _ if aram_blitz => theme::TEXT_LABEL,
        Some(BuildOrigin::Blitz) => theme::rank_colors(pool).text,
        _ => theme::ONLINE,
    };
    let group: SharedString = match origin {
        Some(BuildOrigin::Blitz) if view.mode.is_aram() => "Playstyle Builds".into(),
        Some(BuildOrigin::Blitz) => format!("{} Builds", tier.label()).into(),
        Some(BuildOrigin::LocalStats) => "Local Builds".into(),
        Some(BuildOrigin::Override) => "Your Builds".into(),
        None => "Builds".into(),
    };
    // Rank wings with a "+" for "Emerald+".
    let wings = div()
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
        })
        .into_any_element();
    let pick = view
        .my_pick
        .as_ref()
        .map(|p| (p.champion_id, p.assigned_role));
    let mut index = 0usize;
    let mut row = |r: Row| -> AnyElement {
        let i = index;
        index += 1;
        let is_selected = shown.as_ref() == Some(&(r.group, r.key.clone()));
        let pro = r.group == Group::Pro;
        let hint = if pro {
            "\nPro games list no stat shards; the import uses the recommended build's."
        } else {
            ""
        };
        // ARAM Mayhem builds show no runes, so their rows skip the keystone.
        let versus = match r.group {
            Group::Matchup(opponent) => Some(versus_portrait(state, opponent)),
            _ => None,
        };
        let row_height = if versus.is_some() { px(52.) } else { px(49.) };
        // The portrait leaves less room for the name.
        let name = truncate_chars(&r.name, if versus.is_some() { 12 } else { usize::MAX });
        let element = build_list_row(
            ("cs-build-row", i),
            versus,
            name,
            &r.sourced.build,
            r.sourced.options.as_ref().and_then(|o| o.win_rate_change),
            view.mode != SelectMode::AramMayhem,
            is_selected,
            state,
        )
        .flex_none()
        .h(row_height)
        .tooltip(tooltip(format!(
            "{}{hint}\nClick to show and import this build.",
            r.sourced.label
        )));
        let Some((champion_id, assigned_role)) = pick else {
            return element.into_any_element();
        };
        let commands = state.commands.clone();
        element
            .on_click(cx.listener(move |page, _, _, cx| {
                page.picked = Some(Picked {
                    champion_id,
                    assigned_role,
                    group: r.group,
                    key: r.key.clone(),
                    build: r.sourced.clone(),
                });
                page.build_choice = None;
                commands.send(Command::ImportBuild {
                    champion_id,
                    build: Box::new(r.sourced.clone()),
                });
                cx.notify();
            }))
            .into_any_element()
    };
    let empty = defaults.is_empty();
    let mut list = div()
        .id("cs-build-list")
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .pb(theme::SPACE_2)
        .child(group_label(
            (!aram_blitz).then_some(wings),
            group,
            group_color,
        ));
    for r in defaults {
        list = list.child(row(r));
    }
    if empty {
        list = list.child(
            div()
                .px(theme::SPACE_4)
                .text_size(theme::META)
                .text_color(theme::TEXT_HINT)
                .child(if view.my_pick.is_some() {
                    "No build for this pick."
                } else {
                    "Waiting for your pick."
                }),
        );
    }
    if let Some(note) = view.my_build.as_ref().and_then(|b| b.fallback.clone()) {
        list = list.child(list_note(note, theme::YELLOW));
    }
    for (n, section) in sections.into_iter().enumerate() {
        list = list.child(group_label(section.leading, section.title, section.color));
        list = match section.body {
            Body::Loading => list.child(
                div()
                    .flex_none()
                    .px(theme::SPACE_4)
                    .py(px(4.))
                    .child(skeleton(LEFT_WIDTH - px(32.), px(41.))),
            ),
            Body::Failed(request, reason) => {
                let entity = page.state.clone();
                list.child(list_note(reason, theme::TEXT_HINT)).child(
                    div()
                        .id(("cs-build-retry", n))
                        .flex_none()
                        .px(theme::SPACE_4)
                        .text_size(theme::CAPTION)
                        .font_weight(theme::SEMIBOLD)
                        .text_color(theme::TURQ)
                        .cursor_pointer()
                        .on_click(move |_, _, cx| {
                            entity.update(cx, |s, cx| s.retry_champion_part(request, cx));
                        })
                        .child("Retry"),
                )
            }
            Body::Note(text) => list.child(list_note(text, theme::TEXT_HINT)),
            Body::Rows(rows) => {
                for r in rows {
                    list = list.child(row(r));
                }
                list
            }
        };
    }
    div()
        .flex()
        .flex_col()
        .flex_none()
        .w(LEFT_WIDTH)
        .pb(theme::SPACE_2)
        .bg(LIST_BG)
        .border_1()
        .border_color(theme::STATS_BORDER)
        .rounded(px(8.))
        .overflow_hidden()
        .child(switch)
        // The build column sets the height; the groups scroll inside it.
        .child(div().relative().flex_1().min_h(px(0.)).child(list))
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
        .border_color(theme::STATS_BORDER)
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
            commands.send(Command::ImportBuild {
                champion_id: choice.champion_id,
                build: Box::new(build),
            });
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
    viewport: Pixels,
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
                    .child(item_groups(
                        PREFIX,
                        build,
                        &sourced.late_items,
                        extras.item_orders.as_ref(),
                        state,
                    )),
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
        // The runes shrink in a narrow window, so the two trees and the side
        // column stay on one row. Blitz.gg keystone options sit between the
        // title and the page.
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
            .gap(theme::SPACE_4)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .flex_1()
                    .min_w(px(0.))
                    .gap(theme::SPACE_3)
                    .child(runes)
                    .children(chips)
                    .child(
                        rune_page_scaled(
                            PREFIX,
                            &build.runes,
                            extras.rune_stats.as_ref(),
                            true,
                            state,
                            rune_scale(runes_width(viewport, theme::SPACE_6)),
                        )
                        .mt(rune_gap),
                    ),
            )
            .child(
                // Block layout, not a flex column: a flex column here could
                // take its height from a measure that wrapped the item rows
                // one icon per line, which stretched the whole panel.
                div()
                    .block()
                    .flex_none()
                    .w(px(220.))
                    .child(spells)
                    .child(div().mt(theme::SPACE_3).child(spell_list()))
                    .child(items.mt(theme::SPACE_3 + theme::SPACE_2))
                    .child(
                        item_groups(
                            PREFIX,
                            build,
                            &sourced.late_items,
                            extras.item_orders.as_ref(),
                            state,
                        )
                        .mt(theme::SPACE_3),
                    ),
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
                        .text_size(theme::META)
                        .font_weight(theme::SEMIBOLD)
                        .text_color(theme::SHADE4)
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

/// A turquoise section title with its auto-import switch.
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
                .text_size(px(14.))
                .font_weight(theme::SEMIBOLD)
                .text_color(if on { theme::TURQ } else { theme::TEXT })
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
