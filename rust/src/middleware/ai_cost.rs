//! AI cost rate-limit middleware (order 4). Applies to /api/ai/completions*.
//!
//! BUG 31: get-then-put on remaining_budgets is non-atomic (lost updates).
//! BUG 32: the window reset does `.clear()` racing concurrent reads/writes.
//! BUG 33: cost is deducted BEFORE the downstream handler runs and never rolled
//! back — a downstream error still burns budget.
//! BUG 34: estimated cost uses f64 (ESTIMATED_TOKENS * per-token f64).
use std::collections::HashMap;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::Mutex;

use axum::{
    body::Body,
    extract::State,
    http::StatusCode,
    middleware::Next,
    response::{IntoResponse, Response},
};

use crate::middleware::auth::AuthContext;
use crate::state::AppState;

const DEFAULT_HOURLY_BUDGET: f64 = 10.0;
const WINDOW_MS: i64 = 3_600_000;
const ESTIMATED_TOKENS: f64 = 750.0;
const GPT4_COST_PER_TOKEN: f64 = 0.00003;

pub struct AiCostState {
    remaining: Mutex<HashMap<String, f64>>,
    window_start: AtomicI64,
}

impl AiCostState {
    pub fn new() -> Self {
        AiCostState {
            remaining: Mutex::new(HashMap::new()),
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

pub async fn ai_cost(
    State(st): State<AppState>,
    req: axum::extract::Request,
    next: Next,
) -> Response {
    if !req.uri().path().starts_with("/api/ai/completions") {
        return next.run(req).await;
    }

    let tenant_id = match req.extensions().get::<AuthContext>() {
        Some(ctx) => ctx.tenant_id.clone(),
        None => return next.run(req).await,
    };

    let acs = &st.ai_cost;
    let now = now_ms();
    // BUG 32: window reset clears the whole map, racing concurrent access.
    if now - acs.window_start.load(Ordering::Relaxed) > WINDOW_MS {
        acs.window_start.store(now, Ordering::Relaxed);
        acs.remaining.lock().unwrap().clear();
    }

    // BUG 34: f64 cost math.
    let estimated_cost = ESTIMATED_TOKENS * GPT4_COST_PER_TOKEN;

    // BUG 31: get-then-put in separate steps (non-atomic).
    let remaining = *acs
        .remaining
        .lock()
        .unwrap()
        .get(&tenant_id)
        .unwrap_or(&DEFAULT_HOURLY_BUDGET);

    if remaining < estimated_cost {
        return (
            StatusCode::TOO_MANY_REQUESTS,
            Body::from(format!(
                "{{\"error\":\"Budget Exceeded\",\"message\":\"Hourly cost limit reached. Remaining: ${:.6}, Required: ${:.6}\"}}",
                remaining, estimated_cost
            )),
        )
            .into_response();
    }

    // BUG 33: deduct before downstream; no rollback on downstream failure.
    acs.remaining
        .lock()
        .unwrap()
        .insert(tenant_id, remaining - estimated_cost);

    next.run(req).await
}
