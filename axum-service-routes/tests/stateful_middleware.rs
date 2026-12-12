#![cfg(feature = "macros")]

use axum::{
    Router,
    body::{Body, to_bytes},
    extract::{Request, State},
    http::StatusCode,
    middleware::{self, Next},
    response::Response,
};
use axum_service_routes::{
    ServiceRouter, StatefulRoute, StatefulRouter, StatefulServiceRouter, controller,
    controller_module, get, web,
};
use tower::ServiceExt;

#[derive(Clone)]
struct AppState {
    token: String,
}

async fn mark(mut request: Request, next: Next) -> Response {
    request
        .headers_mut()
        .insert("x-marked", "yes".parse().unwrap());
    next.run(request).await
}

async fn authenticate(
    State(state): State<AppState>,
    request: Request,
    next: Next,
) -> Result<Response, StatusCode> {
    if request
        .headers()
        .get("x-marked")
        .and_then(|v| v.to_str().ok())
        != Some("yes")
    {
        return Err(StatusCode::FORBIDDEN);
    }
    if request
        .headers()
        .get("x-token")
        .and_then(|v| v.to_str().ok())
        != Some(state.token.as_str())
    {
        return Err(StatusCode::UNAUTHORIZED);
    }
    Ok(next.run(request).await)
}

#[get("/direct", state = AppState,
    middleware(middleware::from_fn(mark)),
    middleware_with_state(|state| middleware::from_fn_with_state(state.clone(), authenticate)),
    openapi(responses((status = 200, description = "OK"))))]
async fn direct(State(state): State<AppState>) -> String {
    state.token
}

#[controller("/parent", state = AppState, middleware(middleware::from_fn(mark)))]
mod parent {
    use super::*;

    #[controller("/child", middleware_with_state(|state| middleware::from_fn_with_state(state.clone(), authenticate)))]
    mod child {
        use super::*;
        #[get("/", openapi(responses((status = 200, description = "OK"))))]
        async fn index(State(state): State<AppState>) -> String {
            state.token
        }
    }

    #[get("/local", middleware_with_state(|state| middleware::from_fn_with_state(state.clone(), authenticate)),
        openapi(responses((status = 200, description = "OK"))))]
    async fn local() -> &'static str {
        "local"
    }
}

#[path = "support/stateful_child.rs"]
mod native_child;

mod native_parent {
    use super::*;
    controller_module! {
        ("/native", state = AppState, mounts_with_state(crate::native_child),
            middleware(middleware::from_fn(mark)));
        #[get("/")]
        async fn index() -> &'static str { "native" }
    }
}

#[get("/leaf", openapi(responses((status = 200, description = "OK"))))]
async fn leaf() -> &'static str {
    "leaf"
}

fn configure<R: StatefulServiceRouter<AppState>>(router: R) -> R {
    router
        .service_with_state(direct)
        .service_with_state(parent::controller_factory())
        .service_with_state(native_parent::controller_factory())
        .scope("/scope", |scope| {
            scope
                .service(leaf)
                .configure_router_with_state(|router, state| {
                    router
                        .route_layer(middleware::from_fn_with_state(state.clone(), authenticate))
                        .route_layer(middleware::from_fn(mark))
                })
        })
}

async fn call(app: &Router, path: &str, token: Option<&str>) -> (StatusCode, String) {
    let mut request = Request::builder().uri(path);
    if let Some(token) = token {
        request = request.header("x-token", token);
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
async fn construction_state_reaches_route_controller_and_scope_middleware() {
    let state = AppState {
        token: "secret".into(),
    };
    let app: Router = StatefulRouter::new(&state)
        .configure(configure)
        .into_router()
        .with_state(state);
    for (path, expected) in [
        ("/direct", "secret"),
        ("/parent/child", "secret"),
        ("/parent/local", "local"),
        ("/native/child", "secret"),
        ("/scope/leaf", "leaf"),
    ] {
        assert_eq!(
            call(&app, path, None).await.0,
            StatusCode::UNAUTHORIZED,
            "{path}"
        );
        assert_eq!(
            call(&app, path, Some("wrong")).await.0,
            StatusCode::UNAUTHORIZED,
            "{path}"
        );
        assert_eq!(
            call(&app, path, Some("secret")).await,
            (StatusCode::OK, expected.into()),
            "{path}"
        );
    }
    assert_eq!(call(&app, "/native", None).await.0, StatusCode::OK);
}

#[tokio::test]
async fn ordinary_router_and_scope_can_bind_state_explicitly() {
    let state = AppState {
        token: "secret".into(),
    };
    let app: Router = Router::<AppState>::new()
        .service(direct.bind(&state))
        .service(parent::controller(&state))
        .service(web::scope("/api").service_with_state(native_parent::controller_factory(), &state))
        .with_state(state);
    for path in ["/direct", "/parent/child", "/api/native/child"] {
        assert_eq!(call(&app, path, None).await.0, StatusCode::UNAUTHORIZED);
        assert_eq!(call(&app, path, Some("secret")).await.0, StatusCode::OK);
    }
}

#[cfg(feature = "openapi")]
#[test]
fn shared_configuration_exports_without_state_or_factory_execution() {
    use axum_service_routes::{
        openapi,
        stateful::{OpenApiCollector, factory},
    };
    let document = OpenApiCollector::<AppState>::new(openapi::empty())
        .configure(configure)
        .service_with_state(factory::<AppState, _, web::Scope<AppState>>(|_| {
            panic!("must not construct a route")
        }))
        .configure_router_with_state(|_, _| panic!("must not construct middleware"))
        .into_openapi();
    let state = AppState {
        token: "secret".into(),
    };
    let (_, runtime_document) = StatefulRouter::with_openapi(&state, openapi::empty())
        .configure(configure)
        .split();
    for path in [
        "/direct",
        "/parent/child",
        "/parent/local",
        "/native/child",
        "/scope/leaf",
    ] {
        assert!(document.paths.paths.contains_key(path), "{path}");
        assert!(runtime_document.paths.paths.contains_key(path), "{path}");
    }
    assert_eq!(
        document.paths.paths.keys().collect::<Vec<_>>(),
        runtime_document.paths.paths.keys().collect::<Vec<_>>()
    );
}
