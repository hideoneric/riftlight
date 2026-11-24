//! Live checks of the content sources. They hit the network, so they are
//! ignored; run by hand with
//! `cargo test -p rl-engine --test content_live -- --ignored --nocapture`.

use rl_engine::content::{AugmentMode, ContentClient, ContentRequest, ContentResponse};

fn client() -> ContentClient {
    let dir = std::env::temp_dir().join(format!("rl-content-live-{}", std::process::id()));
    ContentClient::new(dir, rl_engine::blitz::DEFAULT_BASE_URL).expect("client")
}

#[tokio::test]
#[ignore = "hits CommunityDragon, Blitz.gg and leagueoflegends.com"]
async fn every_source_loads() {
    let client = client();
    let requests = [
        ContentRequest::ClassicChampions,
        ContentRequest::ClassicMasteries,
        ContentRequest::ClassicRunes,
        ContentRequest::Augments(AugmentMode::AramMayhem),
        ContentRequest::Augments(AugmentMode::Arena),
        ContentRequest::MayhemUpdate,
        ContentRequest::Articles,
    ];
    let mut first_article = None;
    for request in requests {
        match client.load(request.clone(), "en_US").await {
            ContentResponse::ClassicChampions(r) => println!("champions: {}", r.unwrap().len()),
            ContentResponse::ClassicMasteries(r) => {
                let trees = r.unwrap();
                println!(
                    "masteries: {:?}",
                    trees
                        .iter()
                        .map(|t| (&t.name, t.rows.len()))
                        .collect::<Vec<_>>()
                );
            }
            ContentResponse::ClassicRunes(r) => println!("runes: {}", r.unwrap().len()),
            ContentResponse::Augments(mode, r) => {
                let list = r.unwrap();
                let tiered = list.augments.iter().filter(|a| a.tier.is_some()).count();
                println!(
                    "{mode:?} augments: {} ({tiered} with tiers), patch {}",
                    list.augments.len(),
                    list.patch
                );
            }
            ContentResponse::MayhemUpdate(r) => {
                let u = r.unwrap();
                println!(
                    "update {} vs {}: new {:?}, removed {:?}, headliners {}, superstar {}, bands {:?}",
                    u.patch,
                    u.previous_patch,
                    u.new_augments.iter().map(|a| &a.name).collect::<Vec<_>>(),
                    u.removed_augments
                        .iter()
                        .map(|a| &a.name)
                        .collect::<Vec<_>>(),
                    u.headliners.len(),
                    u.superstar.len(),
                    u.bands
                        .iter()
                        .map(|b| (&b.name, b.tiers_to_complete(), b.fame_total()))
                        .collect::<Vec<_>>()
                );
            }
            ContentResponse::Articles(r) => {
                let list = r.unwrap();
                println!("articles: {}", list.len());
                first_article = list.first().map(|a| a.url.clone());
            }
            other => panic!("unexpected {other:?}"),
        }
    }
    let url = first_article.expect("an article");
    match client.load(ContentRequest::Article { url }, "en_US").await {
        ContentResponse::Article { result, .. } => {
            let a = result.unwrap();
            println!(
                "article: {} by {:?}, {} blocks",
                a.summary.title,
                a.author,
                a.blocks.len()
            );
        }
        other => panic!("unexpected {other:?}"),
    }
}
