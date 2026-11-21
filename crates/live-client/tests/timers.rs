use rl_live_client::models::{AllGameData, GameEvent, Player, Team};
use rl_live_client::timers::{
    CampKind, CampTimer, Lane, ObjectiveKind, ObjectiveTimer, ObjectiveTracker, TIMINGS,
    TimerState, credited_team, parse_inhibitor, team_of,
};

const FIXTURE: &str = include_str!("fixtures/allgamedata.json");
const LEGACY: &str = include_str!("fixtures/legacy_spectator.json");

fn player(riot_id: &str, summoner_name: &str, team: Team) -> Player {
    Player {
        riot_id: riot_id.to_owned(),
        riot_id_game_name: riot_id.split('#').next().unwrap_or_default().to_owned(),
        summoner_name: summoner_name.to_owned(),
        team,
        ..Player::default()
    }
}

fn kill(name: &str, time: f64, killer: &str) -> GameEvent {
    GameEvent {
        event_name: name.to_owned(),
        event_time: time,
        killer_name: Some(killer.to_owned()),
        ..GameEvent::default()
    }
}

fn dragon(time: f64, killer: &str, kind: &str) -> GameEvent {
    GameEvent {
        dragon_type: Some(kind.to_owned()),
        ..kill("DragonKill", time, killer)
    }
}

fn inhib(time: f64, id: &str) -> GameEvent {
    GameEvent {
        inhib_killed: Some(id.to_owned()),
        ..kill("InhibKilled", time, "Blue One")
    }
}

/// Blue One#EUW (ORDER) and Red One#EUW (CHAOS) on Summoner's Rift.
fn game(now: f64, events: Vec<GameEvent>) -> AllGameData {
    let mut data = AllGameData::default();
    data.game_data.map_number = 11;
    data.game_data.game_time = now;
    data.all_players = vec![
        player("Blue One#EUW", "Blue One#EUW", Team::Order),
        player("Red One#EUW", "Red One#EUW", Team::Chaos),
    ];
    data.events.events = events;
    data
}

fn find(timers: &[ObjectiveTimer], kind: ObjectiveKind) -> &ObjectiveTimer {
    timers
        .iter()
        .find(|t| t.kind == kind)
        .unwrap_or_else(|| panic!("no {kind:?} timer in {timers:?}"))
}

fn inhibitor(timers: &[ObjectiveTimer], team: Team, lane: Lane) -> &ObjectiveTimer {
    timers
        .iter()
        .find(|t| t.kind == ObjectiveKind::Inhibitor { lane } && t.team_side == Some(team))
        .unwrap_or_else(|| panic!("no {team:?} {lane:?} inhibitor"))
}

#[test]
fn timing_table_values() {
    assert_eq!(TIMINGS.dragon_first_spawn, 300.0);
    assert_eq!(TIMINGS.baron_first_spawn, 1200.0);
    assert_eq!(TIMINGS.herald_spawn, 900.0);
    assert_eq!(TIMINGS.herald_despawn, 1185.0);
    assert_eq!(TIMINGS.voidgrubs_spawn, 480.0);
    assert_eq!(TIMINGS.voidgrubs_despawn, 885.0);
    assert_eq!(TIMINGS.atakhan_spawn, None);
    assert_eq!(TIMINGS.inhibitor_respawn, 300.0);
}

#[test]
fn start_of_game() {
    let timers = ObjectiveTracker::update(&game(60.0, vec![]));
    // dragon, baron, herald, voidgrubs, six inhibitors; Atakhan is not in the game.
    assert_eq!(timers.len(), 10);
    assert_eq!(
        find(&timers, ObjectiveKind::Dragon).state,
        TimerState::NotSpawned { spawns_at: 300.0 }
    );
    assert_eq!(
        find(&timers, ObjectiveKind::Baron).state,
        TimerState::NotSpawned { spawns_at: 1200.0 }
    );
    assert_eq!(
        find(&timers, ObjectiveKind::Herald).state,
        TimerState::NotSpawned { spawns_at: 900.0 }
    );
    assert_eq!(
        find(&timers, ObjectiveKind::Voidgrubs).state,
        TimerState::NotSpawned { spawns_at: 480.0 }
    );
    assert!(
        timers
            .iter()
            .all(|t| t.team_side.is_none() || matches!(t.kind, ObjectiveKind::Inhibitor { .. }))
    );
    assert!(!timers.iter().any(|t| t.kind == ObjectiveKind::Atakhan));
}

#[test]
fn not_summoners_rift_has_no_timers() {
    let mut data = game(600.0, vec![]);
    data.game_data.map_number = 12;
    assert!(ObjectiveTracker::update(&data).is_empty());
}

#[test]
fn dragon_respawn_and_side() {
    let events = vec![dragon(330.0, "Red One", "Fire")];
    let timers = ObjectiveTracker::update(&game(400.0, events.clone()));
    let d = find(&timers, ObjectiveKind::Dragon);
    assert_eq!(d.state, TimerState::Respawning { at: 630.0 });
    assert_eq!(d.team_side, Some(Team::Chaos));
    assert_eq!(d.remaining(400.0), Some(230.0));
    assert_eq!(d.label, "Dragon (Blue 0, Red 1)");

    let timers = ObjectiveTracker::update(&game(630.0, events));
    assert_eq!(
        find(&timers, ObjectiveKind::Dragon).state,
        TimerState::Alive
    );
}

#[test]
fn soul_turns_dragon_into_elder() {
    let events = vec![
        dragon(300.0, "Blue One", "Fire"),
        dragon(600.0, "Red One", "Water"),
        dragon(900.0, "Blue One", "Air"),
        dragon(1200.0, "Blue One", "Air"),
        dragon(1500.0, "Blue One#EUW", "Air"),
    ];
    let timers = ObjectiveTracker::update(&game(1600.0, events.clone()));
    assert!(!timers.iter().any(|t| t.kind == ObjectiveKind::Dragon));
    let elder = find(&timers, ObjectiveKind::Elder);
    assert_eq!(elder.state, TimerState::NotSpawned { spawns_at: 1860.0 });
    assert_eq!(elder.team_side, Some(Team::Order));

    let timers = ObjectiveTracker::update(&game(1900.0, events.clone()));
    assert_eq!(find(&timers, ObjectiveKind::Elder).state, TimerState::Alive);

    let mut with_elder = events;
    with_elder.push(dragon(1950.0, "Red One", "Elder"));
    let timers = ObjectiveTracker::update(&game(2000.0, with_elder));
    let elder = find(&timers, ObjectiveKind::Elder);
    assert_eq!(elder.state, TimerState::Respawning { at: 2310.0 });
    assert_eq!(elder.team_side, Some(Team::Chaos));
}

#[test]
fn three_each_is_not_soul() {
    let events = vec![
        dragon(300.0, "Blue One", "Fire"),
        dragon(600.0, "Red One", "Water"),
        dragon(900.0, "Blue One", "Water"),
        dragon(1200.0, "Red One", "Water"),
        dragon(1500.0, "Blue One", "Water"),
        dragon(1800.0, "Red One", "Water"),
    ];
    let timers = ObjectiveTracker::update(&game(1850.0, events));
    let d = find(&timers, ObjectiveKind::Dragon);
    assert_eq!(d.state, TimerState::Respawning { at: 2100.0 });
    assert_eq!(d.label, "Dragon (Blue 3, Red 3)");
}

#[test]
fn baron_first_spawn_and_respawn() {
    let timers = ObjectiveTracker::update(&game(1250.0, vec![]));
    assert_eq!(find(&timers, ObjectiveKind::Baron).state, TimerState::Alive);

    let events = vec![kill("BaronKill", 1300.0, "Red One#EUW")];
    let timers = ObjectiveTracker::update(&game(1400.0, events.clone()));
    let baron = find(&timers, ObjectiveKind::Baron);
    assert_eq!(baron.state, TimerState::Respawning { at: 1660.0 });
    assert_eq!(baron.team_side, Some(Team::Chaos));

    let timers = ObjectiveTracker::update(&game(1660.0, events));
    assert_eq!(find(&timers, ObjectiveKind::Baron).state, TimerState::Alive);
}

#[test]
fn herald_window() {
    let alive = ObjectiveTracker::update(&game(1000.0, vec![]));
    assert_eq!(find(&alive, ObjectiveKind::Herald).state, TimerState::Alive);

    let despawned = ObjectiveTracker::update(&game(1185.0, vec![]));
    let herald = find(&despawned, ObjectiveKind::Herald);
    assert_eq!(herald.state, TimerState::Gone);
    assert_eq!(herald.team_side, None);

    let taken =
        ObjectiveTracker::update(&game(1000.0, vec![kill("HeraldKill", 950.0, "Blue One")]));
    let herald = find(&taken, ObjectiveKind::Herald);
    assert_eq!(herald.state, TimerState::Gone);
    assert_eq!(herald.team_side, Some(Team::Order));
}

#[test]
fn voidgrubs_count_and_despawn() {
    let two = vec![
        kill("HordeKill", 500.0, "Red One"),
        kill("HordeKill", 503.0, "Red One"),
    ];
    let timers = ObjectiveTracker::update(&game(510.0, two.clone()));
    let grubs = find(&timers, ObjectiveKind::Voidgrubs);
    assert_eq!(grubs.state, TimerState::Alive);
    assert_eq!(grubs.team_side, Some(Team::Chaos));
    assert_eq!(grubs.label, "Voidgrubs (Blue 0, Red 2)");

    let mut three = two.clone();
    three.push(kill("HordeKill", 506.0, "Blue One"));
    let timers = ObjectiveTracker::update(&game(510.0, three));
    assert_eq!(
        find(&timers, ObjectiveKind::Voidgrubs).state,
        TimerState::Gone
    );

    let timers = ObjectiveTracker::update(&game(885.0, two));
    assert_eq!(
        find(&timers, ObjectiveKind::Voidgrubs).state,
        TimerState::Gone
    );
}

#[test]
fn atakhan_only_when_seen() {
    let timers =
        ObjectiveTracker::update(&game(1300.0, vec![kill("AtakhanKill", 1250.0, "Blue One")]));
    let atakhan = find(&timers, ObjectiveKind::Atakhan);
    assert_eq!(atakhan.state, TimerState::Gone);
    assert_eq!(atakhan.team_side, Some(Team::Order));
}

#[test]
fn inhibitor_respawn() {
    let events = vec![
        inhib(1500.0, "Barracks_T2_R1"),
        inhib(1510.0, "Barracks_T1_L1"),
    ];
    let timers = ObjectiveTracker::update(&game(1600.0, events.clone()));
    let red_bot = inhibitor(&timers, Team::Chaos, Lane::Bot);
    assert_eq!(red_bot.state, TimerState::Respawning { at: 1800.0 });
    assert_eq!(red_bot.label, "Red Bot Inhibitor");
    let blue_top = inhibitor(&timers, Team::Order, Lane::Top);
    assert_eq!(blue_top.state, TimerState::Respawning { at: 1810.0 });
    assert_eq!(
        inhibitor(&timers, Team::Order, Lane::Mid).state,
        TimerState::Alive
    );

    let timers = ObjectiveTracker::update(&game(1805.0, events));
    assert_eq!(
        inhibitor(&timers, Team::Chaos, Lane::Bot).state,
        TimerState::Alive
    );
    assert_eq!(
        inhibitor(&timers, Team::Order, Lane::Top).state,
        TimerState::Respawning { at: 1810.0 }
    );
}

#[test]
fn inhibitor_names() {
    assert_eq!(
        parse_inhibitor("Barracks_T1_L1"),
        Some((Team::Order, Lane::Top))
    );
    assert_eq!(
        parse_inhibitor("Barracks_T1_C1"),
        Some((Team::Order, Lane::Mid))
    );
    assert_eq!(
        parse_inhibitor("Barracks_T1_R1"),
        Some((Team::Order, Lane::Bot))
    );
    assert_eq!(
        parse_inhibitor("Barracks_T2_L1"),
        Some((Team::Chaos, Lane::Top))
    );
    assert_eq!(
        parse_inhibitor("Barracks_T2_C1"),
        Some((Team::Chaos, Lane::Mid))
    );
    assert_eq!(
        parse_inhibitor("Barracks_T2_R1"),
        Some((Team::Chaos, Lane::Bot))
    );
    assert_eq!(parse_inhibitor("Barracks_T3_L1"), None);
    assert_eq!(parse_inhibitor("Turret_T1_L_03_A"), None);
    assert_eq!(parse_inhibitor("Barracks_T1_L1_extra"), None);
    assert_eq!(parse_inhibitor(""), None);
}

#[test]
fn side_mapping_by_name_forms() {
    let players = vec![
        player("New Name#EUW", "New Name#EUW", Team::Order),
        player("", "Legacy Name", Team::Chaos),
    ];
    assert_eq!(team_of(&players, "New Name#EUW"), Some(Team::Order));
    assert_eq!(team_of(&players, "New Name"), Some(Team::Order));
    assert_eq!(team_of(&players, "Legacy Name"), Some(Team::Chaos));
    assert_eq!(team_of(&players, "SRU_Dragon_Fire6.1.1"), None);
    assert_eq!(team_of(&players, "Minion_T200L0S11N0102"), None);
    assert_eq!(team_of(&players, ""), None);

    // Killer is not a player: fall back to the first known assister.
    let mut event = kill("BaronKill", 1300.0, "Turret_T2_L_03_A");
    event.assisters = vec!["Nobody".to_owned(), "Legacy Name".to_owned()];
    assert_eq!(credited_team(&players, &event), Some(Team::Chaos));
    event.assisters.clear();
    assert_eq!(credited_team(&players, &event), None);
}

#[test]
fn fixture_snapshot() {
    let data: AllGameData = serde_json::from_str(FIXTURE).expect("fixture parses");
    let timers = ObjectiveTracker::update(&data);
    assert_eq!(timers.len(), 10);

    let d = find(&timers, ObjectiveKind::Dragon);
    assert_eq!(d.state, TimerState::Alive);
    assert_eq!(d.team_side, Some(Team::Order));
    assert_eq!(d.label, "Dragon (Blue 2, Red 1)");

    let baron = find(&timers, ObjectiveKind::Baron);
    assert_eq!(baron.team_side, Some(Team::Order));
    match baron.state {
        TimerState::Respawning { at } => assert!((at - 1665.4).abs() < 1e-9),
        other => panic!("unexpected baron state {other:?}"),
    }

    let herald = find(&timers, ObjectiveKind::Herald);
    assert_eq!(
        (herald.state, herald.team_side),
        (TimerState::Gone, Some(Team::Chaos))
    );

    let grubs = find(&timers, ObjectiveKind::Voidgrubs);
    assert_eq!(
        (grubs.state, grubs.team_side),
        (TimerState::Gone, Some(Team::Order))
    );

    let red_mid = inhibitor(&timers, Team::Chaos, Lane::Mid);
    assert!(matches!(red_mid.state, TimerState::Respawning { at } if (at - 1720.8).abs() < 1e-9));
}

#[test]
fn legacy_summoner_name_killer() {
    let data: AllGameData = serde_json::from_str(LEGACY).expect("legacy parses");
    let timers = ObjectiveTracker::update(&data);
    let d = find(&timers, ObjectiveKind::Dragon);
    assert_eq!(d.team_side, Some(Team::Order));
    assert_eq!(d.state, TimerState::Alive);
}

#[test]
fn camp_timers() {
    for kind in CampKind::ALL {
        let timing = kind.timing();
        assert!(timing.first_spawn > 0.0 && timing.respawn > 0.0, "{kind:?}");
    }
    let blue = CampTimer::start(CampKind::Blue, 100.0);
    assert_eq!(blue.respawns_at(), 400.0);
    assert_eq!(blue.remaining(250.0), 150.0);
    assert!(!blue.is_up(399.9));
    assert!(blue.is_up(400.0));
    assert_eq!(blue.remaining(500.0), 0.0);

    assert_eq!(CampTimer::start(CampKind::Red, 0.0).respawns_at(), 300.0);
    assert_eq!(CampTimer::start(CampKind::Gromp, 0.0).respawns_at(), 135.0);
    assert_eq!(CampTimer::start(CampKind::Wolves, 0.0).respawns_at(), 135.0);
    assert_eq!(
        CampTimer::start(CampKind::Raptors, 0.0).respawns_at(),
        135.0
    );
    assert_eq!(CampTimer::start(CampKind::Krugs, 0.0).respawns_at(), 135.0);
    assert_eq!(
        CampTimer::start(CampKind::Scuttle, 0.0).respawns_at(),
        150.0
    );
    assert_eq!(CampKind::Scuttle.timing().first_spawn, 175.0);
    assert_eq!(CampKind::Gromp.timing().first_spawn, 67.0);
    assert_eq!(CampKind::Blue.timing().first_spawn, 55.0);
}
