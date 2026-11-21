//! Live Client Data API client and objective timer logic for Riftlight.
//!
//! The running game serves the Live Client Data API at
//! `https://127.0.0.1:2999/liveclientdata/*` (see
//! <https://developer.riotgames.com/docs/lol#game-client-api>). This crate
//! polls `allgamedata` with [`LiveClient`], models it in [`models`], and
//! turns the event history into objective timers in [`timers`].

mod client;
pub mod models;
pub mod timers;

pub use client::{DEFAULT_BASE_URL, Error, LiveClient, Result};
pub use models::AllGameData;
pub use timers::{
    CampKind, CampTimer, ObjectiveKind, ObjectiveTimer, ObjectiveTracker, TimerState,
};
