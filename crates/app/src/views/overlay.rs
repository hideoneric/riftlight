//! Content of the always-on-top overlay window (see `crate::overlay` for
//! opening and closing it).
//!
//! Layout (docs/UI_REFERENCE.md, "Overlays and timers"): one translucent
//! panel filling the window with a header line and up to two sections.
//!
//! - The header shows a small "RIFTLIGHT" label and the game clock. It is
//!   the window's drag handle (`Window::start_window_move` on Wayland and
//!   X11, a caption area on Windows). A close button turns the overlay off
//!   in the settings, which makes the shell close the window.
//! - "Objectives" lists dragon or Elder, Baron, Herald, Voidgrubs and
//!   Atakhan until they are gone for the game, plus inhibitors while they
//!   respawn. Countdowns turn yellow under 30 s. When a timer reaches 0 the
//!   row shows "Up" in the win color for 10 s. After that a monster that is
//!   still alive shows a gray "Up" and an inhibitor row disappears.
//! - "Camps" lists running manual camp timers (click a row to reset it) and
//!   a row of buttons that start a timer for the other camps.
//! - A section is hidden when its setting is off or it has nothing to show;
//!   both are hidden off Summoner's Rift.
//!
//! Countdowns use the game clock from the latest Live Client Data snapshot.
//! The engine polls once per second, so every snapshot re-renders the view
//! and the clock stops while the game is paused.

use std::collections::HashMap;
use std::sync::Arc;

use gpui::{
    Context, Entity, Font, FontFeatures, IntoElement, MouseButton, Render, Subscription, Window,
    WindowControlArea, div, font, prelude::*, px,
};
use rl_engine::Command;
use rl_engine::live_client::models::Team;
use rl_engine::live_client::timers::Seconds;
use rl_engine::live_client::{CampKind, CampTimer, ObjectiveKind, ObjectiveTimer, TimerState};

use crate::assets::icons;
use crate::components::{empty_state, icon, icon_button, scroll_container};
use crate::state::{AppState, Commands};
use crate::theme;

/// How long a timer that reached 0 stays highlighted as "Up".
const UP_HIGHLIGHT: Seconds = 10.0;

/// Countdowns at or under this many seconds turn yellow.
const SOON: Seconds = 30.0;

/// `gameData.mapNumber` of Summoner's Rift. Camp timings only apply there.
const SUMMONERS_RIFT: u32 = 11;

/// Height of an objective or camp row.
const ROW_HEIGHT: gpui::Pixels = px(32.);

/// Width of the countdown column, enough for "88:88" in `theme::TITLE`.
const COUNTDOWN_WIDTH: gpui::Pixels = px(68.);

/// Identifies one objective timer across snapshots. Inhibitors need the
/// owner as well; for monsters `team_side` is the last killer and changes.
type TimerKey = (ObjectiveKind, Option<Team>);

/// Root view of the overlay window.
pub struct OverlayView {
    state: Entity<AppState>,
    _observe: Subscription,
    /// Game time at which each objective was last due to (re)spawn, so a
    /// timer that just reached 0 can stay highlighted after the tracker
    /// reports the objective as alive.
    due: HashMap<TimerKey, Seconds>,
    /// Game time of the last rendered snapshot, to notice a new game.
    last_game_time: Option<Seconds>,
}

impl OverlayView {
    /// Creates the view. Called by `crate::overlay::open`.
    pub fn new(state: Entity<AppState>, cx: &mut Context<Self>) -> Self {
        let _observe = cx.observe(&state, |_, _, cx| cx.notify());
        Self {
            state,
            _observe,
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
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let close = cx.listener(|this, _, _, cx| {
            this.state.update(cx, |state, cx| {
                state.update_settings(|s| s.overlay.enabled = false, cx);
            });
        });

        let state = self.state.read(cx);
        let settings = &state.settings.overlay;
        let Some(live) = &state.live_game else {
            self.reset();
            return panel(header(None, close), empty_state("Waiting for a game"));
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

        panel(header(Some(now), close), body)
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

/// Short camp name for the start buttons.
fn camp_short_name(kind: CampKind) -> &'static str {
    match kind {
        CampKind::Blue => "Blue",
        CampKind::Red => "Red",
        CampKind::Gromp => "Gromp",
        CampKind::Wolves => "Wolves",
        CampKind::Raptors => "Raptors",
        CampKind::Krugs => "Krugs",
        CampKind::Scuttle => "Scuttle",
    }
}

// ---------------------------------------------------------------- elements

/// Inter with tabular digits, so countdowns do not shift as they tick.
fn tabular_font() -> Font {
    let mut f = font(theme::FONT_FAMILY);
    f.features = FontFeatures(Arc::new(vec![("tnum".into(), 1)]));
    f
}

/// The translucent panel that fills the window.
fn panel(header: impl IntoElement, body: impl IntoElement) -> gpui::Div {
    div()
        .size_full()
        .flex()
        .flex_col()
        .overflow_hidden()
        .font_family(theme::FONT_FAMILY)
        .bg(theme::OVERLAY_BG)
        .border_1()
        .border_color(theme::OVERLAY_BORDER)
        .rounded(theme::RADIUS_CARD)
        .text_color(theme::TEXT)
        .child(header)
        .child(
            div().flex_1().min_h_0().child(
                scroll_container("overlay-body")
                    .px(theme::SPACE_3)
                    .pb(theme::SPACE_3)
                    .child(body),
            ),
        )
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
        .child(icon(icons::LOGO, px(12.), theme::PRIMARY))
        .child(
            div()
                .text_size(theme::MICRO)
                .font_weight(theme::SEMIBOLD)
                .text_color(theme::TEXT_LABEL)
                .child("RIFTLIGHT"),
        )
        .child(div().flex_1())
        .children(game_time.map(|t| {
            div()
                .font(tabular_font())
                .text_size(theme::CAPTION)
                .font_weight(theme::MEDIUM)
                .text_color(theme::TEXT_SECONDARY)
                .child(format_clock(t, false))
        }));

    div()
        .flex_none()
        .h(px(36.))
        .pl(theme::SPACE_3)
        .pr(theme::SPACE_2)
        .flex()
        .items_center()
        .gap(theme::SPACE_2)
        .child(drag)
        .child(icon_button("overlay-close", icons::CLOSE, px(20.)).on_click(on_close))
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
    div()
        .w(COUNTDOWN_WIDTH)
        .flex_none()
        .text_right()
        .font(tabular_font())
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

/// Running camp timers as rows (click to reset) and start buttons for the
/// other camps.
fn camp_section(camps: &[CampTimer], now: Seconds, commands: &Commands) -> gpui::Div {
    let mut running = Vec::new();
    let mut idle = Vec::new();
    for kind in CampKind::ALL {
        let countdown = camps
            .iter()
            .find(|c| c.kind == kind)
            .and_then(|c| camp_countdown(c, now));
        match countdown {
            Some(countdown) => running.push((kind, countdown)),
            None => idle.push(kind),
        }
    }

    let rows = running.into_iter().map(|(kind, countdown)| {
        let commands = commands.clone();
        div()
            .id(("overlay-camp", kind as usize))
            .h(ROW_HEIGHT)
            .px(theme::SPACE_1)
            .flex()
            .items_center()
            .gap(theme::SPACE_2)
            .rounded(theme::RADIUS_SMALL)
            .cursor_pointer()
            .hover(|s| s.bg(theme::alpha(theme::HOVER, 0.6)))
            .on_click(move |_, _, _| commands.send(Command::ResetCampTimer(kind)))
            .child(icon(icons::CLOSE, px(10.), theme::TEXT_HINT))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(theme::META)
                    .font_weight(theme::MEDIUM)
                    .child(kind.label()),
            )
            .child(countdown_cell(countdown))
    });

    let buttons = idle.into_iter().map(|kind| {
        let commands = commands.clone();
        div()
            .id(("overlay-camp-start", kind as usize))
            .h(px(24.))
            .px(theme::SPACE_2)
            .flex()
            .items_center()
            .rounded(theme::RADIUS_SMALL)
            .border_1()
            .border_color(theme::OVERLAY_BORDER)
            .text_size(theme::CAPTION)
            .text_color(theme::TEXT_SECONDARY)
            .cursor_pointer()
            .hover(|s| s.bg(theme::HOVER).text_color(theme::TEXT))
            .on_click(move |_, _, _| commands.send(Command::StartCampTimer(kind)))
            .child(camp_short_name(kind))
    });

    section("Camps")
        .children(rows)
        .child(
            div()
                .pt(theme::SPACE_1)
                .flex()
                .flex_wrap()
                .gap(theme::SPACE_1)
                .children(buttons),
        )
        .child(
            div()
                .pt(theme::SPACE_1)
                .text_size(theme::MICRO)
                .text_color(theme::TEXT_HINT)
                .child("Click a camp when it dies"),
        )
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
