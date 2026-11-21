//! Champion Select: the live draft and the build panel for the local pick.
//!
//! Layout (docs/UI_REFERENCE.md, "Champion select build panel"):
//! - A header card with the timer phase, the queue and the countdown. The
//!   countdown runs from `view.time_left` minus `view.received_at.elapsed()`;
//!   the state re-renders once per second during champ select.
//! - Left column: both teams from `state.champ_select` (`my_team`,
//!   `their_team`) with each team's bans. A row shows the assigned
//!   position, the portrait (dimmed while the champion is only hovered),
//!   the Riot ID, the ranked solo standing and the summoner spells.
//! - Right column: the build for `view.my_pick` / `view.my_role`
//!   (`view.my_build`): sample size and win rate, the auto-import toggles
//!   (`settings.auto_import_runes / _items / _spells`), an "Import now"
//!   button sending `Command::ImportNow`, the last import result
//!   (`state.last_import`), the rune page, summoner spells, item groups and
//!   the skill order.
//! - Outside champ select (`state.champ_select` is `None`): an empty state.

use gpui::{
    AnyElement, Context, Div, ElementId, Entity, IntoElement, Pixels, Render, Rgba, Subscription,
    Window, div, prelude::*, px,
};
use rl_engine::ddragon::{RuneTree, STAT_SHARD_ROWS};
use rl_engine::stats::{Build, Role, Skill};
use rl_engine::{ChampSelectMember, ChampSelectView, Command, ImportReport, RankView};

use crate::assets::icons;
use crate::components::{
    ButtonStyle, button, card, champion_icon, empty_state, item_icon, rune_icon, section_header,
    toggle, tooltip,
};
use crate::state::AppState;
use crate::theme;

/// Width of the teams column.
const TEAMS_WIDTH: Pixels = px(400.);
/// Narrowest the build column gets before it wraps under the teams.
const BUILD_MIN_WIDTH: Pixels = px(560.);
/// Portrait size in team rows.
const PORTRAIT: Pixels = px(40.);
/// Summoner spell size in team rows.
const ROW_SPELL: Pixels = px(18.);
/// Ban portrait size.
const BAN: Pixels = px(24.);
/// Item and spell icon size in the build panel.
const BUILD_ICON: Pixels = px(32.);
/// Countdowns at or under this many seconds turn yellow.
const COUNTDOWN_WARNING_SECS: u64 = 10;
/// Champion levels in the skill grid.
const LEVELS: usize = 18;
/// Skill grid cell width and height.
const CELL_W: Pixels = px(20.);
const CELL_H: Pixels = px(18.);
/// Opacity of runes that are not part of the page and of hovered picks.
const DIM: f32 = 0.3;
const HOVER_DIM: f32 = 0.45;

/// The Champion Select page.
pub struct ChampSelectPage {
    state: Entity<AppState>,
    _observe: Subscription,
}

impl ChampSelectPage {
    /// Creates the page. Called once by `Pages::new`.
    pub fn new(state: Entity<AppState>, cx: &mut Context<Self>) -> Self {
        let _observe = cx.observe(&state, |_, _, cx| cx.notify());
        Self { state, _observe }
    }
}

impl Render for ChampSelectPage {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let entity = self.state.clone();
        let state = self.state.read(cx);
        let Some(view) = state.champ_select.as_deref() else {
            return div().flex().flex_col().child(
                card()
                    .child(section_header("Champion Select"))
                    .child(empty_state(
                        "Not in champion select. This page fills in when your next draft starts.",
                    )),
            );
        };

        div()
            .flex()
            .flex_col()
            .gap(theme::SPACE_4)
            .child(header(state, view))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_start()
                    .gap(theme::SPACE_4)
                    .child(
                        div()
                            .w(TEAMS_WIDTH)
                            .flex_none()
                            .flex()
                            .flex_col()
                            .gap(theme::SPACE_4)
                            .child(team_card(state, Side::Ally, &view.my_team, &view.my_bans))
                            .child(team_card(
                                state,
                                Side::Enemy,
                                &view.their_team,
                                &view.their_bans,
                            )),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w(BUILD_MIN_WIDTH)
                            .child(build_panel(state, &entity, view)),
                    ),
            )
    }
}

// ---------------------------------------------------------------- header

/// Phase, queue and countdown.
fn header(state: &AppState, view: &ChampSelectView) -> Div {
    let left = view.time_left.saturating_sub(view.received_at.elapsed());
    let secs = left.as_secs();
    let countdown_color = if secs <= COUNTDOWN_WARNING_SECS {
        theme::YELLOW
    } else {
        theme::TEXT
    };
    let mut meta = Vec::new();
    if let Some(queue) = view.queue_id {
        meta.push(queue_name(queue));
    }
    if let Some(patch) = state.patch() {
        meta.push(format!("Patch {patch}"));
    }
    card().child(
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap(theme::SPACE_4)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(theme::SPACE_1)
                    .child(
                        div()
                            .text_size(theme::TITLE)
                            .font_weight(theme::SEMIBOLD)
                            .text_color(theme::TEXT)
                            .child(phase_label(&view.phase)),
                    )
                    .child(
                        div()
                            .text_size(theme::META)
                            .text_color(theme::TEXT_SECONDARY)
                            .child(meta.join(" | ")),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_end()
                    .gap(theme::SPACE_1)
                    .child(
                        div()
                            .text_size(theme::MICRO)
                            .font_weight(theme::SEMIBOLD)
                            .text_color(theme::TEXT_LABEL)
                            .child("TIME LEFT"),
                    )
                    .child(
                        div()
                            .text_size(theme::TITLE)
                            .font_weight(theme::BOLD)
                            .text_color(countdown_color)
                            .child(format!("{}:{:02}", secs / 60, secs % 60)),
                    ),
            ),
    )
}

/// Readable name of a champ select timer phase.
fn phase_label(phase: &str) -> String {
    match phase {
        "PLANNING" => "Planning".to_owned(),
        "BAN_PICK" => "Bans and picks".to_owned(),
        "FINALIZATION" => "Finalization".to_owned(),
        "GAME_STARTING" => "Game starting".to_owned(),
        "" => "Champion Select".to_owned(),
        other => other.replace('_', " ").to_lowercase(),
    }
}

/// Queue names from Riot's `queues.json`
/// (static.developer.riotgames.com/docs/lol/queues.json).
fn queue_name(queue_id: i64) -> String {
    let name = match queue_id {
        400 => "Draft Pick",
        420 => "Ranked Solo/Duo",
        430 => "Blind Pick",
        440 => "Ranked Flex",
        450 => "ARAM",
        480 => "Swiftplay",
        490 => "Quickplay",
        700 => "Clash",
        720 => "ARAM Clash",
        900 => "ARURF",
        1700 => "Arena",
        1900 => "Pick URF",
        2400 => "ARAM: Mayhem",
        _ => return format!("Queue {queue_id}"),
    };
    name.to_owned()
}

// ---------------------------------------------------------------- teams

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Side {
    Ally,
    Enemy,
}

impl Side {
    fn title(self) -> &'static str {
        match self {
            Side::Ally => "Your team",
            Side::Enemy => "Enemy team",
        }
    }

    fn color(self) -> Rgba {
        match self {
            Side::Ally => theme::BLUE,
            Side::Enemy => theme::RED,
        }
    }

    fn id(self) -> &'static str {
        match self {
            Side::Ally => "champ-select-ally",
            Side::Enemy => "champ-select-enemy",
        }
    }

    fn ban_id(self) -> &'static str {
        match self {
            Side::Ally => "champ-select-ally-ban",
            Side::Enemy => "champ-select-enemy-ban",
        }
    }
}

/// One team: title, bans and a row per player.
fn team_card(state: &AppState, side: Side, members: &[ChampSelectMember], bans: &[i64]) -> Div {
    let title = div()
        .flex()
        .items_center()
        .gap(theme::SPACE_2)
        .child(div().size(px(8.)).rounded(px(4.)).bg(side.color()))
        .child(
            div()
                .text_size(theme::SECTION)
                .font_weight(theme::SEMIBOLD)
                .text_color(theme::TEXT)
                .child(side.title()),
        );
    let bans_row = if bans.is_empty() {
        div()
            .text_size(theme::CAPTION)
            .text_color(theme::TEXT_HINT)
            .child("No bans")
    } else {
        div()
            .flex()
            .items_center()
            .gap(theme::SPACE_1)
            .child(
                div()
                    .mr(theme::SPACE_1)
                    .text_size(theme::MICRO)
                    .font_weight(theme::SEMIBOLD)
                    .text_color(theme::TEXT_LABEL)
                    .child("BANS"),
            )
            .children(bans.iter().enumerate().map(|(i, &champion_id)| {
                let name = state.champion_name(champion_id).unwrap_or("Unknown");
                div()
                    .id((side.ban_id(), i))
                    .opacity(0.7)
                    .tooltip(tooltip(format!("Banned: {name}")))
                    .child(champion_icon(state.champion_image(champion_id), name, BAN))
            }))
    };

    let body = if members.is_empty() {
        div()
            .py(theme::SPACE_3)
            .text_size(theme::META)
            .text_color(theme::TEXT_SECONDARY)
            .child("Players are hidden until the game loads.")
    } else {
        div().flex().flex_col().gap(theme::SPACE_1).children(
            members
                .iter()
                .enumerate()
                .map(|(i, m)| member_row(state, side, i, m)),
        )
    };

    card()
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(theme::SPACE_2)
                .child(title)
                .child(bans_row),
        )
        .child(body)
}

/// One player: position, portrait, name over champion, rank, spells.
fn member_row(state: &AppState, side: Side, index: usize, m: &ChampSelectMember) -> AnyElement {
    let champion = (m.champion_id > 0)
        .then(|| state.champion_name(m.champion_id))
        .flatten();
    let hovering = m.champion_id > 0 && !m.locked;
    let portrait_label = champion.unwrap_or("?");
    let portrait = div()
        .flex_none()
        .when(hovering, |d| d.opacity(HOVER_DIM))
        .child(champion_icon(
            (m.champion_id > 0)
                .then(|| state.champion_image(m.champion_id))
                .flatten(),
            portrait_label,
            PORTRAIT,
        ));

    let name = m.display_name.clone().unwrap_or_else(|| match side {
        Side::Ally => format!("Summoner {}", index + 1),
        Side::Enemy => "Hidden player".to_owned(),
    });
    let champion_line = match (champion, hovering) {
        (Some(c), true) => format!("{c} (hovering)"),
        (Some(c), false) => c.to_owned(),
        (None, _) if m.champion_id > 0 => "Unknown champion".to_owned(),
        (None, _) => "Picking...".to_owned(),
    };

    let (spell1, spell2) = m.spells;
    let spells = div()
        .flex()
        .flex_col()
        .gap(px(2.))
        .flex_none()
        .child(row_spell(state, side, index * 2, spell1))
        .child(row_spell(state, side, index * 2 + 1, spell2));

    div()
        .id((side.id(), index))
        .flex()
        .items_center()
        .gap(theme::SPACE_2)
        .h(px(52.))
        .pr(theme::SPACE_2)
        .rounded(theme::RADIUS_SMALL)
        .when(m.is_local, |d| d.bg(theme::RAISED))
        .child(
            div()
                .w(px(3.))
                .h(px(36.))
                .flex_none()
                .rounded(px(2.))
                .when(m.is_local, |d| d.bg(theme::PRIMARY)),
        )
        .child(
            div()
                .w(px(28.))
                .flex_none()
                .text_size(theme::MICRO)
                .font_weight(theme::SEMIBOLD)
                .text_color(theme::TEXT_LABEL)
                .child(m.assigned_position.map_or("", role_short)),
        )
        .child(portrait)
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(
                    div()
                        .truncate()
                        .text_size(theme::BODY)
                        .font_weight(theme::SEMIBOLD)
                        .text_color(if m.is_local {
                            theme::TEXT
                        } else {
                            theme::TEXT_SECONDARY
                        })
                        .child(name),
                )
                .child(
                    div()
                        .truncate()
                        .text_size(theme::CAPTION)
                        .text_color(if hovering {
                            theme::TEXT_HINT
                        } else {
                            theme::TEXT_LABEL
                        })
                        .child(champion_line),
                ),
        )
        .child(rank_badge(m))
        .child(spells)
        .into_any_element()
}

/// Summoner spell icon in a team row, empty when not chosen or hidden.
fn row_spell(state: &AppState, side: Side, slot: usize, key: u64) -> AnyElement {
    let key = i64::try_from(key).unwrap_or(0);
    if key == 0 {
        return item_icon(None, ROW_SPELL);
    }
    let name = spell_name(state, key);
    let id: &'static str = match side {
        Side::Ally => "champ-select-ally-spell",
        Side::Enemy => "champ-select-enemy-spell",
    };
    div()
        .id((id, slot))
        .tooltip(tooltip(name))
        .child(item_icon(state.spell_image(key), ROW_SPELL))
        .into_any_element()
}

/// Compact ranked standing: "Gold II" over "45 LP" in the tier color.
fn rank_badge(m: &ChampSelectMember) -> Div {
    let column = div()
        .w(px(84.))
        .flex_none()
        .flex()
        .flex_col()
        .items_end()
        .gap(px(2.));
    if m.puuid.is_empty() {
        return column;
    }
    let Some(rank) = &m.rank else {
        return column.child(
            div()
                .text_size(theme::CAPTION)
                .text_color(theme::TEXT_HINT)
                .child("Unranked"),
        );
    };
    let colors = theme::rank_colors(&rank.tier);
    column
        .child(
            div()
                .text_size(theme::CAPTION)
                .font_weight(theme::SEMIBOLD)
                .text_color(colors.text)
                .child(rank_text(rank)),
        )
        .child(
            div()
                .text_size(theme::MICRO)
                .text_color(theme::TEXT_HINT)
                .child(format!("{} LP", rank.league_points)),
        )
}

/// "Gold II", or "Master" for apex tiers.
fn rank_text(rank: &RankView) -> String {
    let mut tier = rank.tier.to_lowercase();
    if let Some(first) = tier.get_mut(0..1) {
        first.make_ascii_uppercase();
    }
    if rank.division.is_empty() {
        tier
    } else {
        format!("{tier} {}", rank.division)
    }
}

fn role_short(role: Role) -> &'static str {
    match role {
        Role::Top => "TOP",
        Role::Jungle => "JGL",
        Role::Middle => "MID",
        Role::Bottom => "BOT",
        Role::Utility => "SUP",
    }
}

fn role_name(role: Role) -> &'static str {
    match role {
        Role::Top => "Top",
        Role::Jungle => "Jungle",
        Role::Middle => "Mid",
        Role::Bottom => "Bot",
        Role::Utility => "Support",
    }
}

// ---------------------------------------------------------------- build panel

/// The local player's build, import controls and last import result.
fn build_panel(state: &AppState, entity: &Entity<AppState>, view: &ChampSelectView) -> Div {
    let Some(pick) = &view.my_pick else {
        return card()
            .child(section_header("Your build").child(import_button(state)))
            .child(import_controls(state, entity))
            .child(empty_state("Hover or lock in a champion to see its build."));
    };
    let champion = state.champion_name(pick.champion_id).unwrap_or("Unknown");
    let mut subtitle = view
        .my_role
        .map(|r| role_name(r).to_owned())
        .unwrap_or_else(|| "Any role".to_owned());
    if !pick.locked {
        subtitle.push_str(" | hovering");
    }
    let title = div()
        .flex()
        .items_center()
        .gap(theme::SPACE_3)
        .child(champion_icon(
            state.champion_image(pick.champion_id),
            champion,
            px(48.),
        ))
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
                        .child(champion.to_owned()),
                )
                .child(
                    div()
                        .text_size(theme::META)
                        .text_color(theme::TEXT_SECONDARY)
                        .child(subtitle),
                ),
        );

    let mut panel = card().child(
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap(theme::SPACE_3)
            .child(title)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(theme::SPACE_2)
                    .children(view.my_build.as_ref().map(sample_stats))
                    .child(import_button(state)),
            ),
    );
    panel = panel.child(import_controls(state, entity));

    let Some(build) = &view.my_build else {
        return panel.child(empty_state(format!(
            "No build for {champion} yet. Builds come from crawled ranked matches (add a Riot API key in Settings) or from a build override file."
        )));
    };

    panel
        .child(divider())
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_start()
                .gap(theme::SPACE_6)
                .child(runes_block(state, build))
                .child(spells_and_items(state, build)),
        )
        .child(divider())
        .child(skills_block(build))
}

/// Games and win rate of the build, or a note for overrides without them.
fn sample_stats(build: &Build) -> Div {
    let row = div().flex().items_center().gap(theme::SPACE_2);
    if build.games == 0 {
        return row.child(
            div()
                .text_size(theme::CAPTION)
                .text_color(theme::TEXT_LABEL)
                .child("Custom build"),
        );
    }
    let wr_color = if build.win_rate >= 0.5 {
        theme::WIN
    } else {
        theme::LOSS
    };
    row.child(small_stat(
        "WIN RATE",
        format!("{:.1}%", build.win_rate * 100.0),
        wr_color,
    ))
    .child(small_stat(
        "GAMES",
        thousands(u64::from(build.games)),
        theme::TEXT,
    ))
}

fn small_stat(label: &'static str, value: String, color: Rgba) -> Div {
    div()
        .flex()
        .flex_col()
        .items_center()
        .px(theme::SPACE_3)
        .py(theme::SPACE_1)
        .bg(theme::RAISED)
        .rounded(theme::RADIUS_SMALL)
        .child(
            div()
                .text_size(theme::MICRO)
                .font_weight(theme::SEMIBOLD)
                .text_color(theme::TEXT_LABEL)
                .child(label),
        )
        .child(
            div()
                .text_size(theme::BODY)
                .font_weight(theme::SEMIBOLD)
                .text_color(color)
                .child(value),
        )
}

fn import_button(state: &AppState) -> impl IntoElement {
    let commands = state.commands.clone();
    button("champ-select-import", "Import now", ButtonStyle::Primary)
        .on_click(move |_, _, _| commands.send(Command::ImportNow))
}

/// Auto-import toggles and the last import result.
fn import_controls(state: &AppState, entity: &Entity<AppState>) -> Div {
    let settings = &state.settings;
    let toggle_with_label = |id: &'static str,
                             label: &'static str,
                             on: bool,
                             set: fn(&mut rl_engine::Settings, bool)| {
        let entity = entity.clone();
        div()
            .flex()
            .items_center()
            .gap(theme::SPACE_2)
            .child(toggle(id, on, move |value, _, cx| {
                entity.update(cx, |s, cx| s.update_settings(|st| set(st, value), cx));
            }))
            .child(
                div()
                    .text_size(theme::META)
                    .text_color(theme::TEXT_SECONDARY)
                    .child(label),
            )
    };
    div()
        .flex()
        .flex_col()
        .gap(theme::SPACE_2)
        .px(theme::SPACE_3)
        .py(theme::SPACE_2)
        .bg(theme::RAISED)
        .rounded(theme::RADIUS_SMALL)
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(theme::SPACE_4)
                .child(
                    div()
                        .text_size(theme::MICRO)
                        .font_weight(theme::SEMIBOLD)
                        .text_color(theme::TEXT_LABEL)
                        .child("AUTO-IMPORT"),
                )
                .child(toggle_with_label(
                    "champ-select-auto-runes",
                    "Runes",
                    settings.auto_import_runes,
                    |s, v| s.auto_import_runes = v,
                ))
                .child(toggle_with_label(
                    "champ-select-auto-items",
                    "Items",
                    settings.auto_import_items,
                    |s, v| s.auto_import_items = v,
                ))
                .child(toggle_with_label(
                    "champ-select-auto-spells",
                    "Spells",
                    settings.auto_import_spells,
                    |s, v| s.auto_import_spells = v,
                )),
        )
        .child(import_status(state.last_import.as_ref()))
}

/// What the last import did: what was written, then each problem.
fn import_status(report: Option<&ImportReport>) -> Div {
    let column = div().flex().flex_col().gap(px(2.));
    let Some(report) = report else {
        return column.child(status_line("No import yet.", theme::TEXT_HINT));
    };
    let mut parts = Vec::new();
    if report.runes {
        parts.push("runes");
    }
    if report.items {
        parts.push("item set");
    }
    if report.spells {
        parts.push("summoner spells");
    }
    let who = if report.champion_name.is_empty() {
        "the build".to_owned()
    } else {
        report.champion_name.clone()
    };
    let summary = match (parts.is_empty(), report.problems.is_empty()) {
        (false, _) => status_line(
            format!("Imported {} for {who}.", join_words(&parts)),
            theme::WIN,
        ),
        (true, false) => status_line(format!("Import for {who} failed."), theme::LOSS),
        (true, true) => status_line(format!("Nothing to import for {who}."), theme::TEXT_HINT),
    };
    let problem_color = if parts.is_empty() {
        theme::LOSS
    } else {
        theme::YELLOW
    };
    column.child(summary).children(
        report
            .problems
            .iter()
            .map(|p| status_line(p.clone(), problem_color)),
    )
}

fn status_line(text: impl Into<gpui::SharedString>, color: Rgba) -> Div {
    div()
        .text_size(theme::CAPTION)
        .text_color(color)
        .child(text.into())
}

fn divider() -> Div {
    div().h(px(1.)).w_full().bg(theme::BORDER)
}

fn block_title(text: &'static str) -> Div {
    div()
        .text_size(theme::SECTION)
        .font_weight(theme::SEMIBOLD)
        .text_color(theme::TEXT)
        .child(text)
}

fn group_label(text: &'static str) -> Div {
    div()
        .text_size(theme::MICRO)
        .font_weight(theme::SEMIBOLD)
        .text_color(theme::TEXT_LABEL)
        .child(text)
}

// ---------------------------------------------------------------- runes

/// The rune page: primary tree (keystones and three rows), secondary tree
/// (three rows) and the three stat shard rows. Runes not on the page are
/// dimmed; when the tree is unknown only the chosen runes are drawn.
fn runes_block(state: &AppState, build: &Build) -> Div {
    let page = &build.runes;
    let data = state.static_data.as_deref();
    let primary_tree = data.and_then(|d| d.rune_tree(page.primary_style));
    let sub_tree = data.and_then(|d| d.rune_tree(page.sub_style));
    let primary_color = theme::rune_tree_color(page.primary_style);
    let sub_color = theme::rune_tree_color(page.sub_style);
    let primary_chosen = &page.perks[0..4];
    let sub_chosen = &page.perks[4..6];
    let shards = &page.perks[6..9];

    let mut primary = div()
        .flex()
        .flex_col()
        .items_center()
        .gap(theme::SPACE_2)
        .child(tree_header(
            state,
            page.primary_style,
            primary_tree,
            primary_color,
            0,
        ));
    match primary_tree {
        Some(tree) => {
            for (slot, row) in tree.slots.iter().enumerate() {
                let size = if slot == 0 { px(40.) } else { px(30.) };
                let ids: Vec<i64> = row.runes.iter().map(|r| r.id).collect();
                primary = primary.child(rune_row(
                    state,
                    &ids,
                    primary_chosen,
                    size,
                    primary_color,
                    100 + slot * 10,
                ));
            }
        }
        None => {
            primary = primary
                .child(rune_row(
                    state,
                    &primary_chosen[0..1],
                    primary_chosen,
                    px(40.),
                    primary_color,
                    100,
                ))
                .child(rune_row(
                    state,
                    &primary_chosen[1..4],
                    primary_chosen,
                    px(30.),
                    primary_color,
                    110,
                ));
        }
    }

    let mut secondary = div()
        .flex()
        .flex_col()
        .items_center()
        .gap(theme::SPACE_2)
        .child(tree_header(state, page.sub_style, sub_tree, sub_color, 1));
    match sub_tree {
        Some(tree) => {
            for (slot, row) in tree.slots.iter().enumerate().skip(1) {
                let ids: Vec<i64> = row.runes.iter().map(|r| r.id).collect();
                secondary = secondary.child(rune_row(
                    state,
                    &ids,
                    sub_chosen,
                    px(28.),
                    sub_color,
                    200 + slot * 10,
                ));
            }
        }
        None => {
            secondary = secondary.child(rune_row(
                state,
                sub_chosen,
                sub_chosen,
                px(28.),
                sub_color,
                200,
            ));
        }
    }

    secondary = secondary.child(div().h(theme::SPACE_1));
    for (i, row) in STAT_SHARD_ROWS.iter().enumerate() {
        let chosen = shards[i];
        let mut ids = row.to_vec();
        if chosen > 0 && !ids.contains(&chosen) {
            // A shard from an older layout: show it next to the current row.
            ids.push(chosen);
        }
        secondary = secondary.child(rune_row(
            state,
            &ids,
            &[chosen],
            px(22.),
            theme::YELLOW,
            300 + i * 10,
        ));
    }

    div()
        .flex()
        .flex_col()
        .gap(theme::SPACE_3)
        .child(block_title("Runes"))
        .child(
            div()
                .flex()
                .items_start()
                .gap(px(40.))
                .child(primary)
                .child(secondary),
        )
}

/// Tree icon and name in the tree color.
fn tree_header(
    state: &AppState,
    style_id: i64,
    tree: Option<&RuneTree>,
    color: Rgba,
    n: usize,
) -> Div {
    div()
        .flex()
        .items_center()
        .gap(theme::SPACE_1)
        .mb(theme::SPACE_1)
        .child(
            div()
                .id(("champ-select-tree", n))
                .child(rune_icon(state.rune_image(style_id), px(20.))),
        )
        .child(
            div()
                .text_size(theme::CAPTION)
                .font_weight(theme::SEMIBOLD)
                .text_color(color)
                .child(tree.map_or_else(|| "Unknown tree".to_owned(), |t| t.name.clone())),
        )
}

/// A row of rune icons; ids in `chosen` get a ring, the others are dimmed.
/// `base` keeps element ids unique across rows.
fn rune_row(
    state: &AppState,
    ids: &[i64],
    chosen: &[i64],
    size: Pixels,
    ring: Rgba,
    base: usize,
) -> Div {
    div()
        .flex()
        .items_center()
        .gap(theme::SPACE_1)
        .children(ids.iter().enumerate().map(|(i, &id)| {
            let selected = chosen.contains(&id);
            let name = state
                .static_data
                .as_ref()
                .and_then(|d| d.rune(id))
                .map_or_else(|| format!("Rune {id}"), |r| r.name.clone());
            div()
                .id(ElementId::from(("champ-select-rune", base + i)))
                .p(px(1.))
                .border_2()
                .rounded_full()
                .border_color(if selected {
                    ring
                } else {
                    theme::alpha(ring, 0.)
                })
                .when(!selected, |d| d.opacity(DIM))
                .tooltip(tooltip(name))
                .child(rune_icon(state.rune_image(id), size))
        }))
}

// ---------------------------------------------------------------- spells and items

/// Summoner spells, starting items, core path, boots and situational items.
fn spells_and_items(state: &AppState, build: &Build) -> Div {
    let spells = div().flex().gap(theme::SPACE_2).children(
        build
            .spells
            .iter()
            .enumerate()
            .filter(|(_, key)| **key > 0)
            .map(|(i, &key)| {
                div()
                    .id(("champ-select-spell", i))
                    .flex()
                    .items_center()
                    .gap(theme::SPACE_2)
                    .tooltip(tooltip(spell_name(state, key)))
                    .child(item_icon(state.spell_image(key), BUILD_ICON))
                    .child(
                        div()
                            .text_size(theme::CAPTION)
                            .text_color(theme::TEXT_SECONDARY)
                            .child(spell_name(state, key)),
                    )
            }),
    );

    let core = div().flex().items_center().gap(px(3.)).children(
        build.core_items.iter().enumerate().flat_map(|(i, &id)| {
            let arrow = (i > 0).then(|| icon_arrow().into_any_element());
            arrow.into_iter().chain(std::iter::once(item_cell(
                state,
                "champ-select-core",
                i,
                id,
            )))
        }),
    );

    let mut column = div()
        .w(px(240.))
        .flex_none()
        .flex()
        .flex_col()
        .gap(theme::SPACE_3)
        .child(block_title("Summoner spells"))
        .child(spells)
        .child(block_title("Items"))
        .child(item_group(
            "STARTING ITEMS",
            item_wrap(state, "champ-select-start", &build.starting_items),
        ))
        .child(item_group(
            "CORE BUILD",
            if build.core_items.is_empty() {
                no_data()
            } else {
                core
            },
        ))
        .child(item_group(
            "BOOTS",
            match build.boots {
                Some(id) => div()
                    .flex()
                    .child(item_cell(state, "champ-select-boots", 0, id)),
                None => no_data().child(" (no boots)"),
            },
        ));
    column = column.child(item_group(
        "SITUATIONAL",
        item_wrap(state, "champ-select-situational", &build.situational_items),
    ));
    column
}

fn icon_arrow() -> impl IntoElement {
    crate::components::icon(icons::CHEVRON_RIGHT, px(14.), theme::TEXT_HINT)
}

fn item_group(label: &'static str, content: Div) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(theme::SPACE_1)
        .child(group_label(label))
        .child(content)
}

/// Item icons that wrap, six per row, or a dash when there are none.
fn item_wrap(state: &AppState, id: &'static str, items: &[i64]) -> Div {
    if items.is_empty() {
        return no_data();
    }
    div()
        .flex()
        .flex_wrap()
        .gap(px(3.))
        .max_w(BUILD_ICON * 6. + px(3. * 5.))
        .children(
            items
                .iter()
                .enumerate()
                .map(|(i, &item)| item_cell(state, id, i, item)),
        )
}

/// An item icon with its name as tooltip.
fn item_cell(state: &AppState, id: &'static str, index: usize, item: i64) -> AnyElement {
    let name = state
        .static_data
        .as_ref()
        .and_then(|d| d.item(item))
        .map_or_else(|| format!("Item {item}"), |i| i.name.clone());
    div()
        .id((id, index))
        .tooltip(tooltip(name))
        .child(item_icon(state.item_image(item), BUILD_ICON))
        .into_any_element()
}

fn no_data() -> Div {
    div()
        .flex()
        .text_size(theme::CAPTION)
        .text_color(theme::TEXT_HINT)
        .child("--")
}

fn spell_name(state: &AppState, key: i64) -> String {
    state
        .static_data
        .as_ref()
        .and_then(|d| d.summoner_spell(key))
        .map_or_else(|| format!("Spell {key}"), |s| s.name.clone())
}

// ---------------------------------------------------------------- skills

/// Skill max order and the Q/W/E/R by level grid.
fn skills_block(build: &Build) -> Div {
    let max_order = div()
        .flex()
        .flex_col()
        .gap(theme::SPACE_2)
        .child(block_title("Skill max order"))
        .child(div().flex().items_center().gap(theme::SPACE_1).children(
            build.skill_max.iter().enumerate().flat_map(|(i, &skill)| {
                let arrow = (i > 0).then(|| icon_arrow().into_any_element());
                arrow
                    .into_iter()
                    .chain(std::iter::once(skill_key(skill).into_any_element()))
            }),
        ));

    let grid = if build.skill_order.is_empty() {
        div()
            .flex()
            .flex_col()
            .gap(theme::SPACE_2)
            .child(block_title("Skill order"))
            .child(no_data().child(" (no timeline data)"))
    } else {
        div()
            .flex()
            .flex_col()
            .gap(theme::SPACE_2)
            .child(block_title("Skill order"))
            .child(skill_grid(&build.skill_order))
    };

    div()
        .flex()
        .flex_wrap()
        .items_start()
        .gap(theme::SPACE_6)
        .child(max_order)
        .child(grid)
}

/// A 32px key box with the letter in the ability color.
fn skill_key(skill: Skill) -> Div {
    let color = skill_color(skill);
    div()
        .size(px(32.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(theme::RADIUS_SMALL)
        .border_2()
        .border_color(color)
        .bg(theme::RAISED)
        .text_size(theme::BODY)
        .font_weight(theme::BOLD)
        .text_color(color)
        .child(skill.as_char().to_string())
}

/// 19 columns: the key, then levels 1 to 18. The taken skill at each level
/// shows its letter.
fn skill_grid(order: &[Skill]) -> Div {
    let header = div()
        .flex()
        .gap(px(2.))
        .child(div().w(CELL_W).flex_none())
        .children((1..=LEVELS).map(|level| {
            div()
                .w(CELL_W)
                .flex_none()
                .flex()
                .justify_center()
                .text_size(theme::MICRO)
                .text_color(theme::TEXT_SECONDARY)
                .child(level.to_string())
        }));
    let rows = [Skill::Q, Skill::W, Skill::E, Skill::R].map(|skill| {
        let color = skill_color(skill);
        div()
            .flex()
            .gap(px(2.))
            .child(
                div()
                    .w(CELL_W)
                    .h(CELL_H)
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(theme::CAPTION)
                    .font_weight(theme::BOLD)
                    .text_color(color)
                    .child(skill.as_char().to_string()),
            )
            .children((0..LEVELS).map(move |level| {
                let taken = order.get(level) == Some(&skill);
                div()
                    .w(CELL_W)
                    .h(CELL_H)
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(3.))
                    .bg(if taken {
                        theme::mix(theme::RAISED, color, 0.18)
                    } else {
                        theme::RAISED
                    })
                    .text_size(theme::CAPTION)
                    .font_weight(theme::BOLD)
                    .text_color(color)
                    .when(taken, |d| d.child(skill.as_char().to_string()))
            }))
    });
    div()
        .flex()
        .flex_col()
        .gap(px(2.))
        .child(header)
        .children(rows)
}

fn skill_color(skill: Skill) -> Rgba {
    match skill {
        Skill::Q => theme::KEY_Q,
        Skill::W => theme::KEY_W,
        Skill::E => theme::KEY_E,
        Skill::R => theme::KEY_R,
    }
}

// ---------------------------------------------------------------- formatting

/// `12345` as `"12,345"`.
fn thousands(n: u64) -> String {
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

/// `["a", "b", "c"]` as `"a, b and c"`.
fn join_words(words: &[&str]) -> String {
    match words {
        [] => String::new(),
        [one] => (*one).to_owned(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_thousands() {
        assert_eq!(thousands(0), "0");
        assert_eq!(thousands(999), "999");
        assert_eq!(thousands(1_000), "1,000");
        assert_eq!(thousands(1_234_567), "1,234,567");
    }

    #[test]
    fn joins_words() {
        assert_eq!(join_words(&[]), "");
        assert_eq!(join_words(&["runes"]), "runes");
        assert_eq!(join_words(&["runes", "items"]), "runes and items");
        assert_eq!(join_words(&["a", "b", "c"]), "a, b and c");
    }

    #[test]
    fn labels_phases_and_queues() {
        assert_eq!(phase_label("BAN_PICK"), "Bans and picks");
        assert_eq!(phase_label("SOMETHING_NEW"), "something new");
        assert_eq!(queue_name(420), "Ranked Solo/Duo");
        assert_eq!(queue_name(12345), "Queue 12345");
    }
}
