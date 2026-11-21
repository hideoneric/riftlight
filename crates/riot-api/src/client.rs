//! HTTP client for the Riot Web API.

use std::fmt;
use std::sync::Arc;
use std::time::Duration;

use reqwest::header::{HeaderMap, HeaderValue};
use reqwest::{StatusCode, Url};
use serde::de::DeserializeOwned;

use crate::dto::{
    AccountDto, ChampionMasteryDto, CurrentGameInfo, LeagueEntryDto, LeagueListDto, MatchDto,
    SummonerDto, TimelineDto,
};
use crate::error::{Error, Result};
use crate::limiter::RateLimiter;
use crate::routing::{Platform, Route};

/// How often a request is retried after a 429 or 5xx response.
pub const DEFAULT_MAX_RETRIES: u32 = 3;
/// First backoff after a 5xx response; doubles on each retry.
const DEFAULT_BACKOFF: Duration = Duration::from_millis(500);
/// Wait after a 429 response that carries no `Retry-After` header.
const DEFAULT_RETRY_AFTER: Duration = Duration::from_secs(1);
/// Per-request timeout.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
/// How much of an error body to keep in [`Error::Http`].
const MAX_ERROR_BODY: usize = 512;

/// A ranked queue accepted by league-v4.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RankedQueue {
    /// `RANKED_SOLO_5x5` (queue id 420).
    Solo,
    /// `RANKED_FLEX_SR` (queue id 440).
    Flex,
    /// `RANKED_FLEX_TT` (retired Twisted Treeline).
    FlexTt,
}

impl RankedQueue {
    /// The wire name, e.g. `"RANKED_SOLO_5x5"`.
    pub fn as_str(self) -> &'static str {
        match self {
            RankedQueue::Solo => "RANKED_SOLO_5x5",
            RankedQueue::Flex => "RANKED_FLEX_SR",
            RankedQueue::FlexTt => "RANKED_FLEX_TT",
        }
    }
}

/// An apex tier, each with its own ladder endpoint.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ApexTier {
    /// `/challengerleagues/`
    Challenger,
    /// `/grandmasterleagues/`
    Grandmaster,
    /// `/masterleagues/`
    Master,
}

impl ApexTier {
    fn path_segment(self) -> &'static str {
        match self {
            ApexTier::Challenger => "challengerleagues",
            ApexTier::Grandmaster => "grandmasterleagues",
            ApexTier::Master => "masterleagues",
        }
    }

    fn method(self) -> &'static str {
        match self {
            ApexTier::Challenger => "league-v4.getChallengerLeague",
            ApexTier::Grandmaster => "league-v4.getGrandmasterLeague",
            ApexTier::Master => "league-v4.getMasterLeague",
        }
    }
}

/// A non-apex tier accepted by `/lol/league/v4/entries/{queue}/{tier}/{division}`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Tier {
    /// `DIAMOND`
    Diamond,
    /// `EMERALD`
    Emerald,
    /// `PLATINUM`
    Platinum,
    /// `GOLD`
    Gold,
    /// `SILVER`
    Silver,
    /// `BRONZE`
    Bronze,
    /// `IRON`
    Iron,
}

impl Tier {
    /// The wire name, e.g. `"DIAMOND"`.
    pub fn as_str(self) -> &'static str {
        match self {
            Tier::Diamond => "DIAMOND",
            Tier::Emerald => "EMERALD",
            Tier::Platinum => "PLATINUM",
            Tier::Gold => "GOLD",
            Tier::Silver => "SILVER",
            Tier::Bronze => "BRONZE",
            Tier::Iron => "IRON",
        }
    }
}

/// A division within a tier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Division {
    /// `I` (highest)
    I,
    /// `II`
    II,
    /// `III`
    III,
    /// `IV` (lowest)
    IV,
}

impl Division {
    /// The wire name, e.g. `"II"`.
    pub fn as_str(self) -> &'static str {
        match self {
            Division::I => "I",
            Division::II => "II",
            Division::III => "III",
            Division::IV => "IV",
        }
    }
}

/// Match type filter for match ids.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MatchType {
    /// `ranked`
    Ranked,
    /// `normal`
    Normal,
    /// `tourney`
    Tourney,
    /// `tutorial`
    Tutorial,
}

impl MatchType {
    /// The wire name, e.g. `"ranked"`.
    pub fn as_str(self) -> &'static str {
        match self {
            MatchType::Ranked => "ranked",
            MatchType::Normal => "normal",
            MatchType::Tourney => "tourney",
            MatchType::Tutorial => "tutorial",
        }
    }
}

/// Filters for [`RiotApi::match_ids_by_puuid`]. Unset fields are not sent.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MatchQuery {
    /// Queue id, e.g. 420 for ranked solo.
    pub queue: Option<i32>,
    /// Offset into the history, newest first (server default 0).
    pub start: Option<u32>,
    /// Number of ids, 0..=100 (server default 20).
    pub count: Option<u32>,
    /// Epoch seconds; only matches after this time. Riot only accepts values
    /// after June 16th, 2021.
    pub start_time: Option<i64>,
    /// Epoch seconds; only matches before this time.
    pub end_time: Option<i64>,
    /// Match type filter.
    pub kind: Option<MatchType>,
}

impl MatchQuery {
    fn to_query(self) -> Vec<(&'static str, String)> {
        let mut query = Vec::new();
        if let Some(v) = self.start_time {
            query.push(("startTime", v.to_string()));
        }
        if let Some(v) = self.end_time {
            query.push(("endTime", v.to_string()));
        }
        if let Some(v) = self.queue {
            query.push(("queue", v.to_string()));
        }
        if let Some(v) = self.kind {
            query.push(("type", v.as_str().to_owned()));
        }
        if let Some(v) = self.start {
            query.push(("start", v.to_string()));
        }
        if let Some(v) = self.count {
            query.push(("count", v.to_string()));
        }
        query
    }
}

/// Riot Web API client.
///
/// Cheap to clone; clones share the HTTP connection pool and the rate
/// limiter, so one key's limits are respected across all of them.
#[derive(Clone)]
pub struct RiotApi {
    http: reqwest::Client,
    key: HeaderValue,
    platform: Platform,
    base_url: Option<Url>,
    limiter: Arc<RateLimiter>,
    max_retries: u32,
    backoff: Duration,
}

impl fmt::Debug for RiotApi {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RiotApi")
            .field("platform", &self.platform)
            .field("base_url", &self.base_url)
            .field("max_retries", &self.max_retries)
            .finish_non_exhaustive()
    }
}

impl RiotApi {
    /// Creates a client for `platform` using the API key `key`.
    ///
    /// Fails with [`Error::InvalidKey`] if the key cannot be sent as a header,
    /// or [`Error::Transport`] if the HTTP client cannot be built.
    pub fn new(key: &str, platform: Platform) -> Result<Self> {
        let mut key = HeaderValue::from_str(key.trim()).map_err(|_| Error::InvalidKey)?;
        key.set_sensitive(true);
        let http = reqwest::Client::builder()
            .timeout(REQUEST_TIMEOUT)
            .user_agent(concat!("Riftlight/", env!("CARGO_PKG_VERSION")))
            .build()?;
        Ok(RiotApi {
            http,
            key,
            platform,
            base_url: None,
            limiter: Arc::new(RateLimiter::new()),
            max_retries: DEFAULT_MAX_RETRIES,
            backoff: DEFAULT_BACKOFF,
        })
    }

    /// Sends every request to `base_url` instead of the Riot hosts. The
    /// endpoint path is appended to it. Meant for tests and proxies; rate
    /// limit keys still use the Riot host the request would have gone to.
    pub fn with_base_url(mut self, base_url: Url) -> Self {
        self.base_url = Some(base_url);
        self
    }

    /// Sets how often a request is retried after 429 or 5xx responses.
    pub fn with_max_retries(mut self, max_retries: u32) -> Self {
        self.max_retries = max_retries;
        self
    }

    /// Sets the first backoff after a 5xx response. It doubles per retry.
    pub fn with_backoff(mut self, backoff: Duration) -> Self {
        self.backoff = backoff;
        self
    }

    /// The platform this client was created for.
    pub fn platform(&self) -> Platform {
        self.platform
    }

    /// The shared rate limiter.
    pub fn limiter(&self) -> &Arc<RateLimiter> {
        &self.limiter
    }

    fn platform_route(&self) -> Route {
        Route::Platform(self.platform)
    }

    fn match_route(&self) -> Route {
        Route::Region(self.platform.region())
    }

    fn account_route(&self) -> Route {
        Route::Region(self.platform.account_region())
    }

    /// Builds the request URL. Each path segment is percent-encoded, so a
    /// Riot ID with spaces, `#`, `/` or non-ASCII characters stays one segment.
    fn url(&self, route: Route, segments: &[&str], query: &[(&str, String)]) -> Result<Url> {
        let mut url = match &self.base_url {
            Some(base) => base.clone(),
            None => Url::parse(&route.base_url()).map_err(|e| Error::InvalidUrl(e.to_string()))?,
        };
        if url.cannot_be_a_base() {
            return Err(Error::InvalidUrl(format!("{url} cannot be a base URL")));
        }
        if let Ok(mut path) = url.path_segments_mut() {
            path.pop_if_empty().extend(segments);
        }
        if !query.is_empty() {
            url.query_pairs_mut()
                .extend_pairs(query.iter().map(|(k, v)| (*k, v.as_str())));
        }
        Ok(url)
    }

    /// account-v1: looks up an account by Riot ID (`gameName#tagLine`).
    /// `tag_line` is given without the `#`.
    pub async fn account_by_riot_id(&self, game_name: &str, tag_line: &str) -> Result<AccountDto> {
        let (game_name, tag_line) = (game_name.trim(), tag_line.trim());
        // An empty part would change the path, and `.`/`..` are dropped by URL
        // normalization. None of these are valid Riot IDs.
        if [game_name, tag_line]
            .iter()
            .any(|s| s.is_empty() || *s == "." || *s == "..")
        {
            return Err(Error::NotFound);
        }
        let route = self.account_route();
        let url = self.url(
            route,
            &[
                "riot",
                "account",
                "v1",
                "accounts",
                "by-riot-id",
                game_name,
                tag_line,
            ],
            &[],
        )?;
        self.get_json(route, "account-v1.getByRiotId", url).await
    }

    /// account-v1: looks up an account by PUUID.
    pub async fn account_by_puuid(&self, puuid: &str) -> Result<AccountDto> {
        let route = self.account_route();
        let url = self.url(
            route,
            &["riot", "account", "v1", "accounts", "by-puuid", puuid],
            &[],
        )?;
        self.get_json(route, "account-v1.getByPuuid", url).await
    }

    /// summoner-v4: summoner level and icon by PUUID.
    pub async fn summoner_by_puuid(&self, puuid: &str) -> Result<SummonerDto> {
        let route = self.platform_route();
        let url = self.url(
            route,
            &["lol", "summoner", "v4", "summoners", "by-puuid", puuid],
            &[],
        )?;
        self.get_json(route, "summoner-v4.getByPUUID", url).await
    }

    /// league-v4: every ranked queue entry of a player.
    pub async fn league_entries_by_puuid(&self, puuid: &str) -> Result<Vec<LeagueEntryDto>> {
        let route = self.platform_route();
        let url = self.url(
            route,
            &["lol", "league", "v4", "entries", "by-puuid", puuid],
            &[],
        )?;
        self.get_json(route, "league-v4.getLeagueEntriesByPUUID", url)
            .await
    }

    /// league-v4: the full Challenger, Grandmaster or Master ladder of a queue.
    pub async fn apex_league(&self, queue: RankedQueue, tier: ApexTier) -> Result<LeagueListDto> {
        let route = self.platform_route();
        let url = self.url(
            route,
            &[
                "lol",
                "league",
                "v4",
                tier.path_segment(),
                "by-queue",
                queue.as_str(),
            ],
            &[],
        )?;
        self.get_json(route, tier.method(), url).await
    }

    /// league-v4: one page (1-based) of entries in a tier and division.
    /// An empty list means the page is past the end.
    pub async fn league_entries(
        &self,
        queue: RankedQueue,
        tier: Tier,
        division: Division,
        page: u32,
    ) -> Result<Vec<LeagueEntryDto>> {
        let route = self.platform_route();
        let url = self.url(
            route,
            &[
                "lol",
                "league",
                "v4",
                "entries",
                queue.as_str(),
                tier.as_str(),
                division.as_str(),
            ],
            &[("page", page.max(1).to_string())],
        )?;
        self.get_json(route, "league-v4.getLeagueEntries", url)
            .await
    }

    /// match-v5: match ids of a player, newest first.
    pub async fn match_ids_by_puuid(&self, puuid: &str, query: MatchQuery) -> Result<Vec<String>> {
        let route = self.match_route();
        let url = self.url(
            route,
            &["lol", "match", "v5", "matches", "by-puuid", puuid, "ids"],
            &query.to_query(),
        )?;
        self.get_json(route, "match-v5.getMatchIdsByPUUID", url)
            .await
    }

    /// match-v5: a finished match.
    pub async fn match_by_id(&self, match_id: &str) -> Result<MatchDto> {
        let route = self.match_route();
        let url = self.url(route, &["lol", "match", "v5", "matches", match_id], &[])?;
        self.get_json(route, "match-v5.getMatch", url).await
    }

    /// match-v5: the minute-by-minute timeline of a finished match.
    pub async fn timeline_by_id(&self, match_id: &str) -> Result<TimelineDto> {
        let route = self.match_route();
        let url = self.url(
            route,
            &["lol", "match", "v5", "matches", match_id, "timeline"],
            &[],
        )?;
        self.get_json(route, "match-v5.getTimeline", url).await
    }

    /// spectator-v5: the game a player is in, or `None` when not in a game.
    pub async fn active_game_by_puuid(&self, puuid: &str) -> Result<Option<CurrentGameInfo>> {
        let route = self.platform_route();
        let url = self.url(
            route,
            &[
                "lol",
                "spectator",
                "v5",
                "active-games",
                "by-summoner",
                puuid,
            ],
            &[],
        )?;
        match self
            .get_json(route, "spectator-v5.getCurrentGameInfoByPuuid", url)
            .await
        {
            Ok(game) => Ok(Some(game)),
            Err(Error::NotFound) => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// champion-mastery-v4: the `count` highest mastery champions.
    pub async fn top_masteries_by_puuid(
        &self,
        puuid: &str,
        count: u32,
    ) -> Result<Vec<ChampionMasteryDto>> {
        let route = self.platform_route();
        let url = self.url(
            route,
            &[
                "lol",
                "champion-mastery",
                "v4",
                "champion-masteries",
                "by-puuid",
                puuid,
                "top",
            ],
            &[("count", count.to_string())],
        )?;
        self.get_json(
            route,
            "champion-mastery-v4.getTopChampionMasteriesByPUUID",
            url,
        )
        .await
    }

    async fn get_json<T: DeserializeOwned>(
        &self,
        route: Route,
        endpoint: &'static str,
        url: Url,
    ) -> Result<T> {
        let body = self.fetch(route, endpoint, url).await?;
        serde_json::from_slice(&body).map_err(|source| Error::Decode { endpoint, source })
    }

    /// Sends a GET through the rate limiter, retrying 429 and 5xx responses.
    async fn fetch(&self, route: Route, endpoint: &'static str, url: Url) -> Result<Vec<u8>> {
        let app_key = route.host();
        let method_key = format!("{app_key}/{endpoint}");
        let mut attempt = 0;
        loop {
            self.limiter.acquire(app_key, &method_key).await;
            tracing::debug!(%url, endpoint, attempt, "riot api request");
            let response = self
                .http
                .get(url.clone())
                .header("X-Riot-Token", self.key.clone())
                .send()
                .await?;
            let status = response.status();
            let headers = response.headers();
            self.apply_rate_headers(app_key, &method_key, headers);

            if status.is_success() {
                return Ok(response.bytes().await?.to_vec());
            }
            match status {
                StatusCode::UNAUTHORIZED => return Err(Error::Unauthorized),
                StatusCode::FORBIDDEN => return Err(Error::Forbidden { endpoint }),
                StatusCode::NOT_FOUND => return Err(Error::NotFound),
                StatusCode::TOO_MANY_REQUESTS => {
                    let retry_after = retry_after(headers);
                    let limit_type = header_str(headers, "X-Rate-Limit-Type");
                    tracing::warn!(endpoint, ?retry_after, limit_type, "riot api 429");
                    // Application limits block every method on this host;
                    // method and service limits only this endpoint.
                    let blocked = if limit_type == Some("application") {
                        app_key
                    } else {
                        method_key.as_str()
                    };
                    self.limiter.block(blocked, retry_after);
                    if attempt >= self.max_retries {
                        return Err(Error::RateLimited { retry_after });
                    }
                }
                s if s.is_server_error() => {
                    if attempt >= self.max_retries {
                        return Err(http_error(status, response).await);
                    }
                    let backoff = self.backoff.saturating_mul(1 << attempt.min(16));
                    tracing::warn!(endpoint, %status, ?backoff, "riot api server error, retrying");
                    tokio::time::sleep(backoff).await;
                }
                _ => return Err(http_error(status, response).await),
            }
            attempt += 1;
        }
    }

    fn apply_rate_headers(&self, app_key: &str, method_key: &str, headers: &HeaderMap) {
        if let Some(limits) = header_str(headers, "X-App-Rate-Limit") {
            self.limiter.update(
                app_key,
                limits,
                header_str(headers, "X-App-Rate-Limit-Count"),
            );
        }
        if let Some(limits) = header_str(headers, "X-Method-Rate-Limit") {
            self.limiter.update(
                method_key,
                limits,
                header_str(headers, "X-Method-Rate-Limit-Count"),
            );
        }
    }
}

fn header_str<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers.get(name).and_then(|v| v.to_str().ok())
}

/// `Retry-After` in seconds, or 1s when missing or not a number.
fn retry_after(headers: &HeaderMap) -> Duration {
    header_str(headers, "Retry-After")
        .and_then(|v| v.trim().parse::<u64>().ok())
        .map_or(DEFAULT_RETRY_AFTER, Duration::from_secs)
}

async fn http_error(status: StatusCode, response: reqwest::Response) -> Error {
    let mut body = response.text().await.unwrap_or_default();
    if body.len() > MAX_ERROR_BODY {
        let mut end = MAX_ERROR_BODY;
        while !body.is_char_boundary(end) {
            end -= 1;
        }
        body.truncate(end);
    }
    Error::Http {
        status: status.as_u16(),
        body,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::routing::Region;

    fn api(platform: Platform) -> RiotApi {
        RiotApi::new("RGAPI-test", platform).expect("client")
    }

    #[test]
    fn riot_id_segments_are_percent_encoded() {
        let api = api(Platform::Euw1);
        let url = api
            .url(
                Route::Region(Region::Europe),
                &[
                    "riot",
                    "account",
                    "v1",
                    "accounts",
                    "by-riot-id",
                    "Ünïcode Name/?#%",
                    "EUW",
                ],
                &[],
            )
            .expect("url");
        assert_eq!(
            url.as_str(),
            "https://europe.api.riotgames.com/riot/account/v1/accounts/by-riot-id/\
             %C3%9Cn%C3%AFcode%20Name%2F%3F%23%25/EUW"
        );
    }

    #[test]
    fn match_query_serializes_only_set_fields() {
        let api = api(Platform::Na1);
        let query = MatchQuery {
            queue: Some(420),
            start: Some(0),
            count: Some(100),
            start_time: Some(1_700_000_000),
            end_time: None,
            kind: Some(MatchType::Ranked),
        };
        let url = api
            .url(
                Route::Region(Region::Americas),
                &["lol", "match", "v5", "matches", "by-puuid", "abc", "ids"],
                &query.to_query(),
            )
            .expect("url");
        assert_eq!(
            url.as_str(),
            "https://americas.api.riotgames.com/lol/match/v5/matches/by-puuid/abc/ids\
             ?startTime=1700000000&queue=420&type=ranked&start=0&count=100"
        );
        let empty = api
            .url(
                Route::Region(Region::Americas),
                &["x"],
                &MatchQuery::default().to_query(),
            )
            .expect("url");
        assert_eq!(empty.as_str(), "https://americas.api.riotgames.com/x");
    }

    #[test]
    fn base_url_override_keeps_prefix() {
        let base = Url::parse("http://127.0.0.1:9000/proxy/").expect("url");
        let api = api(Platform::Kr).with_base_url(base);
        let url = api
            .url(Route::Platform(Platform::Kr), &["lol", "x"], &[])
            .expect("url");
        assert_eq!(url.as_str(), "http://127.0.0.1:9000/proxy/lol/x");
    }

    #[test]
    fn routes_per_endpoint_family() {
        let oce = api(Platform::Oc1);
        assert_eq!(oce.platform_route().host(), "oc1");
        assert_eq!(oce.match_route().host(), "sea");
        assert_eq!(oce.account_route().host(), "asia");
        let me = api(Platform::Me1);
        assert_eq!(me.match_route().host(), "europe");
        assert_eq!(me.account_route().host(), "europe");
    }

    #[test]
    fn invalid_key_is_rejected() {
        assert!(matches!(
            RiotApi::new("bad\nkey", Platform::Na1),
            Err(Error::InvalidKey)
        ));
    }

    #[test]
    fn debug_hides_key() {
        let text = format!("{:?}", api(Platform::Na1));
        assert!(!text.contains("RGAPI"));
    }

    #[test]
    fn retry_after_parsing() {
        let mut headers = HeaderMap::new();
        assert_eq!(retry_after(&headers), Duration::from_secs(1));
        headers.insert("Retry-After", HeaderValue::from_static("7"));
        assert_eq!(retry_after(&headers), Duration::from_secs(7));
        headers.insert(
            "Retry-After",
            HeaderValue::from_static("Wed, 21 Oct 2015 07:28:00 GMT"),
        );
        assert_eq!(retry_after(&headers), Duration::from_secs(1));
    }
}
