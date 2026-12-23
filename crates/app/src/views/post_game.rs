//! The after-game summary on the Live Game page, from the client's end of
//! game stats (`state.end_of_game`): the result, the mode and length, and
//! the match details scoreboard (`scoreboard::overview`). It shows from the
//! end of a game until the game is in the match history; then the Live Game
//! page shows the game's match details in its place ([`listed_game`]),
//! like the reference. Names open the player's profile.

use gpui::{Div, Entity, div, prelude::*, px};
use rl_engine::lcu::models::EogStatsBlock;
use rl_engine::profile::{MatchView, match_from_eog};

use crate::components::{card, champion_icon};
use crate::state::AppState;
use crate::theme;
use crate::views::champ_select::open_champion_on_click;
use crate::views::match_detail::scoreboard;
use crate::views::match_detail::{result_color, result_title};
use crate::views::match_row::{dot, format_duration};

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

/// The local player's PUUID in the end of game stats, empty when unknown.
fn local_puuid(eog: &EogStatsBlock, state: &AppState) -> String {
    eog.teams
        .iter()
        .flat_map(|t| &t.players)
        .find(|p| p.is_local_player)
        .or(eog.local_player.as_ref())
        .map(|p| p.puuid.clone())
        .filter(|p| !p.is_empty())
        .or_else(|| state.summoner.as_ref().map(|s| s.puuid.clone()))
        .unwrap_or_default()
}

/// The summary of the last game, laid out like its match details.
pub fn summary(eog: &EogStatsBlock, state: &AppState, entity: &Entity<AppState>) -> Div {
    let game = match_from_eog(eog);
    let puuid = local_puuid(eog, state);
    // Bots have no PUUID either, so an unknown one must not match them.
    let player = (!puuid.is_empty()).then(|| game.player(&puuid)).flatten();
    let (title, color) = match player {
        Some(p) => (result_title(&game, p), result_color(&game, p)),
        None => ("Game over".to_owned(), theme::TEXT),
    };
    let meta = |text: String| {
        div()
            .text_size(theme::BODY)
            .text_color(theme::TEXT_LABEL)
            .child(text)
    };
    let portrait = player.map(|p| {
        let image = div()
            .size(px(64.))
            .flex_none()
            .rounded(px(8.))
            .border_2()
            .border_color(color)
            .overflow_hidden()
            .child(champion_icon(
                state.champion_image(p.champion_id),
                state.champion_name(p.champion_id).unwrap_or(""),
                px(60.),
            ));
        open_champion_on_click("post-game-champion", entity, p.champion_id, image)
    });
    let header = div()
        .flex()
        .items_center()
        .gap(px(14.))
        .children(portrait)
        .child(
            div()
                .flex_1()
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(
                    div()
                        .text_size(px(22.))
                        .font_weight(theme::BOLD)
                        .text_color(theme::TEXT)
                        .child(title),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(meta(mode_name(eog)))
                        .child(dot())
                        .child(meta(format!("{} mins", format_duration(eog.game_length)))),
                ),
        );
    div()
        .flex()
        .flex_col()
        .gap(px(15.))
        .child(header)
        .child(
            card()
                .text_color(theme::TEXT_HINT)
                .text_size(theme::META)
                .child("Full match details appear here once the client adds the game to your match history."),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .bg(theme::SURFACE)
                .border_1()
                .border_color(theme::CARD_BORDER)
                .rounded(theme::RADIUS_CARD)
                .child(scoreboard::overview(&game, &puuid, None, state, entity)),
        )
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
