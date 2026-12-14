//! Exercise the native caption handler without moving the user's cursor.

#![cfg(windows)]

use std::process::Command;
use std::time::{Duration, Instant};
use std::{process, thread};
use windows::Win32::Foundation::{LPARAM, RECT, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowW, GetWindowRect, HTCAPTION, IsZoomed, SMTO_ABORTIFHUNG, SendMessageTimeoutW,
    WM_NCHITTEST, WM_NCLBUTTONDBLCLK, WM_NCMOUSEMOVE,
};
use windows::core::HSTRING;

#[test]
#[ignore = "opens a demo window on an interactive Windows desktop"]
fn title_bar_passes_mouse_down_to_windows() {
    let title = format!("Riftlight caption test {}", process::id());
    let mut app = Command::new(env!("CARGO_BIN_EXE_riftlight"))
        .env("RIFTLIGHT_DEMO", "1")
        .env("RIFTLIGHT_PAGE", "home")
        .env("RIFTLIGHT_WINDOW_TITLE", &title)
        .spawn()
        .unwrap();
    let title = HSTRING::from(title);
    let deadline = Instant::now() + Duration::from_secs(15);
    let mut maximized = false;
    while Instant::now() < deadline {
        thread::sleep(Duration::from_millis(100));
        // SAFETY: Only target our uniquely titled demo window. These mouse
        // messages carry coordinates by value, never process-local pointers.
        unsafe {
            let Ok(hwnd) = FindWindowW(None, &title) else {
                continue;
            };
            let mut rect = RECT::default();
            if GetWindowRect(hwnd, &mut rect).is_err() {
                continue;
            }
            let (x, y) = (rect.left + 80, rect.top + 20);
            let screen = LPARAM(((y << 16) | (x & 0xffff)) as isize);
            let send = |message, area| {
                let mut result = 0;
                SendMessageTimeoutW(
                    hwnd,
                    message,
                    WPARAM(area as usize),
                    screen,
                    SMTO_ABORTIFHUNG,
                    2000,
                    Some(&mut result),
                );
                result
            };
            send(WM_NCMOUSEMOVE, HTCAPTION);
            if send(WM_NCHITTEST, 0) == HTCAPTION as usize {
                // gpui dispatches both drag start and double-click through
                // the same mouse-down handler. A hit test alone can pass
                // even when a focus handler cancels the native action.
                send(WM_NCLBUTTONDBLCLK, HTCAPTION);
                maximized = IsZoomed(hwnd).as_bool();
                break;
            }
        }
    }
    let _ = app.kill();
    app.wait().unwrap();
    assert!(
        maximized,
        "Windows did not handle the title bar double-click"
    );
}
