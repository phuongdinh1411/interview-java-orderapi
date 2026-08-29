//! AI usage metering.
//!
//! BUG 26: token/spend maps are plain maps behind a lock held too briefly to
//! make record atomic (Java: unsynchronized HashMap shared across threads).
//! BUG 27: record_usage does get-then-set on both maps in separate steps ->
//! lost updates under concurrency.
//! BUG 28: money as f64.
//! BUG 29: get_usage/get_spend hand back the live map contents (Java returned
//! the live reference); the controller must remember to strip internals.
//! BUG 30: can_afford checks the budget separately from record_usage, so two
//! requests both pass before either records (TOCTOU).
use std::collections::HashMap;
use std::sync::Mutex;

use crate::config::{model_costs, tenant_budgets};

pub struct AiUsageService {
    token_usage: Mutex<HashMap<String, i64>>,
    tenant_spend: Mutex<HashMap<String, f64>>,
    costs: HashMap<String, f64>,
    budgets: HashMap<String, f64>,
}

impl AiUsageService {
    pub fn new() -> Self {
        AiUsageService {
            token_usage: Mutex::new(HashMap::new()),
            tenant_spend: Mutex::new(HashMap::new()),
            costs: model_costs(),
            budgets: tenant_budgets(),
        }
    }

    fn model_cost(&self, model: &str) -> f64 {
        *self.costs.get(model).unwrap_or(&0.00003)
    }

    /// BUG 27: non-atomic read-modify-write on both maps.
    pub fn record_usage(&self, tenant_id: &str, model: &str, tokens: i64) {
        {
            let mut usage = self.token_usage.lock().unwrap();
            let current = *usage.get(tenant_id).unwrap_or(&0);
            usage.insert(tenant_id.to_string(), current + tokens);
        }
        let cost = tokens as f64 * self.model_cost(model); // BUG 28: f64
        {
            let mut spend = self.tenant_spend.lock().unwrap();
            let current = *spend.get(tenant_id).unwrap_or(&0.0);
            spend.insert(tenant_id.to_string(), current + cost);
        }
    }

    /// BUG 30: check-only; no reservation, races record_usage.
    pub fn can_afford(&self, tenant_id: &str, model: &str, estimated_tokens: i64) -> bool {
        let cost = estimated_tokens as f64 * self.model_cost(model);
        self.remaining_budget(tenant_id) >= cost
    }

    pub fn remaining_budget(&self, tenant_id: &str) -> f64 {
        let spent = *self.tenant_spend.lock().unwrap().get(tenant_id).unwrap_or(&0.0);
        let budget = *self.budgets.get(tenant_id).unwrap_or(&0.0);
        budget - spent
    }

    /// BUG 29: returns a live copy of the token map (analog of exposing the
    /// internal map). Controller is responsible for shaping the wire output.
    pub fn usage_by_tenant(&self) -> HashMap<String, i64> {
        self.token_usage.lock().unwrap().clone()
    }

    pub fn spend_by_tenant(&self) -> HashMap<String, f64> {
        self.tenant_spend.lock().unwrap().clone()
    }
}
