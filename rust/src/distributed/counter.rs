//! Distributed counter sim: 4 shards, 5s snapshot refresh.
//!
//! BUG 48: get_count returns a snapshot refreshed every 5s, not the live sum.
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::Arc;
use std::time::Duration;

const SHARD_COUNT: usize = 4;
const REFRESH_INTERVAL: Duration = Duration::from_secs(5);

pub struct DistributedCounter {
    shards: Vec<AtomicI64>,
    snapshot: AtomicI64,
    next_shard: AtomicI64,
}

impl DistributedCounter {
    pub fn new() -> Arc<Self> {
        let mut shards = Vec::with_capacity(SHARD_COUNT);
        for _ in 0..SHARD_COUNT {
            shards.push(AtomicI64::new(0));
        }
        Arc::new(DistributedCounter {
            shards,
            snapshot: AtomicI64::new(0),
            next_shard: AtomicI64::new(0),
        })
    }

    pub fn start(self: &Arc<Self>) {
        let this = Arc::clone(self);
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(REFRESH_INTERVAL).await;
                let sum: i64 = this.shards.iter().map(|s| s.load(Ordering::Relaxed)).sum();
                this.snapshot.store(sum, Ordering::Relaxed);
            }
        });
    }

    pub fn increment(&self) {
        // round-robin shard pick (BUG-42-style relaxed rmw, but that's fine here)
        let idx = self.next_shard.fetch_add(1, Ordering::Relaxed) as usize % SHARD_COUNT;
        self.shards[idx].fetch_add(1, Ordering::Relaxed);
    }

    /// BUG 48: returns the stale snapshot, never the live shard sum.
    pub fn get_count(&self) -> i64 {
        self.snapshot.load(Ordering::Relaxed)
    }
}
