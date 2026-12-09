use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};

use crate::core::security::es256_jwt::PublishedKey;

pub const KEY_CACHE_LIFETIME: Duration = Duration::from_secs(24 * 60 * 60);
pub const MIN_REFETCH_INTERVAL: Duration = Duration::from_secs(60);

#[derive(Clone, Default)]
pub struct AccountsKeyCache {
    cached_keys: Arc<RwLock<Option<CachedKeys>>>,
}

#[derive(Clone)]
struct CachedKeys {
    fetched_at: Instant,
    published_keys: Vec<PublishedKey>,
}

impl AccountsKeyCache {
    pub fn fresh_keys(&self, now: Instant) -> Option<Vec<PublishedKey>> {
        self.read()
            .filter(|cached_keys| now.duration_since(cached_keys.fetched_at) < KEY_CACHE_LIFETIME)
            .map(|cached_keys| cached_keys.published_keys)
    }

    pub fn may_refetch(&self, now: Instant) -> bool {
        self.read().is_none_or(|cached_keys| {
            now.duration_since(cached_keys.fetched_at) >= MIN_REFETCH_INTERVAL
        })
    }

    pub fn store(&self, published_keys: Vec<PublishedKey>, now: Instant) {
        let mut cached_keys = self
            .cached_keys
            .write()
            .unwrap_or_else(|poisoned_lock| poisoned_lock.into_inner());
        *cached_keys = Some(CachedKeys {
            fetched_at: now,
            published_keys,
        });
    }

    fn read(&self) -> Option<CachedKeys> {
        self.cached_keys
            .read()
            .unwrap_or_else(|poisoned_lock| poisoned_lock.into_inner())
            .clone()
    }
}

#[cfg(test)]
mod tests {
    use p256::ecdsa::SigningKey;

    use super::*;

    fn published_key() -> PublishedKey {
        PublishedKey {
            key_id: String::from("k1"),
            verifying_key: *SigningKey::from_slice(&[7; 32])
                .expect("a constant scalar is a valid key")
                .verifying_key(),
        }
    }

    #[test]
    fn keeps_keys_for_a_day_then_asks_for_new_ones() {
        let key_cache = AccountsKeyCache::default();
        let fetched_at = Instant::now();
        assert!(key_cache.fresh_keys(fetched_at).is_none());

        key_cache.store(vec![published_key()], fetched_at);

        assert_eq!(
            key_cache
                .fresh_keys(fetched_at + KEY_CACHE_LIFETIME - Duration::from_secs(1))
                .map(|published_keys| published_keys.len()),
            Some(1)
        );
        assert!(
            key_cache
                .fresh_keys(fetched_at + KEY_CACHE_LIFETIME)
                .is_none()
        );
    }

    #[test]
    fn refetches_at_most_once_a_minute() {
        let key_cache = AccountsKeyCache::default();
        let fetched_at = Instant::now();
        assert!(key_cache.may_refetch(fetched_at));

        key_cache.store(vec![published_key()], fetched_at);

        assert!(!key_cache.may_refetch(fetched_at + Duration::from_secs(59)));
        assert!(key_cache.may_refetch(fetched_at + MIN_REFETCH_INTERVAL));
    }
}
