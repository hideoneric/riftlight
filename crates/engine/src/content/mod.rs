//! Content pages: League Classic data, augment tier lists, the ARAM Mayhem
//! update, and Riot's League news.
//!
//! The UI asks for one piece of content with
//! [`Command::LoadContent`](crate::Command::LoadContent) and a
//! [`ContentRequest`]; the engine answers with
//! [`EngineEvent::Content`](crate::EngineEvent::Content) and a
//! [`ContentResponse`], on failure too. Sources (see docs/DATA_SOURCES.md):
//!
//! - League Classic champions: CommunityDragon's champion summary (ids
//!   60001 and up) and portraits.
//! - League Classic masteries and runes: Blitz.gg's static JSON, with icons
//!   from CommunityDragon.
//! - League Classic items: Data Dragon, read by the app from static data.
//! - Augments: names and descriptions from Blitz.gg's static augment JSON,
//!   tiers and top champions from the Blitz.gg data API, icons from
//!   CommunityDragon.
//! - Articles: Riot's League news pages on leagueoflegends.com (the page
//!   data embedded in the HTML).
//!
//! Parsing is pure ([`parse`], [`markup`]); [`ContentClient`] fetches and
//! caches.

mod client;
pub mod markup;
pub mod parse;

use std::path::PathBuf;
use std::sync::Arc;

pub use client::{ContentClient, image_file_name};
pub use markup::{Block, EmbeddedBuild, Line, Span, Tone};

/// Game mode of an augment list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AugmentMode {
    /// ARAM Mayhem.
    AramMayhem,
    /// Arena.
    Arena,
}

/// What the UI asks for.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ContentRequest {
    /// League Classic champion list.
    ClassicChampions,
    /// League Classic mastery trees.
    ClassicMasteries,
    /// League Classic runes.
    ClassicRunes,
    /// Augment tier list of a mode.
    Augments(AugmentMode),
    /// Names on the cards of a mode, in the game's language.
    CardNames(AugmentMode),
    /// New and removed ARAM Mayhem augments, headliners and missions.
    MayhemUpdate,
    /// The news article list.
    Articles,
    /// One article, by its page URL.
    Article {
        /// Article page URL.
        url: String,
    },
    /// An image by URL, stored in the content image cache.
    Image {
        /// Image URL.
        url: String,
    },
    /// An image by URL, scaled down once on disk so it still covers
    /// `width` x `height` pixels. For images drawn much smaller than the
    /// file (article cards), so the UI does not decode them at full size.
    Thumbnail {
        /// Image URL.
        url: String,
        /// Smallest width the copy keeps, in pixels.
        width: u32,
        /// Smallest height the copy keeps, in pixels.
        height: u32,
    },
}

/// A loaded value or a message for the user.
pub type Loaded<T> = Result<Arc<T>, String>;

/// The engine's answer to a [`ContentRequest`].
#[derive(Debug, Clone)]
pub enum ContentResponse {
    /// League Classic champions, ordered by name.
    ClassicChampions(Loaded<Vec<ClassicChampion>>),
    /// League Classic mastery trees.
    ClassicMasteries(Loaded<Vec<MasteryTree>>),
    /// League Classic runes.
    ClassicRunes(Loaded<Vec<ClassicRune>>),
    /// An augment tier list.
    Augments(AugmentMode, Loaded<AugmentList>),
    /// Names on the cards of a mode.
    CardNames(AugmentMode, Loaded<CardNames>),
    /// The ARAM Mayhem update.
    MayhemUpdate(Loaded<MayhemUpdate>),
    /// News articles, newest first.
    Articles(Loaded<Vec<ArticleSummary>>),
    /// One article.
    Article {
        /// The requested URL.
        url: String,
        /// The article.
        result: Loaded<Article>,
    },
    /// An image is on disk (`None` when the download failed).
    Image {
        /// The requested URL.
        url: String,
        /// Local file.
        path: Option<PathBuf>,
    },
    /// A thumbnail is on disk (`None` when the download failed). It is the
    /// full image when that is already small enough or cannot be scaled.
    Thumbnail {
        /// The requested URL.
        url: String,
        /// The requested width.
        width: u32,
        /// The requested height.
        height: u32,
        /// Local file.
        path: Option<PathBuf>,
    },
}

impl ContentResponse {
    /// The failure answer to `request`.
    pub fn failed(request: ContentRequest, message: String) -> Self {
        match request {
            ContentRequest::ClassicChampions => Self::ClassicChampions(Err(message)),
            ContentRequest::ClassicMasteries => Self::ClassicMasteries(Err(message)),
            ContentRequest::ClassicRunes => Self::ClassicRunes(Err(message)),
            ContentRequest::Augments(mode) => Self::Augments(mode, Err(message)),
            ContentRequest::CardNames(mode) => Self::CardNames(mode, Err(message)),
            ContentRequest::MayhemUpdate => Self::MayhemUpdate(Err(message)),
            ContentRequest::Articles => Self::Articles(Err(message)),
            ContentRequest::Article { url } => Self::Article {
                url,
                result: Err(message),
            },
            ContentRequest::Image { url } => Self::Image { url, path: None },
            ContentRequest::Thumbnail { url, width, height } => Self::Thumbnail {
                url,
                width,
                height,
                path: None,
            },
        }
    }
}

/// A champion of League Classic.
#[derive(Debug, Clone, PartialEq)]
pub struct ClassicChampion {
    /// League Classic id (60000 plus the champion key).
    pub classic_id: i64,
    /// Regular champion key, for the champion page.
    pub champion_id: i64,
    /// Display name.
    pub name: String,
    /// Portrait URL (the classic portrait).
    pub icon_url: String,
}

/// One of the three League Classic mastery trees.
#[derive(Debug, Clone, PartialEq)]
pub struct MasteryTree {
    /// "Offense", "Defense" or "Utility".
    pub name: String,
    /// Rows from top to bottom.
    pub rows: Vec<MasteryRow>,
}

/// A row of a mastery tree.
#[derive(Debug, Clone, PartialEq)]
pub struct MasteryRow {
    /// Points spent in the tree before this row unlocks.
    pub points_required: u32,
    /// Four slots, left to right; `None` is an empty slot.
    pub slots: Vec<Option<Mastery>>,
}

/// One mastery.
#[derive(Debug, Clone, PartialEq)]
pub struct Mastery {
    /// Mastery id.
    pub id: i64,
    /// Name.
    pub name: String,
    /// Highest rank.
    pub max_rank: u32,
    /// Description.
    pub description: String,
    /// Icon URL.
    pub icon_url: String,
}

/// Rune slot type of League Classic runes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RuneSlot {
    /// Red, offense.
    Mark,
    /// Yellow, defense.
    Seal,
    /// Blue, magic.
    Glyph,
    /// Large, any stat.
    Quintessence,
}

impl RuneSlot {
    /// Plural name for filters ("Marks").
    pub fn plural(self) -> &'static str {
        match self {
            RuneSlot::Mark => "Marks",
            RuneSlot::Seal => "Seals",
            RuneSlot::Glyph => "Glyphs",
            RuneSlot::Quintessence => "Quintessences",
        }
    }

    /// How many of this slot a page has (9 marks, seals and glyphs, 3
    /// quintessences).
    pub fn page_slots(self) -> usize {
        match self {
            RuneSlot::Quintessence => 3,
            _ => 9,
        }
    }
}

/// A League Classic rune.
#[derive(Debug, Clone, PartialEq)]
pub struct ClassicRune {
    /// Rune id.
    pub id: i64,
    /// Slot type.
    pub slot: RuneSlot,
    /// Full name ("Greater Mark of Attack Damage").
    pub title: String,
    /// Short effect ("+0.95 Attack Damage").
    pub tooltip: String,
    /// Stat name ("Attack Damage").
    pub stat_name: String,
    /// Stat amount per rune (per level for `per_level`).
    pub amount: f64,
    /// The amount grows per champion level.
    pub per_level: bool,
    /// A lesser rune.
    pub low_quality: bool,
    /// Icon URL.
    pub icon_url: String,
}

/// Rarity of an augment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum AugmentRarity {
    /// Prismatic.
    Prismatic,
    /// Gold.
    Gold,
    /// Silver.
    Silver,
}

impl AugmentRarity {
    /// Every rarity, best first.
    pub const ALL: [AugmentRarity; 3] = [
        AugmentRarity::Prismatic,
        AugmentRarity::Gold,
        AugmentRarity::Silver,
    ];

    /// Name ("Prismatic").
    pub fn name(self) -> &'static str {
        match self {
            AugmentRarity::Prismatic => "Prismatic",
            AugmentRarity::Gold => "Gold",
            AugmentRarity::Silver => "Silver",
        }
    }
}

/// An augment with its tier.
#[derive(Debug, Clone, PartialEq)]
pub struct Augment {
    /// Augment id.
    pub id: i64,
    /// Display name.
    pub name: String,
    /// Description markup (see [`markup::parse_markup`]).
    pub description: String,
    /// Rarity.
    pub rarity: AugmentRarity,
    /// Tier from 1 (S) to 5 (D), when the augment has stats.
    pub tier: Option<u8>,
    /// Champion keys that do best with the augment, best first.
    pub top_champions: Vec<i64>,
    /// Icon URL.
    pub icon_url: String,
}

/// An augment tier list.
#[derive(Debug, Clone, PartialEq)]
pub struct AugmentList {
    /// Patch ("16.23").
    pub patch: String,
    /// Augments ordered by rarity, then tier, then name.
    pub augments: Vec<Augment>,
}

/// What can be written on the cards a mode offers, in the game's language.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct CardNames {
    /// Language of the names (`en_US`).
    pub locale: String,
    /// Augment ids and names.
    pub augments: Vec<(i64, String)>,
    /// Item ids and names. Empty outside Arena.
    pub items: Vec<(i64, String)>,
}

/// The ARAM Mayhem update page.
#[derive(Debug, Clone, PartialEq)]
pub struct MayhemUpdate {
    /// Current patch ("16.23").
    pub patch: String,
    /// The patch it is compared with ("16.22").
    pub previous_patch: String,
    /// Augments added this patch.
    pub new_augments: Vec<Augment>,
    /// Augments removed this patch.
    pub removed_augments: Vec<Augment>,
    /// Headliners (stages), those with missions first.
    pub headliners: Vec<Headliner>,
    /// Superstar Rank milestones (Fame thresholds).
    pub superstar: Vec<Milestone>,
    /// Bands with audition missions.
    pub bands: Vec<Band>,
}

/// A Mayhem headliner (stage).
#[derive(Debug, Clone, PartialEq)]
pub struct Headliner {
    /// Stage id.
    pub id: String,
    /// Name ("The Bee Band").
    pub name: String,
    /// One line summary.
    pub short: String,
    /// Description markup.
    pub description: String,
    /// Icon URL.
    pub icon_url: Option<String>,
    /// The headliner has audition missions.
    pub has_missions: bool,
}

/// A band with audition missions.
#[derive(Debug, Clone, PartialEq)]
pub struct Band {
    /// Band name (the stage name).
    pub name: String,
    /// One line summary.
    pub short: String,
    /// Icon URL.
    pub icon_url: Option<String>,
    /// Missions in order.
    pub missions: Vec<Mission>,
    /// Rewards by missions completed.
    pub milestones: Vec<Milestone>,
}

impl Band {
    /// Mission tiers to complete, counting each tier.
    pub fn tiers_to_complete(&self) -> usize {
        self.missions.iter().map(|m| m.tiers.len()).sum()
    }

    /// Fame from every milestone.
    pub fn fame_total(&self) -> u32 {
        self.milestones
            .iter()
            .flat_map(|m| &m.rewards)
            .filter(|r| r.kind == "fame")
            .map(|r| r.quantity)
            .sum()
    }
}

/// One audition mission.
#[derive(Debug, Clone, PartialEq)]
pub struct Mission {
    /// Tiers, tier 1 first.
    pub tiers: Vec<MissionTier>,
}

/// One tier of a mission.
#[derive(Debug, Clone, PartialEq)]
pub struct MissionTier {
    /// Name markup ("Score 45 takedowns").
    pub name: String,
    /// Explanation.
    pub description: String,
}

/// Rewards for reaching a threshold.
#[derive(Debug, Clone, PartialEq)]
pub struct Milestone {
    /// Missions completed, or Fame for Superstar Rank.
    pub threshold: u32,
    /// Rewards.
    pub rewards: Vec<Reward>,
}

/// One reward.
#[derive(Debug, Clone, PartialEq)]
pub struct Reward {
    /// Name.
    pub name: String,
    /// Kind ("augment", "fame", "emote", "summonerIcon", ...).
    pub kind: String,
    /// Amount.
    pub quantity: u32,
    /// Icon URL.
    pub icon_url: Option<String>,
}

/// Article section of the list filters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ArticleKind {
    /// News, patch notes, dev updates, esports.
    News,
    /// Champion guides.
    Guide,
}

/// An article in the list.
#[derive(Debug, Clone, PartialEq)]
pub struct ArticleSummary {
    /// Title.
    pub title: String,
    /// Short summary.
    pub description: String,
    /// Page URL.
    pub url: String,
    /// Cover image URL.
    pub image_url: Option<String>,
    /// Publish time, Unix seconds.
    pub published: i64,
    /// Category name ("Game Updates").
    pub category: String,
    /// News or guide.
    pub kind: ArticleKind,
    /// Who published it ("Riot Games"), shown with a link to the source.
    pub source: String,
}

/// A full article.
#[derive(Debug, Clone, PartialEq)]
pub struct Article {
    /// List data (title, date, link).
    pub summary: ArticleSummary,
    /// Author names, joined.
    pub author: Option<String>,
    /// Banner image URL.
    pub banner_url: Option<String>,
    /// Body.
    pub blocks: Vec<Block>,
}
