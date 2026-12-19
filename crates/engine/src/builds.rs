//! Build sources and the conversions between them.
//!
//! Builds come from three places, tried in the order [`source_order`]
//! gives for [`BuildSource`]: the user's overrides (always first), Blitz.gg
//! through `rl-blitz`, and local statistics from `rl-stats`. Every result
//! becomes a [`SourcedBuild`]: the `rl-stats` [`Build`] the planner and the
//! UI already use, plus the late items and a label that says where it came
//! from.
//!
//! Nothing here does I/O except [`first_build`], which awaits the attempts
//! the runtime passes in.

use std::collections::HashMap;
use std::future::Future;
use std::sync::Arc;

use rl_blitz::{
    BlitzBuild, BuildOptions, ChampionRoleStats, ItemInfo, PageBuild, ProMatch, Queue, RuneRows,
    StaticRefs, exclusive_item_groups,
};
use rl_ddragon::{STAT_SHARD_ROWS, StaticData};
use rl_stats::{Build, ChampionStats, ItemClassifier, Role, RunePage, Skill, TierEntry, TierGrade};

use crate::settings::BuildSource;

/// Where a build came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BuildOrigin {
    /// A user override file.
    Override,
    /// Blitz.gg's website data.
    Blitz,
    /// Local statistics from crawled matches.
    LocalStats,
}

impl BuildOrigin {
    /// Display name: "Your override", "Blitz.gg" or "Local stats".
    pub fn name(self) -> &'static str {
        match self {
            BuildOrigin::Override => "Your override",
            BuildOrigin::Blitz => "Blitz.gg",
            BuildOrigin::LocalStats => "Local stats",
        }
    }
}

/// A build with its source, as champ select and the Champions page show it.
#[derive(Debug, Clone, PartialEq)]
pub struct SourcedBuild {
    /// Runes, spells, items and skills.
    pub build: Build,
    /// Items bought after the core, in buy order. Empty for local stats and
    /// overrides.
    pub late_items: Vec<i64>,
    /// Where the build came from.
    pub origin: BuildOrigin,
    /// One line for the UI, e.g.
    /// "Blitz.gg · Platinum+ · 47,363 games · patch 16.23".
    pub label: String,
    /// Patch of the data, when known.
    pub patch: Option<String>,
    /// Playstyle tags of a Blitz.gg variant, e.g. `["Crit", "On-Hit"]`.
    pub name_tags: Vec<String>,
    /// Why the preferred source was not used, when it was skipped.
    pub fallback: Option<String>,
    /// Blitz.gg keystone, spell pair and skill order samples of the
    /// variant. `None` for other sources.
    pub options: Option<Arc<BuildOptions>>,
}

impl SourcedBuild {
    /// A user override.
    pub fn from_override(build: Build) -> SourcedBuild {
        SourcedBuild {
            build,
            late_items: Vec::new(),
            origin: BuildOrigin::Override,
            label: "Your build override".to_owned(),
            patch: None,
            name_tags: Vec::new(),
            fallback: None,
            options: None,
        }
    }

    /// A build from local statistics.
    pub fn from_local(build: Build, patch: Option<String>) -> SourcedBuild {
        let mut parts = vec![BuildOrigin::LocalStats.name().to_owned()];
        if build.games > 0 {
            parts.push(format!("{} games", format_count(u64::from(build.games))));
        }
        if let Some(patch) = &patch {
            parts.push(format!("patch {patch}"));
        }
        SourcedBuild {
            build,
            late_items: Vec::new(),
            origin: BuildOrigin::LocalStats,
            label: parts.join(" · "),
            patch,
            name_tags: Vec::new(),
            fallback: None,
            options: None,
        }
    }

    /// Converts a decoded Blitz.gg build. The rune page keeps rl-blitz's
    /// order, which is the LCU order (keystone, primary rows 1 to 3, the two
    /// secondary runes by row, then the offense, flex and defense shards).
    /// Boots that are part of the core path stay there and are not repeated
    /// as separate boots.
    pub fn from_blitz(b: &BlitzBuild) -> SourcedBuild {
        let boots = b.boots.filter(|id| !b.core_items.contains(id));
        let skill_max = b
            .skill_max_order
            .and_then(|order| {
                let skills = order.map(|s| Skill::from_slot(i32::from(s)));
                Some([skills[0]?, skills[1]?, skills[2]?])
            })
            .unwrap_or(Build::default().skill_max);
        let build = Build {
            runes: RunePage {
                primary_style: b.rune_page.primary_style,
                sub_style: b.rune_page.sub_style,
                perks: b.rune_page.perk_ids,
            },
            spells: b.summoner_spells,
            starting_items: b.starting_items.clone(),
            core_items: b.core_items.clone(),
            boots,
            situational_items: b.situational_items.clone(),
            skill_order: b
                .skill_order
                .iter()
                .filter_map(|&s| Skill::from_slot(i32::from(s)))
                .collect(),
            skill_max,
            games: u32::try_from(b.games).unwrap_or(u32::MAX),
            win_rate: b.win_rate,
        };
        let mut parts = vec![BuildOrigin::Blitz.name().to_owned()];
        match b.queue {
            Queue::RankedSolo => {
                if let Some(floor) = rank_floor_label(&b.rank_floor) {
                    parts.push(floor);
                }
            }
            Queue::Aram => parts.push("ARAM".to_owned()),
            Queue::Urf => parts.push("URF".to_owned()),
        }
        parts.push(format!("{} games", format_count(b.games)));
        if !b.patch.is_empty() {
            parts.push(format!("patch {}", b.patch));
        }
        SourcedBuild {
            build,
            late_items: b.late_items.clone(),
            origin: BuildOrigin::Blitz,
            label: parts.join(" · "),
            patch: (!b.patch.is_empty()).then(|| b.patch.clone()),
            name_tags: b.name_tags.clone(),
            fallback: None,
            options: None,
        }
    }

    /// A Blitz.gg variant with its keystone, spell and skill samples.
    pub fn from_page(page: &PageBuild) -> SourcedBuild {
        SourcedBuild {
            options: Some(Arc::new(page.options.clone())),
            ..SourcedBuild::from_blitz(&page.build)
        }
    }

    /// The build of one pro game: its runes, spells, items and skill order.
    /// Pro games list only six runes, so `shards` fills the three stat
    /// shards (zeros leave them empty, which the import planner rejects).
    /// See [`pro_items`] for how the purchases split into starting and
    /// core items.
    pub fn from_pro(
        m: &ProMatch,
        shards: [i64; 3],
        static_data: Option<&StaticData>,
    ) -> SourcedBuild {
        let mut perks = [0i64; 9];
        for (slot, &perk) in perks.iter_mut().zip(m.runes.iter().take(6)) {
            *slot = perk;
        }
        perks[6..].copy_from_slice(&shards);
        let skill_order = skills_from_slots(&m.skill_order);
        // Final items are in inventory order, not purchase order, so they
        // give no starting items.
        let (starting_items, core_items) = if m.build_path.is_empty() {
            (Vec::new(), pro_items(&m.items, static_data).1)
        } else {
            pro_items(&m.build_path, static_data)
        };
        let build = Build {
            runes: RunePage {
                primary_style: m.primary_tree,
                sub_style: m.secondary_tree,
                perks,
            },
            spells: [
                m.spells.first().copied().unwrap_or(0),
                m.spells.get(1).copied().unwrap_or(0),
            ],
            starting_items,
            core_items,
            boots: None,
            situational_items: Vec::new(),
            skill_max: max_order(&skill_order),
            skill_order,
            games: 0,
            win_rate: 0.,
        };
        let mut who = m.player.clone();
        if !m.team.is_empty() {
            who.push_str(&format!(" ({})", m.team));
        }
        let result = if m.win { "win" } else { "loss" };
        SourcedBuild {
            build,
            late_items: Vec::new(),
            origin: BuildOrigin::Blitz,
            label: format!(
                "Blitz.gg · pro game of {who} · {result}, {}/{}/{}",
                m.kills, m.deaths, m.assists
            ),
            patch: None,
            name_tags: Vec::new(),
            fallback: None,
            options: None,
        }
    }

    /// The variant name from its playstyle tags ("Crit / On-Hit"), `None`
    /// without tags.
    pub fn variant_name(&self) -> Option<String> {
        (!self.name_tags.is_empty()).then(|| self.name_tags.join(" / "))
    }
}

/// The gold every player starts a Summoner's Rift game with.
const STARTING_GOLD: i64 = 500;

/// Splits a pro game's purchases into starting items and core items.
///
/// Starting items are the starters and consumables bought before anything
/// else, duplicates kept (two Health Potions), up to the [`STARTING_GOLD`]
/// every player starts with, so a Control Ward bought on the first back is
/// not one. Core items are the completed
/// items and tier 2+ boots in purchase order, each listed once, so the
/// potions, wards and components bought later stay out. Without static
/// data, or when nothing in the path is completed, the core items are the
/// purchases each listed once.
pub fn pro_items(path: &[i64], static_data: Option<&StaticData>) -> (Vec<i64>, Vec<i64>) {
    let unique = |ids: &mut dyn Iterator<Item = i64>| -> Vec<i64> {
        let mut seen = std::collections::HashSet::new();
        ids.filter(|&id| id > 0 && seen.insert(id)).collect()
    };
    let Some(data) = static_data else {
        return (Vec::new(), unique(&mut path.iter().copied()));
    };
    let mut starting = Vec::new();
    let mut gold = 0;
    for &id in path {
        let Some(item) = data.item(id) else {
            break;
        };
        if item.has_tag("Trinket") {
            continue;
        }
        gold += item.gold.total;
        if !(item.is_starter() || item.has_tag("Consumable")) || gold > STARTING_GOLD {
            break;
        }
        starting.push(id);
    }
    let core = unique(
        &mut path
            .iter()
            .copied()
            .filter(|&id| data.is_completed(id) || data.is_boots(id)),
    );
    if core.is_empty() {
        return (starting, unique(&mut path.iter().copied()));
    }
    (starting, core)
}

/// The stat shards of `page` when each is valid for its row, else the
/// first shard of each row (adaptive force, adaptive force, health).
pub fn stat_shards_or_default(page: Option<&RunePage>) -> [i64; 3] {
    let shards = page.map(|p| [p.perks[6], p.perks[7], p.perks[8]]);
    match shards {
        Some(s)
            if STAT_SHARD_ROWS
                .iter()
                .zip(&s)
                .all(|(row, id)| row.contains(id)) =>
        {
            s
        }
        _ => STAT_SHARD_ROWS.map(|row| row[0]),
    }
}

/// Skills from Blitz.gg slot numbers (1 Q to 4 R). Other numbers are
/// skipped.
pub fn skills_from_slots(order: &[u8]) -> Vec<Skill> {
    order
        .iter()
        .filter_map(|&s| Skill::from_slot(i32::from(s)))
        .collect()
}

/// The order in which Q, W and E reach their last rank, from a level
/// order. Skills never maxed follow in the order they were last taken.
pub fn max_order(order: &[Skill]) -> [Skill; 3] {
    let mut counts = [0usize; 3];
    let mut maxed: Vec<Skill> = Vec::new();
    for &skill in order {
        let i = match skill {
            Skill::Q => 0,
            Skill::W => 1,
            Skill::E => 2,
            Skill::R => continue,
        };
        counts[i] += 1;
        if counts[i] == 5 {
            maxed.push(skill);
        }
    }
    let mut rest: Vec<(usize, Skill)> = [Skill::Q, Skill::W, Skill::E]
        .into_iter()
        .enumerate()
        .filter(|(_, s)| !maxed.contains(s))
        .map(|(i, s)| (counts[i], s))
        .collect();
    rest.sort_by_key(|r| std::cmp::Reverse(r.0));
    maxed.extend(rest.into_iter().map(|(_, s)| s));
    [maxed[0], maxed[1], maxed[2]]
}

/// `PLATINUM` as "Platinum+"; `ALL` and blank as `None`.
fn rank_floor_label(floor: &str) -> Option<String> {
    let floor = floor.trim();
    if floor.is_empty() || floor.eq_ignore_ascii_case("ALL") {
        return None;
    }
    let lower = floor.to_ascii_lowercase();
    let mut chars = lower.chars();
    let first = chars.next()?.to_ascii_uppercase();
    Some(format!("{first}{}+", chars.as_str()))
}

/// `12345` as "12,345".
pub fn format_count(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// The Data Dragon data rl-blitz needs to decode builds: rune rows from
/// `runesReforged.json` (row 0 is the keystone row), boots, item costs and
/// the exclusive item groups.
pub fn static_refs(data: &StaticData) -> StaticRefs {
    let mut rune_rows = RuneRows::new();
    for tree in &data.rune_trees {
        for (row, slot) in tree.slots.iter().enumerate() {
            let Ok(row) = u8::try_from(row) else {
                continue;
            };
            for rune in &slot.runes {
                rune_rows.insert(rune.id, tree.id, row);
            }
        }
    }
    StaticRefs {
        rune_rows,
        boot_ids: data
            .items
            .keys()
            .copied()
            .filter(|&id| data.item_is_boots(id))
            .collect(),
        item_gold: data
            .items
            .values()
            .map(|item| (item.id, item.gold.total))
            .collect(),
        exclusive_groups: exclusive_item_groups(data.items.values().map(|item| ItemInfo {
            id: item.id,
            description: &item.description,
            from: &item.from,
        })),
    }
}

/// The rl-blitz role for a stats role.
pub fn blitz_role(role: Role) -> rl_blitz::Role {
    match role {
        Role::Top => rl_blitz::Role::Top,
        Role::Jungle => rl_blitz::Role::Jungle,
        Role::Middle => rl_blitz::Role::Middle,
        Role::Bottom => rl_blitz::Role::Bottom,
        Role::Utility => rl_blitz::Role::Utility,
    }
}

/// The stats role for an rl-blitz role.
pub fn stats_role(role: rl_blitz::Role) -> Role {
    match role {
        rl_blitz::Role::Top => Role::Top,
        rl_blitz::Role::Jungle => Role::Jungle,
        rl_blitz::Role::Middle => Role::Middle,
        rl_blitz::Role::Bottom => Role::Bottom,
        rl_blitz::Role::Utility => Role::Utility,
    }
}

/// The Blitz.gg queue for a champ select: the queue id when rl-blitz knows
/// it (normals and flex use ranked solo data, 450 is ARAM, 1900 URF), else
/// by map: Howling Abyss is ARAM, and Summoner's Rift or a map not known
/// yet in a custom game (no queue id) uses ranked solo data. Other queues
/// (Arena, for example) have no Blitz.gg builds.
pub fn blitz_queue(queue_id: Option<i64>, map_id: i64) -> Option<Queue> {
    if let Some(queue) = queue_id.and_then(Queue::from_riot_queue_id) {
        return Some(queue);
    }
    match map_id {
        12 => Some(Queue::Aram),
        11 => Some(Queue::RankedSolo),
        0 if queue_id.is_none_or(|q| q <= 0) => Some(Queue::RankedSolo),
        _ => None,
    }
}

/// The sources to try for `source`, in order. Overrides always come first.
pub fn source_order(source: BuildSource) -> &'static [BuildOrigin] {
    match source {
        BuildSource::Blitz => &[
            BuildOrigin::Override,
            BuildOrigin::Blitz,
            BuildOrigin::LocalStats,
        ],
        BuildSource::LocalStats => &[BuildOrigin::Override, BuildOrigin::LocalStats],
        BuildSource::OverridesOnly => &[BuildOrigin::Override],
    }
}

/// Tries `attempt` for each origin in `order` and returns the first build
/// found, with a note for each later-preferred source (not overrides) that
/// failed or had no build. Sources after the first hit are not tried.
pub async fn first_build<T, F, Fut>(
    order: &[BuildOrigin],
    mut attempt: F,
) -> (Option<T>, Vec<String>)
where
    F: FnMut(BuildOrigin) -> Fut,
    Fut: Future<Output = Result<Option<T>, String>>,
{
    let mut notes = Vec::new();
    for &origin in order {
        match attempt(origin).await {
            Ok(Some(found)) => return (Some(found), notes),
            Ok(None) if origin == BuildOrigin::Override => {}
            Ok(None) => notes.push(format!("{}: no build for this pick.", origin.name())),
            Err(e) => notes.push(format!("{} is unavailable: {e}.", origin.name())),
        }
    }
    (None, notes)
}

/// Strong and weak matchups of a champion, from Blitz.gg.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Counters {
    /// Champion ids this champion does well against.
    pub strong_against: Vec<i64>,
    /// Champion ids this champion does poorly against.
    pub weak_against: Vec<i64>,
}

/// A role's tier list from Blitz.gg champion stats: the patch, the entries
/// best first, and each champion's counters.
///
/// Blitz.gg tiers 1 to 5 become grades S, A, B, C and D (rows without a tier
/// get D). The score orders by tier, then win rate, so "All" can merge
/// roles.
pub fn blitz_tier_list(
    rows: &[ChampionRoleStats],
    role: Role,
) -> (Option<String>, Vec<TierEntry>, HashMap<i64, Counters>) {
    let wanted = Some(blitz_role(role));
    let mut scored: Vec<(f64, &ChampionRoleStats)> = rows
        .iter()
        .filter(|r| r.role == wanted && r.games > 0)
        .map(|r| {
            let tier = r.tier.unwrap_or(6).clamp(1, 6);
            (f64::from(6 - tier) + r.win_rate, r)
        })
        .collect();
    scored.sort_by(|a, b| b.0.total_cmp(&a.0));
    let patch = scored.first().map(|(_, r)| r.patch.clone());
    let mut counters = HashMap::new();
    let entries = scored
        .into_iter()
        .enumerate()
        .map(|(i, (score, r))| {
            counters.insert(
                r.champion_id,
                Counters {
                    strong_against: r.strong_against.clone(),
                    weak_against: r.weak_against.clone(),
                },
            );
            let games = u32::try_from(r.games).unwrap_or(u32::MAX);
            TierEntry {
                rank: u32::try_from(i + 1).unwrap_or(u32::MAX),
                tier: blitz_grade(r.tier),
                score,
                stats: ChampionStats {
                    champion_id: r.champion_id,
                    role,
                    games,
                    wins: (f64::from(games) * r.win_rate.clamp(0.0, 1.0)).round() as u32,
                    win_rate: r.win_rate,
                    pick_rate: r.pick_rate,
                    ban_rate: r.ban_rate,
                },
            }
        })
        .collect();
    (patch, entries, counters)
}

/// The grade for a Blitz.gg tier (1 best).
pub fn blitz_grade(tier: Option<u8>) -> TierGrade {
    match tier {
        Some(1) => TierGrade::S,
        Some(2) => TierGrade::A,
        Some(3) => TierGrade::B,
        Some(4) => TierGrade::C,
        _ => TierGrade::D,
    }
}

/// Roles a champion has Blitz.gg stats for, in lane order. Roles with under
/// [`MIN_ROLE_SHARE`] of the champion's games are left out.
pub fn blitz_roles(rows: &[ChampionRoleStats]) -> Vec<Role> {
    Role::ALL
        .into_iter()
        .filter(|&role| {
            rows.iter().any(|r| {
                r.role == Some(blitz_role(role)) && r.games > 0 && r.role_share >= MIN_ROLE_SHARE
            })
        })
        .collect()
}

/// Smallest share of a champion's games for a role tab.
pub const MIN_ROLE_SHARE: f64 = 0.01;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn queues_map_by_id_then_map() {
        assert_eq!(blitz_queue(Some(420), 11), Some(Queue::RankedSolo));
        assert_eq!(blitz_queue(Some(400), 11), Some(Queue::RankedSolo));
        assert_eq!(blitz_queue(Some(450), 12), Some(Queue::Aram));
        assert_eq!(blitz_queue(Some(1900), 11), Some(Queue::Urf));
        // ARAM Clash and other Howling Abyss queues use ARAM data.
        assert_eq!(blitz_queue(Some(720), 12), Some(Queue::Aram));
        // Custom games on Summoner's Rift.
        assert_eq!(blitz_queue(Some(0), 11), Some(Queue::RankedSolo));
        assert_eq!(blitz_queue(None, 0), Some(Queue::RankedSolo));
        // Arena has no Blitz.gg builds.
        assert_eq!(blitz_queue(Some(1700), 30), None);
        assert_eq!(blitz_queue(Some(1700), 0), None);
    }

    #[test]
    fn rank_floors_read_well() {
        assert_eq!(rank_floor_label("PLATINUM").as_deref(), Some("Platinum+"));
        assert_eq!(rank_floor_label("MASTER").as_deref(), Some("Master+"));
        assert_eq!(rank_floor_label("ALL"), None);
        assert_eq!(rank_floor_label(""), None);
    }

    #[test]
    fn max_order_follows_the_fifth_point() {
        use Skill::{E, Q, R, W};
        let order = [Q, W, E, Q, Q, R, Q, E, Q, E, R, E, E, W, W, R, W, W];
        assert_eq!(max_order(&order), [Q, E, W]);
        assert_eq!(max_order(&[W, Q]), [Q, W, E]);
    }

    fn pro_match() -> ProMatch {
        ProMatch {
            player: "Player One".into(),
            team: "TST".into(),
            region: "EUW1".into(),
            timestamp_ms: 0,
            duration_secs: 1800,
            win: true,
            kills: 7,
            deaths: 2,
            assists: 9,
            champion_id: 103,
            opponent_id: 7,
            lane: "MIDDLE".into(),
            items: vec![3020, 6655, 3340],
            runes: vec![8112, 8139, 8138, 8135, 8226, 8210],
            primary_tree: 8100,
            secondary_tree: 8200,
            spells: vec![4, 14],
            build_path: vec![1056, 6655, 3020],
            skill_order: vec![1, 3, 2, 1, 1, 4, 1, 3, 1, 3, 4, 3, 3, 2, 2, 4, 2, 2],
        }
    }

    #[test]
    fn pro_build_takes_the_shards_it_is_given() {
        let shards = [5005, 5008, 5001];
        let b = SourcedBuild::from_pro(&pro_match(), shards, None);
        assert_eq!(
            b.build.runes.perks,
            [8112, 8139, 8138, 8135, 8226, 8210, 5005, 5008, 5001]
        );
        assert_eq!(
            (b.build.runes.primary_style, b.build.runes.sub_style),
            (8100, 8200)
        );
        assert_eq!(b.build.spells, [4, 14]);
        assert_eq!(b.build.core_items, [1056, 6655, 3020]);
        assert_eq!(b.build.skill_max, [Skill::Q, Skill::E, Skill::W]);
        assert_eq!(b.origin, BuildOrigin::Blitz);
        assert!(b.label.contains("Player One (TST)"), "{}", b.label);
        assert!(crate::planner::validate_rune_page(&b.build.runes, None).is_ok());
        // Without a build path the final items are used.
        let mut m = pro_match();
        m.build_path.clear();
        assert_eq!(
            SourcedBuild::from_pro(&m, shards, None).build.core_items,
            [3020, 6655, 3340]
        );
    }

    #[test]
    fn stat_shards_fall_back_per_page() {
        let page = |shards: [i64; 3]| RunePage {
            primary_style: 8100,
            sub_style: 8200,
            perks: [1, 2, 3, 4, 5, 6, shards[0], shards[1], shards[2]],
        };
        assert_eq!(
            stat_shards_or_default(Some(&page([5007, 5010, 5013]))),
            [5007, 5010, 5013]
        );
        // A shard in the wrong row, an empty page or none: the defaults.
        assert_eq!(
            stat_shards_or_default(Some(&page([5011, 5008, 5008]))),
            [5008, 5008, 5011]
        );
        assert_eq!(
            stat_shards_or_default(Some(&page([0, 0, 0]))),
            [5008, 5008, 5011]
        );
        assert_eq!(stat_shards_or_default(None), [5008, 5008, 5011]);
    }

    #[test]
    fn counts_group_thousands() {
        assert_eq!(format_count(47_363), "47,363");
        assert_eq!(format_count(999), "999");
    }

    fn stats(
        champion_id: i64,
        role: rl_blitz::Role,
        tier: Option<u8>,
        wr: f64,
    ) -> ChampionRoleStats {
        ChampionRoleStats {
            champion_id,
            role: Some(role),
            patch: "16.23".into(),
            games: 1000,
            win_rate: wr,
            pick_rate: 0.05,
            ban_rate: 0.01,
            tier,
            role_share: 0.9,
            is_most_popular_role: true,
            total_games: 1_000_000,
            strong_against: vec![1],
            weak_against: vec![2, 3],
        }
    }

    #[test]
    fn tier_list_orders_by_tier_then_win_rate() {
        let rows = vec![
            stats(10, rl_blitz::Role::Middle, Some(2), 0.55),
            stats(11, rl_blitz::Role::Middle, Some(1), 0.49),
            stats(12, rl_blitz::Role::Middle, Some(1), 0.52),
            stats(13, rl_blitz::Role::Top, Some(1), 0.60),
            stats(14, rl_blitz::Role::Middle, None, 0.70),
        ];
        let (patch, entries, counters) = blitz_tier_list(&rows, Role::Middle);
        assert_eq!(patch.as_deref(), Some("16.23"));
        let ids: Vec<i64> = entries.iter().map(|e| e.stats.champion_id).collect();
        assert_eq!(ids, [12, 11, 10, 14]);
        assert_eq!(
            entries.iter().map(|e| e.rank).collect::<Vec<_>>(),
            [1, 2, 3, 4]
        );
        assert_eq!(entries[0].tier, TierGrade::S);
        assert_eq!(entries[2].tier, TierGrade::A);
        assert_eq!(entries[3].tier, TierGrade::D);
        assert_eq!(entries[0].stats.wins, 520);
        assert_eq!(entries[0].stats.role, Role::Middle);
        assert_eq!(counters[&12].weak_against, [2, 3]);
        assert!(!counters.contains_key(&13));
    }

    #[test]
    fn roles_skip_rare_ones() {
        let mut rare = stats(10, rl_blitz::Role::Utility, Some(3), 0.5);
        rare.role_share = 0.002;
        let rows = vec![
            stats(10, rl_blitz::Role::Middle, Some(2), 0.5),
            stats(10, rl_blitz::Role::Top, Some(2), 0.5),
            rare,
        ];
        assert_eq!(blitz_roles(&rows), [Role::Top, Role::Middle]);
    }
}
