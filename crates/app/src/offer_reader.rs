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
//! - Windows: GDI copies the screen and `Windows.Media.Ocr` reads it. The
//!   game must run Borderless or Windowed, like for every overlay.
//! - macOS: CoreGraphics copies the screen and Vision reads it. macOS asks
//!   the player for the Screen Recording permission.
//! - Other platforms read nothing.
//!
//! Demo mode does not start the reader; [`crate::demo`] sets the offers.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{App, AppContext, Context, Entity};
use rl_engine::content::{AugmentMode, CardNames, ContentRequest};
use rl_engine::{ChampionPart, Command, PartKey, PartRequest};

use crate::content::Slot;
use crate::state::{AppState, PartState};
use crate::views::overlay_widgets::{HAnchor, REF_W, my_champion};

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
    cx.observe(state, move |state, cx| {
        if !reading.get() && offer_mode(state.read(cx)).is_some() {
            reading.set(true);
            read(state, Rc::clone(&reading), cx);
        }
    })
    .detach();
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
                _ => None,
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
                let offers = offer_mode(s)
                    .zip(titles.as_ref())
                    .and_then(|(mode, titles)| find_offers(s, mode, titles));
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

/// The offers behind the text read from the three cards. `None` when no
/// card has a known tier.
fn find_offers(s: &AppState, mode: AugmentMode, titles: &[Vec<String>; 3]) -> Option<Offers> {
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
            return Some(Offers { items: true, cards });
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
    let (left, _) = Strip::span(centers);
    let px = |n: f32| (n * strip.scale) as usize;
    centers.iter().all(|center| {
        let xs = px(center - 110.0 - left)..px(center + 110.0 - left);
        let ys = px(DARK_ROWS.0 - STRIP.0)..px(DARK_ROWS.1 - STRIP.0);
        let (mut dark, mut all) = (0, 0);
        for y in ys.step_by(4) {
            for x in xs.clone().step_by(4) {
                all += 1;
                dark += usize::from(strip.is_dark(x, y));
            }
        }
        all > 0 && dark as f32 >= all as f32 * DARK_SHARE
    })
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

    use super::{Area, CARD_HALF, STRIP, Strip, cards_shown};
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

        /// The lines of text on each card, or `None` when no cards show.
        pub fn titles(&self, centers: [f32; 3]) -> Option<[Vec<String>; 3]> {
            let strip = capture(centers)?;
            if !cards_shown(&strip, centers) {
                return None;
            }
            let (left, _) = Strip::span(centers);
            Some(centers.map(|center| {
                let x = ((center - CARD_HALF - left) * strip.scale) as usize;
                self.lines(&strip, x).unwrap_or_else(|e| {
                    tracing::debug!(error = %e, "text recognition failed");
                    Vec::new()
                })
            }))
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

    /// Copies the strip with the card titles.
    fn capture(centers: [f32; 3]) -> Option<Strip> {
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
        copy(area, if height < FULL_SIZE_HEIGHT { 2 } else { 1 })
    }

    /// Copies `area` from the primary screen, which the overlays use too,
    /// `zoom` times as large.
    pub fn copy(area: Area, zoom: i32) -> Option<Strip> {
        // SAFETY: plain GDI calls. Every object made here is released below,
        // and `bgrx` has room for the rows `GetDIBits` writes.
        unsafe {
            let (sw, sh) = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
            let k = sh as f32 / REF_H;
            let x = area.left(sw as f32, k) as i32;
            let y = (area.y * k) as i32;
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

    use super::{Area, CARD_HALF, STRIP, Strip, cards_shown};
    use crate::views::overlay_widgets::{REF_H, REF_W};

    #[link(name = "Vision", kind = "framework")]
    unsafe extern "C" {}

    /// Reads text with Apple's Vision framework.
    pub struct Reader {
        /// Language to read, as Vision names it (`en-US`).
        language: CString,
    }

    impl Reader {
        /// A reader for the language of `locale` (`en_US`). The first call
        /// makes macOS ask for the Screen Recording permission.
        pub fn new(locale: &str) -> Option<Reader> {
            if !ScreenCaptureAccess.preflight() && !ScreenCaptureAccess.request() {
                tracing::warn!(
                    "no Screen Recording permission; augment tiers stay hidden until Riftlight \
                     gets it and restarts"
                );
                return None;
            }
            let language = CString::new(locale.replace('_', "-")).ok()?;
            Some(Reader { language })
        }

        /// The lines of text on each card, or `None` when no cards show.
        pub fn titles(&self, centers: [f32; 3]) -> Option<[Vec<String>; 3]> {
            let screen = CGDisplay::main();
            let bounds = screen.bounds();
            // Points per reference pixel.
            let k = bounds.size.height / f64::from(REF_H);
            let (left, width) = Strip::span(centers);
            let image = screen.image_for_rect(rect(
                bounds.origin.x + bounds.size.width / 2.0 + f64::from(left - REF_W / 2.0) * k,
                bounds.origin.y + f64::from(STRIP.0) * k,
                f64::from(width) * k,
                f64::from(STRIP.1 - STRIP.0) * k,
            ))?;
            if image.bits_per_pixel() != 32 {
                return None;
            }
            // Retina screens have more pixels than points.
            let scale = image.width() as f32 / width;
            let strip = Strip {
                bgrx: image.data().bytes().to_vec(),
                stride: image.bytes_per_row(),
                scale,
            };
            if !cards_shown(&strip, centers) {
                return None;
            }
            Some(centers.map(|center| {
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
            }))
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

        fn lines(&self, image: &CGImage) -> Vec<String> {
            let image: *const CGImageRef = &**image;
            // SAFETY: standard Vision calls. `image` outlives them, objects
            // made with `new` or `alloc` are released, and every returned
            // object is checked for nil by the loop bounds or `is_null`.
            autoreleasepool(|| unsafe {
                let language: *mut Object =
                    msg_send![class!(NSString), stringWithUTF8String: self.language.as_ptr()];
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
                let error: *mut *mut Object = std::ptr::null_mut();
                let done: BOOL = msg_send![handler, performRequests: requests error: error];
                let mut lines = Vec::new();
                if done != NO {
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
                lines
            })
        }
    }

    /// True when Riftlight has the Screen Recording permission. Does not
    /// ask for it.
    pub fn allowed() -> bool {
        ScreenCaptureAccess.preflight()
    }

    /// Copies `area` from the main screen. Retina screens give more pixels
    /// than points, so `_zoom` is not needed.
    pub fn copy(area: Area, _zoom: i32) -> Option<Strip> {
        let screen = CGDisplay::main();
        let bounds = screen.bounds();
        // Points per reference pixel.
        let k = (bounds.size.height / f64::from(REF_H)) as f32;
        let image = screen.image_for_rect(rect(
            bounds.origin.x + f64::from(area.left(bounds.size.width as f32, k)),
            bounds.origin.y + f64::from(area.y * k),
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
    use super::{Area, Strip};

    /// League does not run here, so nothing is read.
    pub struct Reader;

    impl Reader {
        pub fn new(_locale: &str) -> Option<Reader> {
            None
        }

        pub fn titles(&self, _centers: [f32; 3]) -> Option<[Vec<String>; 3]> {
            None
        }

        pub fn text(&self, _bgrx: Vec<u8>, _width: usize) -> Vec<String> {
            Vec::new()
        }
    }

    pub fn allowed() -> bool {
        false
    }

    pub fn copy(_area: Area, _zoom: i32) -> Option<Strip> {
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
