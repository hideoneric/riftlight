//! Demo answers for the content pages.
//!
//! League Classic champions, masteries and runes are public game data, so
//! the demo loads them with the real [`ContentClient`] (fetched at runtime,
//! never stored in the repo). Augment tiers, the ARAM Mayhem update and the
//! articles are invented here: names, descriptions, tiers and article text
//! are made up. Icons are CommunityDragon augment icons and Data Dragon
//! splash art, picked by file name.

use std::sync::Arc;

use rl_engine::content::parse::augment_icon;
use rl_engine::content::{
    Article, ArticleKind, ArticleSummary, Augment, AugmentList, AugmentMode, AugmentRarity, Band,
    Block, ContentClient, ContentRequest, ContentResponse, EmbeddedBuild, Headliner, MayhemUpdate,
    Milestone, Mission, MissionTier, Reward, Span, Tone,
};

use super::PATCH;

/// Answers one content request in demo mode.
pub async fn answer(client: Option<ContentClient>, request: ContentRequest) -> ContentResponse {
    match request {
        ContentRequest::ClassicChampions
        | ContentRequest::ClassicMasteries
        | ContentRequest::ClassicRunes
        | ContentRequest::Image { .. }
        | ContentRequest::Thumbnail { .. } => match client {
            Some(client) => client.load(request, "en_US").await,
            None => ContentResponse::failed(request, "Demo mode: no network client.".to_owned()),
        },
        ContentRequest::Augments(mode) => {
            ContentResponse::Augments(mode, Ok(Arc::new(augment_list(mode))))
        }
        // Demo mode does not read the screen.
        ContentRequest::CardNames(mode) => ContentResponse::CardNames(mode, Ok(Arc::default())),
        ContentRequest::MayhemUpdate => ContentResponse::MayhemUpdate(Ok(Arc::new(update()))),
        ContentRequest::Articles => ContentResponse::Articles(Ok(Arc::new(
            articles().into_iter().map(|a| a.summary).collect(),
        ))),
        ContentRequest::Article { url } => {
            let result = articles()
                .into_iter()
                .find(|a| a.summary.url == url)
                .map(Arc::new)
                .ok_or_else(|| "Demo mode: no such article.".to_owned());
            ContentResponse::Article { url, result }
        }
    }
}

// ---------------------------------------------------------------- augments

/// (name, icon file, description markup, tier, top champion keys)
type AugmentRow = (&'static str, &'static str, &'static str, u8, [i64; 5]);

const PRISMATIC: [AugmentRow; 8] = [
    (
        "Quiet Genius",
        "eureka_large.png",
        "Gain <scaleAbilityHaste>Ability Haste</scaleAbilityHaste> equal to <scaleAP>30% %i:scaleAP% Ability Power</scaleAP>.",
        1,
        [134, 61, 103, 99, 4],
    ),
    (
        "Towering Form",
        "goliath_large.png",
        "Become large, gaining <scaleHealth>35% %i:scaleHealth% Health</scaleHealth> and <scaleAP>15% Adaptive Force</scaleAP>.",
        1,
        [54, 3, 33, 36, 78],
    ),
    (
        "Loop Engine",
        "recursion_large.png",
        "Gain 60 Ability Haste, plus 3 Ability Haste per takedown.",
        1,
        [25, 101, 50, 112, 161],
    ),
    (
        "Glass Knuckles",
        "jeweledgauntlet_large.png",
        "Your Abilities can <keyword>Critically Strike</keyword>. Gain <scaleCrit>25% Crit Chance</scaleCrit>.",
        1,
        [91, 238, 7, 84, 105],
    ),
    (
        "Back To Roots",
        "backtobasics_large.png",
        "Gain increased Ability Damage, <healing>Healing</healing>, <shield>Shielding</shield>, and Ability Haste, but you <danger>cannot use your Ultimate Ability</danger>.",
        2,
        [1, 63, 8, 30, 127],
    ),
    (
        "Blade Storm",
        "bladewaltz_large.png",
        "Dash through enemies, dealing <physicalDamage>physical damage</physicalDamage> and becoming <keyword>Untargetable</keyword>.<br><quest>QUEST:</quest> Score 10 takedowns.<br><reward>REWARD:</reward> The dash gains one extra charge.",
        2,
        [157, 777, 39, 92, 114],
    ),
    (
        "Ring of Ruin",
        "circleofdeath_large.png",
        "Heals also deal <magicDamage>magic damage</magicDamage> to the nearest enemy equal to 40% of the heal.",
        2,
        [16, 37, 40, 267, 117],
    ),
    (
        "Mind Over Steel",
        "madscientist_large.png",
        "On each Revive, you grow large (gaining <scaleAP>Adaptive Force</scaleAP> and <scaleHealth>Health</scaleHealth>) or tiny (gaining Ability Haste and <speed>Movement Speed</speed>).",
        3,
        [143, 412, 89, 201, 12],
    ),
];

const GOLD: [AugmentRow; 8] = [
    (
        "Steady Hands",
        "apexinventor_large.png",
        "Gain 25 Item Haste. Your active items deal 20% more damage.",
        1,
        [55, 245, 517, 131, 69],
    ),
    (
        "Sirens",
        "weewooweewoo_large.png",
        "Gain <speed>20% Movement Speed</speed> when moving toward a low health ally.",
        2,
        [16, 350, 40, 117, 267],
    ),
    (
        "Star Mass",
        "celestialbody_large.png",
        "Gain <scaleHealth>1000 Health</scaleHealth> but deal 10% less damage.",
        2,
        [57, 32, 113, 20, 154],
    ),
    (
        "Dawn Resolve",
        "dawnbringersresolve_large.png",
        "When you drop below 50% Health, <healing>heal</healing> for 18% of your missing Health over 3 seconds.",
        2,
        [86, 122, 875, 266, 58],
    ),
    (
        "Phantom Edge",
        "etherealweapon_large.png",
        "Your <onHit>On-Hit</onHit> effects also apply on ability hits once per cast.",
        3,
        [429, 221, 145, 222, 202],
    ),
    (
        "Fire Mark",
        "firebrand_large.png",
        "Attacks apply a <keyword>Burn</keyword> that deals <magicDamage>magic damage</magicDamage> over 4 seconds.",
        3,
        [41, 23, 2, 48, 24],
    ),
    (
        "First to Last",
        "frombeginningtoend_large.png",
        "Gain <scaleAD>12 %i:scaleAD% Attack Damage</scaleAD> and <scaleAP>20 Ability Power</scaleAP> after your first takedown.",
        4,
        [84, 7, 38, 245, 91],
    ),
    (
        "Critical Mass",
        "itscritical_large.png",
        "Gain <scaleCrit>20% Critical Strike Chance</scaleCrit>.",
        4,
        [222, 21, 51, 202, 81],
    ),
];

const SILVER: [AugmentRow; 8] = [
    (
        "Heavy Swing",
        "bluntforce_large.png",
        "Gain <scaleAD>10% Attack Damage</scaleAD>.",
        2,
        [122, 24, 2, 23, 75],
    ),
    (
        "Quick Fingers",
        "deft_large.png",
        "Gain <attackSpeed>40% Attack Speed</attackSpeed>.",
        2,
        [67, 222, 21, 29, 96],
    ),
    (
        "Skydive",
        "divebomber_large.png",
        "When you die, deal <trueDamage>true damage</trueDamage> to enemies near you.",
        3,
        [11, 35, 107, 121, 238],
    ),
    (
        "Steady Gaze",
        "dontblink_large.png",
        "Gain <speed>12% Movement Speed</speed> while you can see an enemy champion.",
        3,
        [110, 145, 51, 236, 498],
    ),
    (
        "Wear Down",
        "erosion_large.png",
        "Damaging enemies reduces their <scaleArmor>Armor</scaleArmor> and <scaleMR>Magic Resist</scaleMR> by 2% per stack.",
        3,
        [3, 89, 111, 516, 12],
    ),
    (
        "Bandage Pack",
        "firstaidkit_large.png",
        "Gain <healing>20% Heal and Shield Power</healing>.",
        4,
        [16, 37, 40, 267, 117],
    ),
    (
        "Frostbite",
        "icecold_large.png",
        "Your slows are 30% stronger.",
        4,
        [22, 34, 45, 50, 63],
    ),
    (
        "Ember Soul",
        "infernalsoul_large.png",
        "Your Abilities deal bonus <magicDamage>magic damage</magicDamage> once every 4 seconds.",
        5,
        [1, 4, 7, 8, 13],
    ),
];

fn augment(mode: AugmentMode, id: i64, rarity: AugmentRarity, row: &AugmentRow) -> Augment {
    let (name, icon, description, tier, champions) = *row;
    Augment {
        id,
        name: name.to_owned(),
        description: description.to_owned(),
        rarity,
        tier: Some(tier),
        top_champions: champions.into_iter().filter(|&c| c > 0).collect(),
        icon_url: augment_icon(mode, icon),
    }
}

fn augment_list(mode: AugmentMode) -> AugmentList {
    let mut augments = Vec::new();
    for (rarity, rows, base) in [
        (AugmentRarity::Prismatic, &PRISMATIC, 9000),
        (AugmentRarity::Gold, &GOLD, 9100),
        (AugmentRarity::Silver, &SILVER, 9200),
    ] {
        for (i, row) in rows.iter().enumerate() {
            augments.push(augment(mode, base + i as i64, rarity, row));
        }
    }
    AugmentList {
        patch: PATCH.to_owned(),
        augments,
    }
}

// ---------------------------------------------------------------- update

fn update() -> MayhemUpdate {
    let mode = AugmentMode::AramMayhem;
    let new_augments = vec![
        augment(
            mode,
            9301,
            AugmentRarity::Silver,
            &(
                "Stand Firm",
                "deft_large.png",
                "Gain bonus <scaleArmor>Armor</scaleArmor>, <scaleMR>Magic Resist</scaleMR>, and <keyword>Tenacity</keyword>. This bonus increases when you're below <healing>40% maximum Health</healing>.",
                3,
                [0; 5],
            ),
        ),
        augment(
            mode,
            9302,
            AugmentRarity::Silver,
            &(
                "Iron Coat",
                "bluntforce_large.png",
                "Gain <scaleArmor>20 Armor</scaleArmor>, then increase your bonus <scaleArmor>Armor</scaleArmor> by 25%.",
                3,
                [0; 5],
            ),
        ),
        augment(
            mode,
            9303,
            AugmentRarity::Silver,
            &(
                "Spell Ward",
                "dontblink_large.png",
                "Gain <scaleMR>20 Magic Resist</scaleMR>, then increase your bonus <scaleMR>Magic Resist</scaleMR> by 25%.",
                3,
                [0; 5],
            ),
        ),
        augment(
            mode,
            9304,
            AugmentRarity::Gold,
            &(
                "Goo Burst",
                "erosion_large.png",
                "Every few seconds, <keyword>Autocast</keyword> a burst of goo from your body, dealing <magicDamage>magic damage</magicDamage> to nearby enemies.<br>If you hit a champion, leave a puddle that <healing>heals</healing> you when walked over.",
                3,
                [0; 5],
            ),
        ),
    ];
    let removed_augments = vec![
        augment(
            mode,
            9311,
            AugmentRarity::Gold,
            &(
                "Charge Field",
                "divebomber_large.png",
                "On Ultimate cast, spawn a <keyword>Zone</keyword> that grants <scaleAbilityHaste>Ability Haste</scaleAbilityHaste> and <speed>Movement Speed</speed>. While inside, it fires missiles that deal <magicDamage>20% of your damage</magicDamage>.",
                3,
                [0; 5],
            ),
        ),
        augment(
            mode,
            9312,
            AugmentRarity::Silver,
            &(
                "Pep Talk",
                "firstaidkit_large.png",
                "Allies cheer when you walk past, granting you a <shield>Shield</shield> and <speed>Movement Speed</speed>.",
                3,
                [0; 5],
            ),
        ),
        augment(
            mode,
            9313,
            AugmentRarity::Prismatic,
            &(
                "Squall",
                "icecold_large.png",
                "Gusts circle your Snowball, <keyword>slowing</keyword> and damaging nearby enemies. When your Snowball hits a champion, they are trapped in the storm.",
                3,
                [0; 5],
            ),
        ),
    ];
    let headliner =
        |id: &str, name: &str, short: &str, description: &str, missions: bool| Headliner {
            id: id.to_owned(),
            name: name.to_owned(),
            short: short.to_owned(),
            description: description.to_owned(),
            icon_url: None,
            has_missions: missions,
        };
    let mut headliners = vec![
        headliner(
            "owls",
            "The Static Owls",
            "Some Augments are enhanced by the band!",
            "Band members have a chance to put Stickers on your Augments, granting a bonus if you pick a stickered Augment. Each member gives a unique bonus.",
            true,
        ),
        headliner(
            "glass",
            "Glass Comets",
            "Collect all 4 cards to gain an Augment!",
            "Band members sometimes throw cards to their loyal fans. Collect them all to gain an extra Augment and prove your devotion!",
            true,
        ),
        headliner(
            "iron",
            "Iron Chorus",
            "Empower your Abilities!",
            "<keyword>Empower</keyword> one of your basic Abilities, granting it <scaleAbilityHaste>20 Ability Haste</scaleAbilityHaste>, 10% increased damage, and 10% increased <healing>Healing</healing> and <shield>Shielding</shield>. At level 18, <keyword>Empower</keyword> another Ability.",
            true,
        ),
        headliner(
            "fans",
            "Front Row",
            "Extra Augment at Level 21!",
            "All players have their level cap increased to 21 and gain extra experience. Gain an extra Augment at level 21!",
            true,
        ),
        headliner(
            "arcade",
            "Bit Brigade",
            "Gain access to Revive upon dying!",
            "When you die, insert a coin to revive in place once per game.",
            false,
        ),
        headliner(
            "tea",
            "Tea Party",
            "Healing Relics are empowered!",
            "Health relics heal for 50% more and grant <speed>Movement Speed</speed> for 2 seconds.",
            false,
        ),
        headliner(
            "hive",
            "The Hive",
            "Grab the Honey, avoid the Bees!",
            "Honey and Bees fly across the map. Small Honey grants you and your team <gold>25 gold</gold> and heals you for <healing>15% of your maximum health</healing>. Being struck by a Bee damages you for <danger>10% of your maximum health</danger>.",
            false,
        ),
    ];
    // Stand-in art: augment icons from CommunityDragon.
    for (h, icon) in headliners.iter_mut().zip([
        "celestialbody_large.png",
        "apexinventor_large.png",
        "dawnbringersresolve_large.png",
        "weewooweewoo_large.png",
        "etherealweapon_large.png",
        "firebrand_large.png",
        "infernalsoul_large.png",
    ]) {
        h.icon_url = Some(augment_icon(mode, icon));
    }
    const REWARD_ICONS: [&str; 6] = [
        "eureka_large.png",
        "goliath_large.png",
        "recursion_large.png",
        "bladewaltz_large.png",
        "madscientist_large.png",
        "circleofdeath_large.png",
    ];
    let reward = |name: &str, kind: &str, quantity: u32| Reward {
        name: name.to_owned(),
        kind: kind.to_owned(),
        quantity,
        icon_url: (kind != "fame").then(|| {
            let i = name.bytes().map(usize::from).sum::<usize>() % REWARD_ICONS.len();
            augment_icon(mode, REWARD_ICONS[i])
        }),
    };
    let superstar = [1000, 3200, 5800, 8800, 14000]
        .into_iter()
        .enumerate()
        .map(|(i, threshold)| Milestone {
            threshold,
            rewards: vec![
                reward(&format!("Stage Poro {}", i + 1), "icon", 1),
                reward(
                    [
                        "Hard Candy",
                        "Music Trail",
                        "Red Hat",
                        "Orange Essence",
                        "Encore",
                    ][i],
                    "emote",
                    1,
                ),
            ],
        })
        .collect();
    let missions = vec![
        mission(&[(
            "Dance in the middle of the map",
            "Type /dance, or use your Dance hotkey",
        )]),
        mission(&[(
            "Score 45 takedowns",
            "Takedowns include both kills and assists",
        )]),
        mission(&[
            ("Land 45 skillshots", ""),
            (
                "Land 65 skillshots",
                "Skillshots are aiming abilities (line, cone, or area)",
            ),
        ]),
        mission(&[
            ("Hit enemies with <keyword>Snowballs</keyword> 8 times", ""),
            (
                "Hit enemies with <keyword>Snowballs</keyword> 12 times",
                "Hit enemy champions with the Summoner Spell, Snowball (Mark)",
            ),
        ]),
    ];
    let band_rewards = [
        "Fruity",
        "No Mana, No Problem",
        "Hands off the Talent",
        "Prospect Icon",
        "100 Orange Essence",
        "Member Icon",
    ];
    let milestones: Vec<Milestone> = band_rewards
        .iter()
        .enumerate()
        .map(|(i, name)| Milestone {
            threshold: i as u32 + 1,
            rewards: vec![
                reward(name, if i < 3 { "augment" } else { "icon" }, 1),
                reward("Fame", "fame", 80),
            ],
        })
        .collect();
    let bands = headliners
        .iter()
        .filter(|h| h.has_missions)
        .map(|h| Band {
            name: h.name.clone(),
            short: h.short.clone(),
            icon_url: h.icon_url.clone(),
            missions: missions.clone(),
            milestones: milestones.clone(),
        })
        .collect();
    MayhemUpdate {
        patch: PATCH.to_owned(),
        previous_patch: "16.22".to_owned(),
        new_augments,
        removed_augments,
        headliners,
        superstar,
        bands,
    }
}

fn mission(tiers: &[(&str, &str)]) -> Mission {
    Mission {
        tiers: tiers
            .iter()
            .map(|(name, description)| MissionTier {
                name: (*name).to_owned(),
                description: (*description).to_owned(),
            })
            .collect(),
    }
}

// ---------------------------------------------------------------- articles

const DAY: i64 = 86_400;

fn splash(champion: &str) -> Option<String> {
    Some(format!(
        "https://ddragon.leagueoflegends.com/cdn/img/champion/splash/{champion}_0.jpg"
    ))
}

fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn text(s: &str) -> Span {
    Span {
        text: s.to_owned(),
        ..Span::default()
    }
}

fn bold(s: &str) -> Span {
    Span {
        bold: true,
        ..text(s)
    }
}

fn link(s: &str, url: &str) -> Span {
    Span {
        link: Some(url.to_owned()),
        tone: Tone::Plain,
        ..text(s)
    }
}

fn heading(s: &str) -> Block {
    Block::Heading {
        level: 2,
        text: s.to_owned(),
    }
}

fn para(spans: Vec<Span>) -> Block {
    Block::Paragraph(spans)
}

/// (title, description, champion for the image, days ago, category, kind)
type ArticleRow = (
    &'static str,
    &'static str,
    &'static str,
    i64,
    &'static str,
    ArticleKind,
);

const ARTICLES: [ArticleRow; 12] = [
    (
        "Riftlight Preview: The Season Ahead",
        "A look at what the next season brings: a refreshed map, new items and the first champion of the year.",
        "Aurora",
        1,
        "Game Updates",
        ArticleKind::News,
    ),
    (
        "Ahri Build Guide",
        "How to play Ahri in the mid lane: runes, items, combos and a game plan for every phase.",
        "Ahri",
        2,
        "Guides",
        ArticleKind::Guide,
    ),
    (
        "Patch 26.23 Notes",
        "Voice chat for parties, champion buffs, nerfs to two junglers and a round of item changes.",
        "Jinx",
        5,
        "Patch Notes",
        ArticleKind::News,
    ),
    (
        "Best ARAM Mayhem Augments for Mages",
        "The ARAM Mayhem augments that suit mages best, ranked from our tiers across ten champions.",
        "Lux",
        6,
        "Guides",
        ArticleKind::Guide,
    ),
    (
        "Spring Finals: Preview and Schedule",
        "Who plays whom, when the matches start and what to watch for in each series.",
        "Azir",
        9,
        "Esports",
        ArticleKind::News,
    ),
    (
        "Best ARAM Mayhem Augments for Marksmen",
        "Attack speed, crit and on-hit: which augments lift each marksman the most.",
        "Caitlyn",
        11,
        "Guides",
        ArticleKind::Guide,
    ),
    (
        "Mid-Season Dev Update",
        "The team shares plans for matchmaking, new modes and changes to ranked rewards.",
        "Ezreal",
        13,
        "Dev",
        ArticleKind::News,
    ),
    (
        "Augment Combos That Work",
        "Pairs of augments that do more together than apart, with the champions that use them best.",
        "Kayle",
        15,
        "Guides",
        ArticleKind::Guide,
    ),
    (
        "Patch 26.22 Notes",
        "Mage items get a pass, two tanks get reworked passives and ARAM Mayhem gets new headliners.",
        "Seraphine",
        19,
        "Patch Notes",
        ArticleKind::News,
    ),
    (
        "Quarterfinals: Results and Highlights",
        "Every series in short, the best plays and the teams that move on.",
        "Galio",
        20,
        "Esports",
        ArticleKind::News,
    ),
    (
        "How to Counter Zed in Mid",
        "Matchups, item answers and the timings that keep Zed from snowballing.",
        "Zed",
        21,
        "Guides",
        ArticleKind::Guide,
    ),
    (
        "Thresh Build Guide",
        "Hooks, lantern saves and roams: a support guide with runes and items.",
        "Thresh",
        24,
        "Guides",
        ArticleKind::Guide,
    ),
];

fn articles() -> Vec<Article> {
    let now = now();
    ARTICLES
        .iter()
        .enumerate()
        .map(
            |(i, &(title, description, champion, days, category, kind))| {
                let summary = ArticleSummary {
                    title: title.to_owned(),
                    description: description.to_owned(),
                    url: format!("demo://article/{i}"),
                    image_url: splash(champion),
                    published: now - days * DAY,
                    category: category.to_owned(),
                    kind,
                    source: "Riftlight demo".to_owned(),
                };
                let blocks = if kind == ArticleKind::Guide {
                    guide_body(champion)
                } else {
                    news_body(title)
                };
                Article {
                    summary,
                    author: Some("Demo Writer".to_owned()),
                    banner_url: splash(champion),
                    blocks,
                }
            },
        )
        .collect()
}

fn news_body(title: &str) -> Vec<Block> {
    vec![
        para(vec![text(&format!(
            "{title} is a demo article. Every line here is made up so the page can show headings, paragraphs, lists, quotes and media without real articles."
        ))]),
        para(vec![
            text(
                "Two developers walk through the plans before the video cuts to a new map, a five-champion lineup and a selection screen for ",
            ),
            bold("Blitzcrank"),
            text("."),
        ]),
        // One of Riot's own videos, for its thumbnail.
        Block::Video("https://www.youtube.com/watch?v=aR-KAldshAE".to_owned()),
        heading("What is changing?"),
        para(vec![text(
            "The map gets new brush, a second river crossing and faster minion waves. Items are sorted into fewer, clearer groups.",
        )]),
        Block::ListItem(vec![
            bold("New map: "),
            text("wider lanes and a shorter river."),
        ]),
        Block::ListItem(vec![
            bold("New client: "),
            text("faster to start and easier to read."),
        ]),
        Block::ListItem(vec![bold("Ranked: "), text("one split per season.")]),
        heading("When does it come out?"),
        para(vec![text(
            "The team names no exact date yet. A full reveal follows in January.",
        )]),
        Block::Quote(vec![text(
            "We want the first ten minutes of every game to feel new again.",
        )]),
        heading("What is still open?"),
        para(vec![
            text("Prices, the item list and the champion lineup are not final. Read the "),
            link(
                "patch notes",
                "https://www.leagueoflegends.com/en-us/news/game-updates/",
            ),
            text(" for the current game."),
        ]),
        Block::Rule,
        heading("Frequently asked questions"),
        para(vec![
            bold("Do I keep my skins? "),
            text("Yes, every skin carries over."),
        ]),
    ]
}

fn guide_body(champion: &str) -> Vec<Block> {
    vec![
        heading("Overview"),
        para(vec![
            bold(champion),
            text(
                " is a demo guide subject. This text is invented to show how a guide reads: a short intro, an embedded build, then the keys to the champion, strengths, weaknesses and a game plan. You can find the current runes, items and matchups on the ",
            ),
            bold(&format!("{champion} build page")),
            text("."),
        ]),
        Block::Build(Box::new(EmbeddedBuild {
            champion_id: 103,
            title: format!("{champion} Mid Builds"),
            label: "AP".to_owned(),
            games: 41_326,
            runes: vec![8112, 8143, 8140, 8135, 8226, 8210, 5008, 5008, 5001],
            core_items: vec![3020, 6655, 4645, 3089, 3157, 3135],
            situational_items: vec![3165, 3102, 4628, 3116, 3003],
        })),
        heading(&format!("Keys to Remember for {champion}")),
        Block::ListItem(vec![text(
            "Trade when your main spell is up, back off when it is down.",
        )]),
        Block::ListItem(vec![text("Hold your dash for the enemy's engage.")]),
        Block::ListItem(vec![text("Push the wave before you roam.")]),
        heading("Strengths"),
        para(vec![text(
            "Strong pick potential, safe laning and good waveclear.",
        )]),
        heading("Weaknesses"),
        para(vec![text(
            "Falls off against tanks late and needs her charm to hit.",
        )]),
        heading("Game Plan"),
        para(vec![text(
            "Farm safely to your first item, then roam to the side lanes and group for objectives after twenty minutes.",
        )]),
    ]
}
