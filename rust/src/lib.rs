//! Library crate: modules + router builder, shared by main and tests.
pub mod ai;
pub mod config;
pub mod distributed;
pub mod dtos;
pub mod handlers;
pub mod middleware;
pub mod models;
pub mod repository;
pub mod services;
pub mod state;

use axum::{
    http::StatusCode,
    response::{IntoResponse, Json},
    routing::{delete, get, post, put},
    Router,
};
use serde_json::json;

use crate::state::AppState;

pub fn build_router(state: AppState) -> Router {
    use crate::middleware as mw;

    // Order routes. NOTE: /count, /leader, /stock/{id} are registered before the
    // catch-all /{id} so the static segments win.
    let orders = Router::new()
        .route("/api/orders", get(handlers::orders::list_orders))
        .route("/api/orders", post(handlers::orders::create_order))
        .route("/api/orders/count", get(handlers::orders::get_count))
        .route("/api/orders/leader", get(handlers::orders::get_leader))
        .route(
            "/api/orders/stock/:product_id",
            get(handlers::orders::get_stock),
        )
        .route("/api/orders/:id", get(handlers::orders::get_order))
        .route("/api/orders/:id", delete(handlers::orders::delete_order))
        .route(
            "/api/orders/:id/status",
            put(handlers::orders::update_status),
        );

    let versioned = Router::new()
        .route("/api/v1/orders", get(handlers::versioning::v1_orders))
        .route("/api/v2/orders", get(handlers::versioning::v2_orders));

    let ai = Router::new()
        .route("/api/ai/completions", post(handlers::ai::completions))
        .route(
            "/api/ai/completions/stream",
            post(handlers::ai::completions_stream),
        )
        .route(
            "/api/ai/completions/tool-result",
            post(handlers::ai::tool_result),
        )
        .route("/api/ai/usage", get(handlers::ai::usage));

    Router::new()
        .route("/api/health", get(health))
        .merge(orders)
        .merge(versioned)
        .merge(ai)
        // Registered in reverse of runtime order: AiCost, Idempotency, Auth,
        // RateLimit. axum runs the last-registered layer first, giving runtime
        // order RateLimit(1) -> Auth(2) -> Idempotency(3) -> AiCost(4).
        .layer(axum::middleware::from_fn_with_state(
            state.clone(),
            mw::ai_cost::ai_cost,
        ))
        .layer(axum::middleware::from_fn_with_state(
            state.clone(),
            mw::idempotency::idempotency,
        ))
        .layer(axum::middleware::from_fn_with_state(
            state.clone(),
            mw::auth::auth,
        ))
        .layer(axum::middleware::from_fn_with_state(
            state.clone(),
            mw::rate_limit::rate_limit,
        ))
        .fallback(not_found)
        .with_state(state)
}

async fn health() -> impl IntoResponse {
    Json(json!({"status": "UP"}))
}

/// BUG 3: unmatched routes return 200 with an error body (should be 404). This
/// mirrors the Java global handler that wrapped everything as HTTP 200.
async fn not_found() -> impl IntoResponse {
    (
        StatusCode::OK,
        Json(json!({"error": "Not Found", "message": "No route matched"})),
    )
}
