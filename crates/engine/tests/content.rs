//! Parsers of the content sources, on small synthetic inputs.

use rl_engine::content::parse::{
    MayhemTexts, augment_list, augment_names, classic_champions, classic_masteries, classic_runes,
    iso_to_unix, item_names, mayhem_update, patches, riot_article, riot_news, rune_icons,
};
use rl_engine::content::{AugmentMode, AugmentRarity, Block, RuneSlot};

#[test]
fn classic_champions_keep_only_classic_ids() {
    let json = r#"[{"id":-1,"name":"None"},{"id":103,"name":"Ahri"},
        {"id":60103,"name":"Ahri"},{"id":60001,"name":"Annie"},{"id":60002,"name":""}]"#;
    let list = classic_champions(json).unwrap();
    assert_eq!(list.len(), 2);
    assert_eq!(list[0].name, "Ahri");
    assert_eq!(list[0].champion_id, 103);
    assert!(list[1].icon_url.ends_with("/60001.png"));
}

#[test]
fn masteries_keep_empty_slots() {
    let json = r#"{"trees":[{"name":"Offense","rows":[
        {"pointsRequired":0,"masteries":[{"id":1,"name":"A","maxRank":4,"description":"x"},null]},
        {"pointsRequired":4,"masteries":[null,{"id":2,"name":"B","maxRank":1}]}]}]}"#;
    let trees = classic_masteries(json).unwrap();
    assert_eq!(trees[0].rows.len(), 2);
    assert_eq!(trees[0].rows[1].points_required, 4);
    assert!(trees[0].rows[1].slots[0].is_none());
    assert_eq!(trees[0].rows[0].slots[0].as_ref().unwrap().max_rank, 4);
    assert!(classic_masteries(r#"{"trees":[]}"#).is_err());
}

#[test]
fn runes_sort_by_slot_and_skip_unknown_types() {
    let json = r#"[{"id":3,"type":"kGlyph","statName":"Armor","tooltip":"+1 Armor","amount":1},
        {"id":1,"type":"kMark","statName":"Attack Speed","tooltip":"+1.7% Attack Speed","amount":1.7},
        {"id":2,"type":"kOther","statName":"X"}]"#;
    let icons = r#"[{"id":3,"iconPath":"/lol-game-data/assets/ASSETS/Loadouts/JadeRunes/b_3_3.png"},
        {"id":1}]"#;
    let runes = classic_runes(json, &rune_icons(icons).unwrap()).unwrap();
    assert_eq!(runes.len(), 2);
    // Its own icon, or the slot's when the client's list has none.
    assert!(
        runes[1]
            .icon_url
            .ends_with("/default/assets/loadouts/jaderunes/b_3_3.png")
    );
    assert!(runes[0].icon_url.ends_with("/jaderunes/r_1_3.png"));
    assert_eq!(runes[0].slot, RuneSlot::Mark);
    assert_eq!(runes[1].slot, RuneSlot::Glyph);
}

#[test]
fn augment_tiers_join_by_id() {
    let names = r#"{"1":{"id":1,"displayName":"Quiet Genius","description":"Gain <scaleAP>AP</scaleAP>.",
            "iconLarge":"x/eureka_large.png","rarity":2},
        "2":{"id":2,"displayName":"Heavy Swing","description":"","tooltip":"Hit hard.","iconLarge":"blunt.png","rarity":0},
        "3":{"id":3,"displayName":"Off","rarity":1,"enabled":false}}"#;
    let tiers = r#"{"data":[{"augment_id":"1","stats":{"tier":1,"top_champions":[{"champion_id":103},{"champion_id":"7"}]}}]}"#;
    let list = augment_list(names, Some(tiers), AugmentMode::Arena, "16.23").unwrap();
    assert_eq!(list.augments.len(), 2);
    let first = &list.augments[0];
    assert_eq!(first.rarity, AugmentRarity::Prismatic);
    assert_eq!(first.tier, Some(1));
    assert_eq!(first.top_champions, vec![103, 7]);
    assert!(
        first
            .icon_url
            .ends_with("/cherry/augments/icons/eureka_large.png")
    );
    assert_eq!(list.augments[1].description, "Hit hard.");
    assert_eq!(list.augments[1].tier, None);
    // Without tiers the list still loads.
    assert!(augment_list(names, None, AugmentMode::AramMayhem, "16.23").is_ok());
}

#[test]
fn patches_take_the_two_newest() {
    let (current, previous, full) = patches(r#"["16.23.1","16.23.0","16.22.1"]"#).unwrap();
    assert_eq!(
        (current.as_str(), previous.as_str(), full.as_str()),
        ("16.23", "16.22", "16.23.1")
    );
    assert!(patches("[]").is_err());
}

#[test]
fn mayhem_update_diffs_augments_and_groups_bands() {
    let aug = |ids: &[i64]| {
        let entries: Vec<String> = ids
            .iter()
            .map(|id| {
                format!(r#""{id}":{{"id":{id},"displayName":"Aug {id}","iconLarge":"a.png","rarity":1}}"#)
            })
            .collect();
        format!("{{{}}}", entries.join(","))
    };
    let stages = r#"{"s1":{"id":"s1","name":"Band One","shortDescription":"Short","description":"Long"},
        "s2":{"id":"s2","name":"Quiet Stage","shortDescription":"","description":""}}"#;
    let missions =
        r#"{"m1":{"band":"b1","order":1,"tiers":[{"name":"Do it","description":"","tier":1}]}}"#;
    let rewards = r#"{"b1":{"stage":"s1","milestones":[{"missionsCompleted":1,"rewards":[
            {"name":"Fame","type":"fame","quantity":80},{"name":"Poro","type":"icon"}]}]},
        "Superstar":{"milestones":[{"missionsCompleted":1000,"rewards":[{"name":"Hat","type":"emote"}]}]}}"#;
    let current = aug(&[1, 2, 4]);
    let previous = aug(&[1, 2, 3]);
    let update = mayhem_update(
        MayhemTexts {
            augments: &current,
            previous_augments: &previous,
            stages,
            missions,
            rewards,
        },
        "16.23",
        "16.22",
    )
    .unwrap();
    assert_eq!(update.new_augments.len(), 1);
    assert_eq!(update.new_augments[0].id, 4);
    assert_eq!(update.removed_augments[0].id, 3);
    assert_eq!(update.headliners[0].name, "Band One");
    assert!(update.headliners[0].has_missions);
    assert_eq!(update.superstar[0].threshold, 1000);
    assert_eq!(update.bands.len(), 1);
    assert_eq!(update.bands[0].fame_total(), 80);
    assert_eq!(update.bands[0].tiers_to_complete(), 1);
}

fn page(blades: &str) -> String {
    format!(
        r#"<html><script id="__NEXT_DATA__" type="application/json">{{"props":{{"pageProps":{{"page":{{"blades":[{blades}]}}}}}}}}</script></html>"#
    )
}

#[test]
fn riot_news_lists_articles_newest_first() {
    let html = page(
        r#"{"items":[
          {"title":"Old","publishedAt":"2026-01-01T00:00:00.000Z","action":{"type":"weblink","payload":{"url":"/en-us/news/game-updates/old/"}},"category":{"title":"Game Updates"}},
          {"title":"New","publishedAt":"2026-02-01T00:00:00.000Z","description":{"body":"<p>Hi</p>"},"action":{"type":"weblink","payload":{"url":"https://www.leagueoflegends.com/en-us/news/dev/new/"}},"imageMedia":{"url":"https://cmsassets.rgpub.io/a.jpg"}},
          {"title":"Video","action":{"type":"youtube_video","payload":{"url":"https://youtube.com/x"}}},
          {"title":"Elsewhere","action":{"type":"weblink","payload":{"url":"https://example.com/news/x"}}}
        ]}"#,
    );
    let list = riot_news(&html).unwrap();
    assert_eq!(list.len(), 2);
    assert_eq!(list[0].title, "New");
    assert_eq!(list[0].description, "Hi");
    assert_eq!(
        list[1].url,
        "https://www.leagueoflegends.com/en-us/news/game-updates/old/"
    );
    assert!(riot_news("<html></html>").is_err());
}

#[test]
fn riot_article_reads_masthead_and_body() {
    let html = page(
        r#"{"type":"articleMasthead","title":"Patch Notes","publishDate":"2026-02-01T10:00:00.000Z",
            "authors":[{"name":"Writer A"},{"name":"Writer B"}],"banner":{"url":"https://cmsassets.rgpub.io/b.jpg"}},
          {"type":"articleRichText","richText":{"body":"<h2></h2><h2>Champions</h2><p>Text</p>"}}"#,
    );
    let article = riot_article(&html, "https://www.leagueoflegends.com/en-us/news/x/").unwrap();
    assert_eq!(article.summary.title, "Patch Notes");
    assert_eq!(article.author.as_deref(), Some("Writer A, Writer B"));
    assert_eq!(article.blocks.len(), 2);
    assert!(matches!(&article.blocks[0], Block::Heading { text, .. } if text == "Champions"));
    assert_eq!(
        article.summary.published,
        iso_to_unix("2026-02-01T10:00:00Z").unwrap()
    );
}

#[test]
fn iso_times() {
    assert_eq!(iso_to_unix("1970-01-01T00:00:00.000Z"), Some(0));
    assert_eq!(iso_to_unix("2000-03-01"), Some(951_868_800));
    assert_eq!(iso_to_unix("garbage"), None);
}

#[test]
fn card_names_keep_enabled_augments_and_all_items() {
    let augments = r#"{"1":{"id":1,"displayName":"Lichtblitz"},
        "2":{"id":2,"displayName":"Alt","enabled":false},"3":{"id":3}}"#;
    assert_eq!(
        augment_names(augments).unwrap(),
        [(1, "Lichtblitz".to_owned())]
    );
    let items = r#"{"type":"item","data":{"3006":{"name":"Schnelle Schuhe","gold":{}}}}"#;
    assert_eq!(
        item_names(items).unwrap(),
        [(3006, "Schnelle Schuhe".to_owned())]
    );
    assert!(item_names("[]").is_err());
}
