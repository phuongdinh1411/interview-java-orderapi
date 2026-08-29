//! Static config: tokens, public paths, AI costs, tenant budgets.
use std::collections::HashMap;

#[derive(Debug, Clone)]
pub struct TokenInfo {
    pub tenant: String,
    pub role: String,
}

pub fn valid_tokens() -> HashMap<String, TokenInfo> {
    let mut m = HashMap::new();
    for (tok, tenant, role) in [
        ("token-admin-acme", "acme", "admin"),
        ("token-user-acme", "acme", "user"),
        ("token-admin-globex", "globex", "admin"),
        ("token-user-globex", "globex", "user"),
    ] {
        m.insert(
            tok.to_string(),
            TokenInfo {
                tenant: tenant.to_string(),
                role: role.to_string(),
            },
        );
    }
    m
}

pub const PUBLIC_PATHS: &[&str] = &["/api/health", "/api/v1/orders", "/api/v2/orders"];

/// AI model cost in $/token. BUG 28/34: money as f64.
pub fn model_costs() -> HashMap<String, f64> {
    let mut m = HashMap::new();
    m.insert("gpt-4".to_string(), 0.00003);
    m.insert("gpt-3.5-turbo".to_string(), 0.000002);
    m.insert("claude-3-opus".to_string(), 0.000015);
    m.insert("claude-3-sonnet".to_string(), 0.000003);
    m
}

pub fn tenant_budgets() -> HashMap<String, f64> {
    let mut m = HashMap::new();
    m.insert("acme".to_string(), 100.0);
    m.insert("globex".to_string(), 50.0);
    m
}
