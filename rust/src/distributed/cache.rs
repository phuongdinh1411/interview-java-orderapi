//! Distributed cache sim: 500ms async propagation, 10s TTL.
//!
//! BUG 40: put/invalidate apply after a 500ms delay — no read-your-writes.
//! BUG 41: put and invalidate use the same delayed path, so an invalidate can
//! land out of order relative to a put.
//! BUG 49: get has no single-flight; concurrent misses all recompute (stampede).
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

const PROPAGATION_DELAY: Duration = Duration::from_millis(500);
const CACHE_TTL: Duration = Duration::from_secs(10);

struct Entry {
    value: String,
    stored_at: Instant,
}

pub struct DistributedCache {
    map: Mutex<HashMap<String, Entry>>,
}

impl DistributedCache {
    pub fn new() -> std::sync::Arc<Self> {
        std::sync::Arc::new(DistributedCache {
            map: Mutex::new(HashMap::new()),
        })
    }

    /// BUG 49: on miss, caller recomputes with no coalescing.
    pub fn get(&self, key: &str) -> Option<String> {
        let map = self.map.lock().unwrap();
        match map.get(key) {
            Some(e) if e.stored_at.elapsed() < CACHE_TTL => Some(e.value.clone()),
            _ => None,
        }
    }

    /// BUG 40/41: applied after a delay on a background task.
    pub fn put(self: &std::sync::Arc<Self>, key: String, value: String) {
        let this = std::sync::Arc::clone(self);
        tokio::spawn(async move {
            tokio::time::sleep(PROPAGATION_DELAY).await;
            this.map.lock().unwrap().insert(
                key,
                Entry {
                    value,
                    stored_at: Instant::now(),
                },
            );
        });
    }

    /// BUG 41: same delayed path as put — no ordering guarantee between them.
    pub fn invalidate(self: &std::sync::Arc<Self>, key: String) {
        let this = std::sync::Arc::clone(self);
        tokio::spawn(async move {
            tokio::time::sleep(PROPAGATION_DELAY).await;
            this.map.lock().unwrap().remove(&key);
        });
    }
}
