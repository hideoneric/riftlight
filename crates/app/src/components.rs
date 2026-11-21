//! Small reusable UI pieces.
//!
//! Most components are plain functions that return a styled element
//! (`Div` or `Stateful<Div>`), so callers can keep chaining gpui methods:
//! `card().w(px(320.)).child(...)`, `button(..).on_click(..)`. Sizes and
//! colors come from [`crate::theme`]. Images take an `Option<PathBuf>` from
//! the `AppState` image helpers and draw a placeholder for `None`.

pub mod text_input;

use std::path::PathBuf;

use gpui::{
    AnyElement, AnyView, App, AppContext, Context, Div, ElementId, Entity, Hsla, IntoElement,
    ParentElement, Pixels, Render, SharedString, Stateful, Styled, Svg, Window, div, img,
    prelude::*, px, svg,
};
use rl_engine::stats::TierGrade;
use rl_engine::{NotificationLevel, RankView};

use crate::assets::icons;
use crate::state::AppState;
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

/// A panel: surface fill, 1px border, 10px radius, 16px padding, children
/// stacked with 12px gaps.
pub fn card() -> Div {
    div()
        .flex()
        .flex_col()
        .gap(theme::SPACE_3)
        .p(theme::SPACE_4)
        .bg(theme::SURFACE)
        .border_1()
        .border_color(theme::BORDER)
        .rounded(theme::RADIUS_CARD)
}

/// A card title row: the title on the left; add controls with `.child(..)`
/// and they sit on the right.
pub fn section_header(title: impl Into<SharedString>) -> Div {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(theme::SPACE_2)
        .child(
            div()
                .text_size(theme::SECTION)
                .font_weight(theme::SEMIBOLD)
                .text_color(theme::TEXT)
                .child(title.into()),
        )
}

/// A label over a value, for stat strips and summaries.
pub fn stat_pill(label: impl Into<SharedString>, value: impl Into<SharedString>) -> Div {
    div()
        .flex()
        .flex_col()
        .items_center()
        .gap(px(2.))
        .px(theme::SPACE_3)
        .py(theme::SPACE_2)
        .bg(theme::RAISED)
        .rounded(theme::RADIUS_SMALL)
        .child(
            div()
                .text_size(theme::CAPTION)
                .text_color(theme::TEXT_SECONDARY)
                .child(label.into()),
        )
        .child(
            div()
                .text_size(theme::BODY)
                .font_weight(theme::SEMIBOLD)
                .text_color(theme::TEXT)
                .child(value.into()),
        )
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

/// A gray block at the final size of content that is still loading.
pub fn skeleton(width: Pixels, height: Pixels) -> Div {
    div()
        .w(width)
        .h(height)
        .bg(theme::RAISED)
        .rounded(theme::RADIUS_SMALL)
}

/// A vertical scroll area that fills its parent. Needs a unique id.
pub fn scroll_container(id: impl Into<ElementId>) -> Stateful<Div> {
    div().id(id).size_full().overflow_y_scroll()
}

// ---------------------------------------------------------------- badges

/// Tier list grade badge ("S+", "A", ...) as a square in the tier color.
pub fn tier_badge(grade: TierGrade, size: Pixels) -> Div {
    div()
        .size(size)
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(theme::RADIUS_SMALL)
        .bg(theme::tier_color(grade))
        .text_color(theme::SHADE10)
        .text_size(size * 0.5)
        .font_weight(theme::BOLD)
        .child(grade.as_str())
}

/// Ranked standing in the tier's text color: "Gold II 45 LP", or
/// "Unranked" in the hint color.
pub fn rank_label(rank: Option<&RankView>) -> Div {
    let Some(rank) = rank else {
        return div()
            .text_size(theme::BODY)
            .text_color(theme::TEXT_HINT)
            .child("Unranked");
    };
    let colors = theme::rank_colors(&rank.tier);
    let mut tier = rank.tier.to_lowercase();
    if let Some(first) = tier.get_mut(0..1) {
        first.make_ascii_uppercase();
    }
    let text = if rank.division.is_empty() {
        format!("{tier} {} LP", rank.league_points)
    } else {
        format!("{tier} {} {} LP", rank.division, rank.league_points)
    };
    div()
        .text_size(theme::BODY)
        .font_weight(theme::SEMIBOLD)
        .text_color(colors.text)
        .child(text)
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
/// is unknown or the file cannot be decoded.
fn image_or_placeholder(
    path: Option<PathBuf>,
    label: &str,
    size: Pixels,
    radius: Pixels,
) -> AnyElement {
    let label = initials(label);
    match path {
        Some(path) => img(path)
            .size(size)
            .flex_none()
            .rounded(radius)
            .with_fallback(move || placeholder(label.clone(), size, radius).into_any_element())
            .into_any_element(),
        None => placeholder(label, size, radius).into_any_element(),
    }
}

/// Champion portrait (rounded square). `path` from
/// `AppState::champion_image`, `name` for the placeholder initials.
pub fn champion_icon(path: Option<PathBuf>, name: &str, size: Pixels) -> AnyElement {
    image_or_placeholder(path, name, size, theme::RADIUS_SMALL)
}

/// Round player avatar (profile icon) or circular champion portrait.
pub fn avatar(path: Option<PathBuf>, name: &str, size: Pixels) -> AnyElement {
    image_or_placeholder(path, name, size, size / 2.)
}

/// Item icon. `None` draws an empty slot in the deepest well color.
pub fn item_icon(path: Option<PathBuf>, size: Pixels) -> AnyElement {
    match path {
        Some(path) => img(path)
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
        .bg(theme::SHADE10)
}

/// A row of item icons with 2px gaps.
pub fn item_row(paths: impl IntoIterator<Item = Option<PathBuf>>, size: Pixels) -> Div {
    div()
        .flex()
        .gap(px(2.))
        .children(paths.into_iter().map(|p| item_icon(p, size)))
}

/// Round rune or summoner spell icon.
pub fn rune_icon(path: Option<PathBuf>, size: Pixels) -> AnyElement {
    match path {
        Some(path) => img(path)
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
        .text_size(theme::BODY)
        .font_weight(theme::SEMIBOLD)
        .cursor_pointer()
        .child(label.into());
    match style {
        ButtonStyle::Primary => base
            .bg(theme::PRIMARY)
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

/// An on/off switch. `on_change` receives the new value.
pub fn toggle(
    id: impl Into<ElementId>,
    on: bool,
    on_change: impl Fn(bool, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let (track, knob_left) = if on {
        (theme::PRIMARY, px(18.))
    } else {
        (theme::SHADE4, px(2.))
    };
    div()
        .id(id)
        .relative()
        .flex_none()
        .w(px(36.))
        .h(px(20.))
        .rounded(px(10.))
        .bg(track)
        .cursor_pointer()
        .on_click(move |_, window, cx| on_change(!on, window, cx))
        .child(
            div()
                .absolute()
                .top(px(2.))
                .left(knob_left)
                .size(px(16.))
                .rounded(px(8.))
                .bg(theme::SHADE0),
        )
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

/// The toast stack, pinned to the bottom right of its (relative) parent.
/// Newest toast at the bottom; each has a dismiss button.
pub fn toast_stack(state: &Entity<AppState>, cx: &App) -> Div {
    let toasts = state.read(cx).notifications.clone();
    div()
        .absolute()
        .bottom(theme::SPACE_4)
        .right(theme::SPACE_4)
        .w(px(360.))
        .flex()
        .flex_col()
        .gap(theme::SPACE_2)
        .children(toasts.into_iter().map(|toast| {
            let state = state.clone();
            let id = toast.id;
            div()
                .flex()
                .items_start()
                .gap(theme::SPACE_2)
                .pl(theme::SPACE_3)
                .pr(theme::SPACE_1)
                .py(theme::SPACE_2)
                .bg(theme::SHADE6)
                .border_1()
                .border_color(theme::SHADE4)
                .rounded(theme::RADIUS_SMALL)
                .child(
                    div()
                        .mt(px(9.))
                        .size(px(8.))
                        .flex_none()
                        .rounded(px(4.))
                        .bg(level_color(toast.level)),
                )
                .child(
                    div()
                        .flex_1()
                        .pt(px(4.))
                        .text_size(theme::META)
                        .text_color(theme::TEXT)
                        .child(toast.message),
                )
                .child(
                    icon_button(("toast-dismiss", id), icons::CLOSE, px(24.)).on_click(
                        move |_, _, cx| state.update(cx, |state, cx| state.dismiss_toast(id, cx)),
                    ),
                )
        }))
}
