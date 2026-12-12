use axum::{Router, extract::Path, response::IntoResponse, routing};
use axum_service_routes::{ServiceRouter, get, web};
use tower_http::trace::TraceLayer;

#[get("/health")]
async fn health_check() -> impl IntoResponse {
    "OK"
}

#[get("/users/{id}")]
async fn get_user(Path(id): Path<u64>) -> String {
    format!("User {id}")
}

#[tokio::main]
async fn main() -> std::io::Result<()> {
    tracing_subscriber::fmt::init();
    let app = Router::new()
        .service(health_check)
        .service(get_user)
        .service(
            web::resource("/users")
                .route(web::get().to(|| async { "User list" }))
                .route(web::post().to(|| async { "User created" })),
        )
        .route("/native", routing::get(|| async { "Native Axum" }))
        .layer(TraceLayer::new_for_http());

    let listener = tokio::net::TcpListener::bind("0.0.0.0:8080").await?;

    println!("Listening on http://0.0.0.0:8080");

    axum::serve(listener, app).await
}
