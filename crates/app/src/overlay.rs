//! The in-game overlay windows.
//!
//! Each overlay widget (`crate::views::overlay_widgets::Widget`) is its own
//! small borderless window placed over the game like the reference
//! screenshots. [`sync`] runs on every state change: it opens the windows
//! of the widgets that should show, closes the others, and reopens a
//! window whose place changed (UI scale, minimap size, number of benchmark
//! rows). The
//! root view calls it; `main.rs` calls [`close`] when the app quits.
//!
//! Windows ask for `WindowKind::PopUp` and a transparent background. Clicks
//! go through them to the game, except on their controls ([`mouse`]).
//!
//! On Windows, gpui gives a pop-up only `WS_EX_TOOLWINDOW` (no taskbar
//! button), which does not keep it above the game. [`keep_on_top`] adds
//! `WS_EX_TOPMOST` and `WS_EX_NOACTIVATE`, so the widgets stay above a
//! windowed or borderless game and a click on one does not take keyboard
//! focus from the game. It also removes the title bar style Windows gives
//! every such window, because Windows 11 draws a thin rounded border and a
//! shadow around windows that have it. Nothing can draw over exclusive fullscreen, so the
//! game must run Borderless or Windowed.
//!
//! On macOS, gpui makes a pop-up a non-activating panel that joins every
//! Space, including a fullscreen game's, but only at `NSPopUpWindowLevel`
//! (101). League raises its own window to 1000 when it fills the screen, so
//! [`keep_on_top`] moves the widgets above that. It also stops a click on a
//! control from making the panel the key window, which would take keyboard
//! focus from the game.

pub mod mouse;

use std::collections::HashMap;

use gpui::{
    App, AppContext, Bounds, Entity, Global, Pixels, WindowBackgroundAppearance, WindowBounds,
    WindowDecorations, WindowHandle, WindowKind, WindowOptions, point, px, size,
};

use crate::state::AppState;
use crate::views::overlay::OverlayView;
use crate::views::overlay_widgets::{OverlayScene, Widget, live_mode, screen_bounds, visible};

/// App id of the overlay windows (Wayland / X11 class).
pub const OVERLAY_APP_ID: &str = "riftlight-overlay";

/// Screen used when the platform reports no display.
const FALLBACK_SCREEN: Bounds<Pixels> = Bounds {
    origin: point(px(0.), px(0.)),
    size: size(px(1920.), px(1080.)),
};

#[derive(Default)]
struct OverlayWindows(HashMap<Widget, (WindowHandle<OverlayView>, Bounds<Pixels>)>);

impl Global for OverlayWindows {}

fn is_alive<V>(handle: &WindowHandle<V>, cx: &App) -> bool {
    let id = handle.window_id();
    cx.windows().iter().any(|w| w.window_id() == id)
}

fn options(bounds: Bounds<Pixels>, display: Option<gpui::DisplayId>) -> WindowOptions {
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: None,
        focus: false,
        show: true,
        kind: WindowKind::PopUp,
        is_movable: true,
        is_resizable: false,
        is_minimizable: false,
        display_id: display,
        window_background: WindowBackgroundAppearance::Transparent,
        app_id: Some(OVERLAY_APP_ID.to_owned()),
        window_min_size: None,
        window_decorations: Some(WindowDecorations::Client),
        tabbing_identifier: None,
    }
}

/// Opens, closes and moves the overlay windows to match the state.
pub fn sync(state: &Entity<AppState>, cx: &mut App) {
    let display = cx.primary_display();
    let screen = display.as_ref().map_or(FALLBACK_SCREEN, |d| d.bounds());
    let wanted: Vec<(Widget, Bounds<Pixels>, f32)> = {
        let s = state.read(cx);
        let mode = live_mode(s);
        let o = &s.settings.overlay;
        visible(s)
            .into_iter()
            .map(|w| {
                let place = w.place(&s.settings, mode);
                // The tier boxes go where the cards were found.
                let screen = match (w, s.overlay_ui.offers) {
                    (Widget::Augments | Widget::ArenaItems, Some(offers)) => {
                        offers.frame.on(screen)
                    }
                    _ => screen,
                };
                let (bounds, k) = screen_bounds(place, screen, o.ui_scale(), s.hud);
                (w, bounds, k)
            })
            .collect()
    };

    let open = cx
        .try_global::<OverlayWindows>()
        .map(|w| w.0.clone())
        .unwrap_or_default();
    let mut keep = HashMap::new();
    for (widget, (handle, bounds)) in open {
        if !is_alive(&handle, cx) {
            continue;
        }
        if wanted.iter().any(|(w, b, _)| *w == widget && *b == bounds) {
            // Raise it again: a game that makes its own window topmost
            // goes above ours whenever it is activated.
            let _ = handle.update(cx, |_, window, _| keep_on_top(window));
            keep.insert(widget, (handle, bounds));
        } else {
            // Fails only when the window is already gone.
            let _ = handle.update(cx, |_, window, _| window.remove_window());
        }
    }
    for (widget, bounds, k) in wanted {
        if keep.contains_key(&widget) {
            continue;
        }
        let state = state.clone();
        let opened = cx.open_window(
            options(bounds, display.as_ref().map(|d| d.id())),
            |window, cx| {
                keep_on_top(window);
                mouse::prepare(widget, window, cx);
                correct_height(window, cx);
                let title = format!("{} {widget:?}", overlay_title());
                tracing::debug!(
                    %title,
                    x = f32::from(bounds.origin.x),
                    y = f32::from(bounds.origin.y),
                    width = f32::from(bounds.size.width),
                    height = f32::from(bounds.size.height),
                    "opening an overlay window"
                );
                window.set_window_title(&title);
                window.set_rem_size(px(16.0 * k));
                cx.new(|cx| OverlayView::new(state, widget, cx))
            },
        );
        match opened {
            Ok(handle) => {
                keep.insert(widget, (handle, bounds));
            }
            Err(e) => tracing::warn!(error = %e, ?widget, "could not open an overlay window"),
        }
    }
    let ids: Vec<_> = keep
        .values()
        .map(|(handle, _)| handle.window_id())
        .collect();
    mouse::watch(&ids, cx);
    cx.set_global(OverlayWindows(keep));
}

/// Opens the demo scene window (`RIFTLIGHT_PAGE=overlay_scene_<name>`),
/// titled "`<title> Scene`", at 2000x1125.
pub fn open_scene(scene: &str, state: &Entity<AppState>, cx: &mut App) {
    let bounds = Bounds {
        origin: point(px(0.), px(0.)),
        size: size(px(2000.), px(1125.)),
    };
    let mut options = options(bounds, None);
    options.kind = WindowKind::Normal;
    options.window_background = WindowBackgroundAppearance::Opaque;
    options.app_id = None;
    let state = state.clone();
    let scene = scene.to_owned();
    let opened = cx.open_window(options, |window, cx| {
        window.set_window_title(&format!("{} Scene", main_title()));
        cx.new(|cx| OverlayScene::new(state, &scene, cx))
    });
    if let Err(e) = opened {
        tracing::warn!(error = %e, "could not open the overlay scene window");
    }
}

/// "Riftlight", or `RIFTLIGHT_WINDOW_TITLE` when set.
fn main_title() -> String {
    std::env::var("RIFTLIGHT_WINDOW_TITLE")
        .ok()
        .filter(|t| !t.trim().is_empty())
        .unwrap_or_else(|| "Riftlight".to_owned())
}

/// "Riftlight Overlay", or "`<title> Overlay`" when `RIFTLIGHT_WINDOW_TITLE`
/// renames the main window.
fn overlay_title() -> String {
    format!("{} Overlay", main_title())
}

/// Keeps an overlay window above other windows without taking focus, and
/// without the border Windows draws around it.
/// `sync` calls it when a window opens and again on every state change
/// (about once a second during a game, when a live snapshot arrives).
#[cfg(windows)]
fn keep_on_top(window: &gpui::Window) {
    use windows::Win32::UI::WindowsAndMessaging::{
        GWL_EXSTYLE, GWL_STYLE, GetWindowLongPtrW, HWND_TOPMOST, SWP_FRAMECHANGED, SWP_NOACTIVATE,
        SWP_NOMOVE, SWP_NOSIZE, SetWindowLongPtrW, SetWindowPos, WS_CAPTION, WS_EX_NOACTIVATE,
        WS_EX_TOPMOST, WS_POPUP,
    };

    let Some(hwnd) = hwnd(window) else {
        tracing::warn!("no Win32 handle for an overlay window; it may stay behind the game");
        return;
    };
    // SAFETY: `hwnd` belongs to a live gpui window on this thread.
    unsafe {
        let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let wanted = (WS_EX_TOPMOST | WS_EX_NOACTIVATE).0 as isize;
        let mut flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
        if style & wanted != wanted {
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, style | wanted);
            flags |= SWP_FRAMECHANGED;
        }
        let frame = GetWindowLongPtrW(hwnd, GWL_STYLE);
        let bare = frame & !(WS_CAPTION.0 as isize) | WS_POPUP.0 as isize;
        if frame != bare {
            SetWindowLongPtrW(hwnd, GWL_STYLE, bare);
            flags |= SWP_FRAMECHANGED;
        }
        if let Err(e) = SetWindowPos(hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, flags) {
            tracing::warn!(error = %e, "could not keep an overlay window on top");
        }
    }
}

/// Keeps an overlay window above the game, also while Riftlight is not the
/// active application, which it never is during a game, and without the
/// shadow and border macOS draws around it.
///
/// League's window is at level 1000 (`NSScreenSaverWindowLevel`) in
/// Borderless, and a game that captures the display is at the shielding
/// level. One above the shielding level clears both.
#[cfg(target_os = "macos")]
fn keep_on_top(window: &gpui::Window) {
    use core_graphics::display::CGShieldingWindowLevel;
    use objc::runtime::{NO, YES};
    use objc::{msg_send, sel, sel_impl};

    /// `NSWindowStyleMaskTitled`.
    const TITLED: usize = 1;

    let Some(panel) = panel(window) else {
        tracing::warn!("no AppKit handle for an overlay window; it may stay behind the game");
        return;
    };
    // SAFETY: `panel` belongs to a live gpui window, and this is the main
    // thread.
    unsafe {
        let level = CGShieldingWindowLevel() as isize + 1;
        let current: isize = msg_send![panel, level];
        if current == level {
            // The game cannot go above this level, and raising the widgets
            // again would change which one is in front where two overlap.
            return;
        }
        let _: () = msg_send![panel, setLevel: level];
        // AppKit can hide a panel while its application is not active.
        let _: () = msg_send![panel, setHidesOnDeactivate: NO];
        // A click makes a panel the key window even when it does not
        // activate the application, and the game then loses the keyboard.
        // With this, only a view that asks for the keyboard does that, and
        // gpui's view does not.
        let _: () = msg_send![panel, setBecomesKeyOnlyIfNeeded: YES];
        // gpui gives every window the title bar style. macOS draws a thin
        // line and a shadow around such a window, which is larger than what
        // some widgets draw.
        let style: usize = msg_send![panel, styleMask];
        let _: () = msg_send![panel, setStyleMask: style & !TITLED];
        let _: () = msg_send![panel, setHasShadow: NO];
        let _: () = msg_send![panel, orderFrontRegardless];
    }
}

/// Linux is only for debugging, without a game to stay above.
#[cfg(not(any(windows, target_os = "macos")))]
fn keep_on_top(_window: &gpui::Window) {}

/// Moves a new overlay window down to where it was meant to open. gpui
/// opens a window as if its invisible frame were as thick at the top as at
/// the bottom, but it is thinner at the top, so the content is a few
/// pixels too high.
#[cfg(windows)]
fn correct_height(window: &gpui::Window, cx: &App) {
    use windows::Win32::Foundation::{POINT, RECT};
    use windows::Win32::Graphics::Gdi::ClientToScreen;
    use windows::Win32::UI::WindowsAndMessaging::{
        GetClientRect, GetWindowRect, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER, SetWindowPos,
    };

    let Some(hwnd) = hwnd(window) else {
        return;
    };
    // In a task, because gpui handles the move at once and must be done
    // with opening the window by then.
    cx.spawn(async move |_| {
        let (mut outer, mut inner, mut corner) =
            (RECT::default(), RECT::default(), POINT::default());
        // SAFETY: the calls fail when the window is gone by now.
        unsafe {
            if GetWindowRect(hwnd, &mut outer).is_ok()
                && GetClientRect(hwnd, &mut inner).is_ok()
                && ClientToScreen(hwnd, &mut corner).as_bool()
            {
                let assumed = (outer.bottom - outer.top - inner.bottom) / 2;
                let y = outer.top + assumed - (corner.y - outer.top);
                let flags = SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE;
                if let Err(e) = SetWindowPos(hwnd, None, outer.left, y, 0, 0, flags) {
                    tracing::debug!(error = %e, "could not move an overlay window");
                }
            }
        }
    })
    .detach();
}

/// Other platforms open the window where it belongs.
#[cfg(not(windows))]
fn correct_height(_window: &gpui::Window, _cx: &App) {}

/// The Win32 handle of a gpui window.
#[cfg(windows)]
fn hwnd(window: &gpui::Window) -> Option<windows::Win32::Foundation::HWND> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    match HasWindowHandle::window_handle(window).ok()?.as_raw() {
        RawWindowHandle::Win32(h) => Some(windows::Win32::Foundation::HWND(h.hwnd.get() as *mut _)),
        _ => None,
    }
}

/// The `NSPanel` of an overlay window.
#[cfg(target_os = "macos")]
fn panel(window: &gpui::Window) -> Option<*mut objc::runtime::Object> {
    use objc::runtime::Object;
    use objc::{msg_send, sel, sel_impl};
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};

    let view = match HasWindowHandle::window_handle(window).ok()?.as_raw() {
        RawWindowHandle::AppKit(h) => h.ns_view.as_ptr().cast::<Object>(),
        _ => return None,
    };
    // SAFETY: `view` belongs to a live gpui window, and this is the main
    // thread.
    let panel: *mut Object = unsafe { msg_send![view, window] };
    (!panel.is_null()).then_some(panel)
}

/// Closes every overlay window.
pub fn close(cx: &mut App) {
    let Some(open) = cx.try_global::<OverlayWindows>().map(|w| w.0.clone()) else {
        return;
    };
    mouse::watch(&[], cx);
    cx.set_global(OverlayWindows::default());
    for (handle, _) in open.into_values() {
        // Fails only when the window is already gone.
        let _ = handle.update(cx, |_, window, _| window.remove_window());
    }
}
