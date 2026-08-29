//! In-memory order store. Seeds ord-001/002/003.
use std::collections::HashMap;
use std::sync::Mutex;

use crate::models::{dt, Order, OrderItem, OrderStatus};

pub struct OrderRepository {
    orders: Mutex<HashMap<String, Order>>,
}

impl OrderRepository {
    pub fn new() -> Self {
        let mut m = HashMap::new();
        m.insert(
            "ord-001".to_string(),
            Order {
                id: "ord-001".to_string(),
                tenant_id: "acme".to_string(),
                customer_email: "alice@example.com".to_string(),
                items: vec![
                    OrderItem {
                        product_id: "prod-1".to_string(),
                        product_name: "Wireless Mouse".to_string(),
                        quantity: 2,
                        unit_price: 29.99,
                    },
                    OrderItem {
                        product_id: "prod-2".to_string(),
                        product_name: "USB-C Cable".to_string(),
                        quantity: 3,
                        unit_price: 12.50,
                    },
                ],
                status: OrderStatus::Confirmed,
                created_at: dt(2024, 1, 15, 10, 30),
                updated_at: dt(2024, 1, 15, 11, 0),
                version: 1,
            },
        );
        m.insert(
            "ord-002".to_string(),
            Order {
                id: "ord-002".to_string(),
                tenant_id: "globex".to_string(),
                customer_email: "bob@example.com".to_string(),
                items: vec![
                    OrderItem {
                        product_id: "prod-3".to_string(),
                        product_name: "Mechanical Keyboard".to_string(),
                        quantity: 1,
                        unit_price: 89.99,
                    },
                    OrderItem {
                        product_id: "prod-4".to_string(),
                        product_name: "Monitor Stand".to_string(),
                        quantity: 1,
                        unit_price: 45.00,
                    },
                ],
                status: OrderStatus::Shipped,
                created_at: dt(2024, 1, 16, 9, 0),
                updated_at: dt(2024, 1, 16, 9, 0),
                version: 1,
            },
        );
        m.insert(
            "ord-003".to_string(),
            Order {
                id: "ord-003".to_string(),
                tenant_id: "acme".to_string(),
                customer_email: "carol@example.com".to_string(),
                items: vec![OrderItem {
                    product_id: "prod-1".to_string(),
                    product_name: "Wireless Mouse".to_string(),
                    quantity: 1,
                    unit_price: 29.99,
                }],
                status: OrderStatus::Pending,
                created_at: dt(2024, 1, 17, 14, 20),
                updated_at: dt(2024, 1, 17, 14, 20),
                version: 1,
            },
        );
        OrderRepository {
            orders: Mutex::new(m),
        }
    }

    pub fn find_all(&self) -> Vec<Order> {
        self.orders.lock().unwrap().values().cloned().collect()
    }

    /// Exists but unused — BUG 14 uses find_all instead.
    #[allow(dead_code)]
    pub fn find_all_by_tenant_id(&self, tenant_id: &str) -> Vec<Order> {
        self.orders
            .lock()
            .unwrap()
            .values()
            .filter(|o| o.tenant_id == tenant_id)
            .cloned()
            .collect()
    }

    pub fn find_by_id(&self, id: &str) -> Option<Order> {
        self.orders.lock().unwrap().get(id).cloned()
    }

    pub fn save(&self, order: Order) {
        self.orders.lock().unwrap().insert(order.id.clone(), order);
    }

    pub fn delete_by_id(&self, id: &str) -> bool {
        self.orders.lock().unwrap().remove(id).is_some()
    }

    #[allow(dead_code)]
    pub fn count(&self) -> usize {
        self.orders.lock().unwrap().len()
    }
}
