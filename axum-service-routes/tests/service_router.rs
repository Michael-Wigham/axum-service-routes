#![cfg(feature = "macros")]
use axum::{Router, body::Body, http::Request};
use axum_service_routes::{ServiceRouter, get, web};
use tower::ServiceExt;

#[get("/health", openapi(responses((status = 200, description = "OK"))))]
async fn health() -> &'static str {
    "OK"
}

#[get("/ready", openapi(responses((status = 200, description = "Ready"))))]
async fn ready() -> &'static str {
    "OK"
}

fn configure<R: ServiceRouter<()>>(router: R) -> R {
    router
        .service(ready)
        .service(web::scope("/api").service(health))
}

#[tokio::test]
async fn shared_configuration_on_native_router_and_scope() {
    let app: Router = Router::new().configure(configure);
    for path in ["/ready", "/api/health"] {
        let response = app
            .clone()
            .oneshot(Request::builder().uri(path).body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), 200);
    }
}

#[cfg(feature = "openapi")]
#[test]
fn shared_configuration_collects_nested_docs() {
    use axum_service_routes::openapi::{OpenApiRouter, empty};
    let spec = OpenApiRouter::new(empty())
        .configure(configure)
        .into_openapi();
    for path in ["/ready", "/api/health"] {
        assert!(spec.paths.paths.contains_key(path));
    }
}
