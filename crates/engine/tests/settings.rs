//! Settings persistence tests.

use std::path::PathBuf;

use rl_engine::Paths;
use rl_engine::blitz::DEFAULT_BASE_URL;
use rl_engine::riot_api::Platform;
use rl_engine::settings::{
    ApiKey, BenchmarkDivision, BlitzBuildTier, BuildSource, DEFAULT_PAGE_PREFIX, DisplayMode,
    FlashKey, MAX_ACCEPT_DELAY_MS, MAX_SEEN_ACCOUNTS, OverlayOptions, OverlaySize, SeenAccount,
    Settings, SkillOrderMode, resolve_api_key,
};

/// A fresh directory under the target dir, removed first if it exists.
/// The process id keeps two test runs at the same time apart.
fn temp_dir(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("rl-engine-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

#[test]
fn missing_file_gives_defaults() {
    let dir = temp_dir("missing");
    let settings = Settings::load(&dir.join("settings.toml")).expect("load");
    assert_eq!(settings, Settings::default());
}

#[test]
fn round_trip() {
    let paths = Paths::under(&temp_dir("roundtrip"));
    let file = paths.settings_file();
    let settings = Settings {
        auto_accept: true,
        accept_delay_ms: 3_500,
        auto_import_items: false,
        flash_key: FlashKey::D,
        rune_page_prefix: "RL".into(),
        replace_selected_page_when_full: true,
        platform: Platform::Euw1,
        riot_api_key: Some(ApiKey("RGAPI-file-key".into())),
        locale: "de_DE".into(),
        crawler_enabled: true,
        ..Settings::default()
    };
    settings.save(&file).expect("save");
    assert_eq!(Settings::load(&file).expect("load"), settings);

    let text = std::fs::read_to_string(&file).expect("read");
    assert!(text.contains("platform = \"EUW1\""), "{text}");
    assert!(text.contains("flash_key = \"D\""), "{text}");

    // No temp file is left behind.
    let leftovers: Vec<_> = std::fs::read_dir(&paths.config_dir)
        .expect("dir")
        .filter_map(|e| e.ok())
        .map(|e| e.file_name())
        .collect();
    assert_eq!(leftovers, vec![std::ffi::OsString::from("settings.toml")]);

    // Saving again replaces the file.
    let changed = Settings {
        auto_accept: false,
        ..settings
    };
    changed.save(&file).expect("save again");
    assert_eq!(Settings::load(&file).expect("load"), changed);
}

#[test]
fn partial_file_uses_defaults_and_ignores_unknown_keys() {
    let dir = temp_dir("partial");
    std::fs::create_dir_all(&dir).expect("dir");
    let file = dir.join("settings.toml");
    std::fs::write(
        &file,
        "auto_accept = true\nsome_future_key = 5\n[overlay]\nenabled = true\n",
    )
    .expect("write");
    let settings = Settings::load(&file).expect("load");
    assert!(settings.auto_accept);
    assert!(settings.overlay.enabled);
    assert!(settings.overlay.objective_timers, "default kept");
    assert_eq!(settings.locale, "en_US");
    assert_eq!(settings.riot_api_key, None);
}

#[test]
fn setup_shows_on_new_installs_only() {
    // No file: a new install sees the setup dialog.
    let dir = temp_dir("setup");
    std::fs::create_dir_all(&dir).expect("dir");
    let file = dir.join("settings.toml");
    let fresh = Settings::load(&file).expect("load");
    assert!(!fresh.onboarding_done);
    assert!(fresh.check_for_updates);

    // A file written before the setup dialog existed has no key.
    std::fs::write(&file, "auto_accept = true\n").expect("write");
    let old = Settings::load(&file).expect("load");
    assert!(old.onboarding_done, "existing users skip the setup");
    assert!(old.check_for_updates);

    // An unfinished setup stays unfinished after a restart.
    fresh.save(&file).expect("save");
    assert!(!Settings::load(&file).expect("load").onboarding_done);
    let done = Settings {
        onboarding_done: true,
        check_for_updates: false,
        ..fresh
    };
    done.save(&file).expect("save");
    assert_eq!(Settings::load(&file).expect("load"), done);
}

#[test]
fn invalid_file_is_an_error() {
    let dir = temp_dir("invalid");
    std::fs::create_dir_all(&dir).expect("dir");
    let file = dir.join("settings.toml");
    std::fs::write(&file, "auto_accept = \"yes please\"\n").expect("write");
    assert!(Settings::load(&file).is_err());
}

#[test]
fn keychain_key_is_not_written() {
    let file = temp_dir("keychain").join("settings.toml");
    let settings = Settings {
        riot_api_key: Some(ApiKey("RGAPI-keychain-key".into())),
        api_key_in_keychain: true,
        ..Settings::default()
    };
    settings.save(&file).expect("save");
    let text = std::fs::read_to_string(&file).expect("read");
    assert!(!text.contains("RGAPI-keychain-key"), "{text}");

    let loaded = Settings::load(&file).expect("load");
    assert!(loaded.api_key_in_keychain);
    assert_eq!(loaded.riot_api_key, None);
}

/// Windows has no file modes; the settings folder under `%APPDATA%` is
/// private to the user by default.
#[cfg(unix)]
#[test]
fn file_is_private() {
    use std::os::unix::fs::PermissionsExt;
    let dir = temp_dir("private");
    let file = dir.join("settings.toml");
    // A world-readable file from elsewhere becomes 0600 after a save.
    std::fs::create_dir_all(&dir).expect("dir");
    std::fs::write(&file, "").expect("write");
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644)).expect("chmod");
    Settings::default().save(&file).expect("save");
    let mode = std::fs::metadata(&file).expect("meta").permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
}

#[test]
fn env_key_overrides_file_key() {
    let file_key = ApiKey("RGAPI-file".into());
    assert_eq!(
        resolve_api_key(Some("RGAPI-env"), Some(&file_key)).as_deref(),
        Some("RGAPI-env")
    );
    assert_eq!(
        resolve_api_key(Some("  "), Some(&file_key)).as_deref(),
        Some("RGAPI-file")
    );
    assert_eq!(
        resolve_api_key(None, Some(&file_key)).as_deref(),
        Some("RGAPI-file")
    );
    assert_eq!(
        resolve_api_key(Some(" RGAPI-env \n"), None).as_deref(),
        Some("RGAPI-env")
    );
    assert_eq!(resolve_api_key(None, Some(&ApiKey(" ".into()))), None);
    assert_eq!(resolve_api_key(None, None), None);
}

#[test]
fn env_key_is_never_saved() {
    // The environment key is only read through `api_key()` and never stored
    // in `Settings`, so a save writes exactly the file key.
    let file = temp_dir("envsave").join("settings.toml");
    let settings = Settings::default();
    settings.save(&file).expect("save");
    let text = std::fs::read_to_string(&file).expect("read");
    assert!(!text.contains("RGAPI"), "{text}");
    assert!(!text.contains("riot_api_key"), "{text}");
}

#[test]
fn api_key_debug_is_redacted() {
    let settings = Settings {
        riot_api_key: Some(ApiKey("RGAPI-secret".into())),
        ..Settings::default()
    };
    assert!(!format!("{settings:?}").contains("RGAPI-secret"));
}

#[test]
fn helpers_clamp_values() {
    let settings = Settings {
        rune_page_prefix: "   ".into(),
        accept_delay_ms: 60_000,
        ..Settings::default()
    };
    assert_eq!(settings.page_prefix(), DEFAULT_PAGE_PREFIX);
    assert_eq!(
        settings.accept_delay().as_millis(),
        MAX_ACCEPT_DELAY_MS as u128
    );
}

#[test]
fn build_source_defaults() {
    let settings = Settings::default();
    assert_eq!(settings.build_source, BuildSource::Blitz);
    assert_eq!(settings.blitz_base_url, DEFAULT_BASE_URL);
    assert_eq!(settings.blitz_build_tier, BlitzBuildTier::Standard);
    assert_eq!(settings.blitz_url(), DEFAULT_BASE_URL);
}

#[test]
fn old_file_without_build_source_keys_loads() {
    let dir = temp_dir("old-file");
    std::fs::create_dir_all(&dir).expect("dir");
    let file = dir.join("settings.toml");
    // A settings file as written before the build source settings existed.
    std::fs::write(
        &file,
        "auto_accept = true\naccept_delay_ms = 2000\nauto_import_runes = true\n\
         auto_import_items = true\nauto_import_spells = true\nflash_key = \"D\"\n\
         rune_page_prefix = \"Riftlight\"\nreplace_selected_page_when_full = false\n\
         platform = \"EUW1\"\nlocale = \"en_US\"\ncrawler_enabled = false\n\n\
         [overlay]\nenabled = false\nobjective_timers = true\ncamp_timers = true\n",
    )
    .expect("write");
    let settings = Settings::load(&file).expect("load");
    assert!(settings.auto_accept);
    assert_eq!(settings.flash_key, FlashKey::D);
    assert_eq!(settings.build_source, BuildSource::Blitz);
    assert_eq!(settings.blitz_base_url, DEFAULT_BASE_URL);
    assert_eq!(settings.blitz_build_tier, BlitzBuildTier::Standard);
    assert_eq!(settings.overlays, OverlayOptions::default());
    assert!(settings.seen_accounts.is_empty());
}

#[test]
fn build_source_settings_round_trip() {
    let file = temp_dir("build-source").join("settings.toml");
    let settings = Settings {
        build_source: BuildSource::LocalStats,
        blitz_base_url: "http://127.0.0.1:9000/api".into(),
        blitz_build_tier: BlitzBuildTier::Pro,
        ..Settings::default()
    };
    settings.save(&file).expect("save");
    assert_eq!(Settings::load(&file).expect("load"), settings);
    let text = std::fs::read_to_string(&file).expect("read");
    assert!(text.contains("build_source = \"LocalStats\""), "{text}");
    assert!(text.contains("blitz_build_tier = \"Pro\""), "{text}");
    assert_eq!(settings.blitz_url(), "http://127.0.0.1:9000/api");
}

#[test]
fn blank_blitz_url_means_default() {
    let settings = Settings {
        blitz_base_url: "  ".into(),
        ..Settings::default()
    };
    assert_eq!(settings.blitz_url(), DEFAULT_BASE_URL);
}

#[test]
fn overlay_options_and_accounts_round_trip() {
    let file = temp_dir("overlay-options").join("settings.toml");
    let mut settings = Settings::default();
    settings.overlays.objective_notifications.size = OverlaySize::Large;
    settings.overlays.objective_notifications.reminders_secs = vec![30, 90];
    settings.overlays.objective_notifications.show_secs = 8;
    settings.overlays.benchmarking.division = BenchmarkDivision::Diamond;
    settings.overlays.benchmarking.gold_per_minute = true;
    settings.overlays.jungle_pathing_mode = DisplayMode::Compact;
    settings.overlays.skill_order_mode = SkillOrderMode::OnLevelUp;
    settings.overlays.trinket_reminder = false;
    settings.remember_account(account("puuid-1", "Invented", 7));
    settings.save(&file).expect("save");
    assert_eq!(Settings::load(&file).expect("load"), settings);
}

#[test]
fn partial_overlay_table_keeps_other_defaults() {
    let dir = temp_dir("overlay-partial");
    std::fs::create_dir_all(&dir).expect("dir");
    let file = dir.join("settings.toml");
    std::fs::write(
        &file,
        "[overlays]\ntrinket_reminder = false\n\n[overlays.benchmarking]\nkda = false\n\n\
         [overlays.objective_notifications]\nduration_secs = 10\n",
    )
    .expect("write");
    let settings = Settings::load(&file).expect("load");
    assert!(!settings.overlays.trinket_reminder);
    assert!(!settings.overlays.benchmarking.kda);
    assert!(settings.overlays.benchmarking.cs_per_minute);
    assert_eq!(
        settings.overlays.objective_notifications.reminders_secs,
        [60]
    );
    // The old duration never had an effect, so it does not count now.
    assert_eq!(settings.overlays.objective_notifications.show_secs, 5);
}

fn account(puuid: &str, name: &str, last_seen: u64) -> SeenAccount {
    SeenAccount {
        puuid: puuid.into(),
        game_name: name.into(),
        tag_line: "TAG".into(),
        profile_icon_id: 29,
        summoner_level: 100,
        last_seen,
    }
}

#[test]
fn remember_account_moves_latest_first_and_caps_the_list() {
    let mut settings = Settings::default();
    assert!(settings.remember_account(account("a", "First", 1)));
    assert!(settings.remember_account(account("b", "Second", 2)));
    // Same account again with only a newer time: nothing to save.
    assert!(!settings.remember_account(account("b", "Second", 3)));
    // Logging in on the first account moves it to the front.
    assert!(settings.remember_account(account("a", "First", 4)));
    let ids: Vec<_> = settings.seen_accounts.iter().map(|a| a.riot_id()).collect();
    assert_eq!(ids, ["First#TAG", "Second#TAG"]);
    assert!(!settings.remember_account(account("", "Nobody", 5)));
    for i in 0..20 {
        settings.remember_account(account(&format!("p{i}"), "Many", 10 + i));
    }
    assert_eq!(settings.seen_accounts.len(), MAX_SEEN_ACCOUNTS);
}

#[test]
fn champ_select_settings_round_trip_and_old_files() {
    let file = temp_dir("champ-select").join("settings.toml");
    let mut settings = Settings::default();
    settings.champ_select.focus_window = true;
    settings.champ_select.favorite_bans = vec![238, 157];
    settings.champ_select.favorite_picks = vec![103];
    settings.save(&file).expect("save");
    assert_eq!(Settings::load(&file).expect("load"), settings);

    // A file from before the section existed loads with the defaults.
    std::fs::write(&file, "auto_accept = true\n").expect("write");
    let old = Settings::load(&file).expect("load old");
    assert!(!old.champ_select.focus_window);
    assert!(old.champ_select.favorite_bans.is_empty());
}

#[test]
fn overlay_settings_round_trip_and_old_files() {
    let dir = temp_dir("overlay-settings");
    std::fs::create_dir_all(&dir).expect("dir");
    let file = dir.join("settings.toml");
    // An overlay table from before the in-game overlays existed.
    std::fs::write(&file, "[overlay]\nenabled = true\ncamp_timers = false\n").expect("write");
    let settings = Settings::load(&file).expect("load");
    assert!(settings.overlay.enabled);
    assert!(!settings.overlay.camp_timers);
    assert!(settings.overlay.ultimate_timers, "new fields get defaults");
    assert!(settings.overlay.hide_controls);
    assert_eq!(settings.overlay.hover_opacity(), 1.0);
    assert_eq!(settings.overlay.ui_scale(), 1.0);
    assert_eq!(settings.changelog_seen, "", "the notes count as unread");

    let mut changed = settings.clone();
    changed.overlay.arena_items = false;
    changed.overlay.ui_scale_pct = 900;
    changed.overlay.bg_transparency_pct = 40;
    changed.overlay.hover_transparency_pct = 20;
    changed.overlay.hide_controls = false;
    changed.changelog_seen = "0.1.0".to_owned();
    changed.save(&file).expect("save");
    let loaded = Settings::load(&file).expect("reload");
    assert_eq!(loaded, changed);
    assert_eq!(loaded.overlay.ui_scale(), 2.0, "scale is clamped");
    assert!((loaded.overlay.bg_opacity() - 0.6).abs() < 1e-6);
    assert!((loaded.overlay.hover_opacity() - 0.8).abs() < 1e-6);
}

#[test]
fn build_tier_rank_filters_map_back_to_the_pool() {
    use rl_engine::blitz::BuildTier;
    for tier in [BlitzBuildTier::Standard, BlitzBuildTier::Pro] {
        assert_eq!(BuildTier::for_rank(tier.rank_filter()), tier.build_tier());
    }
}
