//! The first-run setup dialog (`Modal::Onboarding`).
//!
//! It opens over the home page at startup while
//! `Settings::onboarding_done` is false, which is the case on a new
//! install and never for a settings file from before the dialog existed.
//! The four steps follow a game: your account and region, champ select
//! imports, the in-game overlay, and player search (the Riot API key).
//!
//! Each step draws what its settings do above the rows that change them.
//! The drawings use an example build (Ahri mid) with Data Dragon art, and
//! they change as the switches do. Every control saves at once through
//! `AppState::update_settings`, like the settings dialog, so a step needs
//! no "save". "Finish setup", "Skip setup" and the close button set
//! `onboarding_done`; Escape and clicks on the backdrop leave the dialog
//! open, so it is not dismissed by accident.
//!
//! Layout (docs/UI_REFERENCE.md, "Setup dialog"): 660px wide, `shade9`,
//! the settings dialog's 56px header, a tab row with the accent bar, a
//! 248px drawing, then the step's title and settings group, and a footer
//! with Skip, Back and the primary button. The middle scrolls when the
//! window is short.

use std::path::PathBuf;

use gpui::{
    AnyElement, Context, Div, Entity, Focusable, IntoElement, ObjectFit, Render, SharedString,
    Subscription, Window, div, linear_color_stop, linear_gradient, prelude::*, px,
};
use rl_engine::riot_api::Platform;
use rl_engine::settings::{ApiKey, BuildSource, FlashKey};
use rl_engine::stats::Role;
use rl_engine::{NotificationLevel, Settings};

use crate::assets::icons;
use crate::components::{
    ButtonStyle, Objective, TextInput, TextInputEvent, avatar, button, champion_icon, icon,
    item_icon, objective_icon, rank_crest, role_icon, rune_icon, scroll_container, tabular,
};
use crate::format::platform_name;
use crate::sized_image::sized_img;
use crate::state::AppState;
use crate::theme;
use crate::views::settings::{group, pills, row, setting_toggle, toggle_row};

/// Dialog width and tallest height, and the gap kept above and below it.
const WIDTH: f32 = 660.;
const HEIGHT: f32 = 860.;
const MARGIN: f32 = 39.;
/// Height of the drawing at the top of each step.
const SCENE_H: f32 = 248.;

/// The example build the champ select drawing shows: Ahri mid.
const EXAMPLE_CHAMPION: i64 = 103;
/// Electrocute, Taste of Blood, Grisly Mementos, Ultimate Hunter.
const EXAMPLE_PRIMARY: [i64; 4] = [8112, 8139, 8140, 8106];
/// Manaflow Band, Transcendence.
const EXAMPLE_SECONDARY: [i64; 2] = [8226, 8210];
/// Doran's Ring, then Luden's Companion, Sorcerer's Shoes, Shadowflame.
const EXAMPLE_ITEMS: [i64; 4] = [1056, 6655, 3020, 4645];
/// Summoner spell keys of Flash and Ignite.
const FLASH: i64 = 4;
const IGNITE: i64 = 14;
/// Lux, the champion the search drawing finds.
const SEARCH_CHAMPION: i64 = 99;

/// Where to get a Riot API key.
const RIOT_DEVELOPER_URL: &str = "https://developer.riotgames.com";

/// Regions offered, in the settings dialog's order. The Philippines and
/// Thailand moved to SG2, so they are left out here.
const REGIONS: [Platform; 15] = [
    Platform::Na1,
    Platform::Euw1,
    Platform::Eun1,
    Platform::Kr,
    Platform::Jp1,
    Platform::Br1,
    Platform::La1,
    Platform::La2,
    Platform::Oc1,
    Platform::Tr1,
    Platform::Ru,
    Platform::Sg2,
    Platform::Tw2,
    Platform::Vn2,
    Platform::Me1,
];

/// A step of the dialog.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// The account from the League client, region.
    Account,
    /// Accept and import settings.
    ChampSelect,
    /// The in-game overlay.
    InGame,
    /// Riot API key and the match crawler.
    Search,
}

impl Step {
    const ALL: [Step; 4] = [Step::Account, Step::ChampSelect, Step::InGame, Step::Search];

    fn label(self) -> &'static str {
        match self {
            Step::Account => "Your account",
            Step::ChampSelect => "Champ select",
            Step::InGame => "In game",
            Step::Search => "Player search",
        }
    }

    fn index(self) -> usize {
        Self::ALL.iter().position(|s| *s == self).unwrap_or(0)
    }

    fn next(self) -> Option<Step> {
        Self::ALL.get(self.index() + 1).copied()
    }

    fn previous(self) -> Option<Step> {
        self.index().checked_sub(1).map(|i| Self::ALL[i])
    }

    /// Demo only: `RIFTLIGHT_DEMO_STATE=setup-<step>` opens that step.
    fn from_demo_state() -> Option<Step> {
        if !crate::demo::enabled() {
            return None;
        }
        let state = std::env::var("RIFTLIGHT_DEMO_STATE").ok()?;
        Some(match state.trim() {
            "setup-account" => Step::Account,
            "setup-champ-select" => Step::ChampSelect,
            "setup-in-game" => Step::InGame,
            "setup-search" => Step::Search,
            _ => return None,
        })
    }
}

/// The setup dialog's content.
pub struct OnboardingDialog {
    state: Entity<AppState>,
    step: Step,
    key_input: Entity<TextInput>,
    /// The key input holds text that is not saved yet.
    key_dirty: bool,
    _observe: Subscription,
    _subscriptions: Vec<Subscription>,
    /// Blur listener of the key input; it needs a window, so it is
    /// registered on first render.
    _blur: Option<Subscription>,
}

impl OnboardingDialog {
    /// Creates the dialog content. Called once by `Pages::new`.
    pub fn new(state: Entity<AppState>, cx: &mut Context<Self>) -> Self {
        let _observe = cx.observe(&state, |_, _, cx| cx.notify());
        let key_input = cx.new(|cx| {
            let mut input = TextInput::new("RGAPI-xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxx", cx);
            input.set_masked(true, cx);
            input
        });
        let _subscriptions = vec![cx.subscribe(&key_input, |this, _, event, cx| match event {
            TextInputEvent::Changed => {
                this.key_dirty = true;
                cx.notify();
            }
            TextInputEvent::Submitted => this.commit_key(cx),
        })];
        OnboardingDialog {
            state,
            step: Step::from_demo_state().unwrap_or(Step::Account),
            key_input,
            key_dirty: false,
            _observe,
            _subscriptions,
            _blur: None,
        }
    }

    /// Saves the typed API key (system keychain first, like Settings). A
    /// blank input leaves the saved key alone.
    fn commit_key(&mut self, cx: &mut Context<Self>) {
        if !self.key_dirty {
            return;
        }
        self.key_dirty = false;
        let text = self.key_input.read(cx).text().trim().to_owned();
        if !text.is_empty() {
            crate::keychain::save_key(&self.state, Some(ApiKey(text)), cx);
        }
    }

    fn go(&mut self, step: Step, cx: &mut Context<Self>) {
        self.commit_key(cx);
        self.step = step;
        cx.notify();
    }

    /// Marks setup as done and closes the dialog. `finished` is false for
    /// "Skip setup" and the close button.
    fn close(&mut self, finished: bool, cx: &mut Context<Self>) {
        self.commit_key(cx);
        self.step = Step::Account;
        self.state.update(cx, |s, cx| {
            s.update_settings(|s| s.onboarding_done = true, cx);
            s.set_modal(None, cx);
            let message = if finished {
                "Setup saved. You can change any of this in Settings."
            } else {
                "Setup skipped. Everything it covers is in Settings."
            };
            s.notify_user(NotificationLevel::Info, message, cx);
        });
    }

    // ------------------------------------------------------------ frame

    fn header(&self, cx: &mut Context<Self>) -> Div {
        div()
            .flex()
            .flex_none()
            .items_center()
            .h(px(56.))
            .pl(px(20.))
            .pr(px(14.))
            .border_b_1()
            .border_color(theme::SHADE6)
            .child(
                div()
                    .flex_1()
                    .text_size(theme::TAB)
                    .font_weight(theme::SEMIBOLD)
                    .text_color(theme::TEXT)
                    .child("Set up Riftlight"),
            )
            .child(
                div()
                    .id("setup-close")
                    .size(px(28.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(theme::RADIUS_SMALL)
                    .cursor_pointer()
                    .hover(|s| s.bg(theme::SHADE6))
                    .on_click(cx.listener(|this, _, _, cx| this.close(false, cx)))
                    .child(icon(
                        icons::CLOSE,
                        px(20.),
                        theme::alpha(theme::SHADE2, 0.9),
                    )),
            )
    }

    /// The four steps as tabs: a check on finished ones, the accent bar
    /// under the current one.
    fn tabs(&self, cx: &mut Context<Self>) -> Div {
        let current = self.step;
        div()
            .flex()
            .flex_none()
            .gap(px(24.))
            .px(px(20.))
            .border_b_1()
            .border_color(theme::SHADE6)
            .children(Step::ALL.into_iter().map(|step| {
                let selected = step == current;
                let done = step.index() < current.index();
                div()
                    .id(("setup-tab", step.index()))
                    .relative()
                    .h(px(44.))
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .text_size(theme::TAB)
                    .font_weight(theme::MEDIUM)
                    .cursor_pointer()
                    .text_color(if selected { theme::TEXT } else { theme::SHADE2 })
                    .when(!selected, |d| d.hover(|s| s.text_color(theme::SHADE1)))
                    .on_click(cx.listener(move |this, _, _, cx| this.go(step, cx)))
                    .when(done, |d| {
                        d.child(icon(icons::CHECK, px(13.), theme::ONLINE))
                    })
                    .child(step.label())
                    .when(selected, |d| {
                        d.child(
                            div()
                                .absolute()
                                .bottom(px(-1.))
                                .left_0()
                                .right_0()
                                .flex()
                                .justify_center()
                                .child(
                                    div().w(px(24.)).h(px(3.)).rounded(px(2.)).bg(theme::ACCENT),
                                ),
                        )
                    })
            }))
    }

    fn footer(&self, cx: &mut Context<Self>) -> Div {
        let step = self.step;
        let last = step.next().is_none();
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(8.))
            .px(px(20.))
            .py(px(16.))
            .border_t_1()
            .border_color(theme::SHADE6)
            .child(
                button(
                    "setup-skip",
                    if last { "Skip this step" } else { "Skip setup" },
                    ButtonStyle::Ghost,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    if last {
                        // A key typed but not saved is dropped on purpose.
                        this.key_dirty = false;
                    }
                    this.close(last, cx)
                })),
            )
            .child(div().flex_1())
            .when_some(step.previous(), |d, previous| {
                d.child(
                    button("setup-back", "Back", ButtonStyle::Secondary)
                        .on_click(cx.listener(move |this, _, _, cx| this.go(previous, cx))),
                )
            })
            .child(
                button(
                    "setup-next",
                    if last { "Finish setup" } else { "Continue" },
                    ButtonStyle::Primary,
                )
                .on_click(cx.listener(move |this, _, _, cx| match step.next() {
                    Some(next) => this.go(next, cx),
                    None => this.close(true, cx),
                })),
            )
    }

    // ------------------------------------------------------------ steps

    fn account_step(&self, state: &AppState) -> (AnyElement, Div) {
        let settings = &state.settings;
        let scene = account_scene(state);
        let regions =
            div()
                .flex()
                .flex_wrap()
                .gap(px(8.))
                .children(REGIONS.into_iter().enumerate().map(|(i, platform)| {
                    let selected = settings.platform == platform;
                    let app = self.state.clone();
                    div()
                        .id(("setup-region", i))
                        .w(px(141.))
                        .h(px(48.))
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .px(px(12.))
                        .rounded(theme::RADIUS_SMALL)
                        .cursor_pointer()
                        .when(selected, |d| d.bg(theme::SHADE6))
                        .when(!selected, |d| d.hover(|s| s.bg(theme::SHADE7)))
                        .on_click(move |_, _, cx| {
                            app.update(cx, |s, cx| s.update_settings(|s| s.platform = platform, cx))
                        })
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .child(
                                    div()
                                        .text_size(theme::TAB)
                                        .font_weight(if selected {
                                            theme::SEMIBOLD
                                        } else {
                                            theme::MEDIUM
                                        })
                                        .text_color(if selected {
                                            theme::TEXT
                                        } else {
                                            theme::SHADE1
                                        })
                                        .child(region_short(platform)),
                                )
                                .child(
                                    div()
                                        .text_size(theme::CAPTION)
                                        .text_color(theme::SHADE3)
                                        .child(region_name(platform)),
                                ),
                        )
                        .when(selected, |d| {
                            d.child(icon(icons::CHECK, px(14.), theme::TEXT))
                        })
                }));
        let body = div()
            .flex()
            .flex_col()
            .child(title_block(
                if state.summoner.is_some() {
                    "Is this your account?"
                } else {
                    "Pick your region"
                },
                "Player search, the match crawler and tier lists use this region. \
                 Pick the server your account plays on.",
            ))
            .child(label("Region"))
            .child(regions);
        (scene, body)
    }

    fn champ_select_step(&self, state: &AppState) -> (AnyElement, Div) {
        let s = &state.settings;
        let app = &self.state;
        let delay = s.accept_delay().as_secs_f32();
        let accept_desc = if delay == 0. {
            "Accepts as soon as the queue pops.".to_owned()
        } else {
            let unit = if delay == 1. { "second" } else { "seconds" };
            format!("Waits {delay} {unit} after the queue pops, so you can still decline.")
        };
        let rows = vec![
            toggle_row(
                app,
                "setup-accept",
                "Accept matches automatically",
                accept_desc,
                s.auto_accept,
                |s, on| s.auto_accept = on,
            ),
            toggle_row(
                app,
                "setup-runes",
                "Import runes",
                "Writes a rune page named after the champion when you lock in.",
                s.auto_import_runes,
                |s, on| s.auto_import_runes = on,
            ),
            toggle_row(
                app,
                "setup-items",
                "Import items",
                "Adds an item set to the shop in game.",
                s.auto_import_items,
                |s, on| s.auto_import_items = on,
            ),
            toggle_row(
                app,
                "setup-spells",
                "Import summoner spells",
                "Replaces the two spells you picked.",
                s.auto_import_spells,
                |s, on| s.auto_import_spells = on,
            ),
            row(
                "Flash key",
                "Keeps Flash on the key your hands expect.",
                pills(
                    app,
                    "setup-flash",
                    &[(FlashKey::D, "D"), (FlashKey::F, "F")],
                    s.flash_key,
                    |s, v| s.flash_key = v,
                ),
            ),
            row(
                "Build source",
                "Local stats need a Riot API key and collected games.",
                pills(
                    app,
                    "setup-source",
                    &[
                        (BuildSource::Blitz, "Blitz.gg"),
                        (BuildSource::LocalStats, "Local Stats"),
                        (BuildSource::OverridesOnly, "Overrides"),
                    ],
                    s.build_source,
                    |s, v| s.build_source = v,
                ),
            ),
        ];
        let body = div()
            .flex()
            .flex_col()
            .child(title_block(
                "What happens when you lock in?",
                "Riftlight writes the build into the League client before the game loads.",
            ))
            .child(group(rows));
        (champ_select_scene(state), body)
    }

    fn in_game_step(&self, state: &AppState) -> (AnyElement, Div) {
        let o = &state.settings.overlay;
        let app = &self.state;
        let notice = div()
            .flex()
            .items_start()
            .gap(px(10.))
            .px(px(20.))
            .py(px(12.))
            .text_size(theme::BODY)
            .line_height(px(18.))
            .text_color(theme::SHADE1)
            .child(
                div()
                    .mt(px(1.))
                    .child(icon(icons::INFO, px(16.), theme::YELLOW)),
            )
            .child(div().w(px(540.)).flex_shrink().min_w_0().child(
                "Set League's window mode to Borderless. In Fullscreen the overlay \
                     cannot draw over the game.",
            ));
        let rows = vec![
            toggle_row(
                app,
                "setup-overlay",
                "Show the in-game overlay",
                "Opens when a game loads and closes when it ends.",
                o.enabled,
                |s, on| s.overlay.enabled = on,
            ),
            toggle_row(
                app,
                "setup-objectives",
                "Objective timers",
                "Dragon and Baron respawns. Under 30 seconds the time turns yellow.",
                o.objective_timers,
                |s, on| s.overlay.objective_timers = on,
            ),
            toggle_row(
                app,
                "setup-camps",
                "Camp timers",
                "Start one when you clear a jungle camp.",
                o.camp_timers,
                |s, on| s.overlay.camp_timers = on,
            ),
            toggle_row(
                app,
                "setup-arena",
                "Arena item tier list",
                "Shows only in Arena games.",
                o.arena_items,
                |s, on| s.overlay.arena_items = on,
            ),
            notice,
        ];
        let body = div()
            .flex()
            .flex_col()
            .child(title_block(
                "What should the overlay show?",
                "It reads Riot's Live Client Data API and never touches the game.",
            ))
            .child(group(rows));
        (in_game_scene(&state.settings), body)
    }

    fn search_step(&self, state: &AppState) -> (AnyElement, Div) {
        let settings = &state.settings;
        let has_key = settings.api_key().is_some() || self.key_dirty;
        let (status, color) = if Settings::api_key_from_env() {
            (
                "The RIOT_API_KEY environment variable is set and is used instead.".to_owned(),
                theme::YELLOW,
            )
        } else if settings.riot_api_key.is_some() && !self.key_dirty {
            if settings.api_key_in_keychain {
                (
                    format!("A key is saved in {}.", keychain_name()),
                    theme::ONLINE,
                )
            } else {
                (
                    format!(
                        "A key is saved in the settings file. {} was not available.",
                        keychain_name()
                    ),
                    theme::YELLOW,
                )
            }
        } else {
            (
                format!(
                    "Riftlight keeps the key in {}. Development keys stop working after \
                     24 hours.",
                    keychain_name()
                ),
                theme::SHADE2,
            )
        };
        let key_row = div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .px(px(20.))
            .py(px(14.))
            .child(
                div()
                    .text_size(theme::TAB)
                    .font_weight(theme::SEMIBOLD)
                    .child("Riot API key"),
            )
            .child(self.key_input.clone())
            .child(div().text_size(theme::BODY).text_color(color).child(status))
            .child(
                div()
                    .id("setup-get-key")
                    .text_size(theme::BODY)
                    .text_color(theme::BLUE)
                    .cursor_pointer()
                    .hover(|s| s.underline())
                    .on_click(|_, _, cx| cx.open_url(RIOT_DEVELOPER_URL))
                    .child("Get a free key at developer.riotgames.com"),
            );
        let crawler = row(
            "Collect games for local stats",
            "Downloads ranked games in the background to build tier lists and builds.",
            setting_toggle(
                &self.state,
                "setup-crawler",
                settings.crawler_enabled,
                |s, on| s.crawler_enabled = on,
            ),
        )
        .when(settings.crawler_enabled, |r| r.bg(theme::ROW_ON));
        let body = div()
            .flex()
            .flex_col()
            .child(title_block(
                "Search for other players",
                "Looking up players needs a Riot API key. Builds, champion search and the \
                 overlay work without one, so you can skip this.",
            ))
            .child(group(vec![key_row, crawler]));
        (search_scene(state, has_key), body)
    }
}

impl Render for OnboardingDialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self._blur.is_none() {
            let focus = self.key_input.read(cx).focus_handle(cx);
            self._blur = Some(cx.on_blur(&focus, window, |this, _, cx| this.commit_key(cx)));
        }
        let state = self.state.clone();
        let state = state.read(cx);
        let (scene, body) = match self.step {
            Step::Account => self.account_step(state),
            Step::ChampSelect => self.champ_select_step(state),
            Step::InGame => self.in_game_step(state),
            Step::Search => self.search_step(state),
        };
        let viewport = window.viewport_size();
        let width = WIDTH.min(f32::from(viewport.width) - 32.);
        // One height for every step, so the dialog does not jump when the
        // step changes. Steps longer than it scroll.
        let height = (f32::from(viewport.height) - 2. * MARGIN).clamp(400., HEIGHT);

        div()
            .id("setup-dialog")
            .w(px(width))
            .h(px(height))
            .flex()
            .flex_col()
            .overflow_hidden()
            .rounded(theme::RADIUS_CARD)
            .bg(theme::SHADE9)
            .border_1()
            .border_color(theme::SHADE6)
            .child(self.header(cx))
            .child(self.tabs(cx))
            .child(
                div().flex_1().min_h_0().child(scroll_container(
                    ("setup-body", self.step.index()),
                    div()
                        .child(scene)
                        .child(div().px(px(20.)).pt(px(20.)).pb(px(8.)).child(body)),
                )),
            )
            .child(self.footer(cx))
    }
}

// ---------------------------------------------------------------- pieces

/// The 22px step title and its description.
fn title_block(title: &'static str, description: &'static str) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(4.))
        .mb(px(16.))
        .child(
            div()
                .text_size(px(22.))
                .line_height(px(28.))
                .font_weight(theme::BOLD)
                .text_color(theme::TEXT)
                .child(title),
        )
        .child(
            div()
                .text_size(theme::TAB)
                .line_height(px(20.))
                .text_color(theme::SHADE1)
                .child(description),
        )
}

/// A 14px semibold label above a control.
fn label(text: &'static str) -> Div {
    div()
        .mb(px(8.))
        .text_size(theme::TAB)
        .font_weight(theme::SEMIBOLD)
        .text_color(theme::TEXT)
        .child(text)
}

/// The short region names players use.
fn region_short(platform: Platform) -> &'static str {
    match platform {
        Platform::Na1 => "NA",
        Platform::Euw1 => "EUW",
        Platform::Eun1 => "EUNE",
        Platform::Kr => "KR",
        Platform::Jp1 => "JP",
        Platform::Br1 => "BR",
        Platform::La1 => "LAN",
        Platform::La2 => "LAS",
        Platform::Oc1 => "OCE",
        Platform::Tr1 => "TR",
        Platform::Ru => "RU",
        Platform::Ph2 => "PH",
        Platform::Sg2 => "SEA",
        Platform::Th2 => "TH",
        Platform::Tw2 => "TW",
        Platform::Vn2 => "VN",
        Platform::Me1 => "ME",
    }
}

/// The region's full name, shortened where it would not fit a cell.
fn region_name(platform: Platform) -> &'static str {
    match platform {
        Platform::Tw2 => "Taiwan, Hong Kong",
        other => platform_name(other),
    }
}

/// Where gpui's credentials API keeps the key on this system.
fn keychain_name() -> &'static str {
    if cfg!(target_os = "windows") {
        "Windows Credential Manager"
    } else if cfg!(target_os = "macos") {
        "the macOS Keychain"
    } else {
        "the system keychain"
    }
}

/// The drawing's frame: `shade10`, the step's art behind a dark fade.
fn scene(art: Option<PathBuf>, fade_from_left: bool) -> Div {
    let clear = theme::alpha(theme::SHADE9, 0.);
    div()
        .relative()
        .h(px(SCENE_H))
        .overflow_hidden()
        .bg(theme::SHADE10)
        .border_b_1()
        .border_color(theme::SHADE6)
        .when_some(art, |d, path| {
            d.child(
                sized_img(path)
                    .absolute()
                    .inset_0()
                    .size_full()
                    .object_fit(ObjectFit::Cover)
                    .opacity(0.55),
            )
        })
        .when(fade_from_left, |d| {
            d.child(div().absolute().inset_0().bg(linear_gradient(
                90.,
                linear_color_stop(theme::alpha(theme::SHADE9, 0.97), 0.3),
                linear_color_stop(theme::alpha(theme::SHADE9, 0.35), 1.),
            )))
        })
        .child(div().absolute().inset_0().bg(linear_gradient(
            180.,
            linear_color_stop(clear, 0.55),
            linear_color_stop(theme::SHADE9, 1.),
        )))
}

/// A small pill with a dot, for the connection state.
fn status_pill(text: impl Into<SharedString>, dot: gpui::Rgba) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(8.))
        .h(px(28.))
        .px(px(10.))
        .rounded(theme::RADIUS_SMALL)
        .bg(theme::alpha(theme::SHADE10, 0.7))
        .border_1()
        .border_color(theme::alpha(theme::SHADE0, 0.08))
        .text_size(theme::LABEL)
        .font_weight(theme::MEDIUM)
        .text_color(theme::SHADE1)
        .child(div().size(px(7.)).rounded_full().bg(dot))
        .child(text.into())
}

/// Step 1: the account the client reports, with rank and recent games.
fn account_scene(state: &AppState) -> AnyElement {
    let own_games: Vec<(i64, bool)> = state
        .profile
        .as_deref()
        .map(|p| {
            p.matches
                .iter()
                .filter_map(|m| m.player(&p.puuid).map(|pl| (pl.champion_id, pl.win)))
                .take(5)
                .collect()
        })
        .unwrap_or_default();
    let art_champion = own_games.first().map_or(EXAMPLE_CHAMPION, |g| g.0);
    let content = div().absolute().inset_0().p(px(20.)).flex().flex_col();
    let content = match &state.summoner {
        Some(summoner) => {
            let rank_line = match &state.solo_rank {
                Some(rank) => {
                    let colors = theme::rank_colors(&rank.tier);
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .child(rank_crest(&rank.tier, px(22.), colors.text))
                        .child(
                            div()
                                .font_weight(theme::SEMIBOLD)
                                .text_color(colors.text)
                                .child(format!("{} {}", title_case(&rank.tier), rank.division)),
                        )
                        .child(
                            tabular(div())
                                .text_color(theme::SHADE1)
                                .child(format!("{} LP, Ranked Solo", rank.league_points)),
                        )
                }
                None => div()
                    .text_color(theme::SHADE1)
                    .child("Unranked in Ranked Solo"),
            };
            let wins = own_games.iter().filter(|g| g.1).count();
            content
                .child(
                    div()
                        .flex()
                        .child(status_pill("Connected to the League client", theme::ONLINE)),
                )
                .child(
                    div()
                        .mt(px(22.))
                        .flex()
                        .items_center()
                        .gap(px(16.))
                        .child(
                            div()
                                .relative()
                                .child(avatar(
                                    state.profile_icon_image(summoner.profile_icon_id),
                                    &summoner.game_name,
                                    px(72.),
                                ))
                                .child(
                                    div()
                                        .absolute()
                                        .bottom(px(-8.))
                                        .left_0()
                                        .right_0()
                                        .flex()
                                        .justify_center()
                                        .child(
                                            tabular(div())
                                                .px(px(6.))
                                                .rounded(px(4.))
                                                .bg(theme::SHADE10)
                                                .border_1()
                                                .border_color(theme::SHADE5)
                                                .text_size(theme::CAPTION)
                                                .font_weight(theme::BOLD)
                                                .child(summoner.summoner_level.to_string()),
                                        ),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(2.))
                                .text_size(theme::TAB)
                                .child(
                                    div()
                                        .flex()
                                        .gap(px(6.))
                                        .text_size(px(22.))
                                        .font_weight(theme::BOLD)
                                        .child(
                                            div()
                                                .text_color(theme::TEXT)
                                                .child(summoner.game_name.clone()),
                                        )
                                        .child(
                                            div()
                                                .text_color(theme::SHADE2)
                                                .child(format!("#{}", summoner.tag_line)),
                                        ),
                                )
                                .child(rank_line),
                        ),
                )
                .child(div().flex_1())
                .when(!own_games.is_empty(), |d| {
                    d.child(
                        div()
                            .flex()
                            .items_end()
                            .gap(px(6.))
                            .child(
                                div()
                                    .mr(px(8.))
                                    .flex()
                                    .flex_col()
                                    .child(
                                        tabular(div())
                                            .text_size(theme::TAB)
                                            .font_weight(theme::SEMIBOLD)
                                            .child(format!("{wins}W {}L", own_games.len() - wins)),
                                    )
                                    .child(
                                        div()
                                            .text_size(theme::LABEL)
                                            .text_color(theme::SHADE2)
                                            .child(format!("Last {} games", own_games.len())),
                                    ),
                            )
                            .children(own_games.iter().map(|&(champion, win)| {
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(3.))
                                    .child(champion_icon(
                                        state.champion_image(champion),
                                        "",
                                        px(36.),
                                    ))
                                    .child(div().mx(px(4.)).h(px(2.)).rounded(px(1.)).bg(if win {
                                        theme::WIN
                                    } else {
                                        theme::LOSS
                                    }))
                            })),
                    )
                })
        }
        None => content
            .child(
                div()
                    .flex()
                    .child(status_pill("Waiting for the League client", theme::SHADE3)),
            )
            .child(div().flex_1())
            .child(
                div()
                    .text_size(px(22.))
                    .font_weight(theme::BOLD)
                    .child("Open League of Legends"),
            )
            .child(
                div()
                    .mt(px(4.))
                    .max_w(px(420.))
                    .text_size(theme::TAB)
                    .text_color(theme::SHADE1)
                    .child(
                        "Riftlight finds your account once the client runs. You can \
                         finish setup without it.",
                    ),
            ),
    };
    scene(state.champion_splash_image(art_champion), true)
        .child(content)
        .into_any_element()
}

/// A turquoise section title with a small, display-only switch, like the
/// champ select build panel.
fn part_title(text: &'static str, on: bool) -> Div {
    let (track, knob) = if on {
        (theme::TOGGLE_ON, theme::ONLINE)
    } else {
        (theme::TOGGLE_OFF, theme::TOGGLE_KNOB_OFF)
    };
    div()
        .flex()
        .items_center()
        .gap(px(8.))
        .mb(px(8.))
        .text_size(theme::SECTION)
        .font_weight(theme::SEMIBOLD)
        .text_color(theme::TURQ)
        .child(text)
        .child(
            div()
                .w(px(26.))
                .h(px(14.))
                .p(px(2.))
                .rounded(px(7.))
                .bg(track)
                .flex()
                .when(on, |d| d.justify_end())
                .child(div().size(px(10.)).rounded_full().bg(knob)),
        )
}

/// A part of the champ select drawing, faded while its import is off.
fn part(on: bool) -> Div {
    div().when(!on, |d| d.opacity(0.25))
}

/// Step 2: the example build as champ select shows it after lock-in.
fn champ_select_scene(state: &AppState) -> AnyElement {
    let s = &state.settings;
    let name = state
        .static_data
        .as_deref()
        .and_then(|d| d.champions.get(&EXAMPLE_CHAMPION))
        .map_or_else(|| "Ahri".to_owned(), |c| c.name.clone());
    let spells = match s.flash_key {
        FlashKey::D => [(FLASH, "D"), (IGNITE, "F")],
        FlashKey::F => [(IGNITE, "D"), (FLASH, "F")],
    };
    let source = match s.build_source {
        BuildSource::Blitz => format!("Build from Blitz.gg, {} games", s.blitz_build_tier.label()),
        BuildSource::LocalStats => "Build from games Riftlight collected".to_owned(),
        BuildSource::OverridesOnly => "Only builds you saved yourself".to_owned(),
    };

    let pick = div()
        .flex()
        .items_center()
        .gap(px(10.))
        .mb(px(16.))
        .child(champion_icon(
            state.champion_image(EXAMPLE_CHAMPION),
            &name,
            px(40.),
        ))
        .child(
            div()
                .flex()
                .flex_col()
                .child(
                    div()
                        .text_size(theme::HEADING)
                        .font_weight(theme::SEMIBOLD)
                        .child(name),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(4.))
                        .text_size(theme::LABEL)
                        .text_color(theme::SHADE1)
                        .child(role_icon(Some(Role::Middle), px(14.), theme::SHADE1))
                        .child("Mid, example build"),
                ),
        )
        .child(div().flex_1())
        .when(s.auto_accept, |d| {
            d.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .h(px(28.))
                    .px(px(10.))
                    .rounded(theme::RADIUS_SMALL)
                    .bg(theme::ENABLED_FILL)
                    .text_size(theme::LABEL)
                    .font_weight(theme::SEMIBOLD)
                    .text_color(theme::ONLINE)
                    .child(icon(icons::CHECK, px(12.), theme::ONLINE))
                    .child("Match accepted"),
            )
        });

    let runes = part(s.auto_import_runes)
        .child(part_title("Runes", s.auto_import_runes))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .child(rune_icon(state.rune_image(EXAMPLE_PRIMARY[0]), px(46.)))
                .children(
                    EXAMPLE_PRIMARY[1..]
                        .iter()
                        .chain(EXAMPLE_SECONDARY.iter())
                        .map(|&id| rune_icon(state.rune_image(id), px(28.))),
                ),
        );
    let spells = part(s.auto_import_spells)
        .mb(px(14.))
        .child(part_title("Summoner Spells", s.auto_import_spells))
        .child(
            div()
                .flex()
                .gap(px(8.))
                .children(spells.map(|(spell, key)| {
                    div()
                        .relative()
                        .child(item_icon(state.spell_image(spell), px(32.)))
                        .child(
                            div()
                                .absolute()
                                .right(px(-3.))
                                .bottom(px(-3.))
                                .px(px(3.))
                                .rounded(px(3.))
                                .bg(theme::SHADE10)
                                .text_size(theme::MICRO)
                                .font_weight(theme::BOLD)
                                .child(key),
                        )
                })),
        );
    let items = part(s.auto_import_items)
        .child(part_title("Items", s.auto_import_items))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(4.))
                .child(item_icon(state.item_image(EXAMPLE_ITEMS[0]), px(32.)))
                .child(icon(icons::CHEVRON_RIGHT, px(12.), theme::SHADE3))
                .children(
                    EXAMPLE_ITEMS[1..]
                        .iter()
                        .map(|&id| item_icon(state.item_image(id), px(32.))),
                ),
        );

    scene(state.champion_splash_image(EXAMPLE_CHAMPION), true)
        .child(
            div()
                .absolute()
                .inset_0()
                .p(px(20.))
                .flex()
                .flex_col()
                .child(pick)
                .child(
                    div()
                        .flex()
                        .gap(px(24.))
                        .child(div().flex_1().child(runes))
                        .child(div().flex_1().child(spells).child(items)),
                )
                .child(div().flex_1())
                .child(
                    div()
                        .text_size(theme::META)
                        .text_color(theme::SHADE3)
                        .child(source),
                ),
        )
        .into_any_element()
}

/// One objective row of the overlay drawing.
fn objective_row(objective: Objective, name: &'static str, time: &'static str, soon: bool) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(8.))
        .h(px(34.))
        .child(objective_icon(objective, px(24.)))
        .child(div().flex_1().font_weight(theme::MEDIUM).child(name))
        .child(
            tabular(div())
                .text_size(theme::TITLE)
                .font_weight(theme::BOLD)
                .text_color(if soon { theme::YELLOW } else { theme::TEXT })
                .child(time),
        )
}

/// One camp row of the overlay drawing.
fn camp_row(name: &'static str, time: &'static str) -> Div {
    div()
        .flex()
        .items_center()
        .h(px(26.))
        .text_size(theme::LABEL)
        .child(div().flex_1().text_color(theme::SHADE1).child(name))
        .child(tabular(div()).font_weight(theme::SEMIBOLD).child(time))
}

/// Step 3: the overlay's timer panel as it sits over the game.
fn in_game_scene(settings: &Settings) -> AnyElement {
    let o = &settings.overlay;
    let any_timer = o.objective_timers || o.camp_timers;
    let panel = div()
        .absolute()
        .left(px(16.))
        .top(px(16.))
        .w(px(232.))
        .p(px(12.))
        .rounded(theme::RADIUS_INNER)
        .bg(theme::OVERLAY_BG)
        .border_1()
        .border_color(theme::OVERLAY_BORDER)
        .child(
            div()
                .mb(px(4.))
                .text_size(theme::CAPTION)
                .font_weight(theme::SEMIBOLD)
                .text_color(theme::SHADE2)
                .child("RIFTLIGHT"),
        )
        .when(o.objective_timers, |d| {
            d.child(objective_row(Objective::Dragon, "Dragon", "0:24", true))
                .child(objective_row(Objective::Baron, "Baron", "6:05", false))
        })
        .when(o.objective_timers && o.camp_timers, |d| {
            d.child(div().my(px(6.)).h(px(1.)).bg(theme::OVERLAY_BORDER))
        })
        .when(o.camp_timers, |d| {
            d.child(camp_row("Blue buff", "3:42"))
                .child(camp_row("Red buff", "1:08"))
                .child(camp_row("Scuttle crab", "0:51"))
        });
    let message = if !any_timer {
        Some("No timers are on.")
    } else if !o.enabled {
        Some("The overlay is off. Nothing draws over the game.")
    } else {
        None
    };
    div()
        .relative()
        .h(px(SCENE_H))
        .overflow_hidden()
        .border_b_1()
        .border_color(theme::SHADE6)
        .bg(linear_gradient(
            160.,
            linear_color_stop(theme::SHADE8, 0.),
            linear_color_stop(theme::SHADE10, 1.),
        ))
        .when(any_timer, |d| {
            d.child(panel.when(!o.enabled, |p| p.opacity(0.25)))
        })
        .when_some(message, |d, text| {
            d.child(
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .right(px(16.))
                    // Beside the faded panel, not over it.
                    .left(px(if any_timer { 264. } else { 16. }))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        div()
                            .px(px(12.))
                            .py(px(8.))
                            .rounded(theme::RADIUS_SMALL)
                            .bg(theme::OVERLAY_BG)
                            .border_1()
                            .border_color(theme::OVERLAY_BORDER)
                            .text_size(theme::LABEL)
                            .font_weight(theme::MEDIUM)
                            .text_color(theme::SHADE1)
                            .child(text),
                    ),
            )
        })
        .child(
            div()
                .absolute()
                .right(px(16.))
                .bottom(px(14.))
                .text_size(theme::META)
                .text_color(theme::SHADE3)
                .child("Example: 18 minutes into a game"),
        )
        .into_any_element()
}

/// A gray 11px heading inside the search drawing.
fn search_heading(text: &'static str) -> Div {
    div()
        .px(px(14.))
        .pt(px(8.))
        .pb(px(4.))
        .text_size(theme::META)
        .font_weight(theme::MEDIUM)
        .text_color(theme::SHADE3)
        .child(text)
}

/// A small chip in a search result.
fn chip(text: &'static str, color: gpui::Rgba) -> Div {
    div()
        .h(px(20.))
        .px(px(6.))
        .flex()
        .items_center()
        .rounded(px(4.))
        .bg(theme::SHADE5)
        .text_size(theme::CAPTION)
        .font_weight(theme::SEMIBOLD)
        .text_color(color)
        .child(text)
}

/// Step 4: the search dialog finding a player and a champion. Players stay
/// locked until a key is saved or typed.
fn search_scene(state: &AppState, has_key: bool) -> AnyElement {
    let player: Div = if has_key {
        div()
            .flex()
            .items_center()
            .gap(px(10.))
            .h(px(40.))
            .px(px(14.))
            .bg(theme::SHADE6)
            .child(avatar(None, "Lux Main", px(30.)))
            .child(
                div()
                    .flex_1()
                    .flex()
                    .gap(px(6.))
                    .font_weight(theme::SEMIBOLD)
                    .child("Lux Main")
                    .child(div().text_color(theme::SHADE2).child("#EUW")),
            )
            .child(chip("Emerald 1", theme::rank_colors("EMERALD").text))
    } else {
        div()
            .flex()
            .items_center()
            .gap(px(10.))
            .h(px(40.))
            .px(px(14.))
            .text_size(theme::LABEL)
            .text_color(theme::SHADE1)
            .child(
                div()
                    .size(px(30.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .bg(theme::SHADE6)
                    .child(icon(icons::CS_LOCK, px(14.), theme::SHADE1)),
            )
            .child("Add a Riot API key to find players.")
    };
    let name = state
        .static_data
        .as_deref()
        .and_then(|d| d.champions.get(&SEARCH_CHAMPION))
        .map_or_else(|| "Lux".to_owned(), |c| c.name.clone());
    let dialog = div()
        .w(px(480.))
        .rounded(theme::RADIUS_CARD)
        .overflow_hidden()
        .border_1()
        .border_color(theme::SHADE5)
        .bg(theme::SHADE9)
        .child(
            div()
                .h(px(48.))
                .flex()
                .items_center()
                .gap(px(10.))
                .px(px(14.))
                .bg(theme::MENU_SURFACE)
                .border_b_1()
                .border_color(theme::SHADE6)
                .text_size(theme::SECTION)
                .child(icon(icons::SEARCH, px(18.), theme::SHADE2))
                .child("Lux"),
        )
        .child(search_heading("Players"))
        .child(player)
        .child(search_heading("Champions"))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(10.))
                .h(px(40.))
                .px(px(14.))
                .mb(px(6.))
                .child(champion_icon(
                    state.champion_image(SEARCH_CHAMPION),
                    &name,
                    px(30.),
                ))
                .child(
                    div()
                        .flex_1()
                        .font_weight(theme::SEMIBOLD)
                        .child(name.clone()),
                )
                .child(chip("Support", theme::SHADE1)),
        );
    scene(state.champion_splash_image(SEARCH_CHAMPION), false)
        .child(
            div()
                .absolute()
                .inset_0()
                .pt(px(20.))
                .flex()
                .justify_center()
                .child(dialog),
        )
        .into_any_element()
}

/// "GOLD" becomes "Gold".
fn title_case(text: &str) -> String {
    let lower = text.to_lowercase();
    let mut chars = lower.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_go_forward_and_back() {
        assert_eq!(Step::Account.next(), Some(Step::ChampSelect));
        assert_eq!(Step::Search.next(), None);
        assert_eq!(Step::Account.previous(), None);
        assert_eq!(Step::InGame.previous(), Some(Step::ChampSelect));
    }

    #[test]
    fn every_offered_region_has_a_short_name() {
        let mut names: Vec<_> = REGIONS.iter().map(|p| region_short(*p)).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), REGIONS.len(), "short names are unique");
    }

    #[test]
    fn tiers_are_title_cased() {
        assert_eq!(title_case("GOLD"), "Gold");
        assert_eq!(title_case(""), "");
    }
}
