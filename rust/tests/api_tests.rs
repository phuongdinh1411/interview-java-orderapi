//! Integration tests — DELIBERATELY WEAK (Bugs 7 & 8).
//!
//! BUG 7: assertions only check list length / status codes, never field
//! content. They pass even if the response mapping is broken (e.g. Bug 1's
//! wrong `order_items` rename, or Bug 2's datetime-as-array).
//! BUG 8: no coverage of error/invalid-body paths — nothing POSTs a bad body,
//! so Bug 1 (empty items) and Bug 4 (no validation) go unnoticed.
use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use tower::ServiceExt;

use interview_order_api::{build_router, state::AppState};

fn app() -> axum::Router {
    build_router(AppState::new())
}

async fn get(path: &str, token: Option<&str>) -> (StatusCode, String) {
    let mut builder = Request::builder().uri(path).method("GET");
    if let Some(t) = token {
        builder = builder.header("Authorization", format!("Bearer {}", t));
    }
    let req = builder.body(Body::empty()).unwrap();
    let resp = app().oneshot(req).await.unwrap();
    let status = resp.status();
    let bytes = resp.into_body().collect().await.unwrap().to_bytes();
    (status, String::from_utf8_lossy(&bytes).to_string())
}

#[tokio::test]
async fn health_is_up() {
    let (status, _body) = get("/api/health", None).await;
    // BUG 7: only the status is checked, not the payload.
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn list_orders_returns_ok() {
    let (status, body) = get("/api/orders", Some("token-admin-acme")).await;
    // BUG 7: asserts success + non-empty, never the actual order fields. This
    // passes even though the list leaks all tenants (Bug 14) and serializes
    // dates as arrays (Bug 2).
    assert_eq!(status, StatusCode::OK);
    assert!(!body.is_empty());
}

#[tokio::test]
async fn v1_orders_public_ok() {
    let (status, _body) = get("/api/v1/orders", None).await;
    // BUG 7 + BUG 8: no assertion that v1 hid other tenants, no negative case.
    assert_eq!(status, StatusCode::OK);
}
