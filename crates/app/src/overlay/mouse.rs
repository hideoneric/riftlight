//! Which overlay windows take the mouse, and when.
//!
//! The overlays lie over the game, so a click on one must reach the game.
//! [`mouse_mode`] sorts the widgets: most let every click through, the
//! settings panel takes them all, and a few have controls (a button, a camp
//! row). A window with controls lets clicks through too, except while the
//! pointer is over a control.
//!
//! - A control is an element with [`control`] as a child, which reports
//!   where the control is on every frame.
//! - A window that lets clicks through gets no mouse events, so nothing
//!   tells it that the pointer reached a control. While a widget with
//!   controls is open, a loop compares the pointer with the controls every
//!   [`POLL`]. It also sends the window the mouse moves it misses, which
//!   keeps hover effects working.
//!
//! The lock in the benchmark box does not matter here. It is meant to let
//! the widgets be dragged, but gpui 0.2.2 moves a window that way only on
//! Linux, so an unlocked widget would block clicks for nothing.
//!
//! Windows and macOS only. On Linux the windows take every click.

use std::cell::RefCell;
use std::collections::HashMap;
use std::time::Duration;

use gpui::{
    AnyWindowHandle, App, Bounds, Global, IntoElement, MouseMoveEvent, Pixels, PlatformInput,
    Point, Size, Styled, Task, Window, WindowId, canvas,
};

use crate::views::overlay_widgets::Widget;

/// How often the pointer is compared with the controls: short enough that a
/// control is ready before a click on it.
const POLL: Duration = Duration::from_millis(33);

/// How a widget's window treats the mouse.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MouseMode {
    /// Every click goes to the game.
    Through,
    /// Clicks go to the game, except on a [`control`].
    Controls,
    /// The window takes every click inside it.
    Solid,
}

/// Widgets without controls need no entry here.
fn mouse_mode(widget: Widget) -> MouseMode {
    match widget {
        Widget::Settings => MouseMode::Solid,
        Widget::Timers | Widget::Loading | Widget::Benchmark | Widget::ObjectiveAlert => {
            MouseMode::Controls
        }
        _ => MouseMode::Through,
    }
}

/// Where the pointer is, as far as a window with controls cares. The window
/// takes the mouse while `control` is set.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Pointer {
    /// Over the window.
    inside: bool,
    /// Index of the control under it.
    control: Option<usize>,
}

/// The new state when the pointer is at `at` (window coordinates), or `None`
/// when nothing changes. While a mouse button is down nothing does: a press
/// on a control must end there, and a press in the game must end in the
/// game.
fn follow(
    before: Pointer,
    at: Point<Pixels>,
    pressed: bool,
    window: Size<Pixels>,
    controls: &[Bounds<Pixels>],
) -> Option<Pointer> {
    let inside = Bounds::new(Point::default(), window).contains(&at);
    let now = Pointer {
        inside,
        control: controls
            .iter()
            .position(|c| c.contains(&at))
            .filter(|_| inside),
    };
    (!pressed && now != before).then_some(now)
}

/// A window with controls.
struct Followed {
    handle: AnyWindowHandle,
    /// Controls of the last frame, in window coordinates.
    controls: Vec<Bounds<Pixels>>,
    pointer: Pointer,
}

/// The open windows with controls, and the loop that follows the pointer.
#[derive(Default)]
struct Mouse {
    /// In a `RefCell`, because views write to it while they are drawn.
    windows: RefCell<HashMap<WindowId, Followed>>,
    task: Option<Task<()>>,
}

impl Global for Mouse {}

impl Mouse {
    /// Runs `f` on the entry of `window`, if it is a window with controls.
    fn with<R>(window: &Window, cx: &App, f: impl FnOnce(&mut Followed) -> R) -> Option<R> {
        let mut windows = cx.try_global::<Mouse>()?.windows.borrow_mut();
        windows.get_mut(&window.window_handle().window_id()).map(f)
    }
}

/// Marks its parent element as a control: add it as a child.
pub fn control() -> impl IntoElement {
    canvas(
        |bounds, window, cx| {
            // The part that is not scrolled out of view.
            let bounds = bounds.intersect(&window.content_mask().bounds);
            Mouse::with(window, cx, |w| w.controls.push(bounds));
        },
        |_, _, _, _| {},
    )
    .absolute()
    .inset_0()
}

/// Forgets the controls of the last frame. The root view of an overlay
/// window calls it when it renders.
pub fn clear_controls(window: &Window, cx: &App) {
    Mouse::with(window, cx, |w| w.controls.clear());
}

/// Sets up the mouse for the new window of `widget`, before its first frame.
pub fn prepare(widget: Widget, window: &Window, cx: &mut App) {
    let mode = mouse_mode(widget);
    if mode != MouseMode::Solid {
        set_click_through(window, true);
    }
    if mode == MouseMode::Controls {
        let handle = window.window_handle();
        let followed = Followed {
            handle,
            controls: Vec::new(),
            pointer: Pointer::default(),
        };
        let windows = &cx.default_global::<Mouse>().windows;
        windows.borrow_mut().insert(handle.window_id(), followed);
    }
}

/// Follows the pointer while one of the `open` windows has controls, and
/// stops when none has.
pub fn watch(open: &[WindowId], cx: &mut App) {
    if !cx.has_global::<Mouse>() {
        return;
    }
    let mouse = cx.global_mut::<Mouse>();
    let windows = mouse.windows.get_mut();
    windows.retain(|id, _| open.contains(id));
    let wanted = !windows.is_empty() && cfg!(any(windows, target_os = "macos"));
    if !wanted {
        mouse.task = None;
    } else if mouse.task.is_none() {
        let task = cx.spawn(async move |cx| {
            loop {
                cx.background_executor().timer(POLL).await;
                if cx.update(look).is_err() {
                    return;
                }
            }
        });
        cx.global_mut::<Mouse>().task = Some(task);
    }
}

/// Compares the pointer with the controls of every followed window.
fn look(cx: &mut App) {
    let windows = cx.global::<Mouse>().windows.borrow();
    let handles: Vec<AnyWindowHandle> = windows.values().map(|w| w.handle).collect();
    drop(windows);
    for handle in handles {
        // Fails only when the window is already gone.
        let _ = handle.update(cx, |_, window, cx| look_in(window, cx));
    }
}

fn look_in(window: &mut Window, cx: &mut App) {
    let Some((at, pressed)) = pointer(window) else {
        return;
    };
    let size = window.viewport_size();
    let change = Mouse::with(window, cx, |w| {
        let before = w.pointer;
        let now = follow(before, at, pressed, size, &w.controls)?;
        w.pointer = now;
        Some((before, now))
    });
    let Some((before, now)) = change.flatten() else {
        return;
    };
    if now.control.is_some() != before.control.is_some() {
        set_click_through(window, now.control.is_none());
    }
    let moved = MouseMoveEvent {
        position: at,
        pressed_button: None,
        modifiers: window.modifiers(),
    };
    window.dispatch_event(PlatformInput::MouseMove(moved), cx);
}

/// Lets clicks on an overlay window through to the window under it, or
/// takes them.
///
/// `WS_EX_TRANSPARENT` does that for windows of other processes only
/// together with `WS_EX_LAYERED`. A layered window has to be given its
/// opacity once.
#[cfg(windows)]
fn set_click_through(window: &Window, through: bool) {
    use windows::Win32::Foundation::COLORREF;
    use windows::Win32::UI::WindowsAndMessaging::{
        GWL_EXSTYLE, GetWindowLongPtrW, LWA_ALPHA, SetLayeredWindowAttributes, SetWindowLongPtrW,
        WS_EX_LAYERED, WS_EX_TRANSPARENT,
    };

    let Some(hwnd) = super::hwnd(window) else {
        tracing::warn!("no Win32 handle for an overlay window; it may block clicks");
        return;
    };
    let layered = WS_EX_LAYERED.0 as isize;
    let transparent = WS_EX_TRANSPARENT.0 as isize;
    // SAFETY: `hwnd` belongs to a live gpui window on this thread.
    unsafe {
        let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let wanted = if through {
            style | layered | transparent
        } else {
            style & !transparent
        };
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, wanted);
        if wanted & !style & layered != 0
            && let Err(e) = SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA)
        {
            tracing::warn!(error = %e, "could not make an overlay window opaque");
        }
    }
}

/// Lets clicks on an overlay window through to the window under it, or
/// takes them.
#[cfg(target_os = "macos")]
fn set_click_through(window: &Window, through: bool) {
    use objc::runtime::{NO, YES};
    use objc::{msg_send, sel, sel_impl};

    let Some(panel) = super::panel(window) else {
        tracing::warn!("no AppKit handle for an overlay window; it may block clicks");
        return;
    };
    let ignores = if through { YES } else { NO };
    // SAFETY: `panel` belongs to a live gpui window, and this is the main
    // thread.
    unsafe {
        let _: () = msg_send![panel, setIgnoresMouseEvents: ignores];
    }
}

/// Linux is only for debugging, without a game under the overlays.
#[cfg(not(any(windows, target_os = "macos")))]
fn set_click_through(_window: &Window, _through: bool) {}

/// Where the pointer is in window coordinates, also outside the window, and
/// whether a mouse button is down.
#[cfg(windows)]
fn pointer(window: &Window) -> Option<(Point<Pixels>, bool)> {
    use windows::Win32::Foundation::POINT;
    use windows::Win32::Graphics::Gdi::ScreenToClient;
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, VK_LBUTTON, VK_MBUTTON, VK_RBUTTON,
    };
    use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;

    let hwnd = super::hwnd(window)?;
    let mut at = POINT::default();
    // SAFETY: plain Win32 queries; `hwnd` belongs to a live gpui window.
    let pressed = unsafe {
        GetCursorPos(&mut at).ok()?;
        ScreenToClient(hwnd, &mut at).ok().ok()?;
        // The sign bit is set while the button is down.
        [VK_LBUTTON, VK_MBUTTON, VK_RBUTTON]
            .into_iter()
            .any(|key| GetAsyncKeyState(key.0.into()) < 0)
    };
    let scale = window.scale_factor();
    let at = gpui::point(
        Pixels::from(at.x as f32 / scale),
        Pixels::from(at.y as f32 / scale),
    );
    Some((at, pressed))
}

/// Where the pointer is in window coordinates, also outside the window, and
/// whether a mouse button is down.
#[cfg(target_os = "macos")]
fn pointer(window: &Window) -> Option<(Point<Pixels>, bool)> {
    use core_graphics::geometry::CGPoint;
    use objc::{class, msg_send, sel, sel_impl};

    let panel = super::panel(window)?;
    // SAFETY: AppKit getters called on the main thread; `panel` belongs to a
    // live gpui window. `NSPoint` is `CGPoint`.
    let (at, buttons) = unsafe {
        let at: CGPoint = msg_send![panel, mouseLocationOutsideOfEventStream];
        let buttons: usize = msg_send![class!(NSEvent), pressedMouseButtons];
        (at, buttons)
    };
    // AppKit counts from the bottom of the window.
    let at = gpui::point(
        Pixels::from(at.x as f32),
        window.viewport_size().height - Pixels::from(at.y as f32),
    );
    Some((at, buttons != 0))
}

/// Linux is only for debugging, without a game under the overlays.
#[cfg(not(any(windows, target_os = "macos")))]
fn pointer(_window: &Window) -> Option<(Point<Pixels>, bool)> {
    None
}

#[cfg(test)]
mod tests {
    use gpui::{point, px, size};

    use super::*;

    /// A 126x126 window with two controls in its header.
    const WINDOW: Size<Pixels> = size(px(126.), px(126.));
    const CONTROLS: [Bounds<Pixels>; 2] = [
        Bounds {
            origin: point(px(70.), px(6.)),
            size: size(px(16.), px(16.)),
        },
        Bounds {
            origin: point(px(95.), px(5.)),
            size: size(px(19.), px(19.)),
        },
    ];

    fn at(x: f32, y: f32, pressed: bool, before: Pointer) -> Option<Pointer> {
        follow(before, point(px(x), px(y)), pressed, WINDOW, &CONTROLS)
    }

    const OUTSIDE: Pointer = Pointer {
        inside: false,
        control: None,
    };
    const INSIDE: Pointer = Pointer {
        inside: true,
        control: None,
    };
    const ON_GEAR: Pointer = Pointer {
        inside: true,
        control: Some(1),
    };

    #[test]
    fn only_widgets_with_controls_take_clicks() {
        let taking: Vec<(Widget, MouseMode)> = Widget::ALL
            .into_iter()
            .map(|w| (w, mouse_mode(w)))
            .filter(|(_, mode)| *mode != MouseMode::Through)
            .collect();
        assert_eq!(
            taking,
            [
                (Widget::Timers, MouseMode::Controls),
                (Widget::Loading, MouseMode::Controls),
                (Widget::Benchmark, MouseMode::Controls),
                (Widget::Settings, MouseMode::Solid),
                (Widget::ObjectiveAlert, MouseMode::Controls),
            ]
        );
    }

    #[test]
    fn takes_clicks_only_over_a_control() {
        assert_eq!(at(20., 60., false, OUTSIDE), Some(INSIDE));
        assert_eq!(at(100., 10., false, INSIDE), Some(ON_GEAR));
        // Between the two controls.
        assert_eq!(at(90., 10., false, ON_GEAR), Some(INSIDE));
        assert_eq!(at(-1., 10., false, INSIDE), Some(OUTSIDE));
        // Nothing to do while the pointer stays where it was.
        assert_eq!(at(101., 11., false, ON_GEAR), None);
        assert_eq!(at(300., 300., false, OUTSIDE), None);
    }

    #[test]
    fn moves_from_control_to_control() {
        let on_lock = Pointer {
            inside: true,
            control: Some(0),
        };
        assert_eq!(at(75., 10., false, ON_GEAR), Some(on_lock));
    }

    #[test]
    fn a_press_ends_where_it_began() {
        // Pressed on the gear and dragged off it.
        assert_eq!(at(20., 60., true, ON_GEAR), None);
        // Pressed in the game and dragged onto the gear.
        assert_eq!(at(100., 10., true, INSIDE), None);
        assert_eq!(at(100., 10., false, INSIDE), Some(ON_GEAR));
    }

    #[test]
    fn a_control_outside_the_window_does_not_count() {
        let hidden = [Bounds::new(point(px(0.), px(130.)), size(px(50.), px(30.)))];
        let below = point(px(10.), px(140.));
        assert_eq!(follow(OUTSIDE, below, false, WINDOW, &hidden), None);
    }
}
