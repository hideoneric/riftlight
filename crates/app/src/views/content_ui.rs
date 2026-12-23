//! Pieces shared by the content pages (League Classic, augments,
//! articles): the page header with an emblem, styled markup text, and the
//! loading and error states of a [`Slot`].

use std::ops::Range;
use std::path::PathBuf;

use gpui::{
    AnyElement, App, AvailableSpace, Bounds, Entity, FontStyle, HighlightStyle, InteractiveText,
    IntoElement, ParentElement, Pixels, Point, SharedString, Styled, StyledText, TextAlign,
    TextLayout, TransformationMatrix, UnderlineStyle, canvas, div, point, prelude::FluentBuilder,
    px, size,
};
use rl_engine::content::markup::StatIcon;
use rl_engine::content::{ContentRequest, Line, Span, Tone, markup};

use crate::assets::icons;
use crate::components::{error_state, icon, skeleton};
use crate::content::Slot;
use crate::sized_image::{SizedImg, sized_img};
use crate::state::AppState;
use crate::theme;

/// The content page header: a 48px emblem, a 22px bold title and a 13px
/// description, with an optional "updated" line. The block is at least
/// 64px high and centers its lines on the emblem.
pub fn header(
    emblem: &'static str,
    title: impl Into<SharedString>,
    description: impl Into<SharedString>,
    updated: Option<String>,
) -> gpui::Div {
    div()
        .flex()
        .items_center()
        .gap(px(23.))
        .min_h(px(64.))
        .child(
            div()
                .size(px(48.))
                .ml(px(8.))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .rounded(theme::RADIUS_SMALL)
                .border_1()
                .border_color(theme::CLASSIC_GOLD)
                .bg(theme::SHADE8)
                .child(icon(emblem, px(28.), theme::ACCENT)),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .gap(px(3.))
                .child(
                    div()
                        .text_size(px(22.))
                        .line_height(px(28.))
                        .font_weight(theme::BOLD)
                        .text_color(theme::TEXT)
                        .child(title.into()),
                )
                .child(
                    div()
                        .text_size(theme::BODY)
                        .font_weight(theme::MEDIUM)
                        .line_height(px(20.))
                        .text_color(theme::TEXT_LABEL)
                        .child(description.into()),
                )
                .when_some(updated, |d, u| {
                    d.child(
                        div()
                            .text_size(theme::BODY)
                            .line_height(px(20.))
                            .font_weight(theme::SEMIBOLD)
                            .text_color(theme::TEXT_SECONDARY)
                            .child(u),
                    )
                }),
        )
}

/// Theme color of a markup tone.
pub fn tone_color(tone: Tone) -> gpui::Rgba {
    match tone {
        Tone::Plain => theme::TEXT_SECONDARY,
        Tone::AbilityPower => theme::MARKUP_AP,
        Tone::MagicDamage => theme::MARKUP_MAGIC_DAMAGE,
        Tone::AttackDamage => theme::MARKUP_AD,
        Tone::TrueDamage => theme::TEXT,
        Tone::Health => theme::MARKUP_HEALTH,
        Tone::Healing => theme::MARKUP_HEALING,
        Tone::Lifesteal => theme::MARKUP_LIFESTEAL,
        Tone::Shield => theme::MARKUP_SHIELD,
        Tone::Armor => theme::MARKUP_ARMOR,
        Tone::AttackSpeed => theme::MARKUP_ATTACK_SPEED,
        Tone::MagicResist => theme::MARKUP_MR,
        Tone::Speed => theme::MARKUP_SPEED,
        Tone::Haste => theme::MARKUP_HASTE,
        Tone::Crit => theme::MARKUP_CRIT,
        Tone::Gold => theme::TIER_1,
        Tone::Keyword | Tone::Danger => theme::MARKUP_KEYWORD,
        Tone::Status => theme::MARKUP_STATUS,
        Tone::Stats => theme::MARKUP_STATS,
        Tone::Quest | Tone::Reward => theme::MARKUP_QUEST,
        Tone::Rules => theme::TEXT_HINT,
    }
}

/// SVG and color of a glyph inside game text.
fn stat_glyph(icon: StatIcon) -> (&'static str, gpui::Rgba) {
    match icon {
        StatIcon::Health => (icons::HEART, theme::STAT_HEALTH),
        StatIcon::AttackDamage => (icons::CS_SWORD, theme::MARKUP_AD),
        StatIcon::AbilityPower => (icons::STAT_AP, theme::MARKUP_AP),
        StatIcon::Armor => (icons::SHIELD, theme::MARKUP_ARMOR),
        StatIcon::MagicResist => (icons::MAGIC_RESIST, theme::STAT_MR),
        StatIcon::Gold => (icons::COINS, theme::MARKUP_QUEST),
        StatIcon::OnHit => (icons::STAT_ON_HIT, theme::MARKUP_AD),
    }
}

/// Holds the place of a glyph in a line of text: a space as wide as the
/// text is high.
const GLYPH_SPACE: char = '\u{2003}';
/// Size of the glyphs in game text.
const GLYPH_SIZE: Pixels = px(13.);

/// One line of spans as styled text. `base` is the color of plain spans.
pub fn styled_line(line: &Line, base: gpui::Rgba) -> StyledText {
    let (text, highlights) = line_highlights(line, base);
    StyledText::new(text).with_highlights(highlights)
}

fn line_highlights(line: &Line, base: gpui::Rgba) -> (String, Vec<(Range<usize>, HighlightStyle)>) {
    let mut text = String::new();
    let mut highlights = Vec::new();
    for span in line {
        let start = text.len();
        if span.icon.is_some() {
            text.push(GLYPH_SPACE);
        }
        text.push_str(&span.text);
        let color = if span.tone == Tone::Plain && span.link.is_none() {
            // Bold plain text stands out in white, as in the game's tooltips.
            if span.bold { theme::TEXT } else { base }
        } else if span.link.is_some() {
            theme::PRIMARY
        } else {
            tone_color(span.tone)
        };
        highlights.push((
            start..text.len(),
            HighlightStyle {
                color: Some(color.into()),
                font_weight: (span.bold || span.link.is_some()).then_some(theme::SEMIBOLD),
                font_style: span.italic.then_some(FontStyle::Italic),
                underline: span.link.as_ref().map(|_| UnderlineStyle {
                    thickness: px(1.),
                    color: Some(theme::PRIMARY.into()),
                    wavy: false,
                }),
                ..HighlightStyle::default()
            },
        ));
    }
    (text, highlights)
}

/// Size of the portrait in front of a champion's name in article text.
const MENTION_SIZE: Pixels = px(22.);
/// Space between the portrait and the name.
const MENTION_GAP: Pixels = px(6.);
/// Keeps the room for the portrait: invisible text as wide as portrait and
/// gap (28px in the 18px semibold of article text). They are letters because
/// gpui may break a line next to most other characters.
const MENTION_ROOM: &str = "M0";

/// The champion a span is about: a bold or linked span that is exactly the
/// name of one of `champions`.
fn mentioned<'a>(span: &Span, mut champions: impl Iterator<Item = (i64, &'a str)>) -> Option<i64> {
    if !span.bold && span.link.is_none() {
        return None;
    }
    let text = span.text.trim_end();
    champions.find(|&(_, name)| name == text).map(|(id, _)| id)
}

/// A line of article text: links open in the browser, and champion names
/// (see [`mentioned`]) start with the champion's portrait.
pub fn linked_line(
    id: impl Into<gpui::ElementId>,
    line: &Line,
    base: gpui::Rgba,
    state: &AppState,
) -> AnyElement {
    // The champions to draw, by the index of the span that keeps their room.
    let mut mentions = Vec::new();
    let mut spans = Line::new();
    for span in line {
        let champion = state.static_data.as_deref().and_then(|data| {
            let names = data.champions.iter().map(|(&id, c)| (id, c.name.as_str()));
            mentioned(span, names)
        });
        if let Some(champion) = champion {
            mentions.push((spans.len(), champion));
            spans.push(Span {
                text: MENTION_ROOM.to_owned(),
                bold: true,
                ..Span::default()
            });
        }
        spans.push(span.clone());
    }
    let line = &spans;
    let (text, mut highlights) = line_highlights(line, base);
    for &(index, _) in &mentions {
        highlights[index].1.fade_out = Some(1.);
    }
    // Each portrait goes in front of the span after its room.
    let portraits: Vec<(usize, AnyElement)> = mentions
        .into_iter()
        .map(|(index, champion)| {
            let portrait = match state.champion_image(champion) {
                Some(path) => sized_img(path)
                    .crop_edges()
                    .size(MENTION_SIZE)
                    .rounded(px(3.))
                    .into_any_element(),
                None => div().size(MENTION_SIZE).into_any_element(),
            };
            (highlights[index + 1].0.start, portrait)
        })
        .collect();
    let mut ranges = Vec::new();
    let mut links = Vec::new();
    let mut offset = 0;
    for span in line {
        let end = offset + span.text.len();
        if let Some(url) = &span.link
            && url.starts_with("https://")
        {
            ranges.push(offset..end);
            links.push(url.clone());
        }
        offset = end;
    }
    let styled = StyledText::new(text).with_highlights(highlights);
    let layout = styled.layout().clone();
    let text = if ranges.is_empty() {
        styled.into_any_element()
    } else {
        InteractiveText::new(id, styled)
            .on_click(ranges, move |i, _, cx: &mut App| {
                if let Some(url) = links.get(i) {
                    cx.open_url(url);
                }
            })
            .into_any_element()
    };
    if portraits.is_empty() {
        return text;
    }
    // The text knows where the names ended up once it is laid out, so the
    // portraits are placed in the canvas after it.
    let placed = canvas(
        move |_, window, cx| {
            let middle = (layout.line_height() - MENTION_SIZE) / 2.;
            portraits
                .into_iter()
                .filter_map(|(name, mut portrait)| {
                    let at = layout.position_for_index(name)?;
                    let origin = at + point(-MENTION_GAP - MENTION_SIZE, middle);
                    portrait.prepaint_as_root(origin, AvailableSpace::min_size(), window, cx);
                    Some(portrait)
                })
                .collect::<Vec<_>>()
        },
        |_, portraits, window, cx| {
            for mut portrait in portraits {
                portrait.paint(window, cx);
            }
        },
    );
    div()
        .relative()
        .child(text)
        .child(placed.absolute().inset_0())
        .into_any_element()
}

/// The glyphs of a line and the byte each one's place starts at in the
/// text of [`line_highlights`].
fn line_glyphs(line: &Line) -> Vec<(usize, StatIcon)> {
    let mut offset = 0;
    let mut glyphs = Vec::new();
    for span in line {
        if let Some(icon) = span.icon {
            glyphs.push((offset, icon));
            offset += GLYPH_SPACE.len_utf8();
        }
        offset += span.text.len();
    }
    glyphs
}

/// One line of game text. Its glyphs are painted over the places the text
/// keeps free, so the text wraps as usual. gpui cannot put an image inside
/// text.
fn game_line(line: &Line, base: gpui::Rgba) -> gpui::Div {
    let text = styled_line(line, base);
    let glyphs = line_glyphs(line);
    if glyphs.is_empty() {
        return div().child(text);
    }
    let layout = text.layout().clone();
    div().relative().child(text).child(
        canvas(
            |_, _, _| (),
            move |_, (), window, cx| {
                let align = window.text_style().text_align;
                for (index, glyph) in &glyphs {
                    let Some(origin) = glyph_origin(&layout, *index, align) else {
                        continue;
                    };
                    let (path, color) = stat_glyph(*glyph);
                    let bounds = Bounds::new(origin, size(GLYPH_SIZE, GLYPH_SIZE));
                    if let Err(e) = window.paint_svg(
                        bounds,
                        path.into(),
                        TransformationMatrix::unit(),
                        color.into(),
                        cx,
                    ) {
                        tracing::debug!("could not draw {path}: {e}");
                    }
                }
            },
        )
        .absolute()
        .size_full(),
    )
}

/// Where the glyph whose place starts at byte `index` goes: on its row,
/// centered in its place. The text layout knows positions of left aligned
/// text only.
fn glyph_origin(layout: &TextLayout, index: usize, align: TextAlign) -> Option<Point<Pixels>> {
    let line = layout.line_layout_for_index(index)?;
    let text = &line.unwrapped_layout;
    // Byte index of the first character of every row after the first.
    let breaks: Vec<usize> = line
        .wrap_boundaries
        .iter()
        .filter_map(|b| Some(text.runs.get(b.run_ix)?.glyphs.get(b.glyph_ix)?.index))
        .collect();
    let row = breaks.iter().filter(|&&b| b <= index).count();
    let row_start = match row {
        0 => px(0.),
        n => text.x_for_index(breaks[n - 1]),
    };
    // The spaces at a wrap point do not count, as in gpui's own alignment.
    let row_end = breaks.get(row).map_or(text.width, |&end| {
        let chars = layout.text();
        let row = chars.get(..end).map(|t| t.trim_end_matches(' ').len());
        text.x_for_index(row.unwrap_or(end))
    });
    let bounds = layout.bounds();
    let free = bounds.size.width - (row_end - row_start);
    let shift = match align {
        TextAlign::Left => px(0.),
        TextAlign::Center => free / 2.,
        TextAlign::Right => free,
    };
    let left = text.x_for_index(index);
    let place = text.x_for_index(index + GLYPH_SPACE.len_utf8()) - left;
    let line_height = layout.line_height();
    Some(point(
        bounds.left() + shift + left - row_start + (place - GLYPH_SIZE) / 2.,
        bounds.top() + line_height * row as f32 + (line_height - GLYPH_SIZE) / 2.,
    ))
}

/// Game markup (augment and item descriptions) as centered or left
/// aligned lines.
pub fn markup_text(input: &str, base: gpui::Rgba) -> gpui::Div {
    div()
        .flex()
        .flex_col()
        .children(markup::parse_markup(input).into_iter().map(move |line| {
            if line.is_empty() {
                div().h(px(8.)).into_any_element()
            } else {
                game_line(&line, base).into_any_element()
            }
        }))
}

/// The hover card of the League Classic pages, in the gold frame of the
/// old client: icon, title, a colored subtitle (cost, rank), a body of game
/// markup and an optional row of labeled icons ("Builds from").
pub struct RichTooltip {
    /// 46px icon.
    pub icon: Option<PathBuf>,
    /// Title.
    pub title: SharedString,
    /// Second line and its color.
    pub subtitle: Option<(SharedString, gpui::Rgba)>,
    /// Game markup.
    pub body: String,
    /// Heading of the footer row.
    pub footer_label: SharedString,
    /// Footer entries: icon and name.
    pub footer: Vec<(Option<PathBuf>, SharedString)>,
}

impl RichTooltip {
    /// The card as an element, for pinned (demo) display.
    pub fn card(&self) -> gpui::Div {
        div()
            .w(px(350.))
            .flex()
            .flex_col()
            .p(px(16.))
            .gap(px(11.))
            .bg(theme::SHADE10)
            .border_1()
            .border_color(theme::CLASSIC_GOLD)
            .font_family(theme::FONT_FAMILY)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .child(gold_frame(self.icon.clone().map(sized_img), px(46.)))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .text_size(theme::HEADING)
                                    .line_height(px(20.))
                                    .font_weight(theme::SEMIBOLD)
                                    .text_color(theme::TEXT)
                                    .child(self.title.clone()),
                            )
                            .when_some(self.subtitle.clone(), |d, (t, c)| {
                                d.child(
                                    div()
                                        .text_size(theme::SECTION)
                                        .line_height(px(19.))
                                        .text_color(c)
                                        .child(t),
                                )
                            }),
                    ),
            )
            .when(!self.body.is_empty(), |d| {
                d.child(div().h(px(1.)).bg(theme::SHADE5)).child(
                    markup_text(&self.body, theme::TEXT)
                        .text_size(theme::BODY)
                        .font_weight(theme::MEDIUM)
                        .line_height(px(16.)),
                )
            })
            .when(!self.footer.is_empty(), |d| {
                d.child(div().h(px(1.)).bg(theme::SHADE5))
                    .child(
                        div()
                            .text_size(theme::BODY)
                            .line_height(px(16.))
                            .font_weight(theme::MEDIUM)
                            .text_color(theme::TEXT)
                            .child(self.footer_label.clone()),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap(px(7.))
                            .children(self.footer.iter().map(|(path, name)| {
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(6.))
                                    .child(gold_frame(path.clone().map(sized_img), px(22.)))
                                    .child(
                                        div()
                                            .text_size(theme::META)
                                            .font_weight(theme::MEDIUM)
                                            .text_color(theme::TEXT)
                                            .child(name.clone()),
                                    )
                            })),
                    )
            })
    }
}

/// An image in the League Classic gold frame: 1px gold around a dark gap,
/// 2px wide or none around small icons.
pub fn gold_frame(image: Option<SizedImg>, size: Pixels) -> gpui::Div {
    let gap = if size > px(30.) { px(2.) } else { px(0.) };
    let inner = size - px(2.) - gap * 2.;
    div()
        .size(size)
        .flex_none()
        .p(gap)
        .border_1()
        .border_color(theme::CLASSIC_GOLD)
        .bg(theme::SHADE10)
        .child(match image {
            Some(image) => image.size(inner).into_any_element(),
            None => div().size(inner).bg(theme::SHADE8).into_any_element(),
        })
}

impl gpui::Render for RichTooltip {
    fn render(&mut self, _: &mut gpui::Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
        self.card()
    }
}

/// What a page shows for a slot that is not ready: skeletons while
/// loading, or an error with Retry. Returns `None` when the slot is ready.
pub fn slot_state<T>(
    slot: &Slot<T>,
    state: &Entity<AppState>,
    request: ContentRequest,
    loading: impl FnOnce() -> AnyElement,
) -> Option<AnyElement> {
    match slot {
        Slot::Ready(_) => None,
        Slot::Loading => Some(loading()),
        Slot::Failed(message) => {
            let state = state.clone();
            Some(
                error_state("content-retry", message.clone(), move |_, _, cx| {
                    let request = request.clone();
                    state.update(cx, |s, cx| {
                        let commands = s.commands.clone();
                        s.content.retry(&commands, request);
                        cx.notify();
                    });
                })
                .into_any_element(),
            )
        }
    }
}

/// A wrapping grid of `count` skeleton tiles.
pub fn skeleton_grid(count: usize, width: Pixels, height: Pixels, gap: Pixels) -> AnyElement {
    div()
        .flex()
        .flex_wrap()
        .gap(gap)
        .children((0..count).map(|_| skeleton(width, height)))
        .into_any_element()
}

/// "Data updated 3 hours ago" style age of a Unix time.
pub fn age(unix: i64) -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let secs = (now - unix).max(0);
    let (n, unit) = if secs < 3600 {
        ((secs / 60).max(1), "minute")
    } else if secs < 86_400 {
        (secs / 3600, "hour")
    } else {
        (secs / 86_400, "day")
    };
    format!("{n} {unit}{} ago", if n == 1 { "" } else { "s" })
}

/// `MM/DD/YYYY` of a Unix time (UTC).
pub fn date(unix: i64) -> String {
    let days = unix.div_euclid(86_400);
    // Civil from days, Howard Hinnant's algorithm.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{m}/{d}/{y}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glyphs_know_their_place() {
        let lines = markup::parse_markup("Gain <shield>3% %i:scaleHealth%) Shield</shield>");
        let (text, _) = line_highlights(&lines[0], theme::TEXT);
        assert_eq!(text, "Gain 3% \u{2003}) Shield");
        assert_eq!(line_glyphs(&lines[0]), vec![(8, StatIcon::Health)]);
        assert!(text[8..].starts_with(GLYPH_SPACE));
    }

    #[test]
    fn champion_mentions() {
        let names = || [(53, "Blitzcrank"), (64, "Lee Sin")].into_iter();
        let bold = |text: &str| Span {
            text: text.to_owned(),
            bold: true,
            ..Span::default()
        };
        assert_eq!(mentioned(&bold("Blitzcrank"), names()), Some(53));
        assert_eq!(mentioned(&bold("Lee Sin "), names()), Some(64));
        assert_eq!(mentioned(&bold("Blitzcrank buffs"), names()), None);
        let plain = Span {
            bold: false,
            ..bold("Blitzcrank")
        };
        assert_eq!(mentioned(&plain, names()), None);
        let link = Span {
            link: Some("https://example.test/blitzcrank".to_owned()),
            ..plain
        };
        assert_eq!(mentioned(&link, names()), Some(53));
    }

    #[test]
    fn dates() {
        assert_eq!(date(0), "1/1/1970");
        assert_eq!(date(1_763_251_200), "11/16/2025");
    }
}
