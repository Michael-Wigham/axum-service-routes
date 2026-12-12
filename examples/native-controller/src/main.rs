use axum::{Router, http::StatusCode, middleware::Next, response::Response};
use axum_service_routes::ServiceRouter;

// A native Rust declaration: neither rustc nor the IDE needs our macro to
// resolve this file. Every child source module uses the same pattern.
mod chat;

#[derive(Clone)]
pub(crate) struct AppState {
    pub(crate) server_name: String,
}

async fn authenticate(req: axum::extract::Request, next: Next) -> Result<Response, StatusCode> {
    if req.headers().contains_key("x-test-auth") {
        Ok(next.run(req).await)
    } else {
        Err(StatusCode::UNAUTHORIZED)
    }
}

fn app() -> Router {
    Router::<AppState>::new()
        .service(chat::controller())
        .with_state(AppState {
            server_name: "Chat server".into(),
        })
}

#[tokio::main]
async fn main() -> std::io::Result<()> {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:8080").await?;
    axum::serve(listener, app()).await
}

#[cfg(test)]
mod tests;
