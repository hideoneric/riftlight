//! Public data types: roles, skills, rune pages, builds, tier list entries
//! and matchups.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

/// A Summoner's Rift position, as reported in match-v5 `teamPosition`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum Role {
    /// `TOP`
    Top,
    /// `JUNGLE`
    Jungle,
    /// `MIDDLE`
    Middle,
    /// `BOTTOM`
    Bottom,
    /// `UTILITY` (support)
    Utility,
}

impl Role {
    /// Every role in lane order.
    pub const ALL: [Role; 5] = [
        Role::Top,
        Role::Jungle,
        Role::Middle,
        Role::Bottom,
        Role::Utility,
    ];

    /// The match-v5 wire name, e.g. `"MIDDLE"`.
    pub fn as_str(self) -> &'static str {
        match self {
            Role::Top => "TOP",
            Role::Jungle => "JUNGLE",
            Role::Middle => "MIDDLE",
            Role::Bottom => "BOTTOM",
            Role::Utility => "UTILITY",
        }
    }

    /// Parses a match-v5 `teamPosition`. Empty strings and unknown values
    /// (such as `Invalid`) give `None`.
    pub fn from_team_position(value: &str) -> Option<Role> {
        value.parse().ok()
    }
}

impl fmt::Display for Role {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Error returned when a string is not a role or skill name.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("unknown value {0:?}")]
pub struct ParseError(pub String);

impl FromStr for Role {
    type Err = ParseError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "TOP" => Ok(Role::Top),
            "JUNGLE" => Ok(Role::Jungle),
            "MIDDLE" => Ok(Role::Middle),
            "BOTTOM" => Ok(Role::Bottom),
            "UTILITY" => Ok(Role::Utility),
            _ => Err(ParseError(s.to_owned())),
        }
    }
}

/// A champion ability that can be leveled.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Skill {
    /// Slot 1.
    Q,
    /// Slot 2.
    W,
    /// Slot 3.
    E,
    /// Slot 4 (ultimate).
    R,
}

impl Skill {
    /// Maps a match-v5 `skillSlot` (1..=4) to a skill.
    pub fn from_slot(slot: i32) -> Option<Skill> {
        match slot {
            1 => Some(Skill::Q),
            2 => Some(Skill::W),
            3 => Some(Skill::E),
            4 => Some(Skill::R),
            _ => None,
        }
    }

    /// The letter, e.g. `'Q'`.
    pub fn as_char(self) -> char {
        match self {
            Skill::Q => 'Q',
            Skill::W => 'W',
            Skill::E => 'E',
            Skill::R => 'R',
        }
    }

    /// Parses a letter written by [`Skill::as_char`].
    pub fn from_char(c: char) -> Option<Skill> {
        match c {
            'Q' => Some(Skill::Q),
            'W' => Some(Skill::W),
            'E' => Some(Skill::E),
            'R' => Some(Skill::R),
            _ => None,
        }
    }
}

impl fmt::Display for Skill {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.as_char())
    }
}

/// A full rune page.
///
/// `perks` is in the order the LCU expects for `selectedPerkIds` in
/// `POST /lol-perks/v1/pages`: the four primary runes (keystone first), the
/// two secondary runes, then the offense, flex and defense stat shards.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize,
)]
#[serde(rename_all = "camelCase")]
pub struct RunePage {
    /// Primary tree id, e.g. 8000 (Precision).
    pub primary_style: i64,
    /// Secondary tree id.
    pub sub_style: i64,
    /// Nine perk ids, stat shards last.
    pub perks: [i64; 9],
}

/// A build for one champion in one role: what Riftlight imports into the
/// client and shows on the champion page.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Build {
    /// Rune page.
    pub runes: RunePage,
    /// Summoner spell keys, sorted ascending. The import planner decides
    /// which one goes on D and which on F.
    pub spells: [i64; 2],
    /// Items bought before 1:00, in purchase order (duplicates kept, e.g.
    /// two potions).
    pub starting_items: Vec<i64>,
    /// First three completed non-boots items, in purchase order.
    pub core_items: Vec<i64>,
    /// Boots, or `None` when the most common choice is no boots.
    pub boots: Option<i64>,
    /// Completed items commonly bought after the core, most common first.
    pub situational_items: Vec<i64>,
    /// Skill to level at each champion level (index 0 is level 1). Empty
    /// when no timeline data exists.
    pub skill_order: Vec<Skill>,
    /// Basic abilities in the order they are maxed.
    pub skill_max: [Skill; 3],
    /// Games the champion played in this role and patch (0 for overrides
    /// that do not set it).
    pub games: u32,
    /// Win rate in 0..=1 over those games.
    pub win_rate: f64,
}

impl Default for Build {
    fn default() -> Self {
        Build {
            runes: RunePage::default(),
            spells: [0, 0],
            starting_items: Vec::new(),
            core_items: Vec::new(),
            boots: None,
            situational_items: Vec::new(),
            skill_order: Vec::new(),
            skill_max: [Skill::Q, Skill::W, Skill::E],
            games: 0,
            win_rate: 0.0,
        }
    }
}

/// One observed option (a rune page, a spell pair, an item path...) with
/// how often it was played and won.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Choice<T> {
    /// The option.
    pub value: T,
    /// Games where it was used.
    pub games: u32,
    /// Games won with it.
    pub wins: u32,
}

impl<T> Choice<T> {
    /// Wins divided by games, 0 when there are no games.
    pub fn win_rate(&self) -> f64 {
        ratio(self.wins, self.games)
    }
}

/// Headline numbers of one champion in one role and patch.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ChampionStats {
    /// Champion key.
    pub champion_id: i64,
    /// Role.
    pub role: Role,
    /// Games played in this role.
    pub games: u32,
    /// Games won in this role.
    pub wins: u32,
    /// `wins / games`.
    pub win_rate: f64,
    /// `games / (2 * matches that have this role)`: each match has one
    /// player per role on each team.
    pub pick_rate: f64,
    /// `matches where the champion was banned / matches in the patch`.
    /// The same for every role.
    pub ban_rate: f64,
}

/// Everything aggregated for one champion, role and patch. Every list is
/// sorted best first (see [`crate::rank_choices`]) and holds at most
/// [`crate::MAX_CHOICES`] entries.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChampionAggregate {
    /// Patch such as `"14.23"`.
    pub patch: String,
    /// Games, wins, pick and ban rate.
    pub stats: ChampionStats,
    /// Full rune pages.
    pub rune_pages: Vec<Choice<RunePage>>,
    /// Summoner spell pairs, each sorted ascending.
    pub spells: Vec<Choice<[i64; 2]>>,
    /// Starting item sets, each sorted ascending.
    pub starting_items: Vec<Choice<Vec<i64>>>,
    /// First three completed non-boots items, in purchase order.
    pub core_items: Vec<Choice<Vec<i64>>>,
    /// First boots bought, `None` for no boots.
    pub boots: Vec<Choice<Option<i64>>>,
    /// Completed non-boots items bought after the first three, counted
    /// once per game.
    pub situational_items: Vec<Choice<i64>>,
    /// Max order of the basic abilities.
    pub skill_max: Vec<Choice<[Skill; 3]>>,
    /// Level-by-level skill orders (18 levels when available).
    pub skill_orders: Vec<Choice<Vec<Skill>>>,
}

/// Tier list grade.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum TierGrade {
    /// Top 5% of scores.
    #[serde(rename = "S+")]
    SPlus,
    /// Next 15%.
    S,
    /// Next 20%.
    A,
    /// Next 25%.
    B,
    /// Next 20%.
    C,
    /// Bottom 15%.
    D,
}

impl TierGrade {
    /// Display label, e.g. `"S+"`.
    pub fn as_str(self) -> &'static str {
        match self {
            TierGrade::SPlus => "S+",
            TierGrade::S => "S",
            TierGrade::A => "A",
            TierGrade::B => "B",
            TierGrade::C => "C",
            TierGrade::D => "D",
        }
    }
}

impl fmt::Display for TierGrade {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// One champion's row in a role's tier list.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct TierEntry {
    /// 1-based position in the list.
    pub rank: u32,
    /// Grade from the score percentile.
    pub tier: TierGrade,
    /// The score the list is sorted by (see [`crate::tier_score`]).
    pub score: f64,
    /// Games, win, pick and ban rate.
    pub stats: ChampionStats,
}

/// Results of one champion against one opposing champion in the same role.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Matchup {
    /// The opponent's champion key.
    pub opponent_champion_id: i64,
    /// Games against this opponent.
    pub games: u32,
    /// Games won against this opponent.
    pub wins: u32,
    /// `wins / games`.
    pub win_rate: f64,
}

pub(crate) fn ratio(num: u32, den: u32) -> f64 {
    if den == 0 {
        0.0
    } else {
        f64::from(num) / f64::from(den)
    }
}
