//! In-memory TTL cache that runs one fetch per key at a time and shares its
//! result with the callers waiting for it.

use std::collections::HashMap;
use std::future::Future;
use std::hash::Hash;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

type Slot<V, E> = Arc<tokio::sync::Mutex<Option<(Instant, Result<V, E>)>>>;

/// Each key has its own async lock. A caller that finds no usable result
/// fetches while holding the lock. Callers that queued on the lock during a
/// fetch get that fetch's result, error included, so N concurrent callers
/// cause one request. Later callers reuse a success for `ttl` and an error
/// for `error_ttl`.
pub(crate) struct TtlCache<K, V, E> {
    ttl: Duration,
    error_ttl: Duration,
    slots: Mutex<HashMap<K, Slot<V, E>>>,
}

impl<K: Eq + Hash + Clone, V: Clone, E: Clone> TtlCache<K, V, E> {
    pub fn new(ttl: Duration, error_ttl: Duration) -> Self {
        Self {
            ttl,
            error_ttl,
            slots: Mutex::new(HashMap::new()),
        }
    }

    pub async fn get_or_fetch<F, Fut>(&self, key: K, fetch: F) -> Result<V, E>
    where
        F: FnOnce() -> Fut,
        Fut: Future<Output = Result<V, E>>,
    {
        self.get_or_fetch_at(key, Instant::now, fetch).await
    }

    /// Like [`Self::get_or_fetch`] with an injected clock, for tests. A
    /// result stored at or after the time this call started counts as
    /// fresh, so a clock that does not move between two calls makes the
    /// second one reuse the first one's result.
    pub async fn get_or_fetch_at<F, Fut>(
        &self,
        key: K,
        now: impl Fn() -> Instant,
        fetch: F,
    ) -> Result<V, E>
    where
        F: FnOnce() -> Fut,
        Fut: Future<Output = Result<V, E>>,
    {
        let slot = {
            let mut slots = self.slots.lock().unwrap_or_else(|e| e.into_inner());
            slots.entry(key).or_default().clone()
        };
        let arrived = now();
        let mut entry = slot.lock().await;
        if let Some((at, result)) = entry.as_ref() {
            let ttl = if result.is_ok() {
                self.ttl
            } else {
                self.error_ttl
            };
            if *at >= arrived || now().saturating_duration_since(*at) < ttl {
                return result.clone();
            }
        }
        let result = fetch().await;
        *entry = Some((now(), result.clone()));
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[tokio::test]
    async fn expires_after_ttl() {
        let cache: TtlCache<u8, u32, ()> = TtlCache::new(Duration::from_secs(7200), Duration::ZERO);
        let calls = AtomicUsize::new(0);
        let start = Instant::now();
        let fetch = || async { Ok::<_, ()>(calls.fetch_add(1, Ordering::SeqCst) as u32) };
        assert_eq!(cache.get_or_fetch_at(1, || start, fetch).await, Ok(0));
        let fetch = || async { Ok::<_, ()>(calls.fetch_add(1, Ordering::SeqCst) as u32) };
        let later = start + Duration::from_secs(7199);
        assert_eq!(cache.get_or_fetch_at(1, || later, fetch).await, Ok(0));
        let fetch = || async { Ok::<_, ()>(calls.fetch_add(1, Ordering::SeqCst) as u32) };
        let expired = start + Duration::from_secs(7200);
        assert_eq!(cache.get_or_fetch_at(1, || expired, fetch).await, Ok(1));
        assert_eq!(calls.load(Ordering::SeqCst), 2);
    }

    #[tokio::test]
    async fn errors_without_backoff_are_refetched_and_keys_are_separate() {
        let cache: TtlCache<u8, u32, &str> = TtlCache::new(Duration::from_secs(60), Duration::ZERO);
        assert_eq!(
            cache
                .get_or_fetch(1, || async { Err::<u32, _>("down") })
                .await,
            Err("down")
        );
        assert_eq!(cache.get_or_fetch(1, || async { Ok(5) }).await, Ok(5));
        assert_eq!(cache.get_or_fetch(2, || async { Ok(6) }).await, Ok(6));
        assert_eq!(cache.get_or_fetch(1, || async { Ok(7) }).await, Ok(5));
    }

    #[tokio::test]
    async fn errors_are_reused_for_the_backoff() {
        let cache: TtlCache<u8, u32, &str> =
            TtlCache::new(Duration::from_secs(7200), Duration::from_secs(120));
        let start = Instant::now();
        let at = |secs| start + Duration::from_secs(secs);
        let down = || async { Err::<u32, _>("down") };
        assert_eq!(cache.get_or_fetch_at(1, || at(0), down).await, Err("down"));
        // Within the backoff the error is returned without fetching.
        let up = || async { Ok(5) };
        assert_eq!(cache.get_or_fetch_at(1, || at(119), up).await, Err("down"));
        // After it the next call fetches again.
        assert_eq!(cache.get_or_fetch_at(1, || at(120), up).await, Ok(5));
        assert_eq!(cache.get_or_fetch_at(1, || at(3600), down).await, Ok(5));
    }

    #[tokio::test]
    async fn waiters_share_one_failed_fetch() {
        let cache: Arc<TtlCache<u8, u32, &str>> =
            Arc::new(TtlCache::new(Duration::from_secs(60), Duration::ZERO));
        let calls = Arc::new(AtomicUsize::new(0));
        let tasks: Vec<_> = (0..5)
            .map(|_| {
                let (cache, calls) = (cache.clone(), calls.clone());
                tokio::spawn(async move {
                    cache
                        .get_or_fetch(1, || async {
                            calls.fetch_add(1, Ordering::SeqCst);
                            tokio::time::sleep(Duration::from_millis(50)).await;
                            Err::<u32, _>("down")
                        })
                        .await
                })
            })
            .collect();
        for task in tasks {
            assert_eq!(task.await.expect("join"), Err("down"));
        }
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        // A call after the failure, with no backoff, fetches again.
        let retry = cache.get_or_fetch(1, || async { Ok(3) }).await;
        assert_eq!(retry, Ok(3));
    }
}
