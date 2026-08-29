//! Order service — orchestrates repo, inventory, dedup, distributed sims.
//!
//! BUG 5: get_all_orders computes an O(n²) same-status count per order, unused.
//! BUG 6: enrich_order_data sleeps 50ms per item on the request path.
//! BUG 14: get_all_orders uses find_all (all tenants), not tenant-scoped.
//! BUG 15: update_order_status reads-modifies-writes with no lock/version check.
//! BUG 16: the in-process list cache is never invalidated on create.
//! BUG 37: create_order checks all items' stock in one loop, then reserves in a
//! second loop, ignoring reserve_stock's return value.
use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::dtos::{CreateOrderRequest, OrderResponse};
use crate::models::{Order, OrderItem, OrderStatus};
use crate::state::AppState;

const CACHE_TTL: Duration = Duration::from_secs(30);

pub enum OrderError {
    NotFound(String),
    Conflict(String),
}

struct ListCache {
    responses: Vec<OrderResponse>,
    at: Instant,
}

pub struct OrderService {
    cache: Mutex<Option<ListCache>>,
}

impl OrderService {
    pub fn new() -> Self {
        OrderService {
            cache: Mutex::new(None),
        }
    }

    pub async fn get_all_orders(&self, st: &AppState) -> Vec<OrderResponse> {
        {
            let cache = self.cache.lock().unwrap();
            if let Some(c) = cache.as_ref() {
                if c.at.elapsed() < CACHE_TTL {
                    return c.responses.iter().map(clone_resp).collect();
                }
            }
        }

        // BUG 14: all tenants, not scoped.
        let all = st.repository.find_all();
        let mut responses = Vec::new();
        for order in &all {
            // BUG 5: unused O(n) scan per order -> O(n^2), result discarded.
            let _same_status_count = all.iter().filter(|o| o.status == order.status).count();

            // BUG 47 + BUG 6: leader is always true, so enrichment (50ms/item)
            // runs on every request path.
            if st.leader.is_leader() {
                Self::enrich_order_data(order).await;
            }

            responses.push(OrderResponse::from_order(order));
        }

        let snapshot: Vec<OrderResponse> = responses.iter().map(clone_resp).collect();
        *self.cache.lock().unwrap() = Some(ListCache {
            responses: snapshot,
            at: Instant::now(),
        });
        responses
    }

    pub fn get_order_by_id(&self, st: &AppState, id: &str) -> Result<OrderResponse, OrderError> {
        match st.repository.find_by_id(id) {
            Some(o) => Ok(OrderResponse::from_order(&o)),
            None => Err(OrderError::NotFound(format!("Order not found: {}", id))),
        }
    }

    pub async fn create_order(
        &self,
        st: &AppState,
        req: CreateOrderRequest,
    ) -> Result<OrderResponse, OrderError> {
        if let Some(first) = req.items.first() {
            if st
                .duplicate_detector
                .is_duplicate(&req.customer_email, &first.product_id)
            {
                return Err(OrderError::Conflict(
                    "Duplicate order detected. Please wait before reordering.".to_string(),
                ));
            }
        }

        let items: Vec<OrderItem> = req
            .items
            .iter()
            .map(|i| OrderItem {
                product_id: i.product_id.clone(),
                product_name: i.product_name.clone(),
                quantity: i.quantity,
                unit_price: i.unit_price,
            })
            .collect();

        let lock_key = "stock-reservation";
        let owner = uuid::Uuid::new_v4().to_string();
        if !st.lock.acquire(lock_key, &owner).await {
            return Err(OrderError::Conflict(
                "Could not acquire lock for stock reservation. Try again.".to_string(),
            ));
        }

        // BUG 37: check-all-then-reserve-all, reserve return ignored.
        let result = (|| {
            for item in &items {
                if !st.inventory.has_stock(&item.product_id, item.quantity) {
                    return Err(OrderError::Conflict(format!(
                        "Insufficient stock for product: {}",
                        item.product_id
                    )));
                }
            }
            for item in &items {
                let _ = st.inventory.reserve_stock(&item.product_id, item.quantity);
            }

            let now = chrono::Utc::now().naive_utc();
            let order = Order {
                id: uuid::Uuid::new_v4().to_string(),
                tenant_id: "acme".to_string(),
                customer_email: req.customer_email.clone(),
                items: items.clone(),
                status: OrderStatus::Pending,
                created_at: now,
                updated_at: now,
                version: 1,
            };
            st.repository.save(order.clone());

            st.event_bus.publish(crate::distributed::eventbus::OrderEvent {
                event_type: "ORDER_CREATED".to_string(),
                order_id: order.id.clone(),
                tenant_id: order.tenant_id.clone(),
            });
            st.counter.increment();
            // BUG 16: invalidates the distributed cache key, but never clears the
            // in-process list cache above, so getAllOrders stays stale up to 30s.
            st.cache.invalidate("orders:all".to_string());

            Ok(OrderResponse::from_order(&order))
        })();

        st.lock.release(lock_key, &owner).await;
        result
    }

    /// BUG 15: read-modify-write, no lock, no version check -> lost update.
    pub fn update_order_status(
        &self,
        st: &AppState,
        id: &str,
        new_status: OrderStatus,
    ) -> Result<OrderResponse, OrderError> {
        let mut order = st
            .repository
            .find_by_id(id)
            .ok_or_else(|| OrderError::NotFound(format!("Order not found: {}", id)))?;
        order.status = new_status;
        order.updated_at = chrono::Utc::now().naive_utc();
        st.repository.save(order.clone());
        Ok(OrderResponse::from_order(&order))
    }

    pub fn delete_order(&self, st: &AppState, id: &str) -> Result<(), OrderError> {
        if st.repository.find_by_id(id).is_none() {
            return Err(OrderError::NotFound(format!("Order not found: {}", id)));
        }
        st.repository.delete_by_id(id);
        Ok(())
    }

    /// BUG 6: blocking-style 50ms sleep per item on the request path.
    async fn enrich_order_data(order: &Order) {
        for _ in &order.items {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }
}

fn clone_resp(r: &OrderResponse) -> OrderResponse {
    OrderResponse {
        id: r.id.clone(),
        customer_email: r.customer_email.clone(),
        items: r
            .items
            .iter()
            .map(|i| crate::dtos::ItemResponse {
                product_id: i.product_id.clone(),
                product_name: i.product_name.clone(),
                quantity: i.quantity,
                unit_price: i.unit_price,
                subtotal: i.subtotal,
            })
            .collect(),
        status: r.status,
        total_amount: r.total_amount,
        created_at: r.created_at,
        updated_at: r.updated_at,
    }
}
