//! Reads the allies' ultimate orbs from the game's HUD, for the ultimate
//! timers.
//!
//! No API reports other players' cooldowns, but the game draws an orb over
//! each ally's portrait: green when the ultimate is ready, and a blue and
//! black radial sweep that starts at 12 o'clock while it is not. While the
//! timers are on, [`watch`] copies the strip with the four orbs every
//! [`READ_EVERY`], like a screenshot. It never touches the game's process,
//! and the pixels stay in memory.
//!
//! [`read_orb`] measures how much of an orb is blue. A [`Tracker`] per orb
//! fits a line through these shares over time: its slope is the speed of the
//! sweep, so the time left includes ability haste. The direction comes from
//! the movement too, so nothing assumes which color is the time left. An orb
//! that does not move shows no timer.
//!
//! Right after a cast the sweep has not moved enough. Until it has, the
//! timer shows Data Dragon's base cooldown, marked as rough.
//!
//! macOS needs the Screen Recording permission. This reader uses it when
//! Riftlight has it, but does not ask for it.

use std::cell::Cell;
use std::collections::VecDeque;
use std::f32::consts::TAU;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{App, AppContext, Entity};
use rl_engine::HudSettings;

use crate::offer_reader::{Area, Frame, Strip, screen};
use crate::state::{AppState, LiveUpdated};
use crate::views::overlay_widgets::{
    PORTRAITS, ULTIMATES_X, allies, champion_key, minimap_area, ultimates_on,
};

/// Time between two looks at the screen.
const READ_EVERY: Duration = Duration::from_millis(500);

/// Top and height of the strip with the orbs on the reference screen.
const STRIP: (f32, f32) = (631.0, 26.0);
/// Width of the strip, which starts at [`ULTIMATES_X`].
const STRIP_W: f32 = 340.0;
/// Middle of the orbs on the reference screen.
const ORB_Y: f32 = 644.0;
/// Radius of an orb inside its ring.
const ORB_R: f32 = 11.0;
/// Where to look between the middle (0) and the ring (1) of an orb.
const RINGS: [f32; 3] = [0.45, 0.6, 0.75];
/// Directions to look in.
const ANGLES: usize = 180;
/// Share of the looks that may not fit one sweep.
const MAX_MISFIT: f32 = 0.08;

/// Seconds of readings the speed is measured over.
const WINDOW: f64 = 60.0;
/// What the sweep must have moved before its speed counts: readings,
/// seconds and share of the orb.
const MIN_READINGS: usize = 6;
const MIN_SPAN: f64 = 3.0;
const MIN_MOVED: f64 = 0.05;
/// A reading this far off the line does not belong to it.
const JUMP: f64 = 0.05;
/// Mean distance from the line, above which the readings are no sweep.
const MAX_SPREAD: f64 = 0.02;
/// Missed readings in a row (five seconds) after which a timer goes away.
const MAX_MISSES: u32 = 10;
/// Seconds a rough timer may show while the speed is not known.
const ROUGH_FOR: f64 = 12.0;
/// Longer times left are misreadings.
const MAX_LEFT: f64 = 300.0;

/// Time left on one ally's ultimate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UltTimer {
    pub seconds: u32,
    /// From the base cooldown, before the sweep's speed is known.
    pub rough: bool,
}

/// What an orb shows.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Orb {
    Ready,
    /// The share that is blue, clockwise from 12 o'clock.
    Sweep(f32),
}

/// One look at an orb.
#[derive(Clone, Copy, PartialEq)]
enum Look {
    Green,
    Blue,
    Dark,
    /// Anything else, such as the digits the game draws over an orb.
    Other,
}

/// The blue is (0, 54, 80). The game dims the lower half of a dead ally's orb
/// to a quarter of that, behind its digits, so even a little green and blue
/// without red is blue. The dark part is black.
fn look([b, g, r]: [f32; 3]) -> Look {
    if g >= 90.0 && g > b && g - r >= 40.0 {
        Look::Green
    } else if r > 8.0 {
        Look::Other
    } else if g < 8.0 {
        Look::Dark
    } else if b > g && b - r >= 10.0 {
        Look::Blue
    } else {
        Look::Other
    }
}

/// The color at a point of the strip. Not blended with the pixels around it,
/// which would make a narrow dark part look blue.
fn color_at(strip: &Strip, x: f32, y: f32) -> Option<[f32; 3]> {
    // `Strip::pixel` would give another row's pixel.
    if x < 0.0 || y < 0.0 || x as usize >= strip.stride / 4 {
        return None;
    }
    Some(strip.pixel(x as usize, y as usize)?.map(f32::from))
}

/// Reads the orb around (`cx`, `cy`) with radius `r`, in pixels of the
/// strip. `None` when there is no orb to see.
fn read_orb(strip: &Strip, cx: f32, cy: f32, r: f32) -> Option<Orb> {
    let (mut green, mut blue, mut dark) = (0u32, 0u32, 0u32);
    // Blue and dark looks per direction.
    let mut looks = [(0u32, 0u32); ANGLES];
    for (i, seen) in looks.iter_mut().enumerate() {
        let (sin, cos) = ((i as f32 + 0.5) / ANGLES as f32 * TAU).sin_cos();
        for ring in RINGS {
            // Clockwise from 12 o'clock, with y pointing down.
            match look(color_at(strip, cx + sin * ring * r, cy - cos * ring * r)?) {
                Look::Green => green += 1,
                Look::Blue => seen.0 += 1,
                Look::Dark => seen.1 += 1,
                Look::Other => {}
            }
        }
        blue += seen.0;
        dark += seen.1;
    }
    let all = (ANGLES * RINGS.len()) as u32;
    if green * 10 >= all * 6 {
        return Some(Orb::Ready);
    }
    let known = blue + dark;
    if known * 2 < all || green * 10 > all {
        return None;
    }
    // The edge with the fewest dark looks before it and blue ones after it.
    // Directions without a look leave several; take their middle.
    let mut misfits = blue;
    let (mut best, mut first, mut last) = (misfits, 0, 0);
    for (i, (b, d)) in looks.iter().enumerate() {
        misfits = misfits + d - b;
        if misfits < best {
            (best, first, last) = (misfits, i + 1, i + 1);
        } else if misfits == best {
            last = i + 1;
        }
    }
    (best as f32 <= known as f32 * MAX_MISFIT)
        .then(|| Orb::Sweep((first + last) as f32 / 2.0 / ANGLES as f32))
}

/// A line through the readings: the blue share at `at` and its change per
/// second.
#[derive(Clone, Copy)]
struct Line {
    at: f64,
    share: f64,
    speed: f64,
}

impl Line {
    fn through(readings: &VecDeque<(f64, f64)>) -> Option<Line> {
        let span = readings.back()?.0 - readings.front()?.0;
        if readings.len() < MIN_READINGS || span < MIN_SPAN {
            return None;
        }
        let n = readings.len() as f64;
        let at = readings.iter().map(|r| r.0).sum::<f64>() / n;
        let share = readings.iter().map(|r| r.1).sum::<f64>() / n;
        let (mut tt, mut ts) = (0.0, 0.0);
        for (t, s) in readings {
            tt += (t - at) * (t - at);
            ts += (t - at) * (s - share);
        }
        let line = Line {
            at,
            share,
            speed: ts / tt,
        };
        let spread = readings
            .iter()
            .map(|(t, s)| (s - line.share_at(*t)).abs())
            .sum::<f64>()
            / n;
        (line.speed.abs() * span >= MIN_MOVED && spread <= MAX_SPREAD).then_some(line)
    }

    fn share_at(&self, time: f64) -> f64 {
        self.share + self.speed * (time - self.at)
    }

    /// When the sweep is over: all blue or all dark, whichever it moves to.
    fn end(&self) -> f64 {
        let goal = if self.speed > 0.0 { 1.0 } else { 0.0 };
        self.at + (goal - self.share) / self.speed
    }
}

/// Follows one orb. Times are seconds on any steady clock.
#[derive(Default)]
struct Tracker {
    readings: VecDeque<(f64, f64)>,
    line: Option<Line>,
    /// End of the cooldown that shows, from the line.
    end: Option<f64>,
    /// When the orb was last seen ready, until the sweep starts.
    ready_at: Option<f64>,
    /// When the cooldown started, if that was seen.
    cast_at: Option<f64>,
    misses: u32,
    /// Readings in a row off the line.
    jumps: u32,
}

impl Tracker {
    /// Takes the latest look at the orb and gives the timer to show. `base`
    /// is the base cooldown.
    fn see(&mut self, now: f64, orb: Option<Orb>, base: Option<f64>) -> Option<UltTimer> {
        match orb {
            Some(Orb::Ready) => {
                *self = Tracker {
                    ready_at: Some(now),
                    ..Tracker::default()
                };
            }
            Some(Orb::Sweep(share)) => {
                self.misses = 0;
                self.sweep(now, f64::from(share));
            }
            None => {
                // Something covers the orb for a moment. The clock goes on.
                self.misses += 1;
                if self.misses > MAX_MISSES {
                    *self = Tracker::default();
                }
            }
        }
        self.timer(now, base)
    }

    fn sweep(&mut self, now: f64, share: f64) {
        let expected = match &self.line {
            Some(line) => Some((line.share_at(now).clamp(0.0, 1.0), JUMP)),
            None => self.readings.back().map(|r| (r.1, 2.0 * JUMP)),
        };
        if expected.is_some_and(|(at, slack)| (share - at).abs() > slack) {
            self.jumps += 1;
            // One bad reading, or the cooldown changed.
            if self.jumps < 2 {
                return;
            }
            *self = Tracker::default();
        }
        self.jumps = 0;
        // A panel over the orb looks all dark, so wait for some blue.
        if share > 0.01
            && let Some(ready) = self.ready_at.take()
            && share < 0.15
        {
            self.cast_at = Some(ready);
            self.readings.clear();
            // The sweep was at its start between two looks.
            let start = ready + READ_EVERY.as_secs_f64() / 2.0;
            self.readings.push_back((start, 0.0));
        }
        self.readings.push_back((now, share));
        while self.readings.front().is_some_and(|r| now - r.0 > WINDOW) {
            self.readings.pop_front();
        }
        self.line = Line::through(&self.readings);
        self.end = self.line.map(|line| {
            let end = line.end();
            // Small corrections would make the seconds stutter.
            let slack = ((end - now) * 0.04).max(1.0);
            self.end
                .filter(|shown| (shown - end).abs() < slack)
                .unwrap_or(end)
        });
    }

    fn timer(&self, now: f64, base: Option<f64>) -> Option<UltTimer> {
        let (left, rough) = match self.end {
            Some(end) => (end - now, false),
            None => {
                let since = now - self.cast_at?;
                if since > ROUGH_FOR {
                    return None;
                }
                (base? - since, true)
            }
        };
        (left > 0.0 && left <= MAX_LEFT).then(|| UltTimer {
            seconds: left.ceil() as u32,
            rough,
        })
    }
}

/// Copies the strip and reads the four orbs.
fn look_at_screen(hud: HudSettings) -> [Option<Orb>; 4] {
    let (area, scale): (Area, f32) = minimap_area(ULTIMATES_X, STRIP.0, STRIP_W, STRIP.1, hud);
    let Some(strip) = screen::copy(area, Frame::FULL, 1) else {
        return [None; 4];
    };
    let k = strip.scale * scale;
    PORTRAITS.map(|x| read_orb(&strip, x * k, (ORB_Y - STRIP.0) * k, ORB_R * k))
}

/// The HUD settings and the allies' base cooldowns, while the timers are on.
fn wanted(s: &AppState) -> Option<(HudSettings, [Option<f64>; 4])> {
    if !ultimates_on(s) {
        return None;
    }
    let mut base = [None; 4];
    let allies = allies(&s.live_game.as_ref()?.data);
    for (base, player) in base.iter_mut().zip(allies) {
        *base = champion_key(s, player).and_then(|id| s.ultimate_cooldown(id, player.level));
    }
    Some((s.hud, base))
}

/// Reads the orbs while the ultimate timers are on. Call once.
pub fn watch(state: &Entity<AppState>, cx: &mut App) {
    if !screen::allowed() {
        tracing::debug!("cannot read the ultimates from the screen");
        return;
    }
    let reading = Rc::new(Cell::new(false));
    // A game sends a snapshot every second, so this starts in time.
    cx.subscribe(state, move |state, _: &LiveUpdated, cx| {
        if !reading.get() && ultimates_on(state.read(cx)) {
            reading.set(true);
            run(state, Rc::clone(&reading), cx);
        }
    })
    .detach();
}

/// Looks at the screen until the timers are off.
fn run(state: Entity<AppState>, reading: Rc<Cell<bool>>, cx: &mut App) {
    let weak = state.downgrade();
    let mut hud = state.read(cx).hud;
    cx.spawn(async move |cx| {
        let background = cx.background_executor().clone();
        let started = Instant::now();
        let mut trackers: [Tracker; 4] = Default::default();
        loop {
            let (orbs, now) = background
                .spawn(async move {
                    let orbs = look_at_screen(hud);
                    (orbs, started.elapsed().as_secs_f64())
                })
                .await;
            let Some(state) = weak.upgrade() else {
                return;
            };
            let running = cx.update_entity(&state, |s, cx| {
                let wanted = wanted(s);
                let mut timers = [None; 4];
                if let Some((new_hud, base)) = wanted {
                    hud = new_hud;
                    for (i, tracker) in trackers.iter_mut().enumerate() {
                        timers[i] = tracker.see(now, orbs[i], base[i]);
                    }
                }
                if s.overlay_ui.ultimates != timers {
                    tracing::debug!(?orbs, ?timers, "read the ultimates");
                    s.overlay_ui.ultimates = timers;
                    // Only the overlays show them.
                    cx.emit(LiveUpdated);
                }
                wanted.is_some()
            });
            match running {
                Ok(true) => {}
                Ok(false) => {
                    reading.set(false);
                    return;
                }
                Err(_) => return,
            }
            drop(state);
            background.timer(READ_EVERY).await;
        }
    })
    .detach();
}

#[cfg(test)]
mod tests {
    use super::*;

    const GREEN: [u8; 3] = [123, 178, 0];
    const BLUE: [u8; 3] = [80, 54, 0];
    const BLACK: [u8; 3] = [0, 0, 0];

    /// A strip with one orb in its middle. `color` gets the turn clockwise
    /// from 12 o'clock and the height under the middle in radiuses.
    fn orb(r: f32, color: impl Fn(f32, f32) -> [u8; 3]) -> Strip {
        let side = (r * 2.5) as usize;
        let c = side as f32 / 2.0;
        let mut bgrx = Vec::new();
        for y in 0..side {
            for x in 0..side {
                let (dx, dy) = (x as f32 + 0.5 - c, y as f32 + 0.5 - c);
                let turn = dx.atan2(-dy).rem_euclid(TAU) / TAU;
                bgrx.extend(color(turn, dy / r));
                bgrx.push(0);
            }
        }
        Strip {
            bgrx,
            stride: side * 4,
            scale: 1.0,
        }
    }

    fn read(strip: &Strip, r: f32) -> Option<Orb> {
        let c = (strip.stride / 4) as f32 / 2.0;
        read_orb(strip, c, c, r)
    }

    fn share(orb: Option<Orb>) -> f32 {
        match orb {
            Some(Orb::Sweep(share)) => share,
            other => panic!("no sweep: {other:?}"),
        }
    }

    #[test]
    fn a_green_orb_is_ready() {
        // 1080p and 1440p.
        for r in [10.6, 14.1] {
            assert_eq!(read(&orb(r, |_, _| GREEN), r), Some(Orb::Ready));
        }
    }

    #[test]
    fn a_sweep_is_measured() {
        for r in [10.6, 14.1] {
            for percent in (5..100).step_by(5) {
                let blue = percent as f32 / 100.0;
                let strip = orb(r, |turn, _| if turn < blue { BLUE } else { BLACK });
                let seen = share(read(&strip, r));
                assert!((seen - blue).abs() < 0.025, "{blue} was read as {seen}");
            }
        }
    }

    #[test]
    fn digits_over_the_orb_are_left_out() {
        let strip = orb(14.1, |turn, y| match turn {
            _ if y > 0.5 => [220; 3],
            t if t < 0.8 => BLUE,
            _ => BLACK,
        });
        assert!((share(read(&strip, 14.1)) - 0.8).abs() < 0.03);
    }

    #[test]
    fn a_dimmed_lower_half_is_still_blue() {
        for blue in [0.3, 0.6, 0.95] {
            let strip = orb(14.1, |turn, y| match turn {
                t if t >= blue => BLACK,
                _ if y > 0.1 => BLUE.map(|c| c / 4),
                _ => BLUE,
            });
            assert!((share(read(&strip, 14.1)) - blue).abs() < 0.03);
        }
    }

    #[test]
    fn other_pictures_are_no_orb() {
        assert_eq!(read(&orb(14.1, |_, _| [120; 3]), 14.1), None);
        // Blue and dark, but not one sweep.
        let stripes = |turn: f32, _: f32| {
            if ((turn * 8.0) as u32).is_multiple_of(2) {
                BLUE
            } else {
                BLACK
            }
        };
        assert_eq!(read(&orb(14.1, stripes), 14.1), None);
        // Outside of the strip.
        assert_eq!(read_orb(&orb(14.1, |_, _| GREEN), 2.0, 2.0, 14.1), None);
    }

    /// Steps of half a second over `seconds`, with a small reading error.
    fn steps(
        tracker: &mut Tracker,
        from: f64,
        seconds: f64,
        base: Option<f64>,
        share: impl Fn(f64) -> f64,
    ) -> Option<UltTimer> {
        let mut timer = None;
        for i in 0..=(seconds * 2.0) as u32 {
            let now = from + f64::from(i) / 2.0;
            let error = [0.006, -0.004, 0.0, -0.006, 0.004][i as usize % 5];
            let share = (share(now) + error).clamp(0.0, 1.0) as f32;
            timer = tracker.see(now, Some(Orb::Sweep(share)), base);
        }
        timer
    }

    #[test]
    fn a_cast_shows_a_rough_time_then_the_measured_one() {
        let mut t = Tracker::default();
        assert_eq!(t.see(0.0, Some(Orb::Ready), Some(120.0)), None);
        // 80 seconds with haste instead of 120.
        let sweep = |now: f64| now / 80.0;
        let timer = steps(&mut t, 0.5, 2.0, Some(120.0), sweep).unwrap();
        assert!(timer.rough);
        assert!((115..=120).contains(&timer.seconds));
        let timer = steps(&mut t, 3.0, 17.0, Some(120.0), sweep).unwrap();
        assert!(!timer.rough);
        assert!((57..=63).contains(&timer.seconds), "{timer:?}");
        assert_eq!(t.see(80.0, Some(Orb::Ready), Some(120.0)), None);
    }

    #[test]
    fn a_sweep_in_progress_counts_in_both_directions() {
        // 50 seconds left at 0, 100 in all.
        let up = |now: f64| 0.5 + now / 100.0;
        let timer = steps(&mut Tracker::default(), 0.0, 20.0, None, up).unwrap();
        assert!((27..=33).contains(&timer.seconds), "{timer:?}");
        let down = |now: f64| 0.5 - now / 100.0;
        let timer = steps(&mut Tracker::default(), 0.0, 20.0, None, down).unwrap();
        assert!((27..=33).contains(&timer.seconds), "{timer:?}");
    }

    #[test]
    fn an_orb_that_stands_still_has_no_timer() {
        // Without the ultimate, without mana, or under a dark panel.
        for share in [0.0, 0.4, 1.0] {
            let mut t = Tracker::default();
            t.see(0.0, Some(Orb::Ready), Some(100.0));
            assert_eq!(steps(&mut t, 0.5, 30.0, Some(100.0), |_| share), None);
        }
        let mut t = Tracker::default();
        t.see(0.0, Some(Orb::Ready), Some(100.0));
        assert_eq!(t.see(0.5, Some(Orb::Sweep(0.0)), Some(100.0)), None);
    }

    #[test]
    fn a_covered_orb_counts_on_for_a_moment() {
        let mut t = Tracker::default();
        let before = steps(&mut t, 0.0, 20.0, None, |now| now / 100.0).unwrap();
        let after = t.see(22.0, None, None).unwrap();
        assert_eq!(before.seconds - after.seconds, 2);
        for i in 0..MAX_MISSES {
            t.see(22.5 + f64::from(i) / 2.0, None, None);
        }
        assert_eq!(t.see(28.0, None, None), None);
    }

    #[test]
    fn a_shortened_cooldown_is_measured_again() {
        let mut t = Tracker::default();
        steps(&mut t, 0.0, 20.0, None, |now| now / 100.0).unwrap();
        // A takedown gives 30 seconds back.
        let timer = steps(&mut t, 20.5, 12.0, None, |now| (now + 30.0) / 100.0).unwrap();
        assert!((34..=41).contains(&timer.seconds), "{timer:?}");
    }
}
