//! League Client (LCU) access for Riftlight.
//!
//! - [`ProcessScanner`] (or the one-off [`discover`]) finds a running
//!   client and its [`Credentials`] from the process command line or the
//!   `lockfile`.
//! - [`LcuClient`] calls the REST API on `https://127.0.0.1:<port>`.
//! - [`LcuEvents`] streams resource changes over the client's WebSocket.
//! - [`models`] holds the typed payloads.
//!
//! The crate only uses the client's local API. It never reads game memory.

mod client;
mod discovery;
mod error;
mod events;
pub mod models;

pub use client::{LCU_HOST, LcuClient, build_url};
pub use discovery::{
    Credentials, ProcessScanner, RESCAN_EVERY, default_lockfile_paths, discover,
    parse_install_directory, parse_lockfile, parse_process_args, read_first_lockfile,
    wine_to_unix_path,
};
pub use error::{LcuError, Result};
pub use events::{EventKind, LcuEvent, LcuEvents, parse_wamp_message, subscribe_message};
pub use models::GameflowPhase;
