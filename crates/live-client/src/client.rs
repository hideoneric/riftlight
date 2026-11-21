//! HTTP client for the Live Client Data API.

use std::time::Duration;

use reqwest::{StatusCode, Url};

use crate::models::AllGameData;

/// Address of the Live Client Data API served by the running game.
pub const DEFAULT_BASE_URL: &str = "https://127.0.0.1:2999";

/// The only host this client talks to.
const ALLOWED_HOST: &str = "127.0.0.1";

/// Errors from [`LiveClient`].
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// The base URL could not be parsed.
    #[error("invalid base URL {url:?}: {reason}")]
    InvalidUrl { url: String, reason: String },
    /// The base URL points somewhere other than 127.0.0.1.
    #[error("live client host must be {ALLOWED_HOST}, got {0:?}")]
    HostNotAllowed(String),
    /// Transport failure other than a refused connection.
    #[error("live client request failed: {0}")]
    Http(#[from] reqwest::Error),
    /// The game answered with an unexpected HTTP status.
    #[error("live client returned HTTP {0}")]
    Status(u16),
    /// The response body was not the expected JSON.
    #[error("live client returned invalid JSON: {0}")]
    Json(#[from] serde_json::Error),
}

/// Result alias for this crate.
pub type Result<T, E = Error> = std::result::Result<T, E>;

/// Client for `https://127.0.0.1:2999/liveclientdata/*`.
///
/// The game serves a certificate signed by Riot's own root, so certificate
/// verification is disabled for this client only. To keep that safe the
/// client refuses any host other than `127.0.0.1`, ignores proxies and does
/// not follow redirects.
#[derive(Debug, Clone)]
pub struct LiveClient {
    http: reqwest::Client,
    base: Url,
}

impl LiveClient {
    /// Client for the default address, `https://127.0.0.1:2999`.
    pub fn new() -> Result<LiveClient> {
        LiveClient::with_base_url(DEFAULT_BASE_URL)
    }

    /// Client for another port or scheme on 127.0.0.1 (tests use plain
    /// `http://127.0.0.1:<port>`). Any other host is rejected.
    pub fn with_base_url(base: &str) -> Result<LiveClient> {
        let url = Url::parse(base).map_err(|e| Error::InvalidUrl {
            url: base.to_owned(),
            reason: e.to_string(),
        })?;
        match url.host_str() {
            Some(ALLOWED_HOST) => {}
            other => return Err(Error::HostNotAllowed(other.unwrap_or_default().to_owned())),
        }
        let http = reqwest::Client::builder()
            .tls_danger_accept_invalid_certs(true)
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(Duration::from_secs(2))
            .timeout(Duration::from_secs(5))
            .build()?;
        Ok(LiveClient { http, base: url })
    }

    /// Fetches `/liveclientdata/allgamedata`.
    ///
    /// Returns `Ok(None)` when no game is running or the game is still
    /// loading: connection refused, HTTP 404 or 503, or a JSON error body
    /// with an `errorCode` field.
    pub async fn all_game_data(&self) -> Result<Option<AllGameData>> {
        let url = self
            .base
            .join("liveclientdata/allgamedata")
            .map_err(|e| Error::InvalidUrl {
                url: self.base.to_string(),
                reason: e.to_string(),
            })?;

        let response = match self.http.get(url).send().await {
            Ok(response) => response,
            Err(e) if e.is_connect() => {
                tracing::trace!(error = %e, "live client not reachable");
                return Ok(None);
            }
            Err(e) => return Err(e.into()),
        };

        let status = response.status();
        if status == StatusCode::NOT_FOUND || status == StatusCode::SERVICE_UNAVAILABLE {
            tracing::debug!(%status, "live client data not ready");
            return Ok(None);
        }
        if !status.is_success() {
            return Err(Error::Status(status.as_u16()));
        }

        let body = response.bytes().await?;
        let value: serde_json::Value = serde_json::from_slice(&body)?;
        if value.get("errorCode").is_some() {
            tracing::debug!(body = %value, "live client data not ready");
            return Ok(None);
        }
        Ok(Some(serde_json::from_value(value)?))
    }
}
