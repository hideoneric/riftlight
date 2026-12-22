use rl_live_client::AllGameData;
use rl_live_client::models::{DragonType, EventKind, Team};

const FIXTURE: &str = include_str!("fixtures/allgamedata.json");
const LEGACY: &str = include_str!("fixtures/legacy_spectator.json");

fn fixture() -> AllGameData {
    serde_json::from_str(FIXTURE).expect("fixture parses")
}

#[test]
fn active_player_fields() {
    let data = fixture();
    let me = data.active_player.expect("active player present");
    assert_eq!(me.riot_id, "Paper Comet#1234");
    assert_eq!(me.riot_id_game_name, "Paper Comet");
    assert_eq!(me.level, 15);
    assert!((me.current_gold - 1234.56).abs() < 1e-9);
    assert_eq!(me.champion_stats.resource_type, "MANA");
    assert!((me.champion_stats.ability_power - 412.5).abs() < 1e-9);
    assert_eq!(me.abilities.passive.ability_level, None);
    assert_eq!(me.abilities.q.ability_level, Some(5));
    assert_eq!(me.abilities.r.display_name, "Spirit Rush");
    assert_eq!(me.full_runes.keystone.id, 8112);
    assert_eq!(me.full_runes.primary_rune_tree.id, 8100);
    assert_eq!(me.full_runes.secondary_rune_tree.id, 8200);
    assert_eq!(me.full_runes.general_runes.len(), 6);
    let shards: Vec<i64> = me.full_runes.stat_runes.iter().map(|r| r.id).collect();
    assert_eq!(shards, [5008, 5008, 5011]);
    assert_eq!(me.error, None);
}

#[test]
fn player_fields() {
    let data = fixture();
    assert_eq!(data.all_players.len(), 10);
    let jinx = &data.all_players[3];
    assert_eq!(jinx.champion_name, "Jinx");
    assert_eq!(jinx.raw_champion_name, "game_character_displayname_Jinx");
    assert_eq!(jinx.team, Team::Order);
    assert_eq!(jinx.position, "BOTTOM");
    assert_eq!(jinx.riot_id, "Salt Harbor#EUW");
    assert_eq!(jinx.riot_id_tag_line, "EUW");
    assert_eq!(jinx.items.len(), 3);
    assert_eq!(jinx.items[0].item_id, 3006);
    assert_eq!(jinx.items[0].display_name, "Berserker's Greaves");
    assert_eq!(jinx.items[0].price, 500);
    assert_eq!(jinx.items[2].slot, 6);
    assert_eq!(
        jinx.summoner_spells.summoner_spell_one.display_name,
        "Flash"
    );
    assert_eq!(
        jinx.summoner_spells.summoner_spell_two.raw_display_name,
        "GeneratedTip_SummonerSpell_SummonerHeal_DisplayName"
    );
    assert_eq!(jinx.runes.keystone.display_name, "Conqueror");
    assert_eq!(jinx.scores.creep_score, 141);
    assert!(!jinx.is_bot);

    let syndra = &data.all_players[7];
    assert_eq!(syndra.team, Team::Chaos);
    assert!(syndra.is_dead);
    assert!((syndra.respawn_timer - 23.5).abs() < 1e-9);
    assert_eq!(syndra.items[0].count, 2);
}

#[test]
fn game_data_fields() {
    let data = fixture();
    assert_eq!(data.game_data.game_mode, "CLASSIC");
    assert_eq!(data.game_data.map_name, "Map11");
    assert_eq!(data.game_data.map_number, 11);
    assert_eq!(data.game_data.map_terrain, "Infernal");
    assert!((data.game_data.game_time - 1512.348).abs() < 1e-9);
}

#[test]
fn event_fields() {
    let data = fixture();
    let events = &data.events.events;
    assert_eq!(events.len(), 18);
    assert_eq!(events[0].kind(), EventKind::GameStart);
    assert_eq!(events[3].kind(), EventKind::FirstBlood);
    assert_eq!(events[3].recipient.as_deref(), Some("Quiet Fern"));

    let kill = &events[2];
    assert_eq!(kill.kind(), EventKind::ChampionKill);
    assert_eq!(kill.victim_name.as_deref(), Some("Copper Fox"));
    assert_eq!(kill.assisters, ["Paper Comet"]);

    let stolen = &events[8];
    assert_eq!(stolen.kind(), EventKind::DragonKill);
    assert_eq!(stolen.dragon(), Some(DragonType::Earth));
    assert!(stolen.stolen);
    assert!(!events[4].stolen);

    assert_eq!(events[5].kind(), EventKind::HordeKill);
    assert_eq!(
        events[10].turret_killed.as_deref(),
        Some("Turret_T1_L_03_A")
    );
    assert_eq!(events[12].kill_streak, Some(2));
    assert_eq!(events[15].acer.as_deref(), Some("Salt Harbor"));
    assert_eq!(events[15].acing_team, Some(Team::Order));
    assert_eq!(events[16].inhib_killed.as_deref(), Some("Barracks_T2_C1"));
}

#[test]
fn unknown_event_keeps_raw_name_and_fields() {
    let data = fixture();
    let event = data.events.events.last().expect("has events");
    assert_eq!(event.kind(), EventKind::Unknown("FeatUnlocked".to_owned()));
    assert_eq!(event.event_name, "FeatUnlocked");
    assert_eq!(event.extra["Feat"], "SomethingNew");
    assert_eq!(event.extra["Team"], "ORDER");
}

#[test]
fn stolen_accepts_bool_and_missing() {
    let json = r#"{"Events":[
        {"EventID":1,"EventName":"BaronKill","EventTime":1.0,"Stolen":true},
        {"EventID":2,"EventName":"BaronKill","EventTime":2.0,"Stolen":"TRUE"},
        {"EventID":3,"EventName":"BaronKill","EventTime":3.0},
        {"EventID":4,"EventName":"BaronKill","EventTime":4.0,"Stolen":null}
    ]}"#;
    let events: rl_live_client::models::Events = serde_json::from_str(json).expect("parses");
    let stolen: Vec<bool> = events.events.iter().map(|e| e.stolen).collect();
    assert_eq!(stolen, [true, true, false, false]);
}

#[test]
fn legacy_spectator_payload() {
    let data: AllGameData = serde_json::from_str(LEGACY).expect("legacy parses");
    let me = data.active_player.expect("object present");
    assert!(me.error.is_some());
    assert_eq!(me.level, 0);
    assert_eq!(data.all_players[0].summoner_name, "Old Name One");
    assert_eq!(data.all_players[0].riot_id, "");
    assert!(data.all_players[1].is_bot);
    assert_eq!(data.all_players[1].scores.kills, 0);
    let end = data.events.events.last().expect("has events");
    assert_eq!(end.kind(), EventKind::GameEnd);
    assert_eq!(end.result.as_deref(), Some("Win"));
}

#[test]
fn empty_object_parses() {
    let data: AllGameData = serde_json::from_str("{}").expect("parses");
    assert!(data.active_player.is_none());
    assert!(data.all_players.is_empty());
}

/// ARAM Mayhem sends `"runes": null` for every player. Before this was
/// accepted, every snapshot of such a game failed and no overlay showed.
#[test]
fn null_objects_and_lists_parse_as_empty() {
    let json = r#"{
        "activePlayer": {"riotId": "Moonlit Fox#0001", "championStats": null,
                         "abilities": {"Q": null}, "fullRunes": null},
        "allPlayers": [{"riotId": "Moonlit Fox#0001", "level": 7, "runes": null,
                        "items": null, "scores": null, "summonerSpells": null}],
        "events": {"Events": [{"EventName": "GameStart", "Assisters": null}]},
        "gameData": {"gameMode": "KIWI", "gameTime": 169.4, "mapNumber": 12}
    }"#;
    let data: AllGameData = serde_json::from_str(json).expect("parses");
    let player = &data.all_players[0];
    assert_eq!(player.level, 7);
    assert_eq!(player.runes.keystone.id, 0);
    assert!(player.items.is_empty());
    assert!(data.events.events[0].assisters.is_empty());
    assert_eq!(data.game_data.map_number, 12);

    let empty: AllGameData =
        serde_json::from_str(r#"{"allPlayers": null, "events": null, "gameData": null}"#)
            .expect("parses");
    assert!(empty.all_players.is_empty());
}

#[test]
fn unknown_team_value() {
    let player: rl_live_client::models::Player =
        serde_json::from_str(r#"{"team":"NEUTRAL"}"#).expect("parses");
    assert_eq!(player.team, Team::Unknown);
}

#[test]
fn every_documented_event_name_is_known() {
    for name in [
        "GameStart",
        "MinionsSpawning",
        "FirstBrick",
        "FirstBlood",
        "TurretKilled",
        "InhibKilled",
        "InhibRespawningSoon",
        "InhibRespawned",
        "DragonKill",
        "HeraldKill",
        "HordeKill",
        "BaronKill",
        "AtakhanKill",
        "ChampionKill",
        "Multikill",
        "Ace",
        "GameEnd",
    ] {
        assert!(
            !matches!(EventKind::from_name(name), EventKind::Unknown(_)),
            "{name} should be known"
        );
    }
}
