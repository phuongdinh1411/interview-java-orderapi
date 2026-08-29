//! Order handlers under /api/orders.
//!
//! BUG 4: no request validation — empty items, negative quantity, blank email
//! all accepted (no checks here or in the DTO).
use axum::{
    extract::{Path, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use serde_json::json;

use crate::dtos::{CreateOrderRequest, UpdateStatusRequest};
use crate::services::order::OrderError;
use crate::state::AppState;

fn map_err(e: OrderError) -> Response {
    match e {
        OrderError::NotFound(msg) => (
            StatusCode::NOT_FOUND,
            Json(json!({"error": "Not Found", "message": msg})),
        )
            .into_response(),
        OrderError::Conflict(msg) => (
            StatusCode::CONFLICT,
            Json(json!({"error": "Conflict", "message": msg})),
        )
            .into_response(),
    }
}

pub async fn list_orders(State(st): State<AppState>) -> Response {
    let orders = st.order_service.get_all_orders(&st).await;
    Json(orders).into_response()
}

pub async fn get_order(State(st): State<AppState>, Path(id): Path<String>) -> Response {
    match st.order_service.get_order_by_id(&st, &id) {
        Ok(r) => Json(r).into_response(),
        Err(e) => map_err(e),
    }
}

pub async fn create_order(
    State(st): State<AppState>,
    Json(req): Json<CreateOrderRequest>,
) -> Response {
    // BUG 4: no validation performed on req.
    match st.order_service.create_order(&st, req).await {
        Ok(r) => (StatusCode::CREATED, Json(r)).into_response(),
        Err(e) => map_err(e),
    }
}

pub async fn update_status(
    State(st): State<AppState>,
    Path(id): Path<String>,
    Json(req): Json<UpdateStatusRequest>,
) -> Response {
    match st.order_service.update_order_status(&st, &id, req.status) {
        Ok(r) => Json(r).into_response(),
        Err(e) => map_err(e),
    }
}

pub async fn delete_order(State(st): State<AppState>, Path(id): Path<String>) -> Response {
    match st.order_service.delete_order(&st, &id) {
        Ok(()) => (StatusCode::OK, Json(json!({"message": "Order deleted"}))).into_response(),
        Err(e) => map_err(e),
    }
}

pub async fn get_stock(State(st): State<AppState>, Path(product_id): Path<String>) -> Response {
    let qty = st.inventory.get_stock(&product_id);
    Json(json!({"productId": product_id, "stock": qty})).into_response()
}

pub async fn get_count(State(st): State<AppState>) -> Response {
    Json(json!({"count": st.counter.get_count()})).into_response()
}

pub async fn get_leader(State(st): State<AppState>) -> Response {
    Json(json!({
        "leaderId": st.leader.leader_id(),
        "localNodeId": st.leader.local_node_id(),
        "isLeader": st.leader.is_leader(),
    }))
    .into_response()
}
