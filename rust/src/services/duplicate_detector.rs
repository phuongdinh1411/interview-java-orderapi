//! Duplicate order detector: 5s window.
//!
//! BUG 38: dedup state is a plain map (Java: unsynchronized HashMap).
//! BUG 39: is_duplicate reads-then-writes with a gap between the two lock
//! scopes — two concurrent identical orders both see "not seen" and pass.
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

const DEDUP_WINDOW: Duration = Duration::from_secs(5);

pub struct DuplicateOrderDetector {
    seen: Mutex<HashMap<String, Instant>>,
}

impl DuplicateOrderDetector {
    pub fn new() -> Self {
        DuplicateOrderDetector {
            seen: Mutex::new(HashMap::new()),
        }
    }

    /// BUG 39: check and record are two separate lock scopes (TOCTOU).
    pub fn is_duplicate(&self, email: &str, product_id: &str) -> bool {
        let key = format!("{}:{}", email, product_id);

        // --- scope 1: check ---
        let recent = {
            let seen = self.seen.lock().unwrap();
            matches!(seen.get(&key), Some(t) if t.elapsed() < DEDUP_WINDOW)
        };
        if recent {
            return true;
        }

        // gap here: another thread can pass the same check before we record

        // --- scope 2: record ---
        self.seen.lock().unwrap().insert(key, Instant::now());
        false
    }
}
