//! Background crawl of apex ladder ranked solo matches into the store.

use std::collections::HashSet;
use std::future::Future;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use rl_riot_api::{ApexTier, MatchQuery, RankedQueue, RiotApi};
use tokio::sync::watch;
use tokio_util::sync::CancellationToken;

use crate::db::{IngestOutcome, StatsDb};
use crate::error::{Error, Result};

/// Ranked solo queue id.
pub const RANKED_SOLO_QUEUE: i32 = 420;

/// Crawl settings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CrawlerConfig {
    /// Apex ladders to seed from, in order.
    pub tiers: Vec<ApexTier>,
    /// Current patch such as `"14.23"` (use `rl_ddragon::patch_of` on the
    /// latest Data Dragon version). Matches from other patches are stored
    /// without a timeline, which saves a request; a later run with this
    /// patch set to theirs adds the timeline. `None` accepts every patch.
    pub patch: Option<String>,
    /// Match ids requested per player (1..=100).
    pub ids_per_player: u32,
    /// How far back to look when no match of the current patch is stored yet.
    pub lookback_secs: i64,
    /// A player's match list is walked again only after this many seconds.
    pub recrawl_after_secs: i64,
    /// Stop after this many players per run.
    pub max_players: Option<usize>,
}

impl Default for CrawlerConfig {
    fn default() -> Self {
        CrawlerConfig {
            tiers: vec![
                ApexTier::Challenger,
                ApexTier::Grandmaster,
                ApexTier::Master,
            ],
            patch: None,
            ids_per_player: 20,
            lookback_secs: 14 * 24 * 60 * 60,
            recrawl_after_secs: 12 * 60 * 60,
            max_players: None,
        }
    }
}

/// Where a crawl run is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum CrawlState {
    /// Not started.
    #[default]
    Idle,
    /// Fetching apex ladders.
    Seeding,
    /// Walking player match lists.
    Crawling,
    /// Done.
    Finished,
    /// Stopped by the cancellation token.
    Cancelled,
    /// Stopped by an error (see the run's result).
    Failed,
}

/// Counters published while crawling.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CrawlProgress {
    /// Current state.
    pub state: CrawlState,
    /// Unique seed players found.
    pub players_total: usize,
    /// Players whose match list was walked this run.
    pub players_done: usize,
    /// Players skipped because they were crawled recently.
    pub players_skipped: usize,
    /// Match ids returned by Riot.
    pub matches_found: usize,
    /// Matches stored this run.
    pub matches_ingested: usize,
    /// Matches skipped: already stored, or in another queue.
    pub matches_skipped: usize,
    /// Requests that failed and were skipped.
    pub errors: usize,
}

/// Resumable crawler: apex ladder players, then their recent ranked solo
/// match ids, then each new match and its timeline.
///
/// Requests run one at a time through the shared [`RiotApi`] rate limiter,
/// which waits when the key's limits are reached. Progress is resumable:
/// stored matches are not fetched again unless they lack a timeline and are
/// from [`CrawlerConfig::patch`], and each player's match list is walked at
/// most once per [`CrawlerConfig::recrawl_after_secs`].
#[derive(Debug, Clone)]
pub struct Crawler {
    api: RiotApi,
    db: Arc<StatsDb>,
    config: CrawlerConfig,
}

impl Crawler {
    /// Creates a crawler.
    pub fn new(api: RiotApi, db: Arc<StatsDb>, config: CrawlerConfig) -> Crawler {
        Crawler { api, db, config }
    }

    /// Runs one crawl until it finishes or `cancel` fires, publishing
    /// counters to `progress` after each step.
    ///
    /// Single failed requests are logged, counted in
    /// [`CrawlProgress::errors`] and skipped. An invalid or expired key
    /// (401/403), a database error, or no reachable ladder ends the run with
    /// an error.
    pub async fn run(
        &self,
        cancel: &CancellationToken,
        progress: &watch::Sender<CrawlProgress>,
    ) -> Result<CrawlProgress> {
        let mut p = CrawlProgress {
            state: CrawlState::Seeding,
            ..CrawlProgress::default()
        };
        progress.send_replace(p.clone());
        let result = self.crawl(cancel, progress, &mut p).await;
        p.state = match &result {
            Ok(()) if cancel.is_cancelled() => CrawlState::Cancelled,
            Ok(()) => CrawlState::Finished,
            Err(_) => CrawlState::Failed,
        };
        progress.send_replace(p.clone());
        match result {
            Ok(()) => {
                tracing::info!(?p, "crawl ended");
                Ok(p)
            }
            Err(e) => {
                tracing::warn!(error = %e, "crawl failed");
                Err(e)
            }
        }
    }

    async fn crawl(
        &self,
        cancel: &CancellationToken,
        progress: &watch::Sender<CrawlProgress>,
        p: &mut CrawlProgress,
    ) -> Result<()> {
        let Some(seeds) = self.seeds(cancel, p).await? else {
            return Ok(());
        };
        p.players_total = seeds.len();
        p.state = CrawlState::Crawling;
        progress.send_replace(p.clone());

        let start_time = self.start_time()?;
        tracing::info!(players = seeds.len(), start_time, "crawling apex matches");
        let mut walked = 0;
        for puuid in seeds {
            if self.config.max_players.is_some_and(|max| walked >= max) {
                break;
            }
            let now = now_secs();
            if self
                .db
                .player_crawled_at(&puuid)?
                .is_some_and(|at| now - at < self.config.recrawl_after_secs)
            {
                p.players_skipped += 1;
                progress.send_replace(p.clone());
                continue;
            }
            walked += 1;
            let query = MatchQuery {
                queue: Some(RANKED_SOLO_QUEUE),
                count: Some(self.config.ids_per_player.clamp(1, 100)),
                start_time: Some(start_time),
                ..MatchQuery::default()
            };
            let Some(ids) = cancellable(cancel, self.api.match_ids_by_puuid(&puuid, query)).await
            else {
                return Ok(());
            };
            let ids = match skippable(ids, "match ids")? {
                Some(ids) => ids,
                None => {
                    p.errors += 1;
                    progress.send_replace(p.clone());
                    continue;
                }
            };
            p.matches_found += ids.len();
            for id in ids {
                if !self.crawl_match(cancel, &id, p).await? {
                    return Ok(());
                }
                progress.send_replace(p.clone());
            }
            self.db.mark_player_crawled(&puuid, now)?;
            p.players_done += 1;
            progress.send_replace(p.clone());
        }
        Ok(())
    }

    /// Unique PUUIDs from the configured ladders, highest tier first.
    /// `None` when cancelled.
    async fn seeds(
        &self,
        cancel: &CancellationToken,
        p: &mut CrawlProgress,
    ) -> Result<Option<Vec<String>>> {
        let mut seen = HashSet::new();
        let mut seeds = Vec::new();
        let mut any_ladder = false;
        for &tier in &self.config.tiers {
            let Some(result) =
                cancellable(cancel, self.api.apex_league(RankedQueue::Solo, tier)).await
            else {
                return Ok(None);
            };
            let Some(league) = skippable(result, "apex ladder")? else {
                p.errors += 1;
                continue;
            };
            any_ladder = true;
            let mut entries = league.entries;
            // Highest LP first, so a capped run covers the strongest players.
            entries.sort_by_key(|e| std::cmp::Reverse(e.league_points));
            for puuid in entries.into_iter().filter_map(|e| e.puuid) {
                if !puuid.is_empty() && seen.insert(puuid.clone()) {
                    seeds.push(puuid);
                }
            }
        }
        if !any_ladder {
            return Err(Error::NoSeeds);
        }
        Ok(Some(seeds))
    }

    /// Fetches and stores one match. Returns `false` when cancelled.
    async fn crawl_match(
        &self,
        cancel: &CancellationToken,
        id: &str,
        p: &mut CrawlProgress,
    ) -> Result<bool> {
        // A match stored without its timeline is fetched again when it is
        // from the wanted patch, for example after Data Dragon caught up with
        // a new patch that an earlier run treated as another patch.
        if let Some((patch, has_timeline)) = self.db.match_state(id)?
            && (has_timeline || !self.wants_timeline(&patch))
        {
            p.matches_skipped += 1;
            return Ok(true);
        }
        let Some(result) = cancellable(cancel, self.api.match_by_id(id)).await else {
            return Ok(false);
        };
        let Some(m) = skippable(result, "match")? else {
            p.errors += 1;
            return Ok(true);
        };
        if m.info.queue_id != RANKED_SOLO_QUEUE {
            p.matches_skipped += 1;
            return Ok(true);
        }
        let patch = rl_ddragon::patch_of(&m.info.game_version);
        let timeline = if self.wants_timeline(&patch) {
            let Some(result) = cancellable(cancel, self.api.timeline_by_id(id)).await else {
                return Ok(false);
            };
            match skippable(result, "timeline")? {
                Some(t) => Some(t),
                // Retry the whole match on a later run rather than storing
                // it without the timeline.
                None => {
                    p.errors += 1;
                    return Ok(true);
                }
            }
        } else {
            None
        };
        match self.db.ingest_match(&m, timeline.as_ref()) {
            Ok(IngestOutcome::Inserted | IngestOutcome::TimelineAdded) => p.matches_ingested += 1,
            Ok(IngestOutcome::AlreadyStored | IngestOutcome::Invalid) => p.matches_skipped += 1,
            Err(Error::TimelineMismatch { .. }) => {
                tracing::warn!(id, "timeline belongs to another match");
                p.errors += 1;
            }
            Err(e) => return Err(e),
        }
        Ok(true)
    }

    /// True when matches of `patch` are stored with their timeline.
    fn wants_timeline(&self, patch: &str) -> bool {
        self.config
            .patch
            .as_deref()
            .is_none_or(|want| want == patch)
    }

    /// `startTime` for match id queries, in epoch seconds: the earliest stored
    /// match of the current patch, or `lookback_secs` ago when there is none.
    fn start_time(&self) -> Result<i64> {
        let fallback = now_secs() - self.config.lookback_secs;
        let patch = match &self.config.patch {
            Some(patch) => Some(patch.clone()),
            None => self.db.latest_patch()?,
        };
        let Some(patch) = patch else {
            return Ok(fallback);
        };
        Ok(self
            .db
            .patch_start(&patch)?
            .map_or(fallback, |ms| ms.div_euclid(1000)))
    }
}

/// Awaits `fut` unless `cancel` fires first.
async fn cancellable<T>(cancel: &CancellationToken, fut: impl Future<Output = T>) -> Option<T> {
    tokio::select! {
        biased;
        () = cancel.cancelled() => None,
        out = fut => Some(out),
    }
}

/// Turns errors that only affect one request into `Ok(None)`; key errors
/// stop the crawl.
fn skippable<T>(result: rl_riot_api::Result<T>, what: &str) -> Result<Option<T>> {
    match result {
        Ok(v) => Ok(Some(v)),
        Err(e @ (rl_riot_api::Error::Unauthorized | rl_riot_api::Error::Forbidden { .. })) => {
            Err(e.into())
        }
        Err(e) => {
            tracing::warn!(error = %e, what, "riot api request failed, skipping");
            Ok(None)
        }
    }
}

fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
}
