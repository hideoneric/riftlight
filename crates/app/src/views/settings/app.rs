//! App tab: the games card, language, Riot API, the match crawler and
//! About.

use gpui::{
    AnyElement, Context, Div, IntoElement, ObjectFit, SharedString, div, prelude::*, px, relative,
};
use rl_engine::riot_api::Platform;
use rl_engine::stats::{CrawlProgress, CrawlState};
use rl_engine::{Command, Settings};

use super::{SettingsPage, group, note, row, row_text, section_title, soft_button, titled_group};
use crate::assets::icons;
use crate::components::{ButtonStyle, button, icon};
use crate::format::platform_name;
use crate::sized_image::sized_img;
use crate::state::AppState;
use crate::theme;
use crate::views::{Modal, Page, language};

/// Riot's legal notice for third-party tools (docs/ARCHITECTURE.md).
const LEGAL_NOTICE: &str = "Riftlight is not endorsed by Riot Games and does not reflect the \
    views or opinions of Riot Games or anyone officially involved in producing or managing \
    Riot Games properties. Riot Games and League of Legends are trademarks or registered \
    trademarks of Riot Games, Inc.";

/// Where Riftlight gets its data, as (source, detail) lines for About.
const DATA_SOURCES: [(&str, &str); 6] = [
    (
        "League Client API",
        "Local client on this computer: profile, ranked, match history, champ select, imports.",
    ),
    (
        "Live Client Data API",
        "Local game on port 2999: scoreboard, events, objective timers.",
    ),
    (
        "Data Dragon",
        "ddragon.leagueoflegends.com: champions, items, runes, spells, images.",
    ),
    (
        "Riot Games API",
        "api.riotgames.com with your key: summoner search, match crawler.",
    ),
    (
        "Blitz.gg",
        "blitz.gg's public website API: champion builds and tier lists, cached for 2 hours.",
    ),
    (
        "GitHub",
        "api.github.com, once at start: the newest Riftlight release.",
    ),
];

impl SettingsPage {
    pub(super) fn app_tab(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let (settings, crawler) = {
            let state = self.state.read(cx);
            (state.settings.clone(), state.crawler.clone())
        };
        vec![
            games_card(self.state.read(cx)).into_any_element(),
            self.general(&settings).into_any_element(),
            self.riot_api(&settings, crawler.as_ref(), cx)
                .into_any_element(),
            self.about(&settings).into_any_element(),
        ]
    }

    fn general(&self, settings: &Settings) -> Div {
        let state = self.state.clone();
        let language = soft_button("settings-language", language::locale_name(&settings.locale))
            .on_click(move |_, _, cx| {
                state.update(cx, |s, cx| s.set_modal(Some(Modal::Language), cx))
            })
            .child(icon(icons::CARET_DOWN, px(16.), theme::TEXT));
        let overlay = self.toggle_row(
            "settings-overlay",
            "Enable overlays",
            "Open the overlay window while you are in a game. Pick the overlays it shows under \
             League of Legends, Overlays.",
            settings.overlay.enabled,
            |s, on| s.overlay.enabled = on,
        );
        group(vec![
            row(
                "Language",
                "Language of champion, item, rune and spell names. Riftlight downloads the \
                 game data again in the new language.",
                language,
            ),
            overlay,
        ])
    }

    fn riot_api(
        &self,
        settings: &Settings,
        crawler: Option<&CrawlProgress>,
        cx: &mut Context<Self>,
    ) -> Div {
        let platform_index = Platform::ALL.iter().position(|p| *p == settings.platform);
        let platforms = Platform::ALL
            .iter()
            .map(|p| SharedString::from(platform_name(*p)))
            .collect();
        let region = row(
            "Region",
            "Riot server for summoner search and the match crawler.",
            self.dropdown(
                super::Menu::Platform,
                240.,
                platform_name(settings.platform).into(),
                platforms,
                platform_index,
                |s, i| {
                    if let Some(p) = Platform::ALL.get(i) {
                        s.platform = *p;
                    }
                },
                cx,
            ),
        );

        let (status, color) = if Settings::api_key_from_env() {
            (
                "The RIOT_API_KEY environment variable is set and is used instead of the key \
                 saved here.",
                theme::YELLOW,
            )
        } else if settings.riot_api_key.is_some() && settings.api_key_in_keychain {
            ("Key saved in the system keychain.", theme::ONLINE)
        } else if settings.riot_api_key.is_some() {
            (
                "Key saved in the settings file. The system keychain was not available.",
                theme::YELLOW,
            )
        } else {
            (
                "No key saved. Summoner search and the match crawler need one.",
                theme::SHADE3,
            )
        };
        let key = div()
            .flex()
            .flex_col()
            .child(row(
                "Riot API key",
                "Get one at developer.riotgames.com. Development keys expire after 24 hours. \
                 Saves on Enter.",
                div()
                    .flex()
                    .items_center()
                    .gap(theme::SPACE_2)
                    .child(div().w(px(260.)).child(self.key_input.clone()))
                    .child(
                        soft_button(
                            "settings-key-visibility",
                            if self.key_visible { "Hide" } else { "Show" },
                        )
                        .on_click(cx.listener(|page, _, _, cx| {
                            page.key_visible = !page.key_visible;
                            let masked = !page.key_visible;
                            page.key_input
                                .update(cx, |input, cx| input.set_masked(masked, cx));
                            cx.notify();
                        })),
                    ),
            ))
            .child(note(status, color));

        let has_key = settings.api_key().is_some();
        let crawl = self.toggle_row(
            "settings-crawler-enabled",
            "Crawl ranked matches",
            "Download ranked solo games from your region's top players to build local \
             statistics. Starts on launch when a key is set.",
            settings.crawler_enabled,
            |s, on| s.crawler_enabled = on,
        );
        titled_group(
            "Riot API",
            vec![region, key, crawl, self.crawler_status(crawler, has_key)],
        )
    }

    fn about(&self, settings: &Settings) -> Div {
        let state = self.state.clone();
        let changelog = soft_button("settings-changelog", "Changelog").on_click(move |_, _, cx| {
            state.update(cx, |s, cx| s.set_modal(Some(Modal::Changelog), cx))
        });
        let state = self.state.clone();
        let support = soft_button("settings-support", "Open Support").on_click(move |_, _, cx| {
            state.update(cx, |s, cx| {
                s.set_modal(None, cx);
                s.navigate(Page::Support, cx);
            })
        });
        let mut rows = vec![
            row(
                format!("Riftlight {}", env!("CARGO_PKG_VERSION")),
                "League of Legends companion app.",
                changelog,
            ),
            self.toggle_row(
                "settings-check-updates",
                "Check for updates",
                "Ask GitHub for a newer release when Riftlight starts. An Update button then \
                 appears at the top and installs it.",
                settings.check_for_updates,
                |s, on| s.check_for_updates = on,
            ),
            row(
                "Help and feedback",
                "Report a bug, suggest a feature or read how to get help.",
                support,
            ),
        ];
        if let Some(paths) = &self.paths {
            let dir = paths.config_dir.clone();
            rows.push(row(
                "Settings file",
                paths.settings_file().display().to_string(),
                soft_button("settings-open-config", "Open Folder")
                    .on_click(move |_, _, cx| cx.open_with_system(&dir)),
            ));
        }
        rows.push(
            div()
                .flex()
                .flex_col()
                .gap(px(10.))
                .px(px(20.))
                .py(px(16.))
                .child(
                    div()
                        .text_size(theme::TAB)
                        .font_weight(theme::SEMIBOLD)
                        .child("Data sources"),
                )
                .children(DATA_SOURCES.iter().map(|(name, detail)| {
                    div()
                        .flex()
                        .gap(px(12.))
                        .text_size(theme::LABEL)
                        .child(
                            div()
                                .w(px(150.))
                                .flex_none()
                                .text_color(theme::SHADE1)
                                .child(*name),
                        )
                        .child(div().flex_1().text_color(theme::SHADE2).child(*detail))
                })),
        );
        rows.push(
            div()
                .px(px(20.))
                .py(px(16.))
                .child(row_text("Legal", LEGAL_NOTICE)),
        );
        div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(section_title("About"))
            .child(group(rows))
    }

    /// Crawler state, progress bar and Start / Stop.
    fn crawler_status(&self, progress: Option<&CrawlProgress>, has_key: bool) -> Div {
        let running =
            progress.is_some_and(|p| matches!(p.state, CrawlState::Seeding | CrawlState::Crawling));
        let state = self.state.clone();
        let action = if running {
            soft_button("settings-crawler-stop", "Stop")
                .on_click(move |_, _, cx| state.read(cx).commands.send(Command::StopCrawler))
        } else if has_key {
            button("settings-crawler-start", "Start Now", ButtonStyle::Primary)
                .on_click(move |_, _, cx| state.read(cx).commands.send(Command::StartCrawler))
        } else {
            soft_button("settings-crawler-start", "Start Now")
                .opacity(0.5)
                .cursor_default()
        };

        let (headline, detail) = match progress {
            None => (
                "Not started".to_owned(),
                if has_key {
                    "No crawl has run since Riftlight started.".to_owned()
                } else {
                    "Add a Riot API key to crawl matches.".to_owned()
                },
            ),
            Some(p) => (crawl_state_label(p.state).to_owned(), crawl_counts(p)),
        };
        let fraction = progress.filter(|p| p.players_total > 0).map(|p| {
            ((p.players_done + p.players_skipped) as f32 / p.players_total as f32).clamp(0., 1.)
        });

        div()
            .flex()
            .flex_col()
            .gap(theme::SPACE_2)
            .child(row(headline, detail, action))
            .when_some(fraction, |d, fraction| {
                d.child(
                    div().px(px(20.)).pb(px(16.)).mt(px(-8.)).child(
                        div()
                            .w_full()
                            .h(px(4.))
                            .rounded(px(2.))
                            .bg(theme::SHADE6)
                            .child(
                                div()
                                    .h(px(4.))
                                    .w(relative(fraction))
                                    .rounded(px(2.))
                                    .bg(theme::BAR),
                            ),
                    ),
                )
            })
    }
}

/// Champion whose loading screen art fills the League of Legends tile.
const TILE_CHAMPION: i64 = 55;

/// The League of Legends tile of the games card and the game switcher:
/// loading screen art from Data Dragon under a dark fade and the game's
/// name. Without the art (no cache yet) it shows Riftlight's game icon.
pub(crate) fn league_tile(state: &AppState, width: f32, height: f32) -> Div {
    let art = state.champion_loading_image(TILE_CHAMPION);
    div()
        .relative()
        .flex_none()
        .w(px(width))
        .h(px(height))
        .flex()
        .flex_col()
        .items_center()
        .justify_end()
        .rounded(theme::RADIUS_SMALL)
        .overflow_hidden()
        .bg(gpui::linear_gradient(
            180.,
            gpui::linear_color_stop(theme::mix(theme::SHADE9, theme::ACCENT, 0.28), 0.),
            gpui::linear_color_stop(theme::SHADE10, 1.),
        ))
        .map(|d| match art {
            Some(path) => d.child(
                sized_img(path)
                    .absolute()
                    .top_0()
                    .left_0()
                    .w(px(width))
                    .h(px(height))
                    .rounded(theme::RADIUS_SMALL)
                    .object_fit(ObjectFit::Cover),
            ),
            None => d.child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .pb(px(height * 0.2))
                    .child(icon(
                        crate::components::league_icon(),
                        px(width * 0.4),
                        theme::ACCENT,
                    )),
            ),
        })
        .child(
            div()
                .absolute()
                .bottom_0()
                .left_0()
                .w_full()
                .h(px(height * 0.45))
                .rounded_b(theme::RADIUS_SMALL)
                .bg(gpui::linear_gradient(
                    180.,
                    gpui::linear_color_stop(theme::alpha(theme::SHADE10, 0.), 0.),
                    gpui::linear_color_stop(theme::alpha(theme::SHADE10, 0.9), 1.),
                )),
        )
        .child(
            div()
                .relative()
                .pb(px(height * 0.07))
                .text_size(px((width * 0.13).round()))
                .line_height(px((width * 0.14).round()))
                .font_weight(theme::BOLD)
                .text_color(theme::ACCENT)
                .text_center()
                .child("LEAGUE OF")
                .child(div().child("LEGENDS")),
        )
}

/// "Riftlight supports ..." card with the one League of Legends tile.
fn games_card(state: &AppState) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(15.))
        .px(px(18.))
        .py(px(14.))
        .rounded(theme::RADIUS_CARD)
        .border_1()
        .border_color(theme::CARD_BORDER)
        .bg(theme::SHADE8)
        .child(
            div()
                .text_size(theme::LABEL)
                .font_weight(theme::MEDIUM)
                .text_color(theme::SHADE1)
                .child("Riftlight supports League of Legends. It starts working when the League client opens."),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(9.))
                .child(league_tile(state, 96., 126.))
                .child(
                    div()
                        .text_size(theme::META)
                        .font_weight(theme::SEMIBOLD)
                        .text_color(theme::ONLINE)
                        .child("Enabled"),
                ),
        )
}

fn crawl_state_label(state: CrawlState) -> &'static str {
    match state {
        CrawlState::Idle => "Not started",
        CrawlState::Seeding => "Finding top players",
        CrawlState::Crawling => "Crawling matches",
        CrawlState::Finished => "Finished",
        CrawlState::Cancelled => "Stopped",
        CrawlState::Failed => "Failed",
    }
}

/// "12 of 300 players, 450 matches stored, 30 skipped, 2 errors".
fn crawl_counts(p: &CrawlProgress) -> String {
    let mut text = format!(
        "{} of {} players, {} matches stored, {} skipped",
        p.players_done + p.players_skipped,
        p.players_total,
        p.matches_ingested,
        p.matches_skipped
    );
    if p.errors > 0 {
        let plural = if p.errors == 1 { "error" } else { "errors" };
        text.push_str(&format!(", {} {plural}", p.errors));
    }
    text
}
