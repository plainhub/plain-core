use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeSet, HashMap},
    sync::{Arc, LazyLock, Mutex, Weak},
};

pub const REPLAY_WINDOW_MS: u64 = 60_000;
const LIMIT: usize = 262_144;

#[derive(Default)]
pub struct ReplayCache(Mutex<Requests>);

#[derive(Default)]
struct Requests {
    latest: i64,
    entries: BTreeSet<(i64, [u8; 32])>,
}

impl ReplayCache {
    pub(crate) fn shared(path: Option<&str>) -> Arc<Self> {
        static CACHES: LazyLock<Mutex<HashMap<String, Weak<ReplayCache>>>> =
            LazyLock::new(Default::default);
        let Some(path) = path.filter(|path| !path.is_empty()) else {
            return Arc::default();
        };
        let mut caches = CACHES.lock().unwrap();
        if let Some(cache) = caches.get(path).and_then(Weak::upgrade) {
            return cache;
        }
        caches.retain(|_, cache| cache.strong_count() > 0);
        let cache = Arc::default();
        caches.insert(path.to_owned(), Arc::downgrade(&cache));
        cache
    }

    pub fn admit(&self, scope: &str, client: &str, timestamp: i64, nonce: &[u8], now: i64) -> bool {
        if client.is_empty() || client.len() > 256 || nonce.is_empty() || nonce.len() > 256 {
            return false;
        }
        let mut digest = Sha256::new();
        for part in [scope.as_bytes(), client.as_bytes(), nonce] {
            digest.update((part.len() as u64).to_be_bytes());
            digest.update(part);
        }
        let key = (timestamp, digest.finalize().into());
        let Ok(mut requests) = self.0.lock() else {
            return false;
        };
        let now = now.max(requests.latest);
        if now.abs_diff(timestamp) > REPLAY_WINDOW_MS {
            return false;
        }
        requests.latest = now;
        let oldest = now.saturating_sub(REPLAY_WINDOW_MS as i64);
        while requests
            .entries
            .first()
            .is_some_and(|(time, _)| *time < oldest)
        {
            requests.entries.pop_first();
        }
        requests.entries.len() < LIMIT && requests.entries.insert(key)
    }
}

#[cfg(test)]
#[path = "../../../../tests/plain-rs/unit/infrastructure/transport/replay.rs"]
mod tests;
