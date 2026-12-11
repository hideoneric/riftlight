//! Keeps the Riot API key in the system keychain instead of the settings
//! file.
//!
//! It uses gpui's credentials API: the Credential Manager on Windows (a
//! generic credential named `riftlight://riot-api-key`) and the Keychain on
//! macOS. On Linux, where Riftlight is only developed, gpui stores it in the
//! Secret Service under the label "zed-github-account".
//!
//! The engine never touches the keychain. The app reads the key at startup
//! and hands it to the engine with the other settings, and
//! `Settings::save` leaves it out of the file while
//! `Settings::api_key_in_keychain` is set. When the keychain cannot be
//! used, the key stays in the settings file (mode `0600`) as before.
//!
//! Demo mode never touches the keychain.

use gpui::{App, Entity, Result, Task};
use rl_engine::NotificationLevel;
use rl_engine::settings::ApiKey;

use crate::state::AppState;

/// Identifies the item in the keychain.
const URL: &str = "riftlight://riot-api-key";
/// Account name stored with the key.
const USER: &str = "riot-api-key";

/// Startup: reads the key from the keychain, or moves a key found in the
/// settings file into it.
pub fn load_at_startup(state: &Entity<AppState>, cx: &mut App) {
    if crate::demo::enabled() {
        return;
    }
    let settings = &state.read(cx).settings;
    if settings.api_key_in_keychain {
        let task = read(cx);
        let state = state.downgrade();
        cx.spawn(async move |cx| {
            let result = task.await;
            let _ = state.update(cx, |state, cx| match result {
                // The user saved or removed a key while the keychain was
                // being read: theirs wins.
                _ if !state.settings.api_key_in_keychain
                    || state.settings.riot_api_key.is_some() => {}
                Ok(Some(key)) => state.update_settings(|s| s.riot_api_key = Some(ApiKey(key)), cx),
                Ok(None) => {
                    state.notify_user(
                        NotificationLevel::Warning,
                        "The Riot API key is no longer in the system keychain. Enter it again \
                         in Settings.",
                        cx,
                    );
                    state.update_settings(|s| s.api_key_in_keychain = false, cx);
                }
                Err(e) => state.notify_user(
                    NotificationLevel::Warning,
                    format!("Could not read the Riot API key from the system keychain: {e}"),
                    cx,
                ),
            });
        })
        .detach();
    } else if let Some(key) = &settings.riot_api_key {
        let task = store(key.as_str(), cx);
        let state = state.downgrade();
        cx.spawn(async move |cx| match task.await {
            Ok(()) => {
                tracing::info!("moved the Riot API key from the settings file to the keychain");
                let _ = state.update(cx, |state, cx| {
                    state.update_settings(|s| s.api_key_in_keychain = true, cx)
                });
            }
            Err(e) => {
                tracing::warn!(error = %e, "keychain unavailable; the API key stays in the settings file");
            }
        })
        .detach();
    }
}

/// Saves a key entered in Settings, or removes it when `key` is `None`.
/// The settings change once the keychain has answered, so the file never
/// holds a key that could have gone to the keychain.
pub fn save_key(state: &Entity<AppState>, key: Option<ApiKey>, cx: &mut App) {
    if crate::demo::enabled() {
        state.update(cx, |state, cx| {
            state.update_settings(|s| s.riot_api_key = key, cx)
        });
        return;
    }
    let task = match &key {
        Some(key) => store(key.as_str(), cx),
        None => delete(cx),
    };
    let state = state.downgrade();
    cx.spawn(async move |cx| {
        let result = task.await;
        let _ = state.update(cx, |state, cx| {
            let in_keychain = key.is_some() && result.is_ok();
            match (&key, result) {
                (Some(_), Err(e)) => state.notify_user(
                    NotificationLevel::Warning,
                    format!(
                        "Could not save the key in the system keychain, so it is saved in the \
                         settings file: {e}"
                    ),
                    cx,
                ),
                (None, Err(e)) => {
                    tracing::warn!(error = %e, "could not remove the API key from the keychain");
                }
                _ => {}
            }
            state.update_settings(
                |s| {
                    s.riot_api_key = key;
                    s.api_key_in_keychain = in_keychain;
                },
                cx,
            );
        });
    })
    .detach();
}

fn read(cx: &App) -> Task<Result<Option<String>>> {
    let task = cx.read_credentials(URL);
    cx.background_executor().spawn(async move {
        Ok(task
            .await?
            .map(|(_, secret)| String::from_utf8_lossy(&secret).into_owned()))
    })
}

fn store(key: &str, cx: &App) -> Task<Result<()>> {
    cx.write_credentials(URL, USER, key.as_bytes())
}

fn delete(cx: &App) -> Task<Result<()>> {
    cx.delete_credentials(URL)
}
