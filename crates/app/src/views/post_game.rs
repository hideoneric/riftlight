//! The after-game summary on the Live Game page: the result, the game
//! length and one table per team from the client's end of game stats
//! (`state.end_of_game`). It shows from the end of a game until the game
//! is in the match history; then the Live Game page shows the game's
//! match details in its place ([`listed_game`]), like the reference.
//! Names open the player's profile and champions open the champion page.

use gpui::{Div, Entity, IntoElement, SharedString, div, prelude::*, px};
use rl_engine::lcu::models::{EogPlayer, EogStatsBlock, EogTeam};

use rl_engine::profile::MatchView;

use crate::components::{avatar, card, item_icon, tabular, truncate_chars};
use crate::format::format_count;
use crate::state::AppState;
use crate::theme;
use crate::views::champ_select::{open_champion_on_click, player_name};

/// Width of the player column.
const NAME_W: f32 = 230.;
/// Width of a number column.
const NUMBER_W: f32 = 84.;
/// Item icon size.
const ITEM: f32 = 24.;

/// The game that just ended as the match history lists it, and the local
/// player's PUUID, once both are known.
pub fn listed_game(state: &AppState) -> Option<(MatchView, String)> {
    let eog = state.end_of_game.as_deref()?;
    let puuid = state.summoner.as_ref()?.puuid.clone();
    let game = state
        .profile
        .as_ref()?
        .matches
        .iter()
        .find(|m| m.game_id == eog.game_id)?
        .clone();
    Some((game, puuid))
}

/// The mode of the game as players know it. The client calls ARAM Mayhem
/// `KIWI` and Arena `CHERRY`.
fn mode_name(eog: &EogStatsBlock) -> String {
    match (eog.queue_type.as_str(), eog.game_mode.as_str()) {
        ("RANKED_SOLO_5x5", _) => "Ranked Solo/Duo".to_owned(),
        ("RANKED_FLEX_SR", _) => "Ranked Flex".to_owned(),
        (_, "ARAM") => "ARAM".to_owned(),
        (_, "KIWI") => "ARAM Mayhem".to_owned(),
        (_, "CHERRY") => "Arena".to_owned(),
        (_, "URF") => "URF".to_owned(),
        (_, "CLASSIC") => "Summoner's Rift".to_owned(),
        ("", mode) => mode.to_owned(),
        (queue, _) => queue.replace('_', " "),
    }
}

/// The summary of the last game.
pub fn summary(eog: &EogStatsBlock, state: &AppState, entity: &Entity<AppState>) -> Div {
    let won = eog
        .teams
        .iter()
        .find(|t| t.is_player_team)
        .map(|t| t.is_winning_team);
    let (result, color) = match won {
        Some(true) => ("Victory", theme::WIN),
        Some(false) => ("Defeat", theme::LOSS),
        None => ("Game over", theme::TEXT),
    };
    let mode = mode_name(eog);
    let length = format!("{}:{:02}", eog.game_length / 60, eog.game_length % 60);

    let header = div()
        .flex()
        .items_center()
        .gap(theme::SPACE_4)
        .child(
            div()
                .text_size(theme::TITLE)
                .font_weight(theme::BOLD)
                .text_color(color)
                .child(result),
        )
        .child(
            div()
                .flex_1()
                .text_size(theme::BODY)
                .text_color(theme::TEXT_SECONDARY)
                .child(format!("{mode} · {length}")),
        );

    // The player's team first.
    let mut teams: Vec<&EogTeam> = eog.teams.iter().collect();
    teams.sort_by_key(|t| !t.is_player_team);
    div()
        .flex()
        .flex_col()
        .gap(theme::SPACE_4)
        .child(card().child(header))
        .children(
            teams
                .into_iter()
                .enumerate()
                .map(|(i, team)| team_table(i, team, state, entity)),
        )
}

fn team_table(index: usize, team: &EogTeam, state: &AppState, entity: &Entity<AppState>) -> Div {
    let (label, color) = if team.is_winning_team {
        ("Victory", theme::WIN)
    } else {
        ("Defeat", theme::LOSS)
    };
    let header = div()
        .flex()
        .items_center()
        .h(px(28.))
        .text_size(theme::META)
        .font_weight(theme::SEMIBOLD)
        .text_color(theme::TEXT_HINT)
        .child(
            div()
                .w(px(NAME_W))
                .text_color(color)
                .child(if team.is_player_team {
                    format!("{label} (Your Team)")
                } else {
                    label.to_owned()
                }),
        )
        .child(number_cell("KDA"))
        .child(number_cell("CS"))
        .child(number_cell("Gold"))
        .child(number_cell("Damage"))
        .child(div().pl(theme::SPACE_4).child("Items"));
    card().gap(px(2.)).child(header).children(
        team.players
            .iter()
            .enumerate()
            .map(|(i, p)| player_row(index * 10 + i, p, state, entity)),
    )
}

fn player_row(index: usize, p: &EogPlayer, state: &AppState, entity: &Entity<AppState>) -> Div {
    let stat = |key: &str| p.stat(key).unwrap_or(0);
    let name = if p.riot_id_game_name.is_empty() {
        p.summoner_name.clone()
    } else {
        p.riot_id_game_name.clone()
    };
    let riot_id = (!p.riot_id_tag_line.is_empty())
        .then(|| format!("{}#{}", p.riot_id_game_name, p.riot_id_tag_line));
    let champion = state
        .champion_name(p.champion_id)
        .map_or_else(|| p.champion_name.clone(), str::to_owned);
    let kda = format!(
        "{} / {} / {}",
        stat("CHAMPIONS_KILLED"),
        stat("NUM_DEATHS"),
        stat("ASSISTS")
    );
    let cs = stat("MINIONS_KILLED") + stat("NEUTRAL_MINIONS_KILLED");
    div()
        .flex()
        .items_center()
        .h(px(40.))
        .rounded(theme::RADIUS_SMALL)
        .when(p.is_local_player, |d| d.bg(theme::RAISED))
        .child(
            div()
                .w(px(NAME_W))
                .flex()
                .items_center()
                .gap(theme::SPACE_2)
                .px(theme::SPACE_1)
                .child(open_champion_on_click(
                    ("post-game-champion", index),
                    entity,
                    p.champion_id,
                    avatar(state.champion_image(p.champion_id), &champion, px(30.)),
                ))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .min_w(px(0.))
                        .child(player_name(
                            ("post-game-name", index),
                            entity,
                            riot_id.as_deref(),
                            div()
                                .text_size(theme::BODY)
                                .font_weight(theme::SEMIBOLD)
                                .text_color(theme::TEXT)
                                .whitespace_nowrap()
                                .child(truncate_chars(&name, 22)),
                        ))
                        .child(
                            div()
                                .text_size(theme::CAPTION)
                                .text_color(theme::TEXT_HINT)
                                .child(SharedString::from(format!(
                                    "{champion} · Level {}",
                                    p.level
                                ))),
                        ),
                ),
        )
        .child(number_cell(kda))
        .child(number_cell(format_count(cs)))
        .child(number_cell(format_count(stat("GOLD_EARNED"))))
        .child(number_cell(format_count(stat(
            "TOTAL_DAMAGE_DEALT_TO_CHAMPIONS",
        ))))
        .child(
            div().flex().gap(px(2.)).pl(theme::SPACE_4).children(
                p.items
                    .iter()
                    .filter(|&&item| item > 0)
                    .map(|&item| item_icon(state.item_image(item), px(ITEM))),
            ),
        )
}

fn number_cell(text: impl Into<SharedString>) -> impl IntoElement {
    tabular(div())
        .w(px(NUMBER_W))
        .flex_none()
        .text_size(theme::META)
        .text_color(theme::TEXT)
        .child(text.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn eog(queue_type: &str, game_mode: &str) -> EogStatsBlock {
        EogStatsBlock {
            queue_type: queue_type.to_owned(),
            game_mode: game_mode.to_owned(),
            ..EogStatsBlock::default()
        }
    }

    #[test]
    fn mode_names_use_player_facing_names() {
        assert_eq!(mode_name(&eog("", "KIWI")), "ARAM Mayhem");
        assert_eq!(mode_name(&eog("KIWI", "KIWI")), "ARAM Mayhem");
        assert_eq!(mode_name(&eog("", "CHERRY")), "Arena");
        assert_eq!(
            mode_name(&eog("RANKED_SOLO_5x5", "CLASSIC")),
            "Ranked Solo/Duo"
        );
        assert_eq!(mode_name(&eog("", "NEWMODE")), "NEWMODE");
    }
}
