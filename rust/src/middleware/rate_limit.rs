//! Rate limit middleware (order 1). 100 req / 60s.
//!
//! BUG 10: one global counter for all tenants — not per-tenant.
//! BUG 11: the window reset reads `window_start`, compares, then stores in
//! separate atomic ops (no CAS) — concurrent requests race the reset.
use std::sync::atomic::{AtomicI64, Ordering};

use axum::{
    body::Body,
    extract::State,
    http::StatusCode,
    middleware::Next,
    response::{IntoResponse, Response},
};

use crate::state::AppState;

const MAX_REQUESTS: i64 = 100;
const WINDOW_MS: i64 = 60_000;

pub struct RateLimitState {
    count: AtomicI64,
    window_start: AtomicI64,
}

impl RateLimitState {
    pub fn new() -> Self {
        RateLimitState {
            count: AtomicI64::new(0),
            window_start: AtomicI64::new(now_ms()),
        }
    }
}

fn now_ms() -> i64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as i64
}

pub async fn rate_limit(
    State(st): State<AppState>,
    req: axum::extract::Request,
    next: Next,
) -> Response {
    let rl = &st.rate_limit;
    let now = now_ms();

    // BUG 11: non-atomic window reset (load, compare, two separate stores).
    if now - rl.window_start.load(Ordering::Relaxed) > WINDOW_MS {
        rl.window_start.store(now, Ordering::Relaxed);
        rl.count.store(0, Ordering::Relaxed);
    }

    // BUG 10: global counter, shared by every tenant.
    let current = rl.count.fetch_add(1, Ordering::Relaxed) + 1;

    if current > MAX_REQUESTS {
        return (
            StatusCode::TOO_MANY_REQUESTS,
            Body::from(
                "{\"error\":\"Too Many Requests\",\"message\":\"Rate limit exceeded. Try again later.\"}",
            ),
        )
            .into_response();
    }

    next.run(req).await
}
