//! Copies a part of Riftlight's own window as a PNG, for the Share button
//! of the match summary card.
//!
//! Only this window is read, never the screen: other windows over it do not
//! end up in the image, and macOS asks for no permission.
//!
//! - Windows: `PrintWindow` with the composed content.
//! - macOS: CoreGraphics' image of one window.
//! - Other platforms have no copy, see [`SUPPORTED`].

use gpui::{Bounds, Pixels, Window};
use image::{ImageFormat, RgbaImage};

/// True where [`png`] works.
pub const SUPPORTED: bool = cfg!(any(windows, target_os = "macos"));

/// A window's number, to copy it from another thread.
#[derive(Debug, Clone, Copy)]
pub struct WindowNumber(isize);

/// The number of `window`.
pub fn number(window: &Window) -> Option<WindowNumber> {
    platform::number(window).map(WindowNumber)
}

/// `area` of the window as a PNG, `None` when the system gives no image.
/// `area` counts from the window's top left corner, `scale` is the window's
/// scale factor. Takes some milliseconds, so call it off the UI thread.
pub fn png(window: WindowNumber, area: Bounds<Pixels>, scale: f32) -> Option<Vec<u8>> {
    let shot = platform::copy(window.0)?;
    let at = |v: Pixels| (f32::from(v) * scale).round().max(0.) as u32;
    crop(
        &shot,
        [
            at(area.left()),
            at(area.top()),
            at(area.right()),
            at(area.bottom()),
        ],
    )
}

/// A window's pixels, four bytes each: blue, green, red and one unused.
#[cfg_attr(not(any(windows, target_os = "macos")), allow(dead_code))]
struct Shot {
    bgrx: Vec<u8>,
    stride: usize,
    width: u32,
    height: u32,
}

/// The part of `shot` between left, top, right and bottom as a PNG. What
/// lies outside the window is left out.
fn crop(shot: &Shot, [left, top, right, bottom]: [u32; 4]) -> Option<Vec<u8>> {
    let (right, bottom) = (right.min(shot.width), bottom.min(shot.height));
    if left >= right || top >= bottom {
        return None;
    }
    let mut pixels = Vec::with_capacity(((right - left) * (bottom - top) * 4) as usize);
    for y in top as usize..bottom as usize {
        let row = y * shot.stride;
        let row = shot
            .bgrx
            .get(row + left as usize * 4..row + right as usize * 4)?;
        for pixel in row.as_chunks::<4>().0 {
            pixels.extend_from_slice(&[pixel[2], pixel[1], pixel[0], 255]);
        }
    }
    let image = RgbaImage::from_raw(right - left, bottom - top, pixels)?;
    let mut png = std::io::Cursor::new(Vec::new());
    image.write_to(&mut png, ImageFormat::Png).ok()?;
    Some(png.into_inner())
}

#[cfg(windows)]
mod platform {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows::Win32::Foundation::{HWND, RECT};
    use windows::Win32::Graphics::Gdi::{
        BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleBitmap, CreateCompatibleDC,
        DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, GetDIBits, ReleaseDC, SelectObject,
    };
    use windows::Win32::Storage::Xps::{PRINT_WINDOW_FLAGS, PW_CLIENTONLY, PrintWindow};
    use windows::Win32::UI::WindowsAndMessaging::{GetClientRect, PW_RENDERFULLCONTENT};

    use super::Shot;

    pub fn number(window: &gpui::Window) -> Option<isize> {
        match HasWindowHandle::window_handle(window).ok()?.as_raw() {
            RawWindowHandle::Win32(h) => Some(h.hwnd.get()),
            _ => None,
        }
    }

    pub fn copy(window: isize) -> Option<Shot> {
        let window = HWND(window as *mut _);
        // SAFETY: plain GDI calls, which fail on a window that is gone.
        // Every object made here is released below, and `bgrx` has room for
        // the rows `GetDIBits` writes.
        unsafe {
            let mut client = RECT::default();
            GetClientRect(window, &mut client).ok()?;
            let (width, height) = (client.right, client.bottom);
            if width <= 0 || height <= 0 {
                return None;
            }
            let screen = GetDC(None);
            let memory = CreateCompatibleDC(Some(screen));
            let bitmap = CreateCompatibleBitmap(screen, width, height);
            let old = SelectObject(memory, bitmap.into());
            let flags = PRINT_WINDOW_FLAGS(PW_CLIENTONLY.0 | PW_RENDERFULLCONTENT);
            let copied = PrintWindow(window, memory, flags).as_bool();
            SelectObject(memory, old);
            let mut info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: width,
                    // Negative: rows from top to bottom.
                    biHeight: -height,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let stride = width as usize * 4;
            let mut bgrx = vec![0u8; stride * height as usize];
            let rows = GetDIBits(
                memory,
                bitmap,
                0,
                height as u32,
                Some(bgrx.as_mut_ptr().cast()),
                &mut info,
                DIB_RGB_COLORS,
            );
            let _ = DeleteObject(bitmap.into());
            let _ = DeleteDC(memory);
            ReleaseDC(None, screen);
            (copied && rows == height).then_some(Shot {
                bgrx,
                stride,
                width: width as u32,
                height: height as u32,
            })
        }
    }
}

#[cfg(target_os = "macos")]
mod platform {
    use core_graphics::display::CGRectNull;
    use core_graphics::window::{
        create_image, kCGWindowImageBestResolution, kCGWindowImageBoundsIgnoreFraming,
        kCGWindowListOptionIncludingWindow,
    };
    use objc::runtime::Object;
    use objc::{msg_send, sel, sel_impl};
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};

    use super::Shot;

    pub fn number(window: &gpui::Window) -> Option<isize> {
        let view = match HasWindowHandle::window_handle(window).ok()?.as_raw() {
            RawWindowHandle::AppKit(h) => h.ns_view.as_ptr().cast::<Object>(),
            _ => return None,
        };
        // SAFETY: `view` belongs to a live gpui window, and this is the main
        // thread. A message to a nil window returns 0.
        let number: isize = unsafe {
            let window: *mut Object = msg_send![view, window];
            msg_send![window, windowNumber]
        };
        (number > 0).then_some(number)
    }

    pub fn copy(window: isize) -> Option<Shot> {
        let window = u32::try_from(window).ok()?;
        // SAFETY: a constant of CoreGraphics. It means "the whole window".
        let whole = unsafe { CGRectNull };
        let image = create_image(
            whole,
            kCGWindowListOptionIncludingWindow,
            window,
            kCGWindowImageBoundsIgnoreFraming | kCGWindowImageBestResolution,
        )?;
        if image.bits_per_pixel() != 32 {
            return None;
        }
        Some(Shot {
            bgrx: image.data().bytes().to_vec(),
            stride: image.bytes_per_row(),
            width: image.width() as u32,
            height: image.height() as u32,
        })
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
mod platform {
    use super::Shot;

    pub fn number(_window: &gpui::Window) -> Option<isize> {
        None
    }

    pub fn copy(_window: isize) -> Option<Shot> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crop_cuts_the_area_and_swaps_blue_and_red() {
        // Three by two pixels with four bytes of padding per row; blue is
        // the column, green the row.
        let mut bgrx = Vec::new();
        for y in 0..2u8 {
            for x in 0..3u8 {
                bgrx.extend_from_slice(&[x, y, 9, 0]);
            }
            bgrx.extend_from_slice(&[0; 4]);
        }
        let shot = Shot {
            bgrx,
            stride: 16,
            width: 3,
            height: 2,
        };
        // The area reaches past the window's right edge.
        let png = crop(&shot, [1, 1, 8, 2]).unwrap();
        let image = image::load_from_memory(&png).unwrap().into_rgba8();
        assert_eq!(image.dimensions(), (2, 1));
        assert_eq!(image.get_pixel(0, 0).0, [9, 1, 1, 255]);
        assert_eq!(image.get_pixel(1, 0).0, [9, 1, 2, 255]);
        assert!(crop(&shot, [3, 0, 5, 2]).is_none());
    }
}
