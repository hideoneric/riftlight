//! Client-side rate limiter that mirrors Riot's limits.
//!
//! Riot enforces several fixed windows per scope. Each window starts with the
//! first request after the previous one expired and holds at most `limit`
//! requests for `duration`. Two scopes apply to every request:
//!
//! - the application scope, shared by every method on one routing value
//!   (`X-App-Rate-Limit: 20:1,100:120`), and
//! - the method scope, one per endpoint on one routing value
//!   (`X-Method-Rate-Limit: 2000:10`).
//!
//! The matching `-Count` headers (`1:1,1:120`) report how many requests the
//! server counted in each window. [`RateLimiter::acquire`] waits until every
//! window of both scopes has a free slot, then counts the request in all of
//! them. Time comes from `tokio::time`, so tests can pause and advance it.

use std::collections::HashMap;
use std::time::Duration;

use parking_lot::Mutex;
use tokio::time::Instant;

/// Application limits of a development key, used until the first response
/// reports the real ones: 20 requests per second and 100 per two minutes.
pub const DEFAULT_APP_LIMITS: [(u32, Duration); 2] = [
    (20, Duration::from_secs(1)),
    (100, Duration::from_secs(120)),
];

/// Extra wait after a window ends before it counts as reset. The local window
/// starts when the request is sent, the server's when it arrives, so without
/// a margin the local reset would run ahead of the server's by the latency.
pub const WINDOW_SLACK: Duration = Duration::from_millis(100);

/// Parses a rate limit header such as `"20:1,100:120"` into `(count, window)`
/// pairs. Works for both the limit and the `-Count` headers. Malformed entries
/// are skipped.
pub fn parse_rate_header(value: &str) -> Vec<(u32, Duration)> {
    value
        .split(',')
        .filter_map(|part| {
            let (count, secs) = part.trim().split_once(':')?;
            let count = count.trim().parse::<u32>().ok()?;
            let secs = secs.trim().parse::<u64>().ok()?;
            (secs > 0).then(|| (count, Duration::from_secs(secs)))
        })
        .collect()
}

#[derive(Debug, Clone)]
struct Window {
    limit: u32,
    duration: Duration,
    count: u32,
    /// When the current window started; `None` while it is idle.
    start: Option<Instant>,
}

impl Window {
    fn new(limit: u32, duration: Duration) -> Self {
        Window {
            limit,
            duration,
            count: 0,
            start: None,
        }
    }

    fn reset_at(&self, start: Instant) -> Instant {
        start + self.duration + WINDOW_SLACK
    }

    /// Clears the window if it has expired.
    fn refresh(&mut self, now: Instant) {
        if let Some(start) = self.start
            && now >= self.reset_at(start)
        {
            self.start = None;
            self.count = 0;
        }
    }

    /// When a slot frees up, or `None` if one is free now.
    fn wait_until(&self) -> Option<Instant> {
        if self.count < self.limit {
            return None;
        }
        // A full window has a start unless the limit is zero. Riot never
        // sends a zero limit, so treat that case as free rather than stall.
        Some(self.reset_at(self.start?))
    }
}

#[derive(Debug, Default)]
struct Scope {
    windows: Vec<Window>,
    blocked_until: Option<Instant>,
}

impl Scope {
    fn with_limits(limits: &[(u32, Duration)]) -> Self {
        Scope {
            windows: limits.iter().map(|&(l, d)| Window::new(l, d)).collect(),
            blocked_until: None,
        }
    }

    fn wait_until(&mut self, now: Instant) -> Option<Instant> {
        let mut wait = self.blocked_until.filter(|&t| t > now);
        for window in &mut self.windows {
            window.refresh(now);
            wait = wait.max(window.wait_until());
        }
        wait
    }

    fn record(&mut self, now: Instant) {
        for window in &mut self.windows {
            window.start.get_or_insert(now);
            window.count += 1;
        }
    }
}

/// Rate limiter keyed by scope name.
///
/// Keys are free-form strings. [`RiotApi`](crate::RiotApi) uses the host label
/// (`"na1"`) for the application scope and `"na1/match-v5.getMatch"` for the
/// method scope. A new application scope starts with [`DEFAULT_APP_LIMITS`],
/// a new method scope with no limits until the server reports them.
#[derive(Debug, Default)]
pub struct RateLimiter {
    scopes: Mutex<HashMap<String, Scope>>,
}

impl RateLimiter {
    /// Creates an empty limiter.
    pub fn new() -> Self {
        Self::default()
    }

    /// Waits until both scopes have a free slot in every window, then counts
    /// one request against each of them.
    pub async fn acquire(&self, app_key: &str, method_key: &str) {
        loop {
            match self.try_acquire(app_key, method_key, Instant::now()) {
                None => return,
                Some(until) => {
                    tracing::debug!(app_key, method_key, wait = ?(until - Instant::now()), "rate limit wait");
                    tokio::time::sleep_until(until).await;
                }
            }
        }
    }

    /// Counts a request if possible, otherwise returns when to try again.
    fn try_acquire(&self, app_key: &str, method_key: &str, now: Instant) -> Option<Instant> {
        let mut scopes = self.scopes.lock();
        let app_wait = scopes
            .entry(app_key.to_owned())
            .or_insert_with(|| Scope::with_limits(&DEFAULT_APP_LIMITS))
            .wait_until(now);
        let method_wait = scopes
            .entry(method_key.to_owned())
            .or_default()
            .wait_until(now);
        let wait = app_wait.max(method_wait);
        if wait.is_none() {
            for key in [app_key, method_key] {
                if let Some(scope) = scopes.get_mut(key) {
                    scope.record(now);
                }
            }
        }
        wait
    }

    /// Applies a limit header and its count header to a scope.
    ///
    /// Windows are matched by duration. A window keeps its local start and
    /// takes the larger of the local and server counts, because requests
    /// still in flight are counted locally but not yet by the server.
    pub fn update(&self, key: &str, limits: &str, counts: Option<&str>) {
        let limits = parse_rate_header(limits);
        if limits.is_empty() {
            return;
        }
        let counts = counts.map(parse_rate_header).unwrap_or_default();
        let now = Instant::now();
        let mut scopes = self.scopes.lock();
        let scope = scopes.entry(key.to_owned()).or_default();
        let windows = limits
            .into_iter()
            .map(|(limit, duration)| {
                let mut window = scope
                    .windows
                    .iter()
                    .find(|w| w.duration == duration)
                    .cloned()
                    .unwrap_or_else(|| Window::new(limit, duration));
                window.limit = limit;
                window.refresh(now);
                let server_count = counts
                    .iter()
                    .find(|(_, d)| *d == duration)
                    .map_or(0, |(c, _)| *c);
                if server_count > window.count {
                    window.count = server_count;
                    window.start.get_or_insert(now);
                }
                window
            })
            .collect();
        scope.windows = windows;
    }

    /// Blocks a scope for `duration`, used after a 429 response.
    pub fn block(&self, key: &str, duration: Duration) {
        let until = Instant::now() + duration;
        let mut scopes = self.scopes.lock();
        let scope = scopes.entry(key.to_owned()).or_default();
        scope.blocked_until = scope.blocked_until.max(Some(until));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const APP: &str = "na1";
    const METHOD: &str = "na1/match-v5.getMatch";

    #[test]
    fn parses_headers() {
        assert_eq!(
            parse_rate_header("20:1,100:120"),
            vec![
                (20, Duration::from_secs(1)),
                (100, Duration::from_secs(120))
            ]
        );
        assert_eq!(
            parse_rate_header(" 1:1, 1:120 "),
            vec![(1, Duration::from_secs(1)), (1, Duration::from_secs(120))]
        );
        assert_eq!(
            parse_rate_header("x:1,5:0,7:10,"),
            vec![(7, Duration::from_secs(10))]
        );
        assert!(parse_rate_header("").is_empty());
    }

    #[tokio::test(start_paused = true)]
    async fn default_app_limit_allows_twenty_per_second() {
        let limiter = RateLimiter::new();
        let t0 = Instant::now();
        for _ in 0..20 {
            limiter.acquire(APP, METHOD).await;
        }
        assert_eq!(Instant::now(), t0, "first 20 requests do not wait");
        limiter.acquire(APP, METHOD).await;
        assert_eq!(
            Instant::now() - t0,
            Duration::from_secs(1) + WINDOW_SLACK,
            "21st waits for the 1s window"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn long_window_blocks_after_short_windows_reset() {
        let limiter = RateLimiter::new();
        limiter.update(APP, "3:1,5:10", None);
        let t0 = Instant::now();
        for _ in 0..5 {
            limiter.acquire(APP, METHOD).await;
        }
        // 3 in the first second, 2 more after the 1s window resets.
        assert_eq!(Instant::now() - t0, Duration::from_secs(1) + WINDOW_SLACK);
        limiter.acquire(APP, METHOD).await;
        assert_eq!(Instant::now() - t0, Duration::from_secs(10) + WINDOW_SLACK);
    }

    #[tokio::test(start_paused = true)]
    async fn method_scope_is_separate_per_key() {
        let limiter = RateLimiter::new();
        limiter.update(APP, "100:1", None);
        limiter.update(METHOD, "1:10", None);
        let t0 = Instant::now();
        limiter.acquire(APP, METHOD).await;
        // A different method on the same app scope is not held back.
        limiter
            .acquire(APP, "na1/league-v4.getChallengerLeague")
            .await;
        assert_eq!(Instant::now(), t0);
        limiter.acquire(APP, METHOD).await;
        assert_eq!(Instant::now() - t0, Duration::from_secs(10) + WINDOW_SLACK);
    }

    #[tokio::test(start_paused = true)]
    async fn server_counts_raise_local_counts() {
        let limiter = RateLimiter::new();
        // Another client already used 19 of 20 in this second.
        limiter.update(APP, "20:1,100:120", Some("19:1,19:120"));
        let t0 = Instant::now();
        limiter.acquire(APP, METHOD).await;
        assert_eq!(Instant::now(), t0);
        limiter.acquire(APP, METHOD).await;
        assert_eq!(Instant::now() - t0, Duration::from_secs(1) + WINDOW_SLACK);
    }

    #[tokio::test(start_paused = true)]
    async fn lower_server_count_keeps_local_count() {
        let limiter = RateLimiter::new();
        limiter.update(APP, "2:1", None);
        limiter.acquire(APP, METHOD).await;
        limiter.acquire(APP, METHOD).await;
        // A stale response reports only one request.
        limiter.update(APP, "2:1", Some("1:1"));
        let t0 = Instant::now();
        limiter.acquire(APP, METHOD).await;
        assert_eq!(Instant::now() - t0, Duration::from_secs(1) + WINDOW_SLACK);
    }

    #[tokio::test(start_paused = true)]
    async fn new_limits_replace_defaults() {
        let limiter = RateLimiter::new();
        limiter.acquire(APP, METHOD).await;
        // A production key reports larger limits.
        limiter.update(APP, "500:10,30000:600", Some("1:10,1:600"));
        let t0 = Instant::now();
        for _ in 0..499 {
            limiter.acquire(APP, METHOD).await;
        }
        assert_eq!(Instant::now(), t0);
        limiter.acquire(APP, METHOD).await;
        assert!(Instant::now() - t0 >= Duration::from_secs(10));
    }

    #[tokio::test(start_paused = true)]
    async fn block_delays_until_retry_after() {
        let limiter = RateLimiter::new();
        limiter.block(METHOD, Duration::from_secs(3));
        let t0 = Instant::now();
        limiter.acquire(APP, METHOD).await;
        assert_eq!(Instant::now() - t0, Duration::from_secs(3));
        // A shorter block does not shorten an existing one.
        limiter.block(APP, Duration::from_secs(5));
        limiter.block(APP, Duration::from_secs(1));
        limiter.acquire(APP, METHOD).await;
        assert_eq!(Instant::now() - t0, Duration::from_secs(8));
    }

    #[tokio::test(start_paused = true)]
    async fn concurrent_waiters_respect_limit() {
        let limiter = std::sync::Arc::new(RateLimiter::new());
        limiter.update(APP, "2:1", None);
        let t0 = Instant::now();
        let tasks: Vec<_> = (0..6)
            .map(|_| {
                let limiter = limiter.clone();
                tokio::spawn(async move {
                    limiter.acquire(APP, METHOD).await;
                    Instant::now() - t0
                })
            })
            .collect();
        let mut elapsed = Vec::new();
        for task in tasks {
            elapsed.push(task.await.expect("task"));
        }
        elapsed.sort();
        let step = Duration::from_secs(1) + WINDOW_SLACK;
        assert_eq!(
            elapsed,
            vec![
                Duration::ZERO,
                Duration::ZERO,
                step,
                step,
                step * 2,
                step * 2
            ]
        );
    }
}
