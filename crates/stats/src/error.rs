//! Error type for the stats store and crawler.

use std::path::PathBuf;

/// Result alias used throughout this crate.
pub type Result<T, E = Error> = std::result::Result<T, E>;

/// Everything that can go wrong in `rl-stats`.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// SQLite failed.
    #[error("stats database error: {0}")]
    Sqlite(#[from] rusqlite::Error),

    /// A file or directory could not be read or created.
    #[error("could not access {path}: {source}")]
    Io {
        /// The path that failed.
        path: PathBuf,
        /// The underlying error.
        #[source]
        source: std::io::Error,
    },

    /// The database was written by a newer Riftlight with a schema this
    /// version does not know.
    #[error(
        "stats database schema version {found} is newer than the supported version {supported}"
    )]
    SchemaTooNew {
        /// `PRAGMA user_version` of the file.
        found: i64,
        /// Highest version this build can migrate to.
        supported: i64,
    },

    /// The timeline passed to `ingest_match` belongs to another match.
    #[error("timeline {timeline_id} does not belong to match {match_id}")]
    TimelineMismatch {
        /// Match id of the match.
        match_id: String,
        /// Match id in the timeline metadata.
        timeline_id: String,
    },

    /// A Riot API request failed in a way the crawler cannot skip
    /// (an invalid or expired key, for example).
    #[error(transparent)]
    Api(#[from] rl_riot_api::Error),

    /// No apex ladder could be fetched, so the crawler has no players to start from.
    #[error("could not fetch any apex ladder to seed the crawl")]
    NoSeeds,
}
