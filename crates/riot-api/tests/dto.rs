//! Decoding tests against hand-built fixtures shaped like real Riot responses.

use rl_riot_api::dto::*;

fn fixture<T: serde::de::DeserializeOwned>(name: &str) -> T {
    let path = format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
    let text = std::fs::read_to_string(&path).expect("read fixture");
    serde_json::from_str(&text).expect("decode fixture")
}

#[test]
fn match_decodes() {
    let m: MatchDto = fixture("match.json");
    assert_eq!(m.metadata.match_id, "EUW1_7000000001");
    assert_eq!(m.metadata.participants.len(), 10);
    let info = &m.info;
    assert_eq!(info.queue_id, 420);
    assert_eq!(info.map_id, 11);
    assert_eq!(info.game_duration, 1835);
    assert_eq!(info.game_version, "14.23.636.6528");
    assert_eq!(info.platform_id, "EUW1");
    assert_eq!(info.game_creation, 1_732_000_000_000);
    assert_eq!(info.game_start_timestamp, 1_732_000_060_000);
    assert_eq!(info.participants.len(), 10);

    let jinx = &info.participants[3];
    assert_eq!(jinx.champion_name, "Jinx");
    assert_eq!(jinx.champion_id, 222);
    assert_eq!(jinx.team_position, "BOTTOM");
    assert_eq!(jinx.individual_position, "BOTTOM");
    assert_eq!(jinx.riot_id_game_name.as_deref(), Some("Player4"));
    assert_eq!(jinx.riot_id_tagline.as_deref(), Some("EUW"));
    assert!(jinx.win);
    assert_eq!(jinx.items(), [3071, 3047, 6333, 3053, 0, 1054, 3340]);
    assert_eq!(jinx.total_minions_killed, 190);
    assert_eq!((jinx.summoner1_id, jinx.summoner2_id), (12, 14));
    assert_eq!(info.participants[1].summoner1_id, 11, "Smite");

    let perks = &jinx.perks;
    assert_eq!(perks.stat_perks.offense, 5005);
    assert_eq!(perks.stat_perks.flex, 5008);
    assert_eq!(perks.stat_perks.defense, 5011);
    let primary = perks.primary().expect("primary");
    assert_eq!(primary.style, 8000);
    let ids: Vec<i64> = primary.selections.iter().map(|s| s.perk).collect();
    assert_eq!(ids, [8010, 9111, 9104, 8299]);
    assert_eq!(primary.selections[0].var1, 500);
    let secondary = perks.secondary().expect("secondary");
    assert_eq!(secondary.style, 8400);
    assert_eq!(secondary.selections.len(), 2);

    // Non-ASCII tags survive.
    assert_eq!(info.participants[2].riot_id_tagline.as_deref(), Some("ÄÖ1"));

    let blue = &info.teams[0];
    assert_eq!(blue.team_id, 100);
    assert!(blue.win);
    assert_eq!(blue.bans[0].champion_id, 157);
    assert_eq!(blue.bans[1].champion_id, -1);
    assert_eq!(blue.objectives.horde.map(|o| o.kills), Some(4));
    assert_eq!(blue.objectives.atakhan.map(|o| o.first), Some(true));
    let red = &info.teams[1];
    assert!(!red.win);
    assert_eq!(
        red.objectives.atakhan, None,
        "objective missing in older games"
    );
    assert_eq!(red.objectives.dragon.map(|o| o.first), Some(true));
}

#[test]
fn timeline_decodes_item_and_skill_events() {
    let t: TimelineDto = fixture("timeline.json");
    assert_eq!(t.metadata.match_id, "EUW1_7000000001");
    assert_eq!(t.info.frame_interval, 60000);
    assert_eq!(t.info.frames.len(), 3);
    assert_eq!(t.info.frames[1].participant_frames.len(), 10);
    assert_eq!(t.info.frames[1].participant_frames["4"].total_gold, 500);
    assert_eq!(
        t.puuid_of(4),
        Some("puuid-04-xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx")
    );
    assert_eq!(t.puuid_of(11), None);

    let mine: Vec<&TimelineEventDto> = t.events().filter(|e| e.participant_id == Some(4)).collect();
    let kinds: Vec<&EventType> = mine.iter().map(|e| &e.kind).collect();
    assert_eq!(
        kinds,
        [
            &EventType::ItemPurchased,
            &EventType::ItemPurchased,
            &EventType::ItemUndo,
            &EventType::ItemPurchased,
            &EventType::SkillLevelUp,
            &EventType::LevelUp,
            &EventType::SkillLevelUp,
            &EventType::ItemDestroyed,
            &EventType::ItemSold,
        ]
    );
    let undo = mine[2];
    assert_eq!(undo.before_id, Some(2003));
    assert_eq!(undo.after_id, Some(0));
    assert_eq!(undo.gold_gain, Some(50));
    assert_eq!(mine[0].item_id, Some(1055));
    assert_eq!(mine[4].skill_slot, Some(1));
    assert_eq!(mine[4].level_up_type.as_deref(), Some("NORMAL"));
    assert_eq!(mine[6].skill_slot, Some(3));

    // Unmodelled events keep their type name.
    let other: Vec<&str> = t
        .events()
        .filter(|e| matches!(e.kind, EventType::Other(_)))
        .map(|e| e.kind.as_str())
        .collect();
    assert_eq!(
        other,
        ["PAUSE_END", "WARD_PLACED", "CHAMPION_KILL", "GAME_END"]
    );
}

#[test]
fn event_type_round_trips() {
    for name in [
        "ITEM_PURCHASED",
        "ITEM_UNDO",
        "ITEM_SOLD",
        "SKILL_LEVEL_UP",
        "DRAGON_SOUL_GIVEN",
    ] {
        let kind: EventType = serde_json::from_str(&format!("\"{name}\"")).expect("decode");
        assert_eq!(kind.as_str(), name);
        assert_eq!(
            serde_json::to_string(&kind).expect("encode"),
            format!("\"{name}\"")
        );
    }
}

#[test]
fn account_and_summoner_decode() {
    let a: AccountDto = fixture("account.json");
    assert_eq!(a.game_name.as_deref(), Some("Player1"));
    assert_eq!(a.tag_line.as_deref(), Some("EUW"));
    let a: AccountDto = serde_json::from_str(r#"{"puuid":"p"}"#).expect("decode");
    assert_eq!(a.game_name, None);

    let s: SummonerDto = fixture("summoner.json");
    assert_eq!(s.summoner_level, 312);
    assert_eq!(s.profile_icon_id, 4568);
    // Newer responses no longer include the summoner id.
    let s: SummonerDto = serde_json::from_str(
        r#"{"puuid":"p","profileIconId":1,"revisionDate":2,"summonerLevel":3}"#,
    )
    .expect("decode");
    assert_eq!(s.id, None);
}

#[test]
fn league_types_decode() {
    let entries: Vec<LeagueEntryDto> = fixture("league_entries.json");
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[0].queue_type, "RANKED_SOLO_5x5");
    assert_eq!(entries[0].tier.as_deref(), Some("EMERALD"));
    assert_eq!(entries[0].rank.as_deref(), Some("II"));
    assert_eq!(entries[0].summoner_id, None);
    assert_eq!(entries[0].league_points, 57);
    assert_eq!(
        entries[1].mini_series.as_ref().map(|m| m.progress.as_str()),
        Some("WNN")
    );

    let ladder: LeagueListDto = fixture("challenger.json");
    assert_eq!(ladder.tier, "CHALLENGER");
    assert_eq!(ladder.queue.as_deref(), Some("RANKED_SOLO_5x5"));
    assert_eq!(ladder.entries.len(), 2);
    assert!(ladder.entries[0].puuid.is_some());
    assert_eq!(ladder.entries[0].summoner_id, None);
    assert_eq!(
        ladder.entries[1].summoner_id.as_deref(),
        Some("enc-sid-legacy")
    );
    assert_eq!(ladder.entries[0].league_points, 1520);
}

#[test]
fn masteries_and_active_game_decode() {
    let m: Vec<ChampionMasteryDto> = fixture("masteries.json");
    assert_eq!(m.len(), 2);
    assert_eq!(m[0].champion_id, 266);
    assert_eq!(m[0].champion_points, 512_345);
    assert_eq!(
        m[0].milestone_grades.as_deref(),
        Some(&["S-".to_owned(), "A+".to_owned()][..])
    );
    assert_eq!(m[1].milestone_grades, None);

    let g: CurrentGameInfo = fixture("active_game.json");
    assert_eq!(g.game_queue_config_id, Some(420));
    assert_eq!(g.participants.len(), 10);
    assert_eq!(g.participants[0].riot_id.as_deref(), Some("Player1#EUW"));
    let perks = g.participants[0].perks.as_ref().expect("perks");
    assert_eq!(perks.perk_ids.len(), 9);
    assert_eq!(perks.perk_style, 8000);
    assert_eq!(g.banned_champions[1].champion_id, -1);
}

#[test]
fn match_ids_decode() {
    let ids: Vec<String> = fixture("match_ids.json");
    assert_eq!(ids, ["EUW1_7000000001", "EUW1_7000000000"]);
}
