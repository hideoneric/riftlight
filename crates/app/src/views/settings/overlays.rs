//! Overlays tab: the "Enable overlays" switch (`overlay.enabled`, the same
//! one as in the App tab), then a 3-column grid of overlay cards. Each card has a preview,
//! a title, a description, an Enabled / Disabled switch button and, for
//! overlays with options, Customize. Customize turns the card into its
//! options panel in place (route `SettingsTab::Overlay(kind)`); the panel's
//! close button goes back to the list.
//!
//! Teammates' ultimate timers are left out: the game exposes other
//! players' cooldowns only in memory (docs/FEATURES.md, out of scope).
//!
//! The previews are drawn with plain elements and Data Dragon icons, not
//! screenshots, so they stay Riftlight's own.

use std::rc::Rc;

use gpui::{
    AnyElement, App, Context, Div, IntoElement, SharedString, Stateful, Window, div, prelude::*, px,
};
use rl_engine::Settings;
use rl_engine::settings::{BenchmarkDivision, DisplayMode, OverlaySize, SkillOrderMode};

use super::{Menu, SettingsPage, group, row, soft_button};
use crate::assets::icons;
use crate::components::{champion_icon, icon, item_icon, toggle};
use crate::offer_reader;
use crate::state::AppState;
use crate::theme;
use crate::views::{Modal, OverlayKind, SettingsTab};

/// Applies a switch to the settings.
type Apply = fn(&mut Settings, bool);
/// Applies a step (`true` is up) to the settings.
type StepFn = Rc<dyn Fn(&mut Settings, bool)>;

/// Card size.
const CARD_WIDTH: f32 = 290.;
const CARD_HEIGHT: f32 = 340.;
/// Preview height.
const PREVIEW_HEIGHT: f32 = 186.;
/// Most objective reminders.
const MAX_REMINDERS: usize = 5;
/// Objective reminder range and step, in seconds.
const REMINDER_RANGE: (u32, u32) = (10, 300);
const REMINDER_STEP: u32 = 10;
/// Notification duration range, in seconds.
const DURATION_RANGE: (u32, u32) = (3, 30);

/// The overlays in the list, in the reference's order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Card {
    Objectives,
    AramHealth,
    Augments,
    Benchmarking,
    JunglePathing,
    ItemValue,
    LoadingScreen,
    MinimapTimers,
    SkillOrder,
    Trinket,
}

impl Card {
    const ALL: [Card; 10] = [
        Card::Objectives,
        Card::AramHealth,
        Card::Augments,
        Card::Benchmarking,
        Card::JunglePathing,
        Card::ItemValue,
        Card::LoadingScreen,
        Card::MinimapTimers,
        Card::SkillOrder,
        Card::Trinket,
    ];

    fn title(self) -> &'static str {
        match self {
            Card::Objectives => "Objective Notifications",
            Card::AramHealth => "ARAM Health Timers",
            Card::Augments => "Augments Stats Overlay",
            Card::Benchmarking => "Benchmarking",
            Card::JunglePathing => "Jungle Pathing",
            Card::ItemValue => "Item Value Difference",
            Card::LoadingScreen => "Loading Screen",
            Card::MinimapTimers => "Minimap Timers",
            Card::SkillOrder => "Recommended Skill Order",
            Card::Trinket => "Trinket Reminder",
        }
    }

    fn description(self) -> &'static str {
        match self {
            Card::Objectives => "Get reminders before Dragon, Baron and other objectives spawn.",
            Card::AramHealth => "Track health relic respawn times in the Howling Abyss.",
            Card::Augments => "See ARAM Mayhem and Arena augment tiers while you pick them.",
            Card::Benchmarking => {
                "Compare your CS, gold and KDA with players of your rank as you play."
            }
            Card::JunglePathing => "Follow a clear route through your jungle camps.",
            Card::ItemValue => {
                "Compare the gold value of both teams' items on the open scoreboard."
            }
            Card::LoadingScreen => {
                "See ranks, champion stats and matchups of every player while the game loads."
            }
            Card::MinimapTimers => "Track jungle camp and inhibitor respawn times.",
            Card::SkillOrder => "See which ability to level next, from your selected build.",
            Card::Trinket => "Get a reminder when your trinket is ready to use.",
        }
    }

    fn customize(self) -> Option<OverlayKind> {
        match self {
            Card::Objectives => Some(OverlayKind::ObjectiveNotifications),
            Card::Benchmarking => Some(OverlayKind::Benchmarking),
            Card::JunglePathing => Some(OverlayKind::JunglePathing),
            Card::MinimapTimers => Some(OverlayKind::MinimapTimers),
            Card::SkillOrder => Some(OverlayKind::SkillOrder),
            _ => None,
        }
    }

    fn enabled(self, s: &Settings) -> bool {
        let o = &s.overlays;
        match self {
            Card::Objectives => s.overlay.objective_timers,
            Card::AramHealth => o.aram_health_timers,
            Card::Augments => o.augment_stats,
            Card::Benchmarking => o.benchmarking.enabled,
            Card::JunglePathing => o.jungle_pathing,
            Card::ItemValue => o.item_value_difference,
            Card::LoadingScreen => o.loading_screen,
            Card::MinimapTimers => s.overlay.camp_timers,
            Card::SkillOrder => o.skill_order,
            Card::Trinket => o.trinket_reminder,
        }
    }

    fn set(self, s: &mut Settings, on: bool) {
        let o = &mut s.overlays;
        match self {
            Card::Objectives => s.overlay.objective_timers = on,
            Card::AramHealth => o.aram_health_timers = on,
            Card::Augments => o.augment_stats = on,
            Card::Benchmarking => o.benchmarking.enabled = on,
            Card::JunglePathing => o.jungle_pathing = on,
            Card::ItemValue => o.item_value_difference = on,
            Card::LoadingScreen => o.loading_screen = on,
            Card::MinimapTimers => s.overlay.camp_timers = on,
            Card::SkillOrder => o.skill_order = on,
            Card::Trinket => o.trinket_reminder = on,
        }
    }
}

impl SettingsPage {
    pub(super) fn overlays_tab(
        &mut self,
        open: Option<OverlayKind>,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let settings = self.state.read(cx).settings.clone();
        let mut cards = Vec::with_capacity(Card::ALL.len());
        for (i, card) in Card::ALL.into_iter().enumerate() {
            let element = match card.customize() {
                Some(kind) if open == Some(kind) => self.customize_panel(kind, &settings, cx),
                _ => self.card(i, card, &settings, cx),
            };
            cards.push(element);
        }
        // The cards only pick which overlays show; this switch turns them
        // all on or off. It is also in the App tab and the nav row, but a
        // player who sets up overlays here must see it, or every card reads
        // "Enabled" while nothing shows in game.
        let mut rows = vec![self.toggle_row(
            "settings-overlays-master",
            "Enable overlays",
            "Show the overlays below over League of Legends while you are in a game. Run \
             the game in Borderless or Windowed mode: nothing can draw over Fullscreen.",
            settings.overlay.enabled,
            |s, on| s.overlay.enabled = on,
        )];
        if offer_reader::permission_missing() {
            rows.push(row(
                "Screen Recording permission",
                "Riftlight reads augment names, Arena items and your exact CS from the screen. \
                 Allow it in System Settings, then restart Riftlight. If Riftlight is already \
                 on in that list, remove it with the minus button and add it again: macOS \
                 forgets the permission after an update.",
                soft_button("settings-screen-recording", "Open System Settings")
                    .on_click(|_, _, cx| offer_reader::open_permission_settings(cx)),
            ));
        }
        vec![
            group(rows).into_any_element(),
            div()
                .flex()
                .flex_wrap()
                .gap(px(16.))
                .children(cards)
                .into_any_element(),
        ]
    }

    fn card(
        &self,
        index: usize,
        card: Card,
        settings: &Settings,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let on = card.enabled(settings);
        let state = self.state.clone();
        let switch = div()
            .id(("overlay-enable", index))
            .flex_1()
            .h(theme::CONTROL_HEIGHT)
            .flex()
            .items_center()
            .justify_center()
            .rounded(theme::RADIUS_SMALL)
            .text_size(theme::TAB)
            .font_weight(theme::SEMIBOLD)
            .cursor_pointer()
            .map(|d| {
                if on {
                    d.bg(theme::ENABLED_FILL)
                        .text_color(theme::ONLINE)
                        .hover(|s| s.bg(theme::mix(theme::ENABLED_FILL, theme::ONLINE, 0.1)))
                        .child("Enabled")
                } else {
                    d.bg(theme::SHADE6)
                        .text_color(theme::SHADE1)
                        .hover(|s| s.bg(theme::SHADE5))
                        .child("Disabled")
                }
            })
            .on_click(move |_, _, cx| {
                state.update(cx, |s, cx| s.update_settings(|st| card.set(st, !on), cx))
            });
        let customize = card.customize().map(|kind| {
            let state = self.state.clone();
            div()
                .id(("overlay-customize", index))
                .flex_1()
                .h(theme::CONTROL_HEIGHT)
                .flex()
                .items_center()
                .justify_center()
                .rounded(theme::RADIUS_SMALL)
                .bg(theme::hex(0x242A2B))
                .text_size(theme::TAB)
                .font_weight(theme::SEMIBOLD)
                .text_color(theme::SHADE1)
                .cursor_pointer()
                .hover(|s| s.bg(theme::SHADE5).text_color(theme::TEXT))
                .on_click(move |_, _, cx| {
                    state.update(cx, |s, cx| {
                        s.set_modal(Some(Modal::Settings(SettingsTab::Overlay(kind))), cx)
                    })
                })
                .child("Customize")
        });
        div()
            .w(px(CARD_WIDTH))
            .h(px(CARD_HEIGHT))
            .flex()
            .flex_col()
            .rounded(theme::RADIUS_CARD)
            .bg(theme::hex(0x0E1415))
            .overflow_hidden()
            .child(preview(card, self.state.read(cx)))
            .child(
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .justify_between()
                    .px(px(12.))
                    .pt(px(14.))
                    .pb(px(11.))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(6.))
                            .child(
                                div()
                                    .text_size(theme::HEADING)
                                    .font_weight(theme::SEMIBOLD)
                                    .child(card.title()),
                            )
                            .child(
                                div()
                                    .text_size(theme::LABEL)
                                    .font_weight(theme::MEDIUM)
                                    .line_height(px(16.))
                                    .text_color(theme::SHADE2)
                                    .child(card.description()),
                            ),
                    )
                    .child(div().flex().gap(px(8.)).child(switch).children(customize)),
            )
            .into_any_element()
    }

    /// The options of one overlay, drawn in place of its card.
    fn customize_panel(
        &self,
        kind: OverlayKind,
        settings: &Settings,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (title, rows): (&str, Vec<AnyElement>) = match kind {
            OverlayKind::ObjectiveNotifications => (
                Card::Objectives.title(),
                self.objective_options(settings, cx),
            ),
            OverlayKind::Benchmarking => (
                Card::Benchmarking.title(),
                self.benchmarking_options(settings, cx),
            ),
            OverlayKind::JunglePathing => (
                Card::JunglePathing.title(),
                vec![
                    option_row(
                        "Display Mode",
                        self.dropdown(
                            Menu::JungleDisplay,
                            162.,
                            display_label(settings.overlays.jungle_pathing_mode).into(),
                            DISPLAY_MODES
                                .iter()
                                .map(|m| display_label(*m).into())
                                .collect(),
                            DISPLAY_MODES
                                .iter()
                                .position(|m| *m == settings.overlays.jungle_pathing_mode),
                            |s, i| {
                                if let Some(m) = DISPLAY_MODES.get(i) {
                                    s.overlays.jungle_pathing_mode = *m;
                                }
                            },
                            cx,
                        ),
                    )
                    .into_any_element(),
                ],
            ),
            OverlayKind::MinimapTimers => (
                Card::MinimapTimers.title(),
                vec![
                    self.option_toggle(
                        "overlay-minimap-always",
                        "Always Visible",
                        settings.overlays.minimap_timers_always_visible,
                        |s, on| s.overlays.minimap_timers_always_visible = on,
                    )
                    .into_any_element(),
                ],
            ),
            OverlayKind::SkillOrder => (
                Card::SkillOrder.title(),
                vec![
                    option_row(
                        "Display Mode",
                        self.dropdown(
                            Menu::SkillOrderMode,
                            116.,
                            skill_mode_label(settings.overlays.skill_order_mode).into(),
                            SKILL_MODES
                                .iter()
                                .map(|m| skill_mode_label(*m).into())
                                .collect(),
                            SKILL_MODES
                                .iter()
                                .position(|m| *m == settings.overlays.skill_order_mode),
                            |s, i| {
                                if let Some(m) = SKILL_MODES.get(i) {
                                    s.overlays.skill_order_mode = *m;
                                }
                            },
                            cx,
                        ),
                    )
                    .into_any_element(),
                ],
            ),
        };
        let state = self.state.clone();
        let close = div()
            .id("overlay-customize-close")
            .size(px(32.))
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .rounded(theme::RADIUS_SMALL)
            .bg(theme::SHADE6)
            .cursor_pointer()
            .hover(|s| s.bg(theme::SHADE5))
            .on_click(move |_, _, cx| {
                state.update(cx, |s, cx| {
                    s.set_modal(Some(Modal::Settings(SettingsTab::Overlays)), cx)
                })
            })
            .child(icon(
                icons::CLOSE,
                px(12.),
                theme::alpha(theme::SHADE1, 0.85),
            ));
        div()
            .w(px(CARD_WIDTH))
            .min_h(px(CARD_HEIGHT))
            .flex()
            .flex_col()
            .gap(px(10.))
            .p(px(12.))
            .rounded(theme::RADIUS_CARD)
            .bg(theme::SHADE8)
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .mb(px(2.))
                    .child(
                        div()
                            .text_size(theme::HEADING)
                            .font_weight(theme::SEMIBOLD)
                            .child(title),
                    )
                    .child(close),
            )
            .children(rows)
            .into_any_element()
    }

    fn objective_options(&self, settings: &Settings, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let o = &settings.overlays.objective_notifications;
        let mut rows = vec![
            option_row(
                "Size",
                self.dropdown(
                    Menu::ObjectiveSize,
                    112.,
                    size_label(o.size).into(),
                    SIZES.iter().map(|s| size_label(*s).into()).collect(),
                    SIZES.iter().position(|s| *s == o.size),
                    |s, i| {
                        if let Some(size) = SIZES.get(i) {
                            s.overlays.objective_notifications.size = *size;
                        }
                    },
                    cx,
                ),
            )
            .into_any_element(),
            option_row(
                "Duration",
                stepper(
                    "overlay-duration",
                    o.show_secs,
                    112.,
                    &self.state,
                    Rc::new(|s: &mut Settings, up: bool| {
                        let d = &mut s.overlays.objective_notifications.show_secs;
                        *d = step(*d, up, 1, DURATION_RANGE);
                    }),
                ),
            )
            .into_any_element(),
            div()
                .h(px(1.))
                .my(px(2.))
                .bg(theme::hex(0x26292F))
                .into_any_element(),
            div()
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(
                    div()
                        .text_size(theme::TAB)
                        .text_color(theme::SHADE1)
                        .child("Reminder timings"),
                )
                .child(
                    div()
                        .text_size(theme::META)
                        .text_color(theme::SHADE2)
                        .child("Before the objective spawns"),
                )
                .into_any_element(),
        ];
        let count = o.reminders_secs.len();
        for (i, secs) in o.reminders_secs.iter().copied().enumerate() {
            let state = self.state.clone();
            rows.push(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .child(stepper(
                        ("overlay-reminder", i),
                        secs,
                        232.,
                        &self.state,
                        Rc::new(move |s: &mut Settings, up: bool| {
                            if let Some(r) =
                                s.overlays.objective_notifications.reminders_secs.get_mut(i)
                            {
                                *r = step(*r, up, REMINDER_STEP, REMINDER_RANGE);
                            }
                        }),
                    ))
                    .child(
                        div()
                            .id(("overlay-reminder-remove", i))
                            .size(px(20.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(4.))
                            .when(count > 1, |d| {
                                d.cursor_pointer().hover(|s| s.bg(theme::SHADE6)).on_click(
                                    move |_, _, cx| {
                                        state.update(cx, |s, cx| {
                                            s.update_settings(
                                                |st| {
                                                    let list = &mut st
                                                        .overlays
                                                        .objective_notifications
                                                        .reminders_secs;
                                                    if list.len() > 1 && i < list.len() {
                                                        list.remove(i);
                                                    }
                                                },
                                                cx,
                                            )
                                        })
                                    },
                                )
                            })
                            .child(icon(
                                icons::CLOSE,
                                px(11.),
                                if count > 1 {
                                    theme::SHADE2
                                } else {
                                    theme::alpha(theme::SHADE2, 0.35)
                                },
                            )),
                    )
                    .into_any_element(),
            );
        }
        let state = self.state.clone();
        let can_add = count < MAX_REMINDERS;
        rows.push(
            div()
                .id("overlay-reminder-add")
                .h(px(28.))
                .flex()
                .items_center()
                .justify_center()
                .gap(px(4.))
                .rounded(px(4.))
                .text_size(theme::META)
                .font_weight(theme::MEDIUM)
                .map(|d| {
                    if can_add {
                        d.text_color(theme::SHADE2)
                            .cursor_pointer()
                            .hover(|s| s.bg(theme::SHADE6).text_color(theme::TEXT))
                            .on_click(move |_, _, cx| {
                                state.update(cx, |s, cx| {
                                    s.update_settings(
                                        |st| {
                                            let list = &mut st
                                                .overlays
                                                .objective_notifications
                                                .reminders_secs;
                                            let next = list
                                                .iter()
                                                .max()
                                                .map_or(60, |m| m + 30)
                                                .min(REMINDER_RANGE.1);
                                            list.push(next);
                                        },
                                        cx,
                                    )
                                })
                            })
                    } else {
                        d.text_color(theme::SHADE4)
                    }
                })
                .child(icon(
                    icons::PLUS,
                    px(12.),
                    if can_add {
                        theme::SHADE2
                    } else {
                        theme::SHADE4
                    },
                ))
                .child(if can_add {
                    "Add reminder"
                } else {
                    "Up to 5 reminders"
                })
                .into_any_element(),
        );
        rows
    }

    fn benchmarking_options(&self, settings: &Settings, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let b = &settings.overlays.benchmarking;
        let mut rows = vec![
            option_row(
                "Display Mode",
                self.dropdown(
                    Menu::BenchmarkDisplay,
                    162.,
                    display_label(b.display_mode).into(),
                    DISPLAY_MODES
                        .iter()
                        .map(|m| display_label(*m).into())
                        .collect(),
                    DISPLAY_MODES.iter().position(|m| *m == b.display_mode),
                    |s, i| {
                        if let Some(m) = DISPLAY_MODES.get(i) {
                            s.overlays.benchmarking.display_mode = *m;
                        }
                    },
                    cx,
                ),
            )
            .into_any_element(),
            option_row(
                "Division",
                self.dropdown(
                    Menu::BenchmarkDivision,
                    116.,
                    b.division.label().into(),
                    BenchmarkDivision::ALL
                        .iter()
                        .map(|d| d.label().into())
                        .collect(),
                    BenchmarkDivision::ALL.iter().position(|d| *d == b.division),
                    |s, i| {
                        if let Some(d) = BenchmarkDivision::ALL.get(i) {
                            s.overlays.benchmarking.division = *d;
                        }
                    },
                    cx,
                ),
            )
            .into_any_element(),
        ];
        let toggles: [(&'static str, &'static str, bool, Apply); 6] = [
            (
                "overlay-bench-always",
                "Always Visible",
                b.always_visible,
                |s, on| s.overlays.benchmarking.always_visible = on,
            ),
            ("overlay-bench-kda", "KDA", b.kda, |s, on| {
                s.overlays.benchmarking.kda = on
            }),
            (
                "overlay-bench-cs",
                "CS per Minute",
                b.cs_per_minute,
                |s, on| s.overlays.benchmarking.cs_per_minute = on,
            ),
            (
                "overlay-bench-gold",
                "Gold per Minute",
                b.gold_per_minute,
                |s, on| s.overlays.benchmarking.gold_per_minute = on,
            ),
            (
                "overlay-bench-kp",
                "Kill Participation",
                b.kill_participation,
                |s, on| s.overlays.benchmarking.kill_participation = on,
            ),
            (
                "overlay-bench-level",
                "Champion Level",
                b.champion_level,
                |s, on| s.overlays.benchmarking.champion_level = on,
            ),
        ];
        let mut list = div().flex().flex_col().gap(px(6.));
        for (id, label, on, apply) in toggles {
            list = list.child(self.option_toggle(id, label, on, apply));
        }
        rows.push(list.into_any_element());
        rows
    }

    fn option_toggle(
        &self,
        id: &'static str,
        label: &'static str,
        on: bool,
        apply: fn(&mut Settings, bool),
    ) -> Div {
        let state = self.state.clone();
        div()
            .flex()
            .items_center()
            .justify_between()
            .h(px(22.))
            .child(
                div()
                    .text_size(theme::TAB)
                    .text_color(theme::SHADE1)
                    .child(label),
            )
            .child(toggle(id, on, move |on, _, cx| {
                state.update(cx, |s, cx| s.update_settings(|st| apply(st, on), cx))
            }))
    }
}

const DISPLAY_MODES: [DisplayMode; 2] = [DisplayMode::Full, DisplayMode::Compact];
const SKILL_MODES: [SkillOrderMode; 2] = [SkillOrderMode::Static, SkillOrderMode::OnLevelUp];
const SIZES: [OverlaySize; 3] = [OverlaySize::Small, OverlaySize::Medium, OverlaySize::Large];

fn display_label(mode: DisplayMode) -> &'static str {
    match mode {
        DisplayMode::Full => "Full",
        DisplayMode::Compact => "Compact",
    }
}

fn skill_mode_label(mode: SkillOrderMode) -> &'static str {
    match mode {
        SkillOrderMode::Static => "Static",
        SkillOrderMode::OnLevelUp => "On Level Up",
    }
}

fn size_label(size: OverlaySize) -> &'static str {
    match size {
        OverlaySize::Small => "Small",
        OverlaySize::Medium => "Medium",
        OverlaySize::Large => "Large",
    }
}

/// `value` one `step` up or down, kept in `range`.
fn step(value: u32, up: bool, step: u32, range: (u32, u32)) -> u32 {
    let next = if up {
        value.saturating_add(step)
    } else {
        value.saturating_sub(step)
    };
    next.clamp(range.0, range.1)
}

/// A label on the left, a control on the right.
fn option_row(label: &'static str, control: impl IntoElement) -> Div {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(8.))
        .child(
            div()
                .text_size(theme::TAB)
                .text_color(theme::SHADE1)
                .child(label),
        )
        .child(control)
}

/// A seconds field with up and down steps: the value, an "S" unit and two
/// carets. `apply` gets `true` for up.
fn stepper(
    id: impl Into<gpui::ElementId>,
    value: u32,
    width: f32,
    state: &gpui::Entity<AppState>,
    apply: StepFn,
) -> Stateful<Div> {
    let id = id.into();
    let caret = |up: bool| {
        let state = state.clone();
        let apply = apply.clone();
        div()
            .id(if up { "up" } else { "down" })
            .w(px(18.))
            .h(px(15.))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(3.))
            .cursor_pointer()
            .hover(|s| s.bg(theme::SHADE5))
            .on_click(move |_, _: &mut Window, cx: &mut App| {
                let apply = apply.clone();
                state.update(cx, |s, cx| s.update_settings(|st| apply(st, up), cx))
            })
            .child(icon(
                if up {
                    icons::CARET_UP
                } else {
                    icons::CARET_DOWN
                },
                px(10.),
                theme::alpha(theme::SHADE2, 0.9),
            ))
    };
    div()
        .id(id)
        .w(px(width))
        .h(theme::CONTROL_HEIGHT)
        .flex()
        .flex_none()
        .items_center()
        .gap(px(8.))
        .pl(px(12.))
        .pr(px(4.))
        .rounded(theme::RADIUS_SMALL)
        .border_1()
        .border_color(theme::SHADE5)
        .bg(theme::SHADE6)
        .child(
            div()
                .flex_1()
                .text_size(theme::SECTION)
                .font_weight(theme::MEDIUM)
                .child(SharedString::from(value.to_string())),
        )
        .child(
            div()
                .text_size(theme::META)
                .text_color(theme::SHADE2)
                .child("S"),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .border_l_1()
                .border_color(theme::SHADE5)
                .pl(px(3.))
                .child(caret(true))
                .child(caret(false)),
        )
}

// ---------------------------------------------------------------- previews

/// The 290x186 picture at the top of a card.
fn preview(card: Card, state: &AppState) -> Div {
    let base = div()
        .relative()
        .w_full()
        .h(px(PREVIEW_HEIGHT))
        .flex_none()
        .rounded_t(theme::RADIUS_CARD)
        .overflow_hidden()
        .bg(gpui::linear_gradient(
            160.,
            gpui::linear_color_stop(theme::hex(0x2B4434), 0.),
            gpui::linear_color_stop(theme::hex(0x13201A), 1.),
        ));
    let panel = || {
        div()
            .rounded(px(6.))
            .bg(theme::alpha(theme::SHADE10, 0.78))
            .border_1()
            .border_color(theme::alpha(theme::SHADE0, 0.12))
    };
    let center = |d: Div| d.size_full().flex().items_center().justify_center();
    match card {
        Card::Objectives => base.child(
            center(div())
                .flex_col()
                .gap(px(10.))
                .child(timer_pill("Baron", "59s", theme::AP))
                .child(timer_pill("Dragon", "57s", theme::ACCENT)),
        ),
        Card::AramHealth => base
            .bg(gpui::linear_gradient(
                160.,
                gpui::linear_color_stop(theme::hex(0x24406A), 0.),
                gpui::linear_color_stop(theme::hex(0x101B30), 1.),
            ))
            .child(
                center(div()).child(
                    div()
                        .size(px(76.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_full()
                        .border_4()
                        .border_color(theme::TURQ)
                        .bg(theme::alpha(theme::SHADE10, 0.6))
                        .text_size(px(28.))
                        .font_weight(theme::BOLD)
                        .child("95"),
                ),
            ),
        Card::Augments => base
            .bg(gpui::linear_gradient(
                160.,
                gpui::linear_color_stop(theme::hex(0x4A3A5C), 0.),
                gpui::linear_color_stop(theme::hex(0x1C1626), 1.),
            ))
            .child(
                center(div()).child(
                    panel()
                        .w(px(170.))
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap(px(6.))
                        .py(px(10.))
                        .child(
                            div()
                                .text_size(theme::CAPTION)
                                .font_weight(theme::BOLD)
                                .text_color(theme::SHADE1)
                                .child("AUGMENT TIER"),
                        )
                        .child(
                            div()
                                .size(px(30.))
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded(px(6.))
                                .bg(theme::TIER_1)
                                .text_size(theme::HEADING)
                                .font_weight(theme::BOLD)
                                .text_color(theme::SHADE10)
                                .child("S"),
                        ),
                ),
            ),
        Card::Benchmarking => base.child(
            center(div()).child(
                panel()
                    .w(px(200.))
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .p(px(10.))
                    .child(bench_line("CS/min", "7.4", "+0.9"))
                    .child(bench_line("Gold/min", "412", "+38"))
                    .child(bench_line("KDA", "3.2", "+0.6")),
            ),
        ),
        Card::JunglePathing => {
            let camps = [
                (40., 120.),
                (80., 90.),
                (128., 104.),
                (170., 70.),
                (214., 86.),
            ];
            let mut d = base.bg(gpui::linear_gradient(
                160.,
                gpui::linear_color_stop(theme::hex(0x3A2F4A), 0.),
                gpui::linear_color_stop(theme::hex(0x151320), 1.),
            ));
            for (i, (x, y)) in camps.into_iter().enumerate() {
                d = d.child(
                    div()
                        .absolute()
                        .left(px(x))
                        .top(px(y))
                        .size(px(30.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_full()
                        .bg(theme::alpha(theme::RED, 0.85))
                        .border_2()
                        .border_color(theme::alpha(theme::SHADE0, 0.5))
                        .text_size(theme::LABEL)
                        .font_weight(theme::BOLD)
                        .child(SharedString::from((i + 1).to_string())),
                );
            }
            d
        }
        Card::ItemValue => {
            let items = [3031, 3078, 3089, 3157, 6672, 3071];
            base.child(
                center(div())
                    .flex_col()
                    .gap(px(10.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(14.))
                            .child(gold_value("20,125", theme::BLUE))
                            .child(
                                div()
                                    .text_size(theme::META)
                                    .font_weight(theme::BOLD)
                                    .text_color(theme::SHADE2)
                                    .child("vs"),
                            )
                            .child(gold_value("23,950", theme::RED)),
                    )
                    .child(
                        div()
                            .flex()
                            .gap(px(4.))
                            .children(items.map(|id| item_icon(state.item_image(id), px(28.)))),
                    ),
            )
        }
        Card::LoadingScreen => {
            let champions = [103_i64, 222, 64];
            base.child(center(div()).gap(px(8.)).children(champions.map(|id| {
                panel()
                    .w(px(64.))
                    .h(px(118.))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(6.))
                    .pt(px(10.))
                    .child(champion_icon(
                        state.champion_image(id),
                        state.champion_name(id).unwrap_or("Champion"),
                        px(40.),
                    ))
                    .child(div().w(px(40.)).h(px(4.)).rounded(px(2.)).bg(theme::SHADE4))
                    .child(div().w(px(30.)).h(px(4.)).rounded(px(2.)).bg(theme::SHADE5))
                    .child(div().w(px(36.)).h(px(4.)).rounded(px(2.)).bg(theme::WIN))
            })))
        }
        Card::MinimapTimers => base.child(
            center(div()).child(
                div()
                    .relative()
                    .size(px(130.))
                    .rounded(px(4.))
                    .border_2()
                    .border_color(theme::alpha(theme::ACCENT, 0.6))
                    .bg(theme::hex(0x1E3326))
                    .child(map_timer(18., 70., "1:30"))
                    .child(map_timer(70., 20., "45"))
                    .child(
                        div()
                            .absolute()
                            .left(px(44.))
                            .top(px(44.))
                            .size(px(36.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded_full()
                            .border_2()
                            .border_color(theme::LOSS)
                            .bg(theme::alpha(theme::SHADE10, 0.8))
                            .text_size(theme::SECTION)
                            .font_weight(theme::BOLD)
                            .child("95"),
                    ),
            ),
        ),
        Card::SkillOrder => base.child(
            center(div()).gap(px(10.)).children(
                [
                    ("Q", theme::KEY_Q, false),
                    ("W", theme::KEY_W, true),
                    ("E", theme::KEY_E, false),
                ]
                .map(|(key, color, next)| {
                    div()
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap(px(6.))
                        .child(icon(
                            icons::CARET_UP,
                            px(22.),
                            if next { theme::ACCENT } else { theme::SHADE4 },
                        ))
                        .child(
                            div()
                                .size(px(48.))
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded(px(6.))
                                .border_2()
                                .border_color(if next { theme::ACCENT } else { theme::SHADE4 })
                                .bg(theme::alpha(theme::SHADE10, 0.75))
                                .text_size(theme::TITLE)
                                .font_weight(theme::BOLD)
                                .text_color(color)
                                .child(key),
                        )
                }),
            ),
        ),
        Card::Trinket => base.child(
            center(div())
                .flex_col()
                .gap(px(6.))
                .child(icon(icons::CARET_DOWN, px(24.), theme::ACCENT))
                .child(
                    div()
                        .rounded(px(6.))
                        .border_2()
                        .border_color(theme::ACCENT)
                        .child(item_icon(state.item_image(3340), px(48.))),
                ),
        ),
    }
}

/// "Baron 59s" timer row.
fn timer_pill(name: &'static str, time: &'static str, color: gpui::Rgba) -> Div {
    div()
        .w(px(190.))
        .h(px(40.))
        .flex()
        .items_center()
        .gap(px(10.))
        .px(px(12.))
        .rounded(px(6.))
        .bg(theme::alpha(theme::SHADE10, 0.8))
        .border_1()
        .border_color(theme::alpha(theme::SHADE0, 0.12))
        .child(div().size(px(18.)).rounded_full().bg(color))
        .child(
            div()
                .flex_1()
                .text_size(theme::SECTION)
                .font_weight(theme::MEDIUM)
                .child(name),
        )
        .child(
            div()
                .text_size(theme::SECTION)
                .font_weight(theme::BOLD)
                .child(time),
        )
}

/// "CS/min 7.4 +0.9" benchmark line.
fn bench_line(label: &'static str, value: &'static str, delta: &'static str) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(8.))
        .child(
            div()
                .flex_1()
                .text_size(theme::META)
                .font_weight(theme::SEMIBOLD)
                .text_color(theme::SHADE1)
                .child(label),
        )
        .child(
            div()
                .text_size(theme::LABEL)
                .font_weight(theme::BOLD)
                .child(value),
        )
        .child(
            div()
                .px(px(4.))
                .rounded(px(3.))
                .bg(theme::alpha(theme::WIN, 0.18))
                .text_size(theme::CAPTION)
                .font_weight(theme::BOLD)
                .text_color(theme::WIN)
                .child(delta),
        )
}

/// A team's item gold value.
fn gold_value(text: &'static str, color: gpui::Rgba) -> Div {
    div()
        .px(px(8.))
        .py(px(3.))
        .rounded(px(4.))
        .bg(theme::alpha(theme::SHADE10, 0.7))
        .text_size(theme::SECTION)
        .font_weight(theme::BOLD)
        .text_color(color)
        .child(text)
}

/// A small camp timer on the minimap preview.
fn map_timer(x: f32, y: f32, text: &'static str) -> Div {
    div()
        .absolute()
        .left(px(x))
        .top(px(y))
        .px(px(4.))
        .rounded(px(3.))
        .bg(theme::alpha(theme::SHADE10, 0.8))
        .text_size(theme::CAPTION)
        .font_weight(theme::BOLD)
        .text_color(theme::YELLOW)
        .child(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_stay_in_range() {
        assert_eq!(step(10, true, 1, DURATION_RANGE), 11);
        assert_eq!(step(3, false, 1, DURATION_RANGE), 3);
        assert_eq!(step(30, true, 1, DURATION_RANGE), 30);
        assert_eq!(step(10, false, REMINDER_STEP, REMINDER_RANGE), 10);
    }

    #[test]
    fn every_card_switch_round_trips() {
        for card in Card::ALL {
            let mut settings = Settings::default();
            card.set(&mut settings, false);
            assert!(!card.enabled(&settings), "{}", card.title());
            card.set(&mut settings, true);
            assert!(card.enabled(&settings), "{}", card.title());
        }
    }
}
