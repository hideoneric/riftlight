//! Pure planning logic for champ select: which champion and role the local
//! player has, and what to import (rune page, item set, summoner spells).
//!
//! Nothing here does I/O. The runtime gathers the inputs (session, build,
//! current rune pages and item sets), calls [`plan_import`], and carries out
//! the returned [`ImportPlan`].

use rl_ddragon::{STAT_SHARD_ROWS, StaticData};
use rl_lcu::models::{
    ActionType, ChampSelectPlayer, ChampSelectSession, ItemSet, ItemSetBlock, ItemSetItem,
    ItemSets, NewPerkPage, PerkInventory, PerkPage,
};
use rl_stats::{Build, Role, RunePage, Skill};

use crate::settings::{FlashKey, Settings};

/// Summoner spell key of Flash.
pub const FLASH: i64 = 4;

/// Summoner's Rift map id.
pub const SUMMONERS_RIFT: i64 = 11;

/// Howling Abyss (ARAM) map id.
pub const HOWLING_ABYSS: i64 = 12;

/// Every item set Riftlight writes has a `uid` starting with this. Sets
/// without it belong to the user and are never touched.
pub const ITEM_SET_UID_PREFIX: &str = "riftlight-";

/// Consumables added to every item set, in shop order: Health Potion,
/// Control Ward, Elixir of Iron, Elixir of Sorcery, Elixir of Wrath
/// (ids checked against Data Dragon 16.23.1 `item.json`). Items that are not
/// sold on the game's map are dropped when static data is available.
pub const CONSUMABLES: [i64; 5] = [2003, 2055, 2138, 2139, 2140];

/// Maps an LCU `assignedPosition` (`top`, `jungle`, `middle`, `bottom`,
/// `utility`) to a stats role. Empty and unknown values give `None`.
pub fn position_role(position: &str) -> Option<Role> {
    match position.trim().to_ascii_lowercase().as_str() {
        "top" => Some(Role::Top),
        "jungle" => Some(Role::Jungle),
        "middle" | "mid" => Some(Role::Middle),
        "bottom" | "bot" => Some(Role::Bottom),
        "utility" | "support" => Some(Role::Utility),
        _ => None,
    }
}

/// Short display name of a role: Top, Jungle, Mid, Bot, Support.
pub fn role_label(role: Role) -> &'static str {
    match role {
        Role::Top => "Top",
        Role::Jungle => "Jungle",
        Role::Middle => "Mid",
        Role::Bottom => "Bot",
        Role::Utility => "Support",
    }
}

/// Whether champ select shows who this player is. The game hides some
/// players on purpose (the enemy team in ranked, teammates in some queues)
/// and then sends an empty name, sometimes with a PUUID. Riot's policy
/// forbids identifying or analyzing hidden players, so Riftlight looks up
/// rank, recent games and masteries only for visible players.
pub fn player_visible(player: &ChampSelectPlayer) -> bool {
    !player.puuid.is_empty() && !player.game_name.is_empty()
}

/// PUUIDs of the visible players of both teams, the only ones Riftlight
/// may look up. See [`player_visible`].
pub fn visible_puuids(session: &ChampSelectSession) -> impl Iterator<Item = &str> {
    session
        .my_team
        .iter()
        .chain(&session.their_team)
        .filter(|p| player_visible(p))
        .map(|p| p.puuid.as_str())
}

/// A player's champion as champ select shows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ChampionChoice {
    /// Champion key, 0 when none is picked or hovered.
    pub champion_id: i64,
    /// True when the pick is final: the pick action is completed, or the mode
    /// has no pick actions for this player and assigns champions (ARAM).
    pub locked: bool,
}

/// The champion of a champ select player.
///
/// A completed pick action marks the pick as locked. The champion then comes
/// from the cell's `championId`, which follows champ select trades while the
/// action keeps the champion first picked; the action's champion is used only
/// while the cell still shows 0. Without a completed pick, `championId` is
/// the current hover, and `championPickIntent` the hover before the player's
/// turn.
pub fn champion_choice(session: &ChampSelectSession, player: &ChampSelectPlayer) -> ChampionChoice {
    let mut has_pick_action = false;
    for action in session.all_actions() {
        if action.actor_cell_id != player.cell_id || action.kind != ActionType::Pick {
            continue;
        }
        has_pick_action = true;
        if action.completed && action.champion_id > 0 {
            let champion_id = if player.champion_id > 0 {
                player.champion_id
            } else {
                action.champion_id
            };
            return ChampionChoice {
                champion_id,
                locked: true,
            };
        }
    }
    if player.champion_id > 0 {
        // Modes without pick actions (ARAM, all random) assign the champion.
        return ChampionChoice {
            champion_id: player.champion_id,
            locked: !has_pick_action,
        };
    }
    if player.champion_pick_intent > 0 {
        return ChampionChoice {
            champion_id: player.champion_pick_intent,
            locked: false,
        };
    }
    ChampionChoice::default()
}

/// The local player's cell, champion and assigned role.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MyPick {
    /// Local cell id.
    pub cell_id: i64,
    /// Champion key (never 0).
    pub champion_id: i64,
    /// See [`ChampionChoice::locked`].
    pub locked: bool,
    /// Position from `assignedPosition`. `None` in blind pick, ARAM and
    /// custom games.
    pub assigned_role: Option<Role>,
}

/// The local player's pick, or `None` when they have neither picked nor
/// hovered a champion (or are spectating).
pub fn my_pick(session: &ChampSelectSession) -> Option<MyPick> {
    if session.is_spectating {
        return None;
    }
    let me = session.local_player()?;
    let choice = champion_choice(session, me);
    (choice.champion_id > 0).then(|| MyPick {
        cell_id: me.cell_id,
        champion_id: choice.champion_id,
        locked: choice.locked,
        assigned_role: position_role(&me.assigned_position),
    })
}

/// The role to use: the assigned one, else the role with the most games in
/// `games_by_role` (ties go to the earlier role in [`Role::ALL`]), else
/// `None` when there are no games.
pub fn resolve_role(assigned: Option<Role>, games_by_role: &[(Role, u32)]) -> Option<Role> {
    if assigned.is_some() {
        return assigned;
    }
    let mut best: Option<(Role, u32)> = None;
    for role in Role::ALL {
        let games = games_by_role
            .iter()
            .filter(|(r, _)| *r == role)
            .map(|(_, g)| *g)
            .sum::<u32>();
        if games > 0 && best.is_none_or(|(_, g)| games > g) {
            best = Some((role, games));
        }
    }
    best.map(|(role, _)| role)
}

/// Orders a spell pair so Flash lands on the configured key. Pairs without
/// Flash keep their order.
pub fn order_spells(spells: [i64; 2], flash_key: FlashKey) -> (i64, i64) {
    let [a, b] = spells;
    let other = match (a == FLASH, b == FLASH) {
        (true, false) => b,
        (false, true) => a,
        _ => return (a, b),
    };
    match flash_key {
        FlashKey::D => (FLASH, other),
        FlashKey::F => (other, FLASH),
    }
}

/// Where a new rune page goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PageSlot {
    /// A free slot exists; just create the page.
    Create,
    /// Overwrite this page in place.
    Replace(i64),
    /// Every slot is taken by the user's own pages.
    NoFreePage,
}

/// True when the account cannot create another custom page.
///
/// Uses the client's `canAddCustomPage` when present, else compares the
/// number of deletable pages with `ownedPageCount`. Without an inventory the
/// pages are assumed not full (creating then fails loudly if they are).
pub fn pages_full(pages: &[PerkPage], inventory: Option<&PerkInventory>) -> bool {
    let Some(inv) = inventory else {
        return false;
    };
    match inv.can_add_custom_page {
        Some(can_add) => !can_add,
        None => {
            let custom = pages.iter().filter(|p| p.is_deletable).count() as u64;
            inv.owned_page_count > 0 && custom >= inv.owned_page_count
        }
    }
}

/// Chooses where to put a Riftlight rune page.
///
/// 1. An existing editable, deletable page whose name starts with `prefix`
///    is replaced (the selected one if several, else the newest).
/// 2. Otherwise, if a slot is free, a page is created.
/// 3. Otherwise the selected page is replaced, but only when
///    `replace_selected_when_full` is set and that page is deletable.
/// 4. Otherwise there is no free page.
pub fn choose_page_slot(
    pages: &[PerkPage],
    inventory: Option<&PerkInventory>,
    prefix: &str,
    replace_selected_when_full: bool,
) -> PageSlot {
    let ours = pages
        .iter()
        .filter(|p| {
            p.is_deletable && p.is_editable && !prefix.is_empty() && p.name.starts_with(prefix)
        })
        .max_by_key(|p| (p.current, p.last_modified));
    if let Some(page) = ours {
        return PageSlot::Replace(page.id);
    }
    if !pages_full(pages, inventory) {
        return PageSlot::Create;
    }
    if replace_selected_when_full
        && let Some(page) = pages
            .iter()
            .find(|p| p.current && p.is_deletable && p.is_editable)
    {
        return PageSlot::Replace(page.id);
    }
    PageSlot::NoFreePage
}

/// Checks a rune page before sending it to the client: two different trees,
/// nine non-zero perks, one stat shard per row of [`STAT_SHARD_ROWS`] and,
/// with static data, four runes from the primary tree and two from the
/// secondary tree.
pub fn validate_rune_page(page: &RunePage, static_data: Option<&StaticData>) -> Result<(), String> {
    if page.primary_style <= 0 || page.sub_style <= 0 {
        return Err("the build has no rune trees".into());
    }
    if page.primary_style == page.sub_style {
        return Err("the build's primary and secondary rune trees are the same".into());
    }
    if page.perks.iter().any(|&p| p <= 0) {
        return Err("the build's rune page is incomplete".into());
    }
    for (row, &shard) in STAT_SHARD_ROWS.iter().zip(&page.perks[6..]) {
        if !row.contains(&shard) {
            return Err(format!(
                "stat shard {shard} is in the wrong row of the build"
            ));
        }
    }
    let Some(data) = static_data else {
        return Ok(());
    };
    for (i, &perk) in page.perks[..6].iter().enumerate() {
        let Some(rune) = data.rune(perk) else {
            return Err(format!("unknown rune {perk} in the build"));
        };
        let expected_tree = if i < 4 {
            page.primary_style
        } else {
            page.sub_style
        };
        // Primary runes fill rows 0..=3 in order; secondary runes come from
        // two different non-keystone rows (checked below).
        let slot_ok = i >= 4 || rune.slot == Some(i);
        if rune.tree_id != Some(expected_tree) || !slot_ok {
            return Err(format!("rune {perk} is in the wrong slot of the build"));
        }
    }
    let secondary_rows = [page.perks[4], page.perks[5]].map(|p| data.rune(p).and_then(|r| r.slot));
    if secondary_rows
        .iter()
        .any(|row| matches!(row, None | Some(0)))
        || secondary_rows[0] == secondary_rows[1]
    {
        return Err("the build's secondary runes are not from two different rows".into());
    }
    Ok(())
}

/// Checks a spell pair: two different known spells that work in
/// `game_mode` (when static data and a mode are given).
fn validate_spells(
    spells: [i64; 2],
    game_mode: &str,
    static_data: Option<&StaticData>,
) -> Result<(), String> {
    if spells.iter().any(|&s| s <= 0) {
        return Err("the build has no summoner spells".into());
    }
    if spells[0] == spells[1] {
        return Err("the build lists the same summoner spell twice".into());
    }
    if let Some(data) = static_data {
        for id in spells {
            let Some(spell) = data.summoner_spell(id) else {
                return Err(format!("unknown summoner spell {id} in the build"));
            };
            if !game_mode.is_empty() && !spell.modes.iter().any(|m| m == game_mode) {
                return Err(format!("{} is not available in {game_mode}", spell.name));
            }
        }
    }
    Ok(())
}

/// The display name of the rune page and item set:
/// `"<prefix> <Champion> <Role>"`, with `ARAM` as the role on Howling Abyss
/// and no role when it is unknown.
pub fn import_title(prefix: &str, champion_name: &str, role: Option<Role>, map_id: i64) -> String {
    let label = if map_id == HOWLING_ABYSS {
        Some("ARAM")
    } else {
        role.map(role_label)
    };
    match label {
        Some(label) => format!("{prefix} {champion_name} {label}"),
        None => format!("{prefix} {champion_name}"),
    }
}

/// Item set uid for a champion.
pub fn item_set_uid(champion_id: i64) -> String {
    format!("{ITEM_SET_UID_PREFIX}{champion_id}")
}

/// Champion key of Aphelios. His Q, W and E points buy stats instead of
/// ranking abilities.
pub const APHELIOS: i64 = 523;

/// Champion key of Udyr. His R is a basic ability with six ranks, like Q, W
/// and E.
pub const UDYR: i64 = 77;

/// Points an ability needs before the max order counts as known. Abilities
/// have five ranks (six for Udyr, Aphelios and a few others), so a sample
/// where nothing reached five points has no max order yet.
const MAXED_POINTS: usize = 5;

/// The skill order line of an item set: the skills of the first three
/// levels and the max order, for example `"Start Q W E, max Q > E > W"`.
///
/// The max order is shown only when an ability reached five points in
/// `build.skill_order`. R is left out of it, except for Udyr, whose four
/// basic abilities are ranked by points taken, leaving out those with none.
/// Aphelios' points name the stat they buy: Q is attack damage, W attack
/// speed and E lethality (`"Points AD, AS, AD; max AD > AS > Lethality"`).
/// `None` when the build has no skill order.
pub fn skill_order_label(champion_id: i64, build: &Build) -> Option<String> {
    let order = &build.skill_order;
    if order.is_empty() {
        return None;
    }
    let points = |skill: Skill| order.iter().filter(|&&s| s == skill).count();
    let max: Vec<Skill> = if champion_id == UDYR {
        max_by_points(order)
    } else {
        build.skill_max.to_vec()
    };
    let max_known = max.iter().any(|&s| points(s) >= MAXED_POINTS);
    let first = order.iter().take(3).copied();
    let (start, start_sep, name): (&str, &str, fn(Skill) -> &'static str) =
        if champion_id == APHELIOS {
            ("Points", ", ", aphelios_stat)
        } else {
            ("Start", " ", skill_letter)
        };
    let first: Vec<&str> = first.map(name).collect();
    let mut label = format!("{start} {}", first.join(start_sep));
    if max_known {
        let max: Vec<&str> = max.into_iter().map(name).collect();
        let sep = if champion_id == APHELIOS { ";" } else { "," };
        label.push_str(&format!("{sep} max {}", max.join(" > ")));
    }
    Some(label)
}

fn skill_letter(skill: Skill) -> &'static str {
    match skill {
        Skill::Q => "Q",
        Skill::W => "W",
        Skill::E => "E",
        Skill::R => "R",
    }
}

/// The stat an Aphelios skill point buys.
fn aphelios_stat(skill: Skill) -> &'static str {
    match skill {
        Skill::Q => "AD",
        Skill::W => "AS",
        Skill::E => "Lethality",
        Skill::R => "R",
    }
}

/// Q, W, E and R by points taken, most first, without those never taken.
/// Ties go to the skill that got its last point earlier, which is the one
/// maxed first.
fn max_by_points(order: &[Skill]) -> Vec<Skill> {
    let mut skills: Vec<(Skill, usize, usize)> = [Skill::Q, Skill::W, Skill::E, Skill::R]
        .into_iter()
        .filter_map(|skill| {
            let last = order.iter().rposition(|&s| s == skill)?;
            let points = order.iter().filter(|&&s| s == skill).count();
            Some((skill, points, last))
        })
        .collect();
    skills.sort_by_key(|&(_, points, last)| (std::cmp::Reverse(points), last));
    skills.into_iter().map(|(skill, _, _)| skill).collect()
}

/// Builds the item set for a build: Starting items, Core build, Boots,
/// Late items, Situational and Consumables blocks. An item appears in the
/// first of the Core, Boots, Late and Situational blocks that lists it.
/// Empty blocks are left out, and with static data, unknown items and items
/// not sold on the map are dropped. The first block's title ends with the
/// [`skill_order_label`], since the shop shows nothing but block titles and
/// items. `None` when the build has no items at all.
pub fn build_item_set(
    champion_id: i64,
    title: &str,
    map_id: i64,
    build: &Build,
    late_items: &[i64],
    static_data: Option<&StaticData>,
) -> Option<ItemSet> {
    let usable = |id: i64| -> bool {
        if id <= 0 {
            return false;
        }
        let Some(data) = static_data else {
            return true;
        };
        let Some(item) = data.item(id) else {
            return false;
        };
        match u32::try_from(map_id) {
            Ok(map) if map_id == SUMMONERS_RIFT || map_id == HOWLING_ABYSS => item.on_map(map),
            _ => true,
        }
    };

    let starting = counted(build.starting_items.iter().copied().filter(|&i| usable(i)));
    let core: Vec<i64> = unique(build.core_items.iter().copied().filter(|&i| usable(i)));
    let boots: Vec<i64> = build
        .boots
        .into_iter()
        .filter(|&i| usable(i) && !core.contains(&i))
        .collect();
    let late: Vec<i64> = unique(
        late_items
            .iter()
            .copied()
            .filter(|&i| usable(i) && !core.contains(&i) && !boots.contains(&i)),
    );
    let situational: Vec<i64> =
        unique(build.situational_items.iter().copied().filter(|&i| {
            usable(i) && !core.contains(&i) && !boots.contains(&i) && !late.contains(&i)
        }));
    if starting.is_empty()
        && core.is_empty()
        && boots.is_empty()
        && late.is_empty()
        && situational.is_empty()
    {
        return None;
    }
    let consumables = counted(CONSUMABLES.into_iter().filter(|&i| usable(i)));

    let mut blocks: Vec<ItemSetBlock> = [
        ("Starting items", starting),
        ("Core build", counted(core.into_iter())),
        ("Boots", counted(boots.into_iter())),
        ("Late items", counted(late.into_iter())),
        ("Situational", counted(situational.into_iter())),
        ("Consumables", consumables),
    ]
    .into_iter()
    .filter(|(_, items)| !items.is_empty())
    .map(|(name, items)| ItemSetBlock {
        kind: name.to_owned(),
        items,
        ..ItemSetBlock::default()
    })
    .collect();
    if let (Some(block), Some(skills)) = (blocks.first_mut(), skill_order_label(champion_id, build))
    {
        block.kind = format!("{} | {skills}", block.kind);
    }

    let associated_maps = if map_id == SUMMONERS_RIFT || map_id == HOWLING_ABYSS {
        vec![map_id]
    } else {
        Vec::new()
    };
    Some(ItemSet {
        uid: item_set_uid(champion_id),
        title: title.to_owned(),
        associated_champions: vec![champion_id],
        associated_maps,
        blocks,
        ..ItemSet::default()
    })
}

/// Item ids in first-seen order with duplicates merged into `count`.
fn counted(ids: impl Iterator<Item = i64>) -> Vec<ItemSetItem> {
    let mut out: Vec<ItemSetItem> = Vec::new();
    for id in ids {
        let id = id.to_string();
        match out.iter_mut().find(|i| i.id == id) {
            Some(item) => item.count += 1,
            None => out.push(ItemSetItem { id, count: 1 }),
        }
    }
    out
}

fn unique(ids: impl Iterator<Item = i64>) -> Vec<i64> {
    let mut out = Vec::new();
    for id in ids {
        if !out.contains(&id) {
            out.push(id);
        }
    }
    out
}

/// Puts `new` first in `existing`, removing older Riftlight sets (uid
/// starting with [`ITEM_SET_UID_PREFIX`]) for the same champion. Every other
/// set, including the user's sets for that champion, is kept as is.
pub fn merge_item_sets(existing: &ItemSets, new: ItemSet) -> ItemSets {
    let mut merged = existing.clone();
    merged.item_sets.retain(|set| {
        let ours = set.uid.starts_with(ITEM_SET_UID_PREFIX);
        let same_champion = set
            .associated_champions
            .iter()
            .any(|c| new.associated_champions.contains(c));
        !(ours && same_champion)
    });
    merged.item_sets.insert(0, new);
    merged
}

/// Which parts of a build to import.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ImportParts {
    /// Rune page.
    pub runes: bool,
    /// Item set.
    pub items: bool,
    /// Summoner spells.
    pub spells: bool,
}

impl ImportParts {
    /// Everything, for a manual import.
    pub const ALL: ImportParts = ImportParts {
        runes: true,
        items: true,
        spells: true,
    };

    /// The automatic import toggles from settings.
    pub fn from_settings(settings: &Settings) -> ImportParts {
        ImportParts {
            runes: settings.auto_import_runes,
            items: settings.auto_import_items,
            spells: settings.auto_import_spells,
        }
    }

    /// True when nothing is enabled.
    pub fn is_empty(self) -> bool {
        !(self.runes || self.items || self.spells)
    }
}

/// Everything [`plan_import`] needs.
#[derive(Debug, Clone, Copy)]
pub struct PlanInput<'a> {
    /// Champion key.
    pub champion_id: i64,
    /// Champion display name for titles.
    pub champion_name: &'a str,
    /// Role the build is for.
    pub role: Option<Role>,
    /// Map id from the gameflow session (11 Summoner's Rift, 12 ARAM, 0
    /// unknown).
    pub map_id: i64,
    /// Game mode from the gameflow session (`CLASSIC`, `ARAM`, empty when
    /// unknown). Used to drop spells the mode does not allow.
    pub game_mode: &'a str,
    /// The build to import.
    pub build: &'a Build,
    /// Items bought after the core (Blitz.gg builds), for the Late items
    /// block. Empty for other sources.
    pub late_items: &'a [i64],
    /// Settings (prefix, flash key, page replacement rule).
    pub settings: &'a Settings,
    /// Parts to import.
    pub parts: ImportParts,
    /// Static data for validation, when loaded.
    pub static_data: Option<&'a StaticData>,
    /// The client's current rune pages.
    pub perk_pages: &'a [PerkPage],
    /// The client's rune page limits, when known.
    pub perk_inventory: Option<&'a PerkInventory>,
}

/// What to change in the client.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ImportPlan {
    /// Champion the plan is for.
    pub champion_id: i64,
    /// Role the build is for.
    pub role: Option<Role>,
    /// Rune page to write and select.
    pub rune_page: Option<NewPerkPage>,
    /// Existing page to overwrite with `rune_page`. `None` creates a page.
    pub page_to_replace: Option<i64>,
    /// Item set to merge into the summoner's sets with [`merge_item_sets`].
    pub item_set: Option<ItemSet>,
    /// Summoner spells for D and F.
    pub spells: Option<(i64, i64)>,
    /// Parts that were requested but skipped, with the reason.
    pub warnings: Vec<String>,
}

impl ImportPlan {
    /// True when the plan changes nothing.
    pub fn is_empty(&self) -> bool {
        self.rune_page.is_none() && self.item_set.is_none() && self.spells.is_none()
    }
}

/// Plans an import of `input.build`.
pub fn plan_import(input: &PlanInput<'_>) -> ImportPlan {
    let PlanInput {
        champion_id,
        champion_name,
        role,
        map_id,
        game_mode,
        build,
        late_items,
        settings,
        parts,
        static_data,
        perk_pages,
        perk_inventory,
    } = *input;
    let prefix = settings.page_prefix();
    let title = import_title(prefix, champion_name, role, map_id);
    let mut plan = ImportPlan {
        champion_id,
        role,
        ..ImportPlan::default()
    };

    if parts.runes {
        match validate_rune_page(&build.runes, static_data) {
            Err(reason) => plan.warnings.push(format!("Runes skipped: {reason}.")),
            Ok(()) => {
                let slot = choose_page_slot(
                    perk_pages,
                    perk_inventory,
                    prefix,
                    settings.replace_selected_page_when_full,
                );
                let page = NewPerkPage {
                    name: title.clone(),
                    primary_style_id: build.runes.primary_style,
                    sub_style_id: build.runes.sub_style,
                    selected_perk_ids: build.runes.perks.to_vec(),
                    current: true,
                };
                match slot {
                    PageSlot::Create => plan.rune_page = Some(page),
                    PageSlot::Replace(id) => {
                        plan.rune_page = Some(page);
                        plan.page_to_replace = Some(id);
                    }
                    PageSlot::NoFreePage => plan.warnings.push(
                        "Runes skipped: no free rune page. Delete a page, or allow \
                         replacing the selected page in settings."
                            .into(),
                    ),
                }
            }
        }
    }

    if parts.spells {
        match validate_spells(build.spells, game_mode, static_data) {
            Ok(()) => plan.spells = Some(order_spells(build.spells, settings.flash_key)),
            Err(reason) => plan.warnings.push(format!("Spells skipped: {reason}.")),
        }
    }

    if parts.items {
        match build_item_set(champion_id, &title, map_id, build, late_items, static_data) {
            Some(set) => plan.item_set = Some(set),
            None => plan
                .warnings
                .push("Item set skipped: the build has no items.".into()),
        }
    }

    plan
}

/// Identifies an import so repeated champ select updates do not import the
/// same build again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportKey {
    /// Champion key.
    pub champion_id: i64,
    /// Role of the build.
    pub role: Option<Role>,
    /// Map id.
    pub map_id: i64,
    /// Parts requested.
    pub parts: ImportParts,
    /// Flash key setting at the time.
    pub flash_key: FlashKey,
    /// Prefix setting at the time.
    pub prefix: String,
    /// The build, serialized (builds hold floats, so they are not `Eq`).
    pub build: String,
}

impl ImportKey {
    /// The key for importing `build` with these settings.
    pub fn new(
        champion_id: i64,
        role: Option<Role>,
        map_id: i64,
        parts: ImportParts,
        settings: &Settings,
        build: &Build,
    ) -> ImportKey {
        ImportKey {
            champion_id,
            role,
            map_id,
            parts,
            flash_key: settings.flash_key,
            prefix: settings.page_prefix().to_owned(),
            build: serde_json::to_string(build).unwrap_or_default(),
        }
    }
}

/// Remembers the last automatic import of a champ select.
#[derive(Debug, Clone, Default)]
pub struct ImportDeduper {
    last: Option<ImportKey>,
}

impl ImportDeduper {
    /// Records `key` and returns `true` when it differs from the last one.
    pub fn should_import(&mut self, key: ImportKey) -> bool {
        if self.last.as_ref() == Some(&key) {
            return false;
        }
        self.last = Some(key);
        true
    }

    /// Forgets the last import (when champ select ends).
    pub fn reset(&mut self) {
        self.last = None;
    }
}

/// Banned champions of each team: `bans.myTeamBans` / `theirTeamBans` when
/// the client fills them, else the completed ban actions. Zero (no ban) is
/// left out.
pub fn team_bans(session: &ChampSelectSession) -> (Vec<i64>, Vec<i64>) {
    let mine: Vec<i64> = session
        .bans
        .my_team_bans
        .iter()
        .copied()
        .filter(|&c| c > 0)
        .collect();
    let theirs: Vec<i64> = session
        .bans
        .their_team_bans
        .iter()
        .copied()
        .filter(|&c| c > 0)
        .collect();
    if !mine.is_empty() || !theirs.is_empty() {
        return (mine, theirs);
    }
    let mut mine = Vec::new();
    let mut theirs = Vec::new();
    for action in session.all_actions() {
        if action.kind == ActionType::Ban && action.completed && action.champion_id > 0 {
            if action.is_ally_action {
                mine.push(action.champion_id);
            } else {
                theirs.push(action.champion_id);
            }
        }
    }
    (mine, theirs)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn positions_map_to_roles() {
        assert_eq!(position_role("top"), Some(Role::Top));
        assert_eq!(position_role("jungle"), Some(Role::Jungle));
        assert_eq!(position_role("middle"), Some(Role::Middle));
        assert_eq!(position_role("bottom"), Some(Role::Bottom));
        assert_eq!(position_role("utility"), Some(Role::Utility));
        assert_eq!(position_role("UTILITY"), Some(Role::Utility));
        assert_eq!(position_role(""), None);
        assert_eq!(position_role("fill"), None);
    }

    #[test]
    fn counted_merges_duplicates() {
        let items = counted([1055, 2003, 2003].into_iter());
        assert_eq!(
            items,
            vec![
                ItemSetItem {
                    id: "1055".into(),
                    count: 1
                },
                ItemSetItem {
                    id: "2003".into(),
                    count: 2
                },
            ]
        );
    }
}
