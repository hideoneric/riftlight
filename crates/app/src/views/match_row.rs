//! The match card shared by Home (LCU match history) and Summoner Search
//! (match-v5), following docs/UI_REFERENCE.md "Match history row".
//!
//! Both sources are converted into one [`MatchSummary`] first, so the card
//! code does not care where a game came from:
//! - [`MatchSummary::from_match_v5`] for a Riot API `MatchDto` (all ten
//!   players are known, so the card shows both teams).
//! - [`MatchSummary::from_lcu`] for an LCU match history game (the client
//!   only lists the requested player, so the team columns stay hidden).
//!
//! Then [`match_row`] draws the card. The badge line (MVP, First Blood) and
//! the MVP gold tint from the reference are left out because neither source
//! reports badges or MVP. The champion name and level are in the portrait's
//! tooltip, as the reference's result line has no room for them.

use std::time::{SystemTime, UNIX_EPOCH};

use gpui::{
    Div, ElementId, Rgba, Stateful, div, linear_color_stop, linear_gradient, prelude::*, px,
};
use rl_engine::lcu::models::MatchHistoryGame;
use rl_engine::riot_api::dto::MatchDto;

use crate::components::{champion_icon, item_icon, rune_icon, tabular, tooltip, truncate_chars};
use crate::format::format_count;
use crate::state::AppState;
use crate::theme;

/// Games shorter than this (in seconds) count as remakes. Neither source
/// has a remake flag that this code decodes, and a game can only end this
/// early by a remake vote (surrender opens at 15 minutes).
pub const REMAKE_MAX_SECS: i64 = 300;

/// How a game ended for the player.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// The player's team won.
    Win,
    /// The player's team lost.
    Loss,
    /// The game was remade.
    Remake,
}

impl Outcome {
    /// Win or loss, or a remake for a game shorter than
    /// [`REMAKE_MAX_SECS`].
    pub fn new(win: bool, duration_secs: i64) -> Outcome {
        if duration_secs > 0 && duration_secs < REMAKE_MAX_SECS {
            Outcome::Remake
        } else if win {
            Outcome::Win
        } else {
            Outcome::Loss
        }
    }

    /// "Victory", "Defeat" or "Remake".
    pub fn label(self) -> &'static str {
        match self {
            Outcome::Win => "Victory",
            Outcome::Loss => "Defeat",
            Outcome::Remake => "Remake",
        }
    }

    /// Result color: win, loss, or the neutral token for a remake.
    pub fn color(self) -> Rgba {
        match self {
            Outcome::Win => theme::WIN,
            Outcome::Loss => theme::LOSS,
            Outcome::Remake => theme::NEUTRAL,
        }
    }
}

/// One player in a team column.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TeamPlayer {
    /// Champion key.
    pub champion_id: i64,
    /// Riot ID game name, or the champion name when the game has none.
    pub name: String,
    /// True for the player the card is about.
    pub is_owner: bool,
}

/// One game from the point of view of one player.
#[derive(Debug, Clone, PartialEq)]
pub struct MatchSummary {
    /// Champion key.
    pub champion_id: i64,
    /// Champion level at the end of the game.
    pub champ_level: i64,
    /// Win, loss or remake.
    pub outcome: Outcome,
    /// Queue id (see [`queue_name`]).
    pub queue_id: i64,
    /// Game length in seconds.
    pub duration_secs: i64,
    /// Epoch milliseconds when the game ended, 0 when unknown.
    pub ended_at_ms: i64,
    /// Kills.
    pub kills: i64,
    /// Deaths.
    pub deaths: i64,
    /// Assists.
    pub assists: i64,
    /// Lane minions plus jungle monsters.
    pub cs: i64,
    /// Gold earned.
    pub gold: i64,
    /// `item0..item5`, then the trinket. 0 is an empty slot.
    pub items: [i64; 7],
    /// Summoner spell keys (D, F).
    pub spells: [i64; 2],
    /// Keystone perk id, 0 when unknown.
    pub keystone: i64,
    /// Secondary rune tree id, 0 when unknown.
    pub sub_style: i64,
    /// The player's team, including the player. Empty for LCU games.
    pub allies: Vec<TeamPlayer>,
    /// The other team. Empty for LCU games.
    pub enemies: Vec<TeamPlayer>,
}

impl MatchSummary {
    /// Summarizes a match-v5 game for the player with `puuid`. `None` when
    /// the player is not in the game.
    pub fn from_match_v5(m: &MatchDto, puuid: &str) -> Option<MatchSummary> {
        let info = &m.info;
        let me = info.participants.iter().find(|p| p.puuid == puuid)?;
        // Before patch 11.20 `gameDuration` was in milliseconds, and those
        // games have no `gameEndTimestamp` (Riot's match-v5 docs).
        let duration_secs = match info.game_end_timestamp {
            Some(_) => info.game_duration,
            None => info.game_duration / 1000,
        };
        let ended_at_ms = info
            .game_end_timestamp
            .unwrap_or(info.game_creation + duration_secs * 1000);
        let player = |p: &rl_engine::riot_api::dto::ParticipantDto| TeamPlayer {
            champion_id: p.champion_id,
            name: p
                .riot_id_game_name
                .clone()
                .filter(|n| !n.is_empty())
                .unwrap_or_else(|| p.champion_name.clone()),
            is_owner: p.puuid == puuid,
        };
        let (allies, enemies) = info
            .participants
            .iter()
            .partition::<Vec<_>, _>(|p| p.team_id == me.team_id);
        Some(MatchSummary {
            champion_id: me.champion_id,
            champ_level: i64::from(me.champ_level),
            outcome: Outcome::new(me.win, duration_secs),
            queue_id: i64::from(info.queue_id),
            duration_secs,
            ended_at_ms,
            kills: i64::from(me.kills),
            deaths: i64::from(me.deaths),
            assists: i64::from(me.assists),
            cs: i64::from(me.total_minions_killed) + i64::from(me.neutral_minions_killed),
            gold: i64::from(me.gold_earned),
            items: me.items(),
            spells: [me.summoner1_id, me.summoner2_id],
            keystone: me
                .perks
                .primary()
                .and_then(|s| s.selections.first())
                .map_or(0, |s| s.perk),
            sub_style: me.perks.secondary().map_or(0, |s| s.style),
            allies: allies.into_iter().map(player).collect(),
            enemies: enemies.into_iter().map(player).collect(),
        })
    }

    /// Summarizes an LCU match history game for the player with `puuid`.
    /// The client lists only the requested player, so a game with a single
    /// participant uses that one when the identity does not match.
    pub fn from_lcu(game: &MatchHistoryGame, puuid: &str) -> Option<MatchSummary> {
        let me = game
            .participant_by_puuid(puuid)
            .or(match game.participants.as_slice() {
                [only] => Some(only),
                _ => None,
            })?;
        let s = &me.stats;
        let duration_secs = i64::try_from(game.game_duration).unwrap_or(0);
        let created = i64::try_from(game.game_creation).unwrap_or(0);
        Some(MatchSummary {
            champion_id: me.champion_id,
            champ_level: s.champ_level,
            outcome: Outcome::new(s.win, duration_secs),
            queue_id: game.queue_id,
            duration_secs,
            ended_at_ms: if created > 0 {
                created + duration_secs * 1000
            } else {
                0
            },
            kills: s.kills,
            deaths: s.deaths,
            assists: s.assists,
            cs: s.cs(),
            gold: s.gold_earned,
            items: s.items(),
            spells: [me.spell1_id, me.spell2_id],
            keystone: s.perk0,
            sub_style: s.perk_sub_style,
            allies: Vec::new(),
            enemies: Vec::new(),
        })
    }

    /// `(kills + assists) / deaths`, `None` for a deathless game.
    pub fn kda(&self) -> Option<f64> {
        (self.deaths > 0).then(|| (self.kills + self.assists) as f64 / self.deaths as f64)
    }

    fn minutes(&self) -> f64 {
        (self.duration_secs as f64 / 60.0).max(1.0 / 60.0)
    }
}

// ---------------------------------------------------------------- formatting

/// Queue name by queue id, from Riot's `queues.json`
/// (static.developer.riotgames.com/docs/lol/queues.json, checked November
/// 2026). Unknown ids give "Other".
pub fn queue_name(queue_id: i64) -> &'static str {
    match queue_id {
        0 => "Custom",
        400 => "Draft Pick",
        420 => "Ranked Solo",
        430 => "Blind Pick",
        440 => "Ranked Flex",
        450 => "ARAM",
        480 => "Swiftplay",
        490 => "Quickplay",
        700 => "Clash",
        720 => "ARAM Clash",
        830 | 840 | 850 | 870 | 880 | 890 => "Co-op vs. AI",
        900 => "ARURF",
        1020 => "One for All",
        1300 => "Nexus Blitz",
        1400 => "Ultimate Spellbook",
        1700 | 1710 => "Arena",
        1810..=1840 => "Swarm",
        1900 => "URF",
        2300 => "Brawl",
        2400 => "ARAM: Mayhem",
        _ => "Other",
    }
}

/// `m:ss`, e.g. "31:07".
pub fn format_duration(secs: i64) -> String {
    let secs = secs.max(0);
    format!("{}:{:02}", secs / 60, secs % 60)
}

/// "5 minutes ago", "3 hours ago", "2 days ago". Empty for an unknown time.
pub fn time_ago(epoch_ms: i64) -> String {
    if epoch_ms <= 0 {
        return String::new();
    }
    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX));
    let mins = (now_ms - epoch_ms).max(0) / 60_000;
    let (n, unit) = match mins {
        0 => return "just now".to_owned(),
        1..=59 => (mins, "minute"),
        60..=1439 => (mins / 60, "hour"),
        1440..=43_199 => (mins / 1440, "day"),
        43_200..=525_599 => (mins / 43_200, "month"),
        _ => (mins / 525_600, "year"),
    };
    if n == 1 {
        format!("1 {unit} ago")
    } else {
        format!("{n} {unit}s ago")
    }
}

/// KDA quality color: gold at 5.0 or higher (and deathless games), turquoise
/// from 3.0, primary text below.
pub fn kda_color(kda: Option<f64>) -> Rgba {
    match kda {
        None => theme::YELLOW,
        Some(k) if k >= 5.0 => theme::YELLOW,
        Some(k) if k >= 3.0 => theme::TURQ,
        Some(_) => theme::TEXT,
    }
}

/// "3.3" (for "3.3 KDA"), "Perfect" for a deathless game.
pub fn kda_text(kda: Option<f64>) -> String {
    match kda {
        Some(k) => format!("{k:.1}"),
        None => "Perfect".to_owned(),
    }
}

// ---------------------------------------------------------------- card

/// Width of the two team columns together.
const PLAYERS_WIDTH: f32 = 160.;

/// Player names in the team columns are cut to this many characters.
const PLAYER_NAME_CHARS: usize = 7;

/// Draws a match card (UI_REFERENCE "Match history row"): the champion
/// portrait, the result line, stats with spells, runes and items, and both
/// teams when the source lists them. Stack cards with
/// `theme::MATCH_CARD_GAP` between them. `id` must be unique on the page,
/// e.g. `("search-match", index)`.
pub fn match_row(id: impl Into<ElementId>, m: &MatchSummary, state: &AppState) -> Stateful<Div> {
    let id = id.into();
    let color = m.outcome.color();
    let tint = |amount: f32| {
        linear_gradient(
            135.,
            linear_color_stop(theme::mix(theme::SURFACE, color, amount), 0.),
            linear_color_stop(theme::SURFACE, 1.),
        )
    };
    let champion_name = state
        .champion_name(m.champion_id)
        .unwrap_or("Unknown")
        .to_owned();

    let mut meta = vec![
        queue_name(m.queue_id).to_owned(),
        format_duration(m.duration_secs),
    ];
    let ago = time_ago(m.ended_at_ms);
    if !ago.is_empty() {
        meta.push(ago);
    }

    let kda = m.kda();
    let minutes = m.minutes();
    let line2 = tabular(div())
        .flex()
        .flex_wrap()
        .items_center()
        .gap(theme::SPACE_4)
        .child(stat_pair(
            format!("{} KDA", kda_text(kda)),
            kda_color(kda),
            format!("{} / {} / {}", m.kills, m.deaths, m.assists),
        ))
        .child(stat_pair(
            format!("{:.1} CS/min", m.cs as f64 / minutes),
            theme::TEXT,
            format!("{} CS", m.cs),
        ))
        .child(stat_pair(
            format!("{:.0} GPM", m.gold as f64 / minutes),
            theme::TEXT,
            format!("{} gold", format_count(m.gold)),
        ))
        .child(
            div()
                .flex()
                .gap(px(2.))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .child(item_icon(state.spell_image(m.spells[0]), px(22.)))
                        .child(item_icon(state.spell_image(m.spells[1]), px(22.))),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap(px(2.))
                        .child(rune_icon(state.rune_image(m.keystone), px(22.)))
                        .child(
                            div()
                                .size(px(22.))
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(rune_icon(state.rune_image(m.sub_style), px(18.))),
                        ),
                ),
        )
        .child(items_grid(&m.items, state));

    let mut line1 = div().flex().items_center().gap(theme::SPACE_2).child(
        div()
            .text_size(theme::HEADING)
            .font_weight(theme::SEMIBOLD)
            .text_color(color)
            .child(m.outcome.label()),
    );
    for part in meta {
        line1 = line1
            .child(div().size(px(4.)).rounded_full().bg(theme::TEXT_HINT))
            .child(
                div()
                    .text_size(theme::META)
                    .text_color(theme::TEXT_SECONDARY)
                    .child(part),
            );
    }

    let portrait = div()
        .id(ElementId::NamedChild(
            Box::new(id.clone()),
            "portrait".into(),
        ))
        .flex_none()
        .size(px(52.))
        .rounded(theme::RADIUS_SMALL)
        .border_2()
        .border_color(color)
        .overflow_hidden()
        .tooltip(tooltip(format!("{champion_name}, level {}", m.champ_level)))
        .child(champion_icon(
            state.champion_image(m.champion_id),
            &champion_name,
            px(48.),
        ));

    div()
        .id(id)
        .flex()
        .gap(theme::SPACE_4)
        .p(theme::SPACE_4)
        .rounded(theme::RADIUS_CARD)
        .border_1()
        .border_color(theme::alpha(color, 0.35))
        .bg(tint(0.14))
        .hover(move |s| s.bg(tint(0.20)).border_color(theme::alpha(color, 0.6)))
        .child(portrait)
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .flex()
                .flex_col()
                .gap(theme::SPACE_3)
                .child(line1)
                .child(line2),
        )
        .when(!m.allies.is_empty() || !m.enemies.is_empty(), |row| {
            row.child(
                div()
                    .flex()
                    .flex_none()
                    .w(px(PLAYERS_WIDTH))
                    .gap(theme::SPACE_1)
                    .child(team_column(&m.allies, state))
                    .child(team_column(&m.enemies, state)),
            )
        })
}

/// A `body` semibold value over a `meta` secondary detail.
fn stat_pair(value: String, value_color: Rgba, detail: String) -> Div {
    div()
        .flex()
        .flex_col()
        .child(
            div()
                .text_size(theme::BODY)
                .font_weight(theme::SEMIBOLD)
                .text_color(value_color)
                .child(value),
        )
        .child(
            div()
                .text_size(theme::META)
                .text_color(theme::TEXT_SECONDARY)
                .child(detail),
        )
}

/// Items in two rows of four 24px icons: items 1 to 4, then items 5 and 6
/// and the trinket last.
fn items_grid(items: &[i64; 7], state: &AppState) -> Div {
    let icon = |id: i64| item_icon(state.item_image(id), px(24.));
    div()
        .flex()
        .flex_col()
        .gap(px(2.))
        .child(
            div()
                .flex()
                .gap(px(2.))
                .children([items[0], items[1], items[2], items[3]].map(icon)),
        )
        .child(
            div()
                .flex()
                .gap(px(2.))
                .children([items[4], items[5], items[6]].map(icon)),
        )
}

/// Five 22px rows: a 16px champion icon and the name cut to
/// [`PLAYER_NAME_CHARS`] characters; the card's player in primary text.
fn team_column(players: &[TeamPlayer], state: &AppState) -> Div {
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w(px(0.))
        .children(players.iter().map(|p| {
            let champion = state.champion_name(p.champion_id).unwrap_or("?");
            div()
                .flex()
                .items_center()
                .gap(theme::SPACE_1)
                .h(px(22.))
                .child(champion_icon(
                    state.champion_image(p.champion_id),
                    champion,
                    px(16.),
                ))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_size(theme::CAPTION)
                        .text_color(if p.is_owner {
                            theme::TEXT
                        } else {
                            theme::TEXT_SECONDARY
                        })
                        .child(truncate_chars(&p.name, PLAYER_NAME_CHARS)),
                )
        }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn durations_and_remakes() {
        assert_eq!(format_duration(1867), "31:07");
        assert_eq!(format_duration(-5), "0:00");
        assert_eq!(Outcome::new(true, 200), Outcome::Remake);
        assert_eq!(Outcome::new(true, 1200), Outcome::Win);
        assert_eq!(Outcome::new(false, 0), Outcome::Loss);
    }

    #[test]
    fn queue_names() {
        assert_eq!(queue_name(420), "Ranked Solo");
        assert_eq!(queue_name(1820), "Swarm");
        assert_eq!(queue_name(12345), "Other");
    }
}
