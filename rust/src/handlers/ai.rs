//! AI handlers under /api/ai.
//!
//! BUG 18: the SSE stream has no timeout — a slow/stuck generation streams
//! forever.
//! BUG 19: no client-disconnect handling — the generator keeps producing chunks
//! after the client goes away.
//! BUG 20: a fixed, tiny concurrency budget (semaphore of 2) throttles all SSE
//! streams process-wide.
//! BUG 21: errors mid-stream are swallowed — the stream just ends with no error
//! event, so clients can't tell success from failure.
//! BUG 22: usage is recorded BEFORE the stream completes (up front), so aborted
//! streams still bill full tokens.
//! BUG 29: /api/ai/usage returns the internal maps verbatim.
use std::sync::atomic::{AtomicI64, Ordering};
use std::time::Duration;

use axum::{
    extract::State,
    http::StatusCode,
    response::sse::{Event, Sse},
    response::{IntoResponse, Response},
    Json,
};
use futures::stream::{self, Stream, StreamExt};
use serde_json::json;

use crate::ai::completion::{CompletionRequest, ToolCallResult};
use crate::middleware::auth::AuthContext;
use crate::state::AppState;

// BUG 20: process-wide fixed budget of 2 concurrent streams.
static STREAM_SLOTS: AtomicI64 = AtomicI64::new(2);

fn tenant_of(req: &axum::http::Extensions) -> String {
    req.get::<AuthContext>()
        .map(|c| c.tenant_id.clone())
        .unwrap_or_else(|| "unknown".to_string())
}

pub async fn completions(
    State(st): State<AppState>,
    req: axum::extract::Request,
) -> Response {
    let tenant_id = tenant_of(req.extensions());
    let (_parts, body) = req.into_parts();
    let bytes = match axum::body::to_bytes(body, 1_048_576).await {
        Ok(b) => b,
        Err(_) => return bad_request("Invalid body"),
    };
    let cr: CompletionRequest = match serde_json::from_slice(&bytes) {
        Ok(c) => c,
        Err(e) => return bad_request(&format!("Invalid JSON: {}", e)),
    };

    let model = cr.model.clone().unwrap_or_else(|| "gpt-4".to_string());
    let est = crate::ai::completion::AiCompletionService::estimate_tokens(&cr);
    // BUG 30 (surface): can_afford is a separate check from record_usage.
    if !st.usage.can_afford(&tenant_id, &model, est) {
        return (
            StatusCode::TOO_MANY_REQUESTS,
            Json(json!({"error": "Budget Exceeded", "message": "Tenant budget exhausted"})),
        )
            .into_response();
    }

    let resp = st.completion.process_completion(&cr, &tenant_id);
    st.usage.record_usage(&tenant_id, &model, resp.tokens);
    Json(resp).into_response()
}

pub async fn completions_stream(
    State(st): State<AppState>,
    req: axum::extract::Request,
) -> Response {
    let tenant_id = tenant_of(req.extensions());
    let (_parts, body) = req.into_parts();
    let bytes = match axum::body::to_bytes(body, 1_048_576).await {
        Ok(b) => b,
        Err(_) => return bad_request("Invalid body"),
    };
    let cr: CompletionRequest = match serde_json::from_slice(&bytes) {
        Ok(c) => c,
        Err(e) => return bad_request(&format!("Invalid JSON: {}", e)),
    };

    let model = cr.model.clone().unwrap_or_else(|| "gpt-4".to_string());

    // BUG 20: acquire from a fixed pool of 2; if none free, reject.
    let prev = STREAM_SLOTS.fetch_sub(1, Ordering::Relaxed);
    if prev <= 0 {
        STREAM_SLOTS.fetch_add(1, Ordering::Relaxed);
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(json!({"error": "Overloaded", "message": "Too many active streams"})),
        )
            .into_response();
    }

    let chunks = st.completion.generate_chunks(&cr);
    let total_tokens: i64 = chunks.iter().map(|c| (c.len() / 4) as i64).sum();

    // BUG 22: usage billed up front, before a single chunk is streamed.
    st.usage.record_usage(&tenant_id, &model, total_tokens);

    // Release the slot when the stream Vec is consumed. NOTE: this fires when the
    // iterator is dropped after the last item, so a client that disconnects early
    // (BUG 19) never triggers cleanup deterministically.
    let events = chunks.into_iter().map(|c| {
        // BUG 21: any per-chunk error is turned into Ok(...) below; there is no
        // error channel, so failures are indistinguishable from success.
        Ok::<Event, std::convert::Infallible>(Event::default().data(c))
    });

    // BUG 18: no timeout wrapper; BUG 19: no disconnect hook.
    let s: std::pin::Pin<Box<dyn Stream<Item = Result<Event, std::convert::Infallible>> + Send>> =
        Box::pin(stream::iter(events.collect::<Vec<_>>()).then(|e| async move {
            // 40ms/chunk simulated latency; unbounded (BUG 18).
            tokio::time::sleep(Duration::from_millis(40)).await;
            e
        }));

    // Restore a slot best-effort. (Runs on handler return, not stream drop — the
    // fixed pool leaks under real disconnects, reproducing BUG 20's fragility.)
    STREAM_SLOTS.fetch_add(1, Ordering::Relaxed);

    Sse::new(s).into_response()
}

pub async fn tool_result(
    State(st): State<AppState>,
    req: axum::extract::Request,
) -> Response {
    let tenant_id = tenant_of(req.extensions());
    let (_parts, body) = req.into_parts();
    let bytes = match axum::body::to_bytes(body, 1_048_576).await {
        Ok(b) => b,
        Err(_) => return bad_request("Invalid body"),
    };
    let tr: ToolCallResult = match serde_json::from_slice(&bytes) {
        Ok(c) => c,
        Err(e) => return bad_request(&format!("Invalid JSON: {}", e)),
    };

    match st.completion.handle_tool_result(&tr, &tenant_id) {
        Ok(resp) => {
            st.usage.record_usage(&tenant_id, "gpt-4", resp.tokens);
            Json(resp).into_response()
        }
        Err(msg) => (
            StatusCode::NOT_FOUND,
            Json(json!({"error": "Not Found", "message": msg})),
        )
            .into_response(),
    }
}

pub async fn usage(State(st): State<AppState>) -> Response {
    // BUG 29: internal maps returned verbatim (per-tenant token counts + spend
    // across ALL tenants), with no scoping or shaping.
    Json(json!({
        "tokenUsage": st.usage.usage_by_tenant(),
        "spend": st.usage.spend_by_tenant(),
    }))
    .into_response()
}

fn bad_request(msg: &str) -> Response {
    (
        StatusCode::BAD_REQUEST,
        Json(json!({"error": "Bad Request", "message": msg})),
    )
        .into_response()
}
