//! Idempotency middleware (order 3). POST-only, Idempotency-Key header.
//!
//! BUG 9: check-then-put is a TOCTOU (contains_key then insert in separate
//! steps), and the key is NOT tenant-scoped — one tenant's key can replay
//! another tenant's response.
use std::collections::HashMap;
use std::sync::Mutex;

use axum::{
    body::Body,
    extract::State,
    http::{Method, StatusCode},
    middleware::Next,
    response::{IntoResponse, Response},
};

use crate::state::AppState;

pub struct IdempotencyState {
    processed: Mutex<HashMap<String, ()>>,
}

impl IdempotencyState {
    pub fn new() -> Self {
        IdempotencyState {
            processed: Mutex::new(HashMap::new()),
        }
    }
}

pub async fn idempotency(
    State(st): State<AppState>,
    req: axum::extract::Request,
    next: Next,
) -> Response {
    if req.method() != Method::POST {
        return next.run(req).await;
    }

    let key = req
        .headers()
        .get("Idempotency-Key")
        .and_then(|v| v.to_str().ok())
        .map(|s| s.to_string())
        .filter(|s| !s.trim().is_empty());

    let key = match key {
        Some(k) => k,
        None => return next.run(req).await,
    };

    // BUG 9: contains check and insert are separate lock scopes (TOCTOU), and
    // `key` has no tenant prefix (cross-tenant replay).
    let already = st.idempotency.processed.lock().unwrap().contains_key(&key);
    if already {
        return (
            StatusCode::OK,
            Body::from("{\"idempotent\":true,\"message\":\"Replayed prior response\"}"),
        )
            .into_response();
    }

    let resp = next.run(req).await;

    st.idempotency.processed.lock().unwrap().insert(key, ());
    resp
}
