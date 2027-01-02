//! Reads which augments or Arena items the game offers, for the tier boxes
//! under the three cards.
//!
//! No API reports the offers, so while an ARAM Mayhem or Arena game is in
//! front, [`watch`] copies the strip of the screen that holds the three
//! card titles, like a screenshot, and reads it with the system's own text
//! recognition. It never touches the game's process, and the pixels stay
//! in memory.
//!
//! The strip is copied every [`READ_EVERY`]. Text recognition only runs
//! when the strip looks like three cards: they are nearly black above
//! their titles ([`cards_shown`]). The titles are then matched with the
//! names of the mode's augments and items in the game's language.
//!
//! The places of the cards are measured on 16:9 screens. On a taller screen
//! the reader also tries the other places its resolution allows
//! ([`frames`]), and the tier boxes go where the titles were found.
//!
//! - Windows: GDI copies the screen and `Windows.Media.Ocr` reads it. The
//!   game must run Borderless or Windowed, like for every overlay.
//! - macOS: CoreGraphics copies the screen and Vision reads it. This needs
//!   the Screen Recording permission. [`watch`] asks for it before a game,
//!   because the game would cover the system's question.
//! - Other platforms read nothing.
//!
//! Demo mode does not start the reader; [`crate::demo`] sets the offers.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use gpui::{App, AppContext, Bounds, Context, Entity, Pixels, point, size};
use rl_engine::content::{AugmentMode, CardNames, ContentRequest};
use rl_engine::{ChampionPart, Command, NotificationLevel, PartKey, PartRequest};

use crate::content::Slot;
use crate::state::{AppState, PartState};
use crate::views::overlay_widgets::{HAnchor, REF_H, REF_W, my_champion};

/// Time between two looks at the screen.
const READ_EVERY: Duration = Duration::from_millis(400);
/// Time between two tries to load names or tiers that failed to load.
const RETRY_EVERY: Duration = Duration::from_secs(30);
/// Rows of the strip on the reference screen (see `overlay_widgets`): the
/// dark part above the titles, the titles and the tags below them.
const STRIP: (f32, f32) = (412.0, 497.0);
/// Rows that are nearly black on every card.
const DARK_ROWS: (f32, f32) = (420.0, 436.0);
/// Half the width of a card's inside.
const CARD_HALF: f32 = 150.0;
/// A pixel is dark when no channel is brighter than this. The cards are at
/// about 20; the rest leaves room for the game's brightness setting.
const DARK: u8 = 48;
/// Share of dark pixels from which a card counts as shown. A title of two
/// lines reaches into the dark rows.
const DARK_SHARE: f32 = 0.7;
/// Share of a name's letters that must be read right.
const MIN_SIMILARITY: f32 = 0.8;

/// The tier of one offered augment or item.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Offer {
    /// Tier from 1 (S) to 5 (D).
    pub tier: u8,
    /// Pick rate from 0 to 1, `None` when the source has none.
    pub pick_rate: Option<f64>,
    /// The tier is the augment's tier over all champions, because the
    /// source does not rate it on the player's champion.
    pub all_champions: bool,
}

/// What the three cards on screen offer.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Offers {
    /// The cards are Arena items, not augments.
    pub items: bool,
    /// Left to right; `None` for a card that is unknown or has no tier.
    pub cards: [Option<Offer>; 3],
    /// Where on the screen the cards were found.
    pub frame: Frame,
}

/// Horizontal centers of the three cards on the reference screen.
fn card_centers(mode: AugmentMode) -> [f32; 3] {
    match mode {
        AugmentMode::AramMayhem => [616.0, 1000.0, 1383.0],
        AugmentMode::Arena => [629.0, 999.0, 1368.0],
    }
}

/// Reads the offers while a game that has them is in front. Call once.
pub fn watch(state: &Entity<AppState>, cx: &mut App) {
    // Everything `offer_mode` looks at notifies the state when it changes,
    // so nothing runs outside of a game.
    let reading = Rc::new(Cell::new(false));
    let asked = Cell::new(false);
    ask_for_permission(state, &asked, cx);
    cx.observe(state, move |state, cx| {
        ask_for_permission(&state, &asked, cx);
        if !reading.get() && offer_mode(state.read(cx)).is_some() {
            reading.set(true);
            read(state, Rc::clone(&reading), cx);
        }
    })
    .detach();
}

/// True when macOS does not let Riftlight see the screen. Checked once,
/// because a new permission only counts after a restart.
pub fn permission_missing() -> bool {
    static MISSING: OnceLock<bool> = OnceLock::new();
    cfg!(target_os = "macos") && *MISSING.get_or_init(|| !screen::allowed())
}

/// Makes macOS ask for the Screen Recording permission, which it does only
/// the first time, and opens its page in System Settings.
pub fn open_permission_settings(cx: &mut App) {
    screen::request();
    cx.open_url("x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture");
}

/// Asks for a missing permission once per start, as soon as the setup is
/// done and the player has an overlay on that needs it.
fn ask_for_permission(state: &Entity<AppState>, asked: &Cell<bool>, cx: &mut App) {
    let settings = &state.read(cx).settings;
    let wanted = settings.onboarding_done
        && settings.overlay.enabled
        && (settings.overlays.augment_stats || settings.overlay.arena_items);
    if asked.get() || !wanted {
        return;
    }
    asked.set(true);
    if !permission_missing() || screen::request() {
        return;
    }
    tracing::warn!("no Screen Recording permission; augment and item tiers stay hidden");
    state.update(cx, |s, cx| {
        s.notify_user(
            NotificationLevel::Warning,
            "Augment tiers need the Screen Recording permission. See Settings, Overlays.",
            cx,
        );
    });
}

/// Looks at the screen until the game ends or goes to the background.
fn read(state: Entity<AppState>, reading: Rc<Cell<bool>>, cx: &mut App) {
    // The game's language can have changed since the last run, so the names
    // load again.
    let s = state.read(cx);
    if let Some(mode) = offer_mode(s) {
        s.content.augments(&s.commands, mode);
        s.commands
            .send(Command::LoadContent(ContentRequest::CardNames(mode)));
    }
    let weak = state.downgrade();
    drop(state);
    cx.spawn(async move |cx| {
        let background = cx.background_executor().clone();
        let mut reader: Option<(String, Arc<screen::Reader>)> = None;
        let mut checked = Instant::now();
        loop {
            let Some(state) = weak.upgrade() else {
                return;
            };
            let Ok((mode, locale)) = cx.read_entity(&state, |s, _| {
                let mode = offer_mode(s);
                let names = mode.and_then(|mode| card_names(s, mode));
                (mode, names.map(|n| n.locale.clone()))
            }) else {
                return;
            };
            if let Some(locale) = locale
                && reader.as_ref().is_none_or(|(l, _)| *l != locale)
            {
                let language = locale.clone();
                let new = background
                    .spawn(async move { screen::Reader::new(&language) })
                    .await;
                let Some(new) = new else {
                    // `reading` stays set: another try would fail the same
                    // way.
                    return;
                };
                reader = Some((locale, Arc::new(new)));
            }
            let titles = match (mode, &reader) {
                (Some(mode), Some((_, reader))) => {
                    let reader = Arc::clone(reader);
                    background
                        .spawn(async move { reader.titles(card_centers(mode)) })
                        .await
                }
                _ => Vec::new(),
            };
            let retry = checked.elapsed() >= RETRY_EVERY;
            if retry {
                checked = Instant::now();
            }
            let updated = cx.update_entity(&state, |s, cx| {
                if let Some(mode) = mode.filter(|_| retry) {
                    load_again(s, mode, cx);
                }
                // The game may have gone to the background meanwhile.
                let offers = offer_mode(s).and_then(|mode| best_offers(s, mode, &titles));
                if s.overlay_ui.offers != offers {
                    tracing::debug!(?titles, ?offers, "augment or item offers changed");
                    s.overlay_ui.offers = offers;
                    cx.notify();
                }
            });
            if updated.is_err() {
                return;
            }
            if mode.is_none() {
                reading.set(false);
                return;
            }
            drop(state);
            background.timer(READ_EVERY).await;
        }
    })
    .detach();
}

/// The mode whose cards to look for, or `None` when the game has none, is
/// not in front, or the player turned the overlays off.
fn offer_mode(s: &AppState) -> Option<AugmentMode> {
    let augments = s.settings.overlays.augment_stats;
    let items = s.settings.overlay.arena_items;
    if !s.settings.overlay.enabled || s.overlay_ui.game_in_background {
        return None;
    }
    match s.live_game.as_ref()?.data.game_data.game_mode.as_str() {
        "KIWI" if augments => Some(AugmentMode::AramMayhem),
        "CHERRY" if augments || items => Some(AugmentMode::Arena),
        _ => None,
    }
}

/// Asks again for the names and tiers that failed to load.
fn load_again(s: &mut AppState, mode: AugmentMode, cx: &mut Context<AppState>) {
    let complete = card_names(s, mode).is_some_and(|names| {
        !names.augments.is_empty() && (mode == AugmentMode::AramMayhem || !names.items.is_empty())
    });
    if !complete {
        s.commands
            .send(Command::LoadContent(ContentRequest::CardNames(mode)));
    }
    s.content.augments(&s.commands, mode);
    if let Some(request) = tiers_request(s, mode)
        && matches!(s.champion_part(request), PartState::Failed(..))
    {
        s.retry_champion_part(request, cx);
    }
}

/// The request for the tiers on the player's champion.
fn tiers_request(s: &AppState, mode: AugmentMode) -> Option<PartRequest> {
    Some(PartRequest {
        champion_id: my_champion(s)?,
        role: None,
        key: match mode {
            AugmentMode::AramMayhem => PartKey::Mayhem,
            AugmentMode::Arena => PartKey::Arena,
        },
        rank: Default::default(),
    })
}

/// The names on the cards of `mode`, once loaded.
fn card_names(s: &AppState, mode: AugmentMode) -> Option<&CardNames> {
    match &s.content.card_names {
        Some((m, Slot::Ready(names))) if *m == mode => Some(names),
        _ => None,
    }
}

/// The offers from the frame that fits the cards best.
fn best_offers(s: &AppState, mode: AugmentMode, found: &[Titles]) -> Option<Offers> {
    let current = s.overlay_ui.offers.map(|offers| offers.frame);
    let offers = found
        .iter()
        .filter_map(|titles| Some((find_offers(s, mode, titles)?, titles.dark)))
        .collect();
    best_fit(offers, current)
}

/// The offers with the most known cards. Frames can lie so close together
/// that the titles are read in several. Then the `current` one stays, so
/// the boxes do not jump, or else the one that is darkest where the cards
/// must be dark wins, and the first of equals.
fn best_fit(offers: Vec<(Offers, f32)>, current: Option<Frame>) -> Option<Offers> {
    let rank = |(offers, dark): &(Offers, f32)| {
        let known = offers.cards.iter().flatten().count();
        (known, current == Some(offers.frame), *dark)
    };
    offers
        .into_iter()
        .reduce(|best, next| {
            if rank(&next) > rank(&best) {
                next
            } else {
                best
            }
        })
        .map(|(offers, _)| offers)
}

/// The offers behind the text read from the three cards. `None` when no
/// card has a known tier.
fn find_offers(s: &AppState, mode: AugmentMode, found: &Titles) -> Option<Offers> {
    let (titles, frame) = (&found.lines, found.frame);
    let names = card_names(s, mode)?;
    let part = tiers_request(s, mode).map(|request| s.champion_part(request));
    let part = match &part {
        Some(PartState::Ready(part, _)) => Some(part.as_ref()),
        _ => None,
    };
    let items = offers_items(titles, names);
    if !items && s.settings.overlays.augment_stats {
        let list = match mode {
            AugmentMode::AramMayhem => &s.content.mayhem_augments,
            AugmentMode::Arena => &s.content.arena_augments,
        };
        let list = match list {
            Slot::Ready(list) => list.augments.as_slice(),
            _ => &[],
        };
        let cards = titles.each_ref().map(|lines| {
            let id = best_match(lines, &names.augments)?.0;
            augment_on_champion(part, id).or_else(|| {
                Some(Offer {
                    tier: list.iter().find(|a| a.id == id)?.tier?,
                    pick_rate: None,
                    all_champions: true,
                })
            })
        });
        if cards.iter().any(Option::is_some) {
            return Some(Offers {
                items: false,
                cards,
                frame,
            });
        }
    }
    if items
        && s.settings.overlay.arena_items
        && let Some(ChampionPart::Arena {
            champion: Some(champion),
            ..
        }) = part
    {
        // Several items can share a name; the ones with Arena stats count.
        let item_names: Vec<(i64, String)> = names
            .items
            .iter()
            .filter(|(id, _)| champion.items.iter().any(|p| p.id == *id))
            .cloned()
            .collect();
        let cards = titles.each_ref().map(|lines| {
            let id = best_match(lines, &item_names)?.0;
            let pick = champion.items.iter().find(|p| p.id == id)?;
            Some(Offer {
                tier: pick.tier?,
                pick_rate: Some(pick.pick_rate),
                all_champions: false,
            })
        });
        if cards.iter().any(Option::is_some) {
            return Some(Offers {
                items: true,
                cards,
                frame,
            });
        }
    }
    None
}

/// True when the titles are closer to item names than to augment names.
fn offers_items(titles: &[Vec<String>; 3], names: &CardNames) -> bool {
    let score = |names: &[(i64, String)]| -> f32 {
        titles
            .iter()
            .filter_map(|lines| best_match(lines, names))
            .map(|(_, similarity)| similarity)
            .sum()
    };
    score(&names.items) > score(&names.augments)
}

/// An augment's tier on the player's champion.
fn augment_on_champion(part: Option<&ChampionPart>, id: i64) -> Option<Offer> {
    let (tier, pick_rate) = match part? {
        ChampionPart::Mayhem { champion, .. } => {
            let augments = &champion.as_ref()?.augments;
            (augments.iter().find(|(a, _)| *a == id)?.1, None)
        }
        ChampionPart::Arena { champion, .. } => {
            let augments = &champion.as_ref()?.augments;
            let pick = augments.iter().find(|a| a.id == id)?;
            (pick.tier?, Some(pick.pick_rate))
        }
        _ => return None,
    };
    Some(Offer {
        tier,
        pick_rate,
        all_champions: false,
    })
}

/// The id whose name is closest to one of `lines`, or to two lines in a
/// row for a title that wraps, and how close it is. `None` when no name is
/// close enough.
fn best_match(lines: &[String], names: &[(i64, String)]) -> Option<(i64, f32)> {
    let mut texts: Vec<Vec<char>> = lines.iter().map(|l| letters(l)).collect();
    for pair in lines.windows(2) {
        texts.push(letters(&pair.concat()));
    }
    let mut best = (MIN_SIMILARITY, None);
    for (id, name) in names {
        let name = letters(name);
        let score = texts
            .iter()
            .map(|t| similarity(t, &name))
            .fold(0.0, f32::max);
        if score > best.0 || (best.1.is_none() && score >= best.0) {
            best = (score, Some(*id));
        }
    }
    best.1.map(|id| (id, best.0))
}

/// The letters and digits of `text` in lower case. Text recognition is
/// unsure about spaces, quotes and capitals.
fn letters(text: &str) -> Vec<char> {
    text.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// 1 for equal texts, falling by the share of letters to change
/// (Levenshtein distance).
fn similarity(a: &[char], b: &[char]) -> f32 {
    let longest = a.len().max(b.len());
    if longest == 0 {
        return 0.0;
    }
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.iter().enumerate() {
        let mut diagonal = row[0];
        row[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let change = diagonal + usize::from(ca != cb);
            diagonal = row[j + 1];
            row[j + 1] = change.min(diagonal + 1).min(row[j] + 1);
        }
    }
    1.0 - row[b.len()] as f32 / longest as f32
}

/// The rows of the screen that the reference screen's height covers. It is
/// always centered from left to right.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Frame {
    /// Top edge as a share of the screen's height.
    top: f32,
    /// Height as a share of the screen's height.
    height: f32,
}

impl Frame {
    /// The whole screen: the game scales with the screen's height.
    pub const FULL: Frame = Frame {
        top: 0.0,
        height: 1.0,
    };

    /// The frame's place on `screen`.
    pub fn on(self, screen: Bounds<Pixels>) -> Bounds<Pixels> {
        let height = screen.size.height;
        Bounds {
            origin: point(screen.origin.x, screen.origin.y + height * self.top),
            size: size(screen.size.width, height * self.height),
        }
    }
}

/// The text on the three cards, read in one frame.
#[derive(Debug)]
#[cfg_attr(not(any(windows, target_os = "macos")), allow(dead_code))]
pub(crate) struct Titles {
    pub frame: Frame,
    /// Share of dark pixels above the title of the least dark card.
    pub dark: f32,
    /// The lines on each card.
    pub lines: [Vec<String>; 3],
}

/// The frames in which the cards can lie on a screen of this size, the
/// likeliest first. Screens of 16:9 and wider have only [`Frame::FULL`]. On
/// taller ones the game may scale with the width instead, and keep the
/// cards in the middle. A screen a little taller than 16:10 is a MacBook's
/// with a notch, where a fullscreen game can start below the notch.
#[cfg_attr(not(any(windows, target_os = "macos", test)), allow(dead_code))]
fn frames(width: f32, height: f32) -> Vec<Frame> {
    let mut frames = vec![Frame::FULL];
    let by_width = (width / height) * (REF_H / REF_W);
    if by_width > 0.99 {
        return frames;
    }
    let fit = |bottom_part: f32| Frame {
        top: 1.0 - bottom_part + (bottom_part - by_width) / 2.0,
        height: by_width,
    };
    frames.push(fit(1.0));
    let below_notch = (width / height) * (10.0 / 16.0);
    if (0.95..0.99).contains(&below_notch) {
        frames.push(Frame {
            top: 1.0 - below_notch,
            height: below_notch,
        });
        frames.push(fit(below_notch));
    }
    frames
}

/// A copy of a part of the screen, such as the strip that holds the card
/// titles.
#[cfg_attr(not(any(windows, target_os = "macos", test)), allow(dead_code))]
pub(crate) struct Strip {
    /// Four bytes per pixel: blue, green, red and one unused.
    pub bgrx: Vec<u8>,
    /// Bytes per row.
    pub stride: usize,
    /// Pixels per reference pixel.
    pub scale: f32,
}

/// A part of the reference screen to copy.
#[derive(Debug, Clone, Copy)]
#[cfg_attr(not(any(windows, target_os = "macos")), allow(dead_code))]
pub(crate) struct Area {
    /// Left, top, width and height in reference pixels.
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    /// Edge the area follows on screens of another aspect ratio.
    pub anchor: HAnchor,
}

#[cfg_attr(not(any(windows, target_os = "macos", test)), allow(dead_code))]
impl Area {
    /// The left edge on a screen `width` wide with `k` units per reference
    /// pixel.
    fn left(self, width: f32, k: f32) -> f32 {
        match self.anchor {
            HAnchor::Left => self.x * k,
            HAnchor::Center => width / 2.0 + (self.x - REF_W / 2.0) * k,
            HAnchor::Right => width - (REF_W - self.x) * k,
        }
    }
}

#[cfg_attr(not(any(windows, target_os = "macos", test)), allow(dead_code))]
impl Strip {
    /// Left edge and width of the strip on the reference screen.
    fn span(centers: [f32; 3]) -> (f32, f32) {
        let left = centers[0] - CARD_HALF;
        (left, centers[2] + CARD_HALF - left)
    }

    /// Blue, green and red of the pixel at (`x`, `y`), counted from the
    /// strip's corner. `None` outside.
    pub fn pixel(&self, x: usize, y: usize) -> Option<[u8; 3]> {
        let at = y * self.stride + x * 4;
        self.bgrx.get(at..at + 3)?.try_into().ok()
    }

    /// True when the pixel at (`x`, `y`) is dark. Pixels outside are not.
    fn is_dark(&self, x: usize, y: usize) -> bool {
        self.pixel(x, y)
            .is_some_and(|p| p.iter().all(|c| *c <= DARK))
    }
}

/// True when the strip shows three cards: each is dark above its title.
#[cfg_attr(not(any(windows, target_os = "macos", test)), allow(dead_code))]
fn cards_shown(strip: &Strip, centers: [f32; 3]) -> bool {
    dark_shares(strip, centers)
        .iter()
        .all(|share| *share >= DARK_SHARE)
}

/// The share of dark pixels above each card's title.
#[cfg_attr(not(any(windows, target_os = "macos", test)), allow(dead_code))]
fn dark_shares(strip: &Strip, centers: [f32; 3]) -> [f32; 3] {
    let (left, _) = Strip::span(centers);
    let px = |n: f32| (n * strip.scale) as usize;
    centers.map(|center| {
        let xs = px(center - 110.0 - left)..px(center + 110.0 - left);
        let ys = px(DARK_ROWS.0 - STRIP.0)..px(DARK_ROWS.1 - STRIP.0);
        let (mut dark, mut all) = (0, 0);
        for y in ys.step_by(4) {
            for x in xs.clone().step_by(4) {
                all += 1;
                dark += usize::from(strip.is_dark(x, y));
            }
        }
        dark as f32 / all.max(1) as f32
    })
}

/// The name Vision has for the language of `locale` (`en_US`). It knows one
/// variant of most languages, and names Chinese by its script. A request
/// with a name it does not know fails.
#[cfg(any(target_os = "macos", test))]
fn vision_language(locale: &str) -> String {
    match locale.split(['_', '-']).next().unwrap_or_default() {
        "en" => "en-US".to_owned(),
        "es" => "es-ES".to_owned(),
        "zh" if locale.ends_with("TW") => "zh-Hant".to_owned(),
        "zh" => "zh-Hans".to_owned(),
        _ => locale.replace('_', "-"),
    }
}

#[cfg(windows)]
pub(crate) mod screen {
    use windows::Globalization::Language;
    use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
    use windows::Media::Ocr::OcrEngine;
    use windows::Storage::Streams::DataWriter;
    use windows::Win32::Graphics::Gdi::{
        BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleBitmap, CreateCompatibleDC,
        DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, GetDIBits, HALFTONE, ReleaseDC, SRCCOPY,
        SelectObject, SetStretchBltMode, StretchBlt,
    };
    use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN};
    use windows::core::HSTRING;

    use super::{Area, CARD_HALF, Frame, STRIP, Strip, Titles, cards_shown, dark_shares, frames};
    use crate::views::overlay_widgets::{HAnchor, REF_H};

    /// Screens lower than this are read at twice their size, because the
    /// titles are too small for text recognition below it.
    const FULL_SIZE_HEIGHT: i32 = 1300;

    /// Reads text with Windows' text recognition.
    pub struct Reader(OcrEngine);

    impl Reader {
        /// A reader for the language of `locale` (`en_US`), or for the
        /// user's Windows languages when Windows cannot read that one.
        pub fn new(locale: &str) -> Option<Reader> {
            let tag = HSTRING::from(locale.replace('_', "-"));
            let engine = Language::CreateLanguage(&tag)
                .and_then(|language| OcrEngine::TryCreateFromLanguage(&language))
                .or_else(|_| OcrEngine::TryCreateFromUserProfileLanguages());
            match engine {
                Ok(engine) => Some(Reader(engine)),
                Err(e) => {
                    tracing::warn!(error = %e, "Windows text recognition is unavailable; augment tiers stay hidden and CSM counts in tens");
                    None
                }
            }
        }

        /// The text on the cards in each frame that seems to show them.
        pub fn titles(&self, centers: [f32; 3]) -> Vec<Titles> {
            // SAFETY: plain queries without pointers.
            let (width, height) =
                unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) };
            frames(width as f32, height as f32)
                .into_iter()
                .filter_map(|frame| self.titles_in(frame, centers))
                .collect()
        }

        fn titles_in(&self, frame: Frame, centers: [f32; 3]) -> Option<Titles> {
            let strip = capture(centers, frame)?;
            if !cards_shown(&strip, centers) {
                return None;
            }
            let (left, _) = Strip::span(centers);
            let lines = centers.map(|center| {
                let x = ((center - CARD_HALF - left) * strip.scale) as usize;
                self.lines(&strip, x).unwrap_or_else(|e| {
                    tracing::debug!(error = %e, "text recognition failed");
                    Vec::new()
                })
            });
            Some(Titles {
                frame,
                dark: dark_shares(&strip, centers).into_iter().fold(1.0, f32::min),
                lines,
            })
        }

        /// The text on the card that starts `x` pixels into the strip.
        fn lines(&self, strip: &Strip, x: usize) -> windows::core::Result<Vec<String>> {
            let width = ((2.0 * CARD_HALF * strip.scale) as usize).min(strip.stride / 4 - x);
            let card: Vec<u8> = strip
                .bgrx
                .chunks_exact(strip.stride)
                .flat_map(|row| &row[x * 4..(x + width) * 4])
                .copied()
                .collect();
            self.recognize(&card, width)
        }

        /// The lines of text in a picture `width` pixels wide, with four
        /// bytes per pixel. Empty when recognition fails.
        pub fn text(&self, bgrx: Vec<u8>, width: usize) -> Vec<String> {
            self.recognize(&bgrx, width).unwrap_or_else(|e| {
                tracing::debug!(error = %e, "text recognition failed");
                Vec::new()
            })
        }

        fn recognize(&self, bgrx: &[u8], width: usize) -> windows::core::Result<Vec<String>> {
            let writer = DataWriter::new()?;
            writer.WriteBytes(bgrx)?;
            let bitmap = SoftwareBitmap::CreateCopyFromBuffer(
                &writer.DetachBuffer()?,
                BitmapPixelFormat::Bgra8,
                width as i32,
                (bgrx.len() / 4 / width.max(1)) as i32,
            )?;
            let text = self.0.RecognizeAsync(&bitmap)?.get()?;
            text.Lines()?
                .into_iter()
                .map(|line| Ok(line.Text()?.to_string_lossy()))
                .collect()
        }
    }

    /// Windows lets every program copy the screen.
    pub fn allowed() -> bool {
        true
    }

    /// There is nothing to ask for.
    pub fn request() -> bool {
        true
    }

    /// Copies the strip with the card titles.
    fn capture(centers: [f32; 3], frame: Frame) -> Option<Strip> {
        let (x, w) = Strip::span(centers);
        let area = Area {
            x,
            y: STRIP.0,
            w,
            h: STRIP.1 - STRIP.0,
            anchor: HAnchor::Center,
        };
        // SAFETY: a plain query without pointers.
        let height = unsafe { GetSystemMetrics(SM_CYSCREEN) };
        copy(area, frame, if height < FULL_SIZE_HEIGHT { 2 } else { 1 })
    }

    /// Copies `area` of `frame` from the primary screen, which the overlays
    /// use too, `zoom` times as large.
    pub fn copy(area: Area, frame: Frame, zoom: i32) -> Option<Strip> {
        // SAFETY: plain GDI calls. Every object made here is released below,
        // and `bgrx` has room for the rows `GetDIBits` writes.
        unsafe {
            let (sw, sh) = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
            let k = sh as f32 * frame.height / REF_H;
            let x = area.left(sw as f32, k) as i32;
            let y = (sh as f32 * frame.top + area.y * k) as i32;
            let (w, h) = ((area.w * k) as i32, (area.h * k) as i32);
            if w <= 0 || h <= 0 {
                return None;
            }
            let (out_w, out_h) = (w * zoom, h * zoom);

            let screen = GetDC(None);
            let memory = CreateCompatibleDC(Some(screen));
            let bitmap = CreateCompatibleBitmap(screen, out_w, out_h);
            let old = SelectObject(memory, bitmap.into());
            SetStretchBltMode(memory, HALFTONE);
            let copied = StretchBlt(
                memory,
                0,
                0,
                out_w,
                out_h,
                Some(screen),
                x,
                y,
                w,
                h,
                SRCCOPY,
            )
            .as_bool();
            SelectObject(memory, old);
            let mut info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: out_w,
                    // Negative: rows from top to bottom.
                    biHeight: -out_h,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let stride = out_w as usize * 4;
            let mut bgrx = vec![0u8; stride * out_h as usize];
            let rows = GetDIBits(
                memory,
                bitmap,
                0,
                out_h as u32,
                Some(bgrx.as_mut_ptr().cast()),
                &mut info,
                DIB_RGB_COLORS,
            );
            let _ = DeleteObject(bitmap.into());
            let _ = DeleteDC(memory);
            ReleaseDC(None, screen);
            (copied && rows == out_h).then_some(Strip {
                bgrx,
                stride,
                scale: k * zoom as f32,
            })
        }
    }
}

#[cfg(target_os = "macos")]
pub(crate) mod screen {
    use std::ffi::{CStr, CString, c_char, c_void};
    use std::sync::Arc;

    use core_graphics::access::ScreenCaptureAccess;
    use core_graphics::base::{
        kCGBitmapByteOrder32Little, kCGImageAlphaNoneSkipFirst, kCGRenderingIntentDefault,
    };
    use core_graphics::color_space::CGColorSpace;
    use core_graphics::data_provider::CGDataProvider;
    use core_graphics::display::CGDisplay;
    use core_graphics::geometry::{CGPoint, CGRect, CGSize};
    use core_graphics::image::{CGImage, CGImageRef};
    use objc::rc::autoreleasepool;
    use objc::runtime::{BOOL, NO, Object};
    use objc::{class, msg_send, sel, sel_impl};

    use super::{
        Area, CARD_HALF, Frame, STRIP, Strip, Titles, cards_shown, dark_shares, frames,
        vision_language,
    };
    use crate::views::overlay_widgets::{REF_H, REF_W};

    #[link(name = "Vision", kind = "framework")]
    unsafe extern "C" {}

    /// Reads text with Apple's Vision framework.
    pub struct Reader {
        /// Language to read, as Vision names it (`en-US`).
        language: CString,
    }

    impl Reader {
        /// A reader for the language of `locale` (`en_US`). `None` without
        /// the Screen Recording permission.
        pub fn new(locale: &str) -> Option<Reader> {
            if !allowed() {
                tracing::warn!(
                    "no Screen Recording permission; augment tiers stay hidden until Riftlight \
                     gets it and restarts"
                );
                return None;
            }
            let language = CString::new(vision_language(locale)).ok()?;
            Some(Reader { language })
        }

        /// The text on the cards in each frame that seems to show them.
        pub fn titles(&self, centers: [f32; 3]) -> Vec<Titles> {
            let size = CGDisplay::main().bounds().size;
            frames(size.width as f32, size.height as f32)
                .into_iter()
                .filter_map(|frame| self.titles_in(frame, centers))
                .collect()
        }

        fn titles_in(&self, frame: Frame, centers: [f32; 3]) -> Option<Titles> {
            let screen = CGDisplay::main();
            let bounds = screen.bounds();
            // Points per reference pixel.
            let k = bounds.size.height * f64::from(frame.height) / f64::from(REF_H);
            let top = bounds.origin.y + bounds.size.height * f64::from(frame.top);
            let (left, width) = Strip::span(centers);
            let Some(image) = screen.image_for_rect(rect(
                bounds.origin.x + bounds.size.width / 2.0 + f64::from(left - REF_W / 2.0) * k,
                top + f64::from(STRIP.0) * k,
                f64::from(width) * k,
                f64::from(STRIP.1 - STRIP.0) * k,
            )) else {
                tracing::debug!("macOS gave no copy of the screen");
                return None;
            };
            if image.bits_per_pixel() != 32 {
                tracing::debug!(
                    bits = image.bits_per_pixel(),
                    "the copy of the screen has an unknown pixel format"
                );
                return None;
            }
            // Retina screens have more pixels than points.
            let scale = image.width() as f32 / width;
            let strip = Strip {
                bgrx: image.data().bytes().to_vec(),
                stride: image.bytes_per_row(),
                scale,
            };
            let dark = dark_shares(&strip, centers);
            tracing::trace!(
                ?frame,
                screen_width = bounds.size.width,
                screen_height = bounds.size.height,
                strip_width = image.width(),
                strip_height = image.height(),
                ?dark,
                "looked for cards"
            );
            if !cards_shown(&strip, centers) {
                return None;
            }
            let lines = centers.map(|center| {
                let card = rect(
                    f64::from((center - CARD_HALF - left) * scale),
                    0.0,
                    f64::from(2.0 * CARD_HALF * scale),
                    image.height() as f64,
                );
                image
                    .cropped(card)
                    .map(|card| self.lines(&card))
                    .unwrap_or_default()
            });
            Some(Titles {
                frame,
                dark: dark.into_iter().fold(1.0, f32::min),
                lines,
            })
        }

        /// The lines of text in a picture `width` pixels wide, with four
        /// bytes per pixel.
        pub fn text(&self, bgrx: Vec<u8>, width: usize) -> Vec<String> {
            let height = bgrx.len() / 4 / width.max(1);
            if height == 0 {
                return Vec::new();
            }
            let image = CGImage::new(
                width,
                height,
                8,
                32,
                width * 4,
                &CGColorSpace::create_device_rgb(),
                kCGImageAlphaNoneSkipFirst | kCGBitmapByteOrder32Little,
                &CGDataProvider::from_buffer(Arc::new(bgrx)),
                false,
                kCGRenderingIntentDefault,
            );
            self.lines(&image)
        }

        /// The lines of text in `image`. Older macOS versions do not know
        /// every language; English then still reads Latin letters.
        fn lines(&self, image: &CGImage) -> Vec<String> {
            recognize(image, &self.language)
                .or_else(|| recognize(image, c"en-US"))
                .unwrap_or_default()
        }
    }

    /// The lines of text in `image`, or `None` when Vision fails, as it does
    /// for a language it does not know.
    fn recognize(image: &CGImage, language: &CStr) -> Option<Vec<String>> {
        let image: *const CGImageRef = &**image;
        // SAFETY: standard Vision calls. `image` outlives them, objects
        // made with `new` or `alloc` are released, and every returned
        // object is checked for nil by the loop bounds or `is_null`.
        autoreleasepool(|| unsafe {
            let language: *mut Object =
                msg_send![class!(NSString), stringWithUTF8String: language.as_ptr()];
            let languages: *mut Object = msg_send![class!(NSArray), arrayWithObject: language];
            let request: *mut Object = msg_send![class!(VNRecognizeTextRequest), new];
            let _: () = msg_send![request, setRecognitionLanguages: languages];
            let _: () = msg_send![request, setUsesLanguageCorrection: NO];
            let options: *mut Object = msg_send![class!(NSDictionary), dictionary];
            let handler: *mut Object = msg_send![class!(VNImageRequestHandler), alloc];
            let handler: *mut Object = msg_send![
                handler,
                initWithCGImage: image.cast::<c_void>()
                options: options
            ];
            let requests: *mut Object = msg_send![class!(NSArray), arrayWithObject: request];
            let mut error: *mut Object = std::ptr::null_mut();
            let error_out: *mut *mut Object = &mut error;
            let done: BOOL = msg_send![handler, performRequests: requests error: error_out];
            let mut lines = Vec::new();
            if done == NO {
                let text: *mut Object = msg_send![error, localizedDescription];
                let text: *const c_char = msg_send![text, UTF8String];
                let error = (!text.is_null()).then(|| CStr::from_ptr(text).to_string_lossy());
                tracing::debug!(?language, ?error, "text recognition failed");
            } else {
                let results: *mut Object = msg_send![request, results];
                let count: usize = msg_send![results, count];
                for i in 0..count {
                    let found: *mut Object = msg_send![results, objectAtIndex: i];
                    let best: *mut Object = msg_send![found, topCandidates: 1usize];
                    let best: *mut Object = msg_send![best, firstObject];
                    let text: *mut Object = msg_send![best, string];
                    let text: *const c_char = msg_send![text, UTF8String];
                    if !text.is_null() {
                        lines.push(CStr::from_ptr(text).to_string_lossy().into_owned());
                    }
                }
            }
            let _: () = msg_send![handler, release];
            let _: () = msg_send![request, release];
            (done != NO).then_some(lines)
        })
    }

    /// True when Riftlight has the Screen Recording permission. Does not
    /// ask for it.
    pub fn allowed() -> bool {
        ScreenCaptureAccess.preflight()
    }

    /// Asks for the Screen Recording permission and returns whether
    /// Riftlight has it. macOS shows its question only the first time.
    pub fn request() -> bool {
        ScreenCaptureAccess.request()
    }

    /// Copies `area` of `frame` from the main screen. Retina screens give more pixels
    /// than points, so `_zoom` is not needed.
    pub fn copy(area: Area, frame: Frame, _zoom: i32) -> Option<Strip> {
        let screen = CGDisplay::main();
        let bounds = screen.bounds();
        // Points per reference pixel.
        let height = bounds.size.height as f32;
        let k = height * frame.height / REF_H;
        let image = screen.image_for_rect(rect(
            bounds.origin.x + f64::from(area.left(bounds.size.width as f32, k)),
            bounds.origin.y + f64::from(height * frame.top + area.y * k),
            f64::from(area.w * k),
            f64::from(area.h * k),
        ))?;
        (image.bits_per_pixel() == 32).then(|| Strip {
            bgrx: image.data().bytes().to_vec(),
            stride: image.bytes_per_row(),
            scale: image.width() as f32 / area.w,
        })
    }

    fn rect(x: f64, y: f64, width: f64, height: f64) -> CGRect {
        CGRect::new(&CGPoint::new(x, y), &CGSize::new(width, height))
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
pub(crate) mod screen {
    use super::{Area, Frame, Strip, Titles};

    /// League does not run here, so nothing is read.
    pub struct Reader;

    impl Reader {
        pub fn new(_locale: &str) -> Option<Reader> {
            None
        }

        pub fn titles(&self, _centers: [f32; 3]) -> Vec<Titles> {
            Vec::new()
        }

        pub fn text(&self, _bgrx: Vec<u8>, _width: usize) -> Vec<String> {
            Vec::new()
        }
    }

    pub fn allowed() -> bool {
        false
    }

    pub fn request() -> bool {
        false
    }

    pub fn copy(_area: Area, _frame: Frame, _zoom: i32) -> Option<Strip> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn find(lines: &[&str]) -> Option<&'static str> {
        const NAMES: [&str; 6] = [
            "Tooth Fairy",
            "Warmog's Armor",
            "Upgrade Immolate",
            "Upgrade Sword of Blossoming Dawn",
            "Goliath",
            "Größenwahn",
        ];
        let lines: Vec<String> = lines.iter().map(|l| (*l).to_owned()).collect();
        let names: Vec<(i64, String)> = (0..).zip(NAMES.map(str::to_owned)).collect();
        best_match(&lines, &names).map(|(i, _)| NAMES[i as usize])
    }

    #[test]
    fn titles_match_despite_misread_letters() {
        assert_eq!(find(&["Tooth Fairy", "Damage"]), Some("Tooth Fairy"));
        assert_eq!(find(&["Tooth Falry"]), Some("Tooth Fairy"));
        assert_eq!(find(&["Warmog s Armor"]), Some("Warmog's Armor"));
        assert_eq!(find(&["GOLIATH"]), Some("Goliath"));
        assert_eq!(find(&["GröBenwahn"]), Some("Größenwahn"));
        assert_eq!(
            find(&["Upgrade Sword of", "Blossoming Dawn", "Utility"]),
            Some("Upgrade Sword of Blossoming Dawn")
        );
    }

    #[test]
    fn other_text_matches_nothing() {
        assert_eq!(find(&[]), None);
        assert_eq!(find(&["", "Damage"]), None);
        assert_eq!(find(&["Upgrade Zhonya's"]), None);
        assert_eq!(find(&["Tooth"]), None);
    }

    #[test]
    fn item_cards_are_not_taken_for_augments() {
        let named = |names: &[&str]| (0..).zip(names.iter().map(|n| (*n).to_owned())).collect();
        let names = CardNames {
            locale: "en_US".into(),
            augments: named(&["Dual Wield", "Goliath"]),
            items: named(&["Goredrinker", "Twilight's Edge", "Warmog's Armor"]),
        };
        let items = |titles: [&str; 3]| offers_items(&titles.map(|t| vec![t.to_owned()]), &names);
        // One line that looks like an augment does not decide for all three.
        assert!(items(["Warmog's Armor", "Goliath", "Goredrinker"]));
        assert!(!items(["Goliath", "Dual Wield", "Twilight's Edge"]));
        assert!(!items(["", "", ""]));
    }

    #[test]
    fn taller_screens_have_more_frames() {
        // 16:9 and wider.
        for (w, h) in [(1920.0, 1080.0), (1366.0, 768.0), (3440.0, 1440.0)] {
            assert_eq!(frames(w, h), [Frame::FULL], "{w}x{h}");
        }
        let px = |h: f32, f: &Frame| ((f.top * h).round(), (f.height * h).round());
        // 16:10: the whole screen, or 16:9 in the middle.
        let found = frames(1440.0, 900.0);
        assert_eq!(found.len(), 2);
        assert_eq!(px(900.0, &found[1]), (45.0, 810.0));
        // 14 inch MacBook: 16:10 below a notch of 37 points.
        let found: Vec<_> = frames(1512.0, 982.0).iter().map(|f| px(982.0, f)).collect();
        assert_eq!(
            found,
            [(0.0, 982.0), (66.0, 851.0), (37.0, 945.0), (84.0, 851.0)]
        );
        // 4:3 has no notch.
        assert_eq!(frames(1600.0, 1200.0).len(), 2);
    }

    #[test]
    fn a_frame_moves_the_boxes_with_the_cards() {
        let px = gpui::px;
        let screen = Bounds {
            origin: point(px(0.0), px(0.0)),
            size: size(px(1440.0), px(900.0)),
        };
        assert_eq!(Frame::FULL.on(screen), screen);
        let on = frames(1440.0, 900.0)[1].on(screen);
        assert!((f32::from(on.origin.y) - 45.0).abs() < 0.01);
        assert!((f32::from(on.size.height) - 810.0).abs() < 0.01);
        assert_eq!(on.size.width, screen.size.width);
    }

    #[test]
    fn the_best_frame_wins_and_stays() {
        let [full, fit] = frames(1440.0, 900.0)[..] else {
            panic!("16:10 has two frames");
        };
        let offers = |known: usize, frame| Offers {
            items: false,
            cards: std::array::from_fn(|i| {
                (i < known).then_some(Offer {
                    tier: 1,
                    pick_rate: None,
                    all_champions: false,
                })
            }),
            frame,
        };
        let best = |a, b, current| best_fit(vec![a, b], current).map(|o| o.frame);
        let (a, b) = ((offers(3, full), 0.8), (offers(3, fit), 0.9));
        assert_eq!(best(a, b, None), Some(fit));
        assert_eq!(best(a, b, Some(full)), Some(full));
        assert_eq!(best((a.0, 0.9), b, None), Some(full));
        // More known cards count more than the current frame.
        assert_eq!(best((offers(1, full), 1.0), b, Some(full)), Some(fit));
        assert_eq!(best_fit(Vec::new(), Some(full)), None);
    }

    #[test]
    fn vision_gets_language_names_it_knows() {
        for (locale, name) in [
            ("en_US", "en-US"),
            ("en_GB", "en-US"),
            ("es_MX", "es-ES"),
            ("de_DE", "de-DE"),
            ("zh_CN", "zh-Hans"),
            ("zh_MY", "zh-Hans"),
            ("zh_TW", "zh-Hant"),
        ] {
            assert_eq!(vision_language(locale), name);
        }
    }

    #[test]
    fn areas_follow_their_edge() {
        let area = |anchor| Area {
            x: 1900.0,
            y: 0.0,
            w: 50.0,
            h: 20.0,
            anchor,
        };
        // 2560x1080: wider than the reference screen.
        let left = |anchor| area(anchor).left(2560.0, 0.96).round();
        assert_eq!(left(HAnchor::Left), 1824.0);
        assert_eq!(left(HAnchor::Center), 2144.0);
        assert_eq!(left(HAnchor::Right), 2464.0);
    }

    #[test]
    fn cards_are_dark_above_their_titles() {
        let centers = card_centers(AugmentMode::AramMayhem);
        let (left, width) = Strip::span(centers);
        let (w, h) = (width as usize, (STRIP.1 - STRIP.0) as usize);
        // A bright screen with dark cards at the first `cards` centers.
        let strip = |cards: usize| {
            let mut bgrx = vec![200u8; w * h * 4];
            for center in &centers[..cards] {
                let from = (center - left - 140.0) as usize;
                for y in 0..h {
                    for x in from..from + 280 {
                        bgrx[(y * w + x) * 4..][..4].fill(20);
                    }
                }
            }
            Strip {
                bgrx,
                stride: w * 4,
                scale: 1.0,
            }
        };
        assert!(cards_shown(&strip(3), centers));
        assert!(!cards_shown(&strip(2), centers));
        assert!(!cards_shown(&strip(0), centers));
    }
}
