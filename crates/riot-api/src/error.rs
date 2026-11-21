//! Error type for the Riot Web API client.

use std::time::Duration;

/// Result alias used throughout this crate.
pub type Result<T, E = Error> = std::result::Result<T, E>;

/// Everything that can go wrong when talking to the Riot Web API.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// The API key contains characters that cannot be sent in an HTTP header.
    #[error("the Riot API key contains invalid characters")]
    InvalidKey,

    /// The request URL could not be built, e.g. a base URL override that
    /// cannot carry a path.
    #[error("could not build the request URL: {0}")]
    InvalidUrl(String),

    /// HTTP 401: the request carried no key or a malformed one.
    #[error(
        "Riot API rejected the request as unauthorized (401). Check the API key; \
         development keys expire every 24 hours and must be regenerated at developer.riotgames.com"
    )]
    Unauthorized,

    /// HTTP 403: the key is invalid, expired, or not allowed to call this endpoint.
    #[error(
        "Riot API refused the key for {endpoint} (403). The key is invalid, expired \
         (development keys expire every 24 hours) or lacks access to this endpoint"
    )]
    Forbidden {
        /// Riot method name, e.g. `match-v5.getMatch`.
        endpoint: &'static str,
    },

    /// HTTP 404: the requested resource does not exist.
    #[error("not found")]
    NotFound,

    /// HTTP 429 persisted after all retries.
    #[error("rate limited by the Riot API; retry after {retry_after:?}")]
    RateLimited {
        /// The last `Retry-After` value the server sent (1s if it sent none).
        retry_after: Duration,
    },

    /// Any other non-success status, including 5xx after all retries.
    #[error("Riot API returned HTTP {status}: {body}")]
    Http {
        /// HTTP status code.
        status: u16,
        /// Start of the response body, for diagnostics.
        body: String,
    },

    /// Network, TLS or timeout failure.
    #[error("request to the Riot API failed: {0}")]
    Transport(#[from] reqwest::Error),

    /// The response body did not match the expected JSON shape.
    #[error("could not decode the {endpoint} response: {source}")]
    Decode {
        /// Riot method name, e.g. `match-v5.getMatch`.
        endpoint: &'static str,
        /// The underlying JSON error.
        #[source]
        source: serde_json::Error,
    },
}
