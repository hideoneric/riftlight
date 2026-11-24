//! The in-game overlay windows.
//!
//! Each overlay widget (`crate::views::overlay_widgets::Widget`) is its own
//! small borderless window placed over the game like the reference
//! screenshots. [`sync`] runs on every state change: it opens the windows
//! of the widgets that should show, closes the others, and reopens a
//! window whose place changed (UI scale, number of benchmark rows). The
//! root view calls it; `main.rs` calls [`close`] when the app quits.
//!
//! Windows are small so the game under them stays clickable: gpui has no
//! click-through windows, so a window takes every click inside its
//! bounds. They ask for `WindowKind::PopUp` and a transparent background.
//! macOS and Windows keep pop-ups above other windows and X11 marks them
//! as notifications. Wayland has no way for a client to stay on top or
//! pick its position (a tiling compositor such as niri tiles them like any
//! window). The windows use the app id `riftlight-overlay`, so users can
//! add a compositor rule for them.

use std::collections::HashMap;

use gpui::{
    App, AppContext, Bounds, Entity, Global, Pixels, WindowBackgroundAppearance, WindowBounds,
    WindowDecorations, WindowHandle, WindowKind, WindowOptions, point, px, size,
};
use rl_engine::LiveMode;

use crate::state::AppState;
use crate::views::overlay::OverlayView;
use crate::views::overlay_widgets::{OverlayScene, Widget, screen_bounds, visible};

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
        let mode = s
            .live_roster
            .as_ref()
            .and_then(|r| r.as_ref().ok())
            .map_or(LiveMode::Classic, |r| r.mode);
        let o = &s.settings.overlay;
        visible(s)
            .into_iter()
            .map(|w| {
                let (bounds, k) = screen_bounds(w.place(&s.settings, mode), screen, o.ui_scale());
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
                window.set_window_title(&overlay_title());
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

/// Closes every overlay window.
pub fn close(cx: &mut App) {
    let Some(open) = cx.try_global::<OverlayWindows>().map(|w| w.0.clone()) else {
        return;
    };
    cx.set_global(OverlayWindows::default());
    for (handle, _) in open.into_values() {
        // Fails only when the window is already gone.
        let _ = handle.update(cx, |_, window, _| window.remove_window());
    }
}
