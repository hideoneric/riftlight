//! Download, cache and fallback tests against a local HTTP server.

mod common;

use std::collections::HashMap;
use std::time::Duration;

use common::{DEAD_URL, TempDir, TestServer, fixture};
use rl_ddragon::{DataDragon, Error, ImageCache, ImageKind};

const VERSION: &str = "16.23.1";

fn data_routes(version: &str) -> HashMap<String, Vec<u8>> {
    let mut routes = HashMap::new();
    routes.insert("/api/versions.json".to_owned(), fixture("versions.json"));
    for file in [
        "champion.json",
        "item.json",
        "runesReforged.json",
        "summoner.json",
    ] {
        routes.insert(format!("/cdn/{version}/data/en_US/{file}"), fixture(file));
    }
    routes.insert(
        format!("/cdn/{version}/data/en_US/champion/Ahri.json"),
        fixture("Ahri.json"),
    );
    routes
}

fn dragon(cache: &TempDir, base_url: &str) -> DataDragon {
    DataDragon::new(cache.path().to_path_buf(), "en_US".to_owned())
        .expect("client")
        .with_base_url(base_url)
}

#[tokio::test]
async fn versions_skip_lolpatch_entries_and_fall_back_to_cache() {
    let cache = TempDir::new();
    let server = TestServer::start(data_routes(VERSION), Duration::ZERO).await;

    let online = dragon(&cache, &server.base_url);
    let versions = online.versions().await.expect("versions");
    assert_eq!(versions, ["16.23.1", "16.22.1", "16.21.1", "16.20.1"]);
    assert_eq!(online.latest_version().await.expect("latest"), "16.23.1");

    let offline = dragon(&cache, DEAD_URL);
    assert_eq!(offline.versions().await.expect("cached versions"), versions);
}

#[tokio::test]
async fn versions_without_network_or_cache_fail() {
    let cache = TempDir::new();
    let offline = dragon(&cache, DEAD_URL);
    assert!(matches!(offline.versions().await, Err(Error::Http { .. })));
}

#[tokio::test]
async fn load_downloads_once_then_reads_the_cache() {
    let cache = TempDir::new();
    let server = TestServer::start(data_routes(VERSION), Duration::ZERO).await;
    let dd = dragon(&cache, &server.base_url);

    let data = dd.load(VERSION).await.expect("load");
    assert_eq!(data.version, VERSION);
    assert_eq!(data.champion(103).map(|c| c.name.as_str()), Some("Ahri"));
    assert_eq!(server.total_hits(), 4);
    for file in [
        "champion.json",
        "item.json",
        "runesReforged.json",
        "summoner.json",
    ] {
        assert!(
            cache
                .path()
                .join(VERSION)
                .join("en_US")
                .join(file)
                .is_file()
        );
    }

    let again = dd.load(VERSION).await.expect("load from cache");
    assert_eq!(again.items.len(), data.items.len());
    assert_eq!(
        server.total_hits(),
        4,
        "second load must not hit the network"
    );
}

#[tokio::test]
async fn load_falls_back_to_newest_cached_version_when_offline() {
    let cache = TempDir::new();
    // Seed the cache with two versions through a server.
    for version in ["16.22.1", VERSION] {
        let server = TestServer::start(data_routes(version), Duration::ZERO).await;
        dragon(&cache, &server.base_url)
            .load(version)
            .await
            .expect("seed");
    }
    // A partially cached newer version must be skipped.
    let partial = cache.path().join("16.24.1/en_US");
    std::fs::create_dir_all(&partial).expect("mkdir");
    std::fs::write(partial.join("champion.json"), fixture("champion.json")).expect("write");

    let offline = dragon(&cache, DEAD_URL);
    let data = offline.load("16.24.1").await.expect("fallback");
    assert_eq!(data.version, VERSION);
    assert!(data.champion_by_id("Ahri").is_some());
}

#[tokio::test]
async fn load_without_network_or_cache_returns_the_error() {
    let cache = TempDir::new();
    let offline = dragon(&cache, DEAD_URL);
    assert!(matches!(
        offline.load(VERSION).await,
        Err(Error::Http { .. })
    ));
}

#[tokio::test]
async fn server_errors_and_bad_json_are_not_cached() {
    let cache = TempDir::new();
    let mut routes = data_routes(VERSION);
    routes.insert(
        format!("/cdn/{VERSION}/data/en_US/item.json"),
        b"<html>oops</html>".to_vec(),
    );
    routes.remove(&format!("/cdn/{VERSION}/data/en_US/summoner.json"));
    let server = TestServer::start(routes, Duration::ZERO).await;
    let dd = dragon(&cache, &server.base_url);

    let err = dd.load(VERSION).await.unwrap_err();
    assert!(matches!(err, Error::Parse { .. }), "{err}");
    assert!(!cache.path().join(VERSION).join("en_US/item.json").exists());
}

#[tokio::test]
async fn champion_detail_parses_and_caches() {
    let cache = TempDir::new();
    let server = TestServer::start(data_routes(VERSION), Duration::ZERO).await;
    let dd = dragon(&cache, &server.base_url);

    let ahri = dd.champion_detail(VERSION, "Ahri").await.expect("detail");
    assert_eq!(ahri.key, 103);
    assert_eq!(ahri.spells.len(), 4);
    assert_eq!(ahri.spells[0].id, "AhriQ");
    assert_eq!(ahri.spells[0].name, "Orb of Deception");
    assert_eq!(ahri.spells[0].cooldown, [7.0; 5]);
    assert_eq!(ahri.spells[0].maxrank, 5);
    assert_eq!(ahri.spells[0].image.full, "AhriQ.png");
    assert_eq!(ahri.passive.name, "Essence Theft");
    assert_eq!(ahri.passive.image.full, "Ahri_SoulEater2.png");
    assert_eq!(ahri.allytips.len(), 3);
    assert_eq!(ahri.enemytips.len(), 2);
    assert!(!ahri.lore.is_empty());
    assert_eq!(ahri.skins[1].name, "Dynasty Ahri");

    let offline = dragon(&cache, DEAD_URL);
    assert!(offline.champion_detail(VERSION, "Ahri").await.is_ok());
    assert!(matches!(
        offline.champion_detail(VERSION, "../Ahri").await,
        Err(Error::InvalidName(_))
    ));
}

fn image_routes() -> HashMap<String, Vec<u8>> {
    HashMap::from([
        (
            format!("/cdn/{VERSION}/img/champion/Ahri.png"),
            b"ahri-png".to_vec(),
        ),
        (
            format!("/cdn/{VERSION}/img/item/1001.png"),
            b"boots".to_vec(),
        ),
        (
            format!("/cdn/{VERSION}/img/profileicon/4567.png"),
            b"icon".to_vec(),
        ),
        (
            "/cdn/img/champion/loading/Ahri_0.jpg".to_owned(),
            b"ahri-loading".to_vec(),
        ),
        (
            "/cdn/img/champion/splash/Ahri_0.jpg".to_owned(),
            b"ahri-splash".to_vec(),
        ),
        (
            "/cdn/img/perk-images/Styles/7200_Domination.png".to_owned(),
            b"domination".to_vec(),
        ),
        (
            "/latest/game/assets/ux/cherry/augments/icons/test_large.png".to_owned(),
            b"augment".to_vec(),
        ),
        (
            "/latest/plugins/rcp-fe-lol-champ-select/global/default/svg/position-top.svg"
                .to_owned(),
            b"<svg/>".to_vec(),
        ),
    ])
}

#[tokio::test]
async fn image_cache_downloads_once_and_writes_atomically() {
    let dir = TempDir::new();
    let server = TestServer::start(image_routes(), Duration::from_millis(50)).await;
    let cache = ImageCache::new(dir.path().to_path_buf(), VERSION.to_owned())
        .expect("cache")
        .with_base_url(&server.base_url);

    let tasks: Vec<_> = (0..8)
        .map(|_| {
            let cache = cache.clone();
            tokio::spawn(async move { cache.ensure(ImageKind::ChampionSquare, "Ahri.png").await })
        })
        .collect();
    for task in tasks {
        let path = task.await.expect("join").expect("ensure");
        assert_eq!(path, dir.path().join(VERSION).join("champion/Ahri.png"));
    }
    assert_eq!(
        server.hits(&format!("/cdn/{VERSION}/img/champion/Ahri.png")),
        1
    );

    let path = cache
        .ensure(ImageKind::ChampionSquare, "Ahri.png")
        .await
        .expect("cached");
    assert_eq!(std::fs::read(&path).expect("read"), b"ahri-png");
    assert_eq!(server.total_hits(), 1);

    // No temp files are left next to the image.
    let leftovers: Vec<_> = std::fs::read_dir(path.parent().expect("parent"))
        .expect("read_dir")
        .filter_map(|e| e.ok())
        .filter(|e| e.file_name().to_string_lossy().ends_with(".tmp"))
        .collect();
    assert!(leftovers.is_empty());
}

#[tokio::test]
async fn image_cache_builds_urls_for_each_kind() {
    let dir = TempDir::new();
    let server = TestServer::start(image_routes(), Duration::ZERO).await;
    let dd = dragon(&dir, &server.base_url);
    let cache = dd.image_cache(dir.path().join("images"), VERSION);

    let item = cache
        .ensure(ImageKind::Item, "1001.png")
        .await
        .expect("item");
    assert_eq!(std::fs::read(item).expect("read"), b"boots");
    let icon = cache
        .ensure(ImageKind::ProfileIcon, "4567.png")
        .await
        .expect("icon");
    assert!(icon.ends_with("16.23.1/profileicon/4567.png"));
    let rune = cache
        .ensure(ImageKind::Rune, "perk-images/Styles/7200_Domination.png")
        .await
        .expect("rune");
    assert_eq!(
        rune,
        dir.path()
            .join("images/rune/perk-images/Styles/7200_Domination.png")
    );
    let augment = cache
        .ensure(
            ImageKind::CommunityDragon,
            "assets/ux/cherry/augments/icons/test_large.png",
        )
        .await
        .expect("augment");
    assert_eq!(
        augment,
        dir.path()
            .join("images/cdragon/assets/ux/cherry/augments/icons/test_large.png")
    );
    // A Mayhem icon missing from the Mayhem folder comes from the Arena one.
    let shared = cache
        .ensure(
            ImageKind::CommunityDragon,
            "assets/ux/kiwi/augments/icons/test_large.png",
        )
        .await
        .expect("shared augment");
    assert_eq!(std::fs::read(shared).expect("read"), b"augment");
    let position = cache
        .ensure(
            ImageKind::ClientAsset,
            "rcp-fe-lol-champ-select/global/default/svg/position-top.svg",
        )
        .await
        .expect("position icon");
    assert_eq!(
        position,
        dir.path().join(
            "images/cdragon-plugins/rcp-fe-lol-champ-select/global/default/svg/position-top.svg"
        )
    );
    assert_eq!(std::fs::read(position).expect("read"), b"<svg/>");
    let loading = cache
        .ensure(ImageKind::ChampionLoading, "Ahri_0.jpg")
        .await
        .expect("loading art");
    assert_eq!(
        loading,
        dir.path().join("images/champion-loading/Ahri_0.jpg")
    );
    assert_eq!(std::fs::read(loading).expect("read"), b"ahri-loading");
    let splash = cache
        .ensure(ImageKind::ChampionSplash, "Ahri_0.jpg")
        .await
        .expect("splash art");
    assert_eq!(splash, dir.path().join("images/champion-splash/Ahri_0.jpg"));
    assert_eq!(std::fs::read(splash).expect("read"), b"ahri-splash");
    assert_eq!(
        cache.cached(ImageKind::Item, "1001.png").await,
        Some(dir.path().join("images/16.23.1/item/1001.png"))
    );
    assert_eq!(
        cache.cached(ImageKind::Spell, "SummonerFlash.png").await,
        None
    );

    // The listing finds each file under the name it was asked for.
    let mut listed = cache.cached_files();
    listed.sort_by(|a, b| a.1.cmp(&b.1));
    let expect = [
        (ImageKind::Item, "1001.png"),
        (ImageKind::ProfileIcon, "4567.png"),
        (ImageKind::Rune, "perk-images/Styles/7200_Domination.png"),
        (
            ImageKind::CommunityDragon,
            "assets/ux/cherry/augments/icons/test_large.png",
        ),
        (
            ImageKind::ClientAsset,
            "rcp-fe-lol-champ-select/global/default/svg/position-top.svg",
        ),
        (ImageKind::ChampionLoading, "Ahri_0.jpg"),
        (ImageKind::ChampionSplash, "Ahri_0.jpg"),
    ];
    for (kind, name) in expect {
        let found = listed
            .iter()
            .find(|(k, n, _)| *k == kind && n == name)
            .unwrap_or_else(|| panic!("{kind:?} {name} not listed in {listed:?}"));
        assert_eq!(Some(found.2.clone()), cache.cached(kind, name).await);
    }
}

#[tokio::test]
async fn image_cache_errors() {
    let dir = TempDir::new();
    let server = TestServer::start(image_routes(), Duration::ZERO).await;
    let cache = ImageCache::new(dir.path().to_path_buf(), VERSION.to_owned())
        .expect("cache")
        .with_base_url(&server.base_url);

    let missing = cache.ensure(ImageKind::Spell, "Nope.png").await;
    assert!(matches!(missing, Err(Error::Status { status: 404, .. })));
    assert!(!dir.path().join(VERSION).join("spell/Nope.png").exists());

    for bad in ["../escape.png", "a/b.png", ""] {
        assert!(matches!(
            cache.ensure(ImageKind::Item, bad).await,
            Err(Error::InvalidName(_))
        ));
    }
    assert!(matches!(
        cache
            .ensure(ImageKind::Rune, "perk-images/../../x.png")
            .await,
        Err(Error::InvalidName(_))
    ));

    // An image already on disk is returned without any network access.
    let offline = ImageCache::new(dir.path().to_path_buf(), VERSION.to_owned())
        .expect("cache")
        .with_base_url(DEAD_URL);
    let target = dir.path().join(VERSION).join("champion/Ahri.png");
    std::fs::create_dir_all(target.parent().expect("parent")).expect("mkdir");
    std::fs::write(&target, b"cached").expect("write");
    assert_eq!(
        offline
            .ensure(ImageKind::ChampionSquare, "Ahri.png")
            .await
            .expect("cached"),
        target
    );
}
