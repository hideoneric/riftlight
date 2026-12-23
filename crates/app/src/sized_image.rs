//! Images decoded at the size they are drawn.
//!
//! gpui's `img(path)` decodes a file at its full size and keeps it twice:
//! the pixels in RAM and a copy in a GPU texture, which Windows also counts
//! against the process. A 308x560 loading screen art drawn as a faded card
//! background costs as much as one drawn at full size. On the Live Game
//! page, the ten loading arts and one splash art took 53 MB this way
//! (private memory with and without images).
//!
//! [`sized_img`] decodes a PNG or JPEG at the size its element is laid out
//! at, in device pixels, so the GPU draws it pixel for pixel. A decode that
//! is even one pixel off makes the GPU resample it at a ratio near 1, which
//! blurs it visibly, and gpui rounds layout to whole device pixels, so a
//! size given by the caller cannot be exact. The element records its bounds
//! in prepaint and the image is chosen in paint. Layout gets the aspect
//! ratio from the file's last decoded size, as with `img()`. Until a size is
//! decoded the element draws the last decoded size, so a resize does not
//! flicker.
//! Other files (SVG, WebP, GIF) go to `img(path)` unchanged.
//!
//! [`SizedImg::crop_edges`] cuts the soft black border off champion
//! portraits, and [`SizedImg::blurred`] turns art into a page backdrop.
//! Both happen once, in the decode.
//!
//! Lifetime: images drawn inside a [`scope`] are freed when the scope is no
//! longer drawn. The overlay window has one, next to its `retain_all` cache
//! for plain `img()` calls. Pages use [`scope_with`] and a [`ScopeHandle`]
//! instead, which frees the images when the last handle is dropped, so a
//! page's images can outlive a visit to another page. Within a scope, a size is
//! freed once a newer size of the same file is drawn instead of it, and only
//! one size of a file decodes at a time, so a window resize does not queue
//! a decode per frame. Images drawn outside a scope (the title bar, dialogs)
//! stay loaded, as with gpui's default cache.

use std::cell::{Cell, OnceCell, RefCell};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    AnyElement, App, AppContext, Asset, Bounds, Element, ElementId, Entity, EntityId,
    GlobalElementId, ImageCacheError, Img, InspectorElementId, IntoElement, LayoutId, ObjectFit,
    Pixels, RenderImage, StyleRefinement, Styled, StyledImage, Window, img,
};
use image::imageops::FilterType;

type Loaded = Result<Arc<RenderImage>, ImageCacheError>;

/// Loads the image of one [`sized_img`] element.
type Loader = Rc<dyn Fn(&mut Window, &mut App) -> Option<Loaded>>;

/// An image file decoded at the size it is drawn (see the module doc).
/// Style it like `img()`, with an explicit size.
pub fn sized_img(path: impl Into<PathBuf>) -> SizedImg {
    let path: PathBuf = path.into();
    let fit = Rc::new(Cell::new(Fit::Contain));
    let effect = Rc::new(Cell::new(Effect::None));
    let size = Rc::new(Cell::new(None));
    if !scalable(&path) {
        return SizedImg {
            img: img(path),
            fit,
            effect,
            size,
            preload: None,
        };
    }
    let path: Arc<Path> = path.into();
    // Found on the first call, which comes from the element's layout and so
    // runs inside its scope, even for a deferred element (only its paint is
    // deferred). Later calls, such as paint, use the same scope.
    let scope = OnceCell::new();
    let laid_out_without_image = Cell::new(false);
    let load: Loader = Rc::new({
        let (fit, effect, size) = (fit.clone(), effect.clone(), size.clone());
        move |window: &mut Window, cx: &mut App| {
            let scope: &Option<Rc<ScopeImages>> =
                scope.get_or_init(|| SCOPE.with_borrow(Clone::clone));
            let scope = scope.as_deref();
            // Layout runs before the size is known. Any decoded size of the
            // file gives the element its aspect ratio, as `img()` does.
            let effect = effect.get();
            let Some((width, height)) = size.get() else {
                let latest = scope.and_then(|s| s.latest(&path, window, cx));
                let missing = scope.is_some() && latest.is_none();
                laid_out_without_image.set(missing);
                // Tells the root view that the page is still loading.
                if missing {
                    crate::components::note_loading();
                }
                return latest.map(Ok);
            };
            // A blurred image is stretched, so one size serves every box.
            let (width, height) = match effect {
                Effect::Blur => BLUR_SIZE,
                _ => (width, height),
            };
            let key = Key {
                path: path.clone(),
                width,
                height,
                fit: fit.get(),
                effect,
                scope: scope.map(|s| s.id),
            };
            let Some(scope) = scope else {
                return window.use_asset::<Scaled>(&key, cx);
            };
            let result = scope.load(key, window, cx);
            // The first image of this file arrived after layout. Lay out
            // again (once), so a box sized by the aspect ratio gets its size.
            if matches!(result, Some(Ok(_))) && laid_out_without_image.replace(false) {
                cx.notify(window.current_view());
            }
            result
        }
    });
    SizedImg {
        img: img({
            let load = load.clone();
            move |window: &mut Window, cx: &mut App| load(window, cx)
        }),
        fit,
        effect,
        size,
        preload: Some(load),
    }
}

/// The element [`sized_img`] returns, before layout.
pub struct SizedImg {
    img: Img,
    fit: Rc<Cell<Fit>>,
    effect: Rc<Cell<Effect>>,
    /// Device pixel size of the laid out element, set in prepaint.
    size: Rc<Cell<Option<(u32, u32)>>>,
    /// The image loader, called once more in prepaint (see
    /// [`SizedImgElement`]). `None` for files `img()` loads itself.
    preload: Option<Loader>,
}

impl SizedImg {
    /// As `StyledImage::object_fit`. The image is decoded for this fit.
    pub fn object_fit(mut self, object_fit: ObjectFit) -> Self {
        self.fit.set(Fit::from(&object_fit));
        self.img = self.img.object_fit(object_fit);
        self
    }

    /// Cuts [`EDGE`] off each side. Riot's champion squares end in a soft
    /// black border.
    pub fn crop_edges(self) -> Self {
        self.effect.set(Effect::CropEdges);
        self
    }

    /// Draws a small, heavily blurred copy of the image stretched over the
    /// element, for page backdrops.
    pub fn blurred(self) -> Self {
        self.effect.set(Effect::Blur);
        self.object_fit(ObjectFit::Fill)
    }

    /// As `StyledImage::grayscale`.
    pub fn grayscale(mut self, grayscale: bool) -> Self {
        self.img = self.img.grayscale(grayscale);
        self
    }

    /// As `StyledImage::with_fallback`.
    pub fn with_fallback(mut self, fallback: impl Fn() -> AnyElement + 'static) -> Self {
        self.img = self.img.with_fallback(fallback);
        self
    }
}

impl Styled for SizedImg {
    fn style(&mut self) -> &mut StyleRefinement {
        self.img.style()
    }
}

impl IntoElement for SizedImg {
    type Element = SizedImgElement;

    fn into_element(self) -> Self::Element {
        SizedImgElement {
            child: self.img.into_any_element(),
            size: self.size,
            preload: self.preload,
        }
    }
}

/// Lays out and paints the `img()` inside a [`SizedImg`], and tells it its
/// size between the two. Prepaint also starts the decode at that size,
/// because a page laid out hidden (while it loads behind the page on
/// screen) is never painted.
pub struct SizedImgElement {
    child: AnyElement,
    size: Rc<Cell<Option<(u32, u32)>>>,
    preload: Option<Loader>,
}

impl IntoElement for SizedImgElement {
    type Element = Self;

    fn into_element(self) -> Self::Element {
        self
    }
}

impl Element for SizedImgElement {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        // The image's own layout node, so the bounds below are its bounds.
        (self.child.request_layout(window, cx), ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _layout: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) {
        // gpui lays out in device pixels and rounds, so these are whole
        // numbers up to float error.
        let scale = window.scale_factor();
        let device = |length: Pixels| (f32::from(length) * scale).round().max(0.) as u32;
        self.size.set(Some((
            device(bounds.size.width),
            device(bounds.size.height),
        )));
        if let Some(preload) = &self.preload {
            preload(window, cx);
        }
        self.child.prepaint(window, cx);
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        _layout: &mut Self::RequestLayoutState,
        _prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.child.paint(window, cx);
    }
}

/// Frees the images that [`sized_img`] loads inside `child` once this
/// element is no longer drawn. `id` must name what is shown, so a new page
/// gets a new scope.
pub fn scope(id: impl Into<ElementId>, child: impl IntoElement) -> Scope {
    Scope {
        id: id.into(),
        handle: None,
        child: child.into_any_element(),
    }
}

/// A [`scope`] whose images live as long as `handle` (and its clones), not
/// as long as the element is drawn.
pub fn scope_with(
    id: impl Into<ElementId>,
    handle: &ScopeHandle,
    child: impl IntoElement,
) -> Scope {
    Scope {
        id: id.into(),
        handle: Some(handle.0.clone()),
        child: child.into_any_element(),
    }
}

/// Keeps the images of a [`scope_with`] in memory. Dropping the last clone
/// frees them.
#[derive(Clone)]
pub struct ScopeHandle(Entity<ScopeEntity>);

impl ScopeHandle {
    /// A scope with no images yet.
    pub fn new(cx: &mut App) -> Self {
        ScopeHandle(new_scope(cx))
    }

    /// Bytes of decoded pixels the scope holds.
    pub fn bytes(&self, cx: &App) -> usize {
        let state = self.0.read(cx).0.state.borrow();
        state
            .images
            .values()
            .map(|(image, _)| {
                let size = image.size(0);
                size.width.0.max(0) as usize * size.height.0.max(0) as usize * 4
            })
            .sum()
    }
}

/// The element [`scope`] and [`scope_with`] return.
pub struct Scope {
    id: ElementId,
    /// The scope's images, when the caller keeps them (see [`scope_with`]).
    handle: Option<Entity<ScopeEntity>>,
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

/// How an image fills its box, which decides the size to decode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Fit {
    /// Inside the box, aspect ratio kept (`Contain`, `ScaleDown`).
    Contain,
    /// Over the whole box, aspect ratio kept.
    Cover,
    /// Stretched to the box.
    Fill,
    /// At the file's own size.
    Natural,
}

impl From<&ObjectFit> for Fit {
    fn from(fit: &ObjectFit) -> Self {
        match fit {
            ObjectFit::Contain | ObjectFit::ScaleDown => Fit::Contain,
            ObjectFit::Cover => Fit::Cover,
            ObjectFit::Fill => Fit::Fill,
            ObjectFit::None => Fit::Natural,
        }
    }
}

/// What the decode does to the image besides scaling it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Effect {
    None,
    /// See [`SizedImg::crop_edges`].
    CropEdges,
    /// See [`SizedImg::blurred`].
    Blur,
}

/// Share of a champion square that is border, on each side.
const EDGE: f32 = 0.055;

/// Pixel size of a blurred image. The GPU smooths it when it stretches it.
const BLUR_SIZE: (u32, u32) = (64, 36);

/// One decoded size of a file. `scope` keeps the images of different
/// scopes apart, so freeing one scope never takes an image another uses.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct Key {
    path: Arc<Path>,
    /// Box size in device pixels.
    width: u32,
    height: u32,
    fit: Fit,
    effect: Effect,
    scope: Option<EntityId>,
}

/// The images of one scope. Shared by the scope's entity (which frees them
/// when released) and, while the scope lays out and paints its child, by
/// [`SCOPE`].
pub struct ScopeImages {
    id: EntityId,
    state: RefCell<ScopeState>,
}

#[derive(Default)]
struct ScopeState {
    /// Decoded images and the frame each was last drawn in.
    images: HashMap<Key, (Arc<RenderImage>, u64)>,
    /// Files that could not be decoded, kept so they are not retried.
    failed: HashMap<Key, ImageCacheError>,
    /// The size of each file that is decoding. One at a time per file.
    decoding: HashMap<Arc<Path>, Key>,
    /// Counts the scope's paints.
    frame: u64,
}

impl ScopeImages {
    /// The image for `key`, decoding it if needed. Until it is ready, the
    /// file's last drawn size, if any.
    fn load(&self, key: Key, window: &mut Window, cx: &mut App) -> Option<Loaded> {
        let mut state = self.state.borrow_mut();
        if !state.finish_decode(&key.path, window, cx) {
            // Wait for it before starting another size.
            return state.latest(&key.path).map(Ok);
        }
        let frame = state.frame;
        if let Some((image, drawn)) = state.images.get_mut(&key) {
            *drawn = frame;
            return Some(Ok(image.clone()));
        }
        if let Some(error) = state.failed.get(&key) {
            return Some(Err(error.clone()));
        }
        match window.use_asset::<Scaled>(&key, cx) {
            Some(result) => {
                state.store(key, result.clone());
                Some(result)
            }
            None => {
                state.decoding.insert(key.path.clone(), key.clone());
                state.latest(&key.path).map(Ok)
            }
        }
    }

    /// The most recently drawn size of `path`, marked as drawn now. A
    /// decode of `path` that has finished counts.
    fn latest(&self, path: &Path, window: &mut Window, cx: &mut App) -> Option<Arc<RenderImage>> {
        let mut state = self.state.borrow_mut();
        state.finish_decode(path, window, cx);
        state.latest(path)
    }
}

impl ScopeState {
    /// Stores the decode of `path` that is running, if it has finished.
    /// False while it is still running.
    fn finish_decode(&mut self, path: &Path, window: &mut Window, cx: &mut App) -> bool {
        let Some(busy) = self.decoding.get(path).cloned() else {
            return true;
        };
        match window.use_asset::<Scaled>(&busy, cx) {
            None => false,
            Some(result) => {
                self.decoding.remove(path);
                self.store(busy, result);
                true
            }
        }
    }

    fn latest(&mut self, path: &Path) -> Option<Arc<RenderImage>> {
        let frame = self.frame;
        let (image, drawn) = self
            .images
            .iter_mut()
            .filter(|(key, _)| *key.path == *path)
            .map(|(_, entry)| entry)
            .max_by_key(|(_, drawn)| *drawn)?;
        *drawn = frame;
        Some(image.clone())
    }

    fn store(&mut self, key: Key, result: Loaded) {
        match result {
            Ok(image) => {
                self.images.insert(key, (image, self.frame));
            }
            Err(error) => {
                self.failed.insert(key, error);
            }
        }
    }

    /// Ends a paint: frees each size that was not drawn while another size
    /// of the same file was, and returns them. Sizes of files not drawn at
    /// all stay, for a list that builds only its visible rows.
    fn end_frame(&mut self) -> Vec<(Key, Arc<RenderImage>)> {
        let frame = self.frame;
        self.frame += 1;
        let drawn: HashSet<Arc<Path>> = self
            .images
            .iter()
            .filter(|(_, (_, at))| *at == frame)
            .map(|(key, _)| key.path.clone())
            .collect();
        let stale: Vec<Key> = self
            .images
            .iter()
            .filter(|(key, (_, at))| *at != frame && drawn.contains(&key.path))
            .map(|(key, _)| key.clone())
            .collect();
        stale
            .into_iter()
            .filter_map(|key| self.images.remove(&key).map(|(image, _)| (key, image)))
            .collect()
    }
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
            state: RefCell::default(),
        }))
    });
    cx.observe_release(&entity, |scope, cx| {
        let state = scope.0.state.take();
        for (key, (image, _)) in state.images {
            cx.drop_image(image, None);
            cx.remove_asset::<Scaled>(&key);
        }
        let others = state.failed.into_keys().chain(state.decoding.into_values());
        for key in others {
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
        let entity = match (&self.handle, id) {
            (Some(entity), _) => entity.clone(),
            (None, Some(id)) => {
                window.with_element_state::<Entity<ScopeEntity>, _>(id, |entity, _| {
                    let entity = entity.unwrap_or_else(|| new_scope(cx));
                    (entity.clone(), entity)
                })
            }
            (None, None) => return (self.child.request_layout(window, cx), None),
        };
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
        let Some(scope) = scope else {
            self.child.paint(window, cx);
            return;
        };
        with_scope(scope, || self.child.paint(window, cx));
        let stale = scope.state.borrow_mut().end_frame();
        for (key, image) in stale {
            cx.drop_image(image, Some(window));
            cx.remove_asset::<Scaled>(&key);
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
            let result = decode(&key.path, (key.width, key.height), key.fit, key.effect);
            if let Err(e) = &result {
                tracing::debug!(path = %key.path.display(), error = %e, "could not decode an image");
            }
            result
        }
    }
}

/// Decodes the file at `path`, scaled down (never up) to fill a box of
/// `size` device pixels the way `fit` does, as BGRA.
fn decode(path: &Path, size: (u32, u32), fit: Fit, effect: Effect) -> Loaded {
    let bytes = std::fs::read(path).map_err(|e| ImageCacheError::Io(Arc::new(e)))?;
    let mut pixels = image::load_from_memory(&bytes)
        .map_err(|e| ImageCacheError::Image(Arc::new(e)))?
        .into_rgba8();
    if effect == Effect::CropEdges {
        let (w, h) = pixels.dimensions();
        let cut = |side: u32| (side as f32 * EDGE).round() as u32;
        let (x, y) = (cut(w), cut(h));
        pixels = image::imageops::crop_imm(&pixels, x, y, w - 2 * x, h - 2 * y).to_image();
    }
    if let Some((w, h)) = target_size(pixels.dimensions(), size, fit) {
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
    // gpui draws the overflow of a covering image past the box, and rounds
    // the corners of that larger picture. Without the overflow the corners
    // are the box's own.
    if let Some((x, y, w, h)) = cover_crop(pixels.dimensions(), size, fit) {
        pixels = image::imageops::crop_imm(&pixels, x, y, w, h).to_image();
    }
    if effect == Effect::Blur {
        pixels = image::imageops::blur(&pixels, 5.);
    }
    // gpui draws BGRA.
    for pixel in pixels.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    Ok(Arc::new(RenderImage::new([image::Frame::new(pixels)])))
}

/// The middle part (x, y, width, height) of an image of `size` that has the
/// shape of the `target` box, or `None` when `fit` does not cover the box or
/// the image has its shape already.
fn cover_crop(size: (u32, u32), target: (u32, u32), fit: Fit) -> Option<(u32, u32, u32, u32)> {
    if fit != Fit::Cover || target.0 == 0 || target.1 == 0 {
        return None;
    }
    let (w, h) = size;
    let side = |of: u32, a: u32, b: u32, most: u32| {
        let side = f64::from(of) * f64::from(a) / f64::from(b);
        (side.round() as u32).clamp(1, most)
    };
    let cw = side(h, target.0, target.1, w.max(1));
    let ch = side(w, target.1, target.0, h.max(1));
    ((cw, ch) != size).then_some(((w - cw) / 2, (h - ch) / 2, cw, ch))
}

/// The size an image of `size` is drawn at in a `target` box with `fit`, or
/// `None` when that is not smaller. gpui then draws the result without
/// scaling it. A zero side of the box (not laid out yet) does not count.
fn target_size(size: (u32, u32), target: (u32, u32), fit: Fit) -> Option<(u32, u32)> {
    let (w, h) = size;
    if w == 0 || h == 0 {
        return None;
    }
    let ratio = |side: u32, of: u32| (side > 0).then(|| f64::from(side) / f64::from(of));
    let ratios = (ratio(target.0, w), ratio(target.1, h));
    let out = match fit {
        Fit::Natural => return None,
        Fit::Fill => {
            let side = |t: u32, n: u32| if t > 0 { t.min(n) } else { n };
            (side(target.0, w), side(target.1, h))
        }
        Fit::Contain | Fit::Cover => {
            let scale = match ratios {
                (Some(a), Some(b)) if fit == Fit::Contain => a.min(b),
                (Some(a), Some(b)) => a.max(b),
                (Some(a), None) | (None, Some(a)) => a,
                (None, None) => return None,
            };
            if scale >= 1.0 {
                return None;
            }
            let scaled = |n: u32| ((f64::from(n) * scale).round() as u32).clamp(1, n);
            (scaled(w), scaled(h))
        }
    };
    (out != size).then_some(out)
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
    fn fits_the_box() {
        // A 308x560 loading art covering a 204x372 card: the height decides,
        // and the side that decides is exactly the box.
        assert_eq!(
            target_size((308, 560), (204, 372), Fit::Cover),
            Some((205, 372))
        );
        assert_eq!(
            target_size((1215, 717), (1054, 526), Fit::Cover),
            Some((1054, 622))
        );
        // Contained, the other side is inside the box.
        assert_eq!(
            target_size((1215, 717), (720, 405), Fit::Contain),
            Some((686, 405))
        );
        assert_eq!(
            target_size((120, 120), (32, 32), Fit::Contain),
            Some((32, 32))
        );
        assert_eq!(target_size((120, 90), (40, 40), Fit::Fill), Some((40, 40)));
        // Height not laid out yet: the width decides.
        assert_eq!(
            target_size((1215, 717), (1054, 0), Fit::Cover),
            Some((1054, 622))
        );
    }

    #[test]
    fn covering_images_keep_the_middle() {
        let crop = |size, target| cover_crop(size, target, Fit::Cover);
        assert_eq!(crop((290, 290), (290, 130)), Some((0, 80, 290, 130)));
        assert_eq!(crop((400, 130), (290, 130)), Some((55, 0, 290, 130)));
        // Smaller than the box: only the shape changes.
        assert_eq!(crop((100, 100), (400, 200)), Some((0, 25, 100, 50)));
        assert_eq!(crop((64, 64), (32, 32)), None);
        assert_eq!(crop((64, 64), (32, 0)), None);
        assert_eq!(cover_crop((64, 64), (32, 16), Fit::Contain), None);
    }

    #[test]
    fn never_scales_up() {
        assert_eq!(target_size((64, 64), (64, 64), Fit::Cover), None);
        assert_eq!(target_size((64, 64), (128, 32), Fit::Cover), None);
        assert_eq!(target_size((64, 64), (128, 128), Fit::Fill), None);
        assert_eq!(target_size((500, 500), (40, 40), Fit::Natural), None);
        assert_eq!(target_size((0, 10), (5, 5), Fit::Cover), None);
        assert_eq!(target_size((10, 10), (0, 0), Fit::Contain), None);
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
        let image = decode(&path, (16, 16), Fit::Contain, Effect::None).unwrap();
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
        // Without its edges: 64 - 2 * 4 pixels wide.
        let cropped = decode(&path, (64, 64), Fit::Contain, Effect::CropEdges).unwrap();
        assert_eq!(cropped.size(0).width.0, 56);
        let blurred = decode(&path, BLUR_SIZE, Fit::Fill, Effect::Blur).unwrap();
        assert_eq!(blurred.size(0).height.0, 36);
        std::fs::remove_dir_all(&dir).ok();
    }
}
