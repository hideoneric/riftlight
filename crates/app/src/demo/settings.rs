//! Demo fixtures for the settings dialog: League accounts "seen" on this
//! computer. Names and PUUIDs are invented; profile icon ids are public
//! Data Dragon ids.

use rl_engine::settings::SeenAccount;

/// Champions listed under "Previous searches" when the demo starts on the
/// search dialog (`RIFTLIGHT_PAGE=search_dialog`).
pub const RECENT_SEARCHES: [i64; 5] = [25, 119, 20, 77, 157];

/// The logged-in demo player first, then five other invented accounts.
pub fn seen_accounts() -> Vec<SeenAccount> {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let accounts: [(&str, &str, &str, i64, u64, u64); 6] = [
        (super::ME_PUUID, super::ME_NAME, super::ME_TAG, 4568, 287, 0),
        ("demo-seen-1", "Quiet Lantern", "EUW", 25, 132, 2),
        ("demo-seen-2", "Paper Comet", "1234", 5367, 58, 9),
        ("demo-seen-3", "Velvet Anchor", "VA7", 588, 211, 23),
        ("demo-seen-4", "Mossy Kettle", "EUW", 6, 34, 41),
        ("demo-seen-5", "Tin Heron", "TH01", 4644, 99, 70),
    ];
    accounts
        .into_iter()
        .map(|(puuid, name, tag, icon, level, days_ago)| SeenAccount {
            puuid: puuid.to_owned(),
            game_name: name.to_owned(),
            tag_line: tag.to_owned(),
            profile_icon_id: icon,
            summoner_level: level,
            last_seen: now.saturating_sub(days_ago * 86_400 + 3_600),
        })
        .collect()
}
