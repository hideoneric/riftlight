use std::sync::Arc;

use crate::model::Queue;

/// Errors returned by this crate. Cheap to clone: the cache hands one failed
/// fetch's error to every caller that waited for it.
#[derive(Debug, Clone, thiserror::Error)]
pub enum Error {
    /// The HTTP client could not be created.
    #[error("failed to build HTTP client: {0}")]
    Client(#[source] Arc<reqwest::Error>),
    /// The request failed before a response arrived, or the body could not be read.
    #[error("request to {url} failed: {source}")]
    Http {
        url: String,
        #[source]
        source: Arc<reqwest::Error>,
    },
    /// The server answered with a non-success status code. `message` holds
    /// the API's `error`/`message` fields when the body had them.
    #[error("{url} returned HTTP {status}: {message}")]
    Status {
        url: String,
        status: u16,
        message: String,
    },
    /// The body was not the JSON shape this crate expects.
    #[error("could not parse {what}: {source}")]
    Parse {
        what: String,
        #[source]
        source: Arc<serde_json::Error>,
    },
    /// The API answered 200 but without a `data` array.
    #[error("{url} returned no data: {message}")]
    Api { url: String, message: String },
    /// Ranked queues need a role; the API rejects the query without one.
    #[error("{0:?} builds need a role")]
    MissingRole(Queue),
    /// The build lacks data needed for a valid result, e.g. no keystone or
    /// no runes for a row. The text names what is missing.
    #[error("incomplete build data: {0}")]
    Incomplete(String),
    /// A rune page failed validation against the Data Dragon rune rows.
    #[error("invalid rune page: {0}")]
    InvalidRunePage(String),
}

/// Result alias for this crate.
pub type Result<T, E = Error> = std::result::Result<T, E>;
