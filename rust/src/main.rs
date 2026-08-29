//! axum entrypoint. All wiring lives in the library crate (`build_router`) so
//! integration tests can construct the same app.
use interview_order_api::{build_router, state::AppState};

#[tokio::main]
async fn main() {
    let state = AppState::new();
    let app = build_router(state);

    let listener = tokio::net::TcpListener::bind("0.0.0.0:8080")
        .await
        .expect("bind 0.0.0.0:8080");
    println!("listening on http://0.0.0.0:8080");
    axum::serve(listener, app).await.expect("server error");
}
