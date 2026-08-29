//! Event bus sim: bounded queue cap 10, silent drop, re-enqueue on failure.
//!
//! BUG 44: publish uses try_send and ignores the error — full queue silently
//! drops events.
//! BUG 45: handlers run concurrently with no cross-event ordering.
//! BUG 46: a failing handler re-enqueues the event with no dedup/idempotency
//! key and no retry bound — duplicate processing.
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use tokio::sync::mpsc;

const QUEUE_CAP: usize = 10;

#[derive(Debug, Clone)]
pub struct OrderEvent {
    pub event_type: String,
    pub order_id: String,
    pub tenant_id: String,
}

pub struct EventBus {
    tx: mpsc::Sender<OrderEvent>,
    published: AtomicUsize,
    dropped: AtomicUsize,
}

impl EventBus {
    pub fn new() -> Arc<Self> {
        let (tx, mut rx) = mpsc::channel::<OrderEvent>(QUEUE_CAP);
        let bus = Arc::new(EventBus {
            tx,
            published: AtomicUsize::new(0),
            dropped: AtomicUsize::new(0),
        });
        let handle = Arc::clone(&bus);
        tokio::spawn(async move {
            while let Some(ev) = rx.recv().await {
                // BUG 45: fan out with no ordering; BUG 46: re-enqueue on failure.
                let tx = handle.tx.clone();
                tokio::spawn(async move {
                    if let Err(_e) = Self::run_handler(&ev).await {
                        // BUG 46: blind re-enqueue, no dedup, no bound.
                        let _ = tx.try_send(ev);
                    }
                });
            }
        });
        bus
    }

    async fn run_handler(_ev: &OrderEvent) -> Result<(), String> {
        // simulated side effect; always succeeds in the happy path
        Ok(())
    }

    /// BUG 44: try_send result discarded — full queue = silent drop.
    pub fn publish(&self, ev: OrderEvent) {
        self.published.fetch_add(1, Ordering::Relaxed);
        if self.tx.try_send(ev).is_err() {
            self.dropped.fetch_add(1, Ordering::Relaxed);
        }
    }
}
