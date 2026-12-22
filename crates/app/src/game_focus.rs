//! Watches whether the game window is in front, so the overlays show only
//! while the player is in the game.
//!
//! The overlay windows stay above every other window (`crate::overlay`), so
//! without this they would stay on screen when the player tabs out of the
//! game. [`watch`] sets `OverlayUi::game_in_background` while another window
//! is in front, and `overlay_widgets::visible` then shows nothing, which
//! makes `overlay::sync` close the windows. They open again when the game
//! comes back to the front.
//!
//! - Windows: a `SetWinEventHook` for `EVENT_SYSTEM_FOREGROUND` reports
//!   every change of the foreground window at once. The game window is
//!   titled "League of Legends (TM) Client" and belongs to
//!   `League of Legends.exe`.
//! - macOS: the frontmost application is checked four times a second while
//!   the client is in a game. The game's executable is `LeagueofLegends`.
//! - Other platforms (Linux is only for debugging) never hide the overlays.
//!
//! Demo mode does not start the watcher, so demo overlays always show.

use gpui::{App, Entity};

use crate::state::AppState;

/// File name of the game's executable on Windows.
const GAME_EXE_WINDOWS: &str = "League of Legends.exe";
/// File name of the game's executable on macOS.
const GAME_EXE_MAC: &str = "LeagueofLegends";

/// True when `path` (a full path or a file name) is the game's executable.
/// The League Client (`LeagueClientUx`) does not count: overlays only
/// belong over the game.
#[cfg_attr(not(any(windows, target_os = "macos")), allow(dead_code))]
fn is_game_executable(path: &str) -> bool {
    let name = path.rsplit(['\\', '/']).next().unwrap_or(path);
    name.eq_ignore_ascii_case(GAME_EXE_WINDOWS) || name == GAME_EXE_MAC
}

/// Records whether the game is in the background. Notifies only on a
/// change, since every notify re-renders the windows and syncs the overlays.
#[cfg_attr(not(any(windows, target_os = "macos")), allow(dead_code))]
fn set_in_background(state: &Entity<AppState>, in_background: bool, cx: &mut App) {
    state.update(cx, |s, cx| {
        if s.overlay_ui.game_in_background != in_background {
            s.overlay_ui.game_in_background = in_background;
            cx.notify();
        }
    });
}

/// Starts watching the foreground window. Call once, on the main thread.
#[cfg(windows)]
pub fn watch(state: &Entity<AppState>, cx: &mut App) {
    let Some(changes) = win::foreground_changes() else {
        return;
    };
    if let Some(in_front) = win::game_in_front() {
        set_in_background(state, !in_front, cx);
    }
    let weak = state.downgrade();
    cx.spawn(async move |cx| {
        while changes.recv().await.is_ok() {
            let Some(in_front) = win::game_in_front() else {
                continue;
            };
            let Some(state) = weak.upgrade() else {
                return;
            };
            if cx
                .update(|cx| set_in_background(&state, !in_front, cx))
                .is_err()
            {
                return;
            }
        }
    })
    .detach();
}

/// Starts watching the frontmost application. Call once, on the main thread.
#[cfg(target_os = "macos")]
pub fn watch(state: &Entity<AppState>, cx: &mut App) {
    use std::time::Duration;

    use gpui::AppContext as _;

    let weak = state.downgrade();
    cx.spawn(async move |cx| {
        loop {
            let Some(state) = weak.upgrade() else {
                return;
            };
            let Ok(in_game) = cx.read_entity(&state, |s, _| s.in_game() || s.live_game.is_some())
            else {
                return;
            };
            let in_front = if in_game { mac::game_in_front() } else { None };
            let updated = match in_front {
                Some(in_front) => cx.update(|cx| set_in_background(&state, !in_front, cx)),
                None => Ok(()),
            };
            if updated.is_err() {
                return;
            }
            drop(state);
            let wait = if in_game { 250 } else { 1000 };
            cx.background_executor()
                .timer(Duration::from_millis(wait))
                .await;
        }
    })
    .detach();
}

/// Other platforms keep the overlays on screen.
#[cfg(not(any(windows, target_os = "macos")))]
pub fn watch(_state: &Entity<AppState>, _cx: &mut App) {}

#[cfg(windows)]
mod win {
    use std::cell::RefCell;

    use windows::Win32::Foundation::{CloseHandle, HWND};
    use windows::Win32::System::Threading::{
        OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
        QueryFullProcessImageNameW,
    };
    use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook};
    use windows::Win32::UI::WindowsAndMessaging::{
        EVENT_SYSTEM_FOREGROUND, GWL_EXSTYLE, GetForegroundWindow, GetWindowLongPtrW,
        GetWindowTextW, GetWindowThreadProcessId, WINEVENT_OUTOFCONTEXT, WS_EX_TOOLWINDOW,
    };
    use windows::core::PWSTR;

    /// Title of the game window.
    const GAME_WINDOW_TITLE: &str = "League of Legends (TM) Client";

    thread_local! {
        /// Where the hook reports foreground changes. The hook runs on the
        /// thread that installed it, gpui's main thread.
        static CHANGES: RefCell<Option<async_channel::Sender<()>>> = const { RefCell::new(None) };
    }

    unsafe extern "system" fn on_foreground(
        _hook: HWINEVENTHOOK,
        _event: u32,
        _hwnd: HWND,
        _object: i32,
        _child: i32,
        _thread: u32,
        _time: u32,
    ) {
        CHANGES.with(|changes| {
            if let Some(tx) = changes.borrow().as_ref() {
                // A full channel already holds a change to look at.
                let _ = tx.try_send(());
            }
        });
    }

    /// Installs the hook and returns a channel that gets a message after
    /// each foreground change. `None` when the hook could not be installed.
    pub fn foreground_changes() -> Option<async_channel::Receiver<()>> {
        let (tx, rx) = async_channel::bounded(1);
        CHANGES.with(|changes| *changes.borrow_mut() = Some(tx));
        // SAFETY: called on gpui's main thread, whose message loop delivers
        // out-of-context events. The hook lives as long as the app.
        let hook = unsafe {
            SetWinEventHook(
                EVENT_SYSTEM_FOREGROUND,
                EVENT_SYSTEM_FOREGROUND,
                None,
                Some(on_foreground),
                0,
                0,
                WINEVENT_OUTOFCONTEXT,
            )
        };
        if hook.is_invalid() {
            tracing::warn!("could not watch the foreground window; overlays stay on screen");
            return None;
        }
        Some(rx)
    }

    /// `Some(true)` when the game window is in front, `Some(false)` when
    /// another window is, and `None` to leave things as they are: nothing
    /// is in front (during a switch) or one of our overlay windows is.
    pub fn game_in_front() -> Option<bool> {
        // SAFETY: plain Win32 queries; every handle is checked and the
        // process handle is closed.
        unsafe {
            let hwnd = GetForegroundWindow();
            if hwnd.is_invalid() {
                return None;
            }
            let mut pid = 0;
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            if pid == std::process::id() {
                // Overlay windows are tool windows that never take focus on
                // purpose; the main window in front means the player left
                // the game.
                let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
                return if style & WS_EX_TOOLWINDOW.0 as isize != 0 {
                    None
                } else {
                    Some(false)
                };
            }
            let mut title = [0u16; 64];
            let len = GetWindowTextW(hwnd, &mut title).max(0) as usize;
            if String::from_utf16_lossy(&title[..len]) == GAME_WINDOW_TITLE {
                return Some(true);
            }
            Some(process_path(pid).is_some_and(|path| super::is_game_executable(&path)))
        }
    }

    /// Full path of the executable of process `pid`.
    fn process_path(pid: u32) -> Option<String> {
        // SAFETY: the handle is only used here and closed before returning.
        unsafe {
            let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
            let mut path = [0u16; 1024];
            let mut len = path.len() as u32;
            let read = QueryFullProcessImageNameW(
                process,
                PROCESS_NAME_WIN32,
                PWSTR(path.as_mut_ptr()),
                &mut len,
            );
            let _ = CloseHandle(process);
            read.ok()?;
            Some(String::from_utf16_lossy(&path[..len as usize]))
        }
    }
}

#[cfg(target_os = "macos")]
mod mac {
    use std::ffi::{CStr, c_char};

    use objc::runtime::Object;
    use objc::{class, msg_send, sel, sel_impl};

    /// `Some(true)` when the game is the frontmost application,
    /// `Some(false)` when another one is, `None` when AppKit reports none.
    pub fn game_in_front() -> Option<bool> {
        // SAFETY: AppKit getters called on the main thread; every returned
        // object is checked for nil before use.
        unsafe {
            let workspace: *mut Object = msg_send![class!(NSWorkspace), sharedWorkspace];
            if workspace.is_null() {
                return None;
            }
            let app: *mut Object = msg_send![workspace, frontmostApplication];
            if app.is_null() {
                return None;
            }
            // Overlay panels never activate Riftlight, so Riftlight in front
            // means the player left the game.
            let pid: i32 = msg_send![app, processIdentifier];
            if u32::try_from(pid).is_ok_and(|pid| pid == std::process::id()) {
                return Some(false);
            }
            let url: *mut Object = msg_send![app, executableURL];
            if url.is_null() {
                return Some(false);
            }
            let name: *mut Object = msg_send![url, lastPathComponent];
            if name.is_null() {
                return Some(false);
            }
            let utf8: *const c_char = msg_send![name, UTF8String];
            if utf8.is_null() {
                return Some(false);
            }
            let name = CStr::from_ptr(utf8).to_string_lossy();
            Some(super::is_game_executable(&name))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_the_game_executable() {
        assert!(is_game_executable(
            r"C:\Riot Games\League of Legends\Game\League of Legends.exe"
        ));
        assert!(is_game_executable("league of legends.exe"));
        assert!(is_game_executable("LeagueofLegends"));
        assert!(is_game_executable(
            "/Applications/League of Legends.app/Contents/LoL/Game/LeagueofLegends.app/Contents/MacOS/LeagueofLegends"
        ));
        assert!(!is_game_executable(
            r"C:\Riot Games\League of Legends\LeagueClientUx.exe"
        ));
        assert!(!is_game_executable("riftlight.exe"));
        assert!(!is_game_executable(""));
    }
}
