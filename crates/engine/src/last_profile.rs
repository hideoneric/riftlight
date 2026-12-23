//! The logged-in player's last profile, saved so the app can show it while
//! the League client is closed.
//!
//! The engine saves the profile to `last_profile.json` in the data
//! directory whenever it sends one with games, and sends the saved one at
//! startup. The file is only a copy of what the client reported: a missing
//! or unreadable one means the app waits for the client. Forgetting the
//! account in the settings deletes it.

use std::path::Path;

use crate::error::{Error, Result};
use crate::profile::ProfileView;
use crate::settings::{SeenAccount, write_private_atomic};

/// Reads the profile of `account`, the account that logged in last. `None`
/// when the file is missing or unreadable, or holds another account.
pub fn load(path: &Path, account: Option<&SeenAccount>) -> Option<ProfileView> {
    let account = account?;
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(e) => {
            if e.kind() != std::io::ErrorKind::NotFound {
                tracing::warn!(error = %e, "could not read the last profile");
            }
            return None;
        }
    };
    match serde_json::from_slice::<ProfileView>(&bytes) {
        Ok(profile) => (profile.puuid == account.puuid).then_some(profile),
        Err(e) => {
            tracing::warn!(error = %e, "could not read the last profile");
            None
        }
    }
}

/// Writes `profile` to `path` atomically, or deletes the file for `None`.
pub fn save(profile: Option<&ProfileView>, path: &Path) -> Result<()> {
    let Some(profile) = profile else {
        return match std::fs::remove_file(path) {
            Err(source) if source.kind() != std::io::ErrorKind::NotFound => Err(Error::Io {
                path: path.to_owned(),
                source,
            }),
            _ => Ok(()),
        };
    };
    let bytes = serde_json::to_vec(profile).map_err(|e| Error::Io {
        path: path.to_owned(),
        source: e.into(),
    })?;
    write_private_atomic(path, &bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profile::{LookupErrors, MatchView, PlayerStats, ProfileSource, QueueRank};

    fn account(puuid: &str) -> SeenAccount {
        SeenAccount {
            puuid: puuid.to_owned(),
            ..SeenAccount::default()
        }
    }

    #[test]
    fn loads_the_saved_profile_of_the_last_account_only() {
        let dir = std::env::temp_dir().join(format!("rl-last-profile-{}", std::process::id()));
        let path = dir.join("last_profile.json");
        assert!(load(&path, Some(&account("me"))).is_none(), "no file yet");

        let profile = ProfileView {
            puuid: "me".to_owned(),
            game_name: "Paper Comet".to_owned(),
            tag_line: "TEST".to_owned(),
            profile_icon_id: 12,
            level: 42,
            platform: "EUW1".to_owned(),
            ranks: vec![QueueRank {
                queue: "RANKED_SOLO_5x5".to_owned(),
                tier: "GOLD".to_owned(),
                ..QueueRank::default()
            }],
            matches: vec![MatchView {
                platform: "EUW1".to_owned(),
                game_id: 7,
                queue_id: 420,
                game_mode: "CLASSIC".to_owned(),
                started_ms: 1,
                duration_secs: 1800,
                players: vec![PlayerStats {
                    puuid: "me".to_owned(),
                    role: Some(rl_stats::Role::Middle),
                    items: [1, 2, 3, 4, 5, 6, 7],
                    ..PlayerStats::default()
                }],
                teams: Vec::new(),
                lp_change: Some(-18),
            }],
            lp_history: Vec::new(),
            arena_god: None,
            lookup_errors: LookupErrors::default(),
            source: ProfileSource::Client,
        };
        save(Some(&profile), &path).unwrap();
        let loaded = load(&path, Some(&account("me"))).unwrap();
        assert_eq!(loaded.riot_id(), "Paper Comet#TEST");
        assert_eq!(loaded.ranks, profile.ranks);
        assert_eq!(loaded.matches, profile.matches);

        // Another account logged in since, or the account was removed.
        assert!(load(&path, Some(&account("other"))).is_none());
        assert!(load(&path, None).is_none());

        std::fs::write(&path, "{").unwrap();
        assert!(load(&path, Some(&account("me"))).is_none(), "broken file");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
