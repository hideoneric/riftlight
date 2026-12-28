//! Small reusable UI pieces, following docs/UI_REFERENCE.md.
//!
//! Most components are plain functions that return a styled element
//! (`Div` or `Stateful<Div>`), so callers can keep chaining gpui methods:
//! `card().w(px(320.)).child(...)`, `button(..).on_click(..)`. Sizes and
//! colors come from [`crate::theme`]. Images take an `Option<PathBuf>` from
//! the `AppState` image helpers and draw a placeholder for `None`.
//!
//! What is here, by section:
//! - basics: [`icon`], [`tooltip`], [`card`],
//!   [`divider`], [`vertical_divider`], [`two_tone`], [`micro_text`],
//!   [`count_label`], [`empty_state`], [`error_state`], [`skeleton`],
//!   [`scroll_container`], [`truncate_chars`], [`truncate_width`].
//! - page structure: [`PageHeader`], [`tab_bar`].
//! - numbers: [`tabular`] (tabular figures for number cells).
//! - stats: [`stat_strip`], [`stat_cell`], [`wr_chip`],
//!   [`progress_bar`], [`dashed_bar`].
//! - tables: [`TableColumn`], [`table_header`], [`table_row`].
//! - badges: [`rank_emblem`].
//! - images: [`champion_icon`], [`avatar`], [`item_icon`],
//!   [`rune_icon`], [`role_icon`].
//! - controls: [`button`], [`icon_button`], [`toggle`], [`segmented`],
//!   [`icon_segmented`], [`role_segmented`], [`dropdown_button`],
//!   [`TextInput`].
//! - toasts: [`toast_stack`].

pub mod text_input;

use std::cell::Cell;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    Animation, AnimationElement, AnimationExt, AnyElement, AnyView, App, AppContext, Bounds,
    BoxShadow, ClickEvent, Context, Deferred, DispatchPhase, Div, ElementId, Entity, FontWeight,
    HitboxBehavior, Hsla, IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    ParentElement, Pixels, Render, RenderOnce, Rgba, ScrollHandle, SharedString, Stateful, Styled,
    Svg, TextRun, Transformation, Window, canvas, deferred, div, fill, linear_color_stop,
    linear_gradient, point, prelude::*, px, radians, relative, size, svg,
};
use rl_engine::NotificationLevel;
use rl_engine::stats::Role;
use unicode_segmentation::UnicodeSegmentation;

use crate::assets::icons;
use crate::sized_image::{SizedImg, sized_img};
use crate::state::{AppState, Toast};
use crate::theme;

pub use text_input::{TextInput, TextInputEvent};

// ---------------------------------------------------------------- basics

/// An embedded SVG icon (see [`crate::assets::icons`]) tinted `color`.
/// Always use this instead of a bare `svg()`: gpui draws an svg only when
/// the svg element itself has a text color, and it is not inherited.
pub fn icon(path: &'static str, size: Pixels, color: impl Into<Hsla>) -> Svg {
    svg()
        .path(path)
        .size(size)
        .flex_none()
        .text_color(color.into())
}

/// Builder for `.tooltip(..)` on any element with an id:
/// `div().id("x").tooltip(tooltip("Label"))`.
pub fn tooltip(
    text: impl Into<SharedString>,
) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    let text = text.into();
    move |_, cx| cx.new(|_| Tooltip { text: text.clone() }).into()
}

/// The view behind [`tooltip`].
struct Tooltip {
    text: SharedString,
}

impl Render for Tooltip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .font_family(theme::FONT_FAMILY)
            .px(theme::SPACE_2)
            .py(theme::SPACE_1)
            .bg(theme::SHADE6)
            .border_1()
            .border_color(theme::SHADE4)
            .rounded(theme::RADIUS_SMALL)
            .text_size(theme::CAPTION)
            .text_color(theme::TEXT)
            .child(self.text.clone())
    }
}

/// A panel: surface fill, 1px border, 16px radius, 16px padding, children
/// stacked with 12px gaps.
pub fn card() -> Div {
    div()
        .flex()
        .flex_col()
        .gap(theme::SPACE_3)
        .p(theme::SPACE_4)
        .bg(theme::SURFACE)
        .border_1()
        .border_color(theme::CARD_BORDER)
        .rounded(theme::RADIUS_CARD)
}

/// A centered secondary line for a card with no data. Keep the card's
/// header and size around it.
pub fn empty_state(text: impl Into<SharedString>) -> Div {
    div()
        .flex()
        .items_center()
        .justify_center()
        .py(theme::SPACE_6)
        .text_size(theme::META)
        .text_color(theme::TEXT_SECONDARY)
        .child(text.into())
}

/// How long loading placeholders stay invisible. A cached answer arrives in
/// about 60 ms; without the wait, its skeleton flashes for a few frames.
const LOADING_DELAY: Duration = Duration::from_millis(150);
/// How long loading placeholders then take to fade in.
const LOADING_FADE: Duration = Duration::from_millis(150);

thread_local! {
    /// Loading placeholders built so far ([`delayed`]).
    static PLACEHOLDERS: Cell<u64> = const { Cell::new(0) };
}

thread_local! {
    /// True while the root view lays out the next page, hidden.
    static DRAWING_HIDDEN: Cell<bool> = const { Cell::new(false) };
}

/// True while the next page (or the next tab of the page on screen) is
/// drawn hidden. `AppState::route` gives that copy the new tab, and pages
/// skip state changes that belong to the page on screen.
pub fn drawing_hidden() -> bool {
    DRAWING_HIDDEN.with(Cell::get)
}

/// Runs `f` with [`drawing_hidden`] set.
pub fn draw_hidden<R>(f: impl FnOnce() -> R) -> R {
    let before = DRAWING_HIDDEN.with(|h| h.replace(true));
    let result = f();
    DRAWING_HIDDEN.with(|h| h.set(before));
    result
}

/// gpui's `deferred` for a page's menus and popups. gpui draws a deferred
/// element even when its parent is not painted, so a page drawn hidden
/// ([`drawing_hidden`]) gets an empty one instead.
pub fn page_popup(element: impl IntoElement) -> Deferred {
    if drawing_hidden() {
        deferred(div().into_any_element())
    } else {
        deferred(element.into_any_element())
    }
}

/// How many loading placeholders have been built. The root view compares
/// the count before and after it lays out a page to tell whether the page
/// is still loading.
pub fn placeholders_built() -> u64 {
    PLACEHOLDERS.with(Cell::get)
}

/// A loading placeholder: `element` stays invisible for [`LOADING_DELAY`],
/// then fades in, so data that arrives quickly replaces a blank area
/// instead of flashing gray blocks. It also marks its page as loading (see
/// [`placeholders_built`]). Elements with the same `id` under the same
/// parent share one start time.
pub fn delayed<E: Styled + IntoElement + 'static>(
    id: impl Into<ElementId>,
    element: E,
) -> AnimationElement<E> {
    note_loading();
    fade_in_late(id, element)
}

/// Runs `f` without marking the page as loading, for requests of content
/// the page does not draw yet (rows off screen).
pub fn without_loading<R>(f: impl FnOnce() -> R) -> R {
    let before = PLACEHOLDERS.with(Cell::get);
    let result = f();
    PLACEHOLDERS.with(|n| n.set(before));
    result
}

/// Marks the page being drawn as still loading, like a placeholder does.
/// For content without a placeholder: an image that is still on its way.
pub fn note_loading() {
    PLACEHOLDERS.with(|n| n.set(n.get() + 1));
}

/// The fade of [`delayed`] without marking the page as loading.
fn fade_in_late<E: Styled + IntoElement + 'static>(
    id: impl Into<ElementId>,
    element: E,
) -> AnimationElement<E> {
    let total = LOADING_DELAY + LOADING_FADE;
    let start = LOADING_DELAY.as_secs_f32() / total.as_secs_f32();
    element.with_animation(id, Animation::new(total), move |e, t| {
        e.opacity(((t - start) / (1. - start)).clamp(0., 1.))
    })
}

/// A gray block at the final size of content that is still loading. It
/// shows after a short delay (see [`delayed`]).
pub fn skeleton(width: Pixels, height: Pixels) -> AnimationElement<Div> {
    skeleton_rounded(width, height, theme::RADIUS_SMALL)
}

/// A [`skeleton`] with its own corner radius.
pub fn skeleton_rounded(width: Pixels, height: Pixels, radius: Pixels) -> AnimationElement<Div> {
    delayed(
        "skeleton",
        div().w(width).h(height).bg(theme::RAISED).rounded(radius),
    )
}

/// The error version of [`empty_state`]: the message in the loss color and
/// a "Retry" ghost button under it. Attach the retry action to the
/// returned button's id with `on_retry`.
pub fn error_state(
    id: impl Into<ElementId>,
    text: impl Into<SharedString>,
    on_retry: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Div {
    div()
        .flex()
        .flex_col()
        .items_center()
        .gap(theme::SPACE_2)
        .py(theme::SPACE_6)
        .child(
            div()
                .text_size(theme::META)
                .text_color(theme::LOSS)
                .child(text.into()),
        )
        .child(button(id, "Retry", ButtonStyle::Ghost).on_click(on_retry))
}

/// A vertical scroll area that fills its parent, with a scrollbar over its
/// right edge while `content` is taller. Needs a unique id.
pub fn scroll_container(id: impl Into<ElementId>, content: impl IntoElement) -> ScrollContainer {
    ScrollContainer {
        id: id.into(),
        handle: None,
        content: content.into_any_element(),
    }
}

/// See [`scroll_container`].
#[derive(IntoElement)]
pub struct ScrollContainer {
    id: ElementId,
    handle: Option<ScrollHandle>,
    content: AnyElement,
}

impl ScrollContainer {
    /// Scrolls through `handle` instead of one of its own.
    pub fn track_scroll(mut self, handle: &ScrollHandle) -> Self {
        self.handle = Some(handle.clone());
        self
    }
}

impl RenderOnce for ScrollContainer {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let id = SharedString::from(format!("{}-bar", self.id));
        let state = window.use_keyed_state(id, cx, |_, _| ScrollbarState::default());
        let state = state.read(cx).clone();
        let handle = self.handle.unwrap_or(state.handle);
        div()
            .relative()
            .size_full()
            .child(
                div()
                    .id(self.id)
                    .size_full()
                    .overflow_y_scroll()
                    .track_scroll(&handle)
                    .child(self.content),
            )
            .child(scrollbar(handle, state.grab))
    }
}

/// What a [`ScrollContainer`] keeps between frames.
#[derive(Clone, Default)]
struct ScrollbarState {
    handle: ScrollHandle,
    /// While the thumb is dragged: how far below its top it was grabbed.
    grab: Rc<Cell<Option<Pixels>>>,
}

/// Width of a scrollbar's thumb, and its distance from the right edge.
const SCROLLBAR_WIDTH: Pixels = px(7.);
const SCROLLBAR_INSET: Pixels = px(2.);
/// Space for the arrow above and below the thumb's track.
const SCROLLBAR_ARROW: Pixels = px(11.);
/// Shortest thumb, so it stays easy to grab on long pages.
const SCROLLBAR_MIN_THUMB: Pixels = px(32.);

/// Top (from the track's top) and height of a scrollbar's thumb, or `None`
/// when everything fits. `view` is the visible height, `hidden` how much
/// taller the content is, `scrolled` how far down it is.
fn scrollbar_thumb(
    track: Pixels,
    view: Pixels,
    hidden: Pixels,
    scrolled: Pixels,
) -> Option<(Pixels, Pixels)> {
    if hidden < px(1.) || track <= SCROLLBAR_MIN_THUMB {
        return None;
    }
    let height = (track * (view / (view + hidden))).max(SCROLLBAR_MIN_THUMB);
    let top = (track - height) * (scrolled / hidden).clamp(0., 1.);
    Some((top, height))
}

/// The bar of a [`ScrollContainer`]: a draggable thumb between two small
/// arrows. It reads `handle` while painting, after the scroll area's own
/// layout, so it is never a frame behind.
fn scrollbar(handle: ScrollHandle, grab: Rc<Cell<Option<Pixels>>>) -> impl IntoElement {
    canvas(
        |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::BlockMouseExceptScroll),
        move |bounds, hitbox, window, _| {
            let track = bounds.size.height - SCROLLBAR_ARROW * 2.;
            let (view, hidden) = (handle.bounds().size.height, handle.max_offset().height);
            let Some((thumb_top, thumb_height)) =
                scrollbar_thumb(track, view, hidden, -handle.offset().y)
            else {
                return;
            };
            let track_top = bounds.top() + SCROLLBAR_ARROW;
            let ratio = -((track - thumb_height) / hidden);
            window.paint_scroll_thumb(&handle, ratio, |window| {
                window.paint_quad(fill(
                    Bounds::new(
                        point(bounds.left(), track_top + thumb_top),
                        size(SCROLLBAR_WIDTH, thumb_height),
                    ),
                    theme::MENU_HOVER,
                ));
            });
            // The arrows: rows of 1, 3 and 5 pixels.
            let center = bounds.left() + SCROLLBAR_WIDTH / 2.;
            for row in 0..3 {
                let width = px(1. + 2. * row as f32);
                let row = px(row as f32);
                for y in [bounds.top() + px(5.) + row, bounds.bottom() - px(6.) - row] {
                    window.paint_quad(fill(
                        Bounds::new(point(center - width / 2., y), size(width, px(1.))),
                        theme::MENU_HOVER,
                    ));
                }
            }

            // Moves the thumb's top to `top` below the track's top.
            let view_id = window.current_view();
            let scroll_to = {
                let handle = handle.clone();
                move |top: Pixels, window: &mut Window, cx: &mut App| {
                    let part = (top / (track - thumb_height)).clamp(0., 1.);
                    let offset = point(handle.offset().x, -hidden * part);
                    window.drag_scroll(&handle, offset, view_id, cx);
                }
            };
            let end_drag = {
                let (handle, grab) = (handle.clone(), grab.clone());
                move |cx: &mut App| {
                    if grab.take().is_some() {
                        handle.end_drag();
                        cx.notify(view_id);
                    }
                }
            };
            window.on_mouse_event({
                let (grab, scroll_to) = (grab.clone(), scroll_to.clone());
                move |event: &MouseDownEvent, phase, window, cx| {
                    if phase != DispatchPhase::Bubble
                        || event.button != MouseButton::Left
                        || !hitbox.is_hovered(window)
                    {
                        return;
                    }
                    // The thumb may have moved since this layout.
                    handle.stop_wheel_scroll();
                    let Some((thumb_top, _)) =
                        scrollbar_thumb(track, view, hidden, -handle.offset().y)
                    else {
                        return;
                    };
                    let y = event.position.y - track_top;
                    if y >= thumb_top && y <= thumb_top + thumb_height {
                        grab.set(Some(y - thumb_top));
                    } else {
                        // A click beside the thumb brings it to the pointer.
                        grab.set(Some(thumb_height / 2.));
                        scroll_to(y - thumb_height / 2., window, cx);
                    }
                    cx.stop_propagation();
                }
            });
            window.on_mouse_event({
                let end_drag = end_drag.clone();
                move |event: &MouseMoveEvent, phase, window, cx| {
                    let Some(grabbed) = grab.get().filter(|_| phase == DispatchPhase::Capture)
                    else {
                        return;
                    };
                    if event.pressed_button == Some(MouseButton::Left) {
                        scroll_to(event.position.y - track_top - grabbed, window, cx);
                        cx.stop_propagation();
                    } else {
                        end_drag(cx);
                    }
                }
            });
            window.on_mouse_event(move |_: &MouseUpEvent, _, _, cx| end_drag(cx));
        },
    )
    .absolute()
    .top_0()
    .bottom_0()
    .right_0()
    .w(SCROLLBAR_WIDTH + SCROLLBAR_INSET)
}

/// A 1px horizontal divider in the border color.
pub fn divider() -> Div {
    div().h(px(1.)).w_full().flex_none().bg(theme::BORDER)
}

/// A 1px vertical divider in the border color, inset `inset` at the top and
/// bottom. It stretches to the height of a flex row.
pub fn vertical_divider(inset: Pixels) -> Div {
    div().w(px(1.)).flex_none().my(inset).bg(theme::BORDER)
}

/// One line in two tones: `primary` in primary text, then `secondary` in
/// secondary text ("Ahri" "Mid build", "Name" "#TAG"). Size and weight
/// come from the parent or the caller's chain.
pub fn two_tone(primary: impl Into<SharedString>, secondary: impl Into<SharedString>) -> Div {
    let secondary = secondary.into();
    div()
        .flex()
        .flex_wrap()
        .items_baseline()
        .gap(px(6.))
        .child(div().text_color(theme::TEXT).child(primary.into()))
        .when(!secondary.is_empty(), |d| {
            d.child(div().text_color(theme::TEXT_LABEL).child(secondary))
        })
}

/// `micro` text: 11px semibold uppercase in the label color, for table
/// headers and small captions ("LAST WEEK").
pub fn micro_text(text: impl Into<SharedString>) -> Div {
    div()
        .text_size(theme::MICRO)
        .font_weight(theme::SEMIBOLD)
        .text_color(theme::TEXT_LABEL)
        .child(text.into().to_uppercase())
}

/// A game count as `micro` text: "47,363 GAMES".
pub fn count_label(games: u64) -> Div {
    micro_text(format!("{} games", crate::format::format_count(games)))
}

/// Turns on tabular figures for the text inside `element`, so numbers in
/// a column line up. Use it on number cells and countdowns.
pub fn tabular<E: Styled>(mut element: E) -> E {
    element
        .text_style()
        .get_or_insert_with(Default::default)
        .font_features = Some(theme::tabular_features());
    element
}

/// `text` cut to at most `max` characters (grapheme clusters), with "…"
/// when it was longer. gpui 0.2's `truncate()` clips without drawing an
/// ellipsis, so names in narrow columns use this instead.
pub fn truncate_chars(text: &str, max: usize) -> String {
    let mut graphemes = text.graphemes(true);
    let head: String = graphemes.by_ref().take(max).collect();
    if graphemes.next().is_some() {
        format!("{}\u{2026}", head.trim_end())
    } else {
        head
    }
}

/// `text` cut to fit on a line of `max`, with "…" when it was longer.
/// `width` measures a text, see [`text_width`]. A space before the "…"
/// stays ("Twisted …"), as in the reference.
pub fn truncate_width(text: &str, max: Pixels, width: impl Fn(&str) -> Pixels) -> String {
    if width(text) <= max {
        return text.to_owned();
    }
    let mut head = text;
    while let Some((end, _)) = head.grapheme_indices(true).next_back() {
        head = &head[..end];
        let short = format!("{head}\u{2026}");
        if width(&short) <= max {
            return short;
        }
    }
    "\u{2026}".to_owned()
}

/// Width of `text` on one line in the window's font. The text system keeps
/// what it measured, so asking again in the next frame is cheap.
pub fn text_width(text: &str, size: Pixels, weight: FontWeight, window: &Window) -> Pixels {
    let mut font = window.text_style().font();
    font.weight = weight;
    let run = TextRun {
        len: text.len(),
        font,
        color: theme::TEXT.into(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    window
        .text_system()
        .shape_line(text.to_owned().into(), size, &[run], None)
        .width
}

// ---------------------------------------------------------------- page structure

/// The header at the top of champion, profile and tier list pages
/// (UI_REFERENCE "Page header"): breadcrumb, a 68px portrait at the top left, a two-tone
/// title, a description line, an "updated" line, and actions pinned to the
/// right. Every part except the title is optional.
///
/// ```ignore
/// PageHeader::new("Ahri")
///     .title_rest("Mid build, runes and items")
///     .breadcrumb("Champions / Ahri")
///     .portrait(champion_icon(path, "Ahri", px(68.)))
///     .description("Patch 26.23, Emerald+")
///     .action(button("x-refresh", "Refresh", ButtonStyle::Secondary))
/// ```
#[derive(IntoElement)]
pub struct PageHeader {
    title: SharedString,
    title_rest: Option<SharedString>,
    breadcrumb: Option<SharedString>,
    portrait: Option<AnyElement>,
    description: Option<SharedString>,
    updated: Option<SharedString>,
    actions: Vec<AnyElement>,
}

impl PageHeader {
    /// A header with only a title.
    pub fn new(title: impl Into<SharedString>) -> Self {
        PageHeader {
            title: title.into(),
            title_rest: None,
            breadcrumb: None,
            portrait: None,
            description: None,
            updated: None,
            actions: Vec::new(),
        }
    }

    /// Rest of the title, in secondary text after the title.
    pub fn title_rest(mut self, text: impl Into<SharedString>) -> Self {
        self.title_rest = Some(text.into());
        self
    }

    /// Breadcrumb line above the title ("Champions / Ahri").
    pub fn breadcrumb(mut self, text: impl Into<SharedString>) -> Self {
        self.breadcrumb = Some(text.into());
        self
    }

    /// 68px portrait on the left: a rounded square for champions, a circle
    /// for players. Overlay badges (tier, level) are the caller's part.
    pub fn portrait(mut self, portrait: impl IntoElement) -> Self {
        self.portrait = Some(portrait.into_any_element());
        self
    }

    /// One line of `body` secondary text under the title.
    pub fn description(mut self, text: impl Into<SharedString>) -> Self {
        self.description = Some(text.into());
        self
    }

    /// "Data updated 3 minutes ago" line in `meta` text.
    pub fn updated(mut self, text: impl Into<SharedString>) -> Self {
        self.updated = Some(text.into());
        self
    }
}

impl RenderOnce for PageHeader {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let text = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .gap(px(2.))
            .when_some(self.breadcrumb, |d, b| {
                d.child(
                    div()
                        .text_size(theme::META)
                        .text_color(theme::TEXT_SECONDARY)
                        .child(b),
                )
            })
            .child(
                // 22px bold, a step above `title`, as in the references.
                two_tone(self.title, self.title_rest.unwrap_or_default())
                    .text_size(px(22.))
                    .line_height(px(28.))
                    .font_weight(theme::BOLD),
            )
            .when_some(self.description, |d, t| {
                d.child(
                    div()
                        .text_size(theme::BODY)
                        .font_weight(theme::MEDIUM)
                        .text_color(theme::TEXT_SECONDARY)
                        .child(t),
                )
            })
            .when_some(self.updated, |d, t| {
                d.child(
                    div()
                        .text_size(theme::BODY)
                        .font_weight(theme::SEMIBOLD)
                        .text_color(theme::TEXT_SECONDARY)
                        .child(t),
                )
            });
        div()
            .flex()
            .items_start()
            .gap(theme::SPACE_3)
            .min_h(px(56.))
            .children(self.portrait)
            .child(text)
            .children(self.actions)
    }
}

/// A row of text tabs on a 1px bottom divider. The selected tab is primary
/// text with a 24x3 gold accent bar centered under it; the others are in the
/// label color and brighten on hover. `on_select` gets the clicked index.
pub fn tab_bar(
    id: impl Into<SharedString>,
    labels: impl IntoIterator<Item = impl Into<SharedString>>,
    selected: usize,
    on_select: impl Fn(usize, &mut Window, &mut App) + 'static,
) -> Div {
    let id = id.into();
    let on_select = Rc::new(on_select);
    div()
        .flex()
        .flex_wrap()
        .h(px(40.))
        .border_b_1()
        .border_color(theme::SHADE6)
        .children(labels.into_iter().enumerate().map(|(i, label)| {
            let on_select = on_select.clone();
            let active = i == selected;
            div()
                .id(ElementId::named_usize(id.clone(), i))
                .relative()
                .h_full()
                .flex()
                .items_center()
                .px(theme::SPACE_3)
                .text_size(theme::TAB)
                .font_weight(if active {
                    theme::SEMIBOLD
                } else {
                    theme::MEDIUM
                })
                .text_color(if active {
                    theme::TEXT
                } else {
                    theme::TEXT_LABEL
                })
                .cursor_pointer()
                .hover(|s| s.text_color(theme::TEXT))
                .on_click(move |_, window, cx| on_select(i, window, cx))
                .child(label.into())
                .when(active, |d| {
                    d.child(
                        div()
                            .absolute()
                            .left_0()
                            .right_0()
                            .bottom_0()
                            .flex()
                            .justify_center()
                            .child(
                                div()
                                    .w(px(24.))
                                    .h(px(3.))
                                    .rounded_t(px(2.))
                                    .bg(theme::ACCENT),
                            ),
                    )
                })
        }))
}

// ---------------------------------------------------------------- stats

/// The stat strip card: 82px tall, cells of equal width split by 1px
/// dividers inset 16px. Fill it with [`stat_cell`]s.
pub fn stat_strip(cells: impl IntoIterator<Item = AnyElement>) -> Div {
    let mut row = div()
        .flex()
        .h(theme::STAT_STRIP_HEIGHT)
        .bg(theme::SURFACE)
        .border_1()
        .border_color(theme::CARD_BORDER)
        .rounded(theme::RADIUS_CARD);
    for (i, cell) in cells.into_iter().enumerate() {
        if i > 0 {
            row = row.child(vertical_divider(theme::SPACE_4).bg(theme::SHADE6));
        }
        row = row.child(div().flex_1().min_w_0().flex().child(cell));
    }
    row
}

/// A stat strip cell: `meta` label over a value, centered.
/// Use [`stat_value`] for a plain value or pass a badge.
pub fn stat_cell(label: impl Into<SharedString>, value: impl IntoElement) -> AnyElement {
    div()
        .flex_1()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .child(
            div()
                .text_size(theme::META)
                .line_height(px(18.))
                .font_weight(theme::MEDIUM)
                .text_color(theme::STATS_LABEL)
                .child(label.into()),
        )
        .child(value)
        .into_any_element()
}

/// A stat strip value: 21px bold in `color`.
pub fn stat_value(text: impl Into<SharedString>, color: Rgba) -> Div {
    div()
        .text_size(px(21.))
        .line_height(px(26.))
        .font_weight(theme::BOLD)
        .text_color(color)
        .child(text.into())
}

/// A small raised chip with a win rate or similar ("52%"), `caption` size.
pub fn wr_chip(text: impl Into<SharedString>, color: Rgba) -> Div {
    div()
        .flex_none()
        .px(px(5.))
        .py(px(2.))
        .line_height(px(15.))
        .rounded(px(4.))
        .bg(theme::SHADE5)
        .text_size(theme::CAPTION)
        .font_weight(theme::SEMIBOLD)
        .text_color(color)
        .child(text.into())
}

/// A horizontal bar `height` tall on a raised track, filled to `fraction`
/// (clamped to 0..1) in `color`. Takes the parent's width.
pub fn progress_bar(fraction: f32, color: Rgba, height: Pixels) -> Div {
    let fraction = fraction.clamp(0., 1.);
    div()
        .w_full()
        .h(height)
        .rounded(height / 2.)
        .bg(theme::RAISED)
        .child(
            div()
                .h_full()
                .w(relative(fraction))
                .rounded_l(height / 2.)
                .when(fraction >= 1., |d| d.rounded_r(height / 2.))
                .bg(color),
        )
}

/// The 46x2 micro bar of six dashes under sorted table values, the first
/// `fraction` of them lit in `color`.
pub fn dashed_bar(fraction: f32, color: Rgba) -> Div {
    let lit = (fraction.clamp(0., 1.) * 6.).round() as usize;
    div().flex().gap(px(2.)).children((0..6).map(|i| {
        div().w(px(6.)).h(px(2.)).rounded(px(1.)).bg(if i < lit {
            color
        } else {
            theme::DASH_TRACK
        })
    }))
}

// ---------------------------------------------------------------- tables

/// A table column: header label and width (`None` = flex). Numeric columns
/// are centered, the first (name) column is left-aligned.
#[derive(Debug, Clone)]
pub struct TableColumn {
    /// Header text; shown uppercase.
    pub label: SharedString,
    /// Fixed width, or `None` to take the remaining space.
    pub width: Option<Pixels>,
    /// Center the header and cells (numbers); otherwise left-aligned.
    pub centered: bool,
    /// Show an info circle after the header text (the column needs an
    /// explanation, like WRI).
    pub info: bool,
}

impl TableColumn {
    /// A flexible left-aligned column (names).
    pub fn flex(label: impl Into<SharedString>) -> Self {
        TableColumn {
            label: label.into(),
            width: None,
            centered: false,
            info: false,
        }
    }

    /// A fixed-width centered column (numbers).
    pub fn fixed(label: impl Into<SharedString>, width: Pixels) -> Self {
        TableColumn {
            label: label.into(),
            width: Some(width),
            centered: true,
            info: false,
        }
    }
}

impl TableColumn {
    /// Adds the info circle after the header text.
    pub fn with_info(mut self) -> Self {
        self.info = true;
        self
    }
}

fn table_cell(column: &TableColumn) -> Div {
    let cell = div().flex().items_center().px(theme::SPACE_3);
    let cell = match column.width {
        Some(w) => cell.w(w).flex_none(),
        None => cell.flex_1().min_w_0(),
    };
    if column.centered {
        tabular(cell.justify_center())
    } else {
        cell
    }
}

/// Click handler of a sortable table header; gets the column index.
pub type SortHandler = Rc<dyn Fn(usize, &mut Window, &mut App)>;

/// A 34px table header row in 11px labels, on the card's fill with a line
/// under it. `sorted` marks the sorted column (primary text and a caret; `true` = descending).
/// With `on_sort`, every header is clickable.
pub fn table_header(
    id: impl Into<SharedString>,
    columns: &[TableColumn],
    sorted: Option<(usize, bool)>,
    on_sort: Option<SortHandler>,
) -> Div {
    let id = id.into();
    div()
        .flex()
        .h(theme::TABLE_HEADER_HEIGHT)
        .border_b_1()
        .border_color(theme::STATS_BORDER)
        .children(columns.iter().enumerate().map(|(i, column)| {
            let sort = sorted.filter(|(c, _)| *c == i).map(|(_, desc)| desc);
            let label = micro_text(column.label.clone())
                .text_size(theme::CAPTION)
                .when(sort.is_some(), |d| d.text_color(theme::TEXT));
            let caret = sort.map(|desc| {
                icon(icons::CARET_DOWN, px(16.), theme::TEXT).when(!desc, |s| {
                    s.with_transformation(Transformation::rotate(radians(std::f32::consts::PI)))
                })
            });
            let cell = table_cell(column)
                .id(ElementId::named_usize(id.clone(), i))
                .gap(px(2.))
                .child(label)
                .when(column.info, |c| {
                    c.child(icon(icons::INFO, px(16.), theme::alpha(theme::SHADE2, 0.9)).ml(px(3.)))
                })
                .children(caret);
            match on_sort.clone() {
                Some(handler) => cell
                    .cursor_pointer()
                    .hover(|s| s.text_color(theme::TEXT))
                    .on_click(move |_, window, cx| handler(i, window, cx))
                    .into_any_element(),
                None => cell.into_any_element(),
            }
        }))
}

/// The card around a [`table_header`] and its [`table_row`]s.
pub fn table_card() -> Div {
    card()
        .p_0()
        .gap_0()
        .overflow_hidden()
        .bg(theme::STATS_CARD)
        .border_color(theme::STATS_BORDER)
}

/// The 59px table body row number `index`, with a 1px bottom divider and a
/// hover fill; every other row is darker. The `last` row has no divider and
/// follows the round corners of [`table_card`]. Pass one cell element per
/// column, in order.
pub fn table_row(
    id: impl Into<ElementId>,
    index: usize,
    last: bool,
    columns: &[TableColumn],
    cells: impl IntoIterator<Item = AnyElement>,
) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .h(theme::TABLE_ROW_HEIGHT)
        .map(|d| {
            if last {
                d.rounded_b(theme::RADIUS_CARD)
            } else {
                d.border_b_1().border_color(theme::STATS_BORDER)
            }
        })
        .when(index % 2 == 1, |d| d.bg(theme::STATS_ROW_ALT))
        .hover(|s| s.bg(theme::SHADE6))
        .children(
            columns
                .iter()
                .zip(cells)
                .map(|(column, cell)| table_cell(column).child(cell)),
        )
}

// ---------------------------------------------------------------- badges

/// Riot's small crest of `tier` in its own colors. Until the file is
/// downloaded, or for an unknown tier, Riftlight's drawn crest tinted
/// `color` stands in.
pub fn rank_crest(
    tier: &str,
    size: impl Into<gpui::Length> + Clone,
    color: impl Into<Hsla>,
) -> AnyElement {
    match crate::game_art::mini_crest(tier) {
        Some(path) => sized_img(path).size(size).flex_none().into_any_element(),
        None => svg()
            .path(icons::RANK_CREST)
            .size(size)
            .flex_none()
            .text_color(color.into())
            .into_any_element(),
    }
}

/// A map objective, for [`objective_icon`]. The order is the frame order
/// of Riot's sprite ([`crate::game_art::OBJECTIVES`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Objective {
    /// Turret.
    Tower,
    /// Inhibitor.
    Inhibitor,
    /// Baron Nashor.
    Baron,
    /// Elemental dragon.
    Dragon,
    /// Rift Herald.
    Herald,
}

/// Riot's gray icon of a map objective in a `size` square, dimmed to the
/// reference's `#898c94`. Until the sprite is downloaded, Riftlight's drawn
/// glyph tinted `theme::TEXT_LABEL` stands in.
pub fn objective_icon(objective: Objective, size: Pixels) -> AnyElement {
    let Some(sprite) = crate::game_art::file(crate::game_art::OBJECTIVES) else {
        let glyph = match objective {
            Objective::Tower => icons::TOWER,
            Objective::Inhibitor => icons::INHIBITOR,
            Objective::Baron => icons::BARON,
            Objective::Dragon => icons::DRAGON,
            Objective::Herald => icons::OBJECTIVE,
        };
        return icon(glyph, size, theme::TEXT_LABEL).into_any_element();
    };
    // Show one 80px frame of the 80x560 sprite.
    div()
        .relative()
        .size(size)
        .flex_none()
        .overflow_hidden()
        .child(
            sized_img(sprite)
                .absolute()
                .left_0()
                .top(-size * objective as usize as f32)
                .w(size)
                .h(size * 7.)
                .grayscale(true)
                .opacity(0.85),
        )
        .into_any_element()
}

/// Tier emblem: Riot's ranked crest of `tier`, the detailed one above 28px
/// and the small one below. Until the files are downloaded, and for an
/// empty or unknown tier, it is a rounded badge with the tier's initials
/// ("--").
pub fn rank_emblem(tier: &str, size: Pixels) -> Div {
    let colors = theme::rank_colors(tier);
    let frame = || {
        div()
            .size(size)
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
    };
    if size > px(28.) {
        if let Some(path) = crate::game_art::crest(tier) {
            // Riot's crest has wide transparent margins; the reference
            // draws it about 20% larger than its box.
            return frame().child(sized_img(path).flex_none().size(size * 1.2));
        }
    } else if crate::game_art::mini_crest(tier).is_some() {
        return frame().child(rank_crest(tier, size, colors.fill));
    }
    let initials = match tier.to_ascii_uppercase().as_str() {
        "IRON" => "I",
        "BRONZE" => "B",
        "SILVER" => "S",
        "GOLD" => "G",
        "PLATINUM" => "P",
        "EMERALD" => "E",
        "DIAMOND" => "D",
        "MASTER" => "M",
        "GRANDMASTER" => "GM",
        "CHALLENGER" => "C",
        _ => "--",
    };
    div()
        .size(size)
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(theme::RADIUS_INNER)
        .bg(theme::mix(theme::SURFACE, colors.fill, 0.25))
        .border_2()
        .border_color(colors.fill)
        .text_size(size * 0.36)
        .font_weight(theme::BOLD)
        .text_color(colors.text)
        .child(initials)
}

/// [`rank_emblem`] of a rank filter. A filter for a tier and above
/// (`label` ends in "+", like "Emerald+") gets a small plus over the
/// crest's bottom right corner.
pub fn rank_filter_emblem(tier: &str, label: &str, size: Pixels) -> Div {
    let emblem = rank_emblem(tier, size);
    if !label.ends_with('+') {
        return emblem;
    }
    // The reference's plus is 9px wide with 3px arms in a 20px emblem.
    let arm = size * 0.45;
    let width = size * 0.15;
    let bar = |w: Pixels, h: Pixels| div().absolute().w(w).h(h).bg(theme::TEXT);
    emblem.relative().child(
        div()
            .absolute()
            .right(size * 0.075)
            .bottom(size * 0.125)
            .size(arm)
            .flex()
            .items_center()
            .justify_center()
            .child(bar(arm, width))
            .child(bar(width, arm)),
    )
}

// ---------------------------------------------------------------- images

/// Up to two initials of a name, for image placeholders.
pub fn initials(name: &str) -> String {
    let mut words = name.split_whitespace();
    let first = words.next().and_then(|w| w.chars().next());
    let second = words.next().and_then(|w| w.chars().next());
    match (first, second) {
        (Some(a), Some(b)) => format!("{a}{b}"),
        (Some(_), None) => name.trim().chars().take(2).collect(),
        _ => String::new(),
    }
    .to_uppercase()
}

fn placeholder(label: String, size: Pixels, radius: Pixels) -> Div {
    div()
        .size(size)
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .overflow_hidden()
        .rounded(radius)
        .bg(theme::RAISED)
        .text_color(theme::TEXT_HINT)
        .text_size(size * 0.36)
        .font_weight(theme::SEMIBOLD)
        .child(label)
}

/// A square image with a placeholder (initials of `label`) while the path
/// is unknown or the file cannot be decoded. The placeholder shows after a
/// short delay, because a cached image's path usually arrives a frame later.
fn image_or_placeholder(
    path: Option<PathBuf>,
    label: &str,
    size: Pixels,
    radius: Pixels,
) -> AnyElement {
    let label = initials(label);
    let placeholder =
        move |label: String| fade_in_late("image-placeholder", placeholder(label, size, radius));
    match path {
        Some(path) => portrait_img(path)
            .size(size)
            .flex_none()
            .rounded(radius)
            .with_fallback(move || placeholder(label.clone()).into_any_element())
            .into_any_element(),
        None => placeholder(label).into_any_element(),
    }
}

/// [`sized_img`] without the black border if `path` is a champion square.
pub fn portrait_img(path: PathBuf) -> SizedImg {
    let champion = is_champion_square(&path);
    let image = sized_img(path);
    if champion { image.crop_edges() } else { image }
}

/// True for a champion square from Data Dragon (the image cache's
/// `champion` folder), whose black border is cut off. Profile icons, which
/// [`avatar`] also draws, have none.
fn is_champion_square(path: &std::path::Path) -> bool {
    path.parent().and_then(|p| p.file_name()) == Some("champion".as_ref())
}

/// Champion portrait (rounded square). `path` from
/// `AppState::champion_image`, `name` for the placeholder initials.
pub fn champion_icon(path: Option<PathBuf>, name: &str, size: Pixels) -> AnyElement {
    image_or_placeholder(path, name, size, theme::RADIUS_SMALL)
}

/// A square image with its own corner `radius`, `name` for the placeholder
/// initials.
pub fn rounded_image(
    path: Option<PathBuf>,
    name: &str,
    size: Pixels,
    radius: Pixels,
) -> AnyElement {
    image_or_placeholder(path, name, size, radius)
}

/// Round player avatar (profile icon) or circular champion portrait.
pub fn avatar(path: Option<PathBuf>, name: &str, size: Pixels) -> AnyElement {
    image_or_placeholder(path, name, size, size / 2.)
}

/// `text` in primary color with a dark outline, for labels over images.
/// gpui has no text shadow, so dark copies stand in.
pub fn outlined_text(text: impl Into<SharedString>) -> Div {
    let text = text.into();
    let copy = |(x, y): (f32, f32)| {
        div()
            .absolute()
            .left(px(x))
            .top(px(y))
            .text_color(theme::alpha(theme::SHADE10, 0.7))
            .child(text.clone())
    };
    div()
        .relative()
        .whitespace_nowrap()
        .children([(-1., 0.), (1., 0.), (0., -1.), (0., 1.), (0., 2.)].map(copy))
        .child(div().relative().text_color(theme::TEXT).child(text.clone()))
}

/// Item icon. `None` draws an empty slot, a bit lighter than the card.
pub fn item_icon(path: Option<PathBuf>, size: Pixels) -> AnyElement {
    match path {
        Some(path) => sized_img(path)
            .size(size)
            .flex_none()
            .rounded(px(4.))
            .with_fallback(move || empty_slot(size).into_any_element())
            .into_any_element(),
        None => empty_slot(size).into_any_element(),
    }
}

fn empty_slot(size: Pixels) -> Div {
    div()
        .size(size)
        .flex_none()
        .rounded(px(4.))
        .bg(theme::EMPTY_SLOT)
}

/// Round rune or summoner spell icon.
pub fn rune_icon(path: Option<PathBuf>, size: Pixels) -> AnyElement {
    match path {
        Some(path) => sized_img(path)
            .size(size)
            .flex_none()
            .rounded(size / 2.)
            .with_fallback(move || empty_rune(size).into_any_element())
            .into_any_element(),
        None => empty_rune(size).into_any_element(),
    }
}

fn empty_rune(size: Pixels) -> Div {
    div()
        .size(size)
        .flex_none()
        .rounded(size / 2.)
        .bg(theme::RAISED)
}

/// `svg()` path of the League of Legends emblem: Riot's once downloaded,
/// Riftlight's drawn one before that.
pub fn league_icon() -> &'static str {
    crate::game_art::league_logo().unwrap_or(icons::GAME_LEAGUE)
}

/// Icon path of a role glyph; `None` is "all roles". Riot's position
/// icon once it is downloaded, Riftlight's drawn glyph before that.
pub fn role_icon_path(role: Option<Role>) -> &'static str {
    if let Some(path) = role.and_then(crate::game_art::position) {
        return path;
    }
    match role {
        Some(Role::Top) => icons::ROLE_TOP,
        Some(Role::Jungle) => icons::ROLE_JUNGLE,
        Some(Role::Middle) => icons::ROLE_MID,
        Some(Role::Bottom) => icons::ROLE_BOT,
        Some(Role::Utility) => icons::ROLE_SUPPORT,
        None => icons::GRID,
    }
}

/// Display name of a role; `None` is "All roles".
pub fn role_name(role: Option<Role>) -> &'static str {
    match role {
        Some(Role::Top) => "Top",
        Some(Role::Jungle) => "Jungle",
        Some(Role::Middle) => "Mid",
        Some(Role::Bottom) => "Bot",
        Some(Role::Utility) => "Support",
        None => "All roles",
    }
}

/// A role glyph tinted `color`.
pub fn role_icon(role: Option<Role>, size: Pixels, color: impl Into<Hsla>) -> Svg {
    icon(role_icon_path(role), size, color)
}

// ---------------------------------------------------------------- controls

/// Visual style of a [`button`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ButtonStyle {
    /// Accent fill, for the main action of a screen.
    Primary,
    /// Raised fill, for ordinary actions.
    Secondary,
    /// No fill until hover, for low-emphasis actions ("Retry").
    Ghost,
}

/// Fill of primary buttons: a gradient from pink to red.
pub fn primary_fill() -> gpui::Background {
    linear_gradient(
        105.,
        linear_color_stop(theme::PRIMARY_FROM, 0.),
        linear_color_stop(theme::PRIMARY_TO, 1.),
    )
}

/// A 36px text button. Attach the action with `.on_click(..)`.
pub fn button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    style: ButtonStyle,
) -> Stateful<Div> {
    let base = div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .h(theme::CONTROL_HEIGHT)
        .px(theme::SPACE_4)
        .rounded(theme::RADIUS_SMALL)
        .text_size(theme::LABEL)
        .font_weight(theme::SEMIBOLD)
        .cursor_pointer()
        .child(label.into());
    match style {
        ButtonStyle::Primary => base
            .bg(primary_fill())
            .rounded(px(8.))
            .text_size(px(14.))
            .text_color(theme::SHADE0)
            .hover(|s| s.bg(theme::PRIMARY_HOVER)),
        ButtonStyle::Secondary => base
            .bg(theme::RAISED)
            .text_color(theme::TEXT)
            .hover(|s| s.bg(theme::HOVER)),
        ButtonStyle::Ghost => base
            .text_color(theme::TEXT_SECONDARY)
            .hover(|s| s.bg(theme::HOVER).text_color(theme::TEXT)),
    }
}

/// A square icon-only button with a hover fill. `size` is the hit target;
/// the icon is a bit over half of it.
pub fn icon_button(
    id: impl Into<ElementId>,
    icon_path: &'static str,
    size: Pixels,
) -> Stateful<Div> {
    div()
        .id(id)
        .size(size)
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(theme::RADIUS_SMALL)
        .cursor_pointer()
        .hover(|s| s.bg(theme::HOVER))
        // gpui paints an svg only with a text color set on the svg itself;
        // it does not inherit one from the parent.
        .child(icon(icon_path, size * 0.55, theme::TEXT_LABEL))
}

/// A 42x24 on/off switch: green track and knob when on, gray when off.
/// `on_change` receives the new value.
pub fn toggle(
    id: impl Into<ElementId>,
    on: bool,
    on_change: impl Fn(bool, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    // The knob grows when the switch turns on.
    let (track, knob, knob_size, knob_left) = if on {
        (theme::TOGGLE_ON, theme::ONLINE, 16., 22.)
    } else {
        (theme::TOGGLE_OFF, theme::TOGGLE_KNOB_OFF, 13., 5.5)
    };
    div()
        .id(id)
        .relative()
        .flex_none()
        .w(px(42.))
        .h(px(24.))
        .rounded(px(12.))
        .bg(track)
        .cursor_pointer()
        .on_click(move |_, window, cx| on_change(!on, window, cx))
        .child(
            div()
                .absolute()
                .top(px((24. - knob_size) / 2.))
                .left(px(knob_left))
                .size(px(knob_size))
                .rounded_full()
                .bg(knob),
        )
}

/// The small switch of a table's filter (20x12px): [`toggle`]'s colors with
/// a 10px knob.
pub fn small_toggle(
    id: impl Into<ElementId>,
    on: bool,
    on_change: impl Fn(bool, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let (track, knob, knob_left) = if on {
        (theme::TOGGLE_ON, theme::ONLINE, px(9.))
    } else {
        (theme::TOGGLE_OFF, theme::TOGGLE_KNOB_OFF, px(1.))
    };
    div()
        .id(id)
        .relative()
        .flex_none()
        .w(px(20.))
        .h(px(12.))
        .rounded(px(6.))
        .bg(track)
        .cursor_pointer()
        .on_click(move |_, window, cx| on_change(!on, window, cx))
        .child(
            div()
                .absolute()
                .top(px(1.))
                .left(knob_left)
                .size(px(10.))
                .rounded(px(5.))
                .bg(knob),
        )
}

/// A segmented control of text labels. `on_select` gets the clicked index.
pub fn segmented(
    id: impl Into<SharedString>,
    labels: impl IntoIterator<Item = impl Into<SharedString>>,
    selected: usize,
    on_select: impl Fn(usize, &mut Window, &mut App) + 'static,
) -> Div {
    let id = id.into();
    let on_select = Rc::new(on_select);
    let labels: Vec<_> = labels.into_iter().collect();
    let count = labels.len();
    segment_group().children(labels.into_iter().enumerate().map(|(i, label)| {
        let on_select = on_select.clone();
        let active = i == selected;
        let id = ElementId::named_usize(id.clone(), i);
        segment(id, i, count, active)
            .px(theme::SPACE_3)
            .border_l_0()
            .text_size(theme::LABEL)
            .font_weight(theme::SEMIBOLD)
            .text_color(theme::TEXT)
            .when(!active, |d| d.bg(theme::SHADE8))
            .when(active, |d| {
                d.bg(theme::MENU_HOVER)
                    .border_1()
                    .border_color(theme::SHADE4)
            })
            .on_click(move |_, window, cx| on_select(i, window, cx))
            .child(label.into())
    }))
}

/// A segmented group of 45x36 icon buttons with tooltips: `items`
/// are (icon path, tooltip). `on_select` gets the clicked index.
pub fn icon_segmented(
    id: impl Into<SharedString>,
    items: impl IntoIterator<Item = (&'static str, SharedString)>,
    selected: usize,
    on_select: impl Fn(usize, &mut Window, &mut App) + 'static,
) -> Div {
    let id = id.into();
    let on_select = Rc::new(on_select);
    let items: Vec<_> = items.into_iter().collect();
    let count = items.len();
    segment_group().children(items.into_iter().enumerate().map(|(i, (path, tip))| {
        let on_select = on_select.clone();
        let id = ElementId::named_usize(id.clone(), i);
        segment(id, i, count, i == selected)
            .w(px(45.))
            .tooltip(tooltip(tip))
            .on_click(move |_, window, cx| on_select(i, window, cx))
            // Riot's position icons are white in every state; the
            // active segment shows only by its background.
            .child(icon(path, px(19.), theme::TEXT))
    }))
}

/// The role filter: an [`icon_segmented`] group of `roles` (`None` is
/// "All"). `on_select` gets the clicked role.
pub fn role_segmented(
    id: impl Into<SharedString>,
    roles: &[Option<Role>],
    selected: Option<Role>,
    on_select: impl Fn(Option<Role>, &mut Window, &mut App) + 'static,
) -> Div {
    let roles = roles.to_vec();
    let index = roles
        .iter()
        .position(|r| *r == selected)
        .unwrap_or(usize::MAX);
    let items: Vec<_> = roles
        .iter()
        .map(|&r| (role_icon_path(r), SharedString::from(role_name(r))))
        .collect();
    icon_segmented(id, items, index, move |i, window, cx| {
        if let Some(&role) = roles.get(i) {
            on_select(role, window, cx);
        }
    })
}

fn segment_group() -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .h(theme::CONTROL_HEIGHT)
        .bg(theme::MENU_SURFACE)
        .border_1()
        .border_color(theme::MENU_HOVER)
        .rounded(theme::RADIUS_CONTROL)
}

/// Segment `index` of `count`. The first and last one follow the rounded
/// corners of the group, inside its border.
fn segment(id: ElementId, index: usize, count: usize, active: bool) -> Stateful<Div> {
    let radius = theme::RADIUS_CONTROL - px(1.);
    div()
        .id(id)
        .h_full()
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .when(index > 0, |d| {
            d.border_l_1().border_color(theme::MENU_HOVER)
        })
        .when(index == 0, |d| d.rounded_l(radius))
        .when(index + 1 == count, |d| d.rounded_r(radius))
        .text_color(if active {
            theme::TEXT
        } else {
            theme::TEXT_SECONDARY
        })
        .when(active, |d| d.bg(theme::MENU_HOVER))
        .when(!active, |d| d.hover(|s| s.bg(theme::SHADE6)))
}

/// A 36px dropdown trigger: optional leading element (20px portrait or
/// icon), the label, and a caret. Opening a menu is the caller's part
/// (attach `.on_click(..)`).
pub fn dropdown_button(
    id: impl Into<ElementId>,
    leading: Option<AnyElement>,
    label: impl Into<SharedString>,
) -> Stateful<Div> {
    let (left, right) = if leading.is_some() {
        (theme::SPACE_2, theme::SPACE_3)
    } else {
        (theme::SPACE_3, theme::SPACE_2)
    };
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .gap(theme::SPACE_2)
        .h(theme::CONTROL_HEIGHT)
        .pl(left)
        .pr(right)
        .bg(theme::RAISED)
        .border_1()
        .border_color(theme::MENU_HOVER)
        .rounded(theme::RADIUS_CONTROL)
        .text_size(theme::LABEL)
        .font_weight(theme::SEMIBOLD)
        .text_color(theme::TEXT)
        .cursor_pointer()
        .hover(|s| s.bg(theme::SHADE5))
        .children(leading)
        .child(div().flex_1().child(label.into()))
        .child(icon(icons::CARET_DOWN, px(16.), theme::TEXT))
}

// ---------------------------------------------------------------- toasts

/// Color of a notification level.
pub fn level_color(level: NotificationLevel) -> gpui::Rgba {
    match level {
        NotificationLevel::Info => theme::BLUE,
        NotificationLevel::Warning => theme::YELLOW,
        NotificationLevel::Error => theme::LOSS,
    }
}

/// Width of a toast.
const TOAST_WIDTH: Pixels = px(348.);

/// How long a new toast takes to slide in.
const TOAST_ENTER: Duration = Duration::from_millis(180);

/// The toast stack, pinned under the nav row at the right edge of the
/// window: over the empty end of the page headers and clear of the live game
/// banner. New toasts go below the older ones, so nothing moves while it is
/// read.
pub fn toast_stack(state: &Entity<AppState>, cx: &App) -> Div {
    let toasts = state.read(cx).notifications.iter();
    div()
        .absolute()
        .top(theme::TITLE_BAR_HEIGHT + theme::NAV_ROW_HEIGHT + theme::SPACE_3)
        .right(theme::SPACE_4)
        .w(TOAST_WIDTH)
        .flex()
        .flex_col()
        .gap(theme::SPACE_2)
        .children(toasts.map(|toast| toast_card(toast, state)))
}

/// One toast: a tinted icon tile, the message and a dismiss button.
fn toast_card(toast: &Toast, state: &Entity<AppState>) -> impl IntoElement {
    let id = toast.id;
    let color = level_color(toast.level);
    let glyph = match toast.level {
        NotificationLevel::Info => icons::INFO,
        NotificationLevel::Warning | NotificationLevel::Error => icons::ALERT,
    };
    let state = state.clone();
    div()
        .id(("toast", id))
        .relative()
        // Clicks stop here; the wheel still scrolls the page.
        .block_mouse_except_scroll()
        .flex()
        .items_start()
        .gap(theme::SPACE_3)
        .p(theme::SPACE_3)
        .pr(theme::SPACE_2)
        .bg(theme::SHADE6)
        .border_1()
        .border_color(theme::SHADE5)
        .rounded(theme::RADIUS_INNER)
        .shadow(vec![BoxShadow {
            color: theme::alpha(theme::SHADE10, 0.6).into(),
            offset: point(px(0.), px(8.)),
            blur_radius: px(24.),
            spread_radius: px(0.),
        }])
        .child(
            div()
                .flex_none()
                .size(px(32.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(theme::RADIUS_CONTROL)
                .bg(theme::alpha(color, 0.14))
                .child(icon(glyph, px(18.), color)),
        )
        .child(
            div()
                .flex_1()
                // Lets a long message wrap instead of pushing the dismiss
                // button out of the card.
                .min_w_0()
                .min_h(px(32.))
                .flex()
                .flex_col()
                .justify_center()
                .text_size(theme::LABEL)
                .line_height(px(18.))
                .font_weight(theme::MEDIUM)
                .text_color(theme::TEXT)
                .child(toast.message.clone()),
        )
        .child(
            div()
                .id(("toast-dismiss", id))
                .group("toast-dismiss")
                .flex_none()
                .mt(px(4.))
                .size(px(24.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(theme::RADIUS_SMALL)
                .cursor_pointer()
                .hover(|s| s.bg(theme::HOVER))
                .child(
                    icon(icons::CLOSE, px(14.), theme::TEXT_LABEL)
                        .group_hover("toast-dismiss", |s| s.text_color(theme::TEXT)),
                )
                .on_click(move |_, _, cx| {
                    state.update(cx, |state, cx| state.dismiss_toast(id, cx))
                }),
        )
        .with_animation(
            ("toast-enter", id),
            Animation::new(TOAST_ENTER).with_easing(|t: f32| 1. - (1. - t) * (1. - t)),
            |card, t| card.opacity(t).left(px(16.) * (1. - t)),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scrollbar_thumb_follows_the_page() {
        let thumb =
            |hidden, scrolled| scrollbar_thumb(px(400.), px(400.), px(hidden), px(scrolled));
        // Nothing to scroll.
        assert_eq!(thumb(0., 0.), None);
        // Half of the page shows, so the thumb is half the track.
        assert_eq!(thumb(400., 0.), Some((px(0.), px(200.))));
        assert_eq!(thumb(400., 200.), Some((px(100.), px(200.))));
        assert_eq!(thumb(400., 400.), Some((px(200.), px(200.))));
        // Past the end it stays on the track, and it never gets too short.
        assert_eq!(thumb(400., 500.), Some((px(200.), px(200.))));
        assert_eq!(thumb(40_000., 0.), Some((px(0.), SCROLLBAR_MIN_THUMB)));
    }
}
