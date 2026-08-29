//! Versioned read endpoints (public paths).
//!
//! BUG 14 (surface): /api/v1/orders and /api/v2/orders return ALL tenants'
//! orders — no tenant scoping (they are public, unauthenticated paths).
//! BUG 17: v2 uses OrderResponseV2, a breaking rename of the v1 shape.
use axum::{extract::State, response::Response, Json};
use axum::response::IntoResponse;

use crate::dtos::{OrderResponse, OrderResponseV2};
use crate::state::AppState;

pub async fn v1_orders(State(st): State<AppState>) -> Response {
    let all = st.repository.find_all();
    let out: Vec<OrderResponse> = all.iter().map(OrderResponse::from_order).collect();
    Json(out).into_response()
}

pub async fn v2_orders(State(st): State<AppState>) -> Response {
    let all = st.repository.find_all();
    let out: Vec<OrderResponseV2> = all.iter().map(OrderResponseV2::from_order).collect();
    Json(out).into_response()
}
