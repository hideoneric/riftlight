//! Team damage bars and player cards.

use gpui::{
    AnyElement, Context, Div, IntoElement, ObjectFit, Rgba, div, linear_color_stop,
    linear_gradient, point, prelude::*, px, relative,
};
use rl_engine::blitz::DamageShare;
use rl_engine::champ_select::{SelectMode, damage_message, damage_percents, team_damage};
use rl_engine::{ChampSelectMember, ChampSelectView, Command, MemberRank};

use super::{CARD_RADIUS, ChampSelectPage, Hover, champions, float, name_of, popup};
use crate::assets::icons;
use crate::components::{
    avatar, champion_icon, icon, primary_fill, rank_crest, role_icon, rune_icon, skeleton, tabular,
    tooltip, truncate_chars,
};
use crate::sized_image::sized_img;
use crate::state::AppState;
use crate::theme;
use crate::views::ChampionTab;

/// Height of a damage bar.
const BAR_HEIGHT: gpui::Pixels = px(32.);
/// Height of a player card.
const CARD_HEIGHT: gpui::Pixels = px(352.);

/// A team bar's box under this percent stays empty: the text does not fit.
const LABEL_FROM: u32 = 6;

/// Fill and text color of the AD, AP and true damage segments.
fn segment_colors() -> [(Rgba, Rgba); 3] {
    [
        (theme::mix(theme::SHADE9, theme::AD, 0.14), theme::AD),
        (theme::mix(theme::SHADE9, theme::AP, 0.14), theme::AP),
        (
            theme::mix(theme::SHADE9, theme::TRUE_DMG, 0.12),
            theme::TEXT,
        ),
    ]
}

/// A damage bar: one segment per damage type, as wide as its share, with
/// the percent inside. Without data it shows three empty slots.
pub(super) fn damage_bar(share: Option<&DamageShare>, height: gpui::Pixels, labels: bool) -> Div {
    let bar = div().flex().gap(px(4.)).h(height).w_full();
    let Some(share) = share else {
        // Empty slots are 4px lower than a filled bar.
        let bar = bar.h(height - px(4.));
        return bar.children((0..3).map(|_| {
            div()
                .flex_1()
                .h_full()
                .rounded(px(4.))
                .bg(theme::mix(theme::SHADE9, theme::SHADE8, 0.5))
                .border_1()
                .border_color(theme::SHADE8)
        }));
    };
    let (ad, ap, tr) = damage_percents(share);
    let [ad_colors, ap_colors, tr_colors] = segment_colors();
    // Team bars read AD, AP, true; card bars put AP first, as Blitz does.
    let parts = if labels {
        [
            ((ad, "AD"), ad_colors),
            ((ap, "AP"), ap_colors),
            ((tr, ""), tr_colors),
        ]
    } else {
        [
            ((ap, "AP"), ap_colors),
            ((ad, "AD"), ad_colors),
            ((tr, ""), tr_colors),
        ]
    };
    bar.children(parts.into_iter().filter(|((pct, _), _)| *pct > 0).map(
        |((pct, kind), (fill, text))| {
            let label = if labels && pct < LABEL_FROM {
                String::new()
            } else if !labels || kind.is_empty() || pct < 15 {
                format!("{pct}%")
            } else {
                format!("{pct}% {kind}")
            };
            // Card boxes have no fixed minimum: they never get narrower
            // than their text, so the percent is always complete.
            div()
                .flex_basis(relative(pct as f32 / 100.))
                .flex_shrink()
                .when(labels, |d| d.min_w(px(17.)).justify_center())
                .when(!labels, |d| d.px(px(4.)))
                .h_full()
                .flex()
                .items_center()
                .rounded(if labels { px(8.) } else { px(5.) })
                .bg(fill)
                .border_1()
                .border_color(theme::alpha(text, 0.2))
                .text_size(if labels { px(13.) } else { px(11.) })
                .font_weight(if labels { theme::SEMIBOLD } else { theme::BOLD })
                .text_color(text)
                .whitespace_nowrap()
                .child(label)
        },
    ))
}

/// One labelled damage bar that sends its summary to the lobby chat when
/// clicked.
fn damage_block(
    state: &AppState,
    id: &'static str,
    title: &'static str,
    chat_name: &'static str,
    share: Option<DamageShare>,
) -> gpui::Stateful<Div> {
    let commands = state.commands.clone();
    // The hover frame sits 5px around the block, so the bars do not move.
    div()
        .id(id)
        .flex()
        .flex_col()
        .flex_1()
        .min_w(px(0.))
        .m(px(-5.))
        .p(px(4.))
        .gap(px(4.))
        .rounded(px(8.))
        .border_1()
        .border_color(theme::alpha(theme::SHADE5, 0.))
        .when_some(share, |d, share| {
            let message = damage_message(chat_name, &share);
            d.cursor_pointer()
                .hover(|s| s.bg(theme::MENU_SURFACE).border_color(theme::MENU_HOVER))
                .tooltip(tooltip(format!("Sends \"{message}\" to the lobby chat")))
                .on_click(move |_, _, _| commands.send(Command::SendLobbyChat(message.clone())))
        })
        .child(
            div()
                .flex()
                .justify_between()
                .items_end()
                .px(px(4.))
                .line_height(px(16.))
                .text_size(theme::META)
                .font_weight(theme::SEMIBOLD)
                .child(div().text_color(theme::SHADE4).child(title))
                .when(share.is_some(), |d| {
                    d.child(
                        div()
                            .text_size(theme::META)
                            .font_weight(theme::SEMIBOLD)
                            .text_color(theme::TEXT)
                            .child("Click to send to lobby chat"),
                    )
                }),
        )
        .child(damage_bar(share.as_ref(), BAR_HEIGHT, true))
}

/// "Your Team Damage" and "Enemy Team Damage" (one lobby bar in Arena,
/// only the own team in ARAM).
pub(super) fn damage_row(
    page: &ChampSelectPage,
    view: &ChampSelectView,
    cx: &Context<ChampSelectPage>,
) -> Div {
    let state = page.state.read(cx);
    let damage = &view.meta.damage;
    let ours = team_damage(&champions(&view.my_team), damage);
    let theirs = team_damage(&champions(&view.their_team), damage);
    // Blitz leaves more room above the cards than the page gap.
    let row = div().flex().gap(theme::SPACE_6).mt(px(4.)).mb(px(18.));
    match view.mode {
        SelectMode::Arena => {
            let all: Vec<i64> = champions(&view.my_team)
                .into_iter()
                .chain(champions(&view.their_team))
                .collect();
            row.child(damage_block(
                state,
                "cs-damage-lobby",
                "Lobby Damage",
                "Lobby",
                team_damage(&all, damage),
            ))
        }
        mode if mode.is_aram() && view.their_team.iter().all(|m| m.champion_id == 0) => {
            row.child(damage_block(
                state,
                "cs-damage-ours",
                "Your Team Damage",
                "Our team",
                ours,
            ))
        }
        _ => row
            .child(damage_block(
                state,
                "cs-damage-ours",
                "Your Team Damage",
                "Our team",
                ours,
            ))
            .child(damage_block(
                state,
                "cs-damage-theirs",
                "Enemy Team Damage",
                "Enemy team",
                theirs,
            )),
    }
}

/// Both teams' cards: five per row (six in Arena).
pub(super) fn cards(
    page: &ChampSelectPage,
    view: &ChampSelectView,
    cx: &Context<ChampSelectPage>,
) -> Div {
    // Arena has no sides in champ select: everyone goes in rows of six.
    let (per_row, teams): (usize, Vec<(usize, Vec<&ChampSelectMember>)>) =
        if view.mode == SelectMode::Arena {
            (
                6,
                vec![(0, view.my_team.iter().chain(&view.their_team).collect())],
            )
        } else {
            (
                5,
                vec![
                    (0, view.my_team.iter().collect()),
                    (1, view.their_team.iter().collect()),
                ],
            )
        };
    let mut rows = Vec::new();
    for (team, members) in teams {
        for (chunk_index, chunk) in members.chunks(per_row).enumerate() {
            let mut row: Vec<AnyElement> = chunk
                .iter()
                .enumerate()
                .map(|(i, m)| player_card(page, view, team, chunk_index * per_row + i, m, cx))
                .collect();
            while row.len() < per_row {
                row.push(div().flex_1().into_any_element());
            }
            rows.push(div().flex().gap(px(6.)).children(row));
        }
    }
    div().flex().flex_col().gap(theme::SPACE_4).children(rows)
}

/// The fallback name of a player the client hides.
fn hidden_name(view: &ChampSelectView, team: usize) -> &'static str {
    match (view.mode, team) {
        (SelectMode::Arena, _) => "Anonymous",
        (_, 1) => "Opponent",
        _ => "Summoner",
    }
}

/// A player card: rank on top, name, champion, portrait, mastery, recent
/// stats on the champion (not in ARAM, like the reference) and its damage
/// split, over the champion's loading art. Enemy cards open a menu on
/// click.
fn player_card(
    page: &ChampSelectPage,
    view: &ChampSelectView,
    team: usize,
    index: usize,
    m: &ChampSelectMember,
    cx: &Context<ChampSelectPage>,
) -> AnyElement {
    let state = page.state.read(cx);
    let rank_color = m.rank.ranked().map(|r| theme::rank_colors(&r.tier));
    // The local player is marked by the logo before the name, not the border.
    let border = rank_color.map_or(theme::SHADE6, |c| theme::mix(theme::SHADE8, c.fill, 0.28));
    let champion = (m.champion_id > 0).then_some(m.champion_id);
    let champion_name = champion.map(|c| name_of(state, c));
    let name = m
        .display_name
        .as_deref()
        .map(|n| n.split('#').next().unwrap_or(n).to_owned())
        .unwrap_or_else(|| hidden_name(view, team).to_owned());

    let mut card = div()
        .id(("cs-player", team * 10 + index))
        .relative()
        .flex_1()
        .min_w(px(0.))
        .h(CARD_HEIGHT)
        .overflow_hidden()
        .w_full()
        .rounded(CARD_RADIUS)
        .bg(theme::SHADE8)
        .border_color(border)
        .border_2();

    // Loading art, faded into the card.
    if let Some(path) = champion.and_then(|c| state.champion_loading_image(c)) {
        card = card
            .child(
                // gpui clips to a rectangle only, so the image starts at
                // the top edge and rounds its own corners.
                sized_img(path)
                    .absolute()
                    .top_0()
                    .left_0()
                    .w_full()
                    .h(px(260.))
                    .rounded_t(CARD_RADIUS - px(2.))
                    .object_fit(ObjectFit::Cover)
                    .opacity(if m.locked { 0.22 } else { 0.14 }),
            )
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full()
                    .bg(linear_gradient(
                        180.,
                        linear_color_stop(theme::alpha(theme::SHADE8, 0.1), 0.),
                        linear_color_stop(theme::SHADE8, 0.75),
                    )),
            );
    }
    // A dark 2px ring inside the border.
    card = card.child(
        div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .rounded(CARD_RADIUS - px(2.))
            .border_2()
            .border_color(theme::SHADE10),
    );

    let mut content = div()
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .flex()
        .flex_col()
        .items_center();
    // Rank: division and record, "Unranked", or a skeleton while loading.
    content = content.child(match (&m.rank, rank_color) {
        (MemberRank::Ranked(rank), Some(colors)) => div()
            .flex()
            .flex_col()
            .items_center()
            .h(px(44.))
            .pt(px(13.))
            .child(
                div()
                    .line_height(px(15.))
                    .text_size(theme::META)
                    .font_weight(theme::BOLD)
                    .text_color(colors.text)
                    .child(if rank.division.is_empty() {
                        rank.tier.chars().take(1).collect::<String>()
                    } else {
                        rank.division.clone()
                    }),
            )
            .child(
                div()
                    .mt(px(2.))
                    .text_size(px(11.))
                    .font_weight(theme::SEMIBOLD)
                    .text_color(colors.text)
                    .child(format!("{}W - {}L", rank.wins, rank.losses)),
            ),
        (MemberRank::Unranked, _) => div()
            .flex()
            .justify_center()
            .h(px(44.))
            .pt(px(13.))
            .text_size(theme::META)
            .font_weight(theme::SEMIBOLD)
            .text_color(theme::TEXT_HINT)
            .child("Unranked"),
        (MemberRank::Loading, _) => div()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(4.))
            .h(px(44.))
            .pt(px(14.))
            .child(skeleton(px(16.), px(12.)))
            .child(skeleton(px(48.), px(10.))),
        _ => div().h(px(44.)),
    });
    // Name and champion.
    content = content
        .child(
            div()
                .mt(px(34.))
                .flex()
                .items_center()
                .gap(px(4.))
                .px(theme::SPACE_2)
                .when(m.is_local, |d| {
                    d.child(icon(icons::LOGO, px(12.), theme::PRIMARY))
                })
                .child(player_name(
                    ("cs-player-name", team * 10 + index),
                    &page.state,
                    m.display_name.as_deref(),
                    div()
                        .text_size(theme::TAB)
                        .font_weight(theme::SEMIBOLD)
                        .text_color(theme::TEXT)
                        .whitespace_nowrap()
                        .child(truncate_chars(&name, 16)),
                )),
        )
        .child(
            div()
                .mt(px(-2.))
                .text_size(theme::MICRO)
                .font_weight(theme::SEMIBOLD)
                .text_color(theme::TEXT_LABEL)
                .child(
                    champion_name
                        .as_deref()
                        .map_or("--".to_owned(), str::to_uppercase),
                ),
        );
    // Portrait.
    content = content.child(
        div().mt(px(36.)).child(match champion {
            Some(c) => open_champion_on_click(
                ("cs-player-champion", team * 10 + index),
                &page.state,
                c,
                avatar(state.champion_image(c), &name_of(state, c), px(40.)),
            )
            .into_any_element(),
            None => div()
                .size(px(40.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(20.))
                .bg(theme::HELMET_WELL)
                .child(icon(icons::CS_HELMET, px(24.), theme::SHADE4))
                .into_any_element(),
        }),
    );
    // Mastery and stats.
    let record = m.record;
    let dim = |text: String, strong: bool| {
        div()
            .line_height(px(16.))
            .text_size(px(11.))
            .font_weight(theme::SEMIBOLD)
            .text_color(if strong {
                theme::STATS_LABEL
            } else {
                theme::SHADE4
            })
            .child(text)
    };
    let wr_color = record.map_or(theme::SHADE4, |r| theme::win_rate_color(r.win_rate()));
    let short = |v: f64| {
        if v.fract().abs() < 0.05 {
            format!("{v:.0}")
        } else {
            format!("{v:.1}")
        }
    };
    let (wr, kda, games, avg) = match record {
        Some(r) => {
            let (k, d, a) = r.averages();
            (
                format!("{:.0}% WR", r.win_rate() * 100.),
                format!("{:.1} KDA", r.kda()),
                format!("{} Games", r.games),
                format!("{} / {} / {}", short(k), short(d), short(a)),
            )
        }
        None => (
            "-- WR".to_owned(),
            "-- KDA".to_owned(),
            "-- Games".to_owned(),
            "- / - / -".to_owned(),
        ),
    };
    content = content
        .child(div().h(px(49.)))
        .child(
            div()
                .h(px(16.))
                .text_size(theme::META)
                .font_weight(theme::SEMIBOLD)
                .text_color(theme::TEXT_SECONDARY)
                .children(m.mastery.map(|level| format!("Mastery {level}"))),
        )
        // ARAM cards show only the mastery, like the reference.
        .when(!view.mode.is_aram(), |d| {
            d.child(
                div()
                    .mt(px(7.))
                    .flex()
                    .gap(theme::SPACE_4)
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .items_center()
                            .child(dim(wr, record.is_some()).text_color(wr_color))
                            .child(dim(games, record.is_some())),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .items_center()
                            .child(dim(kda, record.is_some()))
                            .child(dim(avg, record.is_some())),
                    ),
            )
        })
        .child(div().flex_1())
        .child(
            div()
                .w_full()
                .px(theme::SPACE_2)
                .pb(theme::SPACE_2)
                .children(
                    champion
                        .and_then(|c| view.meta.damage.get(&c))
                        .map(|share| damage_bar(Some(share), px(23.), false)),
                ),
        );
    card = card.child(content);

    // Spells, top left.
    if m.spells.0 > 0 || m.spells.1 > 0 {
        card = card.child(
            div()
                .absolute()
                .top(px(8.))
                .left(px(8.))
                .flex()
                .gap(px(2.))
                .child(rune_icon(state.spell_image(m.spells.0 as i64), px(16.)))
                .child(rune_icon(state.spell_image(m.spells.1 as i64), px(16.))),
        );
    }
    // Most played champions, top right, with their records on hover.
    if !m.top_champions.is_empty() {
        let target = Hover::PlayerChampions(team, index);
        let open = page.hover == Some(target);
        let mut top = div()
            .id(("cs-player-top", team * 10 + index))
            .absolute()
            .top(px(6.))
            .right(px(5.))
            .flex()
            .gap(px(4.))
            .on_hover(cx.listener(move |page, on: &bool, _, cx| page.set_hover(target, *on, cx)))
            .children(m.top_champions.iter().take(3).map(|r| {
                avatar(
                    state.champion_image(r.champion_id),
                    &name_of(state, r.champion_id),
                    px(16.),
                )
            }));
        if open {
            top = top.child(float(
                point(px(-137.), px(22.)),
                top_champions_popup(state, m),
            ));
        }
        card = card.child(top);
    }
    // Enemy menu.
    if team == 1
        && let Some(c) = champion
    {
        card = card
            .cursor_pointer()
            .on_click(cx.listener(move |page, _, _, cx| {
                page.enemy_menu = if page.enemy_menu == Some(index) {
                    None
                } else {
                    Some(index)
                };
                cx.notify();
            }));
        if page.enemy_menu == Some(index) {
            card = card.child(enemy_menu(page, state, index, c, cx));
        }
    }
    // Rank wings over the top border, outside the clipped card.
    let wings = m.rank.ranked().zip(rank_color).map(|(rank, colors)| {
        div()
            .absolute()
            .top(px(-5.))
            .left_0()
            .right_0()
            .flex()
            .justify_center()
            .child(rank_crest(&rank.tier, px(24.), colors.text))
    });
    div()
        .relative()
        .flex_1()
        .min_w(px(0.))
        .child(card)
        .children(wings)
        .into_any_element()
}

/// A player's name that opens their profile when clicked. Hidden players
/// (no Riot ID) get plain text.
pub(crate) fn player_name(
    id: impl Into<gpui::ElementId>,
    state: &gpui::Entity<AppState>,
    riot_id: Option<&str>,
    label: Div,
) -> AnyElement {
    let Some(riot_id) = riot_id.filter(|id| id.contains('#')).map(str::to_owned) else {
        return label.into_any_element();
    };
    let state = state.clone();
    label
        .id(id)
        .cursor_pointer()
        .hover(|s| s.underline())
        .on_click(move |_, _, cx| {
            cx.stop_propagation();
            state.update(cx, |s, cx| {
                s.lookup_summoner(&riot_id, cx);
                s.open_profile(true, crate::views::ProfileTab::Overview, cx);
            });
        })
        .into_any_element()
}

/// Wraps `child` so a click opens the champion's page.
pub(crate) fn open_champion_on_click(
    id: impl Into<gpui::ElementId>,
    state: &gpui::Entity<AppState>,
    champion_id: i64,
    child: impl IntoElement,
) -> gpui::Stateful<Div> {
    let state = state.clone();
    div()
        .id(id)
        .cursor_pointer()
        .on_click(move |_, _, cx| {
            cx.stop_propagation();
            state.update(cx, |s, cx| s.open_champion(champion_id, None, cx));
        })
        .child(child)
}

/// Recent records on the player's most played champions.
fn top_champions_popup(state: &AppState, m: &ChampSelectMember) -> Div {
    popup()
        .w(px(186.))
        .p(px(6.))
        .gap(px(4.))
        .border_0()
        .bg(theme::SHADE10)
        .children(m.top_champions.iter().take(6).map(|r| {
            let name = name_of(state, r.champion_id);
            div()
                .flex()
                .items_center()
                .gap(theme::SPACE_2)
                .h(px(40.))
                .px(px(6.))
                .rounded(theme::RADIUS_SMALL)
                .bg(theme::SHADE9)
                .child(
                    div()
                        .relative()
                        .flex_none()
                        // Room for the role icon over the right edge.
                        .when(r.role.is_some(), |d| d.w(px(40.)))
                        .child(champion_icon(
                            state.champion_image(r.champion_id),
                            &name,
                            px(28.),
                        ))
                        .children(r.role.map(|role| {
                            role_icon(Some(role), px(15.), theme::TEXT)
                                .absolute()
                                .left(px(26.))
                                .top(px(7.))
                        })),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .text_size(theme::CAPTION)
                                .font_weight(theme::BOLD)
                                .text_color(theme::TEXT)
                                .child(name.to_uppercase()),
                        )
                        .child(
                            tabular(div())
                                .flex()
                                .gap(px(4.))
                                .text_size(theme::CAPTION)
                                .font_weight(theme::SEMIBOLD)
                                .child(
                                    div()
                                        .text_color(if r.wins * 2 > r.games {
                                            theme::WIN
                                        } else {
                                            theme::TEXT_SECONDARY
                                        })
                                        .child(format!("{}W - {}L", r.wins, r.losses())),
                                )
                                .child(div().text_color(theme::TEXT_HINT).child("-"))
                                .child(
                                    div()
                                        .text_color(theme::kda_color(Some(r.kda())))
                                        .child(format!("{:.1} KDA", r.kda())),
                                ),
                        ),
                )
        }))
}

/// `[Champion] [Counters] [Synergies]` over an enemy card.
fn enemy_menu(
    page: &ChampSelectPage,
    state: &AppState,
    index: usize,
    champion_id: i64,
    cx: &Context<ChampSelectPage>,
) -> gpui::Stateful<Div> {
    let name = name_of(state, champion_id);
    let entity = page.state.clone();
    let entry = move |i: usize, label: String, primary: bool, tab: ChampionTab| {
        let entity = entity.clone();
        div()
            .id(("cs-enemy-menu", index * 3 + i))
            .flex()
            .items_center()
            .justify_center()
            .h(px(32.))
            .rounded(px(8.))
            .cursor_pointer()
            .text_size(px(14.))
            .font_weight(theme::SEMIBOLD)
            .when(primary, |d| {
                d.bg(primary_fill())
                    .text_color(theme::TEXT)
                    .hover(|s| s.bg(theme::PRIMARY_HOVER))
            })
            .when(!primary, |d| {
                d.bg(theme::SHADE6)
                    .text_color(theme::TEXT_SECONDARY)
                    .hover(|s| s.text_color(theme::TEXT))
            })
            .on_click(move |_, _, cx| {
                entity.update(cx, |s, cx| s.open_champion_on(champion_id, None, tab, cx));
            })
            .child(label)
    };
    div()
        .id(("cs-enemy-menu-box", index))
        .occlude()
        .absolute()
        .top(px(18.))
        .left(px(22.))
        .right(px(22.))
        .flex()
        .flex_col()
        .gap(theme::SPACE_2)
        .p(px(7.))
        .rounded(theme::RADIUS_INNER)
        .bg(theme::alpha(theme::SHADE10, 0.95))
        .on_mouse_down_out(cx.listener(move |page, _, _, cx| {
            if page.enemy_menu == Some(index) {
                page.enemy_menu = None;
                cx.notify();
            }
        }))
        .child(entry(
            0,
            name,
            true,
            ChampionTab::Build(crate::views::GameMode::Ranked),
        ))
        .child(entry(
            1,
            "Counters".to_owned(),
            false,
            ChampionTab::Counters,
        ))
        .child(entry(
            2,
            "Synergies".to_owned(),
            false,
            ChampionTab::Synergies,
        ))
}
