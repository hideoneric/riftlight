//! Support page: Riftlight's mark, "Support" and a one-line promise, then
//! two 312x237 cards: report a bug (opens the feedback dialog) and the
//! project page (opens it in the browser).

use gpui::{
    Context, Entity, IntoElement, Render, Subscription, Window, div, linear_color_stop,
    linear_gradient, prelude::*, px,
};

use crate::assets::icons;
use crate::components::icon;
use crate::state::AppState;
use crate::theme;
use crate::views::Modal;
use crate::views::feedback::PROJECT_URL;

/// The Support page.
pub struct SupportPage {
    state: Entity<AppState>,
    _observe: Subscription,
}

impl SupportPage {
    /// Creates the page. Called once by `Pages::new`.
    pub fn new(state: Entity<AppState>, cx: &mut Context<Self>) -> Self {
        let _observe = cx.observe(&state, |_, _, cx| cx.notify());
        SupportPage { state, _observe }
    }
}

impl Render for SupportPage {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let state = self.state.clone();
        let bug = card(
            "support-bug",
            icons::BUG,
            "Report a Bug",
            "Open an issue on GitHub",
        )
        .on_click(move |_, _, cx| state.update(cx, |s, cx| s.set_modal(Some(Modal::Feedback), cx)));
        let project = card(
            "support-project",
            icons::CODE,
            "Project Page",
            "Source code, help and updates",
        )
        .on_click(|_, _, cx| cx.open_url(PROJECT_URL));

        let mark = div()
            .size(px(190.))
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .bg(linear_gradient(
                180.,
                linear_color_stop(theme::alpha(theme::ACCENT, 0.16), 0.),
                linear_color_stop(theme::alpha(theme::SHADE9, 0.), 1.),
            ))
            .child(
                div()
                    .size(px(128.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(36.))
                    .bg(linear_gradient(
                        180.,
                        linear_color_stop(theme::SHADE5, 0.),
                        linear_color_stop(theme::SHADE7, 1.),
                    ))
                    .border_2()
                    .border_color(theme::alpha(theme::SHADE0, 0.18))
                    .child(gpui::img(icons::LOGO).size(px(76.))),
            );

        div()
            .flex()
            .flex_col()
            .items_center()
            .pt(px(104.))
            .pb(px(48.))
            .child(mark)
            .child(
                div()
                    .mt(px(7.))
                    .text_size(px(48.))
                    .line_height(px(58.))
                    .font_weight(theme::REGULAR)
                    .child("Support"),
            )
            .child(
                div()
                    .text_size(px(24.))
                    .font_weight(theme::SEMIBOLD)
                    .child("Need help with Riftlight? Start here."),
            )
            .child(
                div()
                    .mt(px(95.))
                    .flex()
                    .gap(px(16.))
                    .child(bug)
                    .child(project),
            )
    }
}

/// A 312x237 card: an 80px icon tile, a title and a subtitle.
fn card(
    id: &'static str,
    glyph: &'static str,
    title: &'static str,
    subtitle: &'static str,
) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .w(px(312.))
        .h(px(237.))
        .flex()
        .flex_col()
        .items_center()
        .pt(px(41.))
        .gap(px(4.))
        .rounded(px(12.))
        .bg(theme::MENU_SURFACE)
        .cursor_pointer()
        .hover(|s| s.bg(theme::SHADE6))
        .child(
            div()
                .size(px(80.))
                .mb(px(7.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(8.))
                .bg(theme::SHADE6)
                .child(icon(glyph, px(34.), theme::SHADE0)),
        )
        .child(
            div()
                .text_size(px(24.))
                .font_weight(theme::SEMIBOLD)
                .child(title),
        )
        .child(
            div()
                .text_size(theme::HEADING)
                .font_weight(theme::MEDIUM)
                .text_color(theme::SHADE2)
                .child(subtitle),
        )
}
