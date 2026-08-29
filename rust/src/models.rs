//! Domain models. Money as f64 is a deliberate defect (see BUGS.md 28); the Java
//! version uses BigDecimal.
use chrono::{NaiveDateTime, TimeZone, Utc};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum OrderStatus {
    Pending,
    Confirmed,
    Shipped,
    Delivered,
    Cancelled,
}

#[derive(Debug, Clone)]
pub struct OrderItem {
    pub product_id: String,
    pub product_name: String,
    pub quantity: i32,
    pub unit_price: f64,
}

impl OrderItem {
    pub fn subtotal(&self) -> f64 {
        self.unit_price * self.quantity as f64
    }
}

#[derive(Debug, Clone)]
pub struct Order {
    pub id: String,
    pub tenant_id: String,
    pub customer_email: String,
    pub items: Vec<OrderItem>,
    pub status: OrderStatus,
    pub created_at: NaiveDateTime,
    pub updated_at: NaiveDateTime,
    pub version: i64,
}

impl Order {
    pub fn total_amount(&self) -> f64 {
        self.items.iter().map(|i| i.subtotal()).sum()
    }
}

/// Helper: build a naive datetime for seed data.
pub fn dt(y: i32, mo: u32, d: u32, h: u32, mi: u32) -> NaiveDateTime {
    Utc.with_ymd_and_hms(y, mo, d, h, mi, 0)
        .unwrap()
        .naive_utc()
}
