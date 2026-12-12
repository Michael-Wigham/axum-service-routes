#![cfg(feature = "macros")]
use axum::{
    Router,
    body::{Body, to_bytes},
    extract::{FromRef, Path, Request, State},
    http::{Method, StatusCode},
    middleware::{self, Next},
    response::Response,
};
use axum_service_routes::{ServiceRouter, controller, get, web};
use tower::ServiceExt;

#[derive(Clone)]
struct Settings(String);
#[derive(Clone, FromRef)]
struct AppState {
    settings: Settings,
}

async fn auth(req: Request, next: Next) -> Result<Response, StatusCode> {
    if req.headers().contains_key("x-test-auth") {
        Ok(next.run(req).await)
    } else {
        Err(StatusCode::UNAUTHORIZED)
    }
}
async fn admin(req: Request, next: Next) -> Result<Response, StatusCode> {
    if req.headers().contains_key("x-test-admin") {
        Ok(next.run(req).await)
    } else {
        Err(StatusCode::FORBIDDEN)
    }
}

#[controller("/users", state = AppState, middleware(middleware::from_fn(auth)))]
mod users {
    use super::*;
    #[get("/", name = "users.list")]
    pub async fn list(State(settings): State<Settings>) -> String {
        settings.0
    }
    #[axum_service_routes::get("/{id}")]
    async fn find(Path(id): Path<u32>) -> String {
        id.to_string()
    }
    #[post("/", middleware(middleware::from_fn(admin)))]
    async fn create() -> StatusCode {
        StatusCode::CREATED
    }
    #[route("/status", methods(GET, POST))]
    async fn status() -> &'static str {
        "status"
    }
    #[get("/disabled")]
    #[cfg(any())]
    async fn disabled() -> &'static str {
        "disabled"
    }
    fn helper() -> &'static str {
        "helper"
    }
    #[get("/helper")]
    async fn with_helper() -> &'static str {
        helper()
    }
}

#[controller("/public")]
mod public {
    #[get("/")]
    pub async fn index() -> &'static str {
        "public"
    }
}

#[get("/health")]
async fn health() -> &'static str {
    "OK"
}

async fn call(
    app: &Router,
    method: Method,
    path: &str,
    authenticated: bool,
    administrator: bool,
) -> (StatusCode, String) {
    let mut request = Request::builder().method(method).uri(path);
    if authenticated {
        request = request.header("x-test-auth", "1");
    }
    if administrator {
        request = request.header("x-test-admin", "1");
    }
    let response = app
        .clone()
        .oneshot(request.body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let body = to_bytes(response.into_body(), 8192).await.unwrap();
    (status, String::from_utf8(body.to_vec()).unwrap())
}

#[tokio::test]
async fn controllers_inherit_state_and_compose_with_native_routes() {
    let app: Router = Router::<AppState>::new()
        .service(health)
        .service(public::controller())
        .service(web::scope("/api/v1").service(users::controller()))
        .route("/native", axum::routing::get(public::index::handler))
        .with_state(AppState {
            settings: Settings("list".into()),
        });
    assert_eq!(
        call(&app, Method::GET, "/api/v1/users", true, false).await,
        (StatusCode::OK, "list".into())
    );
    assert_eq!(
        call(&app, Method::GET, "/api/v1/users/42", true, false)
            .await
            .1,
        "42"
    );
    assert_eq!(
        call(&app, Method::GET, "/api/v1/users/helper", true, false)
            .await
            .1,
        "helper"
    );
    for method in [Method::GET, Method::HEAD, Method::POST] {
        assert_eq!(
            call(&app, method, "/api/v1/users", false, false).await.0,
            StatusCode::UNAUTHORIZED
        );
    }
    assert_eq!(
        call(&app, Method::POST, "/api/v1/users", true, false)
            .await
            .0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        call(&app, Method::POST, "/api/v1/users", true, true)
            .await
            .0,
        StatusCode::CREATED
    );
    for method in [Method::GET, Method::POST] {
        assert_eq!(
            call(&app, method, "/api/v1/users/status", true, false)
                .await
                .1,
            "status"
        );
    }
    assert_eq!(
        call(&app, Method::GET, "/api/v1/users/disabled", true, false)
            .await
            .0,
        StatusCode::BAD_REQUEST
    ); // dynamic id route matches, extractor rejects
    assert_eq!(
        call(
            &app,
            Method::GET,
            "/api/v1/users/disabled/extra",
            false,
            false
        )
        .await
        .0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        call(&app, Method::DELETE, "/api/v1/users", true, false)
            .await
            .0,
        StatusCode::METHOD_NOT_ALLOWED
    );
    for path in ["/health", "/public", "/native"] {
        assert_eq!(
            call(&app, Method::GET, path, false, false).await.0,
            StatusCode::OK
        );
    }
    assert_eq!(public::index::handler().await, "public");
}

#[test]
fn metadata_is_explicit_and_cfg_aware() {
    assert_eq!(users::PREFIX, "/users");
    assert_eq!(users::list::METADATA.name, "users.list");
    assert_eq!(users::list::METADATA.path, "/");
    let routes = users::routes();
    assert_eq!(routes.len(), 5);
    assert_eq!(
        routes.iter().find(|r| r.name == "status").unwrap().methods,
        &["GET", "POST"]
    );
    assert!(!routes.iter().any(|r| r.name == "disabled"));
    assert_eq!(health::METADATA.methods, &["GET"]);
}

#[get(
    "/ordered",
    middleware(middleware::from_fn(auth), middleware::from_fn(admin))
)]
async fn ordered() -> &'static str {
    "OK"
}

#[tokio::test]
async fn first_listed_method_layer_is_outermost() {
    let app: Router = Router::new().service(ordered);
    assert_eq!(
        call(&app, Method::GET, "/ordered", false, false).await.0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        call(&app, Method::GET, "/ordered", true, false).await.0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        call(&app, Method::GET, "/ordered", true, true).await.0,
        StatusCode::OK
    );
    assert_eq!(
        call(&app, Method::POST, "/ordered", false, false).await.0,
        StatusCode::METHOD_NOT_ALLOWED
    );
}

fn add_extra<S: Clone + Send + Sync + 'static>(router: Router<S>) -> Router<S> {
    router.route("/extra", axum::routing::get(|| async { "extra" }))
}
#[controller("/configured", customize = super::add_extra, middleware(middleware::from_fn(super::auth), middleware::from_fn(super::admin)))]
mod configured {
    use axum::middleware;
    #[get("/")]
    async fn index() -> &'static str {
        "index"
    }
}

#[tokio::test]
async fn controller_customization_precedes_all_layers() {
    let app: Router = Router::new().service(configured::controller());
    for path in ["/configured", "/configured/extra"] {
        assert_eq!(
            call(&app, Method::GET, path, false, false).await.0,
            StatusCode::UNAUTHORIZED
        );
        assert_eq!(
            call(&app, Method::GET, path, true, false).await.0,
            StatusCode::FORBIDDEN
        );
        assert_eq!(
            call(&app, Method::GET, path, true, true).await.0,
            StatusCode::OK
        );
    }
    assert_eq!(configured::routes().len(), 1); // custom routes are not inspected
}

#[controller("/tree", state = AppState, middleware(middleware::from_fn(auth)), openapi(tag = "Tree"))]
mod tree {
    use super::{AppState, auth};
    use axum::middleware;

    #[controller("/branch", middleware(axum::middleware::from_fn(crate::admin)))]
    pub mod branch {
        #[controller("/leaf")]
        pub mod leaf {
            use crate::Settings;
            use axum::extract::State;
            #[get("/", openapi(responses((status = 200, description = "Leaf"))))]
            async fn index(State(settings): State<Settings>) -> String {
                settings.0
            }
        }
    }
    #[cfg(any())]
    #[controller("/disabled")]
    mod disabled {
        #[get("/")]
        async fn index() -> &'static str {
            "disabled"
        }
    }
}

#[tokio::test]
async fn recursive_inline_controllers_inherit_state_and_layers() {
    let app: Router = Router::<AppState>::new()
        .service(tree::controller())
        .with_state(AppState {
            settings: Settings("leaf".into()),
        });
    let path = "/tree/branch/leaf";
    assert_eq!(
        call(&app, Method::GET, path, false, false).await.0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        call(&app, Method::GET, path, true, false).await.0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        call(&app, Method::GET, path, true, true).await,
        (StatusCode::OK, "leaf".into())
    );
    assert_eq!(
        call(&app, Method::GET, "/tree/disabled", true, true)
            .await
            .0,
        StatusCode::NOT_FOUND
    );
    assert!(tree::routes().is_empty());
    assert_eq!(tree::branch::leaf::routes().len(), 1);
}

#[cfg(feature = "openapi")]
#[test]
fn recursive_inline_controller_openapi() {
    use axum_service_routes::openapi::{self, OpenApiRouter};
    let direct = tree::openapi();
    let collected = OpenApiRouter::<AppState>::new(openapi::empty())
        .service(tree::controller())
        .into_openapi();
    for spec in [direct, collected] {
        let op = spec
            .paths
            .get_path_operation("/tree/branch/leaf", utoipa::openapi::path::HttpMethod::Get)
            .unwrap();
        assert_eq!(op.tags.as_deref().unwrap(), &["Tree".to_string()]);
        assert!(!spec.paths.paths.contains_key("/tree/disabled"));
    }
}
