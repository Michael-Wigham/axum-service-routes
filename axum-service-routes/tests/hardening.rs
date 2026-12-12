use axum::{
    Router,
    body::Body,
    extract::Request,
    http::{Method, StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Response},
};
use axum_service_routes::{ServiceRouter, web};
use tower::ServiceExt;
use tower_http::cors::{Any, CorsLayer};

async fn auth(request: Request, next: Next) -> Response {
    if request
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        == Some("Bearer test-token")
    {
        next.run(request).await
    } else {
        StatusCode::UNAUTHORIZED.into_response()
    }
}

async fn call(app: &Router, method: Method, uri: &str, token: bool) -> Response {
    let mut req = Request::builder().method(method).uri(uri);
    if token {
        req = req.header(header::AUTHORIZATION, "Bearer test-token");
    }
    app.clone()
        .oneshot(req.body(Body::empty()).unwrap())
        .await
        .unwrap()
}

#[tokio::test]
async fn authentication_covers_every_registered_private_method() {
    let app: Router = Router::new()
        .service(
            web::scope("/private")
                .service(
                    web::resource("/users")
                        .route(web::get().to(|| async { "users" }))
                        .route(web::post().to(|| async { "created" })),
                )
                .service(web::resource("/admin").route(web::delete().to(|| async { "deleted" })))
                .route_layer(middleware::from_fn(auth)),
        )
        .service(web::resource("/health").route(web::get().to(|| async { "OK" })));
    for (method, path) in [
        (Method::GET, "/private/users"),
        (Method::HEAD, "/private/users"),
        (Method::POST, "/private/users"),
        (Method::DELETE, "/private/admin"),
    ] {
        assert_eq!(
            call(&app, method.clone(), path, false).await.status(),
            StatusCode::UNAUTHORIZED
        );
        assert_eq!(
            call(&app, method, path, true).await.status(),
            StatusCode::OK
        );
    }
    assert_eq!(
        call(&app, Method::GET, "/health", false).await.status(),
        StatusCode::OK
    );
    assert_eq!(
        call(&app, Method::GET, "/private/missing", false)
            .await
            .status(),
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn cors_preflight_runs_outside_authentication() {
    let app: Router = Router::new()
        .service(
            web::resource("/private")
                .route(web::post().to(|| async { "OK" }))
                .route_layer(middleware::from_fn(auth)),
        )
        .layer(
            CorsLayer::new()
                .allow_origin(Any)
                .allow_methods([Method::POST])
                .allow_headers([header::AUTHORIZATION]),
        );
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::OPTIONS)
                .uri("/private")
                .header(header::ORIGIN, "https://example.test")
                .header(header::ACCESS_CONTROL_REQUEST_METHOD, "POST")
                .header(header::ACCESS_CONTROL_REQUEST_HEADERS, "authorization")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert!(response.status().is_success());
    assert_eq!(response.headers()[header::ACCESS_CONTROL_ALLOW_ORIGIN], "*");
    assert_eq!(
        call(&app, Method::POST, "/private", false).await.status(),
        StatusCode::UNAUTHORIZED
    );
}

#[cfg(feature = "macros")]
mod macro_interop {
    use super::*;
    use axum_service_routes::get;

    #[get("/instrumented")]
    #[tracing::instrument]
    #[axum::debug_handler]
    async fn instrumented() -> &'static str {
        "OK"
    }

    #[cfg_attr(all(), get("/conditional"))]
    async fn conditional() -> &'static str {
        "OK"
    }

    #[tokio::test]
    async fn supported_attribute_combinations() {
        let app: Router = Router::new().service(instrumented).service(conditional);
        for path in ["/instrumented", "/conditional"] {
            assert_eq!(
                call(&app, Method::GET, path, false).await.status(),
                StatusCode::OK
            );
        }
    }
}
