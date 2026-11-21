//! Settings.
//!
//! Layout (docs/UI_REFERENCE.md, "Settings"): a 220px section list on the
//! left and, next to it, the cards of the selected section (max 720px
//! wide). Each card has 56px rows: label over description on the left,
//! control on the right.
//!
//! Sections and the [`Settings`] fields they edit:
//! - Client automation: `auto_accept`, `accept_delay_ms` (0 to
//!   [`MAX_ACCEPT_DELAY_MS`]), `auto_import_runes`, `auto_import_items`,
//!   `auto_import_spells`, `flash_key`, `rune_page_prefix`,
//!   `replace_selected_page_when_full`.
//! - Data: `platform`, `riot_api_key` (masked, with Show / Hide),
//!   `crawler_enabled` with Start / Stop and `state.crawler` progress,
//!   `locale`.
//! - Overlay: `overlay.enabled`, `overlay.objective_timers`,
//!   `overlay.camp_timers`.
//! - About: version, data sources, the Riot Games legal notice.
//!
//! Toggles, dropdowns and the stepper call `AppState::update_settings` at
//! once. The two text inputs save on Enter or when they lose focus. While
//! an input holds unsaved text it keeps it; otherwise it shows the saved
//! value whenever the engine confirms a change.
//!
//! The engine has no command to test an API key, so there is no "Test"
//! button. A bad key shows up as an error from summoner search or the
//! crawler.

use std::f32::consts::FRAC_PI_2;

use gpui::{
    AnchoredPositionMode, AnyElement, Context, Div, Entity, Focusable, IntoElement, MouseButton,
    Render, SharedString, Stateful, Subscription, Transformation, Window, anchored, deferred, div,
    point, prelude::*, px, radians, relative,
};
use rl_engine::riot_api::Platform;
use rl_engine::settings::{DEFAULT_PAGE_PREFIX, MAX_ACCEPT_DELAY_MS};
use rl_engine::stats::{CrawlProgress, CrawlState};
use rl_engine::{Command, FlashKey, Paths, Settings};

use crate::assets::icons;
use crate::components::{ButtonStyle, TextInput, TextInputEvent, button, card, icon, toggle};
use crate::state::AppState;
use crate::theme;

/// Step of the accept delay stepper, in milliseconds.
const DELAY_STEP_MS: u64 = 500;

/// Data Dragon locales, from
/// `https://ddragon.leagueoflegends.com/cdn/languages.json`.
const LOCALES: [(&str, &str); 28] = [
    ("en_US", "English (United States)"),
    ("en_GB", "English (United Kingdom)"),
    ("en_AU", "English (Australia)"),
    ("en_PH", "English (Philippines)"),
    ("en_SG", "English (Singapore)"),
    ("ar_AE", "Arabic"),
    ("cs_CZ", "Czech"),
    ("de_DE", "German"),
    ("el_GR", "Greek"),
    ("es_ES", "Spanish (Spain)"),
    ("es_MX", "Spanish (Mexico)"),
    ("es_AR", "Spanish (Argentina)"),
    ("fr_FR", "French"),
    ("hu_HU", "Hungarian"),
    ("id_ID", "Indonesian"),
    ("it_IT", "Italian"),
    ("ja_JP", "Japanese"),
    ("ko_KR", "Korean"),
    ("pl_PL", "Polish"),
    ("pt_BR", "Portuguese (Brazil)"),
    ("ro_RO", "Romanian"),
    ("ru_RU", "Russian"),
    ("th_TH", "Thai"),
    ("tr_TR", "Turkish"),
    ("vi_VN", "Vietnamese"),
    ("zh_CN", "Chinese (China)"),
    ("zh_MY", "Chinese (Malaysia)"),
    ("zh_TW", "Chinese (Taiwan)"),
];

/// Riot's legal notice for third-party tools (docs/ARCHITECTURE.md).
const LEGAL_NOTICE: &str = "Riftlight is not endorsed by Riot Games and does not reflect the \
    views or opinions of Riot Games or anyone officially involved in producing or managing \
    Riot Games properties. Riot Games and League of Legends are trademarks or registered \
    trademarks of Riot Games, Inc.";

/// Where Riftlight gets its data, as (source, detail) lines for About.
const DATA_SOURCES: [(&str, &str); 4] = [
    (
        "League Client API",
        "Local client on this computer: profile, ranked, match history, champ select, imports",
    ),
    (
        "Live Client Data API",
        "Local game on port 2999: scoreboard, events, objective timers",
    ),
    (
        "Data Dragon",
        "ddragon.leagueoflegends.com: champions, items, runes, spells, images",
    ),
    (
        "Riot Games API",
        "api.riotgames.com with your key: summoner search, match crawler",
    ),
];

/// Sections of the left-hand list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Section {
    Automation,
    Data,
    Overlay,
    About,
}

impl Section {
    const ALL: [Section; 4] = [
        Section::Automation,
        Section::Data,
        Section::Overlay,
        Section::About,
    ];

    fn label(self) -> &'static str {
        match self {
            Section::Automation => "Client automation",
            Section::Data => "Data",
            Section::Overlay => "Overlay",
            Section::About => "About",
        }
    }
}

/// Which dropdown is open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Menu {
    Platform,
    Locale,
}

impl Menu {
    fn id(self) -> &'static str {
        match self {
            Menu::Platform => "settings-platform",
            Menu::Locale => "settings-locale",
        }
    }
}

/// The Settings page.
pub struct SettingsPage {
    state: Entity<AppState>,
    _observe: Subscription,
    section: Section,
    open_menu: Option<Menu>,
    prefix_input: Entity<TextInput>,
    key_input: Entity<TextInput>,
    /// The input holds text that differs from the saved value.
    prefix_dirty: bool,
    key_dirty: bool,
    key_visible: bool,
    /// `<config>/settings.toml`, for About. `None` when the system has no
    /// standard config directory.
    settings_file: Option<SharedString>,
    _inputs: Vec<Subscription>,
    /// Blur listeners need a window, so they are registered on first render.
    _blur: Vec<Subscription>,
}

impl SettingsPage {
    /// Creates the page. Called once by `Pages::new`.
    pub fn new(state: Entity<AppState>, cx: &mut Context<Self>) -> Self {
        let _observe = cx.observe(&state, |page, _, cx| {
            page.sync_inputs(cx);
            cx.notify();
        });
        let prefix_input = cx.new(|cx| TextInput::new(DEFAULT_PAGE_PREFIX, cx));
        let key_input = cx.new(|cx| {
            let mut input = TextInput::new("RGAPI-xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxx", cx);
            input.set_masked(true, cx);
            input
        });
        let _inputs = vec![
            cx.subscribe(&prefix_input, |page, input, event, cx| match event {
                TextInputEvent::Changed => {
                    page.prefix_dirty =
                        input.read(cx).text() != page.state.read(cx).settings.rune_page_prefix;
                }
                TextInputEvent::Submitted => page.commit_prefix(cx),
            }),
            cx.subscribe(&key_input, |page, input, event, cx| match event {
                TextInputEvent::Changed => {
                    page.key_dirty =
                        input.read(cx).text() != saved_key(&page.state.read(cx).settings);
                }
                TextInputEvent::Submitted => page.commit_key(cx),
            }),
        ];
        let settings_file = Paths::from_project_dirs()
            .map(|p| SharedString::from(p.settings_file().display().to_string()));
        let mut page = Self {
            state,
            _observe,
            section: Section::Automation,
            open_menu: None,
            prefix_input,
            key_input,
            prefix_dirty: false,
            key_dirty: false,
            key_visible: false,
            settings_file,
            _inputs,
            _blur: Vec::new(),
        };
        page.sync_inputs(cx);
        page
    }

    /// Shows the saved values in inputs that hold no unsaved text.
    fn sync_inputs(&mut self, cx: &mut Context<Self>) {
        let settings = &self.state.read(cx).settings;
        let prefix = settings.rune_page_prefix.clone();
        let key = saved_key(settings);
        if !self.prefix_dirty && self.prefix_input.read(cx).text() != prefix {
            self.prefix_input
                .update(cx, |input, cx| input.set_text(prefix, cx));
        }
        if !self.key_dirty && self.key_input.read(cx).text() != key {
            self.key_input
                .update(cx, |input, cx| input.set_text(key, cx));
        }
    }

    /// Saves the rune page prefix. A blank prefix becomes the default,
    /// because a blank one would match every page.
    fn commit_prefix(&mut self, cx: &mut Context<Self>) {
        let text = self.prefix_input.read(cx).text().trim().to_owned();
        let prefix = if text.is_empty() {
            DEFAULT_PAGE_PREFIX.to_owned()
        } else {
            text
        };
        self.prefix_dirty = false;
        self.state.update(cx, |state, cx| {
            state.update_settings(|s| s.rune_page_prefix = prefix, cx)
        });
        self.sync_inputs(cx);
    }

    /// Saves the API key. A blank input removes the key.
    fn commit_key(&mut self, cx: &mut Context<Self>) {
        let text = self.key_input.read(cx).text().trim().to_owned();
        let key = (!text.is_empty()).then_some(rl_engine::settings::ApiKey(text));
        self.key_dirty = false;
        self.state.update(cx, |state, cx| {
            state.update_settings(|s| s.riot_api_key = key, cx)
        });
        self.sync_inputs(cx);
    }

    fn register_blur(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self._blur.is_empty() {
            return;
        }
        let prefix = self.prefix_input.read(cx).focus_handle(cx);
        let key = self.key_input.read(cx).focus_handle(cx);
        self._blur = vec![
            cx.on_blur(&prefix, window, |page, _, cx| {
                if page.prefix_dirty {
                    page.commit_prefix(cx);
                }
            }),
            cx.on_blur(&key, window, |page, _, cx| {
                if page.key_dirty {
                    page.commit_key(cx);
                }
            }),
        ];
    }

    /// A switch bound to one boolean setting.
    fn setting_toggle(
        &self,
        id: &'static str,
        on: bool,
        apply: fn(&mut Settings, bool),
    ) -> Stateful<Div> {
        let state = self.state.clone();
        toggle(id, on, move |on, _, cx| {
            state.update(cx, |state, cx| state.update_settings(|s| apply(s, on), cx))
        })
    }

    // ------------------------------------------------------------ sections

    fn section_list(&self, cx: &mut Context<Self>) -> Div {
        div()
            .w(px(220.))
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(2.))
            .children(Section::ALL.into_iter().enumerate().map(|(i, section)| {
                let selected = section == self.section;
                div()
                    .id(("settings-section", i))
                    .flex()
                    .items_center()
                    .h(px(40.))
                    .px(theme::SPACE_3)
                    .rounded(theme::RADIUS_SMALL)
                    .text_size(theme::BODY)
                    .cursor_pointer()
                    .map(|d| {
                        if selected {
                            d.bg(theme::RAISED)
                                .text_color(theme::TEXT)
                                .font_weight(theme::SEMIBOLD)
                        } else {
                            d.text_color(theme::TEXT_LABEL)
                                .hover(|s| s.bg(theme::HOVER).text_color(theme::TEXT))
                        }
                    })
                    .on_click(cx.listener(move |page, _, _, cx| {
                        page.section = section;
                        page.open_menu = None;
                        cx.notify();
                    }))
                    .child(section.label())
            }))
    }

    fn automation(&self, settings: &Settings) -> Vec<AnyElement> {
        let accept = group(
            "Ready check",
            vec![
                row(
                    "Auto-accept",
                    "Accept the ready check when a match is found.",
                    self.setting_toggle("settings-auto-accept", settings.auto_accept, |s, on| {
                        s.auto_accept = on
                    }),
                ),
                row(
                    "Accept delay",
                    "Wait this long before accepting, so you can still decline.",
                    self.delay_stepper(settings.accept_delay_ms),
                )
                .when(!settings.auto_accept, |d| d.opacity(0.5)),
            ],
        );
        let import = group(
            "Champion select import",
            vec![
                row(
                    "Import runes",
                    "Create a rune page when you lock in a champion.",
                    self.setting_toggle(
                        "settings-import-runes",
                        settings.auto_import_runes,
                        |s, on| s.auto_import_runes = on,
                    ),
                ),
                row(
                    "Import item set",
                    "Write the build's item set for the champion.",
                    self.setting_toggle(
                        "settings-import-items",
                        settings.auto_import_items,
                        |s, on| s.auto_import_items = on,
                    ),
                ),
                row(
                    "Set summoner spells",
                    "Pick the build's summoner spells.",
                    self.setting_toggle(
                        "settings-import-spells",
                        settings.auto_import_spells,
                        |s, on| s.auto_import_spells = on,
                    ),
                ),
                row(
                    "Flash key",
                    "Which key Flash goes on when the build includes it.",
                    self.flash_selector(settings.flash_key),
                ),
                row(
                    "Rune page name",
                    "Prefix of the rune pages and item sets Riftlight creates. Pages with \
                     this prefix are replaced. Saves on Enter.",
                    div().w(px(220.)).child(self.prefix_input.clone()),
                ),
                row(
                    "Replace a page when full",
                    "With no free rune page slot, overwrite the selected page. When off, \
                     runes are skipped.",
                    self.setting_toggle(
                        "settings-replace-page",
                        settings.replace_selected_page_when_full,
                        |s, on| s.replace_selected_page_when_full = on,
                    ),
                ),
            ],
        );
        vec![accept.into_any_element(), import.into_any_element()]
    }

    fn data(
        &self,
        settings: &Settings,
        crawler: Option<&CrawlProgress>,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let platform_index = Platform::ALL
            .iter()
            .position(|p| *p == settings.platform)
            .unwrap_or(0);
        let platforms = Platform::ALL
            .iter()
            .map(|p| (SharedString::from(platform_name(*p)), p.as_str().into()))
            .collect();
        let locales = LOCALES
            .iter()
            .map(|(code, name)| (SharedString::from(*name), SharedString::from(*code)))
            .collect();
        let locale_index = LOCALES.iter().position(|(c, _)| *c == settings.locale);
        let locale_label = match locale_index {
            Some(i) => LOCALES[i].1.to_owned(),
            None => settings.locale.clone(),
        };

        let key_status = if Settings::api_key_from_env() {
            note(
                "The RIOT_API_KEY environment variable is set and is used instead of \
                 the key saved here.",
                theme::YELLOW,
            )
        } else if settings.riot_api_key.is_some() {
            note("Key saved.", theme::WIN)
        } else {
            note(
                "No key saved. Summoner search and the match crawler need one.",
                theme::TEXT_HINT,
            )
        };

        let api = group(
            "Riot API",
            vec![
                row(
                    "Region",
                    "Riot server for summoner search and the match crawler.",
                    self.dropdown(
                        Menu::Platform,
                        platform_name(settings.platform).into(),
                        platforms,
                        Some(platform_index),
                        |s, i| {
                            if let Some(p) = Platform::ALL.get(i) {
                                s.platform = *p;
                            }
                        },
                        cx,
                    ),
                ),
                div()
                    .flex()
                    .flex_col()
                    .pb(theme::SPACE_3)
                    .child(row(
                        "API key",
                        "Get one at developer.riotgames.com. Development keys expire after \
                         24 hours. Saves on Enter.",
                        div()
                            .flex()
                            .items_center()
                            .gap(theme::SPACE_2)
                            .child(div().w(px(260.)).child(self.key_input.clone()))
                            .child(
                                button(
                                    "settings-key-visibility",
                                    if self.key_visible { "Hide" } else { "Show" },
                                    ButtonStyle::Ghost,
                                )
                                .on_click(cx.listener(
                                    |page, _, _, cx| {
                                        page.key_visible = !page.key_visible;
                                        let masked = !page.key_visible;
                                        page.key_input
                                            .update(cx, |input, cx| input.set_masked(masked, cx));
                                        cx.notify();
                                    },
                                )),
                            ),
                    ))
                    .child(key_status),
            ],
        );

        let has_key = settings.api_key().is_some();
        let crawler = group(
            "Match crawler",
            vec![
                row(
                    "Crawl ranked matches",
                    "Download ranked solo games from your region's top players to build \
                     local statistics. Starts on launch when a key is set.",
                    self.setting_toggle(
                        "settings-crawler-enabled",
                        settings.crawler_enabled,
                        |s, on| s.crawler_enabled = on,
                    ),
                ),
                self.crawler_status(crawler, has_key),
            ],
        );

        let game_data = group(
            "Game data",
            vec![row(
                "Language",
                "Language of champion, item and rune names from Data Dragon.",
                self.dropdown(
                    Menu::Locale,
                    locale_label.into(),
                    locales,
                    locale_index,
                    |s, i| {
                        if let Some((code, _)) = LOCALES.get(i) {
                            s.locale = (*code).to_owned();
                        }
                    },
                    cx,
                ),
            )],
        );

        vec![
            api.into_any_element(),
            crawler.into_any_element(),
            game_data.into_any_element(),
        ]
    }

    fn overlay(&self, settings: &Settings) -> Vec<AnyElement> {
        let enabled = settings.overlay.enabled;
        let overlay = group(
            "Overlay",
            vec![
                row(
                    "Show overlay",
                    "Open a small timer window while you are in a game.",
                    self.setting_toggle("settings-overlay", enabled, |s, on| {
                        s.overlay.enabled = on
                    }),
                ),
                row(
                    "Objective timers",
                    "Dragon, Baron, Herald and other objective respawns.",
                    self.setting_toggle(
                        "settings-overlay-objectives",
                        settings.overlay.objective_timers,
                        |s, on| s.overlay.objective_timers = on,
                    ),
                )
                .when(!enabled, |d| d.opacity(0.5)),
                row(
                    "Camp timers",
                    "Jungle camp timers you start by hand.",
                    self.setting_toggle(
                        "settings-overlay-camps",
                        settings.overlay.camp_timers,
                        |s, on| s.overlay.camp_timers = on,
                    ),
                )
                .when(!enabled, |d| d.opacity(0.5)),
            ],
        );
        vec![overlay.into_any_element()]
    }

    fn about(&self) -> Vec<AnyElement> {
        let mut app_rows = vec![row(
            "Riftlight",
            "League of Legends companion",
            value_text(format!("Version {}", env!("CARGO_PKG_VERSION"))),
        )];
        if let Some(path) = &self.settings_file {
            app_rows.push(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .py(theme::SPACE_3)
                    .child(div().text_size(theme::BODY).child("Settings file"))
                    .child(
                        div()
                            .text_size(theme::META)
                            .text_color(theme::TEXT_SECONDARY)
                            .child(path.clone()),
                    ),
            );
        }
        let app = group("Riftlight", app_rows);

        let sources = group(
            "Data sources",
            DATA_SOURCES
                .iter()
                .map(|(name, detail)| {
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .py(theme::SPACE_3)
                        .child(div().text_size(theme::BODY).child(*name))
                        .child(
                            div()
                                .text_size(theme::META)
                                .text_color(theme::TEXT_SECONDARY)
                                .child(*detail),
                        )
                })
                .collect(),
        );

        let legal = group(
            "Legal",
            vec![
                div()
                    .py(theme::SPACE_3)
                    .text_size(theme::META)
                    .text_color(theme::TEXT_SECONDARY)
                    .child(LEGAL_NOTICE),
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .py(theme::SPACE_3)
                    .text_size(theme::META)
                    .text_color(theme::TEXT_LABEL)
                    .child("Riot Developer Portal: https://developer.riotgames.com")
                    .child("Data Dragon: https://ddragon.leagueoflegends.com"),
            ],
        );

        vec![
            app.into_any_element(),
            sources.into_any_element(),
            legal.into_any_element(),
        ]
    }

    // ------------------------------------------------------------ controls

    /// `- 2.0 s +` stepper for the accept delay.
    fn delay_stepper(&self, delay_ms: u64) -> Div {
        let delay_ms = delay_ms.min(MAX_ACCEPT_DELAY_MS);
        let step = |id: &'static str, label: &'static str, enabled: bool, target: u64| {
            let state = self.state.clone();
            div()
                .id(id)
                .size(theme::CONTROL_HEIGHT)
                .flex()
                .items_center()
                .justify_center()
                .rounded(theme::RADIUS_SMALL)
                .bg(theme::RAISED)
                .text_size(theme::SECTION)
                .font_weight(theme::SEMIBOLD)
                .child(label)
                .map(|d| {
                    if enabled {
                        d.text_color(theme::TEXT)
                            .cursor_pointer()
                            .hover(|s| s.bg(theme::HOVER))
                            .on_click(move |_, _, cx| {
                                state.update(cx, |state, cx| {
                                    state.update_settings(|s| s.accept_delay_ms = target, cx)
                                })
                            })
                    } else {
                        d.text_color(theme::TEXT_HINT)
                    }
                })
        };
        div()
            .flex()
            .items_center()
            .gap(theme::SPACE_2)
            .child(step(
                "settings-delay-down",
                "-",
                delay_ms > 0,
                delay_ms.saturating_sub(DELAY_STEP_MS),
            ))
            .child(
                div()
                    .w(px(56.))
                    .flex()
                    .justify_center()
                    .text_size(theme::BODY)
                    .text_color(theme::TEXT)
                    .child(format!("{:.1} s", delay_ms as f64 / 1000.0)),
            )
            .child(step(
                "settings-delay-up",
                "+",
                delay_ms < MAX_ACCEPT_DELAY_MS,
                (delay_ms + DELAY_STEP_MS).min(MAX_ACCEPT_DELAY_MS),
            ))
    }

    /// Two-segment D / F selector.
    fn flash_selector(&self, current: FlashKey) -> Div {
        let segment = |key: FlashKey, id: &'static str, label: &'static str| {
            let state = self.state.clone();
            let selected = key == current;
            div()
                .id(id)
                .w(px(44.))
                .h_full()
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(4.))
                .text_size(theme::BODY)
                .font_weight(theme::SEMIBOLD)
                .cursor_pointer()
                .map(|d| {
                    if selected {
                        d.bg(theme::HOVER).text_color(theme::TEXT)
                    } else {
                        d.text_color(theme::TEXT_LABEL)
                            .hover(|s| s.text_color(theme::TEXT))
                    }
                })
                .on_click(move |_, _, cx| {
                    state.update(cx, |state, cx| {
                        state.update_settings(|s| s.flash_key = key, cx)
                    })
                })
                .child(label)
        };
        div()
            .flex()
            .h(theme::CONTROL_HEIGHT)
            .p(px(3.))
            .gap(px(2.))
            .rounded(theme::RADIUS_SMALL)
            .bg(theme::RAISED)
            .child(segment(FlashKey::D, "settings-flash-d", "D"))
            .child(segment(FlashKey::F, "settings-flash-f", "F"))
    }

    /// A dropdown: a button with the current value that opens a scrolling
    /// list. `options` are (label, hint) pairs; picking one calls `pick`
    /// with its index.
    fn dropdown(
        &self,
        menu: Menu,
        current: SharedString,
        options: Vec<(SharedString, SharedString)>,
        selected: Option<usize>,
        pick: fn(&mut Settings, usize),
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let open = self.open_menu == Some(menu);
        let trigger = div()
            .id((menu.id(), 0usize))
            .flex()
            .items_center()
            .justify_between()
            .gap(theme::SPACE_2)
            .w_full()
            .h(theme::CONTROL_HEIGHT)
            .px(theme::SPACE_3)
            .rounded(theme::RADIUS_SMALL)
            .bg(theme::RAISED)
            .border_1()
            .border_color(if open { theme::PRIMARY } else { theme::BORDER })
            .text_size(theme::BODY)
            .text_color(theme::TEXT)
            .cursor_pointer()
            .hover(|s| s.bg(theme::HOVER))
            .on_click(cx.listener(move |page, _, _, cx| {
                page.open_menu = if page.open_menu == Some(menu) {
                    None
                } else {
                    Some(menu)
                };
                cx.notify();
            }))
            .child(div().overflow_hidden().child(current))
            .child(
                // The chevron points down while closed and up while open.
                icon(icons::CHEVRON_RIGHT, px(14.), theme::TEXT_LABEL).with_transformation(
                    Transformation::rotate(radians(if open { -FRAC_PI_2 } else { FRAC_PI_2 })),
                ),
            );

        let list = div()
            .id((menu.id(), 1usize))
            .w(px(240.))
            .max_h(px(300.))
            .overflow_y_scroll()
            .occlude()
            .p(theme::SPACE_1)
            .bg(theme::RAISED)
            .border_1()
            .border_color(theme::SHADE4)
            .rounded(theme::RADIUS_SMALL)
            .children(options.into_iter().enumerate().map(|(i, (label, hint))| {
                let is_selected = selected == Some(i);
                div()
                    .id(("settings-option", i + 1000 * menu as usize))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(theme::SPACE_2)
                    .h(px(32.))
                    .px(theme::SPACE_2)
                    .rounded(px(4.))
                    .text_size(theme::BODY)
                    .cursor_pointer()
                    .text_color(if is_selected {
                        theme::TEXT
                    } else {
                        theme::TEXT_SECONDARY
                    })
                    .when(is_selected, |d| d.bg(theme::HOVER))
                    .hover(|s| s.bg(theme::HOVER).text_color(theme::TEXT))
                    // Mouse down, not click: the outside-click handler closes
                    // the menu on the same mouse down.
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |page, _, _, cx| {
                            page.open_menu = None;
                            page.state
                                .update(cx, |state, cx| state.update_settings(|s| pick(s, i), cx));
                            cx.notify();
                        }),
                    )
                    .child(label)
                    .child(
                        div()
                            .text_size(theme::CAPTION)
                            .text_color(theme::TEXT_HINT)
                            .child(hint),
                    )
            }));

        div()
            .id(menu.id())
            .relative()
            .w(px(240.))
            .child(trigger)
            .when(open, |d| {
                d.on_mouse_down_out(cx.listener(move |page, _, _, cx| {
                    if page.open_menu == Some(menu) {
                        page.open_menu = None;
                        cx.notify();
                    }
                }))
                .child(deferred(
                    anchored()
                        .position_mode(AnchoredPositionMode::Local)
                        .position(point(px(0.), theme::CONTROL_HEIGHT + theme::SPACE_1))
                        .snap_to_window_with_margin(theme::SPACE_2)
                        .child(list),
                ))
            })
    }

    /// Crawler state, progress bar and Start / Stop.
    fn crawler_status(&self, progress: Option<&CrawlProgress>, has_key: bool) -> Div {
        let running =
            progress.is_some_and(|p| matches!(p.state, CrawlState::Seeding | CrawlState::Crawling));
        let state = self.state.clone();
        let action = if running {
            button("settings-crawler-stop", "Stop", ButtonStyle::Secondary)
                .on_click(move |_, _, cx| state.read(cx).commands.send(Command::StopCrawler))
        } else if has_key {
            button("settings-crawler-start", "Start now", ButtonStyle::Primary)
                .on_click(move |_, _, cx| state.read(cx).commands.send(Command::StartCrawler))
        } else {
            button(
                "settings-crawler-start",
                "Start now",
                ButtonStyle::Secondary,
            )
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
            .py(theme::SPACE_3)
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(theme::SPACE_4)
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .child(div().text_size(theme::BODY).child(headline))
                            .child(
                                div()
                                    .text_size(theme::META)
                                    .text_color(theme::TEXT_SECONDARY)
                                    .child(detail),
                            ),
                    )
                    .child(action),
            )
            .when_some(fraction, |d, fraction| {
                d.child(
                    div()
                        .h(px(6.))
                        .w_full()
                        .rounded(px(3.))
                        .bg(theme::RAISED)
                        .child(
                            div()
                                .h_full()
                                .w(relative(fraction))
                                .rounded(px(3.))
                                .bg(theme::BAR),
                        ),
                )
            })
    }
}

impl Render for SettingsPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.register_blur(window, cx);
        // Local copies for this frame only: the builders below need `cx`
        // mutably for their listeners.
        let (settings, crawler) = {
            let state = self.state.read(cx);
            (state.settings.clone(), state.crawler.clone())
        };
        let cards = match self.section {
            Section::Automation => self.automation(&settings),
            Section::Data => self.data(&settings, crawler.as_ref(), cx),
            Section::Overlay => self.overlay(&settings),
            Section::About => self.about(),
        };
        div().flex().flex_col().child(
            div()
                .flex()
                .items_start()
                .gap(theme::SPACE_6)
                .child(self.section_list(cx))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w_0()
                        .max_w(px(720.))
                        .gap(theme::SPACE_4)
                        .children(cards),
                ),
        )
    }
}

// ---------------------------------------------------------------- helpers

/// The API key saved in the file, or an empty string.
fn saved_key(settings: &Settings) -> String {
    settings
        .riot_api_key
        .as_ref()
        .map(|k| k.as_str().to_owned())
        .unwrap_or_default()
}

/// A card with a title and rows separated by 1px lines.
fn group(title: &'static str, rows: Vec<Div>) -> Div {
    card()
        .gap(px(0.))
        .pb(theme::SPACE_1)
        .child(
            div()
                .pb(theme::SPACE_2)
                .text_size(theme::SECTION)
                .font_weight(theme::SEMIBOLD)
                .text_color(theme::TEXT)
                .child(title),
        )
        .children(
            rows.into_iter()
                .map(|r| r.border_t_1().border_color(theme::BORDER)),
        )
}

/// A settings row: label over description on the left, control on the
/// right.
fn row(label: &'static str, description: &'static str, control: impl IntoElement) -> Div {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(theme::SPACE_4)
        .min_h(px(56.))
        .py(theme::SPACE_2)
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .gap(px(2.))
                .child(
                    div()
                        .text_size(theme::BODY)
                        .text_color(theme::TEXT)
                        .child(label),
                )
                .child(
                    div()
                        .text_size(theme::META)
                        .text_color(theme::TEXT_SECONDARY)
                        .child(description),
                ),
        )
        .child(div().flex_none().child(control))
}

/// A one-line status message under a row.
fn note(text: &'static str, color: gpui::Rgba) -> Div {
    div().text_size(theme::META).text_color(color).child(text)
}

/// Plain value text for the control side of a row.
fn value_text(text: String) -> Div {
    div()
        .text_size(theme::BODY)
        .text_color(theme::TEXT_SECONDARY)
        .child(text)
}

/// Readable name of a platform.
fn platform_name(platform: Platform) -> &'static str {
    match platform {
        Platform::Na1 => "North America",
        Platform::Euw1 => "Europe West",
        Platform::Eun1 => "Europe Nordic & East",
        Platform::Kr => "Korea",
        Platform::Jp1 => "Japan",
        Platform::Br1 => "Brazil",
        Platform::La1 => "Latin America North",
        Platform::La2 => "Latin America South",
        Platform::Oc1 => "Oceania",
        Platform::Tr1 => "Turkey",
        Platform::Ru => "Russia",
        Platform::Ph2 => "Philippines (now SG2)",
        Platform::Sg2 => "Southeast Asia",
        Platform::Th2 => "Thailand (now SG2)",
        Platform::Tw2 => "Taiwan, Hong Kong, Macao",
        Platform::Vn2 => "Vietnam",
        Platform::Me1 => "Middle East",
    }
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
