//! HTTP client for the website's data API.

use std::sync::Arc;
use std::time::Duration;

use serde::de::DeserializeOwned;

use crate::cache::TtlCache;
use crate::damage::{ChampionDamage, DAMAGE_COLUMNS, RawDamageRow, convert_damage};
use crate::decode::{Ranking, StaticRefs, decode_build};
use crate::error::{Error, Result};
use crate::meta::{self, MetaQuery, MetaStats, MetaTable};
use crate::model::{BlitzBuild, BuildKey, BuildTier, ChampionRoleStats, Queue, Role};
use crate::raw::{Envelope, RawBuild, RawRoleStats};

/// Base URL of the query endpoints the website calls.
pub const DEFAULT_BASE_URL: &str = "https://data.v2.iesdev.com/api/v1/query_objects/prod/lol";

/// Host of the pro match list the website's Pro Builds pages call.
pub const DEFAULT_PRO_URL: &str = "https://lol.v2.iesdev.com";

/// Host of the website's static JSON (augment names, champion insights).
pub const DEFAULT_STATIC_URL: &str = "https://utils.iesdev.com/static/json";

/// How long responses are reused. The website marks the same responses
/// with `data-ttl="7200"`.
pub const CACHE_TTL: Duration = Duration::from_secs(2 * 60 * 60);

/// How long a failed stats request is reused before the next attempt.
/// `build` ranks with the default prior meanwhile, so a stats outage costs
/// one request per queue per backoff, not one per `build` call.
pub const STATS_ERROR_BACKOFF: Duration = Duration::from_secs(2 * 60);

/// Rank filter for champion stats in ranked queues; the website's default.
pub(crate) const STATS_RANK: &str = "EMERALD+";

const STATS_COLUMNS: &str = "champion_id,individual_position,patch,games,win_rate,pick_rate,\
champion_ban_rate,champion_role_tier,role_pct_games,is_most_popular_role,total_num_games,\
strong_against,weak_against";

const USER_AGENT: &str = concat!(
    "Riftlight/",
    env!("CARGO_PKG_VERSION"),
    " (+League companion)"
);

/// Client for builds and champion stats. Cheap to clone; clones share the
/// connection pool and caches.
#[derive(Clone)]
pub struct BlitzClient {
    inner: Arc<Inner>,
}

pub(crate) struct Inner {
    pub(crate) http: reqwest::Client,
    pub(crate) base_url: String,
    builds: TtlCache<BuildKey, Arc<Vec<RawBuild>>, Error>,
    stats: TtlCache<Queue, Arc<Vec<ChampionRoleStats>>, Error>,
    meta: TtlCache<MetaQuery, Arc<MetaStats>, Error>,
    /// Responses of the champion page queries in `pages.rs`, by URL.
    pub(crate) pages: TtlCache<String, Arc<serde_json::Value>, Error>,
    pub(crate) pro_url: String,
    pub(crate) static_url: String,
    damage: TtlCache<Queue, Arc<Vec<ChampionDamage>>, Error>,
}

impl std::fmt::Debug for BlitzClient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BlitzClient")
            .field("base_url", &self.inner.base_url)
            .finish_non_exhaustive()
    }
}

impl BlitzClient {
    /// A client for the public API with a 10 s timeout and a 2 h cache.
    pub fn new() -> Result<Self> {
        Self::with_options(DEFAULT_BASE_URL, CACHE_TTL)
    }

    /// A client for another host, e.g. a local test server.
    pub fn with_base_url(base_url: &str) -> Result<Self> {
        Self::with_options(base_url, CACHE_TTL)
    }

    /// A client with a custom host and cache lifetime. Failed stats requests
    /// are reused for [`STATS_ERROR_BACKOFF`] or `ttl`, whichever is
    /// shorter; failed build requests are not reused by later calls.
    pub fn with_options(base_url: &str, ttl: Duration) -> Result<Self> {
        Self::with_hosts(base_url, DEFAULT_PRO_URL, DEFAULT_STATIC_URL, ttl)
    }

    /// A client whose data API, pro match and static JSON hosts are all
    /// `base_url`, for a local test server.
    pub fn with_single_host(base_url: &str) -> Result<Self> {
        Self::with_hosts(base_url, base_url, base_url, CACHE_TTL)
    }

    fn with_hosts(base_url: &str, pro_url: &str, static_url: &str, ttl: Duration) -> Result<Self> {
        let http = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(10))
            .user_agent(USER_AGENT)
            .build()
            .map_err(|e| Error::Client(Arc::new(e)))?;
        let trim = |url: &str| url.trim_end_matches('/').to_owned();
        Ok(Self {
            inner: Arc::new(Inner {
                http,
                base_url: trim(base_url),
                builds: TtlCache::new(ttl, Duration::ZERO),
                stats: TtlCache::new(ttl, ttl.min(STATS_ERROR_BACKOFF)),
                meta: TtlCache::new(ttl, ttl.min(STATS_ERROR_BACKOFF)),
                pages: TtlCache::new(ttl, ttl.min(STATS_ERROR_BACKOFF)),
                pro_url: trim(pro_url),
                static_url: trim(static_url),
                damage: TtlCache::new(ttl, ttl.min(STATS_ERROR_BACKOFF)),
            }),
        })
    }

    /// The first build variant the website's default "Best" view shows, see
    /// [`Self::build_variants`]. For queues without roles `role` is ignored.
    /// `Ok(None)` when the API has no build for the query.
    pub async fn build(
        &self,
        champion_id: i64,
        role: Role,
        queue: Queue,
        refs: &StaticRefs,
    ) -> Result<Option<BlitzBuild>> {
        let key = BuildKey::new(champion_id, Some(role), queue, BuildTier::Standard);
        Ok(self.build_variants(key, refs).await?.into_iter().next())
    }

    /// The ARAM build of a champion.
    pub async fn aram_build(
        &self,
        champion_id: i64,
        refs: &StaticRefs,
    ) -> Result<Option<BlitzBuild>> {
        let key = BuildKey::new(champion_id, None, Queue::Aram, BuildTier::Standard);
        Ok(self.build_variants(key, refs).await?.into_iter().next())
    }

    /// Every build variant (playstyles such as "Crit" and "Crit / On-Hit"),
    /// in the website's "Best" order: by the same [`Ranking`] the decoder
    /// uses, so a variant with more games but a lower smoothed win rate comes
    /// later. Variants that fail to decode are skipped; if all
    /// fail, the first error is returned.
    pub async fn build_variants(
        &self,
        key: BuildKey,
        refs: &StaticRefs,
    ) -> Result<Vec<BlitzBuild>> {
        let raw = self.raw_builds(key).await?;
        if raw.is_empty() {
            return Ok(Vec::new());
        }
        let ranking = self.ranking_for(key).await;
        let mut variants: Vec<&RawBuild> = raw.iter().collect();
        variants.sort_by(|a, b| ranking.compare((a.games, a.wins), (b.games, b.wins)));
        let mut builds = Vec::new();
        let mut first_error = None;
        for variant in variants {
            match decode_build(variant, key.queue, refs, ranking) {
                Ok(build) => builds.push(build),
                Err(e) => {
                    tracing::debug!(champion = key.champion_id, error = %e, "skipping build variant");
                    first_error.get_or_insert(e);
                }
            }
        }
        match (builds.is_empty(), first_error) {
            (true, Some(e)) => Err(e),
            _ => Ok(builds),
        }
    }

    /// The raw variants for `key`, cached.
    pub async fn raw_builds(&self, key: BuildKey) -> Result<Arc<Vec<RawBuild>>> {
        if key.queue.has_roles() && key.role.is_none() {
            return Err(Error::MissingRole(key.queue));
        }
        self.inner
            .builds
            .get_or_fetch(key, || async move {
                let mut params = vec![
                    ("champion_id", key.champion_id.to_string()),
                    ("queue_id", key.queue.api_value().to_owned()),
                ];
                if let Some(role) = key.role.filter(|_| key.queue.has_roles()) {
                    params.push(("build_tier", key.tier.api_value().to_owned()));
                    params.push(("individual_position", role.api_value().to_owned()));
                }
                self.query::<RawBuild>("champion_builds_tags", &params)
                    .await
                    .map(Arc::new)
            })
            .await
    }

    /// Stats for every champion and role in `queue`: one request, cached.
    /// This is the website's tier list data. After a failure the same error
    /// is returned for [`STATS_ERROR_BACKOFF`] without a new request.
    pub async fn champion_stats(&self, queue: Queue) -> Result<Arc<Vec<ChampionRoleStats>>> {
        self.inner
            .stats
            .get_or_fetch(queue, || async move {
                let mut params = vec![("queue_id", queue.api_value().to_owned())];
                if queue == Queue::RankedSolo {
                    params.push(("tier", STATS_RANK.to_owned()));
                }
                params.push(("region", "WORLD".to_owned()));
                params.push(("columns", STATS_COLUMNS.to_owned()));
                let rows = self
                    .query::<RawRoleStats>("champion_postmatch_stats", &params)
                    .await?;
                Ok(Arc::new(rows.into_iter().map(convert_stats).collect()))
            })
            .await
    }

    /// A champion stats table or tier list (see [`crate::meta`]): one
    /// request per query, cached like [`Self::champion_stats`].
    pub async fn meta_stats(&self, query: MetaQuery) -> Result<Arc<MetaStats>> {
        let query = MetaQuery::new(query.table, query.rank, query.region);
        self.inner
            .meta
            .get_or_fetch(query, || async move {
                let (endpoint, params) = query.request();
                let stats = match query.table {
                    MetaTable::Ranked | MetaTable::Aram | MetaTable::Urf => {
                        meta::convert_champions(query.table, self.query(endpoint, &params).await?)
                    }
                    MetaTable::Mastery => {
                        meta::convert_mastery(self.query(endpoint, &params).await?)
                    }
                    MetaTable::Synergies { .. } => {
                        meta::convert_synergies(self.query(endpoint, &params).await?)
                    }
                    MetaTable::Arena | MetaTable::ArenaTrios => {
                        meta::convert_arena(self.query(endpoint, &params).await?)
                    }
                    MetaTable::AramMayhem => {
                        meta::convert_mayhem(self.query(endpoint, &params).await?)
                    }
                    MetaTable::Classic => {
                        meta::convert_classic(self.query(endpoint, &params).await?)
                    }
                };
                Ok(Arc::new(stats))
            })
            .await
    }

    /// Damage split and last patch's win rate for every champion and role
    /// in `queue`, plus the `ALL` row per champion: one request, cached like
    /// [`Self::champion_stats`].
    pub async fn champion_damage(&self, queue: Queue) -> Result<Arc<Vec<ChampionDamage>>> {
        self.inner
            .damage
            .get_or_fetch(queue, || async move {
                let mut params = vec![("queue_id", queue.api_value().to_owned())];
                if queue == Queue::RankedSolo {
                    params.push(("tier", STATS_RANK.to_owned()));
                }
                params.push(("region", "WORLD".to_owned()));
                params.push(("columns", DAMAGE_COLUMNS.to_owned()));
                let rows = self
                    .query::<RawDamageRow>("champion_postmatch_stats", &params)
                    .await?;
                Ok(Arc::new(rows.into_iter().map(convert_damage).collect()))
            })
            .await
    }

    /// One champion's rows from [`Self::champion_stats`]: per role, plus the
    /// combined row with `role: None`.
    pub async fn champion_role_stats(
        &self,
        champion_id: i64,
        queue: Queue,
    ) -> Result<Vec<ChampionRoleStats>> {
        let all = self.champion_stats(queue).await?;
        Ok(all
            .iter()
            .filter(|s| s.champion_id == champion_id)
            .cloned()
            .collect())
    }

    /// The role the website opens a champion's build page in: the ranked
    /// row flagged `is_most_popular_role`, else the role with most games.
    pub async fn most_popular_role(&self, champion_id: i64) -> Result<Option<Role>> {
        let rows = self
            .champion_role_stats(champion_id, Queue::RankedSolo)
            .await?;
        Ok(most_popular_role(&rows))
    }

    /// The smoothing prior for `key` from champion stats, or the default
    /// prior when stats are unavailable.
    pub(crate) async fn ranking_for(&self, key: BuildKey) -> Ranking {
        let rows = match self.champion_role_stats(key.champion_id, key.queue).await {
            Ok(rows) => rows,
            Err(e) => {
                tracing::warn!(error = %e, "champion stats unavailable, using default build ranking");
                return Ranking::default_smoothed();
            }
        };
        let role = key.role.filter(|_| key.queue.has_roles());
        rows.iter()
            .find(|s| s.role == role)
            .or_else(|| rows.iter().find(|s| s.role.is_none()))
            .map_or_else(Ranking::default_smoothed, |s| {
                Ranking::smoothed_from_stats(s.total_games, s.win_rate)
            })
    }

    pub(crate) fn inner(&self) -> &Inner {
        &self.inner
    }

    pub(crate) async fn query<T: DeserializeOwned>(
        &self,
        endpoint: &str,
        params: &[(&str, String)],
    ) -> Result<Vec<T>> {
        let base = format!("{}/{endpoint}", self.inner.base_url);
        // Without parameters, `parse_with_params` would still add a "?".
        let url = if params.is_empty() {
            url::Url::parse(&base)
        } else {
            url::Url::parse_with_params(&base, params.iter().map(|(k, v)| (*k, v.as_str())))
        }
        .map_err(|e| Error::Api {
            url: format!("{}/{endpoint}", self.inner.base_url),
            message: format!("invalid URL: {e}"),
        })?;
        let url_text = url.to_string();
        tracing::debug!(url = %url_text, "blitz data request");
        let http_err = |source| Error::Http {
            url: url_text.clone(),
            source: Arc::new(source),
        };
        let response = self.inner.http.get(url).send().await.map_err(http_err)?;
        let status = response.status();
        let body = response.bytes().await.map_err(http_err)?;
        let parsed = serde_json::from_slice::<Envelope<T>>(&body);
        if !status.is_success() {
            let message = match parsed {
                Ok(e) => api_message(e.error, e.message),
                Err(_) => String::from_utf8_lossy(&body).chars().take(200).collect(),
            };
            return Err(Error::Status {
                url: url_text,
                status: status.as_u16(),
                message,
            });
        }
        let envelope = parsed.map_err(|source| Error::Parse {
            what: endpoint.to_owned(),
            source: Arc::new(source),
        })?;
        match envelope.data {
            Some(data) => Ok(data),
            None => Err(Error::Api {
                url: url_text,
                message: api_message(envelope.error, envelope.message),
            }),
        }
    }
}

fn api_message(error: Option<String>, message: Option<String>) -> String {
    match (error, message) {
        (Some(e), Some(m)) => format!("{e}: {m}"),
        (Some(s), None) | (None, Some(s)) => s,
        (None, None) => "no data field".to_owned(),
    }
}

pub(crate) fn convert_stats(r: RawRoleStats) -> ChampionRoleStats {
    ChampionRoleStats {
        champion_id: r.champion_id,
        role: Role::from_name(&r.individual_position),
        patch: r.patch,
        games: r.games.max(0.0) as u64,
        win_rate: r.win_rate,
        pick_rate: r.pick_rate,
        ban_rate: r.champion_ban_rate,
        tier: r
            .champion_role_tier
            .filter(|t| (1.0..=255.0).contains(t))
            .map(|t| t as u8),
        role_share: r.role_pct_games,
        is_most_popular_role: r.is_most_popular_role.unwrap_or(false),
        total_games: r.total_num_games.max(0.0) as u64,
        strong_against: r.strong_against,
        weak_against: r.weak_against,
    }
}

/// Picks the most popular role from one champion's stats rows.
pub fn most_popular_role(rows: &[ChampionRoleStats]) -> Option<Role> {
    let roles = rows.iter().filter(|s| s.role.is_some());
    roles
        .clone()
        .find(|s| s.is_most_popular_role)
        .or_else(|| roles.max_by_key(|s| s.games))
        .and_then(|s| s.role)
}
