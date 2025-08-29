use dashmap::DashMap;
use std::time::{Duration, Instant};

#[derive(Clone, Debug)]
pub struct CachedEntry {
    pub data: Vec<u8>,
    pub expires_at: Instant,
}

#[derive(Clone)]
pub struct Cache {
    inner: DashMap<String, CachedEntry>,
    capacity: usize,
}

impl Cache {
    pub fn new(capacity: usize) -> Self {
        Self { inner: DashMap::new(), capacity }
    }

    /// Return configured capacity (used for logging/metrics)
    pub fn capacity(&self) -> usize {
        self.capacity
    }

    pub fn get(&self, key: &str) -> Option<Vec<u8>> {
        if let Some(v) = self.inner.get(key) {
            if v.expires_at > Instant::now() {
                return Some(v.data.clone());
            } else {
                // expired
                self.inner.remove(key);
            }
        }
        None
    }

    pub fn insert(&self, key: String, data: Vec<u8>, ttl: Duration) {
        let expires_at = Instant::now() + ttl;
        self.inner.insert(key, CachedEntry { data, expires_at });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn cache_insert_get() {
        let c = Cache::new(10);
        c.insert("a".to_string(), vec![1,2,3], Duration::from_secs(1));
        let v = c.get("a");
        assert!(v.is_some());
    }
}
