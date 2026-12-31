//! Deserialization of realistic LCU payloads.

use std::collections::HashMap;

use rl_lcu::models::*;
use rl_lcu::{EventKind, parse_wamp_message};

fn fixture(name: &str) -> String {
    let path = format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {path}: {e}"))
}

fn parse<T: serde::de::DeserializeOwned>(name: &str) -> T {
    serde_json::from_str(&fixture(name)).unwrap_or_else(|e| panic!("parse {name}: {e}"))
}

#[test]
fn champ_select_session() {
    let s: ChampSelectSession = parse("champ_select_session.json");
    assert_eq!(s.game_id, 7_212_345_678);
    assert_eq!(s.queue_id, Some(420));
    assert_eq!(s.local_player_cell_id, 1);
    assert!(!s.is_custom_game);
    assert_eq!(s.timer.phase, "BAN_PICK");
    assert_eq!(s.timer.adjusted_time_left_in_phase, 27_512);
    assert_eq!(s.bans.my_team_bans, vec![157]);
    assert_eq!(s.bans.their_team_bans, vec![238]);

    let me = s.local_player().expect("local player");
    assert_eq!(me.assigned_position, "jungle");
    assert_eq!(me.champion_id, 0);
    assert_eq!(me.champion_pick_intent, 64);
    assert_eq!((me.spell1_id, me.spell2_id), (11, 4));
    assert_eq!(me.summoner_id, 1002);
    assert_eq!(me.puuid, "11111111-aaaa-bbbb-cccc-000000000002");

    assert_eq!(s.their_team.len(), 2);
    assert_eq!(s.their_team[0].summoner_id, 0);
    assert!(s.their_team[0].puuid.is_empty());
    // Hidden enemy spells can be u64::MAX; that must not break decoding.
    assert_eq!(s.their_team[1].spell1_id, u64::MAX);

    assert_eq!(s.actions.len(), 5);
    assert_eq!(s.actions[0].len(), 3);
    assert_eq!(s.actions[1][0].kind, ActionType::TenBansReveal);
    let in_progress: Vec<_> = s.all_actions().filter(|a| a.is_in_progress).collect();
    assert_eq!(in_progress.len(), 2);
    assert!(
        in_progress
            .iter()
            .all(|a| a.kind == ActionType::Pick && !a.completed)
    );
    let my_pick = s
        .all_actions()
        .find(|a| a.actor_cell_id == me.cell_id && a.kind == ActionType::Pick)
        .unwrap();
    assert_eq!((my_pick.id, my_pick.champion_id), (15, 64));
}

#[test]
fn empty_object_defaults() {
    let s: ChampSelectSession = serde_json::from_str("{}").unwrap();
    assert!(s.my_team.is_empty() && s.actions.is_empty());
    let g: GameflowSession = serde_json::from_str("{}").unwrap();
    assert_eq!(g.phase, GameflowPhase::None);
}

#[test]
fn perk_pages_and_inventory() {
    let pages: Vec<PerkPage> = parse("perk_pages.json");
    assert_eq!(pages.len(), 2);
    let p = &pages[0];
    assert_eq!(p.id, 1_934_567_890);
    assert_eq!(p.name, "Riftlight Ahri MID");
    assert_eq!((p.primary_style_id, p.sub_style_id), (8100, 8200));
    assert_eq!(
        p.selected_perk_ids,
        vec![8112, 8143, 8138, 8106, 8226, 8210, 5008, 5008, 5001]
    );
    assert!(p.current && p.is_editable && p.is_deletable);
    assert!(!pages[1].is_editable);

    let inv: PerkInventory = parse("perk_inventory.json");
    assert_eq!(inv.owned_page_count, 2);
    assert_eq!(inv.can_add_custom_page, Some(false));

    let new = NewPerkPage {
        name: "Riftlight".into(),
        primary_style_id: 8100,
        sub_style_id: 8200,
        selected_perk_ids: p.selected_perk_ids.clone(),
        current: true,
    };
    let json = serde_json::to_value(&new).unwrap();
    assert_eq!(json["primaryStyleId"], 8100);
    assert_eq!(json["selectedPerkIds"][0], 8112);
    assert_eq!(json["current"], true);
}

#[test]
fn ranked_stats() {
    let r: RankedStats = parse("ranked_stats.json");
    assert_eq!(r.queues.len(), 3);
    let solo = r.queue("RANKED_SOLO_5x5").unwrap();
    assert_eq!(solo.tier, "GOLD");
    assert_eq!(solo.division, "III");
    assert_eq!(solo.league_points, 47);
    assert_eq!((solo.wins, solo.losses), (35, 31));
    assert!(solo.is_ranked());
    assert!(!r.queue("RANKED_FLEX_SR").unwrap().is_ranked());
    assert!(!r.queue("RANKED_TFT").unwrap().is_ranked());
    assert_eq!(r.highest_current_season_reached_tier_sr, "GOLD");
}

#[test]
fn match_history() {
    let h: MatchHistory = parse("match_history.json");
    assert_eq!(h.platform_id, "EUW1");
    assert_eq!(h.games.game_count, 2);
    let g = &h.games.games[0];
    assert_eq!(g.game_id, 7_212_300_001);
    assert_eq!(g.game_creation, 1_732_100_000_000);
    assert_eq!(g.game_duration, 1854);
    assert_eq!(g.queue_id, 420);
    let me = g
        .participant_by_puuid("11111111-aaaa-bbbb-cccc-000000000002")
        .unwrap();
    assert_eq!(me.champion_id, 64);
    assert_eq!(
        (me.stats.kills, me.stats.deaths, me.stats.assists),
        (7, 3, 9)
    );
    assert!(me.stats.win);
    assert_eq!(me.stats.items(), [6692, 3047, 3071, 0, 1036, 3134, 3364]);
    assert_eq!(me.stats.cs(), 192);
    assert_eq!(me.timeline.lane, "JUNGLE");

    let aram = &h.games.games[1];
    let me = aram
        .participant_by_puuid("11111111-aaaa-bbbb-cccc-000000000002")
        .unwrap();
    assert_eq!(me.participant_id, 3);
    assert!(!me.stats.win);
    assert_eq!(me.stats.items(), [0; 7]);
}

#[test]
fn gameflow() {
    let s: GameflowSession = parse("gameflow_session.json");
    assert_eq!(s.phase, GameflowPhase::Matchmaking);
    assert_eq!(s.game_data.queue.id, 420);
    assert_eq!(s.game_data.queue.kind, "RANKED_SOLO_5x5");
    assert!(s.game_data.queue.is_ranked);
    assert_eq!(s.map.id, 11);

    for (text, phase) in [
        ("\"None\"", GameflowPhase::None),
        ("\"Lobby\"", GameflowPhase::Lobby),
        ("\"ReadyCheck\"", GameflowPhase::ReadyCheck),
        ("\"InProgress\"", GameflowPhase::InProgress),
        ("\"TerminatedInError\"", GameflowPhase::TerminatedInError),
        ("\"Brand New\"", GameflowPhase::Unknown("Brand New".into())),
    ] {
        let p: GameflowPhase = serde_json::from_str(text).unwrap();
        assert_eq!(p, phase);
        assert_eq!(serde_json::to_string(&p).unwrap(), text);
    }
}

#[test]
fn summoner_ready_check_lobby_eog() {
    let s: Summoner = parse("summoner.json");
    assert_eq!(s.summoner_id, 1002);
    assert_eq!(s.game_name, "Local Me");
    assert_eq!(s.tag_line, "0001");
    assert_eq!(s.summoner_level, 312);

    let r: ReadyCheck = parse("ready_check.json");
    assert!(r.awaiting_response());

    let l: Lobby = parse("lobby.json");
    assert_eq!(l.game_config.queue_id, 420);
    assert_eq!(l.local_member.unwrap().first_position_preference, "JUNGLE");
    assert_eq!(l.members.len(), 1);

    let e: EogStatsBlock = parse("eog_stats_block.json");
    let me = e.local_player.as_ref().unwrap();
    assert_eq!(me.stat("CHAMPIONS_KILLED"), Some(7));
    assert_eq!(me.stat("NUM_DEATHS"), Some(3));
    assert_eq!(me.items.len(), 7);
    assert_eq!(e.teams.len(), 2);
    assert!(e.teams[0].is_winning_team);
}

#[test]
fn item_sets_round_trip_keeps_unknown_fields() {
    let sets: ItemSets = parse("item_sets.json");
    assert_eq!(sets.account_id, 1002);
    let set = &sets.item_sets[0];
    assert_eq!(set.kind, "custom");
    assert_eq!(set.map, "SR");
    assert_eq!(set.associated_champions, vec![103]);
    assert_eq!(set.blocks[0].kind, "Starting items");
    assert_eq!(set.blocks[0].items[1].id, "2003");
    assert_eq!(set.blocks[0].items[1].count, 2);
    assert!(set.extra.contains_key("preferredItemSlots"));

    let out = serde_json::to_value(&sets).unwrap();
    assert_eq!(out["itemSets"][0]["type"], "custom");
    assert_eq!(out["itemSets"][0]["preferredItemSlots"][0]["id"], "3020");
    assert_eq!(out["itemSets"][0]["blocks"][0]["items"][0]["id"], "1056");

    let fresh = ItemSet {
        uid: "riftlight-103".into(),
        title: "Riftlight Ahri".into(),
        associated_champions: vec![103],
        associated_maps: vec![11, 12],
        ..ItemSet::default()
    };
    let v = serde_json::to_value(&fresh).unwrap();
    assert_eq!(v["map"], "any");
    assert_eq!(v["mode"], "any");
    assert_eq!(v["type"], "custom");
    assert_eq!(v["sortrank"], 0);
}

#[test]
fn wamp_messages() {
    let messages: Vec<String> = parse("wamp_messages.json");
    let events: Vec<_> = messages
        .iter()
        .filter_map(|m| parse_wamp_message(m))
        .collect();
    assert_eq!(events.len(), 3);

    assert_eq!(events[0].uri, "/lol-gameflow/v1/gameflow-phase");
    assert_eq!(events[0].kind, EventKind::Update);
    assert_eq!(
        events[0].data_as::<GameflowPhase>().unwrap(),
        GameflowPhase::ChampSelect
    );

    assert_eq!(events[1].kind, EventKind::Delete);
    assert!(events[1].data.is_null());

    assert_eq!(events[2].kind, EventKind::Create);
    let rc: ReadyCheck = events[2].data_as().unwrap();
    assert_eq!(rc.state, "InProgress");
}

#[test]
fn aram_session_bench_and_trades() {
    let s: ChampSelectSession = parse("champ_select_aram.json");
    assert_eq!(s.queue_id, Some(450));
    assert!(s.bench_enabled);
    assert_eq!(s.bench_champion_ids, vec![22, 99, 412]);
    assert!(s.bench_champions.is_empty());
    assert_eq!(s.rerolls_remaining, 1);
    assert_eq!(s.trades.len(), 2);
    assert_eq!(
        (
            s.trades[0].id,
            s.trades[0].cell_id,
            s.trades[0].state.as_str()
        ),
        (3, 1, "AVAILABLE")
    );
}

#[test]
fn mayhem_session_offers_champion_cards() {
    let s: ChampSelectSession = parse("champ_select_mayhem_cards.json");
    assert_eq!(s.queue_id, Some(2400));
    assert!(s.allow_subset_champion_picks);
    // Plain ARAM has no cards.
    let aram: ChampSelectSession = parse("champ_select_aram.json");
    assert!(!aram.allow_subset_champion_picks);
}

#[test]
fn chat_conversations() {
    let list: Vec<ChatConversation> = parse("chat_conversations.json");
    assert_eq!(list.len(), 2);
    let room = list
        .iter()
        .find(|c| c.kind == ChatConversation::CHAMP_SELECT)
        .expect("champ select room");
    assert_eq!(room.id, "c1-7212300001@champ-select.pvp.net");
}

#[test]
fn chat_message_and_action_bodies() {
    let message = ChatMessage {
        body: "Team damage: 60% AD".to_owned(),
        kind: "chat",
    };
    assert_eq!(
        serde_json::to_string(&message).unwrap(),
        r#"{"body":"Team damage: 60% AD","type":"chat"}"#
    );
    let hover = ActionPatch {
        champion_id: 64,
        completed: false,
    };
    assert_eq!(
        serde_json::to_string(&hover).unwrap(),
        r#"{"championId":64}"#
    );
    let lock_in = ActionPatch {
        champion_id: 64,
        completed: true,
    };
    assert_eq!(
        serde_json::to_string(&lock_in).unwrap(),
        r#"{"championId":64,"completed":true}"#
    );
}

#[test]
fn gameflow_session_in_game_players() {
    let s: GameflowSession = parse("gameflow_session_in_game.json");
    let (one, two) = s.game_data.players();
    assert_eq!(one.len(), 3, "the string entry is skipped");
    assert_eq!(one[0].puuid, "puuid-ally-1");
    assert_eq!(one[0].summoner_id, 1001);
    assert_eq!(one[0].summoner_name, "Quiet Lantern");
    assert_eq!(one[0].selected_position, "TOP");
    assert_eq!(one[1].game_name, "Paper Comet");
    assert_eq!(one[1].tag_line, "EUW");
    assert_eq!(two[0].team_participant_id, Some(21));
    assert_eq!(two[1].team_participant_id, Some(21));
    assert_eq!(two[1].champion_id, 412);
    let picks = s.game_data.selections();
    assert_eq!(picks.len(), 2, "the number is skipped");
    assert_eq!(
        (picks[0].puuid.as_str(), picks[0].champion_id),
        ("puuid-ally-3", 222)
    );
}

#[test]
fn champion_mastery() {
    let m: Vec<ChampionMastery> = parse("champion_mastery.json");
    assert_eq!(m.len(), 2);
    assert_eq!(m[0].champion_id, 122);
    assert_eq!(m[0].champion_level, 12);
    assert_eq!(m[1].champion_points, 22_000);
}

#[test]
fn challenges() {
    let all: HashMap<String, Challenge> = parse("challenges.json");
    let c = &all["602002"];
    assert_eq!(c.current_value, 6.0);
    assert_eq!(c.completed_ids, [22, 222, 145, 99, 53, 235]);
    assert_eq!(c.thresholds["MASTER"].value, 60.0);
    // Fields the client leaves out stay empty.
    assert!(all["101000"].completed_ids.is_empty());
}

#[test]
fn full_game() {
    let g: MatchHistoryGame = parse("game.json");
    assert_eq!(g.game_id, 7_300_000_042);
    assert_eq!(g.queue_id, 1700);
    assert_eq!(g.participants.len(), 2);
    let me = g.participant_by_puuid("test-puuid-0001").unwrap();
    assert_eq!(me.stats.gold_spent, 14_900);
    assert_eq!(me.stats.physical_damage_dealt_to_champions, 36_000);
    assert_eq!(me.stats.time_ccing_others, 14);
    assert_eq!(me.stats.augments(), [101, 205]);
    assert_eq!(
        (me.stats.player_subteam_id, me.stats.subteam_placement),
        (3, 5)
    );
    let other = g.participant_by_puuid("test-puuid-0002").unwrap();
    assert_eq!(other.stats.augments(), Vec::<i64>::new());
    assert!(!g.teams[0].won());
    assert!(g.teams[1].won());
    assert_eq!(g.teams[0].bans[0].champion_id, 266);
    assert_eq!(g.teams[1].baron_kills, 1);
}

#[test]
fn game_timeline() {
    let t: GameTimeline = parse("game_timeline.json");
    assert_eq!(t.frames.len(), 2);
    let first = &t.frames[0].participant_frames["1"];
    assert_eq!(
        first.position.as_ref().map(|p| (p.x, p.y)),
        Some((560, 560))
    );
    let minute = &t.frames[1];
    assert_eq!(minute.participant_frames["1"].minions_killed, 4);
    assert!(minute.participant_frames["1"].position.is_none());
    let kill = &minute.events[1];
    assert_eq!(kill.kind, "CHAMPION_KILL");
    assert_eq!((kill.killer_id, kill.victim_id), (2, 1));
    assert_eq!(kill.assisting_participant_ids, [3]);
    assert_eq!(minute.events[2].building_type, "TOWER_BUILDING");
    assert_eq!(minute.events[3].kind, "SOME_NEW_EVENT");
}

#[test]
fn region_locale() {
    let r: RegionLocale = parse("region_locale.json");
    assert_eq!(r.locale, "de_DE");
}
