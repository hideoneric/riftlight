//! Import planner tests against champ select fixtures and trimmed Data
//! Dragon 16.23.1 files.

use rl_engine::lcu::models::{
    ChampSelectSession, ItemSet, ItemSetBlock, ItemSetItem, ItemSets, PerkInventory, PerkPage,
};
use rl_engine::planner::{
    APHELIOS, CONSUMABLES, ChampionChoice, ImportDeduper, ImportKey, ImportParts, PageSlot,
    PlanInput, UDYR, champion_choice, choose_page_slot, import_title, item_set_uid,
    merge_item_sets, my_pick, order_spells, pages_full, plan_import, player_visible, resolve_role,
    skill_order_label, team_bans, validate_rune_page, visible_puuids,
};
use rl_engine::settings::{FlashKey, Settings};
use rl_engine::stats::{Build, Role, RunePage, Skill};
use rl_engine::{
    MemberRank, RankView, SourcedBuild, ddragon::StaticData, events::ChampSelectView,
    events::PlayerCache,
};

fn fixture(name: &str) -> String {
    let path = format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {path}: {e}"))
}

fn session(name: &str) -> ChampSelectSession {
    serde_json::from_str(&fixture(name)).expect("session fixture")
}

fn static_data() -> StaticData {
    StaticData::from_json(
        "16.23.1",
        fixture("champion.json").as_bytes(),
        fixture("item.json").as_bytes(),
        fixture("runesReforged.json").as_bytes(),
        fixture("summoner.json").as_bytes(),
    )
    .expect("static data")
}

/// Electrocute page: Domination primary, Precision secondary, shards.
fn runes() -> RunePage {
    RunePage {
        primary_style: 8100,
        sub_style: 8000,
        perks: [8112, 8126, 8137, 8135, 9111, 9104, 5008, 5008, 5001],
    }
}

fn build() -> Build {
    Build {
        runes: runes(),
        spells: [4, 14],
        starting_items: vec![1055, 2003, 2003],
        core_items: vec![3089, 3157],
        boots: Some(3006),
        situational_items: vec![3157, 2526, 3089],
        games: 120,
        win_rate: 0.53,
        ..Build::default()
    }
}

fn page(id: i64, name: &str, current: bool, deletable: bool, modified: u64) -> PerkPage {
    PerkPage {
        id,
        name: name.into(),
        current,
        is_deletable: deletable,
        is_editable: deletable,
        last_modified: modified,
        ..PerkPage::default()
    }
}

fn inventory(can_add: Option<bool>, owned: u64) -> PerkInventory {
    PerkInventory {
        owned_page_count: owned,
        can_add_custom_page: can_add,
        ..PerkInventory::default()
    }
}

struct Ctx {
    settings: Settings,
    build: Build,
    data: StaticData,
    pages: Vec<PerkPage>,
    inventory: Option<PerkInventory>,
}

impl Ctx {
    fn new() -> Ctx {
        Ctx {
            settings: Settings::default(),
            build: build(),
            data: static_data(),
            pages: Vec::new(),
            inventory: Some(inventory(Some(true), 2)),
        }
    }

    fn input(&self, map_id: i64, game_mode: &'static str) -> PlanInput<'_> {
        PlanInput {
            champion_id: 103,
            champion_name: "Ahri",
            role: Some(Role::Middle),
            map_id,
            game_mode,
            build: &self.build,
            late_items: &[],
            settings: &self.settings,
            parts: ImportParts::ALL,
            static_data: Some(&self.data),
            perk_pages: &self.pages,
            perk_inventory: self.inventory.as_ref(),
        }
    }
}

// ------------------------------------------------------------ champion and role

#[test]
fn draft_hover_is_not_locked() {
    let s = session("draft_session.json");
    let pick = my_pick(&s).expect("pick");
    assert_eq!(pick.cell_id, 2);
    assert_eq!(pick.champion_id, 103);
    assert!(!pick.locked, "pick action is still in progress");
    assert_eq!(pick.assigned_role, Some(Role::Middle));
}

#[test]
fn draft_lock_after_pick_action_completes() {
    let mut s = session("draft_session.json");
    for action in s.actions.iter_mut().flatten() {
        if action.actor_cell_id == 2 && action.kind == rl_engine::lcu::models::ActionType::Pick {
            action.completed = true;
            action.is_in_progress = false;
        }
    }
    let pick = my_pick(&s).expect("pick");
    assert!(pick.locked);
    assert_eq!(pick.champion_id, 103);
}

#[test]
fn completed_pick_action_wins_over_hover() {
    let mut s = session("draft_session.json");
    // The cell has not caught up with the completed action yet and shows 0;
    // the action's champion is used.
    s.my_team[0].champion_id = 0;
    let ally = s.my_team[0].clone();
    assert_eq!(
        champion_choice(&s, &ally),
        ChampionChoice {
            champion_id: 62,
            locked: true
        }
    );
}

#[test]
fn traded_champion_wins_over_completed_pick_action() {
    let mut s = session("draft_session.json");
    // After a champ select trade the cell shows the new champion while the
    // completed pick action keeps the champion that was locked in.
    s.my_team[0].champion_id = 103;
    let ally = s.my_team[0].clone();
    assert_eq!(
        champion_choice(&s, &ally),
        ChampionChoice {
            champion_id: 103,
            locked: true
        }
    );
}

#[test]
fn pick_intent_used_before_turn() {
    let mut s = session("draft_session.json");
    s.my_team[2].champion_id = 0;
    s.my_team[2].champion_pick_intent = 145;
    for action in s.actions.iter_mut().flatten() {
        if action.actor_cell_id == 2 {
            action.champion_id = 0;
            action.is_in_progress = false;
        }
    }
    let pick = my_pick(&s).expect("pick from intent");
    assert_eq!(pick.champion_id, 145);
    assert!(!pick.locked);
}

#[test]
fn no_champion_means_no_pick() {
    let mut s = session("draft_session.json");
    s.my_team[2].champion_id = 0;
    for action in s.actions.iter_mut().flatten() {
        if action.actor_cell_id == 2 {
            action.champion_id = 0;
        }
    }
    assert_eq!(my_pick(&s), None);
}

#[test]
fn spectators_have_no_pick() {
    let mut s = session("draft_session.json");
    s.is_spectating = true;
    assert_eq!(my_pick(&s), None);
}

#[test]
fn blind_pick_has_no_position() {
    let s = session("blind_session.json");
    let pick = my_pick(&s).expect("pick");
    assert_eq!(pick.champion_id, 103);
    assert!(pick.locked);
    assert_eq!(pick.assigned_role, None);
}

#[test]
fn aram_assigned_champion_counts_as_locked() {
    let s = session("aram_session.json");
    let pick = my_pick(&s).expect("pick");
    assert_eq!(pick.champion_id, 103);
    assert!(pick.locked, "ARAM has no pick actions");
    assert_eq!(pick.assigned_role, None);
}

#[test]
fn role_falls_back_to_most_played() {
    assert_eq!(
        resolve_role(Some(Role::Top), &[(Role::Middle, 900)]),
        Some(Role::Top)
    );
    assert_eq!(
        resolve_role(None, &[(Role::Middle, 900), (Role::Top, 30)]),
        Some(Role::Middle)
    );
    // Ties go to the earlier role in lane order.
    assert_eq!(
        resolve_role(None, &[(Role::Utility, 10), (Role::Jungle, 10)]),
        Some(Role::Jungle)
    );
    assert_eq!(resolve_role(None, &[(Role::Top, 0)]), None);
    assert_eq!(resolve_role(None, &[]), None);
}

#[test]
fn bans_from_session_or_actions() {
    let s = session("draft_session.json");
    // `bans` is empty in the fixture, so completed ban actions are used and
    // the empty ban (champion 0) is left out.
    assert_eq!(team_bans(&s), (vec![36], vec![20]));
    let mut s = s;
    s.bans.my_team_bans = vec![157, 0];
    s.bans.their_team_bans = vec![238];
    assert_eq!(team_bans(&s), (vec![157], vec![238]));
}

// ------------------------------------------------------------ spells

#[test]
fn flash_goes_on_configured_key() {
    assert_eq!(order_spells([4, 14], FlashKey::F), (14, 4));
    assert_eq!(order_spells([4, 14], FlashKey::D), (4, 14));
    assert_eq!(order_spells([14, 4], FlashKey::D), (4, 14));
    assert_eq!(order_spells([14, 4], FlashKey::F), (14, 4));
    // No Flash: order kept.
    assert_eq!(order_spells([12, 14], FlashKey::D), (12, 14));
    assert_eq!(order_spells([12, 14], FlashKey::F), (12, 14));
}

#[test]
fn plan_orders_spells_by_setting() {
    let mut ctx = Ctx::new();
    ctx.settings.flash_key = FlashKey::D;
    assert_eq!(plan_import(&ctx.input(11, "CLASSIC")).spells, Some((4, 14)));
    ctx.settings.flash_key = FlashKey::F;
    assert_eq!(plan_import(&ctx.input(11, "CLASSIC")).spells, Some((14, 4)));
}

#[test]
fn spells_not_allowed_in_mode_are_skipped() {
    let mut ctx = Ctx::new();
    ctx.build.spells = [4, 11];
    let plan = plan_import(&ctx.input(12, "ARAM"));
    assert_eq!(plan.spells, None);
    assert!(plan.warnings.iter().any(|w| w.contains("ARAM")), "{plan:?}");
    // Same spells are fine on Summoner's Rift.
    assert_eq!(plan_import(&ctx.input(11, "CLASSIC")).spells, Some((11, 4)));
}

#[test]
fn bad_spell_pairs_are_skipped() {
    let mut ctx = Ctx::new();
    ctx.build.spells = [4, 4];
    assert_eq!(plan_import(&ctx.input(11, "CLASSIC")).spells, None);
    ctx.build.spells = [0, 0];
    assert_eq!(plan_import(&ctx.input(11, "CLASSIC")).spells, None);
}

// ------------------------------------------------------------ rune pages

#[test]
fn rune_page_validation() {
    let data = static_data();
    assert_eq!(validate_rune_page(&runes(), Some(&data)), Ok(()));
    assert_eq!(validate_rune_page(&runes(), None), Ok(()));

    let mut same_tree = runes();
    same_tree.sub_style = 8100;
    assert!(validate_rune_page(&same_tree, Some(&data)).is_err());

    let mut empty = runes();
    empty.perks[8] = 0;
    assert!(validate_rune_page(&empty, None).is_err());

    // Shards are checked against their rows, with or without static data:
    // the legacy Armor and Magic Resist shards and a shard in the wrong row
    // would make the client reject the page.
    for (index, shard) in [(8, 5002), (7, 5003), (6, 5001), (8, 5008)] {
        let mut bad_shard = runes();
        bad_shard.perks[index] = shard;
        assert!(
            validate_rune_page(&bad_shard, Some(&data)).is_err(),
            "{shard}"
        );
        assert!(validate_rune_page(&bad_shard, None).is_err(), "{shard}");
    }

    let mut wrong_tree = runes();
    wrong_tree.perks[1] = 9111; // Precision rune in the Domination rows
    assert!(validate_rune_page(&wrong_tree, Some(&data)).is_err());

    let mut out_of_order = runes();
    out_of_order.perks.swap(1, 2);
    assert!(validate_rune_page(&out_of_order, Some(&data)).is_err());

    let mut same_row = runes();
    same_row.perks[5] = 9101; // same row as 9111
    assert!(validate_rune_page(&same_row, Some(&data)).is_err());

    let mut secondary_keystone = runes();
    secondary_keystone.perks[4] = 8005;
    assert!(validate_rune_page(&secondary_keystone, Some(&data)).is_err());

    assert!(validate_rune_page(&RunePage::default(), None).is_err());
}

#[test]
fn reuses_riftlight_page() {
    let pages = vec![
        page(1, "My page", true, true, 10),
        page(2, "Riftlight Ahri Mid", false, true, 20),
        page(50, "Domination", false, false, 0),
    ];
    let full = inventory(Some(false), 2);
    assert_eq!(
        choose_page_slot(&pages, Some(&full), "Riftlight", false),
        PageSlot::Replace(2)
    );
    // Even with free slots the old Riftlight page is replaced, not
    // duplicated.
    let free = inventory(Some(true), 5);
    assert_eq!(
        choose_page_slot(&pages, Some(&free), "Riftlight", false),
        PageSlot::Replace(2)
    );
}

#[test]
fn prefers_selected_then_newest_riftlight_page() {
    let pages = vec![
        page(2, "Riftlight Ahri Mid", false, true, 20),
        page(3, "Riftlight Zed Mid", false, true, 30),
    ];
    assert_eq!(
        choose_page_slot(&pages, None, "Riftlight", false),
        PageSlot::Replace(3)
    );
    let pages = vec![
        page(2, "Riftlight Ahri Mid", true, true, 20),
        page(3, "Riftlight Zed Mid", false, true, 30),
    ];
    assert_eq!(
        choose_page_slot(&pages, None, "Riftlight", false),
        PageSlot::Replace(2)
    );
}

#[test]
fn preset_pages_with_prefix_are_never_replaced() {
    let pages = vec![page(50, "Riftlight preset", false, false, 0)];
    assert_eq!(
        choose_page_slot(&pages, Some(&inventory(Some(true), 2)), "Riftlight", false),
        PageSlot::Create
    );
}

#[test]
fn creates_page_when_slot_free() {
    let pages = vec![page(1, "My page", true, true, 10)];
    assert_eq!(
        choose_page_slot(&pages, Some(&inventory(Some(true), 2)), "Riftlight", false),
        PageSlot::Create
    );
    // Without `canAddCustomPage`, count deletable pages against the limit.
    assert_eq!(
        choose_page_slot(&pages, Some(&inventory(None, 2)), "Riftlight", false),
        PageSlot::Create
    );
}

#[test]
fn full_pages_need_permission_to_replace_selected() {
    let pages = vec![
        page(1, "Mine A", false, true, 10),
        page(4, "Mine B", true, true, 40),
    ];
    let full = inventory(Some(false), 2);
    assert_eq!(
        choose_page_slot(&pages, Some(&full), "Riftlight", false),
        PageSlot::NoFreePage
    );
    assert_eq!(
        choose_page_slot(&pages, Some(&full), "Riftlight", true),
        PageSlot::Replace(4)
    );
    // Counting fallback reaches the same verdict.
    assert!(pages_full(&pages, Some(&inventory(None, 2))));
    assert!(!pages_full(&pages, Some(&inventory(None, 3))));
    assert!(!pages_full(&pages, None));
}

#[test]
fn full_pages_with_preset_selected_report_no_free_page() {
    let pages = vec![
        page(1, "Mine A", false, true, 10),
        page(50, "Domination", true, false, 0),
    ];
    assert_eq!(
        choose_page_slot(&pages, Some(&inventory(Some(false), 1)), "Riftlight", true),
        PageSlot::NoFreePage
    );
}

#[test]
fn plan_creates_current_page_with_title() {
    let ctx = Ctx::new();
    let plan = plan_import(&ctx.input(11, "CLASSIC"));
    let page = plan.rune_page.expect("rune page");
    assert_eq!(page.name, "Riftlight Ahri Mid");
    assert_eq!(page.primary_style_id, 8100);
    assert_eq!(page.sub_style_id, 8000);
    assert_eq!(page.selected_perk_ids, runes().perks.to_vec());
    assert!(page.current);
    assert_eq!(plan.page_to_replace, None);
    assert!(plan.warnings.is_empty(), "{:?}", plan.warnings);
}

#[test]
fn plan_replaces_page_with_custom_prefix() {
    let mut ctx = Ctx::new();
    ctx.settings.rune_page_prefix = "RL".into();
    ctx.pages = vec![
        page(1, "Riftlight Old", false, true, 10),
        page(2, "RL Zed Mid", false, true, 20),
    ];
    let plan = plan_import(&ctx.input(11, "CLASSIC"));
    assert_eq!(plan.page_to_replace, Some(2));
    assert_eq!(plan.rune_page.expect("page").name, "RL Ahri Mid");
}

#[test]
fn plan_reports_no_free_page() {
    let mut ctx = Ctx::new();
    ctx.pages = vec![page(1, "Mine", true, true, 10)];
    ctx.inventory = Some(inventory(Some(false), 1));
    let plan = plan_import(&ctx.input(11, "CLASSIC"));
    assert_eq!(plan.rune_page, None);
    assert_eq!(plan.page_to_replace, None);
    assert!(
        plan.warnings
            .iter()
            .any(|w| w.contains("no free rune page"))
    );
    // Spells and items still go through.
    assert!(plan.spells.is_some());
    assert!(plan.item_set.is_some());

    ctx.settings.replace_selected_page_when_full = true;
    let plan = plan_import(&ctx.input(11, "CLASSIC"));
    assert_eq!(plan.page_to_replace, Some(1));
    assert!(plan.rune_page.is_some());
}

#[test]
fn plan_skips_invalid_runes() {
    let mut ctx = Ctx::new();
    ctx.build.runes = RunePage::default();
    let plan = plan_import(&ctx.input(11, "CLASSIC"));
    assert_eq!(plan.rune_page, None);
    assert!(plan.warnings.iter().any(|w| w.starts_with("Runes skipped")));
}

#[test]
fn plan_respects_parts() {
    let ctx = Ctx::new();
    let mut input = ctx.input(11, "CLASSIC");
    input.parts = ImportParts {
        runes: false,
        items: true,
        spells: false,
    };
    let plan = plan_import(&input);
    assert_eq!(plan.rune_page, None);
    assert_eq!(plan.spells, None);
    assert!(plan.item_set.is_some());
    assert!(plan.warnings.is_empty());
    assert!(ImportParts::from_settings(&Settings::default()) == ImportParts::ALL);
}

// ------------------------------------------------------------ item sets

fn item_ids(block: &ItemSetBlock) -> Vec<(&str, i64)> {
    block
        .items
        .iter()
        .map(|i| (i.id.as_str(), i.count))
        .collect()
}

#[test]
fn item_set_blocks() {
    let ctx = Ctx::new();
    let set = plan_import(&ctx.input(11, "CLASSIC"))
        .item_set
        .expect("item set");
    assert_eq!(set.uid, item_set_uid(103));
    assert_eq!(set.title, "Riftlight Ahri Mid");
    assert_eq!(set.associated_champions, vec![103]);
    assert_eq!(set.associated_maps, vec![11]);
    assert_eq!(set.kind, "custom");
    let names: Vec<&str> = set.blocks.iter().map(|b| b.kind.as_str()).collect();
    assert_eq!(
        names,
        [
            "Starting items",
            "Core build",
            "Boots",
            "Situational",
            "Consumables"
        ]
    );
    assert_eq!(item_ids(&set.blocks[0]), [("1055", 1), ("2003", 2)]);
    assert_eq!(item_ids(&set.blocks[1]), [("3089", 1), ("3157", 1)]);
    assert_eq!(item_ids(&set.blocks[2]), [("3006", 1)]);
    // Core items are not repeated in Situational.
    assert_eq!(item_ids(&set.blocks[3]), [("2526", 1)]);
    // Only consumables present in the trimmed item.json survive.
    assert_eq!(item_ids(&set.blocks[4]), [("2003", 1)]);
}

#[test]
fn item_set_drops_items_not_on_map() {
    let mut ctx = Ctx::new();
    // Gunmetal Greaves is not sold on Howling Abyss in 16.23.1.
    ctx.build.boots = Some(3172);
    let set = plan_import(&ctx.input(12, "ARAM"))
        .item_set
        .expect("item set");
    assert_eq!(set.title, "Riftlight Ahri ARAM");
    assert_eq!(set.associated_maps, vec![12]);
    assert!(set.blocks.iter().all(|b| b.kind != "Boots"));
}

#[test]
fn item_set_without_static_data_keeps_all_consumables() {
    let ctx = Ctx::new();
    let mut input = ctx.input(11, "CLASSIC");
    input.static_data = None;
    let set = plan_import(&input).item_set.expect("item set");
    let consumables = set.blocks.last().expect("blocks");
    assert_eq!(consumables.kind, "Consumables");
    assert_eq!(consumables.items.len(), CONSUMABLES.len());
}

/// A skill order from slot numbers (1 Q to 4 R).
fn skills(slots: &[u8]) -> Vec<Skill> {
    rl_engine::builds::skills_from_slots(slots)
}

#[test]
fn item_set_names_skill_order_in_first_block() {
    let mut ctx = Ctx::new();
    ctx.build.skill_order = skills(&[1, 3, 2, 1, 1, 4, 1, 3, 1, 3, 4, 3, 3, 2, 2, 4, 2, 2]);
    ctx.build.skill_max = [Skill::Q, Skill::E, Skill::W];
    let set = plan_import(&ctx.input(11, "CLASSIC"))
        .item_set
        .expect("item set");
    assert_eq!(
        set.blocks[0].kind,
        "Starting items | Start Q E W, max Q > E > W"
    );
    assert_eq!(set.blocks[1].kind, "Core build");
}

#[test]
fn skill_order_goes_on_first_block_without_starting_items() {
    let mut ctx = Ctx::new();
    ctx.build.starting_items.clear();
    ctx.build.skill_order = skills(&[1, 2, 3]);
    let set = plan_import(&ctx.input(11, "CLASSIC"))
        .item_set
        .expect("item set");
    assert_eq!(set.blocks[0].kind, "Core build | Start Q W E");
}

#[test]
fn no_skill_order_keeps_plain_block_titles() {
    let ctx = Ctx::new();
    assert_eq!(skill_order_label(103, &ctx.build), None);
    let set = plan_import(&ctx.input(11, "CLASSIC"))
        .item_set
        .expect("item set");
    assert_eq!(set.blocks[0].kind, "Starting items");
}

#[test]
fn aphelios_points_name_stats() {
    let mut b = build();
    b.skill_order = skills(&[1, 2, 1, 3, 1, 1, 2, 1, 2, 2, 1, 2, 3, 3, 3, 3]);
    b.skill_max = [Skill::Q, Skill::W, Skill::E];
    assert_eq!(
        skill_order_label(APHELIOS, &b).as_deref(),
        Some("Points AD, AS, AD; max AD > AS > Lethality")
    );
}

#[test]
fn udyr_max_order_includes_r() {
    let mut b = build();
    // Q and R reach six points, Q first; W gets four, E two.
    b.skill_order = skills(&[1, 4, 2, 1, 1, 4, 1, 4, 1, 4, 1, 4, 4, 2, 2, 2, 3, 3]);
    b.skill_max = [Skill::Q, Skill::W, Skill::E];
    assert_eq!(
        skill_order_label(UDYR, &b).as_deref(),
        Some("Start Q R W, max Q > R > W > E")
    );
}

#[test]
fn short_orders_show_no_max_order() {
    let mut b = build();
    // No ability reaches five points, so the default max order is not shown.
    b.skill_order = skills(&[1, 2, 3, 1, 1, 4, 2, 3]);
    assert_eq!(skill_order_label(103, &b).as_deref(), Some("Start Q W E"));
    b.skill_order = skills(&[1, 2, 1, 3]);
    assert_eq!(
        skill_order_label(APHELIOS, &b).as_deref(),
        Some("Points AD, AS, AD")
    );
    b.skill_order = skills(&[1, 4, 2]);
    assert_eq!(skill_order_label(UDYR, &b).as_deref(), Some("Start Q R W"));
}

#[test]
fn udyr_max_order_leaves_out_untaken_abilities() {
    let mut b = build();
    b.skill_order = skills(&[1, 4, 1, 4, 1, 4, 1, 4, 1, 4, 1, 4]);
    assert_eq!(
        skill_order_label(UDYR, &b).as_deref(),
        Some("Start Q R Q, max Q > R")
    );
}

#[test]
fn build_without_items_has_no_item_set() {
    let mut ctx = Ctx::new();
    ctx.build.starting_items.clear();
    ctx.build.core_items.clear();
    ctx.build.boots = None;
    ctx.build.situational_items.clear();
    let plan = plan_import(&ctx.input(11, "CLASSIC"));
    assert_eq!(plan.item_set, None);
    assert!(plan.warnings.iter().any(|w| w.contains("no items")));
}

fn user_set(uid: &str, title: &str, champions: Vec<i64>) -> ItemSet {
    ItemSet {
        uid: uid.into(),
        title: title.into(),
        associated_champions: champions,
        blocks: vec![ItemSetBlock {
            kind: "Mine".into(),
            items: vec![ItemSetItem {
                id: "3089".into(),
                count: 1,
            }],
            ..ItemSetBlock::default()
        }],
        ..ItemSet::default()
    }
}

#[test]
fn merge_replaces_only_our_set_for_the_champion() {
    let mut existing = ItemSets {
        account_id: 42,
        timestamp: 1_700_000_000_000,
        item_sets: vec![
            user_set("user-ahri", "My Ahri", vec![103]),
            user_set(&item_set_uid(103), "Riftlight Ahri Top", vec![103]),
            user_set(&item_set_uid(62), "Riftlight Wukong Top", vec![62]),
            user_set("user-all", "Everything", vec![]),
        ],
        ..ItemSets::default()
    };
    existing
        .extra
        .insert("future".into(), serde_json::json!({"kept": true}));

    let new = user_set(&item_set_uid(103), "Riftlight Ahri Mid", vec![103]);
    let merged = merge_item_sets(&existing, new.clone());

    let titles: Vec<&str> = merged.item_sets.iter().map(|s| s.title.as_str()).collect();
    assert_eq!(
        titles,
        [
            "Riftlight Ahri Mid",
            "My Ahri",
            "Riftlight Wukong Top",
            "Everything"
        ]
    );
    assert_eq!(merged.item_sets[0], new);
    assert_eq!(merged.account_id, 42);
    assert_eq!(merged.timestamp, 1_700_000_000_000);
    assert_eq!(merged.extra.get("future"), existing.extra.get("future"));
    // User sets are byte-for-byte unchanged.
    assert_eq!(merged.item_sets[1], existing.item_sets[0]);
    assert_eq!(merged.item_sets[3], existing.item_sets[3]);
}

#[test]
fn merge_into_empty_sets() {
    let new = user_set(&item_set_uid(103), "Riftlight Ahri Mid", vec![103]);
    let merged = merge_item_sets(&ItemSets::default(), new);
    assert_eq!(merged.item_sets.len(), 1);
}

#[test]
fn titles() {
    assert_eq!(
        import_title("Riftlight", "Ahri", Some(Role::Utility), 11),
        "Riftlight Ahri Support"
    );
    assert_eq!(
        import_title("Riftlight", "Ahri", None, 11),
        "Riftlight Ahri"
    );
    assert_eq!(
        import_title("Riftlight", "Ahri", Some(Role::Middle), 12),
        "Riftlight Ahri ARAM"
    );
}

// ------------------------------------------------------------ dedupe

#[test]
fn dedupe_repeated_session_updates() {
    let settings = Settings::default();
    let b = build();
    let key = || ImportKey::new(103, Some(Role::Middle), 11, ImportParts::ALL, &settings, &b);
    let mut deduper = ImportDeduper::default();
    assert!(deduper.should_import(key()));
    assert!(!deduper.should_import(key()));
    assert!(!deduper.should_import(key()));

    // A different build for the same champion imports again.
    let mut other = b.clone();
    other.core_items = vec![3157, 3089];
    assert!(deduper.should_import(ImportKey::new(
        103,
        Some(Role::Middle),
        11,
        ImportParts::ALL,
        &settings,
        &other
    )));

    // A different champion imports, and switching back imports again.
    assert!(deduper.should_import(ImportKey::new(
        62,
        Some(Role::Top),
        11,
        ImportParts::ALL,
        &settings,
        &b
    )));
    assert!(deduper.should_import(key()));

    // Changing the flash key changes the result, so it imports again.
    let mut flash_d = settings.clone();
    flash_d.flash_key = FlashKey::D;
    assert!(deduper.should_import(ImportKey::new(
        103,
        Some(Role::Middle),
        11,
        ImportParts::ALL,
        &flash_d,
        &b
    )));

    deduper.reset();
    assert!(deduper.should_import(key()));
}

// ------------------------------------------------------------ view model

#[test]
fn champ_select_view_from_draft() {
    let s = session("draft_session.json");
    let mut players = PlayerCache::default();
    let gold = RankView {
        tier: "GOLD".into(),
        division: "II".into(),
        ..RankView::default()
    };
    players
        .ranks
        .insert("puuid-ally-0".into(), MemberRank::Ranked(gold.clone()));
    // A rank for the hidden jungler, as a stale cache entry would be.
    players
        .ranks
        .insert("puuid-ally-1".into(), MemberRank::Unranked);
    let pick = my_pick(&s);
    let view = ChampSelectView::new(
        &s,
        &players,
        pick,
        Some(Role::Middle),
        Some(SourcedBuild::from_local(build(), Some("16.23".into()))),
    );

    assert_eq!(view.phase, "BAN_PICK");
    assert_eq!(view.time_left.as_millis(), 27_500);
    assert_eq!(view.queue_id, Some(420));
    assert_eq!(view.my_bans, vec![36]);
    assert_eq!(view.their_bans, vec![20]);
    assert_eq!(view.my_team.len(), 3);
    assert_eq!(view.their_team.len(), 2);

    let top = &view.my_team[0];
    assert_eq!(top.display_name.as_deref(), Some("Ally Top#EUW"));
    assert_eq!(top.champion_id, 62);
    assert!(top.locked);
    assert_eq!(top.assigned_position, Some(Role::Top));
    assert_eq!(top.spells, (4, 12));
    assert_eq!(top.rank, MemberRank::Ranked(gold));

    // The client sends a PUUID but no name: the jungler is hidden and
    // shows as an anonymous card with no rank.
    let jungle = &view.my_team[1];
    assert_eq!(jungle.display_name, None);
    assert_eq!(jungle.puuid, "");
    assert_eq!(jungle.champion_id, 0);
    assert_eq!(jungle.spells, (11, 4));
    assert_eq!(jungle.rank, MemberRank::Unknown);

    let me = &view.my_team[2];
    assert!(me.is_local);
    assert!(!me.locked);
    // Not looked up yet.
    assert_eq!(me.rank, MemberRank::Loading);
    assert_eq!(view.my_pick.map(|p| p.champion_id), Some(103));

    let enemy = &view.their_team[0];
    assert_eq!(enemy.display_name, None);
    assert_eq!(enemy.champion_id, 145);
    assert!(enemy.locked);
    assert_eq!(enemy.assigned_position, None);
    // Hidden players have no PUUID to look up.
    assert_eq!(enemy.rank, MemberRank::Unknown);
}

// ------------------------------------------------------------ hidden players

#[test]
fn players_without_a_name_are_hidden() {
    let s = session("draft_session.json");
    let visible: Vec<bool> = s.my_team.iter().map(player_visible).collect();
    // The jungler (cell 1) has a PUUID but no name.
    assert_eq!(visible, [true, false, true]);
    assert!(s.their_team.iter().all(|p| !player_visible(p)));
}

#[test]
fn hidden_players_are_never_looked_up() {
    let s = session("draft_session.json");
    let puuids: Vec<&str> = visible_puuids(&s).collect();
    assert_eq!(puuids, ["puuid-ally-0", "puuid-me"]);
}
