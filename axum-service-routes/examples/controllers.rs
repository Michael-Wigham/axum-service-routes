use axum::{
    Json, Router,
    extract::{FromRef, Path, Request, State},
    http::{StatusCode, header},
    middleware::{self, Next},
    response::Response,
};
use axum_service_routes::{ServiceRouter, controller, get, web};
use serde::Deserialize;
use tower_http::trace::TraceLayer;

#[derive(Clone)]
struct Settings {
    service_name: String,
}
#[derive(Clone, FromRef)]
struct AppState {
    settings: Settings,
}

// Demo credential only. Replace with real authentication in applications.
async fn require_admin(req: Request, next: Next) -> Result<Response, StatusCode> {
    if req
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        != Some("Bearer demo-admin")
    {
        return Err(StatusCode::UNAUTHORIZED);
    }
    Ok(next.run(req).await)
}

#[controller("/users", state = AppState)]
mod users {
    use super::*;

    #[derive(Deserialize)]
    struct CreateUser {
        name: String,
    }

    #[get("/", name = "users.list")]
    async fn list(State(settings): State<Settings>) -> String {
        format!("{}: User list", settings.service_name)
    }

    #[get("/{id}")]
    async fn find(Path(id): Path<u64>) -> String {
        format!("User {id}")
    }

    #[post("/", middleware(middleware::from_fn(require_admin)))]
    async fn create(Json(user): Json<CreateUser>) -> (StatusCode, String) {
        (StatusCode::CREATED, format!("Created {}", user.name))
    }
}

#[get("/health")]
async fn health() -> &'static str {
    "OK"
}

#[tokio::main]
async fn main() -> std::io::Result<()> {
    tracing_subscriber::fmt::init();
    for route in users::routes() {
        println!(
            "{} {:?} {} (controller {})",
            route.name,
            route.methods,
            route.path,
            users::PREFIX
        );
    }
    let app: Router = Router::<AppState>::new()
        .service(health)
        .service(web::scope("/api/v1").service(users::controller()))
        .layer(TraceLayer::new_for_http())
        .with_state(AppState {
            settings: Settings {
                service_name: "Example API".into(),
            },
        });
    let listener = tokio::net::TcpListener::bind("127.0.0.1:8080").await?;
    axum::serve(listener, app).await
}
