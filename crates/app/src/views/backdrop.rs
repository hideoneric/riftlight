//! The blurred art behind the top of a page.
//!
//! Pages about a champion, a player, a game or an article show a dim,
//! heavily blurred copy of their art below the nav row, fading into the
//! window background. Tables, tier lists and the article list stay flat.
//! The image is blurred once, when it is decoded
//! ([`crate::sized_image::SizedImg::blurred`]).

use std::collections::HashMap;
use std::path::PathBuf;

use gpui::{Div, ObjectFit, Pixels, div, linear_color_stop, linear_gradient, prelude::*, px};
use rl_engine::ddragon::ImageKind;
use rl_engine::profile::ProfileView;

use crate::content::Slot;
use crate::game_art;
use crate::sized_image::sized_img;
use crate::state::{AppState, LookupState};
use crate::theme;
use crate::views::Page;

/// How far down the page the art reaches.
const HEIGHT: Pixels = px(480.);

/// The backdrop of `page`, once its art is on disk.
pub fn backdrop(page: Page, state: &AppState) -> Option<Div> {
    let art = art(page, state)?;
    Some(
        div()
            .absolute()
            .top_0()
            .left_0()
            .right_0()
            .h(HEIGHT)
            .child(sized_img(art).blurred().size_full().opacity(0.2))
            .child(div().absolute().inset_0().bg(linear_gradient(
                180.,
                linear_color_stop(theme::alpha(theme::SHADE9, 0.), 0.),
                linear_color_stop(theme::SHADE9, 1.),
            ))),
    )
}

/// Dim landscape art behind a [`theme::SURFACE`] card, fading out towards
/// its bottom. `top` moves the art, so its sky can stay above the card.
pub(crate) fn card_landscape(path: PathBuf, top: Pixels, gray: bool) -> Div {
    let radius = theme::RADIUS_CARD - px(1.);
    div()
        .absolute()
        .inset_0()
        .overflow_hidden()
        .child(
            sized_img(path)
                .absolute()
                .top(top)
                .left_0()
                .w_full()
                .h(px(1329.))
                .object_fit(ObjectFit::Cover)
                .grayscale(gray)
                .opacity(0.45),
        )
        .child(
            div()
                .absolute()
                .inset_0()
                .rounded(radius)
                .bg(linear_gradient(
                    180.,
                    linear_color_stop(theme::alpha(theme::SURFACE, 0.35), 0.),
                    linear_color_stop(theme::SURFACE, 1.),
                )),
        )
}

fn art(page: Page, state: &AppState) -> Option<PathBuf> {
    let champion = match page {
        Page::Profile(_) => {
            let profile = match (state.profile_looked_up, &state.lookup) {
                (true, LookupState::Found(p)) => Some(p),
                (true, _) => None,
                (false, _) => state.profile.as_ref(),
            };
            most_played(profile?)?
        }
        Page::MatchDetail(_) => {
            let shown = &state.selected_match;
            shown.game()?.player(&shown.puuid)?.champion_id
        }
        Page::Champion(_) => state.champion.selected?.0,
        Page::ChampSelect => state.champ_select.as_ref()?.my_pick.as_ref()?.champion_id,
        Page::LiveGame => state.live_build.selected?.0,
        Page::Classic(_) => return state.image(ImageKind::ClientAsset, game_art::CLASSIC_RIFT),
        Page::Article(index) => {
            let Slot::Ready(list) = &state.content.articles else {
                return None;
            };
            let url = list.get(index)?.image_url.as_deref()?;
            return state.content.image(&state.commands, url);
        }
        _ => return None,
    };
    state.champion_splash_image(champion)
}

/// The champion with the most recent games, the last played of them on a
/// tie.
fn most_played(profile: &ProfileView) -> Option<i64> {
    let mut games: HashMap<i64, usize> = HashMap::new();
    let mut best = None;
    // Oldest first, so a tie goes to the newer champion.
    for game in profile.matches.iter().rev() {
        let Some(player) = game.player(&profile.puuid) else {
            continue;
        };
        *games.entry(player.champion_id).or_default() += 1;
    }
    for game in profile.matches.iter().rev() {
        let Some(player) = game.player(&profile.puuid) else {
            continue;
        };
        let count = games[&player.champion_id];
        if best.is_none_or(|(_, most)| count >= most) {
            best = Some((player.champion_id, count));
        }
    }
    best.map(|(id, _)| id)
}
