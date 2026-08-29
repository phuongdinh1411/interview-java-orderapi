//! Inventory sim.
//!
//! BUG 35: stock lives in a plain map guarded so briefly that check and reserve
//! can't be atomic together (see BUG 36).
//! BUG 36: has_stock and reserve_stock take the lock separately, so the
//! check-then-act spans two lock scopes — TOCTOU oversell under concurrency.
use std::collections::HashMap;
use std::sync::Mutex;

pub struct InventoryService {
    stock: Mutex<HashMap<String, i32>>,
}

impl InventoryService {
    pub fn new() -> Self {
        let mut m = HashMap::new();
        m.insert("prod-1".to_string(), 100);
        m.insert("prod-2".to_string(), 50);
        m.insert("prod-3".to_string(), 10);
        m.insert("prod-4".to_string(), 25);
        m.insert("prod-flash-1".to_string(), 5);
        InventoryService {
            stock: Mutex::new(m),
        }
    }

    /// BUG 36 (part 1): read-only check, releases the lock before reserve runs.
    pub fn has_stock(&self, product_id: &str, quantity: i32) -> bool {
        let stock = self.stock.lock().unwrap();
        *stock.get(product_id).unwrap_or(&0) >= quantity
    }

    /// BUG 36 (part 2): decrement in a separate lock scope; no re-check that the
    /// value is still sufficient. Returns false if it went negative-ish but the
    /// caller (BUG 37) ignores the return value anyway.
    pub fn reserve_stock(&self, product_id: &str, quantity: i32) -> bool {
        let mut stock = self.stock.lock().unwrap();
        let current = *stock.get(product_id).unwrap_or(&0);
        stock.insert(product_id.to_string(), current - quantity);
        current >= quantity
    }

    pub fn get_stock(&self, product_id: &str) -> i32 {
        *self.stock.lock().unwrap().get(product_id).unwrap_or(&0)
    }
}
