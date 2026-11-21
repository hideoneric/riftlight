//! Demo mode: synthetic data so every page renders without a League client.
//!
//! With `RIFTLIGHT_DEMO=1` the app does not start the engine. Instead:
//! - [`initial_events`] fills `AppState` at startup with invented data: a
//!   summoner with ranks and 20 games, a champion select in progress with
//!   both teams and a build, a live game with players, events and timers,
//!   a summoner search result and crawler progress.
//! - [`start_backend`] runs a small stand-in for the engine on its own
//!   thread. It loads Data Dragon static data from the cache (downloading
//!   only what is missing, so offline it still works with placeholders),
//!   serves image requests, answers tier list, champion page and search
//!   requests with synthetic data, ticks the live game clock and runs the
//!   camp timer buttons. Settings changes are echoed back and never saved.
//!
//! All player names, numbers and builds here are made up. Champion, item,
//! rune and spell ids are the game's public ids, so icons resolve.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use rl_engine::blitz::ChampionRoleStats;
use rl_engine::ddragon::{DataDragon, StaticData};
use rl_engine::lcu::GameflowPhase;
use rl_engine::lcu::models::{
    MatchHistory, MatchHistoryGame, MatchHistoryGames, MatchParticipant, ParticipantIdentity,
    ParticipantPlayer, ParticipantStats, RankedQueueStats, RankedStats, Summoner,
};
use rl_engine::live_client::models::{
    ActivePlayer, Events, GameData, GameEvent, Item, Player, Scores, SummonerSpell, SummonerSpells,
    Team,
};
use rl_engine::live_client::{AllGameData, CampKind, CampTimer, ObjectiveTracker};
use rl_engine::planner::MyPick;
use rl_engine::riot_api::dto::{
    AccountDto, ChampionMasteryDto, InfoDto, LeagueEntryDto, MatchDto, MetadataDto, ParticipantDto,
    PerkStatsDto, PerkStyleDto, PerkStyleSelectionDto, PerksDto, SummonerDto,
};
use rl_engine::settings::ApiKey;
use rl_engine::stats::{
    Build, ChampionStats, CrawlProgress, CrawlState, Role, RunePage, Skill, TierEntry, TierGrade,
};
use rl_engine::{
    BuildOrigin, ChampSelectMember, ChampSelectView, ChampionBuildView, Command, ConnectionState,
    Counters, EngineEvent, ImportReport, LiveGameSnapshot, Paths, RankView, Settings, SourcedBuild,
    SummonerProfile,
};

use crate::views::Page;

/// Patch shown on synthetic builds and tier lists.
const PATCH: &str = "16.23";
/// PUUID of the demo player.
const ME_PUUID: &str = "demo-puuid-moonlit-fox";
/// Riot ID of the demo player.
const ME_NAME: &str = "Moonlit Fox";
const ME_TAG: &str = "DEMO";
/// Game clock of the live game when the app starts, in seconds.
const LIVE_START_TIME: f64 = 1412.0;

/// True when `RIFTLIGHT_DEMO=1`.
pub fn enabled() -> bool {
    std::env::var("RIFTLIGHT_DEMO").is_ok_and(|v| v.trim() == "1")
}

/// The page named by `RIFTLIGHT_PAGE`, if any.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartPage {
    /// A main window page.
    Page(Page),
    /// Champions with the detail panel open for a demo champion.
    ChampionDetail,
    /// Live Game, plus the overlay window.
    Overlay,
}

impl StartPage {
    /// Reads `RIFTLIGHT_PAGE`. Unknown values are logged and ignored.
    pub fn from_env() -> Option<StartPage> {
        let value = std::env::var("RIFTLIGHT_PAGE").ok()?;
        let page = match value.trim() {
            "home" => StartPage::Page(Page::Home),
            "champ_select" => StartPage::Page(Page::ChampSelect),
            "champions" => StartPage::Page(Page::Champions),
            "champion_detail" => StartPage::ChampionDetail,
            "live_game" => StartPage::Page(Page::LiveGame),
            "search" => StartPage::Page(Page::Search),
            "settings" => StartPage::Page(Page::Settings),
            "overlay" => StartPage::Overlay,
            other => {
                tracing::warn!(page = other, "unknown RIFTLIGHT_PAGE, ignored");
                return None;
            }
        };
        Some(page)
    }

    /// The main window page to show.
    pub fn page(self) -> Page {
        match self {
            StartPage::Page(page) => page,
            StartPage::ChampionDetail => Page::Champions,
            StartPage::Overlay => Page::LiveGame,
        }
    }
}

/// Champion shown by `RIFTLIGHT_PAGE=champion_detail` (Ahri, mid).
pub const DETAIL_CHAMPION: (i64, Role) = (103, Role::Middle);

/// Settings for demo mode: defaults with a placeholder API key, so the
/// pages that need a key render their content. The overlay is on only when
/// asked for. These settings are never written to disk.
pub fn settings(start: Option<StartPage>) -> Settings {
    let mut settings = Settings {
        riot_api_key: Some(ApiKey("RGAPI-00000000-demo".to_owned())),
        ..Settings::default()
    };
    settings.overlay.enabled = start == Some(StartPage::Overlay);
    settings
}

// ---------------------------------------------------------------- champions

/// Champions the fixtures use: key, Data Dragon id, name.
const CHAMPIONS: [(i64, &str, &str); 30] = [
    (103, "Ahri", "Ahri"),
    (64, "LeeSin", "Lee Sin"),
    (222, "Jinx", "Jinx"),
    (412, "Thresh", "Thresh"),
    (122, "Darius", "Darius"),
    (86, "Garen", "Garen"),
    (254, "Vi", "Vi"),
    (134, "Syndra", "Syndra"),
    (145, "Kaisa", "Kai'Sa"),
    (89, "Leona", "Leona"),
    (61, "Orianna", "Orianna"),
    (99, "Lux", "Lux"),
    (238, "Zed", "Zed"),
    (157, "Yasuo", "Yasuo"),
    (81, "Ezreal", "Ezreal"),
    (875, "Sett", "Sett"),
    (104, "Graves", "Graves"),
    (111, "Nautilus", "Nautilus"),
    (51, "Caitlyn", "Caitlyn"),
    (24, "Jax", "Jax"),
    (234, "Viego", "Viego"),
    (117, "Lulu", "Lulu"),
    (21, "MissFortune", "Miss Fortune"),
    (516, "Ornn", "Ornn"),
    (113, "Sejuani", "Sejuani"),
    (54, "Malphite", "Malphite"),
    (67, "Vayne", "Vayne"),
    (25, "Morgana", "Morgana"),
    (1, "Annie", "Annie"),
    (22, "Ashe", "Ashe"),
];

/// Champion keys per role, best first, for tier lists.
fn role_pool(role: Role) -> [i64; 8] {
    match role {
        Role::Top => [122, 875, 24, 86, 516, 54, 157, 238],
        Role::Jungle => [64, 254, 234, 104, 113, 157, 24, 875],
        Role::Middle => [103, 134, 61, 99, 238, 157, 1, 81],
        Role::Bottom => [222, 145, 81, 51, 21, 67, 22, 157],
        Role::Utility => [412, 89, 111, 117, 25, 99, 54, 22],
    }
}

fn champion(key: i64) -> (&'static str, &'static str) {
    CHAMPIONS
        .iter()
        .find(|c| c.0 == key)
        .map_or(("Annie", "Annie"), |c| (c.1, c.2))
}

/// The role a champion is listed under first.
fn main_role(key: i64) -> Role {
    Role::ALL
        .into_iter()
        .find(|r| role_pool(*r).contains(&key))
        .unwrap_or(Role::Middle)
}

/// Invented players.
const NAMES: [&str; 20] = [
    "Moonlit Fox",
    "Quiet Thunder",
    "Paper Lantern",
    "Ember Owl",
    "Ironbark",
    "Saltwind",
    "Velvet Comet",
    "Northbound",
    "Glass Harbor",
    "Slow Tide",
    "Copper Wren",
    "Midnight Kettle",
    "Frostline",
    "Wandering Pixel",
    "Lucky Anchor",
    "Hollow Pine",
    "Amber Drift",
    "Cinder Moth",
    "Static Bloom",
    "Rune Tinker",
];

// ---------------------------------------------------------------- builds

const Q: Skill = Skill::Q;
const W: Skill = Skill::W;
const E: Skill = Skill::E;
const R: Skill = Skill::R;

/// A plausible build for a role. Mid is an Ahri style mage build.
fn role_build(role: Role) -> Build {
    let (primary_style, sub_style, perks, spells) = match role {
        Role::Top => (
            8000,
            8400,
            [8010, 9111, 9104, 8299, 8444, 8451, 5008, 5008, 5011],
            [4, 12],
        ),
        Role::Jungle => (
            8100,
            8000,
            [8128, 8143, 8140, 8105, 9111, 9104, 5005, 5008, 5001],
            [4, 11],
        ),
        Role::Middle => (
            8100,
            8200,
            [8112, 8143, 8140, 8135, 8226, 8210, 5008, 5008, 5011],
            [4, 14],
        ),
        Role::Bottom => (
            8000,
            8300,
            [8005, 9111, 9104, 8014, 8304, 8345, 5005, 5008, 5011],
            [4, 7],
        ),
        Role::Utility => (
            8400,
            8300,
            [8465, 8463, 8473, 8453, 8345, 8347, 5007, 5008, 5011],
            [3, 4],
        ),
    };
    let (starting, core, boots, situational): (Vec<i64>, Vec<i64>, i64, Vec<i64>) = match role {
        Role::Top => (
            vec![1055, 2003],
            vec![6610, 3071, 3053],
            3047,
            vec![6333, 3075, 3742, 3026],
        ),
        Role::Jungle => (
            vec![1102, 2003],
            vec![6692, 3814, 6694],
            3111,
            vec![3026, 6333, 3156, 3071],
        ),
        Role::Middle => (
            vec![1056, 2003, 2003],
            vec![6655, 4645, 3089],
            3020,
            vec![3135, 3157, 3102, 4646],
        ),
        Role::Bottom => (
            vec![1055, 2003],
            vec![6672, 3031, 3046],
            3006,
            vec![3036, 3072, 3085, 3026],
        ),
        Role::Utility => (
            vec![3865, 2003, 2003],
            vec![3190, 3109, 3050],
            3047,
            vec![3107, 3222, 4005, 3075],
        ),
    };
    Build {
        runes: RunePage {
            primary_style,
            sub_style,
            perks,
        },
        spells,
        starting_items: starting,
        core_items: core,
        boots: Some(boots),
        situational_items: situational,
        skill_order: vec![Q, W, E, Q, Q, R, Q, E, Q, E, R, E, E, W, W, R, W, W],
        skill_max: [Q, E, W],
        games: 18_432,
        win_rate: 0.523,
    }
}

/// A build with a synthetic source label.
fn sourced(role: Role, tags: &[&str], games: u32, win_rate: f64) -> SourcedBuild {
    let mut build = role_build(role);
    build.games = games;
    build.win_rate = win_rate;
    let late_items = build.situational_items.iter().take(3).copied().collect();
    SourcedBuild {
        build,
        late_items,
        origin: BuildOrigin::Blitz,
        label: format!(
            "Demo data (synthetic) \u{b7} {} games \u{b7} patch {PATCH}",
            crate::format::format_count(games)
        ),
        patch: Some(PATCH.to_owned()),
        name_tags: tags.iter().map(|t| (*t).to_owned()).collect(),
        fallback: None,
    }
}

// ---------------------------------------------------------------- profile

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(0))
}

fn summoner() -> Summoner {
    Summoner {
        summoner_id: 4_242_001,
        account_id: 4_242_001,
        puuid: ME_PUUID.to_owned(),
        game_name: ME_NAME.to_owned(),
        tag_line: ME_TAG.to_owned(),
        profile_icon_id: 29,
        summoner_level: 287,
        percent_complete_for_next_level: 64,
        ..Summoner::default()
    }
}

fn ranked() -> RankedStats {
    let queue = |queue_type: &str, tier: &str, division: &str, lp, wins, losses| RankedQueueStats {
        queue_type: queue_type.to_owned(),
        tier: tier.to_owned(),
        division: division.to_owned(),
        league_points: lp,
        wins,
        losses,
        ..RankedQueueStats::default()
    };
    RankedStats {
        queues: vec![
            queue("RANKED_SOLO_5x5", "GOLD", "II", 63, 84, 71),
            queue("RANKED_FLEX_SR", "SILVER", "I", 12, 14, 11),
        ],
        ..RankedStats::default()
    }
}

/// Deterministic pseudo-random number in `0..n` from a seed.
fn pick(seed: usize, n: usize) -> usize {
    (seed.wrapping_mul(2_654_435_761) >> 7) % n.max(1)
}

/// Items of a finished game: the core, then situational items, a trinket.
fn finished_items(role: Role, seed: usize) -> [i64; 7] {
    let b = role_build(role);
    let mut items = [0; 7];
    let full = [
        b.core_items.first().copied().unwrap_or(0),
        b.core_items.get(1).copied().unwrap_or(0),
        b.boots.unwrap_or(0),
        b.core_items.get(2).copied().unwrap_or(0),
        b.situational_items.get(seed % 4).copied().unwrap_or(0),
        b.situational_items
            .get((seed + 1) % 4)
            .copied()
            .unwrap_or(0),
    ];
    let count = 3 + pick(seed, 4);
    items[..count].copy_from_slice(&full[..count]);
    items[6] = if role == Role::Utility { 3364 } else { 3340 };
    items
}

fn match_history() -> MatchHistory {
    let mine = [103, 61, 134, 99, 238, 103, 103, 61];
    let queues = [420, 420, 420, 440, 420, 450, 420, 400];
    let now = now_ms();
    let games = (0..20)
        .map(|i| {
            let champion_id = mine[pick(i + 3, mine.len())];
            let queue_id = queues[pick(i + 11, queues.len())];
            // Game 7 is a remake: short, with almost nothing done.
            let remake = i == 7;
            let duration = if remake {
                212
            } else {
                1_380 + pick(i, 900) as u64
            };
            let played = i64::from(!remake);
            let win = pick(i + 5, 100) < 56;
            let kills = played * (2 + pick(i + 1, 10) as i64);
            let deaths = played * pick(i + 2, 8) as i64;
            let assists = played * (3 + pick(i + 4, 12) as i64);
            let created = now - 3_600_000 * (2 + i as i64 * 5) - duration as i64 * 1000;
            let build = role_build(Role::Middle);
            let items = if remake {
                [1056, 2003, 0, 0, 0, 0, 3340]
            } else {
                finished_items(Role::Middle, i)
            };
            MatchHistoryGame {
                game_id: 7_000_000_000 + i as u64,
                platform_id: "EUW1".to_owned(),
                game_creation: u64::try_from(created).unwrap_or(0),
                game_duration: duration,
                queue_id,
                map_id: if queue_id == 450 { 12 } else { 11 },
                game_mode: if queue_id == 450 { "ARAM" } else { "CLASSIC" }.to_owned(),
                game_type: "MATCHED_GAME".to_owned(),
                participants: vec![MatchParticipant {
                    participant_id: 1,
                    team_id: 100,
                    champion_id,
                    spell1_id: 4,
                    spell2_id: if queue_id == 450 { 32 } else { 14 },
                    stats: ParticipantStats {
                        win,
                        kills,
                        deaths,
                        assists,
                        champ_level: if remake {
                            2
                        } else {
                            13 + pick(i + 6, 6) as i64
                        },
                        gold_earned: if remake {
                            900
                        } else {
                            9_000 + pick(i + 7, 6_000) as i64
                        },
                        total_minions_killed: if remake {
                            9
                        } else {
                            150 + pick(i + 8, 110) as i64
                        },
                        neutral_minions_killed: played * pick(i + 9, 12) as i64,
                        total_damage_dealt_to_champions: if remake {
                            310
                        } else {
                            14_000 + pick(i + 10, 22_000) as i64
                        },
                        item0: items[0],
                        item1: items[1],
                        item2: items[2],
                        item3: items[3],
                        item4: items[4],
                        item5: items[5],
                        item6: items[6],
                        perk_primary_style: build.runes.primary_style,
                        perk_sub_style: build.runes.sub_style,
                        perk0: build.runes.perks[0],
                        ..ParticipantStats::default()
                    },
                    ..MatchParticipant::default()
                }],
                participant_identities: vec![ParticipantIdentity {
                    participant_id: 1,
                    player: ParticipantPlayer {
                        puuid: ME_PUUID.to_owned(),
                        game_name: ME_NAME.to_owned(),
                        tag_line: ME_TAG.to_owned(),
                        ..ParticipantPlayer::default()
                    },
                }],
                ..MatchHistoryGame::default()
            }
        })
        .collect::<Vec<_>>();
    MatchHistory {
        platform_id: "EUW1".to_owned(),
        account_id: 4_242_001,
        games: MatchHistoryGames {
            game_count: games.len() as u64,
            games,
            ..MatchHistoryGames::default()
        },
    }
}

// ---------------------------------------------------------------- champ select

/// Both teams of the demo game: (champion key, role, player index).
const MY_TEAM: [(i64, Role, usize); 5] = [
    (122, Role::Top, 4),
    (64, Role::Jungle, 1),
    (103, Role::Middle, 0),
    (222, Role::Bottom, 3),
    (412, Role::Utility, 2),
];
const THEIR_TEAM: [(i64, Role, usize); 5] = [
    (86, Role::Top, 5),
    (254, Role::Jungle, 6),
    (134, Role::Middle, 7),
    (145, Role::Bottom, 8),
    (89, Role::Utility, 9),
];

fn rank(tier: &str, division: &str, lp: i64) -> RankView {
    RankView {
        tier: tier.to_owned(),
        division: division.to_owned(),
        league_points: lp,
        wins: 40 + lp,
        losses: 38 + lp / 2,
    }
}

fn champ_select() -> ChampSelectView {
    let ranks = [
        rank("GOLD", "I", 42),
        rank("PLATINUM", "IV", 17),
        rank("GOLD", "II", 63),
        rank("SILVER", "I", 88),
        rank("GOLD", "III", 5),
    ];
    let spells = |role: Role| match role {
        Role::Top => (4, 12),
        Role::Jungle => (11, 4),
        Role::Middle => (4, 14),
        Role::Bottom => (7, 4),
        Role::Utility => (4, 3),
    };
    let my_team = MY_TEAM
        .iter()
        .enumerate()
        .map(|(i, &(champion_id, role, name))| ChampSelectMember {
            cell_id: i as i64,
            // The bot laner is still hovering; the support has not picked.
            champion_id: if i == 4 { 0 } else { champion_id },
            locked: i < 3,
            assigned_position: Some(role),
            display_name: Some(format!(
                "{}#{}",
                NAMES[name],
                if i == 2 { ME_TAG } else { "EUW" }
            )),
            puuid: format!("demo-puuid-{i}"),
            rank: (i != 3).then(|| ranks[i].clone()),
            spells: spells(role),
            is_local: i == 2,
        })
        .collect();
    let their_team = THEIR_TEAM
        .iter()
        .enumerate()
        .map(|(i, &(champion_id, _, _))| ChampSelectMember {
            cell_id: 5 + i as i64,
            champion_id: if i < 3 { champion_id } else { 0 },
            locked: i < 3,
            assigned_position: None,
            display_name: None,
            puuid: String::new(),
            rank: None,
            spells: (0, 0),
            is_local: false,
        })
        .collect();
    ChampSelectView {
        phase: "BAN_PICK".to_owned(),
        time_left: Duration::from_secs(27),
        received_at: Instant::now(),
        queue_id: Some(420),
        my_team,
        their_team,
        my_bans: vec![238, 157, 875],
        their_bans: vec![81, 99, 516],
        my_pick: Some(MyPick {
            cell_id: 2,
            champion_id: 103,
            locked: true,
            assigned_role: Some(Role::Middle),
        }),
        my_role: Some(Role::Middle),
        my_build: Some(sourced(Role::Middle, &["Burst"], 18_432, 0.523)),
    }
}

// ---------------------------------------------------------------- live game

fn live_item(id: i64, name: &str, slot: u32, price: i64) -> Item {
    Item {
        item_id: id,
        display_name: name.to_owned(),
        raw_display_name: name.to_owned(),
        count: 1,
        slot,
        price,
        can_use: false,
        ..Item::default()
    }
}

fn spell(name: &str) -> SummonerSpell {
    SummonerSpell {
        display_name: name.to_owned(),
        raw_display_name: name.to_owned(),
        ..SummonerSpell::default()
    }
}

fn live_player(champion_id: i64, role: Role, name: usize, team: Team, seed: usize) -> Player {
    let (id, champion_name) = champion(champion_id);
    let items = finished_items(role, seed);
    let tag = if name == 0 { ME_TAG } else { "EUW" };
    let position = match role {
        Role::Top => "TOP",
        Role::Jungle => "JUNGLE",
        Role::Middle => "MIDDLE",
        Role::Bottom => "BOTTOM",
        Role::Utility => "UTILITY",
    };
    let (one, two) = match role {
        Role::Jungle => ("Smite", "Flash"),
        Role::Top => ("Flash", "Teleport"),
        Role::Bottom => ("Heal", "Flash"),
        Role::Utility => ("Flash", "Exhaust"),
        Role::Middle => ("Flash", "Ignite"),
    };
    Player {
        champion_name: champion_name.to_owned(),
        raw_champion_name: format!("game_character_displayname_{id}"),
        riot_id: format!("{}#{tag}", NAMES[name]),
        riot_id_game_name: NAMES[name].to_owned(),
        riot_id_tag_line: tag.to_owned(),
        summoner_name: NAMES[name].to_owned(),
        team,
        position: position.to_owned(),
        level: 12 + pick(seed, 5) as u32,
        is_dead: seed == 7,
        respawn_timer: if seed == 7 { 23.0 } else { 0.0 },
        items: items
            .iter()
            .enumerate()
            .filter(|(_, id)| **id > 0)
            .map(|(slot, id)| live_item(*id, "Item", slot as u32, 0))
            .collect(),
        scores: Scores {
            kills: pick(seed + 1, 9) as u32,
            deaths: pick(seed + 2, 7) as u32,
            assists: pick(seed + 3, 12) as u32,
            creep_score: if role == Role::Utility {
                30 + pick(seed, 20) as u32
            } else {
                140 + pick(seed + 4, 90) as u32
            },
            ward_score: 10.0 + pick(seed + 5, 25) as f64,
        },
        summoner_spells: SummonerSpells {
            summoner_spell_one: spell(one),
            summoner_spell_two: spell(two),
        },
        ..Player::default()
    }
}

fn event(id: u64, name: &str, time: f64) -> GameEvent {
    GameEvent {
        event_id: id,
        event_name: name.to_owned(),
        event_time: time,
        ..GameEvent::default()
    }
}

fn kill_event(id: u64, name: &str, time: f64, killer: usize) -> GameEvent {
    GameEvent {
        killer_name: Some(NAMES[killer].to_owned()),
        ..event(id, name, time)
    }
}

/// The live game at `game_time` seconds.
fn live_game_data(game_time: f64) -> AllGameData {
    let mut players: Vec<Player> = MY_TEAM
        .iter()
        .enumerate()
        .map(|(i, &(c, r, n))| live_player(c, r, n, Team::Order, i))
        .collect();
    players.extend(
        THEIR_TEAM
            .iter()
            .enumerate()
            .map(|(i, &(c, r, n))| live_player(c, r, n, Team::Chaos, 5 + i)),
    );

    let mut events = vec![
        event(0, "GameStart", 0.0),
        event(1, "MinionsSpawning", 65.0),
        GameEvent {
            recipient: Some(ME_NAME.to_owned()),
            ..event(2, "FirstBlood", 312.0)
        },
        GameEvent {
            victim_name: Some(NAMES[7].to_owned()),
            assisters: vec![NAMES[1].to_owned()],
            ..kill_event(3, "ChampionKill", 312.0, 0)
        },
        kill_event(4, "HordeKill", 380.0, 1),
        kill_event(5, "HordeKill", 384.0, 1),
        kill_event(6, "HordeKill", 389.0, 1),
        GameEvent {
            dragon_type: Some("Fire".to_owned()),
            ..kill_event(7, "DragonKill", 560.0, 1)
        },
        GameEvent {
            turret_killed: Some("Turret_T2_L_03_A".to_owned()),
            ..kill_event(8, "TurretKilled", 702.0, 4)
        },
        kill_event(9, "HeraldKill", 905.0, 6),
        GameEvent {
            dragon_type: Some("Water".to_owned()),
            ..kill_event(10, "DragonKill", 1_110.0, 6)
        },
        GameEvent {
            victim_name: Some(NAMES[3].to_owned()),
            assisters: vec![NAMES[6].to_owned()],
            ..kill_event(11, "ChampionKill", 1_190.0, 8)
        },
        GameEvent {
            kill_streak: Some(2),
            ..kill_event(12, "Multikill", 1_195.0, 8)
        },
        kill_event(13, "BaronKill", 1_305.0, 1),
        GameEvent {
            turret_killed: Some("Turret_T2_C_05_A".to_owned()),
            ..kill_event(14, "TurretKilled", 1_340.0, 0)
        },
        GameEvent {
            inhib_killed: Some("Barracks_T2_C1".to_owned()),
            ..kill_event(15, "InhibKilled", 1_365.0, 3)
        },
        GameEvent {
            victim_name: Some(NAMES[9].to_owned()),
            assisters: vec![NAMES[2].to_owned(), NAMES[3].to_owned()],
            ..kill_event(16, "ChampionKill", 1_398.0, 0)
        },
    ];
    events.retain(|e| e.event_time <= game_time);

    AllGameData {
        active_player: Some(ActivePlayer {
            summoner_name: ME_NAME.to_owned(),
            riot_id: format!("{ME_NAME}#{ME_TAG}"),
            riot_id_game_name: ME_NAME.to_owned(),
            riot_id_tag_line: ME_TAG.to_owned(),
            level: 15,
            current_gold: 1_240.0,
            ..ActivePlayer::default()
        }),
        all_players: players,
        events: Events { events },
        game_data: GameData {
            game_mode: "CLASSIC".to_owned(),
            game_time,
            map_name: "Map11".to_owned(),
            map_number: 11,
            map_terrain: "Default".to_owned(),
        },
    }
}

fn live_snapshot(game_time: f64, camps: &[CampTimer]) -> LiveGameSnapshot {
    let data = live_game_data(game_time);
    LiveGameSnapshot {
        objectives: ObjectiveTracker::update(&data),
        data: Arc::new(data),
        camps: camps.to_vec(),
    }
}

fn demo_camps() -> Vec<CampTimer> {
    vec![
        CampTimer::start(CampKind::Blue, LIVE_START_TIME - 40.0),
        CampTimer::start(CampKind::Gromp, LIVE_START_TIME - 95.0),
    ]
}

// ---------------------------------------------------------------- champions page

fn blitz_role(role: Role) -> rl_engine::blitz::Role {
    use rl_engine::blitz::Role as B;
    match role {
        Role::Top => B::Top,
        Role::Jungle => B::Jungle,
        Role::Middle => B::Middle,
        Role::Bottom => B::Bottom,
        Role::Utility => B::Utility,
    }
}

/// Synthetic statistics of the champion at `index` in a role's pool.
fn champion_stats(champion_id: i64, role: Role, index: usize) -> ChampionStats {
    let games = 9_000 + pick(champion_id as usize, 40_000) as u32;
    let win_rate =
        0.535 - index as f64 * 0.006 + pick(champion_id as usize + 1, 10) as f64 / 1000.0;
    ChampionStats {
        champion_id,
        role,
        games,
        wins: (f64::from(games) * win_rate) as u32,
        win_rate,
        pick_rate: 0.02 + pick(champion_id as usize + 2, 90) as f64 / 1000.0,
        ban_rate: pick(champion_id as usize + 3, 180) as f64 / 1000.0,
    }
}

fn counters(role: Role, champion_id: i64) -> Counters {
    let pool: Vec<i64> = role_pool(role)
        .into_iter()
        .filter(|c| *c != champion_id)
        .collect();
    Counters {
        strong_against: pool.iter().rev().take(3).copied().collect(),
        weak_against: pool.iter().take(3).copied().collect(),
    }
}

fn tier_list(role: Role) -> EngineEvent {
    const GRADES: [TierGrade; 8] = [
        TierGrade::S,
        TierGrade::S,
        TierGrade::A,
        TierGrade::A,
        TierGrade::B,
        TierGrade::B,
        TierGrade::C,
        TierGrade::D,
    ];
    let pool = role_pool(role);
    let entries = pool
        .iter()
        .enumerate()
        .map(|(i, &c)| TierEntry {
            rank: i as u32 + 1,
            tier: GRADES[i],
            score: 1.0 - i as f64 * 0.05,
            stats: champion_stats(c, role, i),
        })
        .collect();
    EngineEvent::TierList {
        role,
        patch: Some(PATCH.to_owned()),
        entries,
        source: BuildOrigin::Blitz,
        counters: pool.iter().map(|&c| (c, counters(role, c))).collect(),
        note: None,
    }
}

fn champion_build(champion_id: i64, role: Option<Role>) -> ChampionBuildView {
    let role = role.unwrap_or_else(|| main_role(champion_id));
    let index = role_pool(role)
        .iter()
        .position(|c| *c == champion_id)
        .unwrap_or(4);
    let stats = champion_stats(champion_id, role, index);
    let counters = counters(role, champion_id);
    let mut roles = vec![main_role(champion_id)];
    if !roles.contains(&role) {
        roles.push(role);
    }
    if champion_id == 103 {
        roles = vec![Role::Middle, Role::Bottom];
    }
    roles.sort();
    let variants = vec![
        sourced(role, &["Burst"], stats.games, stats.win_rate),
        sourced(
            role,
            &["Poke", "Mana"],
            stats.games / 3,
            stats.win_rate - 0.011,
        ),
    ];
    ChampionBuildView {
        champion_id,
        role: Some(role),
        patch: Some(PATCH.to_owned()),
        build: variants.first().cloned(),
        variants,
        roles,
        blitz_stats: Some(ChampionRoleStats {
            champion_id,
            role: Some(blitz_role(role)),
            patch: PATCH.to_owned(),
            games: u64::from(stats.games),
            win_rate: stats.win_rate,
            pick_rate: stats.pick_rate,
            ban_rate: stats.ban_rate,
            tier: Some(1 + (index / 2).min(4) as u8),
            role_share: 0.86,
            is_most_popular_role: true,
            total_games: 2_400_000,
            strong_against: counters.strong_against,
            weak_against: counters.weak_against,
        }),
        blitz_error: None,
        aggregate: None,
        matchups: Vec::new(),
        detail: None,
    }
}

// ---------------------------------------------------------------- search

/// The searched player: index into [`NAMES`] and their champions.
const SEARCHED: usize = 6;

fn search_profile(riot_id: &str) -> SummonerProfile {
    let (name, tag) = riot_id
        .rsplit_once('#')
        .map_or((riot_id, "EUW"), |(n, t)| (n.trim(), t.trim()));
    let puuid = "demo-puuid-searched".to_owned();
    let now = now_ms();
    let pool = [254, 64, 104, 234];
    let matches = (0..10)
        .map(|i| {
            let duration = 1_500 + pick(i + 40, 700) as i64;
            let end = now - 3_600_000 * (1 + i as i64 * 7);
            let win_team = if pick(i + 41, 100) < 58 { 100 } else { 200 };
            let participants = (0..10)
                .map(|p| {
                    let team = if p < 5 { 100 } else { 200 };
                    let role = Role::ALL[p % 5];
                    let me = p == 1;
                    let champion_id = if me {
                        pool[pick(i, pool.len())]
                    } else {
                        role_pool(role)[pick(i * 10 + p, 8)]
                    };
                    let (_, champion_name) = champion(champion_id);
                    let player_name = if me {
                        name.to_owned()
                    } else {
                        // Skip the searched player's own name.
                        let others = NAMES.len() - 1;
                        let n = (p + i * 3) % others;
                        NAMES[if n >= SEARCHED { n + 1 } else { n }].to_owned()
                    };
                    let build = role_build(role);
                    let items = finished_items(role, i + p);
                    ParticipantDto {
                        participant_id: p as i32 + 1,
                        puuid: if me {
                            puuid.clone()
                        } else {
                            format!("demo-{i}-{p}")
                        },
                        riot_id_game_name: Some(player_name),
                        riot_id_tagline: Some(tag.to_owned()),
                        champion_id,
                        champion_name: champion_name.to_owned(),
                        team_id: team,
                        team_position: role.as_str().to_owned(),
                        individual_position: role.as_str().to_owned(),
                        win: team == win_team,
                        kills: pick(i + p, 11) as i32,
                        deaths: 1 + pick(i + p + 1, 7) as i32,
                        assists: pick(i + p + 2, 14) as i32,
                        total_minions_killed: if role == Role::Utility { 35 } else { 170 },
                        neutral_minions_killed: if role == Role::Jungle { 150 } else { 8 },
                        gold_earned: 9_500 + pick(i + p + 3, 5_000) as i32,
                        total_damage_dealt_to_champions: 12_000 + pick(i + p, 20_000) as i32,
                        vision_score: 20 + pick(i + p, 40) as i32,
                        champ_level: 14 + pick(i + p, 4) as i32,
                        item0: items[0],
                        item1: items[1],
                        item2: items[2],
                        item3: items[3],
                        item4: items[4],
                        item5: items[5],
                        item6: items[6],
                        summoner1_id: build.spells[0],
                        summoner2_id: build.spells[1],
                        perks: PerksDto {
                            stat_perks: PerkStatsDto {
                                offense: build.runes.perks[6],
                                flex: build.runes.perks[7],
                                defense: build.runes.perks[8],
                            },
                            styles: vec![
                                PerkStyleDto {
                                    description: "primaryStyle".to_owned(),
                                    style: build.runes.primary_style,
                                    selections: build.runes.perks[..4]
                                        .iter()
                                        .map(|&perk| PerkStyleSelectionDto {
                                            perk,
                                            ..PerkStyleSelectionDto::default()
                                        })
                                        .collect(),
                                },
                                PerkStyleDto {
                                    description: "subStyle".to_owned(),
                                    style: build.runes.sub_style,
                                    selections: build.runes.perks[4..6]
                                        .iter()
                                        .map(|&perk| PerkStyleSelectionDto {
                                            perk,
                                            ..PerkStyleSelectionDto::default()
                                        })
                                        .collect(),
                                },
                            ],
                        },
                    }
                })
                .collect::<Vec<_>>();
            MatchDto {
                metadata: MetadataDto {
                    match_id: format!("EUW1_{}", 7_100_000_000_u64 + i as u64),
                    data_version: Some("2".to_owned()),
                    participants: participants.iter().map(|p| p.puuid.clone()).collect(),
                },
                info: InfoDto {
                    game_id: 7_100_000_000 + i as i64,
                    game_creation: end - duration * 1000,
                    game_duration: duration,
                    game_start_timestamp: end - duration * 1000,
                    game_end_timestamp: Some(end),
                    game_version: format!("{PATCH}.1"),
                    game_mode: "CLASSIC".to_owned(),
                    game_type: "MATCHED_GAME".to_owned(),
                    queue_id: if i % 4 == 3 { 440 } else { 420 },
                    map_id: 11,
                    platform_id: "EUW1".to_owned(),
                    end_of_game_result: Some("GameComplete".to_owned()),
                    participants,
                    teams: Vec::new(),
                },
            }
        })
        .collect();
    let league = |queue_type: &str, tier: &str, division: &str, lp, wins, losses| LeagueEntryDto {
        puuid: Some(puuid.clone()),
        queue_type: queue_type.to_owned(),
        tier: Some(tier.to_owned()),
        rank: Some(division.to_owned()),
        league_points: lp,
        wins,
        losses,
        hot_streak: true,
        ..LeagueEntryDto::default()
    };
    let masteries = [254, 64, 104, 234, 113, 24, 122]
        .iter()
        .enumerate()
        .map(|(i, &champion_id)| ChampionMasteryDto {
            puuid: puuid.clone(),
            champion_id,
            champion_level: 30 - i as i32 * 4,
            champion_points: 412_000 / (i as i64 + 1),
            last_play_time: now - 86_400_000 * i as i64,
            ..ChampionMasteryDto::default()
        })
        .collect();
    SummonerProfile {
        account: AccountDto {
            puuid: puuid.clone(),
            game_name: Some(name.to_owned()),
            tag_line: Some(tag.to_owned()),
        },
        summoner: SummonerDto {
            puuid: puuid.clone(),
            id: None,
            profile_icon_id: 588,
            revision_date: now,
            summoner_level: 412,
        },
        league_entries: vec![
            league("RANKED_SOLO_5x5", "EMERALD", "III", 41, 132, 118),
            league("RANKED_FLEX_SR", "PLATINUM", "I", 77, 22, 15),
        ],
        matches,
        masteries,
    }
}

// ---------------------------------------------------------------- events

/// Events that fill `AppState` at startup, in the order the engine would
/// send them.
pub fn initial_events(settings: &Settings) -> Vec<EngineEvent> {
    vec![
        EngineEvent::Settings(Box::new(settings.clone())),
        EngineEvent::Connection(ConnectionState::Connected { port: 0 }),
        EngineEvent::Summoner(summoner()),
        EngineEvent::Ranked(ranked()),
        EngineEvent::MatchHistory(match_history()),
        EngineEvent::GameflowPhase(GameflowPhase::InProgress),
        EngineEvent::ChampSelect(Some(Box::new(champ_select()))),
        EngineEvent::LiveGame(Some(live_snapshot(LIVE_START_TIME, &demo_camps()))),
        EngineEvent::CrawlerProgress(CrawlProgress {
            state: CrawlState::Crawling,
            players_total: 1_200,
            players_done: 312,
            players_skipped: 40,
            matches_found: 5_400,
            matches_ingested: 2_310,
            matches_skipped: 180,
            errors: 3,
        }),
        EngineEvent::SummonerLookup(Ok(Box::new(search_profile(&format!(
            "{}#EUW",
            NAMES[SEARCHED]
        ))))),
    ]
}

// ---------------------------------------------------------------- backend

/// Starts the stand-in engine on its own thread. It stops when the command
/// channel closes or on [`Command::Shutdown`].
pub fn start_backend(
    paths: &Paths,
    settings: Settings,
) -> (
    async_channel::Sender<Command>,
    async_channel::Receiver<EngineEvent>,
) {
    let (command_tx, command_rx) = async_channel::unbounded();
    let (event_tx, event_rx) = async_channel::unbounded();
    let ddragon_dir = paths.ddragon_dir();
    let images_dir = paths.images_dir();
    let spawned = std::thread::Builder::new()
        .name("riftlight-demo".to_owned())
        .spawn(move || {
            let runtime = match tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            {
                Ok(runtime) => runtime,
                Err(e) => {
                    tracing::error!(error = %e, "demo backend could not start");
                    return;
                }
            };
            runtime.block_on(backend(
                ddragon_dir,
                images_dir,
                settings,
                command_rx,
                event_tx,
            ));
        });
    if let Err(e) = spawned {
        tracing::error!(error = %e, "demo backend thread could not start");
    }
    (command_tx, event_rx)
}

/// Newest Data Dragon version in the cache directory, if any.
fn newest_cached_version(dir: &Path) -> Option<String> {
    let key = |v: &str| -> Vec<u64> { v.split('.').map(|p| p.parse().unwrap_or(0)).collect() };
    std::fs::read_dir(dir)
        .ok()?
        .filter_map(|e| e.ok())
        .filter(|e| e.path().is_dir())
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|name| name.chars().next().is_some_and(|c| c.is_ascii_digit()))
        .max_by_key(|v| key(v))
}

async fn load_static(dd: &DataDragon, dir: &Path) -> Option<StaticData> {
    let version = match newest_cached_version(dir) {
        Some(version) => version,
        None => dd.latest_version().await.ok()?,
    };
    match dd.load(&version).await {
        Ok(data) => Some(data),
        Err(e) => {
            tracing::warn!(error = %e, "demo: no Data Dragon data, images stay placeholders");
            None
        }
    }
}

async fn backend(
    ddragon_dir: std::path::PathBuf,
    images_dir: std::path::PathBuf,
    mut settings: Settings,
    commands: async_channel::Receiver<Command>,
    events: async_channel::Sender<EngineEvent>,
) {
    let send = |event: EngineEvent| {
        let _ = events.try_send(event);
    };
    let dd = match DataDragon::new(ddragon_dir.clone(), settings.locale.clone()) {
        Ok(dd) => Some(dd),
        Err(e) => {
            tracing::warn!(error = %e, "demo: Data Dragon client failed");
            None
        }
    };
    let mut static_data = None;
    if let Some(dd) = &dd
        && let Some(data) = load_static(dd, &ddragon_dir).await
    {
        let data = Arc::new(data);
        send(EngineEvent::StaticDataReady(Arc::clone(&data)));
        static_data = Some(data);
    }
    let images = match (&dd, &static_data) {
        (Some(dd), Some(data)) => Some(dd.image_cache(images_dir, &data.version)),
        _ => None,
    };

    let mut game_time = LIVE_START_TIME;
    let mut camps = demo_camps();
    let mut ticker = tokio::time::interval(Duration::from_secs(1));
    let mut details: HashMap<i64, Arc<rl_engine::ddragon::ChampionDetail>> = HashMap::new();
    loop {
        tokio::select! {
            command = commands.recv() => {
                let Ok(command) = command else { return };
                match command {
                    Command::Shutdown => return,
                    Command::UpdateSettings(new) => {
                        settings = *new;
                        send(EngineEvent::Settings(Box::new(settings.clone())));
                    }
                    Command::SetOverlay(enabled) => {
                        settings.overlay.enabled = enabled;
                        send(EngineEvent::Settings(Box::new(settings.clone())));
                    }
                    Command::FetchImage { kind, name } => {
                        if let Some(images) = images.clone() {
                            let events = events.clone();
                            tokio::spawn(async move {
                                if let Ok(path) = images.ensure(kind, &name).await {
                                    let _ = events.try_send(EngineEvent::ImageReady { kind, name, path });
                                }
                            });
                        }
                    }
                    Command::LoadTierList { role } => send(tier_list(role)),
                    Command::LoadChampionBuild { champion_id, role } => {
                        let mut view = champion_build(champion_id, role);
                        if let (Some(dd), Some(data)) = (&dd, &static_data) {
                            if !details.contains_key(&champion_id)
                                && let Some(c) = data.champion(champion_id)
                                && let Ok(detail) = dd.champion_detail(&data.version, &c.id).await
                            {
                                details.insert(champion_id, Arc::new(detail));
                            }
                            view.detail = details.get(&champion_id).cloned();
                        }
                        send(EngineEvent::ChampionBuild(Box::new(view)));
                    }
                    Command::LookupSummoner { riot_id } => {
                        send(EngineEvent::SummonerLookup(Ok(Box::new(search_profile(&riot_id)))));
                    }
                    Command::StartCampTimer(kind) => {
                        camps.retain(|c| c.kind != kind);
                        camps.push(CampTimer::start(kind, game_time));
                        send(EngineEvent::LiveGame(Some(live_snapshot(game_time, &camps))));
                    }
                    Command::ResetCampTimer(kind) => {
                        camps.retain(|c| c.kind != kind);
                        send(EngineEvent::LiveGame(Some(live_snapshot(game_time, &camps))));
                    }
                    Command::ImportNow => send(EngineEvent::ImportResult(ImportReport {
                        champion_id: 103,
                        champion_name: "Ahri".to_owned(),
                        role: Some(Role::Middle),
                        runes: true,
                        items: true,
                        spells: true,
                        problems: Vec::new(),
                    })),
                    Command::Refresh | Command::StartCrawler | Command::StopCrawler => {
                        send(EngineEvent::info("Demo mode: nothing to do."));
                    }
                }
            }
            _ = ticker.tick() => {
                game_time += 1.0;
                send(EngineEvent::LiveGame(Some(live_snapshot(game_time, &camps))));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixtures_are_consistent() {
        let history = match_history();
        assert_eq!(history.games.games.len(), 20);
        assert!(
            history
                .games
                .games
                .iter()
                .all(|g| g.participant_by_puuid(ME_PUUID).is_some())
        );
        let profile = search_profile("Someone#TAG");
        assert_eq!(profile.matches.len(), 10);
        assert!(profile.matches.iter().all(|m| {
            m.info
                .participants
                .iter()
                .any(|p| p.puuid == profile.account.puuid)
        }));
        let live = live_snapshot(LIVE_START_TIME, &demo_camps());
        assert_eq!(live.data.all_players.len(), 10);
        assert!(!live.objectives.is_empty());
        for role in Role::ALL {
            for c in role_pool(role) {
                assert!(CHAMPIONS.iter().any(|x| x.0 == c), "champion {c} missing");
            }
        }
    }

    #[test]
    fn page_names_parse() {
        assert_eq!(StartPage::ChampionDetail.page(), Page::Champions);
        assert_eq!(StartPage::Overlay.page(), Page::LiveGame);
    }
}
