//! Reads the player's own creep score from the game's HUD, for CSM in the
//! benchmark box.
//!
//! The Live Client Data API rounds `creepScore` down to a multiple of ten
//! on purpose (<https://github.com/RiotGames/developer-relations/issues/416>),
//! so on its own it is up to 9 CS behind. The exact number is always on the
//! player's screen, in the top right corner. While the benchmark box shows
//! CSM, [`watch`] copies the small part of the screen with the creep score
//! and the game clock every [`READ_EVERY`], like a screenshot, and reads it
//! with the system's text recognition (`crate::offer_reader::screen`). It
//! never touches the game's process, and the pixels stay in memory.
//!
//! A wrong number must not show, so a reading has to pass three checks:
//!
//! - The clock next to it is the game's time ([`parse`], [`clock_matches`]).
//!   This proves that the right part of the screen was read, and read well.
//! - It fits the API's value: at least that, and less than ten more
//!   ([`creep_score`]). It only falls when a lower one stays
//!   ([`accept`]).
//! - Two readings in a row agree ([`accept`]).
//!
//! Without a reading the box shows the API's value.
//!
//! macOS needs the Screen Recording permission. This reader uses it when
//! Riftlight has it, but does not ask for it.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use gpui::{App, AppContext, Entity};
use image::imageops::{self, FilterType};
use image::{GrayImage, Luma};
use rl_engine::live_client::models::AllGameData;

use crate::offer_reader::{Area, Frame, Strip, screen};
use crate::state::{AppState, LiveUpdated};
use crate::views::overlay_widgets::{HAnchor, Widget, me, visible};

/// Time between two looks at the screen.
const READ_EVERY: Duration = Duration::from_millis(500);
/// The API rounds the creep score down to a multiple of this.
const API_STEP: u32 = 10;
/// Seconds the clock on screen may differ from the last snapshot's time,
/// which is up to a poll and a request old.
const CLOCK_SLACK: f64 = 3.0;

/// The part of the reference screen with the creep score and the clock. The
/// game's HUD scale does not change it.
const AREA: Area = Area {
    x: 1853.0,
    y: 4.0,
    w: 132.0,
    h: 23.0,
    anchor: HAnchor::Right,
};
/// Left and right edge of the creep score, right of its icon.
const SCORE: (f32, f32) = (1853.0, 1911.0);
/// Left and right edge of the clock's digits, right of its icon.
const CLOCK: (f32, f32) = (1934.0, 1985.0);
/// Brightness digits must have over the bar behind them.
const MIN_CONTRAST: u8 = 60;
/// Equal readings in a row that replace a higher creep score.
const SURE: u32 = 6;
/// Pixels per reference pixel in the picture for text recognition.
const TEXT_SCALE: f32 = 2.75;

/// The player's creep score from the API's rounded value and the last
/// accepted reading. A reading that does not fit the API's value is old, or
/// from another game, and does not count.
pub fn creep_score(api: u32, reading: Option<u32>) -> u32 {
    reading
        .filter(|r| (api..api.saturating_add(API_STEP)).contains(r))
        .unwrap_or(api)
}

/// The reading to show from now on, or `None` to keep the `current` one.
/// `now` is the latest reading and `times` how often in a row it was read.
/// Text recognition can misread a digit once, so two must agree. The creep
/// score never falls, so a lower one means that a digit was misread, now or
/// before: the one that stays for [`SURE`] readings is right.
fn accept(api: u32, current: Option<u32>, now: Option<u32>, times: u32) -> Option<u32> {
    now.filter(|r| {
        let needed = if *r >= creep_score(api, current) {
            2
        } else {
            SURE
        };
        times >= needed && creep_score(api, now) == *r
    })
}

/// True when the clock on screen shows the game's time.
fn clock_matches(clock: u32, game_time: f64) -> bool {
    (f64::from(clock) - game_time).abs() <= CLOCK_SLACK
}

/// The creep score and the clock in seconds from a text like "114 17:19".
/// `None` unless it has exactly these two. The clock may be read badly,
/// because [`clock_matches`] checks it.
fn parse(text: &str) -> Option<(u32, u32)> {
    // Letters that text recognition takes a digit for.
    let digit = |c: char| match c {
        'o' | 'O' => Some(0),
        'l' | 'I' | '|' => Some(1),
        's' | 'S' => Some(5),
        _ => c.to_digit(10),
    };
    let number = |digits: &[u32]| digits.iter().fold(0, |n, d| n * 10 + d);
    let (score, clock) = text.trim().split_once(char::is_whitespace)?;
    let score: Vec<u32> = score.chars().map(digit).collect::<Option<_>>()?;
    let mut clock: Vec<u32> = clock
        .chars()
        .filter(|c| !c.is_whitespace() && !matches!(c, ':' | '.' | '\u{2022}'))
        .map(|c| digit(if c == 't' { '1' } else { c }))
        .collect::<Option<_>>()?;
    if clock.len() == 5 {
        // The colon was taken for a digit.
        clock.remove(2);
    }
    if !(1..=4).contains(&score.len()) || clock.len() != 4 {
        return None;
    }
    let (minutes, seconds) = (number(&clock[..2]), number(&clock[2..]));
    (seconds < 60).then(|| (number(&score), minutes * 60 + seconds))
}

/// The digits between `from` and `to` on the reference screen, dark on
/// white, without the space around them. `None` when nothing bright is
/// there.
fn digits(strip: &Strip, from: f32, to: f32) -> Option<GrayImage> {
    let px = |x: f32| ((x - AREA.x) * strip.scale).round() as usize;
    let (left, right) = (px(from), px(to).min(strip.stride / 4));
    let height = strip.bgrx.len() / strip.stride.max(1);
    // Green and red: the creep score is yellow and the clock is white.
    let light = |x: usize, y: usize| {
        let at = y * strip.stride + x * 4;
        strip.bgrx[at + 1].min(strip.bgrx[at + 2])
    };
    let mut all: Vec<u8> = (0..height)
        .flat_map(|y| (left..right).map(move |x| (x, y)))
        .map(|(x, y)| light(x, y))
        .collect();
    all.sort_unstable();
    // Digits cover less than half of the part, so the median is the bar.
    let (bar, brightest) = (*all.get(all.len() / 2)?, *all.last()?);
    let contrast = brightest - bar;
    if contrast < MIN_CONTRAST {
        return None;
    }
    let ink = |x: usize, y: usize| {
        (u32::from(light(x, y).saturating_sub(bar)) * 255 / u32::from(contrast)) as u8
    };
    let inked = |x: &usize| (0..height).any(|y| ink(*x, y) > 90);
    let first = (left..right).find(inked)?.saturating_sub(1).max(left);
    let last = ((left..right).rfind(inked)? + 1).min(right - 1);
    Some(GrayImage::from_fn(
        (last - first + 1) as u32,
        height as u32,
        |x, y| Luma([255 - ink(first + x as usize, y as usize)]),
    ))
}

/// The creep score and the clock on one line, without their icons, as a
/// picture for text recognition. Windows cannot read a single digit on its
/// own, but it can with the clock beside it.
fn text_line(strip: &Strip) -> Option<GrayImage> {
    let score = digits(strip, SCORE.0, SCORE.1)?;
    let clock = digits(strip, CLOCK.0, CLOCK.1)?;
    let px = |n: f32| (n * strip.scale).round() as u32;
    let (margin, gap) = (px(12.0), px(14.0));
    let mut line = GrayImage::from_pixel(
        score.width() + gap + clock.width() + 2 * margin,
        score.height() + 2 * margin,
        Luma([255]),
    );
    let clock_x = margin + score.width() + gap;
    imageops::replace(&mut line, &score, margin.into(), margin.into());
    imageops::replace(&mut line, &clock, clock_x.into(), margin.into());
    let size = |n: u32| (n as f32 * TEXT_SCALE / strip.scale).round() as u32;
    let (width, height) = (size(line.width()), size(line.height()));
    Some(imageops::resize(
        &line,
        width,
        height,
        FilterType::CatmullRom,
    ))
}

/// The creep score and the clock in a copy of [`AREA`].
fn read(reader: &screen::Reader, strip: &Strip) -> Option<(u32, u32)> {
    let line = text_line(strip)?;
    let bgrx = line.pixels().flat_map(|p| [p.0[0]; 4]).collect();
    parse(&reader.text(bgrx, line.width() as usize).join(" "))
}

/// The API's creep score and the game time, while the benchmark box shows
/// CSM.
fn wanted(s: &AppState) -> Option<(u32, f64)> {
    if !s.settings.overlays.benchmarking.cs_per_minute || !visible(s).contains(&Widget::Benchmark) {
        return None;
    }
    let data: &AllGameData = &s.live_game.as_ref()?.data;
    Some((me(data)?.scores.creep_score, data.game_data.game_time))
}

/// Reads the creep score while the benchmark box shows it. Call once.
pub fn watch(state: &Entity<AppState>, cx: &mut App) {
    let reading = Rc::new(Cell::new(false));
    // A game sends a snapshot every second, so this starts in time.
    cx.subscribe(state, move |state, _: &LiveUpdated, cx| {
        if !reading.get() && wanted(state.read(cx)).is_some() {
            reading.set(true);
            run(state, Rc::clone(&reading), cx);
        }
    })
    .detach();
}

/// Looks at the screen until the benchmark box goes away.
fn run(state: Entity<AppState>, reading: Rc<Cell<bool>>, cx: &mut App) {
    let weak = state.downgrade();
    cx.spawn(async move |cx| {
        let background = cx.background_executor().clone();
        // Digits look the same in every language.
        let reader = background
            .spawn(async {
                screen::allowed()
                    .then(|| screen::Reader::new("en_US"))
                    .flatten()
            })
            .await;
        let Some(reader) = reader.map(Arc::new) else {
            // `reading` stays set: another try would fail the same way.
            tracing::debug!("cannot read the creep score from the screen");
            return;
        };
        let (mut before, mut times) = (None, 0);
        loop {
            let reader = Arc::clone(&reader);
            let seen = background
                .spawn(async move { read(&reader, &screen::copy(AREA, Frame::FULL, 1)?) })
                .await;
            let Some(state) = weak.upgrade() else {
                return;
            };
            let running = cx.update_entity(&state, |s, cx| {
                let Some((api, game_time)) = wanted(s) else {
                    return false;
                };
                let now = seen
                    .filter(|(_, clock)| clock_matches(*clock, game_time))
                    .map(|(score, _)| score);
                times = if now == before { times + 1 } else { 1 };
                before = now;
                let current = s.overlay_ui.creep_score;
                if let Some(score) = accept(api, current, now, times)
                    && current != Some(score)
                {
                    tracing::debug!(api, score, "read the creep score");
                    s.overlay_ui.creep_score = Some(score);
                    // Only the overlays show it.
                    cx.emit(LiveUpdated);
                }
                true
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

    #[test]
    fn a_reading_refines_the_rounded_value() {
        assert_eq!(creep_score(110, None), 110);
        assert_eq!(creep_score(110, Some(110)), 110);
        assert_eq!(creep_score(110, Some(119)), 119);
        // The API moved on, or a new game started.
        assert_eq!(creep_score(120, Some(119)), 120);
        assert_eq!(creep_score(0, Some(187)), 0);
        assert_eq!(creep_score(110, Some(120)), 110);
    }

    #[test]
    fn a_reading_counts_once_it_repeats() {
        assert_eq!(accept(110, None, Some(114), 1), None);
        assert_eq!(accept(110, None, Some(114), 2), Some(114));
        assert_eq!(accept(110, Some(114), None, 2), None);
    }

    #[test]
    fn a_reading_fits_the_api_and_does_not_fall() {
        let twice = |api, current, r| accept(api, current, Some(r), 2);
        assert_eq!(twice(110, None, 109), None);
        assert_eq!(twice(110, None, 120), None);
        assert_eq!(twice(110, Some(116), 114), None);
        assert_eq!(twice(110, Some(116), 117), Some(117));
        // The old reading does not fit any more.
        assert_eq!(twice(120, Some(119), 121), Some(121));
        assert_eq!(twice(0, Some(187), 3), Some(3));
        // 113 was misread as 118. The right one replaces it when it stays.
        assert_eq!(accept(110, Some(118), Some(113), SURE - 1), None);
        assert_eq!(accept(110, Some(118), Some(113), SURE), Some(113));
    }

    #[test]
    fn text_is_a_score_and_a_clock() {
        assert_eq!(parse("114 17:19"), Some((114, 17 * 60 + 19)));
        assert_eq!(parse("0 01:05"), Some((0, 65)));
        assert_eq!(parse("Io 22:ll"), Some((10, 22 * 60 + 11)));
        assert_eq!(parse("110 1 s.s8"), Some((110, 15 * 60 + 58)));
        assert_eq!(parse("31 os:t3"), Some((31, 5 * 60 + 13)));
        assert_eq!(parse("| 09\u{2022}.37"), Some((1, 9 * 60 + 37)));
        assert_eq!(parse("113 26256"), Some((113, 26 * 60 + 56)));
        for text in [
            "",
            "114",
            "17:19",
            "114 171955",
            "11t 17:19",
            "114 17:75",
            "1:4 17:19",
            "x14 17:19",
            "11422 17:19",
        ] {
            assert_eq!(parse(text), None, "{text}");
        }
    }

    #[test]
    fn the_clock_follows_the_game() {
        assert!(clock_matches(1039, 1038.2));
        assert!(clock_matches(1039, 1040.9));
        assert!(!clock_matches(1039, 1050.0));
        assert!(!clock_matches(0, 1039.0));
    }

    /// A dark bar with bright boxes in place of digits.
    fn bar(scale: f32, boxes: &[(f32, f32)], light: u8) -> Strip {
        let px = |n: f32| (n * scale).round() as usize;
        let (w, h) = (px(AREA.w), px(AREA.h));
        let mut bgrx = vec![24u8; w * h * 4];
        for (from, to) in boxes {
            for y in px(6.0)..px(16.0) {
                for x in px(from - AREA.x)..px(to - AREA.x) {
                    bgrx[(y * w + x) * 4..][..4].fill(light);
                }
            }
        }
        Strip {
            bgrx,
            stride: w * 4,
            scale,
        }
    }

    #[test]
    fn digits_are_cut_out_and_inverted() {
        let found = digits(&bar(1.0, &[(1860.0, 1870.0)], 220), SCORE.0, SCORE.1).unwrap();
        // The box and a pixel on each side.
        assert_eq!(found.dimensions(), (12, 23));
        assert_eq!(found.get_pixel(0, 10).0, [255]);
        assert_eq!(found.get_pixel(5, 10).0, [0]);
        assert_eq!(found.get_pixel(5, 2).0, [255]);
    }

    #[test]
    fn a_line_needs_a_score_and_a_clock() {
        let score = (1856.0, 1864.0);
        let clock = (1936.0, 1976.0);
        assert!(text_line(&bar(1.28, &[score], 220)).is_none());
        assert!(text_line(&bar(1.28, &[clock], 220)).is_none());
        // Too faint to be text.
        assert!(text_line(&bar(1.28, &[score, clock], 60)).is_none());
        // The same size at every resolution.
        let height = |scale| {
            let line = text_line(&bar(scale, &[score, clock], 220)).unwrap();
            line.height()
        };
        assert!(height(0.96).abs_diff(height(1.92)) <= 3);
    }
}
