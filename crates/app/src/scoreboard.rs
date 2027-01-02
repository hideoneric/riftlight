//! Watches whether League's scoreboard is open, for the item difference
//! that sits on it.
//!
//! No API reports the scoreboard, so while a Summoner's Rift game is in
//! front, [`watch`] looks at the keys that open it, which the engine reads
//! from League's settings (`EngineEvent::ScoreboardKeys`):
//!
//! - The hold key (Tab by default) keeps the scoreboard open while it is
//!   down. Its state is read every [`POLL_EVERY`].
//! - The toggle key (O by default) opens and closes it with each press. The
//!   presses cannot be counted: a press can go to the chat, and Esc closes
//!   the scoreboard too. So a press only makes [`watch`] look at the screen
//!   for the golden line under the scoreboard's header, like a screenshot,
//!   and look again every [`LOOK_EVERY`] until the line is gone. A hold key
//!   that types a character is handled the same way.
//!
//! It only reads the state of those keys. It installs no hook, sends no
//! input and never touches the game's process, and the pixels stay in
//! memory.
//!
//! - Windows: `GetAsyncKeyState`, and GDI copies the screen.
//! - macOS: `CGEventSourceKeyState`, and CoreGraphics copies the screen when
//!   the player has given the Screen Recording permission. Without it the
//!   toggle key shows nothing.
//! - Other platforms never see an open scoreboard.
//!
//! Demo mode does not start the watcher; `main.rs` sets the state.

use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{App, AppContext, Entity};
use rl_engine::{KeyChord, ScoreboardKeys};

use crate::offer_reader::{Area, Frame, Strip, screen};
use crate::state::{AppState, LiveUpdated};
use crate::views::overlay_widgets::HAnchor;

/// Map number of Summoner's Rift.
const SUMMONERS_RIFT: u32 = 11;
/// Time between two looks at the keys.
const POLL_EVERY: Duration = Duration::from_millis(40);
/// Time between two looks at the screen.
const LOOK_EVERY: Duration = Duration::from_millis(120);
/// How long to look for the scoreboard after a press of the toggle key.
const LOOK_FOR: Duration = Duration::from_secs(1);

/// The part of the reference screen (see `overlay_widgets`) that holds the
/// line under the scoreboard's header.
const LINE_AREA: Area = Area {
    x: 690.0,
    y: 306.0,
    w: 620.0,
    h: 26.0,
    anchor: HAnchor::Center,
};
/// Rows that can hold the line. It is at 318.
const LINE_ROWS: (f32, f32) = (312.0, 324.0);
/// Where to look for the line, left and right of the middle.
const LINE_COLUMNS: [f32; 8] = [700.0, 780.0, 850.0, 900.0, 1100.0, 1150.0, 1220.0, 1300.0];
/// Columns that must show the line. The mouse can cover one.
const MIN_COLUMNS: usize = 7;
/// How much redder the line is than the panel above and below it.
const LINE_CONTRAST: u8 = 20;
/// The panel around the line has no channel brighter than this.
const PANEL_DARK: u8 = 72;

/// Follows the scoreboard of the running game. Call once.
pub fn watch(state: &Entity<AppState>, cx: &mut App) {
    // Everything `wanted` looks at notifies the state when it changes, so
    // nothing runs outside of a game.
    let watching = Rc::new(Cell::new(false));
    cx.observe(state, move |state, cx| {
        if !watching.get() && wanted(state.read(cx)) {
            watching.set(true);
            follow(&state, Rc::clone(&watching), cx);
        }
    })
    .detach();
}

/// True while the item difference could show: it is on, and a Summoner's
/// Rift game is in front.
fn wanted(s: &AppState) -> bool {
    s.settings.overlay.enabled
        && s.settings.overlays.item_value_difference
        && !s.overlay_ui.game_in_background
        && s.live_game
            .as_ref()
            .is_some_and(|l| l.data.game_data.map_number == SUMMONERS_RIFT)
}

/// Looks at the keys until the game ends or goes to the background.
fn follow(state: &Entity<AppState>, watching: Rc<Cell<bool>>, cx: &mut App) {
    let weak = state.downgrade();
    cx.spawn(async move |cx| {
        let background = cx.background_executor().clone();
        let mut tracker = Tracker::new(Instant::now());
        loop {
            let Some(state) = weak.upgrade() else {
                return;
            };
            let Ok(keys) = cx.read_entity(&state, |s, _| {
                wanted(s).then(|| Keys::read(&s.scoreboard_keys))
            }) else {
                return;
            };
            if let Some(keys) = keys
                && tracker.look_at_screen(keys, Instant::now())
            {
                let shown = background.spawn(async { shows_scoreboard() }).await;
                tracker.looked(shown, Instant::now());
            }
            let open = keys.is_some() && tracker.open();
            let updated = cx.update_entity(&state, |s, cx| {
                if s.overlay_ui.scoreboard_open != open {
                    tracing::debug!(open, "scoreboard");
                    s.overlay_ui.scoreboard_open = open;
                    // Only the overlays show it, so the main window does
                    // not redraw.
                    cx.emit(LiveUpdated);
                }
            });
            if updated.is_err() {
                return;
            }
            if keys.is_none() {
                watching.set(false);
                return;
            }
            drop(state);
            background.timer(POLL_EVERY).await;
        }
    })
    .detach();
}

/// The state of the scoreboard keys.
#[derive(Debug, Clone, Copy, Default)]
struct Keys {
    /// A hold key is down.
    hold: bool,
    /// A key is or was down that may have opened or closed the scoreboard.
    maybe: bool,
    /// The key that makes Tab switch windows is down (Alt, or Cmd on macOS).
    switcher: bool,
}

impl Keys {
    fn read(keys: &ScoreboardKeys) -> Keys {
        let held = |chord: &KeyChord| {
            input::is_down(&chord.key)
                && (!chord.ctrl || input::is_down("ctrl"))
                && (!chord.shift || input::is_down("shift"))
                && (!chord.alt || input::is_down("alt"))
        };
        Keys {
            hold: keys.hold.iter().any(|c| !types_text(c) && held(c)),
            maybe: keys
                .toggle
                .iter()
                .chain(keys.hold.iter().filter(|c| types_text(c)))
                .any(|c| input::was_pressed(&c.key)),
            switcher: input::switcher_down(),
        }
    }
}

/// True for a key that writes into an open chat instead of reaching the
/// scoreboard.
fn types_text(chord: &KeyChord) -> bool {
    !chord.ctrl && !chord.alt && (chord.key.chars().count() == 1 || chord.key == "space")
}

/// Decides from the keys and the looks at the screen whether the scoreboard
/// is open.
struct Tracker {
    /// The hold key keeps the scoreboard open.
    held: bool,
    /// The last look at the screen found the scoreboard.
    seen: bool,
    /// Look for the scoreboard until then.
    look_until: Instant,
    next_look: Instant,
}

impl Tracker {
    /// Starts with a look for a scoreboard that is already open.
    fn new(now: Instant) -> Tracker {
        Tracker {
            held: false,
            seen: false,
            look_until: now + LOOK_FOR,
            next_look: now,
        }
    }

    /// Takes the state of the keys. True when the screen must be looked at
    /// now.
    fn look_at_screen(&mut self, keys: Keys, now: Instant) -> bool {
        // Alt+Tab switches windows. Alt pressed later, for a ping on the
        // scoreboard, leaves it open.
        let held = keys.hold && (self.held || !keys.switcher);
        let released = self.held && !held;
        if keys.maybe || (released && self.seen) {
            self.look_until = now + LOOK_FOR;
        }
        if released {
            self.seen = false;
        }
        self.held = held;
        // While the key is held there is nothing to find out.
        !held && now >= self.next_look && (self.seen || now < self.look_until)
    }

    /// Takes what a look at the screen found.
    fn looked(&mut self, seen: bool, now: Instant) {
        self.seen = seen;
        self.next_look = now + LOOK_EVERY;
    }

    fn open(&self) -> bool {
        self.held || self.seen
    }
}

/// Looks at the main screen, which the overlays use too, if the system lets
/// Riftlight see it. Does not ask for the permission, which would cover the
/// game.
fn shows_scoreboard() -> bool {
    screen::allowed()
        && screen::copy(LINE_AREA, Frame::FULL, 1).is_some_and(|strip| line_shown(&strip))
}

/// True when `strip`, a copy of [`LINE_AREA`], shows the golden line between
/// the scoreboard's header and its rows, with the dark panel around it.
fn line_shown(strip: &Strip) -> bool {
    let (left, top) = (LINE_AREA.x, LINE_AREA.y);
    let px = |n: f32| (n * strip.scale).round() as usize;
    let dark = |p: [u8; 3]| p.iter().all(|c| *c <= PANEL_DARK);
    let rows: Vec<usize> = LINE_COLUMNS
        .iter()
        .filter_map(|column| {
            let x = px(column - left);
            let (y, line) = (px(LINE_ROWS.0 - top)..=px(LINE_ROWS.1 - top))
                .filter_map(|y| Some((y, strip.pixel(x, y)?)))
                .max_by_key(|(_, [_, _, red])| *red)?;
            let above = strip.pixel(x, y.checked_sub(px(6.0))?)?;
            let below = strip.pixel(x, y + px(5.0))?;
            let [blue, _, red] = line;
            let stands_out = |[_, _, other]: [u8; 3]| red >= other.saturating_add(LINE_CONTRAST);
            (red > blue && dark(above) && dark(below) && stands_out(above) && stands_out(below))
                .then_some(y)
        })
        .collect();
    let level = rows
        .iter()
        .max()
        .zip(rows.iter().min())
        .is_some_and(|(max, min)| max - min <= px(2.0));
    rows.len() >= MIN_COLUMNS && level
}

/// The Windows virtual key code of League's key `name`.
#[cfg(windows)]
fn windows_key(name: &str) -> Option<u16> {
    use windows::Win32::UI::Input::KeyboardAndMouse as kb;
    let mut chars = name.chars();
    if let (Some(c), None) = (chars.next(), chars.next()) {
        if c.is_ascii_alphanumeric() {
            return Some(c.to_ascii_uppercase() as u16);
        }
        // Other characters sit on different keys in each keyboard layout.
        // The low byte is the key, the high byte its modifiers.
        let mut utf16 = [0; 2];
        let [unit] = c.encode_utf16(&mut utf16) else {
            return None;
        };
        // SAFETY: a lookup in the keyboard layout.
        let key = unsafe { kb::VkKeyScanW(*unit) };
        return (key != -1).then_some(key as u16 & 0xFF);
    }
    if let Some(n) = number_after(name, "f", 1..=12) {
        return Some(kb::VK_F1.0 + n - 1);
    }
    if let Some(n) = number_after(name, "num", 0..=9) {
        return Some(kb::VK_NUMPAD0.0 + n);
    }
    let key = match name {
        "button 1" => kb::VK_LBUTTON,
        "button 2" => kb::VK_RBUTTON,
        "button 3" => kb::VK_MBUTTON,
        "button 4" => kb::VK_XBUTTON1,
        "button 5" => kb::VK_XBUTTON2,
        "tab" => kb::VK_TAB,
        "space" => kb::VK_SPACE,
        "return" | "enter" | "numenter" => kb::VK_RETURN,
        "esc" => kb::VK_ESCAPE,
        "back" | "backspace" => kb::VK_BACK,
        "capslock" => kb::VK_CAPITAL,
        "ctrl" => kb::VK_CONTROL,
        "l ctrl" => kb::VK_LCONTROL,
        "r ctrl" => kb::VK_RCONTROL,
        "shift" => kb::VK_SHIFT,
        "l shift" => kb::VK_LSHIFT,
        "r shift" => kb::VK_RSHIFT,
        "alt" => kb::VK_MENU,
        "l alt" => kb::VK_LMENU,
        "r alt" => kb::VK_RMENU,
        "up arrow" => kb::VK_UP,
        "down arrow" => kb::VK_DOWN,
        "left arrow" => kb::VK_LEFT,
        "right arrow" => kb::VK_RIGHT,
        "pgup" => kb::VK_PRIOR,
        "pgdn" => kb::VK_NEXT,
        "home" => kb::VK_HOME,
        "end" => kb::VK_END,
        "ins" => kb::VK_INSERT,
        "del" => kb::VK_DELETE,
        "num+" => kb::VK_ADD,
        "num-" => kb::VK_SUBTRACT,
        "num*" => kb::VK_MULTIPLY,
        "num/" => kb::VK_DIVIDE,
        "num." => kb::VK_DECIMAL,
        "backslash" => return windows_key("\\"),
        _ => return None,
    };
    Some(key.0)
}

/// The number in a name such as `f5`, when it is in `range`.
#[cfg_attr(not(any(windows, target_os = "macos", test)), allow(dead_code))]
fn number_after(name: &str, prefix: &str, range: std::ops::RangeInclusive<u16>) -> Option<u16> {
    let n = name.strip_prefix(prefix)?.parse().ok()?;
    range.contains(&n).then_some(n)
}

/// The macOS key codes of League's key `name` (`kVK_*` in Carbon's
/// `Events.h`). They name places on a US keyboard.
#[cfg(any(target_os = "macos", test))]
fn mac_keys(name: &str) -> &'static [u16] {
    const LETTERS: [[u16; 1]; 26] = [
        [0],
        [11],
        [8],
        [2],
        [14],
        [3],
        [5],
        [4],
        [34],
        [38],
        [40],
        [37],
        [46],
        [45],
        [31],
        [35],
        [12],
        [15],
        [1],
        [17],
        [32],
        [9],
        [13],
        [7],
        [16],
        [6],
    ];
    const DIGITS: [[u16; 1]; 10] = [[29], [18], [19], [20], [21], [23], [22], [26], [28], [25]];
    const FUNCTION: [[u16; 1]; 12] = [
        [122],
        [120],
        [99],
        [118],
        [96],
        [97],
        [98],
        [100],
        [101],
        [109],
        [103],
        [111],
    ];
    const NUMPAD: [[u16; 1]; 10] = [[82], [83], [84], [85], [86], [87], [88], [89], [91], [92]];
    if let [c] = name.as_bytes() {
        match c {
            b'a'..=b'z' => return &LETTERS[usize::from(c - b'a')],
            b'0'..=b'9' => return &DIGITS[usize::from(c - b'0')],
            _ => {}
        }
    }
    if let Some(n) = number_after(name, "f", 1..=12) {
        return &FUNCTION[usize::from(n) - 1];
    }
    if let Some(n) = number_after(name, "num", 0..=9) {
        return &NUMPAD[usize::from(n)];
    }
    match name {
        "tab" => &[48],
        "space" => &[49],
        "return" | "enter" => &[36],
        "numenter" => &[76],
        "esc" => &[53],
        "back" | "backspace" => &[51],
        "capslock" => &[57],
        "ctrl" => &[59, 62],
        "l ctrl" => &[59],
        "r ctrl" => &[62],
        "shift" => &[56, 60],
        "l shift" => &[56],
        "r shift" => &[60],
        "alt" => &[58, 61],
        "l alt" => &[58],
        "r alt" => &[61],
        "cmd" => &[55, 54],
        "left arrow" => &[123],
        "right arrow" => &[124],
        "down arrow" => &[125],
        "up arrow" => &[126],
        "pgup" => &[116],
        "pgdn" => &[121],
        "home" => &[115],
        "end" => &[119],
        "ins" => &[114],
        "del" => &[117],
        "=" => &[24],
        "-" => &[27],
        "]" => &[30],
        "[" => &[33],
        "'" => &[39],
        ";" => &[41],
        "\\" | "backslash" => &[42],
        "," => &[43],
        "/" => &[44],
        "." => &[47],
        "`" => &[50],
        "num+" => &[69],
        "num-" => &[78],
        "num*" => &[67],
        "num/" => &[75],
        "num." => &[65],
        _ => &[],
    }
}

#[cfg(windows)]
mod input {
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LWIN, VK_RWIN};

    use super::windows_key;

    /// The key's state: the sign bit is set while it is down, the lowest
    /// bit when it was pressed since the last call.
    fn state(key: u16) -> i16 {
        // SAFETY: reads the state of one key.
        unsafe { GetAsyncKeyState(i32::from(key)) }
    }

    /// True while League's key `name` is down.
    pub fn is_down(name: &str) -> bool {
        windows_key(name).is_some_and(|key| state(key) < 0)
    }

    /// True when the key is down or was, for a moment, since the last look.
    pub fn was_pressed(name: &str) -> bool {
        windows_key(name).is_some_and(|key| state(key) != 0)
    }

    /// True while a key is down that makes Tab switch windows.
    pub fn switcher_down() -> bool {
        is_down("alt") || state(VK_LWIN.0) < 0 || state(VK_RWIN.0) < 0
    }
}

#[cfg(target_os = "macos")]
mod input {
    use super::{mac_keys, number_after};

    /// `kCGEventSourceStateHIDSystemState`: the keys as the hardware reports
    /// them.
    const HID_SYSTEM_STATE: i32 = 1;

    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" {
        fn CGEventSourceKeyState(state: i32, key: u16) -> bool;
        fn CGEventSourceButtonState(state: i32, button: u32) -> bool;
    }

    /// True while League's key `name` is down.
    pub fn is_down(name: &str) -> bool {
        // SAFETY: both calls read the state of one key or button.
        unsafe {
            if let Some(n) = number_after(name, "button ", 1..=5) {
                return CGEventSourceButtonState(HID_SYSTEM_STATE, u32::from(n) - 1);
            }
            mac_keys(name)
                .iter()
                .any(|key| CGEventSourceKeyState(HID_SYSTEM_STATE, *key))
        }
    }

    /// macOS does not report presses between two looks.
    pub fn was_pressed(name: &str) -> bool {
        is_down(name)
    }

    /// True while the key is down that makes Tab switch applications.
    pub fn switcher_down() -> bool {
        is_down("cmd")
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
mod input {
    pub fn is_down(_name: &str) -> bool {
        false
    }

    pub fn was_pressed(_name: &str) -> bool {
        false
    }

    pub fn switcher_down() -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOLD: Keys = Keys {
        hold: true,
        maybe: false,
        switcher: false,
    };
    const NONE: Keys = Keys {
        hold: false,
        maybe: false,
        switcher: false,
    };
    const TOGGLE: Keys = Keys {
        hold: false,
        maybe: true,
        switcher: false,
    };

    /// A tracker whose first look for an open scoreboard is over.
    fn settled() -> (Tracker, Instant) {
        let start = Instant::now();
        let mut tracker = Tracker::new(start);
        assert!(tracker.look_at_screen(NONE, start));
        tracker.looked(false, start);
        (tracker, start + LOOK_FOR)
    }

    #[test]
    fn follows_the_hold_key_without_looking_at_the_screen() {
        let (mut t, now) = settled();
        assert!(!t.look_at_screen(NONE, now));
        assert!(!t.open());
        assert!(!t.look_at_screen(HOLD, now));
        assert!(t.open());
        assert!(!t.look_at_screen(NONE, now));
        assert!(!t.open(), "closes with the first look after the release");
    }

    #[test]
    fn switching_windows_is_not_the_scoreboard() {
        let (mut t, now) = settled();
        let switching = Keys {
            switcher: true,
            ..HOLD
        };
        t.look_at_screen(switching, now);
        assert!(!t.open());
        // Alt after Tab: a ping on the open scoreboard.
        t.look_at_screen(HOLD, now);
        t.look_at_screen(switching, now);
        assert!(t.open());
    }

    #[test]
    fn the_toggle_key_follows_the_screen() {
        let (mut t, now) = settled();
        assert!(t.look_at_screen(TOGGLE, now));
        assert!(!t.open(), "a press alone shows nothing");
        t.looked(true, now);
        assert!(t.open());
        // Looks again, but not on every poll, for as long as it is open.
        assert!(!t.look_at_screen(NONE, now + POLL_EVERY));
        let later = now + LOOK_FOR * 60;
        assert!(t.look_at_screen(NONE, later));
        t.looked(true, later);
        // Closed with Esc: no key of ours was pressed.
        let closed = later + LOOK_EVERY;
        assert!(t.look_at_screen(NONE, closed));
        t.looked(false, closed);
        assert!(!t.open());
        assert!(!t.look_at_screen(NONE, closed + LOOK_EVERY));
    }

    #[test]
    fn a_press_in_the_chat_shows_nothing() {
        let (mut t, mut now) = settled();
        let mut keys = TOGGLE;
        let end = now + LOOK_FOR * 2;
        while now < end {
            if t.look_at_screen(keys, now) {
                t.looked(false, now);
            }
            assert!(!t.open());
            keys = NONE;
            now += POLL_EVERY;
        }
        assert!(!t.look_at_screen(NONE, now), "stops looking");
    }

    #[test]
    fn finds_a_scoreboard_that_was_open_before() {
        let start = Instant::now();
        let mut t = Tracker::new(start);
        assert!(t.look_at_screen(NONE, start));
        t.looked(true, start);
        assert!(t.open());
        // Holding the other key and letting it go looks again.
        let now = start + LOOK_FOR * 2;
        assert!(!t.look_at_screen(HOLD, now));
        assert!(t.look_at_screen(NONE, now));
        assert!(!t.open());
    }

    #[test]
    fn keys_that_type_text() {
        let key = |name: &str| KeyChord {
            key: name.to_owned(),
            ..KeyChord::default()
        };
        assert!(types_text(&key("o")));
        assert!(types_text(&key("`")));
        assert!(types_text(&key("space")));
        assert!(!types_text(&key("tab")));
        assert!(!types_text(&key("button 4")));
        assert!(!types_text(&KeyChord {
            ctrl: true,
            ..key("x")
        }));
    }

    /// The names League uses in `input.ini`.
    const NAMES: [&str; 47] = [
        "a",
        "z",
        "0",
        "9",
        "`",
        "-",
        "=",
        "[",
        "]",
        ";",
        "'",
        ",",
        ".",
        "/",
        "backslash",
        "tab",
        "space",
        "return",
        "esc",
        "back",
        "capslock",
        "ctrl",
        "l ctrl",
        "r ctrl",
        "shift",
        "l shift",
        "r shift",
        "alt",
        "l alt",
        "r alt",
        "up arrow",
        "down arrow",
        "left arrow",
        "right arrow",
        "pgup",
        "pgdn",
        "home",
        "end",
        "ins",
        "del",
        "f1",
        "f12",
        "num0",
        "num9",
        "num+",
        "num-",
        "numenter",
    ];

    #[test]
    fn mac_keys_are_known_and_differ() {
        let mut seen = std::collections::HashMap::new();
        let letters: Vec<String> = ('a'..='z').chain('0'..='9').map(String::from).collect();
        let function: Vec<String> = (1..=12).map(|n| format!("f{n}")).collect();
        let numpad: Vec<String> = (0..=9).map(|n| format!("num{n}")).collect();
        for name in NAMES {
            assert!(!mac_keys(name).is_empty(), "{name}");
        }
        for name in letters.iter().chain(&function).chain(&numpad) {
            for key in mac_keys(name) {
                assert_eq!(seen.insert(*key, name), None, "{name}");
            }
        }
        assert_eq!(seen.len(), 58);
        assert_eq!(mac_keys("o"), [31]);
        assert_eq!(mac_keys("tab"), [48]);
        assert!(mac_keys("f13").is_empty());
        assert!(mac_keys("nonsense").is_empty());
    }

    #[cfg(windows)]
    #[test]
    fn windows_keys_are_known() {
        use windows::Win32::UI::Input::KeyboardAndMouse as kb;
        assert_eq!(windows_key("tab"), Some(kb::VK_TAB.0));
        assert_eq!(windows_key("o"), Some(kb::VK_O.0));
        assert_eq!(windows_key("7"), Some(kb::VK_7.0));
        assert_eq!(windows_key("f12"), Some(kb::VK_F12.0));
        assert_eq!(windows_key("num3"), Some(kb::VK_NUMPAD3.0));
        assert_eq!(windows_key("button 5"), Some(kb::VK_XBUTTON2.0));
        assert_eq!(windows_key("f13"), None);
        assert_eq!(windows_key("nonsense"), None);
        // Characters depend on the keyboard layout of this computer.
        for name in NAMES.iter().filter(|name| name.len() > 1) {
            assert!(windows_key(name).is_some(), "{name}");
        }
    }

    /// A copy of [`LINE_AREA`] at `scale` with the colors of an open
    /// scoreboard: a teal header, a line and nearly black rows.
    fn strip(scale: f32, line: [u8; 3]) -> Strip {
        let Area {
            y: top,
            w: width,
            h: height,
            ..
        } = LINE_AREA;
        let (w, h) = ((width * scale) as usize, (height * scale) as usize);
        let mut bgrx = Vec::with_capacity(w * h * 4);
        for y in 0..h {
            let row = y as f32 / scale + top;
            let [b, g, r] = match row {
                row if row < 316.5 => [48, 38, 12],
                row if row < 319.5 => line,
                _ => [24, 18, 14],
            };
            bgrx.extend([b, g, r, 0].repeat(w));
        }
        Strip {
            bgrx,
            stride: w * 4,
            scale,
        }
    }

    #[test]
    fn finds_the_line_under_the_header() {
        const GOLD: [u8; 3] = [41, 54, 57];
        for scale in [0.64, 0.96, 1.0, 1.28, 1.92] {
            assert!(line_shown(&strip(scale, GOLD)), "{scale}");
            assert!(!line_shown(&strip(scale, [24, 18, 14])), "{scale}");
            // A blue line.
            assert!(!line_shown(&strip(scale, [120, 80, 57])), "{scale}");
        }
        let black_out = |columns: &[f32]| {
            let mut strip = strip(1.0, GOLD);
            for column in columns {
                let x = (column - LINE_AREA.x) as usize;
                for y in 0..LINE_AREA.h as usize {
                    strip.bgrx[y * strip.stride + x * 4..][..4].fill(0);
                }
            }
            strip
        };
        assert!(line_shown(&black_out(&LINE_COLUMNS[..1])), "the mouse");
        assert!(!line_shown(&black_out(&LINE_COLUMNS[..2])));
    }

    #[test]
    fn a_bright_or_uneven_screen_has_no_line() {
        let mut bright = strip(1.0, [160, 190, 200]);
        for p in &mut bright.bgrx {
            *p = p.saturating_add(70);
        }
        assert!(!line_shown(&bright));
        // An edge that runs across the area at an angle.
        let mut slanted = strip(1.0, [24, 18, 14]);
        for x in 0..LINE_AREA.w as usize {
            let y = 7 + x * 10 / LINE_AREA.w as usize;
            slanted.bgrx[y * slanted.stride + x * 4..][..3].copy_from_slice(&[41, 54, 57]);
        }
        assert!(!line_shown(&slanted));
    }
}
