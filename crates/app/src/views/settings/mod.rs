//! Content of the settings dialog. The dialog frame (left nav, header,
//! close button, scrolling) is in `views/dialogs.rs`; this view draws the
//! selected [`SettingsTab`], read from `AppState::modal`.
//!
//! Tabs and the [`Settings`] fields they edit:
//! - App ([`app`]): the games card (League of Legends only), language
//!   (`locale`, through the language dialog), Riot API (`platform`,
//!   `riot_api_key`), match crawler (`crawler_enabled`, Start / Stop and
//!   `state.crawler` progress), and About (version, files, data sources,
//!   legal notice, support and changelog links).
//! - League ([`league`]): accounts seen on this computer
//!   (`seen_accounts`), builds importing (`auto_import_runes`,
//!   `auto_import_items`, `auto_import_spells`, `flash_key`,
//!   `rune_page_prefix`, `replace_selected_page_when_full`), build source
//!   (`build_source`, `blitz_build_tier`, `blitz_base_url`), champ select
//!   (`auto_accept`, `accept_delay_ms`) and the build override folder.
//! - Overlays ([`overlays`]): one card per overlay with its switch
//!   (`overlay.objective_timers`, `overlay.camp_timers` and the
//!   `overlays` fields); Customize turns a card into its options.
//! - Account ([`account`]): the logged-in account, Riftlight's files and
//!   the accounts list with Forget.
//!
//! Layout (docs/UI_REFERENCE.md, "Settings dialog"): groups are rounded
//! `shade8` cards with 1px row dividers. A row is 69px for a one-line
//! description: 14px semibold title over a 13px description on the left,
//! the control on the right, 20px side padding. Rows whose switch is on are
//! tinted `row_on`. A 14px semibold section title sits 8px above a group;
//! groups are 24px apart.
//!
//! Toggles, dropdowns, segments and steppers call
//! `AppState::update_settings` at once. The three text inputs save on Enter
//! or when they lose focus. While an input holds unsaved text it keeps it;
//! otherwise it shows the saved value whenever the engine confirms a change.

mod account;
mod app;
mod league;
mod overlays;

pub(crate) use app::league_tile;

use gpui::{
    AnchoredPositionMode, Context, Div, Entity, Focusable, IntoElement, MouseButton, Render,
    SharedString, Stateful, Subscription, Window, anchored, deferred, div, point, prelude::*, px,
};
use rl_engine::blitz::DEFAULT_BASE_URL;
use rl_engine::settings::DEFAULT_PAGE_PREFIX;
use rl_engine::{Paths, Settings};

use crate::assets::icons;
use crate::components::{TextInput, TextInputEvent, icon, toggle};
use crate::state::{AppState, CrawlerUpdated};
use crate::theme;
use crate::views::{Modal, SettingsTab};

/// Width of the description column of a row.
const DESCRIPTION_WIDTH: f32 = 540.;

/// Which dropdown is open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Menu {
    Platform,
    ObjectiveSize,
    BenchmarkDisplay,
    BenchmarkDivision,
    JungleDisplay,
    SkillOrderMode,
}

impl Menu {
    fn id(self) -> &'static str {
        match self {
            Menu::Platform => "settings-platform",
            Menu::ObjectiveSize => "settings-objective-size",
            Menu::BenchmarkDisplay => "settings-benchmark-display",
            Menu::BenchmarkDivision => "settings-benchmark-division",
            Menu::JungleDisplay => "settings-jungle-display",
            Menu::SkillOrderMode => "settings-skill-order-mode",
        }
    }
}

/// The settings dialog content.
pub struct SettingsPage {
    state: Entity<AppState>,
    _observe: Subscription,
    open_menu: Option<Menu>,
    prefix_input: Entity<TextInput>,
    key_input: Entity<TextInput>,
    url_input: Entity<TextInput>,
    /// The input holds text that differs from the saved value.
    prefix_dirty: bool,
    key_dirty: bool,
    url_dirty: bool,
    key_visible: bool,
    /// Account tab: PUUID shown in full.
    show_details: bool,
    /// Riftlight's folders. `None` when the system has no home directory.
    paths: Option<Paths>,
    _inputs: Vec<Subscription>,
    /// Blur listeners need a window, so they are registered on first render.
    _blur: Vec<Subscription>,
}

impl SettingsPage {
    /// Creates the view. Called once by `Pages::new`.
    pub fn new(state: Entity<AppState>, cx: &mut Context<Self>) -> Self {
        let _observe = cx.observe(&state, |page, state, cx| {
            if !matches!(state.read(cx).modal, Some(Modal::Settings(_))) {
                page.open_menu = None;
            }
            page.sync_inputs(cx);
            cx.notify();
        });
        let prefix_input = cx.new(|cx| TextInput::new(DEFAULT_PAGE_PREFIX, cx));
        let key_input = cx.new(|cx| {
            let mut input = TextInput::new("RGAPI-xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxx", cx);
            input.set_masked(true, cx);
            input
        });
        let url_input = cx.new(|cx| TextInput::new(DEFAULT_BASE_URL, cx));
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
            // Crawler progress (App tab) does not notify the state's
            // observers, so listen for it.
            cx.subscribe(&state, |_, _, _: &CrawlerUpdated, cx| cx.notify()),
            cx.subscribe(&url_input, |page, input, event, cx| match event {
                TextInputEvent::Changed => {
                    page.url_dirty =
                        input.read(cx).text() != page.state.read(cx).settings.blitz_base_url;
                }
                TextInputEvent::Submitted => page.commit_url(cx),
            }),
        ];
        let mut page = Self {
            state,
            _observe,
            open_menu: None,
            prefix_input,
            key_input,
            url_input,
            prefix_dirty: false,
            key_dirty: false,
            url_dirty: false,
            key_visible: false,
            show_details: false,
            paths: Paths::from_project_dirs(),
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
        let url = settings.blitz_base_url.clone();
        if !self.url_dirty && self.url_input.read(cx).text() != url {
            self.url_input
                .update(cx, |input, cx| input.set_text(url, cx));
        }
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
        // The settings change once the keychain answers; the state observer
        // then syncs the input.
        crate::keychain::save_key(&self.state, key, cx);
    }

    /// Saves the Blitz.gg base URL. A blank input resets it to the default.
    fn commit_url(&mut self, cx: &mut Context<Self>) {
        let text = self.url_input.read(cx).text().trim().to_owned();
        let url = if text.is_empty() {
            DEFAULT_BASE_URL.to_owned()
        } else {
            text
        };
        self.url_dirty = false;
        self.state.update(cx, |state, cx| {
            state.update_settings(|s| s.blitz_base_url = url, cx)
        });
        self.sync_inputs(cx);
    }

    fn register_blur(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self._blur.is_empty() {
            return;
        }
        let prefix = self.prefix_input.read(cx).focus_handle(cx);
        let key = self.key_input.read(cx).focus_handle(cx);
        let url = self.url_input.read(cx).focus_handle(cx);
        self._blur = vec![
            cx.on_blur(&url, window, |page, _, cx| {
                if page.url_dirty {
                    page.commit_url(cx);
                }
            }),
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

    // ------------------------------------------------------------ controls

    /// A row with a switch; the row is tinted while the switch is on.
    fn toggle_row(
        &self,
        id: &'static str,
        title: &'static str,
        description: &'static str,
        on: bool,
        apply: fn(&mut Settings, bool),
    ) -> Div {
        toggle_row(&self.state, id, title, description, on, apply)
    }

    /// Pills bound to one setting; see [`pills`].
    fn pills<T: Copy + PartialEq + 'static>(
        &self,
        id: &'static str,
        options: &[(T, &'static str)],
        current: T,
        apply: fn(&mut Settings, T),
    ) -> Div {
        pills(&self.state, id, options, current, apply)
    }

    /// A dropdown: a trigger with the current value that opens a list.
    /// Picking an option calls `pick` with its index.
    #[allow(clippy::too_many_arguments)]
    fn dropdown(
        &self,
        menu: Menu,
        width: f32,
        current: SharedString,
        options: Vec<SharedString>,
        selected: Option<usize>,
        pick: fn(&mut Settings, usize),
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let open = self.open_menu == Some(menu);
        let trigger = div()
            .id((menu.id(), 0usize))
            .w_full()
            .h(theme::CONTROL_HEIGHT)
            .flex()
            .items_center()
            .gap(theme::SPACE_2)
            .pl(px(13.))
            .pr(px(10.))
            .rounded(theme::RADIUS_CONTROL)
            .border_1()
            .border_color(if open {
                theme::SHADE4
            } else {
                theme::MENU_HOVER
            })
            .bg(theme::RAISED)
            .text_size(theme::LABEL)
            .font_weight(theme::MEDIUM)
            .text_color(theme::TEXT)
            .cursor_pointer()
            .hover(|s| s.bg(theme::SHADE5))
            .on_click(cx.listener(move |page, _, _, cx| {
                page.open_menu = if page.open_menu == Some(menu) {
                    None
                } else {
                    Some(menu)
                };
                cx.notify();
            }))
            .child(div().flex_1().child(current))
            .child(icon(icons::CARET_DOWN, px(16.), theme::TEXT));

        let list = div()
            .id((menu.id(), 1usize))
            .w(px(width.max(160.)))
            .max_h(px(300.))
            .overflow_y_scroll()
            .occlude()
            .p(theme::SPACE_1)
            .bg(theme::SHADE6)
            .border_1()
            .border_color(theme::SHADE5)
            .rounded(theme::RADIUS_SMALL)
            .children(options.into_iter().enumerate().map(|(i, label)| {
                let is_selected = selected == Some(i);
                div()
                    .id(("settings-option", i + 1000 * menu as usize))
                    .flex()
                    .items_center()
                    .justify_between()
                    .h(px(32.))
                    .px(theme::SPACE_2)
                    .rounded(px(4.))
                    .text_size(theme::LABEL)
                    .cursor_pointer()
                    .text_color(if is_selected {
                        theme::TEXT
                    } else {
                        theme::TEXT_SECONDARY
                    })
                    .when(is_selected, |d| d.bg(theme::SHADE5))
                    .hover(|s| s.bg(theme::SHADE5).text_color(theme::TEXT))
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
                    .when(is_selected, |d| {
                        d.child(icon(icons::CHECK, px(14.), theme::TEXT))
                    })
            }));

        div()
            .id(menu.id())
            .relative()
            .flex_none()
            .w(px(width))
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
}

impl Render for SettingsPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.register_blur(window, cx);
        let tab = match self.state.read(cx).modal {
            Some(Modal::Settings(tab)) => tab,
            _ => SettingsTab::App,
        };
        let content = match tab {
            SettingsTab::App => self.app_tab(cx),
            SettingsTab::League => self.league_tab(cx),
            SettingsTab::Overlays => self.overlays_tab(None, cx),
            SettingsTab::Overlay(kind) => self.overlays_tab(Some(kind), cx),
            SettingsTab::Account => self.account_tab(cx),
        };
        div().flex().flex_col().gap(px(24.)).children(content)
    }
}

// ---------------------------------------------------------------- helpers

/// A switch bound to one boolean setting. Also used by the setup dialog.
pub(crate) fn setting_toggle(
    state: &Entity<AppState>,
    id: &'static str,
    on: bool,
    apply: fn(&mut Settings, bool),
) -> Stateful<Div> {
    let state = state.clone();
    toggle(id, on, move |on, _, cx| {
        state.update(cx, |state, cx| state.update_settings(|s| apply(s, on), cx))
    })
}

/// A row with a switch bound to one setting; the row is tinted while the
/// switch is on.
pub(crate) fn toggle_row(
    state: &Entity<AppState>,
    id: &'static str,
    title: &'static str,
    description: impl Into<SharedString>,
    on: bool,
    apply: fn(&mut Settings, bool),
) -> Div {
    row(title, description, setting_toggle(state, id, on, apply)).when(on, |r| r.bg(theme::ROW_ON))
}

/// Pills on a `pill_track` track, the selected one light with dark text
/// (the reference's "`[Left] [Right]`" control), bound to one setting.
pub(crate) fn pills<T: Copy + PartialEq + 'static>(
    state: &Entity<AppState>,
    id: &'static str,
    options: &[(T, &'static str)],
    current: T,
    apply: fn(&mut Settings, T),
) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(2.))
        .p(px(4.))
        .rounded(px(8.))
        .bg(theme::PILL_TRACK)
        .children(options.iter().enumerate().map(|(i, &(value, label))| {
            let selected = value == current;
            let state = state.clone();
            div()
                .id((id, i))
                .h(px(38.))
                .px(px(9.))
                .flex()
                .items_center()
                .rounded(px(5.))
                .text_size(theme::TAB)
                .font_weight(theme::SEMIBOLD)
                .cursor_pointer()
                .map(|d| {
                    if selected {
                        d.bg(theme::SHADE0).text_color(theme::SHADE8)
                    } else {
                        d.text_color(theme::SHADE2)
                            .hover(|s| s.text_color(theme::TEXT))
                    }
                })
                .on_click(move |_, _, cx| {
                    state.update(cx, |state, cx| {
                        state.update_settings(|s| apply(s, value), cx)
                    })
                })
                .child(label)
        }))
}

/// The API key saved in the file, or an empty string.
fn saved_key(settings: &Settings) -> String {
    settings
        .riot_api_key
        .as_ref()
        .map(|k| k.as_str().to_owned())
        .unwrap_or_default()
}

/// A rounded `shade8` card of rows separated by 1px lines. The outer rows
/// bring the card's radius, which does not clip their fill.
pub(crate) fn group(rows: Vec<Div>) -> Div {
    let last = rows.len().saturating_sub(1);
    let radius = theme::RADIUS_CARD - px(1.);
    div()
        .flex()
        .flex_col()
        .rounded(theme::RADIUS_CARD)
        .border_1()
        .border_color(theme::CARD_BORDER)
        .bg(theme::SHADE8)
        .overflow_hidden()
        .children(rows.into_iter().enumerate().map(|(i, r)| {
            r.when(i > 0, |r| r.border_t_1().border_color(theme::SHADE6))
                .when(i == 0, |r| r.rounded_t(radius))
                .when(i == last, |r| r.rounded_b(radius))
        }))
}

/// A group with a section title above it.
fn titled_group(title: &'static str, rows: Vec<Div>) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(8.))
        .child(section_title(title))
        .child(group(rows))
}

/// 14px semibold title above a group.
fn section_title(title: &'static str) -> Div {
    div()
        .px(px(16.))
        .text_size(theme::TAB)
        .font_weight(theme::SEMIBOLD)
        .text_color(theme::TEXT)
        .child(title)
}

/// A settings row: title over description on the left, control on the
/// right.
pub(crate) fn row(
    title: impl Into<SharedString>,
    description: impl Into<SharedString>,
    control: impl IntoElement,
) -> Div {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(theme::SPACE_4)
        .min_h(px(69.))
        .px(px(20.))
        .py(px(14.))
        .child(row_text(title, description))
        .child(div().flex_none().child(control))
}

/// Title and description of a row.
fn row_text(title: impl Into<SharedString>, description: impl Into<SharedString>) -> Div {
    div()
        .flex()
        .flex_col()
        // A definite width, so gpui measures the wrapped description at
        // the width it is drawn at (with `flex_1` it measured one line and
        // the row lost its padding).
        .w(px(DESCRIPTION_WIDTH))
        .flex_shrink()
        .min_w_0()
        .child(
            div()
                .text_size(theme::TAB)
                .line_height(px(19.))
                .font_weight(theme::SEMIBOLD)
                .text_color(theme::TEXT)
                .child(title.into()),
        )
        .child(
            div()
                .text_size(theme::LABEL)
                .font_weight(theme::MEDIUM)
                .line_height(px(18.))
                .text_color(theme::SHADE2)
                .child(description.into()),
        )
}

/// A 36px button on `shade6`, the reference's "Clear Saved Builds".
fn soft_button(id: impl Into<gpui::ElementId>, label: impl Into<SharedString>) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .gap(px(6.))
        .h(theme::CONTROL_HEIGHT)
        .px(px(13.))
        .rounded(theme::RADIUS_SMALL)
        .bg(theme::SHADE6)
        .text_size(theme::TAB)
        .font_weight(theme::MEDIUM)
        .text_color(theme::SHADE1)
        .cursor_pointer()
        .hover(|s| s.bg(theme::SHADE5).text_color(theme::TEXT))
        .child(label.into())
}

/// A one-line note under a row, inside the group.
fn note(text: impl Into<SharedString>, color: gpui::Rgba) -> Div {
    div()
        .px(px(20.))
        .pb(px(14.))
        .mt(px(-6.))
        .text_size(theme::META)
        .text_color(color)
        .child(text.into())
}
