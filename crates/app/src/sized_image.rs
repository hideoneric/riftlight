//! Images decoded at the size they are drawn.
//!
//! gpui's `img(path)` decodes a file at its full size and keeps it twice:
//! the pixels in RAM and a copy in a GPU texture, which Windows also counts
//! against the process. A 308x560 loading screen art drawn as a faded card
//! background costs as much as one drawn at full size. On the Live Game
//! page, the ten loading arts and one splash art took 53 MB this way
//! (private memory with and without images).
//!
//! [`sized_img`] decodes a PNG or JPEG scaled down to cover its box at the
//! window's scale factor, so the image looks the same and costs a fraction.
//! Other files (SVG, WebP, GIF) go to `img(path)` unchanged.
//!
//! Lifetime: images laid out inside a [`scope`] are freed when the scope is
//! no longer drawn. Each page and the overlay window have one, next to
//! their `retain_all` cache for plain `img()` calls. Images laid out
//! outside a scope (the title bar, dialogs) stay loaded, as with gpui's
//! default cache. Each size is its own image, so after the window moves to
//! a screen with another scale factor the old sizes stay until the page is
//! left. They are not dropped earlier because one page can draw the same
//! file at two sizes.

use std::cell::{OnceCell, RefCell};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    AbsoluteLength, AnyElement, App, AppContext, Asset, Bounds, Element, ElementId, Entity,
    EntityId, GlobalElementId, ImageCacheError, Img, InspectorElementId, IntoElement, LayoutId,
    Pixels, RenderImage, Window, img,
};
use image::imageops::FilterType;

/// An image file drawn in a `width` x `height` box, decoded at that size
/// (see the module doc). Set the element's size as with `img()`; with
/// `ObjectFit::Contain` or `Cover` the box is the element's box.
pub fn sized_img(
    path: impl Into<PathBuf>,
    width: impl Into<AbsoluteLength>,
    height: impl Into<AbsoluteLength>,
) -> Img {
    let path: PathBuf = path.into();
    if !scalable(&path) {
        return img(path);
    }
    let path: Arc<Path> = path.into();
    let (width, height) = (width.into(), height.into());
    // Found on the first call, which comes from the element's layout and so
    // runs inside its scope, even for a deferred element (only its paint is
    // deferred). Later calls, such as paint, use the same scope.
    let scope = OnceCell::new();
    img(move |window: &mut Window, cx: &mut App| {
        let scope: &Option<Rc<ScopeImages>> = scope.get_or_init(|| SCOPE.with_borrow(Clone::clone));
        let scale = window.scale_factor();
        let rem = window.rem_size();
        let device = |length: AbsoluteLength| (f32::from(length.to_pixels(rem)) * scale).ceil();
        let key = Key {
            path: path.clone(),
            width: device(width) as u32,
            height: device(height) as u32,
            scope: scope.as_ref().map(|s| s.id),
        };
        let image = window.use_asset::<Scaled>(&key, cx);
        if let Some(scope) = &scope {
            let loaded = image.as_ref().and_then(|r| r.as_ref().ok()).cloned();
            let mut images = scope.images.borrow_mut();
            match images.get_mut(&key) {
                Some(slot) => {
                    if slot.is_none() {
                        *slot = loaded;
                    }
                }
                None => {
                    images.insert(key, loaded);
                }
            }
        }
        image
    })
}

/// Frees the images that [`sized_img`] loads inside `child` once this
/// element is no longer drawn. `id` must name what is shown, so a new page
/// gets a new scope.
pub fn scope(id: impl Into<ElementId>, child: impl IntoElement) -> Scope {
    Scope {
        id: id.into(),
        child: child.into_any_element(),
    }
}

/// The element [`scope`] returns.
pub struct Scope {
    id: ElementId,
    child: AnyElement,
}

/// Files this module decodes. The others keep gpui's loader, which also
/// handles SVG and animations.
fn scalable(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| {
        ["png", "jpg", "jpeg"]
            .iter()
            .any(|x| e.eq_ignore_ascii_case(x))
    })
}

/// One decoded size of a file. `scope` keeps the images of different
/// scopes apart, so freeing one scope never takes an image another uses.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct Key {
    path: Arc<Path>,
    /// Box size in device pixels.
    width: u32,
    height: u32,
    scope: Option<EntityId>,
}

/// The images one scope requested. Shared by the scope's entity (which
/// frees them when released) and, while the scope lays out and paints its
/// child, by [`SCOPE`].
pub struct ScopeImages {
    id: EntityId,
    images: RefCell<HashMap<Key, Option<Arc<RenderImage>>>>,
}

thread_local! {
    /// The scope whose child is being laid out or painted, if any.
    static SCOPE: RefCell<Option<Rc<ScopeImages>>> = const { RefCell::new(None) };
}

/// Entity that owns a scope's images. gpui drops element state that a frame
/// did not use, which releases this entity and frees the images.
struct ScopeEntity(Rc<ScopeImages>);

fn new_scope(cx: &mut App) -> Entity<ScopeEntity> {
    let entity = cx.new(|cx| {
        ScopeEntity(Rc::new(ScopeImages {
            id: cx.entity_id(),
            images: RefCell::default(),
        }))
    });
    cx.observe_release(&entity, |scope, cx| {
        for (key, image) in scope.0.images.take() {
            if let Some(image) = image {
                cx.drop_image(image, None);
            }
            cx.remove_asset::<Scaled>(&key);
        }
    })
    .detach();
    entity
}

/// Runs `f` with `scope` as the current scope.
fn with_scope<R>(scope: &Rc<ScopeImages>, f: impl FnOnce() -> R) -> R {
    let previous = SCOPE.replace(Some(scope.clone()));
    let result = f();
    SCOPE.set(previous);
    result
}

impl IntoElement for Scope {
    type Element = Self;

    fn into_element(self) -> Self::Element {
        self
    }
}

impl Element for Scope {
    type RequestLayoutState = Option<Rc<ScopeImages>>;
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        Some(self.id.clone())
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let Some(id) = id else {
            return (self.child.request_layout(window, cx), None);
        };
        let entity = window.with_element_state::<Entity<ScopeEntity>, _>(id, |entity, _| {
            let entity = entity.unwrap_or_else(|| new_scope(cx));
            (entity.clone(), entity)
        });
        let scope = entity.read(cx).0.clone();
        let layout_id = with_scope(&scope, || self.child.request_layout(window, cx));
        (layout_id, Some(scope))
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        scope: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) {
        match scope {
            Some(scope) => with_scope(scope, || self.child.prepaint(window, cx)),
            None => self.child.prepaint(window, cx),
        };
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        scope: &mut Self::RequestLayoutState,
        _prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        match scope {
            Some(scope) => with_scope(scope, || self.child.paint(window, cx)),
            None => self.child.paint(window, cx),
        }
    }
}

/// gpui asset: a file decoded to cover a box.
enum Scaled {}

impl Asset for Scaled {
    type Source = Key;
    type Output = Result<Arc<RenderImage>, ImageCacheError>;

    // Not an `async fn`: the future must not borrow `cx`, since gpui runs
    // it on a background thread.
    #[allow(clippy::manual_async_fn)]
    fn load(
        key: Self::Source,
        _cx: &mut App,
    ) -> impl Future<Output = Self::Output> + Send + 'static {
        async move {
            let result = decode(&key.path, key.width, key.height);
            if let Err(e) = &result {
                tracing::debug!(path = %key.path.display(), error = %e, "could not decode an image");
            }
            result
        }
    }
}

/// Decodes the file at `path`, scaled down (never up) to the smallest size
/// that covers `width` x `height` with its aspect ratio kept, as BGRA.
fn decode(path: &Path, width: u32, height: u32) -> Result<Arc<RenderImage>, ImageCacheError> {
    let bytes = std::fs::read(path).map_err(|e| ImageCacheError::Io(Arc::new(e)))?;
    let mut pixels = image::load_from_memory(&bytes)
        .map_err(|e| ImageCacheError::Image(Arc::new(e)))?
        .into_rgba8();
    if let Some((w, h)) = cover_size(pixels.dimensions(), (width, height)) {
        // Resampling mixes neighbors, so colors must be weighted by alpha
        // first, or transparent pixels darken the edges.
        let translucent = pixels.pixels().any(|p| p[3] != 255);
        if translucent {
            premultiply(&mut pixels);
        }
        pixels = image::imageops::resize(&pixels, w, h, FilterType::CatmullRom);
        if translucent {
            unpremultiply(&mut pixels);
        }
    }
    // gpui draws BGRA.
    for pixel in pixels.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    Ok(Arc::new(RenderImage::new([image::Frame::new(pixels)])))
}

/// The size to scale an image of `size` to so it covers `target`, or `None`
/// when it is already that small.
fn cover_size(size: (u32, u32), target: (u32, u32)) -> Option<(u32, u32)> {
    let (w, h) = size;
    if w == 0 || h == 0 {
        return None;
    }
    let scale = (target.0 as f64 / w as f64).max(target.1 as f64 / h as f64);
    if scale >= 1.0 {
        return None;
    }
    let scaled = |n: u32| ((n as f64 * scale).ceil() as u32).clamp(1, n);
    Some((scaled(w), scaled(h)))
}

fn premultiply(pixels: &mut image::RgbaImage) {
    for p in pixels.pixels_mut() {
        let a = u16::from(p[3]);
        for c in &mut p.0[..3] {
            *c = ((u16::from(*c) * a + 127) / 255) as u8;
        }
    }
}

fn unpremultiply(pixels: &mut image::RgbaImage) {
    for p in pixels.pixels_mut() {
        let a = u16::from(p[3]);
        if a == 0 || a == 255 {
            continue;
        }
        for c in &mut p.0[..3] {
            *c = ((u16::from(*c) * 255 + a / 2) / a).min(255) as u8;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn covers_the_box() {
        // A 308x560 loading art in a 220x300 card: the width decides.
        assert_eq!(cover_size((308, 560), (220, 300)), Some((220, 400)));
        // A splash art in a wide, short box: the width decides.
        assert_eq!(cover_size((1215, 717), (760, 448)), Some((760, 449)));
        // A square icon drawn as a square.
        assert_eq!(cover_size((120, 120), (32, 32)), Some((32, 32)));
    }

    #[test]
    fn never_scales_up() {
        assert_eq!(cover_size((64, 64), (64, 64)), None);
        assert_eq!(cover_size((64, 64), (128, 32)), None);
        assert_eq!(cover_size((0, 10), (5, 5)), None);
    }

    #[test]
    fn scales_only_png_and_jpeg() {
        assert!(scalable(Path::new("a/Ahri_0.jpg")));
        assert!(scalable(Path::new("a/b.PNG")));
        assert!(!scalable(Path::new("a/b.svg")));
        assert!(!scalable(Path::new("a/b.webp")));
        assert!(!scalable(Path::new("a/b")));
    }

    #[test]
    fn decodes_scaled_and_keeps_edges() {
        let dir = std::env::temp_dir().join(format!("rl-sized-image-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("half.png");
        // Left half opaque red, right half fully transparent black.
        let source = image::RgbaImage::from_fn(64, 64, |x, _| {
            if x < 32 {
                image::Rgba([255, 0, 0, 255])
            } else {
                image::Rgba([0, 0, 0, 0])
            }
        });
        source.save(&path).unwrap();
        let image = decode(&path, 16, 16).unwrap();
        let size = image.size(0);
        assert_eq!((size.width.0, size.height.0), (16, 16));
        // Every pixel with any coverage is still pure red (BGRA order), not
        // darkened by the transparent black next to it.
        for pixel in image.as_bytes(0).unwrap().as_chunks::<4>().0 {
            if pixel[3] > 8 {
                assert_eq!((pixel[0], pixel[1]), (0, 0), "{pixel:?}");
                assert!(pixel[2] >= 250, "{pixel:?}");
            }
        }
        std::fs::remove_dir_all(&dir).ok();
    }
}
