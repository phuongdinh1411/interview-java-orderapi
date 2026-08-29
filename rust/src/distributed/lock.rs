//! Distributed lock sim: 2s TTL, 500ms sweeper, no fencing.
//!
//! BUG 42: LOCK_TTL (2s) can be shorter than the critical section; the sweeper
//! expires a still-held lock, letting a second holder in.
//! BUG 43: release removes the key regardless of owner — a stale holder releases
//! whoever currently holds it (no fencing token).
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::Mutex;

const LOCK_TTL: Duration = Duration::from_secs(2);
const SWEEP_INTERVAL: Duration = Duration::from_millis(500);

struct Held {
    #[allow(dead_code)]
    owner: String,
    acquired_at: Instant,
}

pub struct DistributedLock {
    locks: Mutex<HashMap<String, Held>>,
}

impl DistributedLock {
    pub fn new() -> Arc<Self> {
        Arc::new(DistributedLock {
            locks: Mutex::new(HashMap::new()),
        })
    }

    pub fn start(self: &Arc<Self>) {
        let this = Arc::clone(self);
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(SWEEP_INTERVAL).await;
                let mut locks = this.locks.lock().await;
                // BUG 42: expire by TTL even if the holder is still working.
                locks.retain(|_, h| h.acquired_at.elapsed() < LOCK_TTL);
            }
        });
    }

    /// Acquire if absent. Returns true on success.
    pub async fn acquire(&self, key: &str, owner: &str) -> bool {
        let mut locks = self.locks.lock().await;
        if locks.contains_key(key) {
            return false;
        }
        locks.insert(
            key.to_string(),
            Held {
                owner: owner.to_string(),
                acquired_at: Instant::now(),
            },
        );
        true
    }

    /// BUG 43: removes regardless of owner — no fencing check.
    pub async fn release(&self, key: &str, _owner: &str) {
        self.locks.lock().await.remove(key);
    }
}
