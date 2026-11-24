//! The feedback dialog: a kind (bug, idea, other), a title and details.
//! "Open in Browser" opens a new issue on the project's GitHub page with
//! the text filled in; Riftlight itself sends nothing over the network.

use gpui::{
    Context, Entity, IntoElement, Render, SharedString, Subscription, Window, div, prelude::*, px,
};

use crate::components::{ButtonStyle, TextInput, TextInputEvent, button, toggle};
use crate::state::AppState;
use crate::theme;
use crate::views::Page;
use crate::views::dialogs::dialog_header;

/// The project's page.
pub const PROJECT_URL: &str = "https://github.com/hideoneric/blitzgg-rust";

/// What the feedback is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Bug,
    Idea,
    Other,
}

impl Kind {
    const ALL: [Kind; 3] = [Kind::Bug, Kind::Idea, Kind::Other];

    fn label(self) -> &'static str {
        match self {
            Kind::Bug => "Bug Report",
            Kind::Idea => "Feature Idea",
            Kind::Other => "Other",
        }
    }

    /// GitHub label added to the issue.
    fn issue_label(self) -> Option<&'static str> {
        match self {
            Kind::Bug => Some("bug"),
            Kind::Idea => Some("enhancement"),
            Kind::Other => None,
        }
    }

    fn details_hint(self) -> &'static str {
        match self {
            Kind::Bug => "What happened, and what did you expect?",
            Kind::Idea => "What should Riftlight do?",
            Kind::Other => "Your message",
        }
    }
}

/// The feedback dialog's content.
pub struct FeedbackDialog {
    state: Entity<AppState>,
    kind: Kind,
    title: Entity<TextInput>,
    details: Entity<TextInput>,
    include_system: bool,
    _subscriptions: Vec<Subscription>,
}

impl FeedbackDialog {
    /// Creates the dialog content. Called once by `Pages::new`.
    pub fn new(state: Entity<AppState>, cx: &mut Context<Self>) -> Self {
        let title = cx.new(|cx| TextInput::new("A short summary", cx));
        let details = cx.new(|cx| TextInput::new(Kind::Bug.details_hint(), cx));
        let _subscriptions = vec![
            cx.subscribe(&title, |_, _, _: &TextInputEvent, cx| cx.notify()),
            cx.subscribe(&details, |this, _, event: &TextInputEvent, cx| {
                if *event == TextInputEvent::Submitted {
                    this.submit(cx);
                }
                cx.notify();
            }),
        ];
        FeedbackDialog {
            state,
            kind: Kind::Bug,
            title,
            details,
            include_system: true,
            _subscriptions,
        }
    }

    /// Opens the prefilled issue in the browser, clears the form and closes
    /// the dialog. Does nothing while the title is empty.
    fn submit(&mut self, cx: &mut Context<Self>) {
        let title = self.title.read(cx).text().trim().to_owned();
        if title.is_empty() {
            return;
        }
        let details = self.details.read(cx).text().trim().to_owned();
        let url = issue_url(self.kind, &title, &details, self.include_system);
        cx.open_url(&url);
        self.title.update(cx, |i, cx| i.clear(cx));
        self.details.update(cx, |i, cx| i.clear(cx));
        self.state.update(cx, |s, cx| s.set_modal(None, cx));
    }
}

impl Render for FeedbackDialog {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let can_send = !self.title.read(cx).text().trim().is_empty();
        let kinds = div()
            .flex()
            .items_center()
            .gap(px(2.))
            .p(px(3.))
            .rounded(theme::RADIUS_SMALL)
            .bg(theme::SHADE6)
            .children(Kind::ALL.into_iter().enumerate().map(|(i, kind)| {
                let selected = kind == self.kind;
                div()
                    .id(("feedback-kind", i))
                    .h(px(30.))
                    .px(px(12.))
                    .flex()
                    .items_center()
                    .rounded(px(4.))
                    .text_size(theme::TAB)
                    .font_weight(theme::SEMIBOLD)
                    .cursor_pointer()
                    .map(|d| {
                        if selected {
                            d.bg(theme::SHADE0).text_color(theme::SHADE8)
                        } else {
                            d.text_color(theme::SHADE2)
                                .hover(|s| s.text_color(theme::TEXT))
                        }
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.kind = kind;
                        this.details.update(cx, |input, cx| {
                            input.set_placeholder(kind.details_hint(), cx)
                        });
                        cx.notify();
                    }))
                    .child(kind.label())
            }));

        let field = |label: &'static str, input: &Entity<TextInput>| {
            div()
                .flex()
                .flex_col()
                .gap(px(8.))
                .child(
                    div()
                        .text_size(theme::TAB)
                        .font_weight(theme::SEMIBOLD)
                        .child(label),
                )
                .child(input.clone())
        };

        let system = div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(16.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .text_size(theme::TAB)
                            .font_weight(theme::SEMIBOLD)
                            .child("Include app version and system"),
                    )
                    .child(
                        div()
                            .text_size(theme::BODY)
                            .text_color(theme::SHADE2)
                            .child(SharedString::from(system_line())),
                    ),
            )
            .child({
                let this = cx.entity();
                toggle("feedback-system", self.include_system, move |on, _, cx| {
                    this.update(cx, |this, cx| {
                        this.include_system = on;
                        cx.notify();
                    })
                })
            });

        let state = self.state.clone();
        let support = div()
            .id("feedback-support")
            .text_size(theme::BODY)
            .text_color(theme::BLUE)
            .cursor_pointer()
            .hover(|s| s.underline())
            .on_click(move |_, _, cx| {
                state.update(cx, |s, cx| {
                    s.set_modal(None, cx);
                    s.navigate(Page::Support, cx);
                })
            })
            .child("Open Support");
        let state = self.state.clone();
        let actions = div()
            .flex()
            .items_center()
            .justify_between()
            .child(support)
            .child(
                div()
                    .flex()
                    .gap(px(8.))
                    .child(
                        button("feedback-cancel", "Cancel", ButtonStyle::Secondary).on_click(
                            move |_, _, cx| state.update(cx, |s, cx| s.set_modal(None, cx)),
                        ),
                    )
                    .child(
                        button("feedback-send", "Open in Browser", ButtonStyle::Primary)
                            .when(!can_send, |b| b.opacity(0.5).cursor_default())
                            .on_click(cx.listener(|this, _, _, cx| this.submit(cx))),
                    ),
            );

        div()
            .id("feedback-dialog")
            .w(px(640.))
            .flex()
            .flex_col()
            .rounded(px(12.))
            .bg(theme::SHADE8)
            .border_1()
            .border_color(theme::SHADE6)
            .child(dialog_header("Send Feedback", &self.state))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(20.))
                    .px(px(20.))
                    .pb(px(20.))
                    .child(
                        div()
                            .text_size(theme::BODY)
                            .line_height(px(19.))
                            .text_color(theme::SHADE1)
                            .child(
                                "Found a bug or have an idea? Riftlight opens a new issue on the \
                                 project's GitHub page in your browser with this text filled in. \
                                 You review it and submit it there; Riftlight sends nothing \
                                 itself.",
                            ),
                    )
                    .child(kinds)
                    .child(field("Title", &self.title))
                    .child(field("Details", &self.details))
                    .child(system)
                    .child(div().h(px(1.)).bg(theme::SHADE6))
                    .child(actions),
            )
    }
}

/// "Riftlight 0.1.0, linux x86_64".
fn system_line() -> String {
    format!(
        "Riftlight {}, {} {}",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::OS,
        std::env::consts::ARCH
    )
}

/// The new-issue URL with title, body and label filled in.
fn issue_url(kind: Kind, title: &str, details: &str, include_system: bool) -> String {
    let mut body = String::new();
    if !details.is_empty() {
        body.push_str(details);
        body.push_str("\n\n");
    }
    if include_system {
        body.push_str(&format!("---\n{}\n", system_line()));
    }
    let mut url = format!(
        "{PROJECT_URL}/issues/new?title={}&body={}",
        percent_encode(title),
        percent_encode(&body)
    );
    if let Some(label) = kind.issue_label() {
        url.push_str("&labels=");
        url.push_str(label);
    }
    url
}

/// Percent-encodes everything except unreserved URL characters.
fn percent_encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len() * 3);
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char)
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_is_percent_encoded() {
        assert_eq!(percent_encode("a b&c=d#é"), "a%20b%26c%3Dd%23%C3%A9");
        assert_eq!(percent_encode("Safe-_.~09"), "Safe-_.~09");
    }

    #[test]
    fn issue_url_has_title_body_and_label() {
        let url = issue_url(Kind::Bug, "Crash on start", "It closes.", false);
        assert_eq!(
            url,
            format!(
                "{PROJECT_URL}/issues/new?title=Crash%20on%20start&body=It%20closes.%0A%0A&labels=bug"
            )
        );
        let url = issue_url(Kind::Other, "Hi", "", true);
        assert!(url.contains("body=---%0ARiftlight%20"), "{url}");
        assert!(!url.contains("labels="));
    }
}
