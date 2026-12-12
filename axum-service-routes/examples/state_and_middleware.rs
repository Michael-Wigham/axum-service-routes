use axum::{
    Json, Router,
    extract::{FromRef, Path, Request, State},
    http::{StatusCode, header},
    middleware::{self, Next},
    response::Response,
};
use axum_service_routes::{ServiceRouter, get, web};
use serde::Deserialize;
use tower::ServiceBuilder;
use tower_http::{limit::RequestBodyLimitLayer, trace::TraceLayer};

#[derive(Clone)]
struct Settings {
    service_name: String,
}

#[derive(Clone, FromRef)]
struct AppState {
    settings: Settings,
}

#[get("/health")]
async fn health() -> &'static str {
    "OK"
}

#[get("/info", state = AppState)]
async fn info(State(settings): State<Settings>) -> String {
    settings.service_name
}

#[derive(Deserialize)]
struct CreateUser {
    name: String,
}

async fn create_user(Json(user): Json<CreateUser>) -> (StatusCode, String) {
    (StatusCode::CREATED, format!("Created {}", user.name))
}

async fn get_user(Path(id): Path<u64>, State(settings): State<Settings>) -> String {
    format!("{}: User {id}", settings.service_name)
}

// DEMO ONLY: this fixed credential illustrates middleware placement, not production auth.
async fn require_admin(request: Request, next: Next) -> Result<Response, StatusCode> {
    if request
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        != Some("Bearer demo-admin")
    {
        return Err(StatusCode::UNAUTHORIZED);
    }
    Ok(next.run(request).await)
}

#[tokio::main]
async fn main() -> std::io::Result<()> {
    tracing_subscriber::fmt::init();
    let app = Router::<AppState>::new()
        .service(health)
        .service(
            web::scope("/api/v1")
                .service(info)
                .service(
                    web::resource("/users")
                        .route(web::get().to(|| async { "User list" }))
                        .route(
                            web::post()
                                .to(create_user)
                                .route_layer(middleware::from_fn(require_admin)),
                        )
                        .layer(RequestBodyLimitLayer::new(1024)),
                )
                .service(web::resource("/users/{id}").route(web::get().to(get_user))),
        )
        .layer(ServiceBuilder::new().layer(TraceLayer::new_for_http()))
        .with_state(AppState {
            settings: Settings {
                service_name: "Example API".into(),
            },
        });
    let listener = tokio::net::TcpListener::bind("127.0.0.1:8080").await?;
    println!("Listening on http://127.0.0.1:8080 (demo auth only)");
    axum::serve(listener, app).await
}
