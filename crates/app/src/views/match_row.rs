//! The match card of the profile overview, and formatting shared by the
//! profile and match details pages.
//!
//! A card shows one game of the profile's player: the champion portrait,
//! the result line (result, LP change, queue, length, when), KDA, CS per
//! minute and gold per minute, spells, keystone and items, badges, and both
//! teams' player lists. A win is tinted turquoise, a loss red, an MVP game
//! gold. Clicking it opens the match details page.

use std::time::{SystemTime, UNIX_EPOCH};

use gpui::{
    Div, ElementId, Entity, Rgba, Stateful, div, linear_color_stop, linear_gradient, prelude::*, px,
};
use rl_engine::match_analysis::{Badge, BadgeKind, badges};
use rl_engine::profile::{MatchView, PlayerStats};

use crate::assets::icons;
use crate::components::{champion_icon, icon, item_icon, rune_icon, tabular, tooltip};
use crate::state::AppState;
use crate::theme;

/// How a game ended for the player.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// Won.
    Victory,
    /// Lost.
    Defeat,
    /// Ended by a remake vote.
    Remake,
}

impl Outcome {
    /// The outcome of `p` in `game`.
    pub fn of(game: &MatchView, p: &PlayerStats) -> Outcome {
        if game.is_remake() {
            Outcome::Remake
        } else if p.win {
            Outcome::Victory
        } else {
            Outcome::Defeat
        }
    }

    /// "Victory", "Defeat", "Remake".
    pub fn label(self) -> &'static str {
        match self {
            Outcome::Victory => "Victory",
            Outcome::Defeat => "Defeat",
            Outcome::Remake => "Remake",
        }
    }

    /// Result color.
    pub fn color(self) -> Rgba {
        match self {
            Outcome::Victory => theme::TURQ,
            Outcome::Defeat => theme::RED,
            Outcome::Remake => theme::TEXT_LABEL,
        }
    }
}

// ---------------------------------------------------------------- formatting

/// Queue name by queue id, from Riot's `queues.json`
/// (static.developer.riotgames.com/docs/lol/queues.json, checked November
/// 2026). Unknown ids give "Other".
pub fn queue_name(queue_id: i64) -> &'static str {
    match queue_id {
        0 => "Custom",
        400 => "Normal Draft",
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
        2400 => "ARAM Mayhem",
        _ => "Other",
    }
}

/// `m:ss`, e.g. "31:07".
pub fn format_duration(secs: i64) -> String {
    let secs = secs.max(0);
    format!("{}:{:02}", secs / 60, secs % 60)
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}

/// "5 minutes ago", "3 hours ago", "2 days ago". Empty for an unknown time.
pub fn time_ago(epoch_ms: i64) -> String {
    if epoch_ms <= 0 {
        return String::new();
    }
    let mins = (now_ms() - epoch_ms).max(0) / 60_000;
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

/// "10 Hours Ago", "Yesterday", "3 Days Ago" (title case, as the match
/// cards and session headers show it).
pub fn time_ago_title(epoch_ms: i64) -> String {
    if epoch_ms <= 0 {
        return String::new();
    }
    let mins = (now_ms() - epoch_ms).max(0) / 60_000;
    match mins {
        0 => "Just Now".to_owned(),
        1 => "1 Minute Ago".to_owned(),
        2..=59 => format!("{mins} Minutes Ago"),
        60..=119 => "1 Hour Ago".to_owned(),
        120..=1439 => format!("{} Hours Ago", mins / 60),
        1440..=2879 => "Yesterday".to_owned(),
        2880..=43_199 => format!("{} Days Ago", mins / 1440),
        43_200..=86_399 => "1 Month Ago".to_owned(),
        86_400..=525_599 => format!("{} Months Ago", mins / 43_200),
        _ => format!("{} Years Ago", (mins / 525_600).max(1)),
    }
}

/// KDA value on a match card: a deathless game counts as one death ("6.0"
/// for 4/0/2).
fn card_kda(p: &PlayerStats) -> f64 {
    p.kda().unwrap_or((p.kills + p.assists) as f64)
}

/// "3.3" (for "3.3 KDA"), "Perfect" for a deathless game.
pub fn kda_text(kda: Option<f64>) -> String {
    match kda {
        Some(k) => format!("{k:.1}"),
        None => "Perfect".to_owned(),
    }
}

/// Color of an LP change: bright turquoise for a gain, red for a loss.
pub fn lp_color(lp: i64) -> Rgba {
    if lp >= 0 { theme::TURQ } else { theme::LOSS }
}

/// "+27 LP", "-18 LP".
pub fn lp_text(lp: i64) -> String {
    if lp >= 0 {
        format!("+{lp} LP")
    } else {
        format!("{lp} LP")
    }
}

/// A "•" separator in a meta line.
pub fn dot() -> Div {
    div()
        .text_size(theme::MICRO)
        .text_color(theme::TEXT_HINT)
        .child("•")
}

// ---------------------------------------------------------------- badges

/// Most badges shown before "+N More".
pub const BADGES_SHOWN: usize = 3;

/// Medal color of a badge: gold, silver or bronze, as on blitz.gg.
fn badge_color(b: &Badge) -> Rgba {
    match b.kind {
        BadgeKind::Rank | BadgeKind::Placement => match b.label.as_str() {
            "MVP" | "1st" => theme::BADGE_GOLD,
            "2nd" => theme::BADGE_SILVER,
            _ => theme::BADGE_BRONZE,
        },
        BadgeKind::MultiKill => match b.label.as_str() {
            "Double Kill" => theme::BADGE_BRONZE,
            "Penta Kill" => theme::BADGE_GOLD,
            _ => theme::BADGE_SILVER,
        },
        _ => theme::BADGE_GOLD,
    }
}

/// One badge pill: a round medal with the glyph, and the label. The pill
/// starts behind the center of the medal, which overhangs it on the left.
/// On tall pills (match details header) the medal is larger than the pill
/// and glows.
pub fn badge_pill(b: &Badge, height: gpui::Pixels) -> Div {
    let color = badge_color(b);
    let tall = height >= px(30.);
    let size = if tall {
        height + px(5.)
    } else {
        height - px(4.)
    };
    let medal = div()
        .relative()
        .size(size)
        .flex_none()
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .border_2()
        .border_color(color)
        .bg(linear_gradient(
            180.,
            linear_color_stop(theme::mix(theme::SHADE10, color, 0.3), 0.),
            linear_color_stop(theme::mix(theme::SHADE10, color, 0.1), 1.),
        ))
        .when(tall, |d| {
            d.shadow(vec![gpui::BoxShadow {
                color: theme::alpha(color, 0.35).into(),
                offset: gpui::point(px(0.), px(0.)),
                blur_radius: px(4.),
                spread_radius: px(0.),
            }])
        })
        .child(icon(badge_icon(b.kind), size * 0.7, color));
    let label = if b.label == "MVP" {
        "MVP!".to_owned()
    } else {
        b.label.clone()
    };
    let label = div()
        .text_size(if tall { px(13.) } else { theme::META })
        .font_weight(theme::SEMIBOLD)
        .text_color(color)
        .child(label);
    let pill = div()
        .h(height)
        .flex()
        .flex_none()
        .items_center()
        .ml(size / 2.)
        .pl(size / 2. + if tall { px(8.) } else { px(6.) })
        .pr(if tall { px(10.) } else { px(8.) })
        .rounded_r(px(6.))
        .border_t_1()
        .border_r_1()
        .border_b_1()
        .border_color(theme::alpha(color, 0.35))
        .bg(theme::mix(theme::SHADE7, color, 0.06))
        .child(label);
    // The medal comes last so it paints over the pill's left edge.
    div()
        .relative()
        .h(size.max(height))
        .flex()
        .flex_none()
        .items_center()
        .child(pill)
        .child(
            medal
                .absolute()
                .left_0()
                .top((size.max(height) - size) / 2.),
        )
}

/// Glyph of a badge kind.
pub fn badge_icon(kind: BadgeKind) -> &'static str {
    match kind {
        BadgeKind::Rank | BadgeKind::Placement => icons::BADGE_RANK,
        BadgeKind::MultiKill => icons::BADGE_MULTIKILL,
        BadgeKind::FirstBlood => icons::BADGE_FIRST_BLOOD,
        BadgeKind::TopDamage => icons::BADGE_DAMAGE,
        BadgeKind::MostGold => icons::BADGE_GOLD,
        BadgeKind::TopCs => icons::BADGE_CS,
        BadgeKind::MostVision => icons::BADGE_VISION,
        BadgeKind::Deathless => icons::BADGE_DEATHLESS,
        BadgeKind::MostTanked => icons::BADGE_TANK,
    }
}

/// The "+N More" pill of the `hidden` badges, in the color of the first.
pub fn more_pill(hidden: &[Badge], height: gpui::Pixels) -> Div {
    let color = hidden.first().map_or(theme::BADGE_GOLD, badge_color);
    div()
        .h(height)
        .flex()
        .flex_none()
        .items_center()
        .px(px(8.))
        .rounded(px(6.))
        .border_1()
        .border_color(theme::alpha(color, 0.35))
        .bg(theme::mix(theme::SHADE7, color, 0.06))
        .text_size(if height >= px(30.) {
            px(13.)
        } else {
            theme::META
        })
        .font_weight(theme::SEMIBOLD)
        .text_color(color)
        .child(format!("+{} More", hidden.len()))
}

// ---------------------------------------------------------------- card

/// Card tint: MVP gold, else win turquoise, loss red, remake gray.
pub fn card_tint(outcome: Outcome, mvp: bool) -> Rgba {
    match (outcome, mvp) {
        (Outcome::Remake, _) => theme::SHADE4,
        (_, true) => theme::MVP,
        (o, false) => o.color(),
    }
}

/// The card background: the tint fading from the top left into the surface.
pub fn tinted_background(tint: Rgba) -> gpui::Background {
    linear_gradient(
        110.,
        linear_color_stop(theme::mix(theme::SHADE8, tint, 0.1), 0.),
        linear_color_stop(theme::STATS_CARD, 0.9),
    )
}

/// The soft glow of a portrait in its result color.
pub fn portrait_glow(tint: Rgba) -> Vec<gpui::BoxShadow> {
    vec![gpui::BoxShadow {
        color: theme::alpha(tint, 0.2).into(),
        offset: gpui::point(px(0.), px(0.)),
        blur_radius: px(10.),
        spread_radius: px(0.),
    }]
}

/// A match card for the player `puuid`. `id` must be unique on the page.
/// Clicking opens the match details.
pub fn match_card(
    id: impl Into<ElementId>,
    game: &MatchView,
    puuid: &str,
    state: &AppState,
    entity: &Entity<AppState>,
) -> Stateful<Div> {
    let Some(index) = game.player_index(puuid) else {
        return div().id(id);
    };
    let p = &game.players[index];
    let outcome = Outcome::of(game, p);
    let all_badges = if outcome == Outcome::Remake {
        Vec::new()
    } else {
        badges(game, index)
    };
    let mvp = all_badges
        .first()
        .is_some_and(|b| b.kind == BadgeKind::Rank && b.label == "MVP");
    let tint = card_tint(outcome, mvp);
    let champion = state.champion_name(p.champion_id).unwrap_or("").to_owned();
    let minutes = game.minutes();

    let portrait = div()
        .id("portrait")
        .size(px(52.))
        .flex_none()
        .rounded(px(8.))
        .border_2()
        .border_color(tint)
        .bg(theme::SHADE9)
        .shadow(portrait_glow(tint))
        .p(px(2.))
        .tooltip(tooltip(format!("{champion}, level {}", p.champion_level)))
        .child(champion_icon(
            state.champion_image(p.champion_id),
            &champion,
            px(44.),
        ));

    let meta = |text: String| {
        div()
            .text_size(theme::META)
            .text_color(theme::TEXT_LABEL)
            .child(text)
    };
    let result_line = div()
        .flex()
        .items_center()
        .gap(px(7.))
        .child(
            div()
                .text_size(theme::HEADING)
                .line_height(px(22.))
                .font_weight(theme::BOLD)
                .text_color(tint)
                .child(outcome.label()),
        )
        .when_some(game.lp_change, |d, lp| {
            d.child(dot()).child(
                div()
                    .text_size(theme::META)
                    .font_weight(theme::BOLD)
                    .text_color(lp_color(lp))
                    .child(lp_text(lp)),
            )
        })
        .child(dot())
        .child(meta(queue_name(game.queue_id).to_owned()))
        .child(dot())
        .child(tabular(meta(format_duration(game.duration_secs))))
        .child(dot())
        .child(meta(time_ago_title(game.ended_ms())));

    let stat = |value: String, color: Rgba, detail: String, width: f32| {
        div()
            .min_w(px(width))
            .flex()
            .flex_col()
            .gap(px(1.))
            .whitespace_nowrap()
            .child(tabular(
                div()
                    .text_size(theme::TAB)
                    .line_height(px(19.))
                    .font_weight(theme::BOLD)
                    .text_color(color)
                    .child(value),
            ))
            .child(tabular(
                div()
                    .text_size(theme::META)
                    .line_height(px(18.))
                    .text_color(theme::TEXT_HINT)
                    .child(detail),
            ))
    };
    let kda = card_kda(p);
    let stats = div()
        .flex()
        .items_center()
        .child(stat(
            format!("{kda:.1} KDA"),
            theme::kda_color(Some(kda)),
            format!("{} / {} / {}", p.kills, p.deaths, p.assists),
            71.,
        ))
        .child(stat(
            format!("{:.1} CS/Min.", p.cs() as f64 / minutes),
            theme::TEXT,
            format!("{} CS", p.cs()),
            94.,
        ))
        .child(stat(
            format!("{:.0} GPM", p.gold_earned as f64 / minutes),
            theme::TEXT,
            format!("{:.1}k Gold", p.gold_earned as f64 / 1000.),
            80.,
        ))
        .child(loadout(p, state));

    let mut pills: Vec<Div> = all_badges
        .iter()
        .take(BADGES_SHOWN)
        .map(|b| badge_pill(b, px(28.)))
        .collect();
    if all_badges.len() > BADGES_SHOWN {
        pills.push(more_pill(&all_badges[BADGES_SHOWN..], px(28.)));
    }

    let body = div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(px(12.))
        .child(result_line)
        .child(stats)
        .when(!pills.is_empty(), |d| {
            // The medals overhang the text column by 8px.
            d.child(div().flex().gap(px(8.)).ml(px(-8.)).children(pills))
        });

    let entity = entity.clone();
    let open = game.clone();
    let who = puuid.to_owned();
    div()
        .id(id)
        .flex()
        .gap(px(16.))
        .px(px(15.))
        .pt(px(15.))
        .pb(px(14.))
        .rounded(theme::RADIUS_CARD)
        .border_1()
        .border_color(theme::alpha(tint, 0.05))
        .bg(tinted_background(tint))
        .cursor_pointer()
        .hover(|s| s.border_color(theme::alpha(tint, 0.35)))
        .on_click(move |_, _, cx| {
            entity.update(cx, |s, cx| s.open_match(&open, &who, cx));
        })
        .child(portrait)
        .child(body)
        .when(game.players.len() > 1, |d| {
            d.child(teams(game, puuid, state))
        })
}

/// Spells (2 rows), keystone and secondary tree, then the items in two
/// rows of four (the trinket ends the first row, the role quest's item the
/// second).
pub fn loadout(p: &PlayerStats, state: &AppState) -> Div {
    let spell = |key: i64| {
        div()
            .size(px(22.))
            .rounded(px(4.))
            .overflow_hidden()
            .child(item_icon(state.spell_image(key), px(22.)))
    };
    let items = |slots: [usize; 4]| {
        div().flex().gap(px(2.)).children(slots.map(|i| {
            let id = p.items.get(i).copied().unwrap_or(p.quest_item);
            item_icon((id > 0).then(|| state.item_image(id)).flatten(), px(24.))
        }))
    };
    div()
        .flex()
        .items_center()
        .gap(px(14.))
        .child(
            div()
                .flex()
                .gap(px(4.))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .child(spell(p.spells[0]))
                        .child(spell(p.spells[1])),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap(px(2.))
                        .child(rune_icon(state.rune_image(p.keystone), px(22.)))
                        .child(rune_icon(state.rune_image(p.secondary_style), px(18.))),
                ),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(items([0, 1, 2, 6]))
                .child(items([3, 4, 5, 7])),
        )
}

/// Both teams' player lists (blue left, red right).
fn teams(game: &MatchView, puuid: &str, state: &AppState) -> Div {
    let arena = game.is_arena();
    let mut team_ids: Vec<i64> = game.players.iter().map(|p| p.team(arena)).collect();
    team_ids.sort_unstable();
    team_ids.dedup();
    let column = |team: i64| {
        div().w(px(80.)).flex().flex_col().gap(px(2.)).children(
            game.team_players(team).take(5).map(|p| {
                let me = p.puuid == puuid;
                let champion = state.champion_name(p.champion_id).unwrap_or("");
                div()
                    .h(px(20.))
                    .flex()
                    .items_center()
                    .gap(px(4.))
                    .child(champion_icon(
                        state.champion_image(p.champion_id),
                        champion,
                        px(20.),
                    ))
                    .child(
                        div()
                            .flex_none()
                            .w(px(54.))
                            // Not `truncate()`: gpui keeps its first,
                            // unbounded measure and draws no ellipsis.
                            .overflow_hidden()
                            .line_clamp(1)
                            .text_ellipsis()
                            .text_size(theme::META)
                            .text_color(if me { theme::TEXT } else { theme::TEXT_HINT })
                            .when(me, |d| d.font_weight(theme::SEMIBOLD))
                            .child(p.game_name.clone()),
                    )
            }),
        )
    };
    let (left, right) = if arena {
        // Arena: the player's own team and the team that placed first.
        let mine = game.player(puuid).map_or(0, |p| p.team(true));
        let other = team_ids.iter().copied().find(|&t| t != mine).unwrap_or(0);
        (mine, other)
    } else {
        (100, 200)
    };
    div()
        .flex()
        .flex_none()
        .gap(px(2.))
        .pt(px(2.))
        .child(column(left))
        .child(column(right))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn durations() {
        assert_eq!(format_duration(1867), "31:07");
        assert_eq!(format_duration(-5), "0:00");
    }

    #[test]
    fn queue_names() {
        assert_eq!(queue_name(440), "Ranked Flex");
        assert_eq!(queue_name(400), "Normal Draft");
        assert_eq!(queue_name(2400), "ARAM Mayhem");
        assert_eq!(queue_name(12345), "Other");
    }

    #[test]
    fn titles() {
        let hour = 3_600_000;
        assert_eq!(time_ago_title(now_ms() - 10 * hour), "10 Hours Ago");
        assert_eq!(time_ago_title(now_ms() - 30 * hour), "Yesterday");
        assert_eq!(time_ago_title(now_ms() - 50 * hour), "2 Days Ago");
        assert_eq!(lp_text(27), "+27 LP");
        assert_eq!(lp_text(-18), "-18 LP");
    }
}
