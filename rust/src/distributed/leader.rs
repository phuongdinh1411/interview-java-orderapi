//! Leader election sim: always self-elects, never steps down.
//!
//! BUG 47: on each heartbeat check every node unconditionally declares itself
//! leader (no quorum, no lease) — split-brain; every node believes it leads, so
//! leader-only work (order enrichment, BUG 6) runs everywhere.
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

const HEARTBEAT: Duration = Duration::from_secs(3);

pub struct LeaderElection {
    node_id: String,
    is_leader: AtomicBool,
}

impl LeaderElection {
    pub fn new() -> Arc<Self> {
        Arc::new(LeaderElection {
            node_id: format!("node-{}", uuid::Uuid::new_v4()),
            is_leader: AtomicBool::new(false),
        })
    }

    pub fn start(self: &Arc<Self>) {
        let this = Arc::clone(self);
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(HEARTBEAT).await;
                // BUG 47: unconditional self-election.
                this.is_leader.store(true, Ordering::Relaxed);
            }
        });
    }

    pub fn is_leader(&self) -> bool {
        self.is_leader.load(Ordering::Relaxed)
    }

    pub fn leader_id(&self) -> String {
        self.node_id.clone()
    }

    pub fn local_node_id(&self) -> String {
        self.node_id.clone()
    }
}
