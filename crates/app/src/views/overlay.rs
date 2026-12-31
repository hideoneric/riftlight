//! Root view of an overlay window (see `crate::overlay` for opening and
//! closing them). Every widget but the timer panel is drawn by
//! `crate::views::overlay_widgets`; this file draws the timer panel.
//!
//! Timer panel layout (docs/UI_REFERENCE.md, "Overlays and timers"): one
//! translucent panel filling the window with a header line and up to two
//! sections.
//!
//! - The header shows a small "RIFTLIGHT" label and the game clock. It is
//!   the window's drag handle (`Window::start_window_move` on Wayland and
//!   X11, a caption area on Windows). A close button turns both timer
//!   settings off, which makes the shell close the window.
//! - "Objectives" lists dragon or Elder, Baron, Herald, Voidgrubs and
//!   Atakhan until they are gone for the game, plus inhibitors while they
//!   respawn. Countdowns turn yellow under 30 s. When a timer reaches 0 the
//!   row shows "Up" in the win color for 10 s. After that a monster that is
//!   still alive shows a gray "Up" and an inhibitor row disappears.
//! - "Camp timers" follows the reference camp panel: a summary row with the
//!   next camp to respawn, a divider, then one row per camp with its name,
//!   countdown and respawn time ("--" when no timer runs). Click an idle row
//!   when the camp dies to start its timer; click a running row to reset it.
//! - A section is hidden when its setting is off or it has nothing to show;
//!   both are hidden off Summoner's Rift.
//!
//! Countdowns use the game clock from the latest Live Client Data snapshot.
//! The engine polls once per second, so every snapshot re-renders the view
//! and the clock stops while the game is paused.

use std::collections::HashMap;

use gpui::{
    AnyElement, Context, Entity, IntoElement, MouseButton, Render, Subscription, Window,
    WindowControlArea, div, image_cache, prelude::*, px, retain_all,
};
use rl_engine::Command;
use rl_engine::live_client::models::Team;
use rl_engine::live_client::timers::Seconds;
use rl_engine::live_client::{CampKind, CampTimer, ObjectiveKind, ObjectiveTimer, TimerState};
use rl_engine::settings::OverlaySettings;

use crate::assets::icons;
use crate::components::{empty_state, icon, icon_button, scroll_container, tabular, tooltip};
use crate::overlay::mouse;
use crate::state::{AppState, Commands, LiveUpdated};
use crate::theme;
use crate::views::overlay_widgets::{Widget, render};

/// How long a timer that reached 0 stays highlighted as "Up".
const UP_HIGHLIGHT: Seconds = 10.0;

/// Countdowns at or under this many seconds turn yellow.
const SOON: Seconds = 30.0;

/// `gameData.mapNumber` of Summoner's Rift. Camp timings only apply there.
const SUMMONERS_RIFT: u32 = 11;

/// Height of an objective row.
const ROW_HEIGHT: gpui::Pixels = px(32.);

/// Height of a camp row. The reference panel uses 40px rows; the overlay
/// window is 380px tall, so rows are tighter to fit objectives and all
/// seven camps.
const CAMP_ROW_HEIGHT: gpui::Pixels = px(30.);
/// Rows the panel has room for in the objectives section: every epic monster.
/// Inhibitors come on top and make it scroll.
const OBJECTIVE_ROWS: usize = 5;

/// Width of the camp panel's time and respawn columns.
const CAMP_COLUMN: gpui::Pixels = px(64.);

/// Width of the countdown column, enough for "88:88" in `theme::TITLE`.
const COUNTDOWN_WIDTH: gpui::Pixels = px(68.);

/// Identifies one objective timer across snapshots. Inhibitors need the
/// owner as well; for monsters `team_side` is the last killer and changes.
type TimerKey = (ObjectiveKind, Option<Team>);

/// Root view of an overlay window.
pub struct OverlayView {
    state: Entity<AppState>,
    widget: Widget,
    /// The mouse is over the window (shows the benchmark box controls).
    hovered: bool,
    _observe: Subscription,
    _live: Subscription,
    /// Game time at which each objective was last due to (re)spawn, so a
    /// timer that just reached 0 can stay highlighted after the tracker
    /// reports the objective as alive.
    due: HashMap<TimerKey, Seconds>,
    /// Game time of the last rendered snapshot, to notice a new game.
    last_game_time: Option<Seconds>,
}

impl OverlayView {
    /// Creates the view of `widget`. Called by `crate::overlay::sync`.
    pub fn new(state: Entity<AppState>, widget: Widget, cx: &mut Context<Self>) -> Self {
        let _observe = cx.observe(&state, |_, _, cx| cx.notify());
        let _live = cx.subscribe(&state, |_, _, _: &LiveUpdated, cx| cx.notify());
        Self {
            state,
            widget,
            hovered: false,
            _observe,
            _live,
            due: HashMap::new(),
            last_game_time: None,
        }
    }

    /// Records when each pending objective is due and forgets the record
    /// when a new game starts (the clock went backwards).
    fn track(&mut self, objectives: &[ObjectiveTimer], now: Seconds) {
        if self.last_game_time.is_some_and(|last| now + 1.0 < last) {
            self.due.clear();
        }
        self.last_game_time = Some(now);
        for timer in objectives {
            if let TimerState::NotSpawned { spawns_at: at } | TimerState::Respawning { at } =
                timer.state
            {
                self.due.insert(timer_key(timer), at);
            }
        }
    }

    fn reset(&mut self) {
        self.due.clear();
        self.last_game_time = None;
    }
}

impl Render for OverlayView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        mouse::clear_controls(window, cx);
        // Own image caches: the window's images are freed when it closes,
        // instead of staying in gpui's default cache for the app's life.
        // `retain_all` holds `img()` images, the scope `sized_img()` ones.
        image_cache(retain_all("overlay-images"))
            .size_full()
            .child(crate::sized_image::scope(
                "overlay-sized-images",
                self.content(cx),
            ))
    }
}

impl OverlayView {
    fn content(&mut self, cx: &mut Context<Self>) -> AnyElement {
        if self.widget != Widget::Timers {
            let state = self.state.read(cx);
            let unlocked = state.overlay_ui.unlocked;
            let body = render(self.widget, state, &self.state, self.hovered);
            return div()
                .id("overlay-widget")
                .size_full()
                .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                    this.hovered = *hovered;
                    cx.notify();
                }))
                .when(unlocked, |d| {
                    d.on_mouse_down(MouseButton::Left, |_, window, _| window.start_window_move())
                })
                .child(body)
                .into_any_element();
        }
        let close = cx.listener(|this, _, _, cx| {
            this.state.update(cx, |state, cx| {
                state.update_settings(
                    |s| {
                        s.overlay.objective_timers = false;
                        s.overlay.camp_timers = false;
                    },
                    cx,
                );
            });
        });

        let state = self.state.read(cx);
        let settings = &state.settings.overlay;
        let Some(live) = &state.live_game else {
            self.reset();
            return panel(
                header(None, close),
                empty_state("Waiting for a game"),
                false,
            )
            .into_any_element();
        };

        let game = &live.data.game_data;
        let now = game.game_time;
        self.track(&live.objectives, now);

        let objective_rows: Vec<_> = if settings.objective_timers {
            live.objectives
                .iter()
                .filter_map(|timer| {
                    let due = self.due.get(&timer_key(timer)).copied();
                    objective_countdown(timer, now, due).map(|c| objective_row(timer, c))
                })
                .collect()
        } else {
            Vec::new()
        };
        let scrolls = objective_rows.len() > OBJECTIVE_ROWS;
        let show_camps = settings.camp_timers && game.map_number == SUMMONERS_RIFT;

        let body = if !settings.objective_timers && !settings.camp_timers {
            empty_state("Timers are off in Settings")
        } else if objective_rows.is_empty() && !show_camps {
            empty_state("No timers right now")
        } else {
            let mut body = div().flex().flex_col().gap(theme::SPACE_3);
            if !objective_rows.is_empty() {
                body = body.child(section("Objectives").children(objective_rows));
            }
            if show_camps {
                body = body.child(camp_section(&live.camps, now, &state.commands));
            }
            body
        };

        panel(header(Some(now), close), body, scrolls).into_any_element()
    }
}

// ---------------------------------------------------------------- logic

/// What a countdown cell shows.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Countdown {
    /// Seconds left.
    Time(Seconds),
    /// Reached 0 within the last [`UP_HIGHLIGHT`] seconds.
    JustUp,
    /// Alive for a while.
    Up,
}

fn timer_key(timer: &ObjectiveTimer) -> TimerKey {
    match timer.kind {
        ObjectiveKind::Inhibitor { .. } => (timer.kind, timer.team_side),
        kind => (kind, None),
    }
}

/// What to show for an objective, or `None` to hide its row. `due` is the
/// last known (re)spawn time of this timer.
fn objective_countdown(
    timer: &ObjectiveTimer,
    now: Seconds,
    due: Option<Seconds>,
) -> Option<Countdown> {
    match timer.state {
        TimerState::Gone => None,
        TimerState::NotSpawned { .. } | TimerState::Respawning { .. } => {
            match timer.remaining(now) {
                Some(left) if left > 0.0 => Some(Countdown::Time(left)),
                _ => Some(Countdown::JustUp),
            }
        }
        TimerState::Alive => {
            let since = due.map(|at| now - at);
            if since.is_some_and(|s| (0.0..UP_HIGHLIGHT).contains(&s)) {
                Some(Countdown::JustUp)
            } else if matches!(timer.kind, ObjectiveKind::Inhibitor { .. }) {
                None
            } else {
                Some(Countdown::Up)
            }
        }
    }
}

/// What to show for a running camp timer, or `None` once the camp has
/// been up longer than [`UP_HIGHLIGHT`] (it then counts as not running).
fn camp_countdown(timer: &CampTimer, now: Seconds) -> Option<Countdown> {
    let left = timer.remaining(now);
    if left > 0.0 {
        Some(Countdown::Time(left))
    } else if now - timer.respawns_at() < UP_HIGHLIGHT {
        Some(Countdown::JustUp)
    } else {
        None
    }
}

/// `m:ss`, rounding up so a timer reads "0:00" only when it is done.
fn format_clock(seconds: Seconds, round_up: bool) -> String {
    let seconds = seconds.max(0.0);
    let whole = if round_up {
        seconds.ceil()
    } else {
        seconds.floor()
    };
    // Game clocks stay far below u32::MAX seconds.
    let whole = whole as u32;
    format!("{}:{:02}", whole / 60, whole % 60)
}

// ---------------------------------------------------------------- elements

/// Height of the panel's window: the header, then the sections that are on.
pub fn panel_height(o: &OverlaySettings) -> f32 {
    // A section's title is 20px high. The camps have a summary and a divider.
    let objectives = 20.0 + OBJECTIVE_ROWS as f32 * f32::from(ROW_HEIGHT);
    let camps = 20.0 + 9.0 + (CampKind::ALL.len() + 1) as f32 * f32::from(CAMP_ROW_HEIGHT);
    let sections = match (o.objective_timers, o.camp_timers) {
        (true, true) => objectives + 12.0 + camps,
        (false, true) => camps,
        _ => objectives,
    };
    // The header, the border, the space under the body and a little to spare.
    36.0 + 2.0 + 12.0 + sections + 4.0
}

/// The translucent panel that fills the window. When it `scrolls`, its right
/// edge with the scrollbar takes the mouse, for the wheel and for drags.
fn panel(header: impl IntoElement, body: impl IntoElement, scrolls: bool) -> gpui::Div {
    div()
        .relative()
        .size_full()
        .flex()
        .flex_col()
        .overflow_hidden()
        .font_family(theme::FONT_FAMILY)
        .bg(theme::OVERLAY_BG)
        .border_1()
        .border_color(theme::OVERLAY_BORDER)
        .rounded(theme::RADIUS_INNER)
        .text_color(theme::TEXT)
        .child(header)
        .child(div().flex_1().min_h_0().child(scroll_container(
            "overlay-body",
            div().px(theme::SPACE_3).pb(theme::SPACE_3).child(body),
        )))
        .when(scrolls, |d| {
            d.child(
                div()
                    .absolute()
                    .top(px(36.))
                    .right_0()
                    .bottom_0()
                    .w(theme::SPACE_3)
                    .child(mouse::control()),
            )
        })
}

/// Header line: drag handle with label and game clock, then a close button
/// outside the drag area so clicks on it are not taken by a window move.
fn header(
    game_time: Option<Seconds>,
    on_close: impl Fn(&gpui::ClickEvent, &mut Window, &mut gpui::App) + 'static,
) -> gpui::Div {
    let drag = div()
        .flex_1()
        .h_full()
        .flex()
        .items_center()
        .gap(theme::SPACE_2)
        .window_control_area(WindowControlArea::Drag)
        .on_mouse_down(MouseButton::Left, |_, window, _| window.start_window_move())
        .child(icon(icons::LOGO, px(14.), theme::PRIMARY))
        .child(
            div()
                .text_size(theme::LABEL)
                .font_weight(theme::BOLD)
                .text_color(theme::TEXT)
                .child("RIFTLIGHT"),
        )
        .child(div().flex_1())
        .children(game_time.map(|t| {
            tabular(div())
                .text_size(theme::CAPTION)
                .font_weight(theme::MEDIUM)
                .text_color(theme::TEXT_SECONDARY)
                .child(format_clock(t, false))
        }))
        // gpui cannot move a window by its header on macOS, so clicks on it
        // go to the game there.
        .when(!cfg!(target_os = "macos"), |d| d.child(mouse::control()));

    div()
        .flex_none()
        .h(px(36.))
        .pl(theme::SPACE_3)
        .pr(theme::SPACE_2)
        .flex()
        .items_center()
        .gap(theme::SPACE_2)
        .child(drag)
        .child(
            icon_button("overlay-close", icons::CLOSE, px(20.))
                .on_click(on_close)
                .child(mouse::control()),
        )
}

/// A section: small uppercase title over its rows.
fn section(title: &'static str) -> gpui::Div {
    div().flex().flex_col().child(
        div()
            .pb(theme::SPACE_1)
            .text_size(theme::MICRO)
            .font_weight(theme::SEMIBOLD)
            .text_color(theme::TEXT_LABEL)
            .child(title.to_uppercase()),
    )
}

/// Large countdown cell, right aligned with tabular digits.
fn countdown_cell(countdown: Countdown) -> gpui::Div {
    let (text, color) = match countdown {
        Countdown::Time(left) if left <= SOON => (format_clock(left, true), theme::YELLOW),
        Countdown::Time(left) => (format_clock(left, true), theme::TEXT),
        Countdown::JustUp => ("Up".to_owned(), theme::WIN),
        Countdown::Up => ("Up".to_owned(), theme::TEXT_HINT),
    };
    tabular(div())
        .w(COUNTDOWN_WIDTH)
        .flex_none()
        .text_right()
        .text_size(theme::TITLE)
        .font_weight(theme::SEMIBOLD)
        .text_color(color)
        .child(text)
}

/// Team color for a side, or a neutral gray.
fn side_color(team: Option<Team>) -> gpui::Rgba {
    match team {
        Some(Team::Order) => theme::BLUE,
        Some(Team::Chaos) => theme::RED,
        _ => theme::TEXT_LABEL,
    }
}

/// 24px badge with the objective's initial, tinted by `team_side` (last
/// killer for monsters, owner for inhibitors). There are no objective
/// icons in the asset set, so this stands in for one.
fn objective_badge(timer: &ObjectiveTimer) -> gpui::Div {
    let letter = match timer.kind {
        ObjectiveKind::Dragon => "D",
        ObjectiveKind::Elder => "E",
        ObjectiveKind::Baron => "B",
        ObjectiveKind::Herald => "H",
        ObjectiveKind::Voidgrubs => "V",
        ObjectiveKind::Atakhan => "A",
        ObjectiveKind::Inhibitor { .. } => "I",
    };
    let color = side_color(timer.team_side);
    div()
        .size(px(24.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(theme::RADIUS_SMALL)
        .border_1()
        .border_color(color)
        .bg(theme::alpha(color, 0.18))
        .text_size(theme::CAPTION)
        .font_weight(theme::BOLD)
        .text_color(color)
        .child(letter)
}

fn objective_row(timer: &ObjectiveTimer, countdown: Countdown) -> gpui::Div {
    let label_color = if countdown == Countdown::Up {
        theme::TEXT_SECONDARY
    } else {
        theme::TEXT
    };
    div()
        .h(ROW_HEIGHT)
        .flex()
        .items_center()
        .gap(theme::SPACE_2)
        .child(objective_badge(timer))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_size(theme::META)
                .font_weight(theme::MEDIUM)
                .text_color(label_color)
                .child(timer.label.clone()),
        )
        .child(countdown_cell(countdown))
}

/// The camp timer panel: a summary row with the next camp to respawn, a
/// divider, then one row per camp (name, countdown, respawn time). Click an
/// idle row to start its timer when the camp dies; click a running row to
/// reset it.
fn camp_section(camps: &[CampTimer], now: Seconds, commands: &Commands) -> gpui::Div {
    let timers: Vec<(CampKind, Option<(&CampTimer, Countdown)>)> = CampKind::ALL
        .into_iter()
        .map(|kind| {
            let running = camps
                .iter()
                .find(|c| c.kind == kind)
                .and_then(|c| camp_countdown(c, now).map(|countdown| (c, countdown)));
            (kind, running)
        })
        .collect();

    let next = timers
        .iter()
        .filter_map(|(kind, running)| running.map(|(timer, c)| (*kind, timer, c)))
        .min_by(|a, b| a.1.respawns_at().total_cmp(&b.1.respawns_at()));
    let summary = match next {
        Some((kind, timer, countdown)) => camp_line(
            div()
                .text_size(theme::HEADING)
                .font_weight(theme::SEMIBOLD)
                .child(kind.label()),
            countdown_text(countdown, theme::HEADING),
            respawn_at(timer),
        ),
        None => camp_line(
            div()
                .text_size(theme::HEADING)
                .font_weight(theme::SEMIBOLD)
                .text_color(theme::TEXT_SECONDARY)
                .child("No camp timers"),
            idle_time(theme::HEADING),
            div(),
        ),
    };

    let rows = timers.into_iter().map(|(kind, running)| {
        let commands = commands.clone();
        let (name_color, time, at, hint) = match running {
            Some((timer, countdown)) => (
                theme::TEXT,
                countdown_text(countdown, theme::LABEL),
                respawn_at(timer),
                "Click to reset",
            ),
            None => (
                theme::TEXT_SECONDARY,
                idle_time(theme::LABEL),
                div(),
                "Click when the camp dies",
            ),
        };
        let reset = running.is_some();
        div()
            .id(("overlay-camp", kind as usize))
            .h(CAMP_ROW_HEIGHT)
            .px(theme::SPACE_1)
            .rounded(theme::RADIUS_SMALL)
            .cursor_pointer()
            .hover(|s| s.bg(theme::alpha(theme::HOVER, 0.6)))
            .tooltip(tooltip(hint))
            .on_click(move |_, _, _| {
                commands.send(if reset {
                    Command::ResetCampTimer(kind)
                } else {
                    Command::StartCampTimer(kind)
                })
            })
            .child(camp_line(
                div()
                    .text_size(theme::LABEL)
                    .font_weight(theme::SEMIBOLD)
                    .text_color(name_color)
                    .child(kind.label()),
                time,
                at,
            ))
            .child(mouse::control())
    });

    section("Camp timers")
        .child(div().h(CAMP_ROW_HEIGHT).px(theme::SPACE_1).child(summary))
        .child(div().my(theme::SPACE_1).h(px(1.)).bg(theme::OVERLAY_BORDER))
        .children(rows)
}

/// A camp panel line: name (flex), time and a third column, both 64px.
fn camp_line(name: gpui::Div, time: gpui::Div, at: gpui::Div) -> gpui::Div {
    div()
        .size_full()
        .flex()
        .items_center()
        .gap(theme::SPACE_2)
        .child(name.flex_1().min_w_0().truncate())
        .child(time.w(CAMP_COLUMN).flex_none())
        .child(at.w(CAMP_COLUMN).flex_none())
}

/// A camp countdown in `size` text: gold when soon, "Up" in the win color.
fn countdown_text(countdown: Countdown, size: gpui::Pixels) -> gpui::Div {
    let (text, color) = match countdown {
        Countdown::Time(left) if left <= SOON => (format_clock(left, true), theme::YELLOW),
        Countdown::Time(left) => (format_clock(left, true), theme::TEXT),
        Countdown::JustUp | Countdown::Up => ("Up".to_owned(), theme::WIN),
    };
    tabular(div())
        .text_size(size)
        .font_weight(theme::SEMIBOLD)
        .text_color(color)
        .child(text)
}

/// "--" in the hint color, for camps without a timer.
fn idle_time(size: gpui::Pixels) -> gpui::Div {
    div()
        .text_size(size)
        .font_weight(theme::SEMIBOLD)
        .text_color(theme::TEXT_HINT)
        .child("--")
}

/// Game time at which a camp respawns, in small secondary text.
fn respawn_at(timer: &CampTimer) -> gpui::Div {
    tabular(div())
        .text_size(theme::CAPTION)
        .text_color(theme::TEXT_SECONDARY)
        .child(format!("at {}", format_clock(timer.respawns_at(), false)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn timer(kind: ObjectiveKind, state: TimerState) -> ObjectiveTimer {
        ObjectiveTimer {
            kind,
            team_side: None,
            state,
            label: String::new(),
        }
    }

    #[test]
    fn formats_clock() {
        assert_eq!(format_clock(0.0, true), "0:00");
        assert_eq!(format_clock(59.2, true), "1:00");
        assert_eq!(format_clock(59.2, false), "0:59");
        assert_eq!(format_clock(605.0, true), "10:05");
        assert_eq!(format_clock(-3.0, true), "0:00");
    }

    #[test]
    fn objective_countdowns() {
        let baron = timer(ObjectiveKind::Baron, TimerState::Respawning { at: 1500.0 });
        assert_eq!(
            objective_countdown(&baron, 1400.0, None),
            Some(Countdown::Time(100.0))
        );
        assert_eq!(
            objective_countdown(&baron, 1500.0, None),
            Some(Countdown::JustUp)
        );

        let alive = timer(ObjectiveKind::Baron, TimerState::Alive);
        assert_eq!(
            objective_countdown(&alive, 1505.0, Some(1500.0)),
            Some(Countdown::JustUp)
        );
        assert_eq!(
            objective_countdown(&alive, 1520.0, Some(1500.0)),
            Some(Countdown::Up)
        );
        // A due time from a previous game lies in the future.
        assert_eq!(
            objective_countdown(&alive, 100.0, Some(1500.0)),
            Some(Countdown::Up)
        );

        let gone = timer(ObjectiveKind::Herald, TimerState::Gone);
        assert_eq!(objective_countdown(&gone, 100.0, None), None);
    }

    #[test]
    fn inhibitor_hides_after_highlight() {
        let inhib = timer(
            ObjectiveKind::Inhibitor {
                lane: rl_engine::live_client::timers::Lane::Top,
            },
            TimerState::Alive,
        );
        assert_eq!(
            objective_countdown(&inhib, 1003.0, Some(1000.0)),
            Some(Countdown::JustUp)
        );
        assert_eq!(objective_countdown(&inhib, 1020.0, Some(1000.0)), None);
        assert_eq!(objective_countdown(&inhib, 1020.0, None), None);
    }

    #[test]
    fn camp_countdowns() {
        let gromp = CampTimer::start(CampKind::Gromp, 200.0);
        let back = gromp.respawns_at();
        assert_eq!(
            camp_countdown(&gromp, back - 5.0),
            Some(Countdown::Time(5.0))
        );
        assert_eq!(camp_countdown(&gromp, back + 3.0), Some(Countdown::JustUp));
        assert_eq!(camp_countdown(&gromp, back + 30.0), None);
    }
}
