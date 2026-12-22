//! What the content pages (League Classic, augments, articles) have
//! loaded. Lives in `AppState::content`.
//!
//! Pages call the `request_*` helpers from `render`. Each helper sends a
//! [`Command::LoadContent`] the first time and returns the current
//! [`Slot`]; the page re-renders when [`rl_engine::EngineEvent::Content`] arrives.
//! Requests are remembered in a `RefCell` because `render` only has a
//! shared borrow of the state, like the image helpers in `state.rs`.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;

use rl_engine::Command;
use rl_engine::content::{
    Article, ArticleSummary, AugmentList, AugmentMode, CardNames, ClassicChampion, ClassicRune,
    ContentRequest, ContentResponse, MasteryTree, MayhemUpdate,
};

use crate::state::Commands;

/// A piece of content: not here yet, loaded, or failed with a message.
#[derive(Debug, Clone, Default)]
pub enum Slot<T> {
    /// Requested or not requested yet.
    #[default]
    Loading,
    /// Loaded.
    Ready(Arc<T>),
    /// Failed; the message is for the user.
    Failed(String),
}

impl<T> Slot<T> {
    fn from_result(result: Result<Arc<T>, String>) -> Self {
        match result {
            Ok(value) => Slot::Ready(value),
            Err(message) => Slot::Failed(message),
        }
    }
}

/// Everything the content pages loaded.
#[derive(Default)]
pub struct ContentStore {
    /// League Classic champions.
    pub classic_champions: Slot<Vec<ClassicChampion>>,
    /// League Classic mastery trees.
    pub masteries: Slot<Vec<MasteryTree>>,
    /// League Classic runes.
    pub runes: Slot<Vec<ClassicRune>>,
    /// ARAM Mayhem augment tier list.
    pub mayhem_augments: Slot<AugmentList>,
    /// Arena augment tier list.
    pub arena_augments: Slot<AugmentList>,
    /// Names on the cards of the mode being played.
    pub card_names: Option<(AugmentMode, Slot<CardNames>)>,
    /// The ARAM Mayhem update.
    pub mayhem_update: Slot<MayhemUpdate>,
    /// The article list, newest first.
    pub articles: Slot<Vec<ArticleSummary>>,
    /// Full articles by URL.
    pub article_pages: HashMap<String, Slot<Article>>,
    images: HashMap<String, PathBuf>,
    /// Thumbnails by URL and requested size.
    thumbnails: HashMap<(String, u32, u32), PathBuf>,
    /// Image and thumbnail requests the engine could not answer with a file.
    missing: HashSet<ContentRequest>,
    requested: RefCell<HashSet<ContentRequest>>,
}

impl ContentStore {
    /// Applies an engine answer.
    pub fn apply(&mut self, response: ContentResponse) {
        let request = match &response {
            ContentResponse::ClassicChampions(_) => ContentRequest::ClassicChampions,
            ContentResponse::ClassicMasteries(_) => ContentRequest::ClassicMasteries,
            ContentResponse::ClassicRunes(_) => ContentRequest::ClassicRunes,
            ContentResponse::Augments(mode, _) => ContentRequest::Augments(*mode),
            ContentResponse::CardNames(mode, _) => ContentRequest::CardNames(*mode),
            ContentResponse::MayhemUpdate(_) => ContentRequest::MayhemUpdate,
            ContentResponse::Articles(_) => ContentRequest::Articles,
            ContentResponse::Article { url, .. } => ContentRequest::Article { url: url.clone() },
            ContentResponse::Image { url, .. } => ContentRequest::Image { url: url.clone() },
            ContentResponse::Thumbnail {
                url, width, height, ..
            } => ContentRequest::Thumbnail {
                url: url.clone(),
                width: *width,
                height: *height,
            },
        };
        match response {
            ContentResponse::ClassicChampions(r) => self.classic_champions = Slot::from_result(r),
            ContentResponse::ClassicMasteries(r) => self.masteries = Slot::from_result(r),
            ContentResponse::ClassicRunes(r) => self.runes = Slot::from_result(r),
            ContentResponse::Augments(AugmentMode::AramMayhem, r) => {
                self.mayhem_augments = Slot::from_result(r)
            }
            ContentResponse::Augments(AugmentMode::Arena, r) => {
                self.arena_augments = Slot::from_result(r)
            }
            ContentResponse::CardNames(mode, r) => {
                // A failed reload keeps the names it was to replace.
                let ready = matches!(&self.card_names, Some((m, Slot::Ready(_))) if *m == mode);
                if r.is_ok() || !ready {
                    self.card_names = Some((mode, Slot::from_result(r)));
                }
                // Asked for again in every game (see `offer_reader`).
                return;
            }
            ContentResponse::MayhemUpdate(r) => self.mayhem_update = Slot::from_result(r),
            ContentResponse::Articles(r) => self.articles = Slot::from_result(r),
            ContentResponse::Article { url, result } => {
                self.article_pages.insert(url, Slot::from_result(result));
            }
            ContentResponse::Image { url, path } => {
                match path {
                    Some(path) => _ = self.images.insert(url, path),
                    None => _ = self.missing.insert(request),
                }
                // A failed image stays requested so it is not retried on
                // every frame.
                return;
            }
            ContentResponse::Thumbnail {
                url,
                width,
                height,
                path,
            } => {
                match path {
                    Some(path) => _ = self.thumbnails.insert((url, width, height), path),
                    None => _ = self.missing.insert(request),
                }
                // Stays requested, like an image.
                return;
            }
        }
        // Failures may be retried; successes stay requested.
        let failed = match &request {
            ContentRequest::ClassicChampions => matches!(self.classic_champions, Slot::Failed(_)),
            ContentRequest::ClassicMasteries => matches!(self.masteries, Slot::Failed(_)),
            ContentRequest::ClassicRunes => matches!(self.runes, Slot::Failed(_)),
            ContentRequest::Augments(AugmentMode::AramMayhem) => {
                matches!(self.mayhem_augments, Slot::Failed(_))
            }
            ContentRequest::Augments(AugmentMode::Arena) => {
                matches!(self.arena_augments, Slot::Failed(_))
            }
            ContentRequest::MayhemUpdate => matches!(self.mayhem_update, Slot::Failed(_)),
            ContentRequest::Articles => matches!(self.articles, Slot::Failed(_)),
            ContentRequest::Article { url } => {
                matches!(self.article_pages.get(url), Some(Slot::Failed(_)))
            }
            ContentRequest::CardNames(_)
            | ContentRequest::Image { .. }
            | ContentRequest::Thumbnail { .. } => false,
        };
        if failed {
            self.requested.borrow_mut().remove(&request);
        }
    }

    /// Sends `request` unless it was sent already.
    pub fn ensure(&self, commands: &Commands, request: ContentRequest) {
        if self.requested.borrow_mut().insert(request.clone()) {
            commands.send(Command::LoadContent(request));
        }
    }

    /// Forgets a failed request and sends it again (the Retry button).
    pub fn retry(&mut self, commands: &Commands, request: ContentRequest) {
        self.requested.borrow_mut().remove(&request);
        match &request {
            ContentRequest::ClassicChampions => self.classic_champions = Slot::Loading,
            ContentRequest::ClassicMasteries => self.masteries = Slot::Loading,
            ContentRequest::ClassicRunes => self.runes = Slot::Loading,
            ContentRequest::Augments(AugmentMode::AramMayhem) => {
                self.mayhem_augments = Slot::Loading
            }
            ContentRequest::Augments(AugmentMode::Arena) => self.arena_augments = Slot::Loading,
            ContentRequest::MayhemUpdate => self.mayhem_update = Slot::Loading,
            ContentRequest::Articles => self.articles = Slot::Loading,
            ContentRequest::Article { url } => {
                self.article_pages.remove(url);
            }
            ContentRequest::CardNames(_)
            | ContentRequest::Image { .. }
            | ContentRequest::Thumbnail { .. } => {}
        }
        self.ensure(commands, request);
    }

    /// An augment list, requested on first use.
    pub fn augments(&self, commands: &Commands, mode: AugmentMode) -> &Slot<AugmentList> {
        self.ensure(commands, ContentRequest::Augments(mode));
        match mode {
            AugmentMode::AramMayhem => &self.mayhem_augments,
            AugmentMode::Arena => &self.arena_augments,
        }
    }

    /// The article list, requested on first use.
    pub fn article_list(&self, commands: &Commands) -> &Slot<Vec<ArticleSummary>> {
        self.ensure(commands, ContentRequest::Articles);
        &self.articles
    }

    /// A full article, requested on first use.
    pub fn article(&self, commands: &Commands, url: &str) -> Slot<Article> {
        self.ensure(
            commands,
            ContentRequest::Article {
                url: url.to_owned(),
            },
        );
        self.article_pages.get(url).cloned().unwrap_or_default()
    }

    /// Local file of a content image by URL, or `None` until it is on
    /// disk. The first call asks the engine for it.
    pub fn image(&self, commands: &Commands, url: &str) -> Option<PathBuf> {
        if url.is_empty() {
            return None;
        }
        if let Some(path) = self.images.get(url) {
            return Some(path.clone());
        }
        self.pending(
            commands,
            ContentRequest::Image {
                url: url.to_owned(),
            },
        );
        None
    }

    /// Local file of a content image scaled down to cover `width` x
    /// `height` pixels, or `None` until it is on disk. For images drawn
    /// much smaller than their file: gpui decodes an image at full size,
    /// so a 1920x1080 card image costs 8 MB of memory however small it is
    /// drawn. The first call asks the engine for it.
    pub fn thumbnail(
        &self,
        commands: &Commands,
        url: &str,
        width: u32,
        height: u32,
    ) -> Option<PathBuf> {
        if url.is_empty() {
            return None;
        }
        if let Some(path) = self.thumbnails.get(&(url.to_owned(), width, height)) {
            return Some(path.clone());
        }
        self.pending(
            commands,
            ContentRequest::Thumbnail {
                url: url.to_owned(),
                width,
                height,
            },
        );
        None
    }

    /// Requests an image that is not on disk. Until the engine answers, the
    /// page counts as loading, so a hidden next page waits for it.
    fn pending(&self, commands: &Commands, request: ContentRequest) {
        if !self.missing.contains(&request) {
            crate::components::note_loading();
        }
        self.ensure(commands, request);
    }
}
