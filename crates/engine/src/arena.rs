//! Arena data for champ select and the live game, built from the Blitz.gg
//! data the Champions pages already use: the `arena_champions` and
//! `arena_trios` tables and each champion's `arena_champion` page (items,
//! augments, duo partners and skill order).
//!
//! Everything here is a general statistic over recent Arena games: a tier
//! and a pick rate per champion, item or augment. None of it says which
//! augments or items the game offers the player right now. The Live Client
//! Data API does not expose those offers, so nothing here guesses them (see
//! [`LiveRoster::offers`](crate::live_game::LiveRoster::offers)).

use rl_blitz::{ArenaChampion as ArenaPage, ArenaPick, MetaRows, MetaStats};
use rl_ddragon::StaticData;
use rl_lcu::models::ChampSelectSession;
use rl_stats::Skill;

use crate::builds::blitz_grade;
use crate::champ_select::{ArenaBuild, ArenaChampion, ArenaData, ArenaItem, ArenaTrio};
use crate::live_game::{self, AugmentTier, TieredItem};

/// Rows in each champ select champion list.
pub const CHAMPION_ROWS: usize = 8;
/// Teams in the champ select "Best Arena 3v3" list.
pub const TRIO_ROWS: usize = 13;
/// Augments in the Live Game list.
pub const LIVE_AUGMENTS: usize = 12;

/// Items per group (prismatic, common, starting) in the champ select build,
/// as in the champ select reference.
const SELECT_ITEMS: [usize; 3] = [7, 7, 3];
/// Items per group in the Live Game build, as in the Live Game reference.
const LIVE_ITEMS: [usize; 3] = [21, 17, 5];

/// The section an Arena item belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemGroup {
    /// Prismatic items (ids 440000 to 449999).
    Prismatic,
    /// Legendary and other items.
    Common,
    /// Boots and items under 1000 gold.
    Starting,
}

/// The section of an Arena item. Without Data Dragon data, every item that
/// is not prismatic counts as common.
pub fn item_group(item_id: i64, data: Option<&StaticData>) -> ItemGroup {
    if (440_000..450_000).contains(&item_id) {
        return ItemGroup::Prismatic;
    }
    let item = data.and_then(|d| d.item(item_id));
    let boots = item.is_some_and(|i| i.tags.iter().any(|t| t == "Boots"));
    let cheap = item.is_some_and(|i| i.gold.total > 0 && i.gold.total < 1000);
    if boots || cheap {
        ItemGroup::Starting
    } else {
        ItemGroup::Common
    }
}

/// Picks with a tier, best tier first, then most picked. Picks without a
/// tier are left out, since every view shows a tier badge.
fn tiered(picks: &[ArenaPick]) -> Vec<&ArenaPick> {
    let mut list: Vec<&ArenaPick> = picks.iter().filter(|p| p.tier.is_some()).collect();
    list.sort_by(|a, b| {
        a.tier
            .cmp(&b.tier)
            .then(b.pick_rate.total_cmp(&a.pick_rate))
            .then(a.id.cmp(&b.id))
    });
    list
}

/// The tiered items of a page split into prismatic, common and starting
/// groups of at most `caps` items each.
fn item_groups<'a>(
    page: &'a ArenaPage,
    data: Option<&StaticData>,
    caps: [usize; 3],
) -> [Vec<&'a ArenaPick>; 3] {
    let mut groups: [Vec<&ArenaPick>; 3] = Default::default();
    for pick in tiered(&page.items).into_iter().filter(|p| p.id > 0) {
        let i = match item_group(pick.id, data) {
            ItemGroup::Prismatic => 0,
            ItemGroup::Common => 1,
            ItemGroup::Starting => 2,
        };
        if groups[i].len() < caps[i] {
            groups[i].push(pick);
        }
    }
    groups
}

fn skills(order: &[u8]) -> Vec<Skill> {
    order
        .iter()
        .filter_map(|&s| Skill::from_slot(i32::from(s)))
        .collect()
}

/// The champ select Arena build of a champion's page.
pub fn select_build(page: &ArenaPage, data: Option<&StaticData>) -> ArenaBuild {
    let item = |p: &&ArenaPick| ArenaItem {
        item_id: p.id,
        pick_rate: p.pick_rate,
        tier: blitz_grade(p.tier),
    };
    let [prismatics, common, starting] = item_groups(page, data, SELECT_ITEMS);
    ArenaBuild {
        prismatics: prismatics.iter().map(item).collect(),
        common: common.iter().map(item).collect(),
        starting: starting.iter().map(item).collect(),
        skill_order: skills(&page.skill_order),
    }
}

/// The Live Game Arena build of a champion's page, `None` when it has no
/// tiered item and no skill order.
pub fn live_build(page: &ArenaPage, data: Option<&StaticData>) -> Option<live_game::ArenaBuild> {
    let item = |p: &&ArenaPick| TieredItem {
        item_id: p.id,
        tier: p.tier.unwrap_or(5),
        pick_rate: p.pick_rate,
    };
    let [prismatic, common, starting] = item_groups(page, data, LIVE_ITEMS);
    let build = live_game::ArenaBuild {
        prismatic: prismatic.iter().map(item).collect(),
        common: common.iter().map(item).collect(),
        starting: starting.iter().map(item).collect(),
        skill_order: skills(&page.skill_order),
    };
    let empty = build.prismatic.is_empty()
        && build.common.is_empty()
        && build.starting.is_empty()
        && build.skill_order.is_empty();
    (!empty).then_some(build)
}

/// The champion's best augments by tier, then pick rate.
pub fn augment_tiers(page: &ArenaPage) -> Vec<AugmentTier> {
    tiered(&page.augments)
        .into_iter()
        .filter(|p| p.id > 0)
        .take(LIVE_AUGMENTS)
        .map(|p| AugmentTier {
            augment_id: p.id,
            tier: p.tier.unwrap_or(5),
            pick_rate: p.pick_rate,
        })
        .collect()
}

/// The best duo partners of a champion, by tier, then average placement.
pub fn teammate_synergies(page: &ArenaPage) -> Vec<ArenaChampion> {
    let mut list: Vec<&ArenaPick> = page
        .teammates
        .iter()
        .filter(|p| p.id > 0 && p.tier.is_some())
        .collect();
    list.sort_by(|a, b| {
        a.tier
            .cmp(&b.tier)
            .then(a.avg_place.total_cmp(&b.avg_place))
            .then(a.id.cmp(&b.id))
    });
    list.into_iter()
        .take(CHAMPION_ROWS)
        .map(|p| ArenaChampion {
            champion_id: p.id,
            tier: blitz_grade(p.tier),
            games: p.games,
            first_rate: p.top1,
            avg_place: p.avg_place,
        })
        .collect()
}

/// Rows of an Arena table with `size` champions each and a tier, since
/// every list shows a tier badge.
fn arena_rows(table: &MetaStats, size: usize) -> Vec<&rl_blitz::ArenaMeta> {
    match &table.rows {
        MetaRows::Arena(rows) => rows
            .iter()
            .filter(|r| {
                r.tier.is_some()
                    && r.champion_ids.len() == size
                    && r.champion_ids.iter().all(|&c| c > 0)
            })
            .collect(),
        _ => Vec::new(),
    }
}

/// Best tier first, then the lowest average placement.
fn by_tier_and_place(rows: &mut [&rl_blitz::ArenaMeta]) {
    rows.sort_by(|a, b| {
        a.tier
            .cmp(&b.tier)
            .then(a.avg_placement.total_cmp(&b.avg_placement))
            .then(a.champion_ids.cmp(&b.champion_ids))
    });
}

fn champion_row(row: &rl_blitz::ArenaMeta) -> ArenaChampion {
    ArenaChampion {
        champion_id: row.champion_ids[0],
        tier: blitz_grade(row.tier),
        games: row.games,
        first_rate: row.top1,
        avg_place: row.avg_placement,
    }
}

/// The most picked Arena champions of the `arena_champions` table.
pub fn crowd_favorites(table: &MetaStats) -> Vec<ArenaChampion> {
    let mut rows = arena_rows(table, 1);
    rows.sort_by(|a, b| {
        b.pick_rate
            .total_cmp(&a.pick_rate)
            .then(a.champion_ids.cmp(&b.champion_ids))
    });
    rows.into_iter()
        .take(CHAMPION_ROWS)
        .map(champion_row)
        .collect()
}

/// The best Arena champions of the `arena_champions` table.
pub fn best_champions(table: &MetaStats) -> Vec<ArenaChampion> {
    let mut rows = arena_rows(table, 1);
    by_tier_and_place(&mut rows);
    rows.into_iter()
        .take(CHAMPION_ROWS)
        .map(champion_row)
        .collect()
}

/// The best teams of the `arena_trios` table.
pub fn best_trios(table: &MetaStats) -> Vec<ArenaTrio> {
    let mut rows = arena_rows(table, 3);
    by_tier_and_place(&mut rows);
    rows.into_iter()
        .take(TRIO_ROWS)
        .map(|r| ArenaTrio {
            champions: [r.champion_ids[0], r.champion_ids[1], r.champion_ids[2]],
            tier: blitz_grade(r.tier),
            first_rate: r.top1,
            avg_place: r.avg_placement,
        })
        .collect()
}

/// The champion of the local player's first teammate who has one.
pub fn teammate(session: &ChampSelectSession) -> Option<i64> {
    session
        .my_team
        .iter()
        .find(|p| p.cell_id != session.local_player_cell_id && p.champion_id > 0)
        .map(|p| p.champion_id)
}

/// Where a champion's Arena page request stands in champ select.
#[derive(Debug, Clone, Copy)]
pub enum PageState<'a> {
    /// No champion, or not requested.
    Missing,
    /// The request is running.
    Loading,
    /// The answer; `None` when Blitz.gg had no page or failed.
    Loaded(Option<&'a ArenaPage>),
}

impl<'a> PageState<'a> {
    fn page(self) -> Option<&'a ArenaPage> {
        match self {
            PageState::Loaded(page) => page,
            _ => None,
        }
    }
}

/// The champ select Arena view from the two tables, the teammate's
/// champion and page, and the local pick's page.
pub fn select_data(
    champions: &MetaStats,
    trios: &MetaStats,
    teammate: Option<i64>,
    teammate_page: PageState,
    pick_page: PageState,
    data: Option<&StaticData>,
) -> ArenaData {
    ArenaData {
        crowd_favorites: crowd_favorites(champions),
        best_champions: best_champions(champions),
        teammate,
        synergies: teammate_page
            .page()
            .map(teammate_synergies)
            .unwrap_or_default(),
        trios: best_trios(trios),
        build: pick_page.page().map(|p| select_build(p, data)),
        synergies_loading: matches!(teammate_page, PageState::Loading),
        build_loading: matches!(pick_page, PageState::Loading),
    }
}
