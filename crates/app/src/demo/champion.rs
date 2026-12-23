//! Synthetic data for the champion page parts (`Command::LoadChampionPart`).
//!
//! Every number and player name here is invented. Champion, item, rune,
//! spell and augment ids are the game's public ids so icons resolve.
//!
//! `RIFTLIGHT_DEMO_PARTS` shows the other states of the page: `loading`
//! (no answer), `error` (every part fails) or `empty` (every part is
//! empty).

use rl_engine::blitz::{
    ArenaChampion, ArenaPick, Augment, BlitzBuild, BuildOptions, ChampionInsights,
    ChampionRoleStats, ClassicBuild, ClassicRune, DamageSplit, IdSet, ItemStat, KeystoneOption,
    Mastery, MasteryTree, MatchupStats, MayhemChampion, OtpBuildPlayer, OtpPlayer, PageBuild,
    PageStats, PreviousPatch, ProMatch, Queue, RunePage as BlitzRunePage, RuneStats, Sample,
    SampleSizes, SynergyStats,
};
use rl_engine::stats::{Role, Skill};
use rl_engine::{ChampionPart, PartKey, PartRequest};

use super::{NAMES, PATCH, blitz_role, main_role, now_ms, pick, role_build, role_pool};

/// What `RIFTLIGHT_DEMO_PARTS` asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PartsMode {
    /// Normal synthetic data.
    Data,
    /// Never answer, so the page stays on its skeletons.
    Loading,
    /// Answer every part with an error.
    Error,
    /// Answer every part with no rows.
    Empty,
}

impl PartsMode {
    /// Reads `RIFTLIGHT_DEMO_PARTS`.
    pub fn from_env() -> PartsMode {
        match std::env::var("RIFTLIGHT_DEMO_PARTS").as_deref() {
            Ok("loading") => PartsMode::Loading,
            Ok("error") => PartsMode::Error,
            Ok("empty") => PartsMode::Empty,
            _ => PartsMode::Data,
        }
    }
}

/// The answer to one part request, or `None` to leave it unanswered.
pub fn answer(mode: PartsMode, request: PartRequest) -> Option<Result<ChampionPart, String>> {
    match mode {
        PartsMode::Loading => None,
        PartsMode::Error => Some(Err(
            "Blitz.gg data is unavailable (demo mode error).".to_owned()
        )),
        PartsMode::Empty => Some(Ok(empty(request.key))),
        PartsMode::Data => Some(Ok(part(request))),
    }
}

fn empty(key: PartKey) -> ChampionPart {
    match key {
        PartKey::Stats(_) => ChampionPart::Stats(Vec::new()),
        PartKey::Builds { .. } => ChampionPart::Builds(Vec::new()),
        PartKey::ItemStats => ChampionPart::ItemStats(Vec::new()),
        PartKey::Insights => ChampionPart::Insights(None),
        PartKey::Matchups => ChampionPart::Matchups(Vec::new()),
        PartKey::Synergies(_) => ChampionPart::Synergies(Vec::new()),
        PartKey::OneTricks => ChampionPart::OneTricks(Vec::new()),
        PartKey::ProMatches => ChampionPart::ProMatches(Vec::new()),
        PartKey::Arena => ChampionPart::Arena {
            champion: None,
            augments: Vec::new(),
        },
        PartKey::Mayhem => ChampionPart::Mayhem {
            champion: None,
            augments: Vec::new(),
        },
        PartKey::Classic => ChampionPart::Classic {
            builds: Vec::new(),
            masteries: Vec::new(),
            runes: Vec::new(),
        },
    }
}

fn part(request: PartRequest) -> ChampionPart {
    let id = request.champion_id;
    let role = request.role.unwrap_or_else(|| main_role(id));
    match request.key {
        PartKey::Stats(queue) => ChampionPart::Stats(stats(id, queue)),
        PartKey::Builds { queue, filter } => {
            ChampionPart::Builds(builds(id, role, queue, filter.otp, filter.vs))
        }
        PartKey::ItemStats => ChampionPart::ItemStats(item_stats(role)),
        PartKey::Insights => ChampionPart::Insights(Some(insights())),
        PartKey::Matchups => ChampionPart::Matchups(matchups(id)),
        PartKey::Synergies(ally) => ChampionPart::Synergies(synergies(id, ally)),
        PartKey::OneTricks => ChampionPart::OneTricks(one_tricks()),
        PartKey::ProMatches => ChampionPart::ProMatches(pro_matches(id, role)),
        PartKey::Arena => ChampionPart::Arena {
            champion: Some(arena()),
            augments: augments(&ARENA_AUGMENTS),
        },
        PartKey::Mayhem => ChampionPart::Mayhem {
            champion: Some(MayhemChampion {
                patch: PATCH.to_owned(),
                tier: Some(2),
                augments: MAYHEM_AUGMENTS
                    .iter()
                    .enumerate()
                    .map(|(i, a)| (a.0, 1 + (i % 4) as u8))
                    .collect(),
            }),
            augments: augments(&MAYHEM_AUGMENTS),
        },
        PartKey::Classic => classic(role),
    }
}

// ---------------------------------------------------------------- stats

fn stats(id: i64, queue: Queue) -> Vec<PageStats> {
    let seed = id as usize;
    let row = |role: Option<Role>, games: u64, win_rate: f64, tier: u8| PageStats {
        stats: ChampionRoleStats {
            champion_id: id,
            role: role.map(blitz_role),
            patch: PATCH.to_owned(),
            games,
            win_rate,
            pick_rate: 0.004 + pick(seed, 60) as f64 / 1000.0,
            ban_rate: 0.02 + pick(seed + 1, 80) as f64 / 1000.0,
            tier: Some(tier),
            role_share: 0.9,
            is_most_popular_role: true,
            total_games: 1_200_000,
            strong_against: Vec::new(),
            weak_against: Vec::new(),
        },
        lane_win_rate: role.map(|_| win_rate - 0.024),
        previous: Some(PreviousPatch {
            patch: "16.22".to_owned(),
            games: games + 900,
            win_rate: win_rate - 0.015,
            ban_rate: 0.05,
        }),
        damage: Some(DamageSplit {
            physical: 31_000.0,
            magic: 48_500.0,
            true_damage: 3_100.0,
        }),
    };
    match queue {
        Queue::RankedSolo => {
            let main = main_role(id);
            let mut rows = vec![row(Some(main), 4_475 + pick(seed, 9_000) as u64, 0.535, 1)];
            if id == 103 {
                rows.push(row(Some(Role::Bottom), 812, 0.481, 4));
            }
            rows
        }
        Queue::Aram => vec![row(None, 9_873, 0.512, 2)],
        // URF is not in rotation in the demo, so its tab is greyed out.
        Queue::Urf => Vec::new(),
    }
}

// ---------------------------------------------------------------- builds

fn blitz_build(
    id: i64,
    role: Role,
    queue: Queue,
    tags: &[&str],
    games: u64,
    wr: f64,
) -> BlitzBuild {
    let build = role_build(role);
    let skill = |s: Skill| match s {
        Skill::Q => 1,
        Skill::W => 2,
        Skill::E => 3,
        Skill::R => 4,
    };
    BlitzBuild {
        champion_id: id,
        role: queue.has_roles().then(|| blitz_role(role)),
        queue,
        patch: PATCH.to_owned(),
        rank_floor: "EMERALD".to_owned(),
        name_tags: tags.iter().map(|t| (*t).to_owned()).collect(),
        games,
        win_rate: wr,
        pick_rate: 0.4,
        rune_page: BlitzRunePage {
            primary_style: build.runes.primary_style,
            sub_style: build.runes.sub_style,
            perk_ids: build.runes.perks,
        },
        summoner_spells: build.spells,
        starting_items: build.starting_items.clone(),
        core_items: build.core_items.clone(),
        boots: build.boots,
        late_items: build.situational_items.iter().take(3).copied().collect(),
        situational_items: build.situational_items.clone(),
        skill_order: build.skill_order.iter().map(|&s| skill(s)).collect(),
        skill_max_order: Some([
            skill(build.skill_max[0]),
            skill(build.skill_max[1]),
            skill(build.skill_max[2]),
        ]),
        samples: SampleSizes {
            build: games,
            keystone: games,
            summoner_spells: games,
            starting_items: games,
            core_items: games,
            skill_order: games,
        },
    }
}

fn sample(games: u64, win_rate: f64) -> Sample {
    Sample {
        games,
        wins: (games as f64 * win_rate) as u64,
    }
}

pub(super) fn options(role: Role, games: u64) -> BuildOptions {
    let build = role_build(role);
    let page = build.runes;
    let keystones = [
        (page.perks[0], 1.0, 0.52),
        (8128, 0.08, 0.55),
        (8229, 0.05, 0.47),
    ]
    .into_iter()
    .map(|(keystone_id, share, wr)| {
        let mut perk_ids = page.perks;
        perk_ids[0] = keystone_id;
        KeystoneOption {
            keystone_id,
            sample: sample((games as f64 * share) as u64, wr),
            // Comet is a Sorcery keystone: no page for it in this demo.
            page: (keystone_id != 8229).then_some(BlitzRunePage {
                primary_style: page.primary_style,
                sub_style: page.sub_style,
                perk_ids,
            }),
        }
    })
    .collect();
    let core = &build.core_items;
    let alt = [3165, 3135, 4646];
    let path = |ids: Vec<i64>, games: u64, wr: f64| IdSet {
        ids,
        sample: sample(games, wr),
    };
    let mut sorted = core.clone();
    sorted.sort_unstable();
    BuildOptions {
        keystones,
        spells: vec![
            path(build.spells.to_vec(), games * 2 / 3, 0.52),
            path(vec![4, 12], games / 4, 0.55),
        ],
        skill_order: sample(games * 7 / 10, 0.54),
        core_paths: vec![
            path(core.clone(), games / 2, 0.535),
            path(vec![core[0], alt[0], core[2]], games / 6, 0.596),
            path(vec![alt[1], core[1], core[2]], games / 12, 0.466),
            path(vec![alt[2], core[1], alt[0]], games / 24, 0.505),
        ],
        after_core: alt
            .iter()
            .chain(&build.situational_items)
            .enumerate()
            .map(|(i, &item)| {
                (
                    sorted.clone(),
                    4,
                    path(
                        vec![item],
                        games / (6 + i as u64 * 3),
                        0.5 + (i % 3) as f64 * 0.03,
                    ),
                )
            })
            .collect(),
        runes: rune_stats(&page.perks, games),
        // The build order falls back to Data Dragon recipes.
        item_orders: Default::default(),
        // Rare builds move more: one falls, the others rise.
        win_rate_change: Some(match games {
            227 => -0.031,
            ..=500 => 0.027,
            _ => 0.004,
        }),
    }
}

/// Synthetic rune samples: the page's runes are common, some other options
/// have a few games, the rest show nothing.
fn rune_stats(perks: &[i64], games: u64) -> RuneStats {
    let mut stats = RuneStats::default();
    for (i, &perk) in perks.iter().enumerate() {
        let wr = 0.49 + (i % 4) as f64 * 0.015;
        let share = 0.9 - i as f64 * 0.04;
        let sample = sample((games as f64 * share) as u64, wr);
        match i {
            0..=3 => stats.primary.insert(perk, sample),
            4 | 5 => stats.secondary.insert(perk, sample),
            _ => stats.shards.insert((i - 6, perk), sample),
        };
    }
    stats.primary.insert(8128, sample(games / 12, 0.55));
    for (i, rune) in [
        9101, 9105, 8017, 8139, 8126, 8106, 8446, 8429, 8242, 8234, 8237, 8313,
    ]
    .into_iter()
    .enumerate()
    {
        let few = sample(games / (14 + i as u64), 0.47 + (i % 5) as f64 * 0.015);
        stats.primary.entry(rune).or_insert(few);
        stats.secondary.entry(rune).or_insert(few);
    }
    for (row, shard) in [(0, 5005), (1, 5001), (2, 5001)] {
        let few = sample(games / 15, 0.5);
        stats.shards.entry((row, shard)).or_insert(few);
    }
    stats.total_games = games;
    stats
}

fn builds(id: i64, role: Role, queue: Queue, otp: bool, vs: Option<i64>) -> Vec<PageBuild> {
    let variants: &[(&[&str], u64, f64)] = if otp {
        &[(&["Burst"], 412, 0.611), (&["Poke"], 155, 0.574)]
    } else if queue == Queue::RankedSolo {
        &[
            (&["On-Hit"], 5_030, 0.52),
            (&["Bruiser", "On-Hit"], 841, 0.60),
            (&["Bruiser"], 177, 0.55),
            (&["AP"], 405, 0.49),
        ]
    } else {
        &[
            (&["AD", "On-Hit"], 2_363, 0.48),
            (&["Tank"], 462, 0.45),
            (&["Bruiser", "On-Hit"], 227, 0.46),
            (&["AP"], 3_560, 0.42),
        ]
    };
    let scale = if vs.is_some() { 8 } else { 1 };
    variants
        .iter()
        .enumerate()
        .map(|(i, &(tags, games, wr))| PageBuild {
            build: blitz_build(id, role, queue, tags, games / scale, wr),
            options: options(role, games / scale),
            players: if otp {
                vec![OtpBuildPlayer {
                    game_name: NAMES[(i + 3) % NAMES.len()].to_owned(),
                    tag_line: "DEMO".to_owned(),
                    region: "EUW1".to_owned(),
                    rank_tier: ["GRANDMASTER", "MASTER"][i % 2].to_owned(),
                    rank_division: "I".to_owned(),
                    league_points: 1_407 - i as i64 * 168,
                    games: 120,
                }]
            } else {
                Vec::new()
            },
        })
        .collect()
}

fn item_stats(role: Role) -> Vec<ItemStat> {
    let build = role_build(role);
    let ids: Vec<i64> = build
        .core_items
        .iter()
        .chain(&build.situational_items)
        .chain(&[3165, 3116, 3020, 3157, 3041, 4628])
        .copied()
        .collect();
    let mut seen = Vec::new();
    ids.into_iter()
        .filter(|id| {
            let new = !seen.contains(id);
            seen.push(*id);
            new
        })
        .enumerate()
        .map(|(i, item_id)| {
            let pre = 0.52 + (pick(i + 11, 90) as f64) / 1000.0;
            let delta = (pick(i * 7 + 3, 140) as f64 - 50.0) / 1000.0;
            ItemStat {
                item_id,
                games: 3_975 / (i as u64 + 1),
                win_rate: pre + delta,
                pick_rate: 0.277 / (i as f64 * 0.6 + 1.0),
                pre_buy_win_rate: pre,
            }
        })
        .collect()
}

fn insights() -> ChampionInsights {
    ChampionInsights {
        insights: vec![
            "@spell_E@ can reach the target before the charm lands, which makes the combo hard to dodge.".to_owned(),
            "@spell_Q@ deals true damage on the way back, so aim the return path through the enemy.".to_owned(),
            "@spell_W@ targets champions you charmed first.".to_owned(),
            "@spell_R@ has three dashes; save the last one to leave the fight.".to_owned(),
        ],
        strengths: vec![
            "Safe laning phase with good waveclear.".to_owned(),
            "Picks off isolated targets with @spell_E@.".to_owned(),
            "High mobility from @spell_R@.".to_owned(),
        ],
        weaknesses: vec![
            "Relies on landing one skillshot.".to_owned(),
            "Falls off when behind.".to_owned(),
        ],
    }
}

fn matchups(id: i64) -> Vec<MatchupStats> {
    let pool: Vec<i64> = super::CHAMPIONS
        .iter()
        .map(|c| c.0)
        .filter(|c| *c != id)
        .collect();
    let champion_win_rate = 0.53;
    pool.iter()
        .enumerate()
        .map(|(i, &opponent_id)| {
            let pp = 0.082 - i as f64 * 0.0056;
            MatchupStats {
                opponent_id,
                games: 200 + pick(opponent_id as usize, 1_300) as u64,
                win_rate: champion_win_rate + pp,
                lane_win_rate: Some(0.5 + pp * 0.8),
                champion_win_rate,
                tier: Some(1 + (pick(opponent_id as usize + 2, 5) as u8).min(4)),
                patch: PATCH.to_owned(),
            }
        })
        .collect()
}

fn synergies(id: i64, ally: Role) -> Vec<SynergyStats> {
    let pool: Vec<i64> = role_pool(ally)
        .into_iter()
        .chain(super::CHAMPIONS.iter().map(|c| c.0))
        .filter(|c| *c != id)
        .collect();
    let mut seen = Vec::new();
    pool.into_iter()
        .filter(|c| {
            let new = !seen.contains(c);
            seen.push(*c);
            new
        })
        .take(24)
        .enumerate()
        .map(|(i, ally_id)| SynergyStats {
            ally_id,
            ally_role: Some(blitz_role(ally)),
            games: 120 + pick(ally_id as usize, 1_100) as u64,
            win_rate: 0.602 - i as f64 * 0.004,
            win_rate_delta: 0.034 - i as f64 * 0.0012,
            tier: Some(if i < 15 { 1 } else { 2 }),
            patch: PATCH.to_owned(),
        })
        .collect()
}

fn one_tricks() -> Vec<OtpPlayer> {
    let ranks = [
        ("CHALLENGER", 2_241),
        ("MASTER", 707),
        ("GRANDMASTER", 1_386),
        ("CHALLENGER", 2_264),
        ("GRANDMASTER", 1_225),
        ("MASTER", 146),
        ("MASTER", 1_361),
        ("MASTER", 144),
        ("GOLD", 0),
        ("GRANDMASTER", 1_710),
    ];
    let regions = ["EUW1", "KR", "NA1", "EUN1", "BR1"];
    NAMES
        .iter()
        .enumerate()
        .map(|(i, name)| {
            let (tier, lp) = ranks[i % ranks.len()];
            OtpPlayer {
                game_name: (*name).to_owned(),
                tag_line: format!("{}{}", name[..2].to_ascii_uppercase(), i + 1),
                region: regions[i % regions.len()].to_owned(),
                rank_tier: tier.to_owned(),
                rank_division: if tier == "GOLD" { "II" } else { "I" }.to_owned(),
                league_points: lp,
                games: 64 + pick(i + 5, 420) as u64,
                champion_share: 0.83 + pick(i, 17) as f64 / 100.0,
                win_rate: 0.52 + pick(i + 9, 35) as f64 / 100.0,
                otp_score: 68.0 - i as f64 * 0.7,
                keystone_id: [8112, 8128, 8214][i % 3],
            }
        })
        .collect()
}

fn pro_matches(id: i64, role: Role) -> Vec<ProMatch> {
    let players = [
        ("Lumen", "Night Owls"),
        ("Corvid", "Paper Tigers"),
        ("Corvid", "Paper Tigers"),
        ("Halcyon", "Gentle Tides"),
        ("Brisk", "Ironwood"),
        ("Lumen", "Night Owls"),
        ("Quill", "Harbor Lights"),
        ("Halcyon", "Gentle Tides"),
    ];
    let build = role_build(role);
    let pool = role_pool(role);
    let now = now_ms();
    players
        .iter()
        .enumerate()
        .map(|(i, (player, team))| {
            let mut items = build.core_items.clone();
            items.extend(build.boots);
            items.extend(build.situational_items.iter().skip(i % 2).take(2));
            ProMatch {
                player: (*player).to_owned(),
                team: (*team).to_owned(),
                region: ["EUW", "KR", "NA"][i % 3].to_owned(),
                timestamp_ms: now - (i as i64 * 9 + 7) * 86_400_000,
                duration_secs: 1_400 + pick(i, 600) as i64,
                win: i % 3 == 1,
                kills: pick(i + 1, 16) as i64,
                deaths: 1 + pick(i + 2, 8) as i64,
                assists: pick(i + 3, 12) as i64,
                champion_id: id,
                opponent_id: pool[(i + 2) % pool.len()],
                lane: "MID".to_owned(),
                items,
                runes: build.runes.perks.to_vec(),
                primary_tree: build.runes.primary_style,
                secondary_tree: build.runes.sub_style,
                spells: build.spells.to_vec(),
                // Like a real game: the starting items and a ward come
                // before the core items.
                build_path: build
                    .starting_items
                    .iter()
                    .chain(&[3340])
                    .chain(&build.core_items)
                    .chain(&build.boots)
                    .copied()
                    .collect(),
                skill_order: vec![1, 3, 2, 1, 1, 4, 1, 3, 1, 3, 4, 3, 3, 2, 2, 4, 2, 2],
            }
        })
        .collect()
}

// ---------------------------------------------------------------- modes

/// (id, name, rarity, icon file) of Arena augments.
const ARENA_AUGMENTS: [(i64, &str, u8, &str); 12] = [
    (
        1,
        "Accelerating Sorcery",
        2,
        "acceleratingsorcery_large.png",
    ),
    (6, "Blade Waltz", 2, "bladewaltz_large.png"),
    (15, "Circle of Death", 2, "circleofdeath_large.png"),
    (19, "Dashing", 2, "dashing_large.png"),
    (2, "Apex Inventor", 1, "apexinventor_large.png"),
    (13, "Celestial Body", 1, "celestialbody_large.png"),
    (16, "Combo Master", 1, "combomaster_large.png"),
    (24, "Die Another Day", 1, "dieanotherday_large.png"),
    (7, "Blunt Force", 0, "bluntforce_large.png"),
    (12, "Castle", 0, "castle_large.png"),
    (22, "Deft", 0, "deft_large.png"),
    (26, "Don't Blink", 0, "dontblink_large.png"),
];

/// (id, name, rarity, icon file) of ARAM Mayhem augments.
const MAYHEM_AUGMENTS: [(i64, &str, u8, &str); 18] = [
    (1001, "Titan's Resolve", 2, "iamthejuggernaut_large.png"),
    (1004, "Back To Basics", 2, "backtobasics_large.png"),
    (1006, "Blade Waltz", 2, "bladewaltz_large.png"),
    (1011, "Can't Touch This", 2, "canttouchthis_large.png"),
    (1015, "Circle of Death", 2, "circleofdeath_large.png"),
    (1027, "Earthwake", 2, "earthwake_large.png"),
    (1002, "Apex Inventor", 1, "apexinventor_large.png"),
    (1013, "Celestial Body", 1, "celestialbody_large.png"),
    (1029, "Ethereal Weapon", 1, "etherealweapon_large.png"),
    (1036, "Firebrand", 1, "firebrand_large.png"),
    (
        1038,
        "From Beginning To End",
        1,
        "frombeginningtoend_large.png",
    ),
    (1047, "It's Critical", 1, "itscritical_large.png"),
    (1007, "Blunt Force", 0, "bluntforce_large.png"),
    (1022, "Deft", 0, "deft_large.png"),
    (1025, "Dive Bomber", 0, "divebomber_large.png"),
    (1026, "Don't Blink", 0, "dontblink_large.png"),
    (1028, "Erosion", 0, "erosion_large.png"),
    (1044, "Ice Cold", 0, "icecold_large.png"),
];

fn augments(list: &[(i64, &str, u8, &str)]) -> Vec<Augment> {
    list.iter()
        .map(|&(id, name, rarity, icon)| Augment {
            id,
            name: name.to_owned(),
            description: String::new(),
            rarity,
            icon: icon.to_owned(),
        })
        .collect()
}

fn arena() -> ArenaChampion {
    let picks = |ids: &[i64], seed: usize| -> Vec<ArenaPick> {
        ids.iter()
            .enumerate()
            .map(|(i, &id)| ArenaPick {
                id,
                games: 900 - i as u64 * 40,
                pick_rate: (0.34 - i as f64 * 0.017).max(0.02) + pick(seed + i, 30) as f64 / 1000.0,
                avg_place: 3.2 + i as f64 * 0.05,
                top1: 0.18,
                top4: 0.7,
                tier: Some(1 + ((i + seed) % 5) as u8),
            })
            .collect()
    };
    let prismatic = [
        443054, 443055, 443056, 443058, 443059, 443060, 443061, 443062, 443063, 443064, 443069,
        443079,
    ];
    let common = [
        222065, 222502, 222503, 222504, 222510, 222512, 222517, 222522, 222523, 222524, 222525,
        222526, 222530, 223003,
    ];
    let starting = [221026, 221058, 222141];
    let mut items = picks(&prismatic, 1);
    items.extend(picks(&common, 2));
    items.extend(picks(&starting, 3));
    ArenaChampion {
        patch: PATCH.to_owned(),
        games: 16_805,
        pick_rate: 0.055,
        avg_place: 3.4,
        top1: 0.16,
        top4: 0.69,
        tier: Some(2),
        augments: picks(&ARENA_AUGMENTS.map(|a| a.0), 4),
        items,
        teammates: picks(&[50, 89, 25, 12, 117], 5),
        skill_order: vec![1, 2, 3, 1, 1, 4, 1, 3, 1, 3, 4, 3, 3, 2, 2, 4, 2, 2],
    }
}

fn classic(role: Role) -> ChampionPart {
    let build = |tags: &[&str], role: Role| ClassicBuild {
        name_tags: tags.iter().map(|t| (*t).to_owned()).collect(),
        role: Some(blitz_role(role)),
        starting_items: vec![771056, 772003],
        core_items: vec![773089, 773020, 773157],
        optional_items: vec![773135, 773165, 773102, 773116, 773100],
        spells: vec![4, 14],
        skill_order: vec![1, 2, 3, 1, 1, 4, 1, 2, 1, 2, 4, 2, 2, 3, 3, 4, 3, 3],
        masteries: vec![
            (511, 1),
            (513, 4),
            (523, 4),
            (531, 3),
            (533, 1),
            (543, 3),
            (552, 3),
            (553, 1),
            (562, 1),
            (612, 3),
            (613, 1),
            (621, 3),
            (622, 2),
        ],
        runes: vec![
            ("quintessence".to_owned(), vec![775357; 3]),
            ("mark".to_owned(), vec![775273; 9]),
            ("seal".to_owned(), vec![775317; 9]),
            ("glyph".to_owned(), vec![775297; 9]),
        ],
    };
    // The shape of Riot's trees: the highest rank per cell, 0 for no
    // mastery, and which masteries need another one first.
    let tree = |name: &str, base: i64, ranks: [[u8; 4]; 6], requires: &[(i64, i64)]| MasteryTree {
        name: name.to_owned(),
        rows: (0..)
            .zip(ranks)
            .map(|(row, ranks)| {
                (0..)
                    .zip(ranks)
                    .map(|(col, max_rank)| {
                        let id = base + (row + 1) * 10 + col + 1;
                        (max_rank > 0).then(|| Mastery {
                            id,
                            name: format!("{name} {}", row * 4 + col + 1),
                            description: "A synthetic mastery for demo mode.".to_owned(),
                            max_rank,
                            requires: requires.iter().find(|r| r.0 == id).map(|r| r.1),
                        })
                    })
                    .collect()
            })
            .collect(),
    };
    let rune = |id: i64, kind: &str, stat: &str, amount: f64| ClassicRune {
        id,
        kind: kind.to_owned(),
        title: format!("{} of {stat}", kind.trim_start_matches('k')),
        stat_name: stat.to_owned(),
        amount,
    };
    ChampionPart::Classic {
        builds: vec![build(&["AP"], role), build(&["AP", "ADC"], Role::Bottom)],
        masteries: vec![
            tree(
                "Offense",
                500,
                [
                    [1, 4, 4, 2],
                    [0, 4, 4, 1],
                    [3, 1, 1, 0],
                    [2, 2, 3, 1],
                    [1, 3, 4, 0],
                    [0, 1, 0, 0],
                ],
                &[(532, 522), (533, 523), (551, 541)],
            ),
            tree(
                "Defense",
                600,
                [
                    [1, 3, 4, 2],
                    [3, 3, 0, 1],
                    [2, 2, 1, 1],
                    [1, 3, 3, 0],
                    [1, 3, 1, 1],
                    [0, 1, 0, 0],
                ],
                &[(624, 614), (633, 613), (641, 631)],
            ),
            tree(
                "Utility",
                700,
                [
                    [1, 3, 3, 1],
                    [1, 3, 3, 2],
                    [4, 1, 3, 1],
                    [2, 4, 3, 1],
                    [1, 3, 0, 0],
                    [0, 1, 0, 0],
                ],
                &[(741, 731), (744, 734)],
            ),
        ],
        runes: vec![
            rune(775357, "kQuintessence", "Ability Power", 5.0),
            rune(775273, "kMark", "Magic Penetration", 1.0),
            rune(775317, "kSeal", "Armor", 1.0),
            rune(775297, "kGlyph", "Ability Power", 1.2),
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rl_engine::blitz::BuildFilter;

    #[test]
    fn every_part_answers() {
        let keys = [
            PartKey::Stats(Queue::RankedSolo),
            PartKey::Builds {
                queue: Queue::Aram,
                filter: BuildFilter::default(),
            },
            PartKey::ItemStats,
            PartKey::Insights,
            PartKey::Matchups,
            PartKey::Synergies(Role::Jungle),
            PartKey::OneTricks,
            PartKey::ProMatches,
            PartKey::Arena,
            PartKey::Mayhem,
            PartKey::Classic,
        ];
        for key in keys {
            let request = PartRequest {
                champion_id: 103,
                role: Some(Role::Middle),
                key,
                rank: Default::default(),
            };
            assert!(matches!(answer(PartsMode::Data, request), Some(Ok(_))));
            assert!(matches!(answer(PartsMode::Error, request), Some(Err(_))));
            assert!(answer(PartsMode::Loading, request).is_none());
        }
    }
}
