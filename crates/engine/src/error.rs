//! Error type for settings and engine startup.

use std::path::PathBuf;

/// Result alias for this crate.
pub type Result<T, E = Error> = std::result::Result<T, E>;

/// Errors from loading or saving settings and from starting the engine.
///
/// Errors inside the running engine never surface as this type. They become
/// [`crate::EngineEvent::Notification`] events instead.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// A file or directory could not be read, written or created.
    #[error("could not access {path}: {source}")]
    Io {
        /// The path that failed.
        path: PathBuf,
        /// The underlying error.
        #[source]
        source: std::io::Error,
    },

    /// `settings.toml` is not valid TOML or has a value of the wrong type.
    #[error("invalid settings file {path}: {source}")]
    ParseSettings {
        /// The settings file.
        path: PathBuf,
        /// The TOML error.
        #[source]
        source: toml::de::Error,
    },

    /// The settings could not be turned into TOML.
    #[error("could not serialize settings: {0}")]
    SerializeSettings(#[from] toml::ser::Error),

    /// The engine thread could not be spawned.
    #[error("could not start the engine thread: {0}")]
    Spawn(#[source] std::io::Error),
}
