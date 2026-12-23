//! Article pages: the list (`Page::Articles`) with All, News and Guides
//! filters, and one article (`Page::Article(index)`, an index into the
//! list, newest first) with title, date, hero image, table of contents and
//! body.
//!
//! The real engine reads Riot's League news; the demo shows invented
//! articles. Every article names its source and links to the original.

use std::collections::HashMap;

use gpui::{
    AnyElement, App, Context, Entity, FontWeight, InteractiveElement, IntoElement, LineFragment,
    ObjectFit, ParentElement, Pixels, Render, SharedString, StatefulInteractiveElement, Styled,
    Subscription, Window, div, font, prelude::FluentBuilder, px,
};
use rl_engine::content::{
    Article, ArticleKind, ArticleSummary, Block, ContentRequest, EmbeddedBuild, markup,
};
use rl_engine::stats::RunePage;

use crate::assets::icons;
use crate::components::{empty_state, icon, item_icon, skeleton};
use crate::content::Slot;
use crate::sized_image::sized_img;
use crate::state::AppState;
use crate::theme;
use crate::views::build_widget::{build_order, rune_page_scaled};
use crate::views::content_ui::{age, date, header, linked_line, skeleton_grid, slot_state};
use crate::views::live_game::splash_art;
use crate::views::{ArticleFilter, ChampionTab, GameMode, Page};

const CARD_GAP: f32 = 16.;
/// The card grid is inset this far on both sides of the page column.
const GRID_INSET: f32 = 10.;
const CARD_WIDTH: f32 = (1056. - 2. * GRID_INSET - 2. * CARD_GAP) / 3.;
/// Height of a card's image.
const CARD_IMAGE_HEIGHT: f32 = 167.;
/// Card text is inset this far from the image edge.
const CARD_TEXT_INSET: f32 = 11.;
const BODY_WIDTH: f32 = 720.;
/// Left edge of the article body in the page column.
const BODY_LEFT: f32 = 280.;
const TOC_WIDTH: f32 = 170.;
/// Build blocks and videos reach this far left of the body text.
const WIDE_OUTSET: f32 = 30.;
const WIDE_WIDTH: f32 = 762.;

/// Space above an article block, by the block before it.
fn block_gap(prev: &Block, block: &Block) -> f32 {
    match (prev, block) {
        (_, Block::Heading { .. }) => 32.,
        (Block::Heading { .. }, _) => 8.,
        (Block::ListItem(_), Block::ListItem(_)) => 8.,
        _ => 27.,
    }
}

/// The article list and article pages.
pub struct ArticlesPage {
    state: Entity<AppState>,
    _observe: Subscription,
}

impl ArticlesPage {
    /// Creates the page.
    pub fn new(state: Entity<AppState>, cx: &mut Context<Self>) -> Self {
        let _observe = cx.observe(&state, |_, _, cx| cx.notify());
        Self { state, _observe }
    }
}

impl Render for ArticlesPage {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let route = self
            .state
            .read(cx)
            .route(|p| matches!(p, Page::Article(_) | Page::Articles(_)).then_some(p));
        let body = match route {
            Some(Page::Article(index)) => self.article(index, cx),
            Some(Page::Articles(filter)) => self.list(filter, cx),
            _ => self.list(ArticleFilter::All, cx),
        };
        div()
            .flex()
            .flex_col()
            .gap(px(20.))
            .mt(crate::demo::profile::scroll_margin())
            .pb(px(48.))
            .child(body)
    }
}

fn shows(filter: ArticleFilter, kind: ArticleKind) -> bool {
    match filter {
        ArticleFilter::All => true,
        ArticleFilter::News => kind == ArticleKind::News,
        ArticleFilter::Guides => kind == ArticleKind::Guide,
    }
}

/// The source of a list: one name when every article has the same one.
fn source_name(list: &[ArticleSummary]) -> Option<&str> {
    let first = list.first()?.source.as_str();
    list.iter().all(|a| a.source == first).then_some(first)
}

impl ArticlesPage {
    fn list(&self, filter: ArticleFilter, cx: &mut Context<Self>) -> AnyElement {
        let state = self.state.read(cx);
        let slot = state.content.article_list(&state.commands).clone();
        let source = match &slot {
            Slot::Ready(list) => source_name(list).map(str::to_owned),
            _ => None,
        };
        let from = source
            .as_deref()
            .map(|s| format!(" from {s}"))
            .unwrap_or_default();
        let (title, description) = match filter {
            ArticleFilter::All => (
                "League of Legends Articles",
                format!("Every League of Legends article{from}: news, patch notes, guides and more."),
            ),
            ArticleFilter::News => (
                "League of Legends News",
                format!("The latest League of Legends news{from}: patch notes, dev updates and esports."),
            ),
            ArticleFilter::Guides => (
                "League of Legends Guides",
                "Deep dive into the latest League of Legends champion guides with a full breakdown of the champion's kit, abilities, builds, and more.".to_owned(),
            ),
        };
        let page = div().flex().flex_col().gap(px(30.)).child(header(
            icons::ARTICLE,
            title,
            description,
            None,
        ));
        if let Some(other) = slot_state(&slot, &self.state, ContentRequest::Articles, || {
            div()
                .px(px(GRID_INSET))
                .child(skeleton_grid(6, px(CARD_WIDTH), px(290.), px(CARD_GAP)))
                .into_any_element()
        }) {
            return page.child(other).into_any_element();
        }
        let Slot::Ready(list) = slot else {
            return page.into_any_element();
        };
        let cards: Vec<AnyElement> = list
            .iter()
            .enumerate()
            .filter(|(_, a)| shows(filter, a.kind))
            .map(|(i, a)| self.card(i, a, cx))
            .collect();
        if cards.is_empty() {
            let text = match filter {
                ArticleFilter::Guides => "No guides in the article feed.",
                _ => "No articles yet.",
            };
            return page.child(empty_state(text)).into_any_element();
        }
        page.child(
            div()
                .flex()
                .flex_wrap()
                .px(px(GRID_INSET))
                .gap_x(px(CARD_GAP))
                .gap_y(px(30.))
                .children(cards),
        )
        .into_any_element()
    }

    fn card(&self, index: usize, article: &ArticleSummary, cx: &mut Context<Self>) -> AnyElement {
        let state = self.state.read(cx);
        // A copy at twice the drawn size: sharp on a 2x display, and far
        // smaller than the full splash art once decoded.
        let image = article.image_url.as_deref().and_then(|u| {
            state.content.thumbnail(
                &state.commands,
                u,
                (CARD_WIDTH * 2.).ceil() as u32,
                (CARD_IMAGE_HEIGHT * 2.).ceil() as u32,
            )
        });
        let page_state = self.state.clone();
        div()
            .id(("article-card", index))
            .w(px(CARD_WIDTH))
            .flex()
            .flex_col()
            .gap(px(4.))
            .cursor_pointer()
            .group("article-card")
            .on_click(move |_, _, cx| {
                page_state.update(cx, |s, cx| s.navigate(Page::Article(index), cx))
            })
            .child(
                div()
                    .relative()
                    .w_full()
                    .h(px(CARD_IMAGE_HEIGHT))
                    .mb(px(8.))
                    .rounded(px(8.))
                    .overflow_hidden()
                    .bg(theme::SHADE7)
                    .child(match image {
                        // The parent's radius does not clip the image.
                        Some(p) => sized_img(p)
                            .size_full()
                            .rounded(px(8.))
                            .object_fit(ObjectFit::Cover)
                            .into_any_element(),
                        None => div().into_any_element(),
                    })
                    .child(
                        div()
                            .absolute()
                            .top(px(8.))
                            .left(px(8.))
                            .size(px(24.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(5.))
                            .bg(theme::mix(theme::SHADE10, theme::ACCENT, 0.15))
                            .child(icon(
                                crate::components::league_icon(),
                                px(18.),
                                theme::ACCENT,
                            )),
                    ),
            )
            .child(
                div()
                    .px(px(CARD_TEXT_INSET))
                    .text_size(theme::CAPTION)
                    .font_weight(theme::SEMIBOLD)
                    .text_color(theme::TEXT_HINT)
                    .child(age(article.published).to_uppercase()),
            )
            .child(
                div()
                    .px(px(CARD_TEXT_INSET))
                    .text_size(px(18.))
                    .font_weight(theme::SEMIBOLD)
                    .text_color(theme::TEXT)
                    .line_height(px(23.))
                    .line_clamp(2)
                    .group_hover("article-card", |s| s.text_color(theme::ACCENT))
                    .child(two_lines(&article.title, theme::SEMIBOLD, px(18.), cx)),
            )
            .child(
                div()
                    .px(px(CARD_TEXT_INSET))
                    .text_size(theme::TAB)
                    .text_color(theme::TEXT_LABEL)
                    .line_height(px(19.))
                    .line_clamp(2)
                    .child(two_lines(
                        &article.description,
                        FontWeight::NORMAL,
                        theme::TAB,
                        cx,
                    )),
            )
            .into_any_element()
    }

    // ------------------------------------------------------------ article

    fn article(&self, index: usize, cx: &mut Context<Self>) -> AnyElement {
        let state = self.state.read(cx);
        let list = state.content.article_list(&state.commands).clone();
        if let Some(other) = slot_state(&list, &self.state, ContentRequest::Articles, || {
            article_skeleton()
        }) {
            return other;
        }
        let Slot::Ready(list) = list else {
            return div().into_any_element();
        };
        let Some(summary) = list.get(index) else {
            return empty_state("This article is no longer in the feed.").into_any_element();
        };
        let slot = state.content.article(&state.commands, &summary.url);
        if let Some(other) = slot_state(
            &slot,
            &self.state,
            ContentRequest::Article {
                url: summary.url.clone(),
            },
            article_skeleton,
        ) {
            return other;
        }
        let Slot::Ready(article) = slot else {
            return div().into_any_element();
        };
        self.article_body(&article, cx)
    }

    fn article_body(&self, article: &Article, cx: &mut Context<Self>) -> AnyElement {
        let summary = &article.summary;
        let state = self.state.read(cx);
        let banner = article
            .banner_url
            .as_deref()
            .and_then(|u| state.content.image(&state.commands, u));
        let page_state = self.state.clone();
        let separator = || div().text_color(theme::TEXT_HINT).child("/");
        let breadcrumb = div()
            .flex()
            .justify_center()
            .gap(px(8.))
            .text_size(theme::TAB)
            .line_height(px(20.))
            .text_color(theme::TEXT_LABEL)
            .child("Riftlight")
            .child(separator())
            .child(
                div()
                    .id("article-breadcrumb")
                    .cursor_pointer()
                    .hover(|s| s.text_color(theme::TEXT))
                    .on_click(move |_, _, cx| {
                        page_state.update(cx, |s, cx| {
                            s.navigate(Page::Articles(ArticleFilter::All), cx)
                        })
                    })
                    .child("Articles"),
            )
            .child(separator())
            .child(crate::components::truncate_chars(&summary.title, 64));
        let dot = || div().text_color(theme::TEXT_HINT).child("•");
        let mut meta = div()
            .id("article-meta")
            .flex()
            .justify_center()
            .items_center()
            .gap(px(8.))
            .text_size(theme::HEADING)
            .line_height(px(22.))
            .text_color(theme::TEXT_LABEL);
        let mut first = true;
        if let Some(author) = &article.author {
            meta = meta.child(div().text_color(theme::TEXT).child(author.clone()));
            first = false;
        }
        if summary.published > 0 {
            if !first {
                meta = meta.child(dot());
            }
            meta = meta.child(date(summary.published));
            first = false;
        }
        if !first {
            meta = meta.child(dot());
        }
        let source_url = summary.url.clone();
        let meta = meta.child(format!("Source: {}", summary.source)).when(
            source_url.starts_with("https://"),
            |d| {
                d.child(
                    div()
                        .id("article-source")
                        .text_color(theme::PRIMARY)
                        .cursor_pointer()
                        .hover(|s| s.underline())
                        .on_click(move |_, _, cx| cx.open_url(&source_url))
                        .child("Read the original"),
                )
            },
        );
        let toc = markup::table_of_contents(&article.blocks);
        let toc_column = div()
            .w(px(TOC_WIDTH))
            .flex_none()
            .ml(px(15.))
            .flex()
            .flex_col()
            .gap(px(8.))
            .children(toc.into_iter().map(|(_, text)| {
                div()
                    .text_size(theme::TAB)
                    .font_weight(theme::SEMIBOLD)
                    .text_color(theme::TEXT)
                    .line_height(px(19.))
                    .child(text)
            }));
        let body = div()
            .w(px(BODY_WIDTH))
            .flex_none()
            .ml(px(BODY_LEFT - 15. - TOC_WIDTH))
            .flex()
            .flex_col()
            .children(article.blocks.iter().enumerate().map(|(i, b)| {
                let top = if i == 0 {
                    0.
                } else {
                    block_gap(&article.blocks[i - 1], b)
                };
                div().mt(px(top)).child(self.block(i, b, cx))
            }));
        div()
            .flex()
            .flex_col()
            .child(breadcrumb)
            .child(
                div().mt(px(21.)).flex().justify_center().child(
                    div()
                        .max_w(px(620.))
                        .text_center()
                        .text_size(theme::DISPLAY)
                        .font_weight(theme::BOLD)
                        .text_color(theme::TEXT)
                        .line_height(px(39.))
                        .child(summary.title.clone()),
                ),
            )
            .child(meta.mt(px(2.)))
            .child(
                div()
                    .w_full()
                    .h(px(528.))
                    .mt(px(30.))
                    .rounded(px(14.))
                    .border_2()
                    .border_color(theme::SHADE5)
                    .overflow_hidden()
                    .bg(theme::SHADE7)
                    .when_some(banner, |d, p| {
                        d.child(
                            sized_img(p)
                                .size_full()
                                // Clipping is square in gpui: the picture
                                // needs corners of its own.
                                .rounded(px(12.))
                                .object_fit(ObjectFit::Cover),
                        )
                    }),
            )
            .child(
                div()
                    .flex()
                    .items_start()
                    .mt(px(17.))
                    .child(toc_column)
                    .child(body),
            )
            .into_any_element()
    }

    fn block(&self, index: usize, block: &Block, cx: &mut Context<Self>) -> AnyElement {
        let text = |d: gpui::Div| {
            d.text_size(px(18.))
                .line_height(px(27.))
                .text_color(theme::TEXT_LABEL)
        };
        match block {
            Block::Heading { level, text } => div()
                .text_size(if *level <= 2 { px(20.) } else { px(17.) })
                .line_height(px(28.))
                .font_weight(theme::BOLD)
                .text_color(theme::TEXT)
                .child(text.clone())
                .into_any_element(),
            Block::Paragraph(line) => text(div())
                .child(linked_line(
                    ("article-p", index),
                    line,
                    theme::TEXT_LABEL,
                    self.state.read(cx),
                ))
                .into_any_element(),
            Block::ListItem(line) => text(div().flex().gap(px(10.)).pl(px(8.)))
                .child("•")
                .child(div().flex_1().child(linked_line(
                    ("article-li", index),
                    line,
                    theme::TEXT_LABEL,
                    self.state.read(cx),
                )))
                .into_any_element(),
            Block::Quote(line) => text(div().pl(px(14.)).border_l_2().border_color(theme::SHADE4))
                .italic()
                .child(linked_line(
                    ("article-q", index),
                    line,
                    theme::TEXT_LABEL,
                    self.state.read(cx),
                ))
                .into_any_element(),
            Block::Image(url) => {
                let state = self.state.read(cx);
                match state.content.image(&state.commands, url) {
                    Some(p) => sized_img(p)
                        .w_full()
                        .h(px(405.))
                        .object_fit(ObjectFit::Contain)
                        .rounded(px(8.))
                        .into_any_element(),
                    None => skeleton(px(BODY_WIDTH), px(405.)).into_any_element(),
                }
            }
            Block::Video(url) => {
                let state = self.state.read(cx);
                let thumbnail = markup::video_thumbnail(url)
                    .and_then(|image| state.content.image(&state.commands, &image));
                let url = url.clone();
                let openable = url.starts_with("https://");
                div()
                    .id(("article-video", index))
                    .relative()
                    .ml(px(-WIDE_OUTSET))
                    .w(px(WIDE_WIDTH))
                    .h(px(429.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(10.))
                    .bg(theme::SHADE8)
                    .border_1()
                    .border_color(theme::SHADE6)
                    .when(openable, |d| {
                        d.cursor_pointer()
                            .tooltip(crate::components::tooltip(
                                "Watch the video in your browser",
                            ))
                            .on_click(move |_, _, cx| cx.open_url(&url))
                    })
                    .children(thumbnail.map(|path| {
                        sized_img(path)
                            .absolute()
                            .inset_0()
                            .size_full()
                            .rounded(px(9.))
                            .object_fit(ObjectFit::Cover)
                    }))
                    .child(
                        div()
                            .relative()
                            .w(px(67.))
                            .h(px(47.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(12.))
                            .bg(theme::PRIMARY)
                            .child(icon(icons::PLAY, px(28.), theme::SHADE0)),
                    )
                    .into_any_element()
            }
            Block::Rule => div().h(px(1.)).bg(theme::SHADE5).into_any_element(),
            Block::Build(build) => self.build_block(build, cx),
        }
    }

    fn build_block(&self, build: &EmbeddedBuild, cx: &mut Context<Self>) -> AnyElement {
        let state = self.state.read(cx);
        let title = |t: String| {
            div()
                .text_size(theme::TAB)
                .font_weight(theme::SEMIBOLD)
                .line_height(px(20.))
                .text_color(theme::TEXT_SECONDARY)
                .child(t)
        };
        let champion = state
            .champion_name(build.champion_id)
            .unwrap_or("Champion")
            .to_owned();
        let page_state = self.state.clone();
        let id = build.champion_id;
        let rule = || div().flex_1().h(px(1.)).bg(theme::SHADE6);
        let heading = |t: String| {
            div()
                .w_full()
                .flex()
                .items_center()
                .gap(px(12.))
                .child(title(t))
                .child(rule())
        };
        let patch = state.patch().map(|p| {
            div()
                .text_size(theme::LABEL)
                .font_weight(theme::MEDIUM)
                .line_height(px(18.))
                .text_color(theme::TEXT_SECONDARY)
                .child(format!("Build Patch: {}", crate::format::display_patch(&p)))
        });
        let runes = div()
            .w(px(340.))
            .flex_none()
            .flex()
            .flex_col()
            .items_center()
            .child(
                div()
                    .w_full()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .child(rule())
                    .child(title(format!("{champion} Runes")))
                    .child(rule()),
            )
            .children(patch)
            .child(
                rune_page_scaled(
                    "article-build",
                    &rune_page_of(&build.runes, state),
                    None,
                    false,
                    state,
                    0.75,
                )
                .mt(px(10.)),
            );
        let row = |ids: &[i64], size: f32| {
            div().flex().flex_wrap().gap(px(4.)).children(
                ids.iter()
                    .map(|i| item_icon(state.item_image(*i), px(size))),
            )
        };
        // Every core item after the components bought for it.
        let path = build_order(&build.core_items, &HashMap::new(), state);
        let items = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(4.))
            .child(heading(format!("{champion} Core Build Order")))
            .child(row(&build.core_items, 48.))
            .child(heading("Item Build Path".to_owned()).mt(px(14.)))
            .child(row(&path, 28.))
            .child(heading("Situational Items".to_owned()).mt(px(14.)))
            .child(row(&build.situational_items, 28.));
        let splash = state
            .champion_splash_image(id)
            .map(|path| splash_art(path, 0.22).size_full());
        let pill = div()
            .id("article-build-open")
            .flex()
            .items_center()
            .gap(px(8.))
            .h(px(40.))
            .pl(px(4.))
            .pr(px(12.))
            .rounded(theme::RADIUS_SMALL)
            .bg(theme::SHADE6)
            .border_1()
            .border_color(theme::SHADE5)
            .cursor_pointer()
            .hover(|s| s.bg(theme::SHADE5))
            .tooltip(crate::components::tooltip(SharedString::from(format!(
                "Open the {champion} build"
            ))))
            .on_click(move |_, _, cx| {
                page_state.update(cx, |s, cx| {
                    s.open_champion_on(id, None, ChampionTab::Build(GameMode::Ranked), cx)
                })
            })
            .child(
                div().flex().gap(px(3.)).children(
                    build
                        .core_items
                        .iter()
                        .take(2)
                        .map(|&i| item_icon(state.item_image(i), px(32.))),
                ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .text_size(theme::TAB)
                            .font_weight(theme::SEMIBOLD)
                            .line_height(px(18.))
                            .text_color(theme::TEXT_SECONDARY)
                            .child(build.label.clone()),
                    )
                    .child(
                        div()
                            .text_size(theme::META)
                            .line_height(px(16.))
                            .text_color(theme::TEXT_LABEL)
                            .child(format!(
                                "{} Games",
                                crate::format::format_count(build.games)
                            )),
                    ),
            );
        div()
            .ml(px(-WIDE_OUTSET))
            .w(px(WIDE_WIDTH))
            .mt(px(10.))
            .flex()
            .flex_col()
            .gap(px(2.))
            .child(
                div()
                    .text_size(px(17.))
                    .line_height(px(24.))
                    .text_color(theme::TEXT_LABEL)
                    .child(build.title.clone()),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .relative()
                    .rounded(theme::RADIUS_CARD)
                    .bg(theme::SHADE8)
                    .border_1()
                    .border_color(theme::CARD_BORDER)
                    .children(splash)
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .items_start()
                            .px(px(8.))
                            .pt(px(8.))
                            .border_b_1()
                            .border_color(theme::SHADE6)
                            .child(pill)
                            .child(
                                div()
                                    .ml(px(76.))
                                    .mt(px(4.))
                                    .w(px(24.))
                                    .h(px(3.))
                                    .rounded(px(2.))
                                    .bg(theme::PRIMARY),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .gap(px(42.))
                            .px(px(22.))
                            .pt(px(18.))
                            .pb(px(22.))
                            .child(runes)
                            .child(items),
                    ),
            )
            .into_any_element()
    }
}

/// The rune page of a flat rune list: the keystone and its tree's runes,
/// the secondary tree's, then the stat shards.
fn rune_page_of(runes: &[i64], state: &AppState) -> RunePage {
    let mut page = RunePage::default();
    for (perk, &id) in page.perks.iter_mut().zip(runes) {
        *perk = id;
    }
    let tree = |index: usize| {
        let data = state.static_data.as_deref()?;
        data.rune(*runes.get(index)?)?.tree_id
    };
    page.primary_style = tree(0).unwrap_or(0);
    page.sub_style = tree(4).unwrap_or(0);
    page
}

fn article_skeleton() -> AnyElement {
    div()
        .flex()
        .flex_col()
        .items_center()
        .gap(px(12.))
        .child(skeleton(px(300.), px(14.)))
        .child(skeleton(px(520.), px(36.)))
        .child(skeleton(px(200.), px(14.)))
        .child(skeleton(px(1056.), px(528.)))
        .into_any_element()
}

/// `text` cut to the two lines a card has room for, with "…" when it was
/// longer. gpui's `text_ellipsis` compares the text with twice the line
/// width and forgets the space that wrapping leaves at the end of the first
/// line, so it cuts some texts without drawing the ellipsis.
fn two_lines(text: &str, weight: FontWeight, size: Pixels, cx: &App) -> SharedString {
    // Two pixels spare: the measured widths leave out kerning.
    let width = px(CARD_WIDTH - 2. * CARD_TEXT_INSET - 2.);
    let mut face = font(theme::FONT_FAMILY);
    face.weight = weight;
    let mut wrapper = cx.text_system().line_wrapper(face, size);
    let wraps: Vec<usize> = wrapper
        .wrap_line(&[LineFragment::text(text)], width)
        .take(2)
        .map(|boundary| boundary.ix)
        .collect();
    let [second_line, _] = wraps[..] else {
        return text.to_owned().into();
    };
    let (first, rest) = text.split_at(second_line);
    let rest = wrapper.truncate_line(rest.to_owned().into(), width, "\u{2026}", &mut Vec::new());
    format!("{first}{rest}").into()
}
