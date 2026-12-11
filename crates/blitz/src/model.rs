//! Public types: query keys and decoded results.

/// A lane position.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Role {
    Top,
    Jungle,
    Middle,
    Bottom,
    Utility,
}

impl Role {
    /// All roles in lane order.
    pub const ALL: [Role; 5] = [
        Role::Top,
        Role::Jungle,
        Role::Middle,
        Role::Bottom,
        Role::Utility,
    ];

    /// The `individual_position` value the website sends for build queries.
    /// The API also accepts `MIDDLE`, `BOTTOM` and `UTILITY`, but not `ADC`
    /// (it returns no data).
    pub fn api_value(self) -> &'static str {
        match self {
            Role::Top => "TOP",
            Role::Jungle => "JUNGLE",
            Role::Middle => "MID",
            Role::Bottom => "BOT",
            Role::Utility => "SUPPORT",
        }
    }

    /// Parses a role name from the API (`MIDDLE`, `UTILITY`, ...), the
    /// website (`mid`, `support`, `adc`) or the LCU `assignedPosition`
    /// (`middle`, `bottom`, `utility`). Case is ignored. `ALL` and unknown
    /// names return `None`.
    pub fn from_name(name: &str) -> Option<Role> {
        match name.trim().to_ascii_uppercase().as_str() {
            "TOP" => Some(Role::Top),
            "JUNGLE" | "JGL" | "JUNGLER" => Some(Role::Jungle),
            "MID" | "MIDDLE" => Some(Role::Middle),
            "BOT" | "BOTTOM" | "ADC" => Some(Role::Bottom),
            "SUPPORT" | "SUP" | "UTILITY" => Some(Role::Utility),
            _ => None,
        }
    }
}

/// A queue the website has build data for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Queue {
    /// Ranked Solo/Duo (queue 420). Builds are per role.
    RankedSolo,
    /// ARAM on Howling Abyss (queue 450). No roles.
    Aram,
    /// Ultra Rapid Fire (queue 1900). No roles.
    Urf,
}

impl Queue {
    /// The `queue_id` value of the data API.
    pub fn api_value(self) -> &'static str {
        match self {
            Queue::RankedSolo => "RANKED_SOLO_5X5",
            Queue::Aram => "HOWLING_ABYSS_ARAM",
            Queue::Urf => "SUMMONERS_RIFT_URF",
        }
    }

    /// Riot's numeric queue id.
    pub fn riot_queue_id(self) -> i64 {
        match self {
            Queue::RankedSolo => 420,
            Queue::Aram => 450,
            Queue::Urf => 1900,
        }
    }

    /// Maps a Riot numeric queue id. Normal draft and blind (400, 430, 490)
    /// and flex (440) map to ranked solo data, which is what the website
    /// offers for Summoner's Rift.
    pub fn from_riot_queue_id(id: i64) -> Option<Queue> {
        match id {
            420 | 440 | 400 | 430 | 490 => Some(Queue::RankedSolo),
            450 => Some(Queue::Aram),
            1900 => Some(Queue::Urf),
            _ => None,
        }
    }

    /// Whether build queries for this queue take a role.
    pub fn has_roles(self) -> bool {
        matches!(self, Queue::RankedSolo)
    }
}

/// The player pool a ranked build is computed from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum BuildTier {
    /// Platinum and above (`build_tier=Standard`). The website default.
    #[default]
    Standard,
    /// Master and above (`build_tier=Pro`).
    Pro,
}

impl BuildTier {
    /// The `build_tier` value of the data API.
    pub fn api_value(self) -> &'static str {
        match self {
            BuildTier::Standard => "Standard",
            BuildTier::Pro => "Pro",
        }
    }

    /// The build pool closest to a stats rank filter. The data API has
    /// builds for Platinum+ and Master+ only, so Master and above use
    /// Master+ builds and every lower rank the Platinum+ builds.
    pub fn for_rank(rank: crate::meta::RankFilter) -> BuildTier {
        use crate::meta::RankFilter as R;
        match rank {
            R::Challenger | R::Grandmaster | R::MasterPlus | R::Master => BuildTier::Pro,
            _ => BuildTier::Standard,
        }
    }
}

/// What to fetch. Also the cache key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BuildKey {
    pub champion_id: i64,
    /// Required for [`Queue::RankedSolo`], ignored otherwise.
    pub role: Option<Role>,
    pub queue: Queue,
    /// Only sent for [`Queue::RankedSolo`].
    pub tier: BuildTier,
}

impl BuildKey {
    /// A key for `queue`. For queues without roles the role is dropped and
    /// the tier reset, so equal queries share one cache entry.
    pub fn new(champion_id: i64, role: Option<Role>, queue: Queue, tier: BuildTier) -> Self {
        if queue.has_roles() {
            Self {
                champion_id,
                role,
                queue,
                tier,
            }
        } else {
            Self {
                champion_id,
                role: None,
                queue,
                tier: BuildTier::Standard,
            }
        }
    }
}

/// Stats for one champion in one role, from `champion_postmatch_stats`
/// (Emerald+ for ranked, all ranks otherwise, region WORLD). These are the
/// numbers behind the website's tier list and champion header.
#[derive(Debug, Clone, PartialEq)]
pub struct ChampionRoleStats {
    pub champion_id: i64,
    /// `None` for the API's `ALL` row (every role combined, and the only row
    /// in queues without roles).
    pub role: Option<Role>,
    pub patch: String,
    pub games: u64,
    pub win_rate: f64,
    /// Share of all games in this role that picked the champion.
    pub pick_rate: f64,
    pub ban_rate: f64,
    /// Tier from 1 (best) to 5.
    pub tier: Option<u8>,
    /// Share of the champion's games played in this role.
    pub role_share: f64,
    pub is_most_popular_role: bool,
    /// Games in the whole queue and rank filter. Used to weight the build
    /// ranking prior.
    pub total_games: u64,
    /// Champion ids this champion does well against in this role.
    pub strong_against: Vec<i64>,
    /// Champion ids this champion does poorly against in this role.
    pub weak_against: Vec<i64>,
}

/// A rune page in the order the LCU `perks/pages` endpoint expects.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RunePage {
    pub primary_style: i64,
    pub sub_style: i64,
    /// Keystone, primary rows 1 to 3, two secondary runes ordered by row,
    /// then the offense, flex and defense stat shards.
    pub perk_ids: [i64; 9],
}

/// How many games each part of a build was chosen from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SampleSizes {
    /// Games behind the whole build variant.
    pub build: u64,
    pub keystone: u64,
    pub summoner_spells: u64,
    pub starting_items: u64,
    pub core_items: u64,
    pub skill_order: u64,
}

/// A decoded build, ready for the engine to import.
#[derive(Debug, Clone, PartialEq)]
pub struct BlitzBuild {
    pub champion_id: i64,
    /// `None` for queues without roles.
    pub role: Option<Role>,
    pub queue: Queue,
    pub patch: String,
    /// Lowest rank in the sample as the API reports it (`PLATINUM` means
    /// Platinum and above; `ALL` for unranked queues).
    pub rank_floor: String,
    /// Playstyle tags of this variant, e.g. `["Crit", "On-Hit"]`.
    pub name_tags: Vec<String>,
    pub games: u64,
    pub win_rate: f64,
    pub pick_rate: f64,
    pub rune_page: RunePage,
    /// In the API's order. Flash key placement is up to the caller.
    pub summoner_spells: [i64; 2],
    pub starting_items: Vec<i64>,
    /// The three-item core path in purchase order. Boots stay in it when the
    /// path has them, as on the website.
    pub core_items: Vec<i64>,
    /// The boots of the core path, else the most bought boots. `None` when
    /// [`crate::StaticRefs::boot_ids`] is empty or no boots qualify.
    pub boots: Option<i64>,
    /// Up to three items bought after the core, in buy order.
    pub late_items: Vec<i64>,
    /// Up to seven other common items, most bought first.
    pub situational_items: Vec<i64>,
    /// Skill per level: 1 = Q, 2 = W, 3 = E, 4 = R. Empty when the API had
    /// no usable skill order.
    pub skill_order: Vec<u8>,
    /// Q/W/E in the order they are maxed.
    pub skill_max_order: Option<[u8; 3]>,
    pub samples: SampleSizes,
}
