//! Live Game (docs/UI_REFERENCE.md, "Live game"): every player of the
//! running game as a card, the teams' damage profiles and a build panel.
//!
//! ```text
//! Summoner's Rift and ARAM               Arena
//!   team damage   enemy damage             build panel (prismatic, common,
//!   5 ally cards  (208x353, 4px gaps)        starting items, skill order)
//!   5 enemy cards                          lobby damage
//!   build panel                            16 cards, 6 per row
//! ```
//!
//! A card shows a rank crest and division, wins and losses, the three
//! highest mastery champions, the Riot ID, the champion with its loading
//! art behind the card, mastery level, the player's win rate, KDA and
//! average K / D / A on the champion in recent games, and the champion's
//! damage split (physical, magic, true). Premade groups get a DUO or TRIO
//! badge. ARAM cards leave out the record; Arena cards are smaller
//! (172x330, 6 per row). On the Howling Abyss the build panel shows ARAM
//! builds, and ARAM Mayhem leaves out the rune page, like the reference.
//!
//! Data: `state.live_roster` (rl_engine::live_game) and, for the build
//! panel, `state.live_build` through `AppState::load_live_build`.
//! States: no game (empty state, or the last game's summary from
//! `views::post_game`), the roster loading (skeleton cards at final size),
//! and the roster failing (error state with the reason).

use std::sync::Arc;

use gpui::{
    AnchoredPositionMode, AnyElement, Context, Div, Entity, IntoElement, ObjectFit, Pixels, Render,
    Rgba, SharedString, Stateful, Subscription, Window, anchored, div, linear_color_stop,
    linear_gradient, point, prelude::*, px,
};
use rl_engine::blitz::{BuildFilter, DamageShare, Queue, RankFilter};
use rl_engine::builds::blitz_grade;
use rl_engine::content::AugmentMode;
use rl_engine::profile::queue;
use rl_engine::settings::BuildSource;
use rl_engine::stats::{Role, Skill};
use rl_engine::{
    ArenaBuild, AugmentTier, ChampionPart, LiveMode, LiveRoster, PartKey, PartRequest,
    RosterPlayer, SourcedBuild, TieredItem,
};

use crate::assets::icons;
use crate::components::{
    avatar, card, champion_icon, dropdown_button, empty_state, error_state, icon, item_icon,
    rank_crest, role_icon, role_name, skeleton, skeleton_rounded, tabular, tooltip, truncate_chars,
};
use crate::sized_image::sized_img;
use crate::state::{AppState, PartState};
use crate::theme;
use crate::views::build_widget::{
    BuildExtras, build_list_row, item_groups, key_color, rune_page, skill_order_with,
};
use crate::views::champ_select::{open_champion_on_click, player_name};
use crate::views::match_detail::MatchDetailPage;
use crate::views::match_detail::hero::{augment_icon, augments_of};
use crate::views::stats_common::tier_shield_on_icon;

/// Card size on Summoner's Rift and ARAM.
const CARD_W: Pixels = px(208.);
const CARD_H: Pixels = px(353.);
/// Arena card size (6 per row).
const ARENA_CARD_W: Pixels = px(172.);
const ARENA_CARD_H: Pixels = px(330.);
const ARENA_PER_ROW: usize = 6;
/// Gap between cards in a row.
const CARD_GAP: Pixels = px(4.);
/// Gap between the ally and enemy rows.
const ROW_GAP: Pixels = px(16.);
/// Height of the team damage bars.
const DAMAGE_BAR_H: Pixels = px(29.);
/// Height of the damage bars on a card.
const CARD_BAR_H: Pixels = px(23.);
/// Width of the true damage box.
const TRUE_BOX_W: Pixels = px(38.);
/// Champion portrait on a card.
const PORTRAIT: Pixels = px(40.);
/// Top mastery champion icons.
const TOP_ICON: Pixels = px(16.);
/// Splash art behind the build panel (Data Dragon splashes are 1215x717).
const SPLASH_W: Pixels = px(760.);
const SPLASH_H: Pixels = px(448.);
/// Width of the build list column and its background.
const LIST_W: Pixels = px(328.);
const LIST_BG: Rgba = theme::hex(0x1A1D24);
/// Card border, the reference's dark ring inside it, and the gray border of
/// unranked players.
const CARD_RING: Rgba = theme::SHADE10;
const CARD_BG: Rgba = theme::SHADE8;
/// Fill of the "No damage data" bar.
const TRUE_FILL: Rgba = theme::SHADE6;

/// A dropdown entry: icon, label and what picking it does.
type MenuOption = (
    Option<AnyElement>,
    SharedString,
    Box<dyn Fn(&mut LiveGamePage)>,
);

const SORTS: [&str; 3] = ["Best", "Win Rate", "Common"];

/// The build variants of the panel, or why there are none.
enum Variants {
    /// The request is on its way.
    Loading,
    /// No build: the reason.
    Missing(String),
    /// The ARAM build request failed: the reason and the request to retry.
    Failed(String, PartRequest),
    /// The variants, best first, and the patch of the data.
    Ready(Vec<SourcedBuild>, Option<String>),
}

/// Which dropdown of the build panel is open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Menu {
    Champion,
    Role,
    Versus,
}

/// The Live Game page.
pub struct LiveGamePage {
    state: Entity<AppState>,
    _observe: Subscription,
    /// Build list sort: Best, Win Rate or Common.
    sort: usize,
    /// Selected build variant.
    variant: usize,
    /// Champion shown in the build panel; `None` is the local player's.
    champion: Option<i64>,
    /// Role of the build panel; `None` is the local player's position.
    role: Option<Role>,
    /// Opponent of the matchup builds; `None` is the lane opponent.
    versus: Option<i64>,
    menu: Option<Menu>,
    /// Game id the selection belongs to; a new game resets it.
    game_id: u64,
    /// The match details of the game that just ended, once it is in the
    /// match history.
    post_game: Entity<MatchDetailPage>,
}

impl LiveGamePage {
    /// Creates the page.
    pub fn new(state: Entity<AppState>, cx: &mut Context<Self>) -> Self {
        let _observe = cx.observe(&state, |_, _, cx| cx.notify());
        let post_game = cx.new(|cx| MatchDetailPage::embedded(state.clone(), cx));
        Self {
            state,
            _observe,
            post_game,
            sort: 0,
            variant: 0,
            champion: None,
            role: None,
            versus: None,
            menu: None,
            game_id: 0,
        }
    }
}

impl Render for LiveGamePage {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let state = self.state.read(cx);
        let roster = match &state.live_roster {
            Some(Ok(roster)) => Arc::clone(roster),
            Some(Err(reason)) => {
                let commands = state.commands.clone();
                return page()
                    .child(card().child(error_state(
                        "live-roster-retry",
                        format!("Could not load the players. {reason}"),
                        move |_, _, _| commands.send(rl_engine::Command::Refresh),
                    )))
                    .into_any_element();
            }
            None if state.in_game() || state.live_game.is_some() => {
                return loading(LiveMode::Classic).into_any_element();
            }
            None if state.end_of_game.is_some() => {
                // Once the game is in the match history, show its match
                // details, like the reference; until then the client's end
                // of game stats.
                if let Some((game, puuid)) = super::post_game::listed_game(state) {
                    let shown = state
                        .selected_match
                        .game
                        .as_ref()
                        .is_some_and(|g| g.game_id == game.game_id)
                        && state.selected_match.puuid == puuid;
                    // A hidden copy (preload, page switch) must not change
                    // the match the Match Details page shows.
                    if !shown && !crate::components::drawing_hidden() {
                        let entity = self.state.clone();
                        cx.defer(move |cx| {
                            entity.update(cx, |s, cx| s.show_match(&game, &puuid, cx));
                        });
                    }
                    return page().child(self.post_game.clone()).into_any_element();
                }
                let eog = state.end_of_game.as_deref().cloned();
                return page()
                    .children(eog.map(|eog| super::post_game::summary(&eog, state, &self.state)))
                    .into_any_element();
            }
            None => {
                return page()
                    .child(
                        card().child(
                            empty_state("Not in a game")
                                .flex_col()
                                .gap(theme::SPACE_1)
                                .child(
                                    div().text_color(theme::TEXT_HINT).child(
                                        "Players, ranks and builds appear when a game starts.",
                                    ),
                                ),
                        ),
                    )
                    .into_any_element();
            }
        };

        if roster.game_id != self.game_id {
            self.game_id = roster.game_id;
            self.champion = None;
            self.role = None;
            self.versus = None;
            self.variant = 0;
        }
        let me = roster.me().cloned();
        let champion = self.champion.or(me.as_ref().map(|p| p.champion_id));
        let role = self.role.or(me.as_ref().and_then(|p| p.position));
        let aram_blitz =
            roster.mode == LiveMode::Aram && state.settings.build_source == BuildSource::Blitz;
        if let Some(champion) = champion.filter(|_| !aram_blitz) {
            let wanted = (champion, role);
            if state.live_build.selected != Some(wanted) {
                let entity = self.state.clone();
                cx.defer(move |cx| {
                    entity.update(cx, |s, cx| s.load_live_build(champion, role, cx));
                });
            }
        }

        let state = self.state.read(cx);
        let builds = match roster.mode {
            LiveMode::Arena => self.arena_panel(&roster, state, cx),
            _ => self.build_panel(&roster, champion, role, state, cx),
        };
        match roster.mode {
            LiveMode::Arena => page()
                .child(builds)
                .child(lobby_damage(&roster).mt(PAGE_GAP))
                .child(arena_cards(&roster, state, &self.state).mt(CARDS_GAP)),
            _ => {
                let ally = roster.local_team;
                let enemy = if ally == 200 { 100 } else { 200 };
                page()
                    .child(
                        div()
                            .flex()
                            .gap(px(25.))
                            .child(team_damage("Your Team Damage", roster.team_damage(ally)))
                            .child(team_damage("Enemy Team Damage", roster.team_damage(enemy))),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(ROW_GAP)
                            .mt(CARDS_GAP)
                            .child(card_row(&roster, ally, state, &self.state))
                            .child(card_row(&roster, enemy, state, &self.state)),
                    )
                    .child(builds.mt(PAGE_GAP))
            }
        }
        .into_any_element()
    }
}

/// Space between the sections of the page.
const PAGE_GAP: Pixels = px(20.);
/// Space above the player cards, 8px more than `PAGE_GAP`. The loading
/// skeleton uses it too, so the cards do not move when the roster arrives.
const CARDS_GAP: Pixels = px(28.);

/// The page column. Sections after the first add `PAGE_GAP` as a top
/// margin.
///
/// It is a block, not a flex column: when taffy measures a flex column at
/// its narrowest width, it measures each child at that child's own
/// narrowest width. The build panel then wraps its runes, items and skill
/// order onto extra lines and comes out hundreds of pixels too tall. The
/// player cards make the column's narrowest width equal to its real width,
/// so taffy's cache handed that height to the real layout, and the panel
/// ended far below its last row. A block lays its children out at its own
/// width in both cases.
fn page() -> Div {
    div().pb(theme::SPACE_6)
}

/// Skeletons at final size while the roster loads.
fn loading(mode: LiveMode) -> Div {
    let row = || {
        div()
            .flex()
            .gap(CARD_GAP)
            .children((0..5).map(|_| skeleton_rounded(CARD_W, CARD_H, theme::RADIUS_CARD)))
    };
    let _ = mode;
    page()
        .child(
            div()
                .flex()
                .gap(px(25.))
                .child(skeleton(px(515.), DAMAGE_BAR_H + px(18.)))
                .child(skeleton(px(515.), DAMAGE_BAR_H + px(18.))),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(ROW_GAP)
                .mt(CARDS_GAP)
                .child(row())
                .child(row()),
        )
}

// ---------------------------------------------------------------- damage

/// Fill and 1px border of one damage bar.
#[derive(Clone, Copy)]
struct BarColors {
    /// Left and right end of the fill (a flat fill uses the same color twice).
    fill: (Rgba, Rgba),
    border: Rgba,
}

/// The reference's colors: team bars shade from left to right, card bars
/// are flat.
const TEAM_AD: BarColors = BarColors {
    fill: (theme::hex(0x2C1E21), theme::hex(0x40282C)),
    border: theme::hex(0x602C2E),
};
const TEAM_AP: BarColors = BarColors {
    fill: (theme::hex(0x332D3C), theme::hex(0x282B3E)),
    border: theme::hex(0x45446A),
};
const TEAM_TRUE: BarColors = BarColors {
    fill: (theme::hex(0x34363E), theme::hex(0x34363E)),
    border: theme::hex(0x67686E),
};
const CARD_AD: BarColors = BarColors {
    fill: (theme::hex(0x382127), theme::hex(0x382127)),
    border: theme::hex(0x56292E),
};
const CARD_AP: BarColors = BarColors {
    fill: (theme::hex(0x25283F), theme::hex(0x25283F)),
    border: theme::hex(0x32365A),
};
const CARD_TRUE: BarColors = BarColors {
    fill: (theme::hex(0x383A40), theme::hex(0x383A40)),
    border: theme::hex(0x56585D),
};

/// Damage bars: "57% AD" and "35% AP" sized by share and the true damage
/// box. Team bars (`card == false`) put AD first and add the "AD"/"AP"
/// suffix. Card bars put AP first, like the reference, and leave out a
/// share under 2%.
fn damage_bars(split: Option<DamageShare>, height: Pixels, text: Pixels, card: bool) -> Div {
    let Some(split) = split else {
        return div()
            .h(height)
            .flex()
            .items_center()
            .px(theme::SPACE_2)
            .rounded(theme::RADIUS_SMALL)
            .bg(TRUE_FILL)
            .text_size(text)
            .text_color(theme::TEXT_HINT)
            .child("No damage data");
    };
    let pct = |v: f64| format!("{:.0}%", (v * 100.0).round());
    let shown = |v: f64| !card || v >= 0.02;
    // Flex grow factors that sum to 1 split all the free space.
    let total = [split.physical, split.magic]
        .into_iter()
        .filter(|&v| shown(v))
        .sum::<f64>()
        .max(f64::EPSILON);
    let fill = |d: Div, colors: BarColors| {
        d.bg(linear_gradient(
            90.,
            linear_color_stop(colors.fill.0, 0.0),
            linear_color_stop(colors.fill.1, 1.0),
        ))
        .border_1()
        .border_color(colors.border)
    };
    let bar = |share: f64, colors: BarColors, color: Rgba, label: String| {
        let mut d = fill(
            div()
                .flex_grow()
                .flex_basis(px(0.))
                .min_w(if card { px(26.) } else { px(28.) })
                .h_full()
                .flex()
                .items_center()
                .px(if card { px(5.) } else { px(8.) })
                .rounded(theme::RADIUS_SMALL)
                .text_size(text)
                .font_weight(theme::BOLD)
                .text_color(color)
                .child(label),
            colors,
        );
        d.style().flex_grow = Some((share / total).max(0.02) as f32);
        d
    };
    let suffix = |s: &str| if card { String::new() } else { format!(" {s}") };
    let ad = shown(split.physical).then(|| {
        bar(
            split.physical,
            if card { CARD_AD } else { TEAM_AD },
            theme::AD,
            format!("{}{}", pct(split.physical), suffix("AD")),
        )
    });
    let ap = shown(split.magic).then(|| {
        bar(
            split.magic,
            if card { CARD_AP } else { TEAM_AP },
            theme::AP,
            format!("{}{}", pct(split.magic), suffix("AP")),
        )
    });
    let (first, second) = if card { (ap, ad) } else { (ad, ap) };
    let true_box = fill(
        div()
            .flex_none()
            .h_full()
            .flex()
            .items_center()
            .justify_center()
            .rounded(theme::RADIUS_SMALL)
            .text_size(text)
            .font_weight(theme::BOLD)
            .text_color(theme::TRUE_DMG)
            .child(pct(split.true_damage)),
        if card { CARD_TRUE } else { TEAM_TRUE },
    )
    .map(|d| {
        if card {
            d.w(px(26.))
        } else {
            d.min_w(TRUE_BOX_W).px(px(6.))
        }
    });
    div()
        .flex()
        .h(height)
        .gap(px(4.))
        .child(
            div()
                .flex()
                .flex_1()
                .h_full()
                .gap(px(4.))
                .children(first)
                .children(second),
        )
        .child(true_box)
}

/// "Your Team Damage" label over the team's bars.
fn team_damage(label: &'static str, split: Option<DamageShare>) -> Div {
    div()
        .flex()
        .flex_col()
        .flex_1()
        .gap(px(1.))
        .child(
            div()
                .text_size(theme::META)
                .line_height(px(15.))
                .text_color(theme::SHADE4)
                .child(label),
        )
        .child(damage_bars(split, DAMAGE_BAR_H, theme::BODY, false))
}

/// Arena: "Lobby Damage" over the whole lobby's bars.
fn lobby_damage(roster: &LiveRoster) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(3.))
        .child(
            div()
                .text_size(theme::META)
                .text_color(theme::SHADE4)
                .child("Lobby Damage"),
        )
        .child(damage_bars(
            roster.lobby_damage(),
            DAMAGE_BAR_H,
            theme::BODY,
            false,
        ))
}

// ---------------------------------------------------------------- cards

fn card_row(roster: &LiveRoster, team: i64, state: &AppState, entity: &Entity<AppState>) -> Div {
    div()
        .flex()
        .gap(CARD_GAP)
        .children(roster.team(team).enumerate().map(|(i, p)| {
            player_card(
                team as usize * 10 + i,
                p,
                roster,
                state,
                entity,
                (CARD_W, CARD_H),
            )
        }))
}

fn arena_cards(roster: &LiveRoster, state: &AppState, entity: &Entity<AppState>) -> Div {
    let players: Vec<&RosterPlayer> = roster.players.iter().collect();
    div()
        .flex()
        .flex_col()
        .gap(CARD_GAP)
        .children(
            players
                .chunks(ARENA_PER_ROW)
                .enumerate()
                .map(|(row, chunk)| {
                    div()
                        .flex()
                        .gap(CARD_GAP)
                        .children(chunk.iter().enumerate().map(|(i, p)| {
                            player_card(
                                row * ARENA_PER_ROW + i,
                                p,
                                roster,
                                state,
                                entity,
                                (ARENA_CARD_W, ARENA_CARD_H),
                            )
                        }))
                }),
        )
}

/// "DUO" or "TRIO" for premade groups.
pub(crate) fn party_label(size: u8) -> Option<&'static str> {
    match size {
        2 => Some("DUO"),
        3 => Some("TRIO"),
        4 => Some("QUAD"),
        5 => Some("FULL"),
        _ => None,
    }
}

/// "II" for divisions, empty for apex tiers.
pub(crate) fn roman(division: &str) -> String {
    division.trim().to_owned()
}

fn player_card(
    index: usize,
    p: &RosterPlayer,
    roster: &LiveRoster,
    state: &AppState,
    entity: &Entity<AppState>,
    (w, h): (Pixels, Pixels),
) -> Stateful<Div> {
    let tier = p.rank.as_ref().map_or("", |r| r.tier.as_str());
    let colors = theme::rank_colors(tier);
    let ranked = p.rank.is_some();
    let border = if ranked {
        theme::mix(theme::SHADE10, colors.fill, 0.35)
    } else {
        theme::SHADE6
    };
    // Arena cards are smaller; ARAM cards leave out the record.
    let compact = w < px(180.);
    let portrait_size = if compact { px(32.) } else { PORTRAIT };
    let classic = roster.mode != LiveMode::Aram;
    let champion_name = state
        .champion_name(p.champion_id)
        .unwrap_or("Unknown")
        .to_uppercase();
    let art = state.champion_loading_image(p.champion_id);

    let background = div()
        .absolute()
        .inset_0()
        .rounded(theme::RADIUS_CARD)
        .overflow_hidden()
        .bg(CARD_BG)
        .when_some(art, |d, path| {
            d.child(
                sized_img(path)
                    .absolute()
                    .inset_0()
                    .size_full()
                    .object_fit(ObjectFit::Cover)
                    .opacity(0.22),
            )
        })
        .child(div().absolute().inset_0().bg(linear_gradient(
            180.,
            linear_color_stop(theme::alpha(CARD_BG, 0.2), 0.0),
            linear_color_stop(CARD_BG, 0.78),
        )));

    let header = div()
        .flex()
        .flex_col()
        .items_center()
        .h(px(72.))
        .pt(if compact { px(14.) } else { px(16.) })
        .line_height(px(15.))
        .when(ranked, |d| {
            let rank = p.rank.as_ref();
            d.child(
                div()
                    .text_size(theme::META)
                    .font_weight(theme::BOLD)
                    .text_color(colors.text)
                    .child(rank.map(|r| roman(&r.division)).unwrap_or_default()),
            )
            .child(
                tabular(div())
                    .text_size(if compact { theme::MICRO } else { theme::META })
                    .font_weight(theme::SEMIBOLD)
                    .text_color(colors.text)
                    .child(rank.map_or(String::new(), |r| format!("{}W - {}L", r.wins, r.losses))),
            )
        });

    let name = div()
        .flex()
        .flex_col()
        .items_center()
        .gap(px(1.))
        .when(!compact, |d| d.mt(px(6.)))
        .px(theme::SPACE_2)
        .child(player_name(
            ("live-player-name", index),
            entity,
            (!p.tag_line.is_empty())
                .then(|| format!("{}#{}", p.game_name, p.tag_line))
                .as_deref(),
            div()
                .text_size(if compact { theme::META } else { px(14.) })
                .when(!compact, |d| d.line_height(px(19.)))
                .font_weight(theme::BOLD)
                .text_color(theme::TEXT)
                .child(truncate_chars(
                    &p.game_name,
                    if w > px(180.) { 18 } else { 15 },
                )),
        ))
        .child(
            div()
                .text_size(if compact { px(9.) } else { theme::MICRO })
                .font_weight(theme::SEMIBOLD)
                .text_color(theme::hex(0x828186))
                .child(champion_name.clone()),
        );

    let portrait = div()
        .flex()
        .justify_center()
        .mt(if compact { px(35.) } else { px(40.) })
        .child(open_champion_on_click(
            ("live-player-champion", index),
            entity,
            p.champion_id,
            div()
                .size(portrait_size)
                .rounded_full()
                .overflow_hidden()
                .child(avatar(
                    state.champion_image(p.champion_id),
                    &champion_name,
                    portrait_size,
                )),
        ));

    let gray = theme::hex(0x999CA3);
    // An unknown level leaves the line empty at its height.
    let mastery = div()
        .h(if compact { px(13.) } else { px(15.) })
        .text_size(if compact { theme::MICRO } else { theme::META })
        .font_weight(theme::SEMIBOLD)
        .text_color(gray)
        .children(p.mastery_level.map(|level| format!("Mastery {level}")));
    let stats = if classic {
        let record = p.record.filter(|r| r.games > 0);
        let wr = record.and_then(|r| r.win_rate());
        let wr_color = match wr {
            Some(v) if v >= 0.5 => theme::WIN,
            Some(_) => theme::LOSS,
            None => gray,
        };
        // Empty cells are dimmer, and skip tabular figures, which would
        // widen the "--" placeholders.
        let empty = theme::SHADE4;
        let cell = |text: String, color: Rgba, bold: bool| {
            div()
                .flex_1()
                .text_size(if compact { px(9.) } else { theme::CAPTION })
                .line_height(if compact { px(11.) } else { px(16.) })
                .font_weight(if bold { theme::BOLD } else { theme::SEMIBOLD })
                .text_color(if record.is_some() { color } else { empty })
                .when(record.is_some(), tabular)
                .child(text)
        };
        let (k, d, a) = record.map_or((0.0, 0.0, 0.0), |r| r.averages());
        div()
            .flex()
            .flex_col()
            .items_center()
            .gap(if compact { px(2.) } else { px(6.) })
            .child(mastery)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .w(if compact { px(110.) } else { px(130.) })
                    .child(
                        div()
                            .flex()
                            .text_center()
                            .child(cell(
                                wr.map_or("-- WR".into(), |v| format!("{:.0}% WR", v * 100.0)),
                                wr_color,
                                wr.is_some(),
                            ))
                            .child(cell(
                                record.map_or("-- KDA".into(), |r| format!("{:.1} KDA", r.kda())),
                                gray,
                                false,
                            )),
                    )
                    .child(
                        div()
                            .flex()
                            .text_center()
                            .child(cell(
                                record.map_or("-- Games".into(), |r| format!("{} Games", r.games)),
                                gray,
                                false,
                            ))
                            .child(cell(
                                record.map_or("- / - / -".into(), |_| {
                                    format!("{k:.0} / {d:.0} / {a:.0}")
                                }),
                                gray,
                                false,
                            )),
                    ),
            )
    } else {
        // ARAM cards show only the mastery, like the reference.
        div().flex().flex_col().items_center().child(mastery)
    };

    let top_icons = div()
        .absolute()
        .top(px(6.))
        .right(px(5.))
        .flex()
        .gap(px(4.))
        .children(p.top_champions.iter().take(3).map(|&c| {
            div()
                .size(TOP_ICON)
                .rounded_full()
                .overflow_hidden()
                .child(avatar(state.champion_image(c), "", TOP_ICON))
        }));

    let crest = ranked.then(|| {
        div()
            .absolute()
            .top(px(-11.5))
            .left_0()
            .right_0()
            .flex()
            .justify_center()
            .child(rank_crest(tier, px(25.), colors.fill))
    });

    let party = party_label(p.party_size).map(|label| {
        div()
            .absolute()
            .top(px(8.))
            .left(px(8.))
            .flex()
            .items_center()
            .gap(px(3.))
            .px(px(4.))
            .h(px(16.))
            .rounded(px(4.))
            .bg(theme::alpha(theme::WIN, 0.12))
            .child(div().size(px(6.)).rounded_full().bg(theme::WIN))
            .child(
                div()
                    .text_size(theme::MICRO)
                    .font_weight(theme::BOLD)
                    .text_color(theme::WIN)
                    .child(label),
            )
    });

    let bars = div()
        .absolute()
        .left(px(10.))
        .right(px(10.))
        .bottom(px(14.))
        .child(damage_bars(
            roster.damage.get(&p.champion_id).copied(),
            CARD_BAR_H,
            theme::CAPTION,
            true,
        ));

    div()
        .id(("live-card", index))
        .relative()
        .flex_none()
        .w(w)
        .h(h)
        .rounded(theme::RADIUS_CARD)
        .border_2()
        .border_color(border)
        .child(background)
        .child(
            div()
                .absolute()
                .inset_0()
                .rounded(px(8.))
                .border_2()
                .border_color(CARD_RING),
        )
        .child(
            div()
                .relative()
                .flex()
                .flex_col()
                .size_full()
                .child(header)
                .child(name)
                .child(portrait)
                .child(
                    div()
                        .mt(if compact { px(22.) } else { px(44.) })
                        .child(stats),
                ),
        )
        .child(top_icons)
        .children(crest)
        .children(party)
        .child(bars)
}

// ---------------------------------------------------------------- builds

impl LiveGamePage {
    fn set_menu(&mut self, menu: Option<Menu>, cx: &mut Context<Self>) {
        self.menu = if self.menu == menu { None } else { menu };
        cx.notify();
    }

    /// The "Builds" badge over the panel.
    fn badge() -> Div {
        div()
            .flex()
            .items_center()
            .gap(theme::SPACE_2)
            .h(theme::CONTROL_HEIGHT)
            .px(theme::SPACE_3)
            .rounded(theme::RADIUS_SMALL)
            .bg(theme::SHADE5)
            .text_size(theme::LABEL)
            .font_weight(theme::SEMIBOLD)
            .text_color(theme::TEXT)
            .child(icon(icons::BUILDS, px(16.), theme::TEXT))
            .child("Builds")
    }

    fn dropdown(
        &self,
        which: Menu,
        leading: Option<AnyElement>,
        label: SharedString,
        width: Pixels,
        options: Vec<MenuOption>,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let open = self.menu == Some(which);
        let trigger = dropdown_button(("live-dd", which as usize), leading, label)
            .w(width)
            .on_click(cx.listener(move |this, _, _, cx| this.set_menu(Some(which), cx)));
        let menu = div()
            .id(("live-dd-menu", which as usize))
            .occlude()
            .flex()
            .flex_col()
            .w(width)
            .max_h(px(320.))
            .overflow_y_scroll()
            .p(theme::SPACE_1)
            .bg(theme::RAISED)
            .border_1()
            .border_color(theme::BORDER)
            .rounded(theme::RADIUS_SMALL)
            .children(
                options
                    .into_iter()
                    .enumerate()
                    .map(|(i, (lead, text, apply))| {
                        div()
                            .id(("live-dd-option", which as usize * 100 + i))
                            .flex()
                            .items_center()
                            .gap(theme::SPACE_2)
                            .h(px(32.))
                            .px(theme::SPACE_2)
                            .rounded(px(4.))
                            .cursor_pointer()
                            .hover(|s| s.bg(theme::SHADE5))
                            .text_size(theme::LABEL)
                            .text_color(theme::TEXT)
                            .children(lead)
                            .child(text)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                apply(this);
                                this.menu = None;
                                this.variant = 0;
                                cx.notify();
                            }))
                    }),
            );
        div()
            .id(("live-dd-wrap", which as usize))
            .relative()
            .child(trigger)
            .when(open, |d| {
                d.on_mouse_down_out(cx.listener(|this, _, _, cx| {
                    this.menu = None;
                    cx.notify();
                }))
                .child(crate::components::page_popup(
                    anchored()
                        .position_mode(AnchoredPositionMode::Local)
                        .position(point(px(0.), theme::CONTROL_HEIGHT + theme::SPACE_1))
                        .snap_to_window_with_margin(theme::SPACE_2)
                        .child(menu),
                ))
            })
    }

    fn champion_option(
        state: &AppState,
        champion_id: i64,
        size: Pixels,
    ) -> (Option<AnyElement>, SharedString) {
        let name = state
            .champion_name(champion_id)
            .unwrap_or("Unknown")
            .to_owned();
        (
            Some(
                div()
                    .size(size)
                    .rounded(px(4.))
                    .overflow_hidden()
                    .child(champion_icon(
                        state.champion_image(champion_id),
                        &name,
                        size,
                    ))
                    .into_any_element(),
            ),
            name.into(),
        )
    }

    /// Champion, role and opponent dropdowns of Summoner's Rift; only the
    /// champion in other modes.
    fn controls(
        &self,
        roster: &LiveRoster,
        champion: Option<i64>,
        role: Option<Role>,
        state: &AppState,
        cx: &Context<Self>,
    ) -> Div {
        let Some(champion) = champion else {
            return div();
        };
        let (lead, label) = Self::champion_option(state, champion, px(20.));
        let champions: Vec<_> = roster
            .players
            .iter()
            .map(|p| {
                let (lead, text) = Self::champion_option(state, p.champion_id, px(20.));
                let id = p.champion_id;
                (
                    lead,
                    text,
                    Box::new(move |this: &mut Self| this.champion = Some(id))
                        as Box<dyn Fn(&mut Self)>,
                )
            })
            .collect();
        let mut row = div()
            .flex()
            .items_center()
            .gap(theme::SPACE_2)
            .child(self.dropdown(Menu::Champion, lead, label, px(124.), champions, cx));
        if roster.mode != LiveMode::Classic {
            return row;
        }
        let roles: Vec<_> = Role::ALL
            .into_iter()
            .map(|r| {
                (
                    Some(role_icon(Some(r), px(16.), theme::TEXT_LABEL).into_any_element()),
                    SharedString::from(role_name(Some(r))),
                    Box::new(move |this: &mut Self| this.role = Some(r)) as Box<dyn Fn(&mut Self)>,
                )
            })
            .collect();
        row = row.child(self.dropdown(
            Menu::Role,
            Some(role_icon(role, px(16.), theme::TEXT_LABEL).into_any_element()),
            role_name(role).into(),
            px(110.),
            roles,
            cx,
        ));
        let me_team = roster
            .players
            .iter()
            .find(|p| p.champion_id == champion)
            .map_or(roster.local_team, |p| p.team);
        let opponents: Vec<&RosterPlayer> = roster
            .players
            .iter()
            .filter(|p| p.team != me_team)
            .collect();
        let lane_opponent = opponents
            .iter()
            .find(|p| role.is_some() && p.position == role)
            .or(opponents.first())
            .map(|p| p.champion_id);
        if let Some(versus) = self.versus.or(lane_opponent) {
            let (lead, label) = Self::champion_option(state, versus, px(20.));
            let options: Vec<_> = opponents
                .iter()
                .map(|p| {
                    let (lead, text) = Self::champion_option(state, p.champion_id, px(20.));
                    let id = p.champion_id;
                    (
                        lead,
                        text,
                        Box::new(move |this: &mut Self| this.versus = Some(id))
                            as Box<dyn Fn(&mut Self)>,
                    )
                })
                .collect();
            row = row
                .child(
                    div()
                        .text_size(theme::LABEL)
                        .font_weight(theme::BOLD)
                        .text_color(theme::TEXT)
                        .child("vs"),
                )
                .child(self.dropdown(Menu::Versus, lead, label, px(110.), options, cx));
        }
        row
    }

    fn panel_header(&self, controls: Div) -> Div {
        div()
            .flex()
            .items_center()
            .justify_between()
            .child(Self::badge())
            .child(controls)
    }

    /// The build variants of the panel's champion: ARAM builds from
    /// Blitz.gg on the Howling Abyss, else the champion's builds for the
    /// role (`state.live_build`), with the patch of the data.
    fn variants(
        roster: &LiveRoster,
        champion: Option<i64>,
        role: Option<Role>,
        state: &AppState,
    ) -> Variants {
        let Some(champion_id) = champion else {
            return Variants::Missing("No champion to show a build for.".into());
        };
        if roster.mode == LiveMode::Aram && state.settings.build_source == BuildSource::Blitz {
            let request = PartRequest {
                champion_id,
                role: None,
                key: PartKey::Builds {
                    queue: Queue::Aram,
                    filter: BuildFilter::default(),
                },
                rank: RankFilter::default(),
            };
            return match state.champion_part(request) {
                PartState::Loading => Variants::Loading,
                PartState::Failed(e) => {
                    Variants::Failed(format!("Could not load the build. {e}"), request)
                }
                PartState::Ready(part, _) => match &*part {
                    ChampionPart::Builds(list) if !list.is_empty() => {
                        let variants: Vec<SourcedBuild> =
                            list.iter().map(SourcedBuild::from_page).collect();
                        let patch = variants.iter().find_map(|v| v.patch.clone());
                        Variants::Ready(variants, patch)
                    }
                    _ => Variants::Missing("Blitz.gg has no ARAM build for this champion.".into()),
                },
            };
        }
        let view = state.live_build.build.as_ref().filter(|v| {
            v.champion_id == champion_id && state.live_build.selected == Some((champion_id, role))
        });
        match view {
            None => Variants::Loading,
            Some(view) if view.variants.is_empty() && view.build.is_none() => Variants::Missing(
                view.blitz_error
                    .clone()
                    .unwrap_or_else(|| "No build for this champion.".into()),
            ),
            Some(view) => {
                let variants = if view.variants.is_empty() {
                    view.build.iter().cloned().collect()
                } else {
                    view.variants.clone()
                };
                Variants::Ready(variants, view.patch.clone())
            }
        }
    }

    fn build_panel(
        &self,
        roster: &LiveRoster,
        champion: Option<i64>,
        role: Option<Role>,
        state: &AppState,
        cx: &Context<Self>,
    ) -> Div {
        let controls = self.controls(roster, champion, role, state, cx);
        let header = self.panel_header(controls);
        // ARAM Mayhem builds have no rune page on the reference.
        let runes = roster.queue_id != queue::ARAM_MAYHEM;
        let body = match Self::variants(roster, champion, role, state) {
            Variants::Missing(text) => empty_state(text),
            Variants::Failed(text, request) => {
                let entity = self.state.clone();
                error_state("live-build-retry", text, move |_, _, cx| {
                    entity.update(cx, |s, cx| s.retry_champion_part(request, cx));
                })
            }
            Variants::Loading => div()
                .flex()
                .gap(theme::SPACE_6)
                .child(skeleton(LIST_W, px(300.)))
                .child(skeleton(px(600.), px(300.))),
            Variants::Ready(mut variants, patch) => {
                let patch = patch.or_else(|| state.patch()).map(|patch| {
                    div()
                        .flex()
                        .justify_end()
                        .text_size(theme::CAPTION)
                        .line_height(px(14.))
                        .text_color(theme::SHADE4)
                        .child(format!("Patch: {}", crate::format::display_patch(&patch)))
                });
                match self.sort {
                    1 => variants.sort_by(|a, b| b.build.win_rate.total_cmp(&a.build.win_rate)),
                    2 => variants.sort_by_key(|a| std::cmp::Reverse(a.build.games)),
                    _ => {}
                }
                let selected = self.variant.min(variants.len().saturating_sub(1));
                let rows: Vec<AnyElement> = variants
                    .iter()
                    .enumerate()
                    .map(|(i, v)| {
                        let name = if v.name_tags.is_empty() {
                            format!("Build {}", i + 1)
                        } else {
                            v.name_tags.join(" ")
                        };
                        build_list_row(
                            ("live-build-row", i),
                            name,
                            &v.build,
                            false,
                            i == selected,
                            state,
                        )
                        .pl(px(17.))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.variant = i;
                            cx.notify();
                        }))
                        .into_any_element()
                    })
                    .collect();
                // Ranked builds name their tier in its rank color, behind a
                // crest; other modes use a gray "Playstyle Builds".
                let tier_title = (roster.mode == LiveMode::Classic).then(|| {
                    let label = state.settings.blitz_build_tier.label();
                    let colors = theme::rank_colors(label.trim_end_matches('+'));
                    (
                        format!("{label} Builds"),
                        colors,
                        label.trim_end_matches('+'),
                    )
                });
                // Three 84px pills in a dark tray, like the reference.
                let sort = div()
                    .flex()
                    .p(px(4.))
                    .rounded(theme::RADIUS_SMALL)
                    .bg(theme::SHADE8)
                    .children(SORTS.iter().enumerate().map(|(i, label)| {
                        let active = i == self.sort;
                        div()
                            .id(("live-sort", i))
                            .w(px(84.))
                            .h(px(32.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(theme::RADIUS_SMALL)
                            .cursor_pointer()
                            .text_size(theme::BODY)
                            .font_weight(theme::SEMIBOLD)
                            .map(|d| {
                                if active {
                                    d.bg(theme::SHADE0).text_color(theme::SHADE9)
                                } else {
                                    d.text_color(theme::TEXT_SECONDARY)
                                        .hover(|s| s.text_color(theme::TEXT))
                                }
                            })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.sort = i;
                                this.variant = 0;
                                cx.notify();
                            }))
                            .child(*label)
                    }));
                // The reference keeps the sort pills inside the list box.
                // Rows run from border to border, like the reference.
                let list = div()
                    .flex()
                    .flex_col()
                    .pt(px(6.))
                    .pb(theme::SPACE_2)
                    .bg(LIST_BG)
                    .border_1()
                    .border_color(theme::STATS_BORDER)
                    .rounded(theme::RADIUS_SMALL)
                    .child(div().flex().px(px(4.)).child(sort))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .px(px(17.))
                            .pt(px(14.))
                            .pb(px(10.))
                            .text_size(theme::BODY)
                            .map(|d| match tier_title {
                                Some((title, colors, tier)) => d
                                    .font_weight(theme::SEMIBOLD)
                                    .text_color(colors.text)
                                    .child(rank_crest(tier, px(16.), colors.fill))
                                    .child(title),
                                None => d.text_color(theme::TEXT_LABEL).child("Playstyle Builds"),
                            }),
                    )
                    .children(rows);
                let Some(shown) = variants.get(selected) else {
                    return panel().child(header);
                };
                let build = &shown.build;
                let extras = BuildExtras::from_options(shown.options.as_deref());
                let builds = div()
                    .flex()
                    .flex_col()
                    .gap(theme::SPACE_3)
                    .children(patch.map(|p| p.mb(-theme::SPACE_1)))
                    .when(runes, |d| {
                        d.child(section_title("Runes").mb(px(-7.))).child(rune_page(
                            "live-runes",
                            &build.runes,
                            extras.rune_stats.as_ref(),
                            state,
                        ))
                    })
                    .child(section_title("Items").mb(px(-7.)))
                    // The reference spaces the groups 20px wider than the
                    // shared card.
                    .child(
                        item_groups(
                            "live-items",
                            build,
                            &shown.late_items,
                            extras.item_orders.as_ref(),
                            state,
                        )
                        .gap(px(30.)),
                    );
                div()
                    .flex()
                    .gap(theme::SPACE_4)
                    .child(div().flex_none().w(LIST_W).child(list))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w(px(0.))
                            .gap(theme::SPACE_6)
                            .child(builds)
                            .child(
                                skill_order_with(
                                    build,
                                    extras.skill_sample,
                                    champion.and_then(|c| state.ability_icons(c)).as_ref(),
                                )
                                .justify_center(),
                            ),
                    )
            }
        };
        let art = champion.and_then(|c| state.champion_splash_image(c));
        panel()
            .relative()
            .overflow_hidden()
            .children(art.map(|path| splash_art(path, 0.14)))
            .child(header)
            .child(body)
    }

    /// Arena: prismatic, common, starting and boots items with tiers and
    /// pick rates, the skill order and the best augments of the local
    /// champion. These are Blitz.gg tiers over all Arena games, not the
    /// offers on screen.
    fn arena_panel(&self, roster: &LiveRoster, state: &AppState, cx: &Context<Self>) -> Div {
        let mine = roster.me().map(|p| p.champion_id);
        let champion = self.champion.or(mine);
        let controls = self.controls(roster, champion, None, state, cx);
        let header = self.panel_header(controls);
        let body = match &roster.arena {
            _ if champion != mine => {
                empty_state("Arena items and augments are loaded for your champion only.")
            }
            None if state.settings.build_source != BuildSource::Blitz => empty_state(
                "Arena item tiers come from Blitz.gg. Choose Blitz.gg as the build source in \
                 Settings to see them.",
            ),
            None => empty_state("Blitz.gg has no Arena items for this champion right now."),
            Some(build) => arena_items(build, &roster.augments, state),
        };
        panel().child(header).child(body)
    }
}

/// The build panel's box: 12px padding, the reference's border.
fn panel() -> Div {
    card()
        .p(theme::SPACE_3)
        .bg(theme::SHADE8)
        .border_color(theme::STATS_BORDER)
}

/// A champion's splash art in the top right corner of a [`theme::SURFACE`]
/// card, faded into the card to the left and bottom, like the reference.
pub(crate) fn splash_art(path: std::path::PathBuf, opacity: f32) -> Div {
    splash_art_faded(path, opacity, (0., 0.45), (0.5, 1.))
}

/// [`splash_art`] with its own fades, as parts of its width and height:
/// `left` is where the art starts to show and where it is in full, `bottom`
/// where it starts to fade and where it is gone.
pub(crate) fn splash_art_faded(
    path: std::path::PathBuf,
    opacity: f32,
    left: (f32, f32),
    bottom: (f32, f32),
) -> Div {
    let clear = theme::alpha(theme::SHADE8, 0.);
    // Clipping is square, so every layer follows the card's corners itself.
    let radius = theme::RADIUS_CARD - px(1.);
    let layer = || div().absolute().inset_0().rounded(radius);
    div()
        .absolute()
        .top_0()
        .right_0()
        .w(SPLASH_W)
        .h(SPLASH_H)
        .child(
            sized_img(path)
                .absolute()
                .inset_0()
                .size_full()
                .rounded(radius)
                .object_fit(ObjectFit::Cover)
                .opacity(opacity),
        )
        .child(layer().bg(linear_gradient(
            90.,
            linear_color_stop(theme::SHADE8, left.0),
            linear_color_stop(clear, left.1),
        )))
        .child(layer().bg(linear_gradient(
            180.,
            linear_color_stop(clear, bottom.0),
            linear_color_stop(theme::SHADE8, bottom.1),
        )))
}

fn section_title(text: &'static str) -> Div {
    div()
        .text_size(theme::SECTION)
        .font_weight(theme::SEMIBOLD)
        .text_color(theme::TEXT_LABEL)
        .child(text)
}

/// Tier letter of a 1 to 5 tier.
pub(crate) fn tier_letter(tier: u8) -> &'static str {
    match tier {
        1 => "S",
        2 => "A",
        3 => "B",
        4 => "C",
        _ => "D",
    }
}

/// Badge color of a 1 to 5 tier; the item frame is a dim mix of it.
fn tier_fill(tier: u8) -> Rgba {
    match tier {
        1 => theme::TIER_1,
        2 => theme::TIER_2,
        3 => theme::TIER_3,
        4 => theme::TIER_4,
        _ => theme::TIER_5,
    }
}

/// Arena item tile and the column pitch of the item grid.
const ARENA_ITEM: Pixels = px(54.);
const ARENA_ITEM_GAP: Pixels = px(19.);

/// A 54px framed item with its tier badge on the bottom edge and the pick
/// rate under it.
fn tiered_item(id: usize, item: &TieredItem, state: &AppState) -> Stateful<Div> {
    tier_tile(
        id,
        item_icon(state.item_image(item.item_id), ARENA_ITEM - px(10.)).into_any_element(),
        item.tier,
        item.pick_rate,
    )
}

/// An item or augment `image` framed in its tier color, with the tier
/// shield over the bottom edge and the pick rate under it.
fn tier_tile(id: usize, image: AnyElement, tier: u8, pick_rate: f64) -> Stateful<Div> {
    let fill = tier_fill(tier);
    let label = |text: String| {
        tabular(div())
            .text_size(theme::META)
            .line_height(px(16.))
            .font_weight(theme::SEMIBOLD)
            .text_color(theme::TEXT_LABEL)
            .child(text)
    };
    div()
        .id(("live-arena-item", id))
        .flex()
        .flex_col()
        .items_center()
        .w(ARENA_ITEM)
        .child(
            div()
                .relative()
                .size(ARENA_ITEM)
                // gpui paints a border after the children, so the frame is
                // its own element and the shield comes after it.
                .child(
                    div()
                        .size_full()
                        .p(px(3.))
                        .rounded(px(5.))
                        .border_2()
                        .border_color(theme::mix(theme::SHADE8, fill, 0.6))
                        .child(image),
                )
                .child(
                    div()
                        .absolute()
                        .bottom(px(-6.))
                        .left_0()
                        .right_0()
                        .flex()
                        .justify_center()
                        .child(tier_shield_on_icon(blitz_grade(Some(tier)), 15.)),
                ),
        )
        .child(label(format!("{:.1}%", pick_rate * 100.0)).mt(px(12.)))
        .child(label("PR".into()))
}

fn item_grid(offset: usize, items: &[TieredItem], state: &AppState) -> Div {
    div()
        .flex()
        .flex_wrap()
        .gap_x(ARENA_ITEM_GAP)
        .gap_y(px(22.))
        .children(
            items
                .iter()
                .enumerate()
                .map(|(i, item)| tiered_item(offset + i, item, state)),
        )
}

/// "Prismatics" with a rule to its right.
fn arena_title(title: &'static str) -> Div {
    div()
        .flex()
        .items_center()
        .gap(theme::SPACE_6)
        .child(
            div()
                .text_size(px(14.))
                .font_weight(theme::SEMIBOLD)
                .text_color(theme::TEXT)
                .child(title),
        )
        .child(div().flex_1().h(px(1.)).bg(theme::STATS_BORDER))
}

fn arena_items(build: &ArenaBuild, augments: &[AugmentTier], state: &AppState) -> Div {
    let column = |title: &'static str, content: Div| {
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w(px(0.))
            .gap(theme::SPACE_2)
            .child(arena_title(title))
            .child(content)
    };
    let skill_grid = (!build.skill_order.is_empty())
        .then(|| column("Skill Order", arena_skill_grid(&build.skill_order)));
    div()
        .flex()
        .flex_col()
        .gap(theme::SPACE_4)
        .child(
            div()
                .flex()
                .gap(px(40.))
                .child(column("Prismatics", item_grid(0, &build.prismatic, state)))
                .child(column("Common Items", item_grid(100, &build.common, state))),
        )
        .child(
            div()
                .flex()
                .gap(px(40.))
                .child(column(
                    "Starting & Boots",
                    item_grid(200, &build.starting, state),
                ))
                .child(skill_grid.unwrap_or_else(|| div().flex_1())),
        )
        .when(!augments.is_empty(), |d| {
            d.child(column("Augments", augment_grid(augments, state)))
        })
}

/// The best augments, named and drawn from the Arena augment list. An
/// augment missing from the list shows as "`Augment <id>`" with a
/// placeholder.
fn augment_grid(augments: &[AugmentTier], state: &AppState) -> Div {
    let ids: Vec<i64> = augments.iter().map(|a| a.augment_id).collect();
    let infos = augments_of(AugmentMode::Arena, &ids, state);
    div()
        .flex()
        .flex_wrap()
        .gap_x(ARENA_ITEM_GAP)
        .gap_y(px(22.))
        .children(
            augments
                .iter()
                .zip(infos)
                .enumerate()
                .map(|(i, (a, info))| {
                    tier_tile(
                        300 + i,
                        augment_icon(&info, ARENA_ITEM - px(10.)).into_any_element(),
                        a.tier,
                        a.pick_rate,
                    )
                    .tooltip(tooltip(info.name))
                }),
        )
}

/// Q W E R rows of 20px cells with the key in the level it is taken, like
/// the Arena reference.
fn arena_skill_grid(order: &[Skill]) -> Div {
    let levels = order.len().min(18);
    let cell = px(20.);
    div()
        .flex()
        .flex_col()
        .gap(px(2.))
        .child(
            div()
                .flex()
                .gap(px(2.))
                .child(div().w(cell))
                .children((1..=levels).map(|l| {
                    div()
                        .w(cell)
                        .text_center()
                        .text_size(theme::CAPTION)
                        .text_color(theme::TEXT_SECONDARY)
                        .child(l.to_string())
                })),
        )
        .children([Skill::Q, Skill::W, Skill::E, Skill::R].map(|skill| {
            div()
                .flex()
                .gap(px(2.))
                .child(
                    div()
                        .w(cell)
                        .text_size(theme::CAPTION)
                        .font_weight(theme::BOLD)
                        .text_color(key_color(skill))
                        .child(skill.as_char().to_string()),
                )
                .children(order[..levels].iter().map(|&taken| {
                    div()
                        .w(cell)
                        .h(cell)
                        .rounded(px(2.))
                        .bg(theme::RAISED)
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(theme::CAPTION)
                        .font_weight(theme::BOLD)
                        .text_color(key_color(skill))
                        .when(taken == skill, |d| d.child(skill.as_char().to_string()))
                }))
        }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn party_labels() {
        assert_eq!(party_label(1), None);
        assert_eq!(party_label(2), Some("DUO"));
        assert_eq!(party_label(3), Some("TRIO"));
    }

    #[test]
    fn tier_letters() {
        assert_eq!(tier_letter(1), "S");
        assert_eq!(tier_letter(3), "B");
        assert_eq!(tier_letter(9), "D");
    }
}
