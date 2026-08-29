//! Request/response DTOs (serde).
//!
//! BUG 1: CreateOrderRequest renames the items field to `order_items` instead of
//! `items`. A client that POSTs `items` gets no items (field left default-empty).
//! BUG 2: OrderResponse serializes datetimes as `[y, m, d, h, min, s]` arrays
//! instead of RFC3339 strings (analog of Jackson write-dates-as-timestamps).
//! BUG 4: no validation constraints — empty items, negative quantity, blank
//! email all accepted.
use chrono::{Datelike, NaiveDateTime, Timelike};
use serde::{Deserialize, Serialize};

use crate::models::{Order, OrderStatus};

#[derive(Debug, Deserialize)]
pub struct OrderItemRequest {
    pub product_id: String,
    pub product_name: String,
    pub quantity: i32,
    pub unit_price: f64,
}

#[derive(Debug, Deserialize)]
pub struct CreateOrderRequest {
    pub customer_email: String,
    // BUG 1: wrong wire name. serde will only fill this from JSON key
    // "order_items"; a body with "items" leaves it empty (default).
    #[serde(rename = "order_items", default)]
    pub items: Vec<OrderItemRequest>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateStatusRequest {
    pub status: OrderStatus,
}

#[derive(Debug, Serialize)]
pub struct ItemResponse {
    pub product_id: String,
    pub product_name: String,
    pub quantity: i32,
    pub unit_price: f64,
    pub subtotal: f64,
}

/// BUG 2: emits [year, month, day, hour, minute, second] instead of ISO string.
fn dt_as_array<S>(dt: &NaiveDateTime, s: S) -> Result<S::Ok, S::Error>
where
    S: serde::Serializer,
{
    use serde::ser::SerializeSeq;
    let mut seq = s.serialize_seq(Some(6))?;
    seq.serialize_element(&dt.year())?;
    seq.serialize_element(&dt.month())?;
    seq.serialize_element(&dt.day())?;
    seq.serialize_element(&dt.hour())?;
    seq.serialize_element(&dt.minute())?;
    seq.serialize_element(&dt.second())?;
    seq.end()
}

#[derive(Debug, Serialize)]
pub struct OrderResponse {
    pub id: String,
    pub customer_email: String,
    pub items: Vec<ItemResponse>,
    pub status: OrderStatus,
    pub total_amount: f64,
    #[serde(serialize_with = "dt_as_array")]
    pub created_at: NaiveDateTime,
    #[serde(serialize_with = "dt_as_array")]
    pub updated_at: NaiveDateTime,
}

impl OrderResponse {
    pub fn from_order(order: &Order) -> Self {
        OrderResponse {
            id: order.id.clone(),
            customer_email: order.customer_email.clone(),
            items: order
                .items
                .iter()
                .map(|i| ItemResponse {
                    product_id: i.product_id.clone(),
                    product_name: i.product_name.clone(),
                    quantity: i.quantity,
                    unit_price: i.unit_price,
                    subtotal: i.subtotal(),
                })
                .collect(),
            status: order.status,
            total_amount: order.total_amount(),
            created_at: order.created_at,
            updated_at: order.updated_at,
        }
    }
}

/// BUG 17: v2 breaks the contract — renames customer_email->email,
/// total_amount->total, replaces items with a count, drops updated_at.
#[derive(Debug, Serialize)]
pub struct OrderResponseV2 {
    pub id: String,
    pub email: String,
    pub status: OrderStatus,
    pub total: f64,
    pub item_count: usize,
    #[serde(serialize_with = "dt_as_array")]
    pub created_at: NaiveDateTime,
}

impl OrderResponseV2 {
    pub fn from_order(order: &Order) -> Self {
        OrderResponseV2 {
            id: order.id.clone(),
            email: order.customer_email.clone(),
            status: order.status,
            total: order.total_amount(),
            item_count: order.items.len(),
            created_at: order.created_at,
        }
    }
}
