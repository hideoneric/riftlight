//! Dialogs drawn over the page (`AppState::modal`): the search dialog, the
//! settings dialog frame, the changelog, the feedback form and the language
//! picker. [`render`] draws the backdrop and the dialog for a [`Modal`];
//! clicking the backdrop or pressing Escape closes it, except for the
//! first-run setup dialog, which closes only through its own buttons.

use gpui::{
    AnyElement, App, Context, Entity, IntoElement, MouseButton, SharedString, Window,
    WindowControlArea, div, prelude::*, px,
};

use crate::app_view::AppView;
use crate::assets::icons;
use crate::components::{TextInput, avatar, champion_icon, icon, micro_text};
use crate::state::AppState;
use crate::theme;
use crate::views::{ChampionTab, GameMode, Modal, Pages, ProfileTab, SettingsTab, language};

/// Characters needed before profiles are searched.
const PROFILE_MIN_CHARS: usize = 3;
/// Most champion rows in the search dialog.
const MAX_CHAMPION_RESULTS: usize = 6;

/// An account in the profile switcher.
pub struct Account {
    /// `Name#TAG`.
    pub riot_id: String,
    /// Profile icon file, once downloaded.
    pub icon: Option<std::path::PathBuf>,
    /// Short region label ("EUW").
    pub region: String,
    /// The logged-in player.
    pub own: bool,
}

/// The logged-in player first, then players found this session.
pub fn known_accounts(state: &AppState) -> Vec<Account> {
    let mut accounts = Vec::new();
    if let (Some(name), Some(summoner)) = (state.summoner_name(), state.summoner.as_ref()) {
        accounts.push(Account {
            riot_id: name,
            icon: state.profile_icon_image(summoner.profile_icon_id),
            region: region_label(state.settings.platform),
            own: true,
        });
    }
    for profile in &state.recent_profiles {
        accounts.push(Account {
            riot_id: profile.riot_id.clone(),
            icon: state.profile_icon_image(profile.profile_icon_id),
            region: region_label(profile.platform),
            own: false,
        });
    }
    accounts
}

/// "EUW" for `EUW1`, "KR" for `KR`.
fn region_label(platform: rl_engine::riot_api::Platform) -> String {
    platform
        .as_str()
        .trim_end_matches(|c: char| c.is_ascii_digit())
        .to_owned()
}

/// Enter in the search dialog: a Riot ID opens that profile, anything else
/// opens the best champion match.
pub fn submit_search(state: &Entity<AppState>, query: &str, cx: &mut App) {
    if query.contains('#') {
        let riot_id = query.to_owned();
        state.update(cx, |s, cx| {
            s.set_modal(None, cx);
            s.lookup_summoner(&riot_id, cx);
            s.open_profile(true, ProfileTab::Overview, cx);
        });
    } else if let Some((id, _)) = champion_matches(state.read(cx), query).into_iter().next() {
        state.update(cx, |s, cx| {
            s.set_modal(None, cx);
            s.open_champion(id, None, cx);
        });
    }
}

/// Champions whose name contains `query`, names starting with it first.
fn champion_matches(state: &AppState, query: &str) -> Vec<(i64, String)> {
    let query = query.trim().to_lowercase();
    let Some(data) = state.static_data.as_deref() else {
        return Vec::new();
    };
    if query.is_empty() {
        return Vec::new();
    }
    let mut found: Vec<(bool, i64, String)> = data
        .champions
        .iter()
        .filter_map(|(&id, c)| {
            let name = c.name.to_lowercase();
            name.contains(&query)
                .then(|| (!name.starts_with(&query), id, c.name.clone()))
        })
        .collect();
    found.sort_by(|a, b| (a.0, &a.2).cmp(&(b.0, &b.2)));
    found
        .into_iter()
        .take(MAX_CHAMPION_RESULTS)
        .map(|(_, id, name)| (id, name))
        .collect()
}

/// Backdrop plus the dialog for `modal`.
pub fn render(
    modal: Modal,
    state: &Entity<AppState>,
    search: &Entity<TextInput>,
    pages: &Pages,
    window: &mut Window,
    cx: &mut Context<AppView>,
) -> AnyElement {
    let close_state = state.clone();
    let (body, top_aligned) = match modal {
        Modal::Search => (search_dialog(state, search, cx), true),
        Modal::Settings(tab) => (settings_dialog(tab, state, pages, window, cx), false),
        Modal::Changelog => (pages.changelog().into_any_element(), false),
        Modal::Feedback => (pages.feedback().into_any_element(), false),
        Modal::Onboarding => (pages.onboarding().into_any_element(), false),
        Modal::Language => {
            let locale = state.read(cx).settings.locale.clone();
            (language::dialog(state, &locale), false)
        }
    };
    div()
        .id("dialog-backdrop")
        .absolute()
        .inset_0()
        .flex()
        .justify_center()
        .when(top_aligned, |d| d.items_start().pt(px(16.)))
        .when(!top_aligned, |d| d.items_center())
        // blitz.gg blurs the page behind the release notes, gpui cannot. A
        // darker backdrop keeps its text from showing through.
        .bg(theme::alpha(
            theme::SHADE10,
            if modal == Modal::Changelog { 0.88 } else { 0.8 },
        ))
        .occlude()
        .on_mouse_down(MouseButton::Left, move |_, _, cx| {
            // The setup dialog closes only through its own buttons.
            if modal != Modal::Onboarding {
                close_state.update(cx, |s, cx| s.set_modal(None, cx))
            }
        })
        // The backdrop covers the main title bar. Keep its exposed strip
        // draggable without dismissing the dialog or activating controls below.
        .when(cfg!(windows), |d| {
            d.child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .right_0()
                    .h(theme::TITLE_BAR_HEIGHT)
                    .occlude()
                    .window_control_area(WindowControlArea::Drag),
            )
        })
        .child(
            // Clicks inside the dialog must not reach the backdrop. Search
            // also overlaps the Windows drag area and must mask it.
            div()
                .when(cfg!(windows), |d| d.occlude())
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(body),
        )
        .into_any_element()
}

/// A 22px bold dialog title with a close button (changelog, feedback).
pub fn dialog_header(title: impl Into<SharedString>, state: &Entity<AppState>) -> impl IntoElement {
    div()
        .flex()
        .flex_none()
        .items_center()
        .h(px(76.))
        .pl(px(20.))
        .pr(px(23.))
        .child(
            div()
                .flex_1()
                .text_size(px(22.))
                .font_weight(theme::BOLD)
                .text_color(theme::TEXT)
                .child(title.into()),
        )
        .child(close_button(state))
}

/// The 28px close button of a dialog.
fn close_button(state: &Entity<AppState>) -> impl IntoElement {
    let state = state.clone();
    div()
        .id("dialog-close")
        .size(px(28.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(theme::RADIUS_SMALL)
        .cursor_pointer()
        .hover(|s| s.bg(theme::SHADE6))
        .on_click(move |_, _, cx| state.update(cx, |s, cx| s.set_modal(None, cx)))
        .child(icon(
            icons::CLOSE,
            px(20.),
            theme::alpha(theme::SHADE2, 0.9),
        ))
}

// ---------------------------------------------------------------- settings

/// Widest settings dialog, from the reference at 1:1.
const SETTINGS_WIDTH: f32 = 1262.;
/// Gap above and below the settings dialog.
const SETTINGS_MARGIN: f32 = 39.;

/// The settings dialog frame: a 287px nav column (account, App Settings,
/// League of Legends Settings and Overlays) and the selected tab under a
/// 56px header. The content is the [`Pages::settings`] view.
fn settings_dialog(
    tab: SettingsTab,
    state: &Entity<AppState>,
    pages: &Pages,
    window: &mut Window,
    cx: &mut Context<AppView>,
) -> AnyElement {
    let s = state.read(cx);
    let name = s
        .summoner_name()
        .and_then(|n| n.split('#').next().map(str::to_owned))
        .unwrap_or_else(|| "Riftlight".to_owned());
    let icon_path = s
        .summoner
        .as_ref()
        .and_then(|sm| s.profile_icon_image(sm.profile_icon_id));
    let title = match tab {
        SettingsTab::App => "App Settings",
        SettingsTab::League => "League of Legends - Settings",
        SettingsTab::Overlays | SettingsTab::Overlay(_) => "League of Legends - Overlays",
        SettingsTab::Account => "Account - Settings",
    };
    let viewport = window.viewport_size();
    let width = SETTINGS_WIDTH
        .min(f32::from(viewport.width) - 40.)
        .max(760.);
    let height = (f32::from(viewport.height) - 2. * SETTINGS_MARGIN).max(480.);

    let nav_row =
        |id: &'static str, glyph: &'static str, label: &'static str, target: SettingsTab| {
            let selected = tab == target
                || matches!(
                    (tab, target),
                    (SettingsTab::Overlay(_), SettingsTab::Overlays)
                );
            let state = state.clone();
            div()
                .id(id)
                .h(px(32.))
                .flex()
                .items_center()
                .gap(px(12.))
                .px(px(10.))
                .rounded(theme::RADIUS_SMALL)
                .cursor_pointer()
                .when(selected, |r| r.bg(theme::MENU_HOVER))
                .when(!selected, |r| r.hover(|r| r.bg(theme::SHADE6)))
                .on_click(move |_, _, cx| {
                    state.update(cx, |s, cx| s.set_modal(Some(Modal::Settings(target)), cx))
                })
                .child(icon(
                    glyph,
                    px(18.),
                    if selected {
                        theme::TEXT
                    } else {
                        theme::alpha(theme::SHADE1, 0.85)
                    },
                ))
                .child(
                    div()
                        .text_size(theme::TAB)
                        .font_weight(if selected {
                            theme::SEMIBOLD
                        } else {
                            theme::MEDIUM
                        })
                        .text_color(if selected { theme::TEXT } else { theme::SHADE2 })
                        .child(label),
                )
        };

    let account_state = state.clone();
    let account_selected = tab == SettingsTab::Account;
    let sidebar = div()
        .w(px(287.))
        .h_full()
        .flex_none()
        .flex()
        .flex_col()
        .p(px(16.))
        // The reference keeps a scrollbar gutter at the right.
        .pr(px(26.))
        .bg(theme::SHADE8)
        .rounded_l(theme::RADIUS_CARD - px(1.))
        .border_r_1()
        .border_color(theme::SHADE6)
        .child(
            div()
                .id("settings-account")
                .flex()
                .items_center()
                .gap(px(10.))
                .p(px(8.))
                .mb(px(14.))
                .rounded(px(8.))
                .cursor_pointer()
                .when(account_selected, |r| r.bg(theme::SHADE6))
                .hover(|r| r.bg(theme::SHADE6))
                .on_click(move |_, _, cx| {
                    account_state.update(cx, |s, cx| {
                        s.set_modal(Some(Modal::Settings(SettingsTab::Account)), cx)
                    })
                })
                .child(avatar(icon_path, &name, px(46.)))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .text_size(theme::HEADING)
                                .font_weight(theme::BOLD)
                                .child(SharedString::from(name.clone())),
                        )
                        .child(
                            div()
                                .text_size(theme::META)
                                .text_color(theme::SHADE2)
                                .child("View Details"),
                        ),
                ),
        )
        .child(nav_row(
            "settings-nav-app",
            icons::LOGO,
            "App Settings",
            SettingsTab::App,
        ))
        .child(
            div()
                .pt(px(13.))
                .pb(px(2.))
                .px(px(10.))
                .text_size(theme::CAPTION)
                .font_weight(theme::SEMIBOLD)
                .text_color(theme::ACCENT)
                .child("LEAGUE OF LEGENDS"),
        )
        .child(nav_row(
            "settings-nav-league",
            crate::components::league_icon(),
            "Settings",
            SettingsTab::League,
        ))
        .child(nav_row(
            "settings-nav-overlays",
            icons::LAYERS,
            "Overlays",
            SettingsTab::Overlays,
        ));

    let header = div()
        .flex()
        .flex_none()
        .items_center()
        .h(px(56.))
        .pl(px(33.))
        .pr(px(18.))
        .border_b_1()
        .border_color(theme::SHADE7)
        .child(
            div()
                .flex_1()
                .text_size(theme::TAB)
                .font_weight(theme::MEDIUM)
                .text_color(theme::SHADE1)
                .child(title),
        )
        .child(close_button(state));

    div()
        .id("settings-dialog")
        .w(px(width))
        .h(px(height))
        .flex()
        .rounded(theme::RADIUS_CARD)
        .bg(theme::SHADE9)
        .border_1()
        .border_color(theme::SHADE6)
        .overflow_hidden()
        .child(sidebar)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .h_full()
                .flex()
                .flex_col()
                .child(header)
                .child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .child(crate::components::scroll_container(
                            "settings-scroll",
                            div()
                                .p(px(33.))
                                // Demo only: RIFTLIGHT_DEMO_SCROLL shows the
                                // dialog scrolled down.
                                .mt(crate::demo::profile::scroll_margin())
                                .child(pages.settings()),
                        )),
                ),
        )
        .into_any_element()
}

// ---------------------------------------------------------------- search

fn search_dialog(
    state: &Entity<AppState>,
    search: &Entity<TextInput>,
    cx: &mut Context<AppView>,
) -> AnyElement {
    let query = search.read(cx).text().trim().to_owned();
    let s = state.read(cx);
    let typed = query.chars().count();

    let input_row = div()
        .flex()
        .items_center()
        .gap(px(12.))
        .h(px(56.))
        .pl(px(20.))
        .pr(px(40.))
        .bg(theme::MENU_SURFACE)
        .border_b_1()
        .border_color(theme::SHADE6)
        .child(icon(
            icons::SEARCH,
            px(27.),
            theme::alpha(theme::SHADE2, 0.6),
        ))
        .child(
            div()
                .flex_1()
                .text_size(theme::HEADING)
                .child(search.clone()),
        )
        .child(
            div()
                .text_size(theme::LABEL)
                .font_weight(theme::BOLD)
                .text_color(theme::TEXT)
                .child(format!(
                    "{} / {PROFILE_MIN_CHARS}",
                    typed.min(PROFILE_MIN_CHARS)
                )),
        );

    let game_row = div().flex().ml(px(-3.5)).child(
        div()
            .size(px(31.))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(8.))
            .border_2()
            .border_color(theme::alpha(theme::ACCENT, 0.4))
            .child(
                div()
                    .size(px(24.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(5.))
                    .bg(theme::ACCENT)
                    .child(icon(
                        crate::components::league_icon(),
                        px(18.),
                        theme::SHADE10,
                    )),
            ),
    );

    let mut body = div()
        .flex()
        .flex_col()
        .gap(px(12.))
        .px(px(24.))
        .pt(px(11.5))
        .pb(px(16.))
        .child(game_row);

    // Profiles.
    if typed < PROFILE_MIN_CHARS {
        body = body.child(label("PROFILES: 3 CHARACTERS REQUIRED"));
    } else {
        body = body.child(label("PROFILES"));
        if query.contains('#') {
            let riot_id = query.clone();
            let state = state.clone();
            body = body.child(
                result_row(("search-profile", 0usize))
                    .on_click(move |_, _, cx| {
                        let riot_id = riot_id.clone();
                        state.update(cx, |s, cx| {
                            s.set_modal(None, cx);
                            s.lookup_summoner(&riot_id, cx);
                            s.open_profile(true, ProfileTab::Overview, cx);
                        })
                    })
                    .child(
                        div()
                            .size(px(28.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded_full()
                            .bg(theme::SHADE6)
                            .child(icon(icons::USER, px(16.), theme::SHADE1)),
                    )
                    .child(
                        div()
                            .text_size(theme::LABEL)
                            .font_weight(theme::SEMIBOLD)
                            .child(SharedString::from(query.clone())),
                    )
                    .child(
                        div()
                            .text_size(theme::META)
                            .text_color(theme::SHADE2)
                            .child(SharedString::from(format!(
                                "Look up on {}",
                                region_label(s.settings.platform)
                            ))),
                    ),
            );
        } else {
            body = body.child(
                div()
                    .text_size(theme::META)
                    .text_color(theme::SHADE3)
                    .child("Type Name#TAG to look up a player"),
            );
        }
    }

    // Champions: matches while typing, else previous searches.
    let (title, champions, removable) = if query.is_empty() {
        let recent: Vec<(i64, String)> = s
            .recent_champions
            .iter()
            .map(|&id| (id, s.champion_name(id).unwrap_or("Champion").to_owned()))
            .collect();
        ("PREVIOUS SEARCHES", recent, true)
    } else {
        ("CHAMPIONS", champion_matches(s, &query), false)
    };
    if !champions.is_empty() {
        body = body.child(div().mt(px(5.)).mb(px(-9.)).child(label(title)));
    }
    let mut rows = div().flex().flex_col();
    for (i, (id, name)) in champions.into_iter().enumerate() {
        rows = rows.child(champion_result(i, id, name, removable, state, cx));
    }
    body = body.child(rows);

    div()
        .id("search-dialog")
        .w(px(680.))
        .flex()
        .flex_col()
        .rounded(px(12.))
        .overflow_hidden()
        .bg(theme::SHADE9)
        .border_1()
        .border_color(theme::SHADE6)
        .child(input_row)
        .child(body)
        .into_any_element()
}

fn label(text: &'static str) -> impl IntoElement {
    micro_text(text)
        .text_size(theme::CAPTION)
        .text_color(theme::SHADE2)
}

fn result_row(id: impl Into<gpui::ElementId>) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .h(px(40.))
        .flex()
        .items_center()
        .gap(px(8.))
        .px(px(4.))
        .ml(px(-8.))
        .mr(px(-4.))
        .rounded(px(5.))
        .cursor_pointer()
        .hover(|r| r.bg(theme::SHADE6))
}

/// A champion row with quick links to its tabs.
fn champion_result(
    index: usize,
    champion_id: i64,
    name: String,
    removable: bool,
    state: &Entity<AppState>,
    cx: &mut Context<AppView>,
) -> AnyElement {
    let s = state.read(cx);
    let portrait = div()
        .relative()
        .child(champion_icon(s.champion_image(champion_id), &name, px(32.)))
        .child(
            div()
                .absolute()
                .bottom(px(-3.))
                .right(px(-4.))
                .size(px(15.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(3.))
                .bg(theme::ACCENT)
                .child(icon(
                    crate::components::league_icon(),
                    px(12.),
                    theme::SHADE10,
                )),
        );
    let links: [(&str, ChampionTab); 5] = [
        ("Builds", ChampionTab::Build(GameMode::Ranked)),
        ("ARAM Mayhem", ChampionTab::Build(GameMode::AramMayhem)),
        ("Counters", ChampionTab::Counters),
        ("Synergies", ChampionTab::Synergies),
        ("Pro Builds", ChampionTab::ProBuilds),
    ];
    let open_state = state.clone();
    let mut row = result_row(("search-champion", index))
        .on_click(move |_, _, cx| {
            open_state.update(cx, |s, cx| {
                s.set_modal(None, cx);
                s.open_champion(champion_id, None, cx);
            })
        })
        .child(portrait)
        .child(
            div()
                .flex_1()
                .text_size(theme::LABEL)
                .font_weight(theme::SEMIBOLD)
                .child(SharedString::from(name)),
        );
    let mut chips = div().flex().gap(px(4.));
    for (i, (text, tab)) in links.into_iter().enumerate() {
        let state = state.clone();
        chips = chips.child(
            div()
                .id(("search-champion-link", index * 8 + i))
                .h(px(20.))
                .px(px(4.5))
                .flex()
                .items_center()
                .rounded(px(5.))
                .bg(theme::SHADE5)
                .text_size(theme::META)
                .font_weight(theme::SEMIBOLD)
                .text_color(theme::SHADE2)
                .hover(|c| c.bg(theme::SHADE4).text_color(theme::TEXT))
                .on_click(move |_, _, cx| {
                    cx.stop_propagation();
                    state.update(cx, |s, cx| {
                        s.set_modal(None, cx);
                        s.open_champion_on(champion_id, None, tab, cx);
                    })
                })
                .child(text),
        );
    }
    row = row.child(chips);
    if removable {
        let state = state.clone();
        row = row.child(
            div()
                .id(("search-champion-remove", index))
                .ml(px(-5.))
                .size(px(18.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(3.))
                .hover(|c| c.bg(theme::SHADE5))
                .on_click(move |_, _, cx| {
                    cx.stop_propagation();
                    state.update(cx, |s, cx| s.forget_champion(champion_id, cx))
                })
                .child(icon(
                    icons::CLOSE,
                    px(12.),
                    theme::alpha(theme::SHADE2, 0.6),
                )),
        );
    }
    row.into_any_element()
}
