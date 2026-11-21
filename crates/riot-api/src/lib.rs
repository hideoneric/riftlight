//! Riot Web API client for Riftlight.
//!
//! [`RiotApi`] wraps the subset of the Riot Games developer API that Riftlight
//! uses: account-v1, summoner-v4, league-v4, match-v5, spectator-v5 and
//! champion-mastery-v4. Every request is routed to the correct platform or
//! regional host (see [`Platform`] and [`Region`]) and passes through a
//! [`RateLimiter`] that follows the limits Riot reports in response headers.
//!
//! The caller supplies the API key. Development keys expire every 24 hours,
//! after which requests fail with [`Error::Unauthorized`] or
//! [`Error::Forbidden`].

mod client;
pub mod dto;
mod error;
mod limiter;
mod routing;

pub use client::{
    ApexTier, DEFAULT_MAX_RETRIES, Division, MatchQuery, MatchType, RankedQueue, RiotApi, Tier,
};
pub use error::{Error, Result};
pub use limiter::{RateLimiter, parse_rate_header};
pub use routing::{ParsePlatformError, Platform, Region, Route};
