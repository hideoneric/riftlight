//! Error type shared by every part of the crate.

/// Result alias for this crate.
pub type Result<T, E = LcuError> = std::result::Result<T, E>;

/// Everything that can go wrong while talking to the League Client.
#[derive(Debug, thiserror::Error)]
pub enum LcuError {
    /// The client answered 404. Many LCU resources (champ select session,
    /// lobby, ready check) return 404 when they are not active.
    #[error("LCU resource not found: {path}")]
    NotFound {
        /// Request path, without host.
        path: String,
    },

    /// The client answered with a non-success status other than 404.
    #[error("LCU returned HTTP {status} for {path}: {body}")]
    Http {
        /// HTTP status code.
        status: u16,
        /// Request path, without host.
        path: String,
        /// Response body, truncated to a few KiB.
        body: String,
    },

    /// Connection, TLS or timeout failure. Usually means the client is gone.
    #[error("LCU transport error: {0}")]
    Transport(#[source] reqwest::Error),

    /// The response body was not the JSON we expected.
    #[error("failed to decode LCU response for {path}: {source}")]
    Decode {
        /// Request path, without host.
        path: String,
        /// Underlying JSON error.
        #[source]
        source: serde_json::Error,
    },

    /// A request body could not be serialized.
    #[error("failed to encode LCU request body for {path}: {source}")]
    Encode {
        /// Request path, without host.
        path: String,
        /// Underlying JSON error.
        #[source]
        source: serde_json::Error,
    },

    /// The request path was rejected because it is not a plain absolute path
    /// on `https://127.0.0.1:<port>`.
    #[error("invalid LCU request path: {0}")]
    InvalidPath(String),

    /// The lockfile contents did not match `name:pid:port:password:protocol`.
    #[error("invalid lockfile: {0}")]
    Lockfile(String),

    /// Reading a lockfile failed.
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    /// Building the HTTP client or the TLS configuration failed.
    #[error("failed to set up LCU connection: {0}")]
    Setup(String),

    /// WebSocket handshake or protocol failure.
    #[error("LCU WebSocket error: {0}")]
    WebSocket(#[from] Box<tokio_tungstenite::tungstenite::Error>),
}

impl LcuError {
    /// True for [`LcuError::NotFound`].
    pub fn is_not_found(&self) -> bool {
        matches!(self, Self::NotFound { .. })
    }
}
