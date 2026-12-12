#![cfg(feature = "macros")]
use axum::{
    Router,
    body::{Body, to_bytes},
    extract::{FromRef, Path, Query, Request, State},
    http::{Method, StatusCode},
    middleware::{self, Next},
    routing::MethodRouter,
};
use axum_service_routes::{ServiceRouter, get, post, route, web};
use serde::Deserialize;
use tower::ServiceExt;

#[get("/health")]
async fn health() -> &'static str {
    "OK"
}

#[derive(Clone)]
struct Config(String);
#[derive(Clone, FromRef)]
struct AppState {
    config: Config,
}

#[derive(Deserialize)]
struct Params {
    prefix: String,
}

#[get("/users/{id}", state = AppState)]
async fn user(
    State(config): State<Config>,
    Path(id): Path<u32>,
    Query(params): Query<Params>,
) -> String {
    format!("{} {} {id}", config.0, params.prefix)
}

#[post("/health")]
async fn health_post() -> StatusCode {
    StatusCode::CREATED
}

#[route("/multi", methods(GET, POST))]
async fn multiple() -> &'static str {
    "multi"
}

async fn deny(_: Request, _: Next) -> StatusCode {
    StatusCode::FORBIDDEN
}
fn protect<S: Clone + Send + Sync + 'static>(router: MethodRouter<S>) -> MethodRouter<S> {
    router.route_layer(middleware::from_fn(deny))
}

#[get("/admin", customize = protect)]
async fn admin() -> &'static str {
    "secret"
}

#[get("/disabled")]
#[cfg(any())]
async fn disabled() -> &'static str {
    "not compiled"
}

mod nested {
    #[axum_service_routes::get("/nested")]
    pub async fn endpoint() -> &'static str {
        "nested"
    }
}

async fn call(app: &Router, method: Method, path: &str) -> (StatusCode, String) {
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(method)
                .uri(path)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let status = res.status();
    let bytes = to_bytes(res.into_body(), 8192).await.unwrap();
    (status, String::from_utf8(bytes.to_vec()).unwrap())
}

#[tokio::test]
async fn attributes_mix_with_state_and_native_routes() {
    let app: Router = Router::<AppState>::new()
        .service(health)
        .service(health_post)
        .service(user)
        .service(multiple)
        .service(admin)
        .service(web::scope("/api").service(nested::endpoint))
        .route("/direct", axum::routing::get(health::handler))
        .with_state(AppState {
            config: Config("config".into()),
        });
    assert_eq!(
        call(&app, Method::GET, "/health").await,
        (StatusCode::OK, "OK".into())
    );
    assert_eq!(
        call(&app, Method::POST, "/health").await.0,
        StatusCode::CREATED
    );
    assert_eq!(
        call(&app, Method::GET, "/users/7?prefix=User").await.1,
        "config User 7"
    );
    assert_eq!(call(&app, Method::GET, "/multi").await.1, "multi");
    assert_eq!(call(&app, Method::POST, "/multi").await.1, "multi");
    assert_eq!(
        call(&app, Method::GET, "/admin").await.0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        call(&app, Method::GET, "/disabled").await.0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(call(&app, Method::GET, "/api/nested").await.1, "nested");
    assert_eq!(call(&app, Method::GET, "/direct").await.1, "OK");
    assert_eq!(health::handler().await, "OK");
}

#[tokio::test]
async fn native_stateful_middleware() {
    async fn check(
        State(config): State<Config>,
        request: Request,
        next: Next,
    ) -> axum::response::Response {
        use axum::response::IntoResponse;
        if config.0 == "allowed" {
            next.run(request).await
        } else {
            StatusCode::FORBIDDEN.into_response()
        }
    }
    let state = AppState {
        config: Config("denied".into()),
    };
    let app: Router = Router::<AppState>::new()
        .service(
            web::scope("/private")
                .service(health)
                .route_layer(middleware::from_fn_with_state(state.clone(), check)),
        )
        .service(health)
        .with_state(state);
    assert_eq!(
        call(&app, Method::GET, "/private/health").await.0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(call(&app, Method::GET, "/health").await.0, StatusCode::OK);
    assert_eq!(
        call(&app, Method::GET, "/private/missing").await.0,
        StatusCode::NOT_FOUND
    );
}
