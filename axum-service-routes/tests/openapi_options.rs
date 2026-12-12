#![cfg(feature = "macros")]
use axum::{Router, body::Body, http::Request};
use axum_service_routes::{ServiceRouter, controller, route};
use tower::ServiceExt;

#[route("/status", methods(GET, POST), openapi(responses((status = 200, description = "OK"))))]
async fn status() -> &'static str {
    "OK"
}

#[controller("/api", openapi(tag = "API"))]
mod api {
    #[route("/status", methods(get, POST), openapi(responses((status = 200, description = "OK"))))]
    async fn status() -> &'static str {
        "OK"
    }
}

#[tokio::test]
async fn annotations_do_not_change_routing() {
    let app: Router = Router::new().service(status).service(api::controller());
    for path in ["/status", "/api/status"] {
        for method in ["GET", "POST"] {
            assert_eq!(
                app.clone()
                    .oneshot(
                        Request::builder()
                            .method(method)
                            .uri(path)
                            .body(Body::empty())
                            .unwrap()
                    )
                    .await
                    .unwrap()
                    .status(),
                200
            );
        }
    }
}

#[cfg(feature = "openapi")]
#[test]
fn combined_operations_exist() {
    use utoipa::openapi::path::HttpMethod;
    for (path, doc) in [
        ("/status", status::openapi()),
        ("/api/status", api::openapi()),
    ] {
        let get = doc.paths.get_path_operation(path, HttpMethod::Get).unwrap();
        let post = doc
            .paths
            .get_path_operation(path, HttpMethod::Post)
            .unwrap();
        assert_ne!(get.operation_id, post.operation_id);
    }
}

#[derive(Clone)]
struct AppState;

#[controller("/stateful", state = AppState)]
mod stateful {
    use super::AppState;
    #[get("/", openapi(responses((status = 200, description = "OK"))))]
    async fn index(_: axum::extract::State<AppState>) -> &'static str {
        "OK"
    }
}

fn configure<R: ServiceRouter<AppState>>(router: R) -> R {
    router.service(status).service(
        axum_service_routes::web::scope("/outer/")
            .service(api::controller())
            .service(stateful::controller())
            .service(
                axum_service_routes::web::resource("/plain")
                    .route(axum_service_routes::web::get().to(|| async { "plain" })),
            ),
    )
}

#[tokio::test]
async fn shared_configuration_runs_without_documentation_endpoints() {
    let app: Router = configure(Router::<AppState>::new()).with_state(AppState);
    for (path, expected) in [
        ("/outer/stateful", 200),
        ("/outer/api/status", 200),
        ("/outer/plain", 200),
        ("/openapi.json", 404),
    ] {
        let response = app
            .clone()
            .oneshot(Request::builder().uri(path).body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), expected);
    }
}

#[cfg(feature = "openapi")]
#[test]
fn standalone_export_needs_no_state_or_tokio() {
    use axum_service_routes::openapi::{OpenApiRouter, empty};
    let spec = configure(OpenApiRouter::<AppState>::new(empty())).into_openapi();
    for path in ["/status", "/outer/api/status", "/outer/stateful"] {
        assert!(spec.paths.paths.contains_key(path), "missing {path}");
    }
    assert!(!spec.paths.paths.contains_key("/outer/plain"));
    assert!(!spec.paths.paths.contains_key("/openapi.json"));
}

#[cfg(feature = "openapi")]
#[tokio::test]
async fn split_and_finish_return_native_router() {
    use axum_service_routes::openapi::{OpenApiRouter, empty};
    let (router, spec) = configure(OpenApiRouter::<AppState>::new(empty())).split();
    assert!(spec.paths.paths.contains_key("/outer/stateful"));
    let app: Router = router.with_state(AppState);
    let response = app
        .oneshot(
            Request::builder()
                .uri("/outer/stateful")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    let count =
        configure(OpenApiRouter::<AppState>::new(empty())).finish(|_, spec| spec.paths.paths.len());
    assert_eq!(count, 3);
    let _: Router<AppState> = configure(OpenApiRouter::<AppState>::new(empty())).into_router();
}
