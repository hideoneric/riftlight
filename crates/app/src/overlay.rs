//! The always-on-top overlay window.
//!
//! [`open`] creates a small borderless window in the top right corner of the
//! primary display showing [`OverlayView`]; [`close`] removes it. The root
//! view calls [`set_open`] when "overlay enabled and in game" changes, and
//! pages may call [`open`] / [`close`] directly (for a preview button).
//!
//! The window asks for `WindowKind::PopUp` and a transparent background.
//! How much of that a platform honors varies: macOS and Windows keep
//! pop-ups above other windows, X11 marks the window as a notification,
//! and Wayland has no way for a client to stay on top or pick its
//! position (a tiling compositor such as niri tiles it like any window).
//! The window uses the app id `riftlight-overlay`, so users can add a
//! compositor rule (floating, position, size) for it.

use gpui::{
    App, AppContext, Bounds, Entity, Global, Pixels, Size, WindowBackgroundAppearance,
    WindowBounds, WindowDecorations, WindowHandle, WindowKind, WindowOptions, point, px,
};

use crate::state::AppState;
use crate::views::overlay::OverlayView;

/// Overlay window size.
pub const OVERLAY_SIZE: Size<Pixels> = Size {
    width: px(300.),
    height: px(380.),
};

/// Gap between the overlay and the screen edges.
const MARGIN: Pixels = px(24.);

/// App id of the overlay window (Wayland / X11 class).
pub const OVERLAY_APP_ID: &str = "riftlight-overlay";

#[derive(Default)]
struct OverlayWindow(Option<WindowHandle<OverlayView>>);

impl Global for OverlayWindow {}

/// True while the overlay window exists.
pub fn is_open(cx: &App) -> bool {
    let Some(handle) = cx.try_global::<OverlayWindow>().and_then(|w| w.0) else {
        return false;
    };
    let id = handle.window_id();
    cx.windows().iter().any(|w| w.window_id() == id)
}

/// Opens the overlay window, unless it is already open.
pub fn open(state: &Entity<AppState>, cx: &mut App) {
    if is_open(cx) {
        return;
    }
    let display = cx.primary_display();
    let origin = match &display {
        Some(display) => {
            let screen = display.bounds();
            point(
                screen.right() - OVERLAY_SIZE.width - MARGIN,
                screen.top() + MARGIN,
            )
        }
        None => point(MARGIN, MARGIN),
    };
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds {
            origin,
            size: OVERLAY_SIZE,
        })),
        titlebar: None,
        focus: false,
        show: true,
        kind: WindowKind::PopUp,
        is_movable: true,
        is_resizable: false,
        is_minimizable: false,
        display_id: display.map(|d| d.id()),
        window_background: WindowBackgroundAppearance::Transparent,
        app_id: Some(OVERLAY_APP_ID.to_owned()),
        window_min_size: None,
        window_decorations: Some(WindowDecorations::Client),
        tabbing_identifier: None,
    };
    let state = state.clone();
    let opened = cx.open_window(options, |window, cx| {
        window.set_window_title(&overlay_title());
        cx.new(|cx| OverlayView::new(state, cx))
    });
    match opened {
        Ok(handle) => cx.set_global(OverlayWindow(Some(handle))),
        Err(e) => tracing::warn!(error = %e, "could not open the overlay window"),
    }
}

/// "Riftlight Overlay", or "<title> Overlay" when `RIFTLIGHT_WINDOW_TITLE`
/// renames the main window.
fn overlay_title() -> String {
    let main = std::env::var("RIFTLIGHT_WINDOW_TITLE")
        .ok()
        .filter(|t| !t.trim().is_empty())
        .unwrap_or_else(|| "Riftlight".to_owned());
    format!("{main} Overlay")
}

/// Closes the overlay window if it is open.
pub fn close(cx: &mut App) {
    let Some(handle) = cx.try_global::<OverlayWindow>().and_then(|w| w.0) else {
        return;
    };
    cx.set_global(OverlayWindow(None));
    // Fails only when the user already closed the window.
    let _ = handle.update(cx, |_, window, _| window.remove_window());
}

/// Opens or closes the overlay window.
pub fn set_open(open_it: bool, state: &Entity<AppState>, cx: &mut App) {
    if open_it {
        open(state, cx);
    } else {
        close(cx);
    }
}
