//! Auth middleware (order 2). Bearer token -> tenant/role in request extensions.
//!
//! BUG 12: token compared via HashMap lookup + equality — not constant-time
//! (timing side-channel).
//! BUG 13: only POST to /orders is role-checked; DELETE is never authorized, so
//! any authenticated user can delete.
use axum::{
    body::Body,
    extract::State,
    http::{Method, Request, StatusCode},
    middleware::Next,
    response::{IntoResponse, Response},
};

use crate::config::{valid_tokens, PUBLIC_PATHS};
use crate::state::AppState;

#[derive(Clone)]
pub struct AuthContext {
    pub tenant_id: String,
    pub user_role: String,
}

pub async fn auth(
    State(_st): State<AppState>,
    mut req: Request<Body>,
    next: Next,
) -> Response {
    let path = req.uri().path().to_string();

    if PUBLIC_PATHS.contains(&path.as_str()) {
        return next.run(req).await;
    }

    let auth_header = req
        .headers()
        .get("Authorization")
        .and_then(|v| v.to_str().ok())
        .map(|s| s.to_string());

    let token = match auth_header {
        Some(h) if h.starts_with("Bearer ") => h[7..].to_string(),
        _ => return unauthorized("Missing or invalid Authorization header"),
    };

    // BUG 12: non-constant-time lookup + compare.
    let tokens = valid_tokens();
    let info = match tokens.get(&token) {
        Some(i) => i.clone(),
        None => return unauthorized("Invalid token"),
    };

    let method = req.method().clone();

    // BUG 13: only POST is authorized; DELETE falls through unchecked.
    if method == Method::POST && path.contains("/orders") {
        if info.role != "admin" && info.role != "user" {
            return (
                StatusCode::FORBIDDEN,
                Body::from("{\"error\":\"Forbidden\",\"message\":\"Insufficient permissions\"}"),
            )
                .into_response();
        }
    }

    req.extensions_mut().insert(AuthContext {
        tenant_id: info.tenant,
        user_role: info.role,
    });

    next.run(req).await
}

fn unauthorized(msg: &str) -> Response {
    (
        StatusCode::UNAUTHORIZED,
        Body::from(format!("{{\"error\":\"Unauthorized\",\"message\":\"{}\"}}", msg)),
    )
        .into_response()
}
