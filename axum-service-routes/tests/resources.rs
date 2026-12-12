use axum::{
    Router,
    body::{Body, to_bytes},
    extract::{Path, Request},
    http::{Method, StatusCode, header},
    middleware::{self, Next},
    response::Response,
    routing,
};
use axum_service_routes::{ServiceRouter, web};
use tower::ServiceExt;
use tower_http::limit::RequestBodyLimitLayer;

async fn request(app: &Router, method: Method, path: &str) -> Response {
    app.clone()
        .oneshot(
            Request::builder()
                .method(method)
                .uri(path)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap()
}

async fn body(response: Response) -> String {
    String::from_utf8(to_bytes(response.into_body(), 8192).await.unwrap().to_vec()).unwrap()
}

async fn deny(_: Request, _: Next) -> StatusCode {
    StatusCode::UNAUTHORIZED
}

#[tokio::test]
async fn mixed_routing_and_method_fallbacks() {
    let app: Router = Router::new()
        .service(
            web::resource("/users")
                .route(web::get().to(|| async { "list" }))
                .route(web::post().to(|| async { (StatusCode::CREATED, "created") })),
        )
        .route("/native", routing::get(|| async { "native" }));
    assert_eq!(
        body(request(&app, Method::GET, "/users").await).await,
        "list"
    );
    assert_eq!(
        request(&app, Method::POST, "/users").await.status(),
        StatusCode::CREATED
    );
    let head = request(&app, Method::HEAD, "/users").await;
    assert_eq!(head.status(), StatusCode::OK);
    assert_eq!(body(head).await, "");
    let invalid = request(&app, Method::DELETE, "/users").await;
    assert_eq!(invalid.status(), StatusCode::METHOD_NOT_ALLOWED);
    let allow = invalid
        .headers()
        .get(header::ALLOW)
        .unwrap()
        .to_str()
        .unwrap();
    assert!(allow.split(',').any(|s| s.trim() == "GET"));
    assert!(allow.split(',').any(|s| s.trim() == "POST"));
    assert_eq!(
        request(&app, Method::GET, "/missing").await.status(),
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        body(request(&app, Method::GET, "/native").await).await,
        "native"
    );
}

#[tokio::test]
async fn method_middleware_is_isolated() {
    let app: Router = Router::new().service(
        web::resource("/users")
            .route(web::get().to(|| async { "public" }))
            .route(
                web::post()
                    .to(|| async { "private" })
                    .route_layer(middleware::from_fn(deny)),
            ),
    );
    assert_eq!(
        request(&app, Method::GET, "/users").await.status(),
        StatusCode::OK
    );
    assert_eq!(
        request(&app, Method::POST, "/users").await.status(),
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        request(&app, Method::PUT, "/users").await.status(),
        StatusCode::METHOD_NOT_ALLOWED
    );
    assert_eq!(
        request(&app, Method::GET, "/missing").await.status(),
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn scope_resource_and_global_middleware_order() {
    async fn global(req: Request, next: Next) -> Response {
        let mut res = next.run(req).await;
        res.headers_mut()
            .append("x-order", "global".parse().unwrap());
        res
    }
    async fn scope(req: Request, next: Next) -> Response {
        let mut res = next.run(req).await;
        res.headers_mut()
            .append("x-order", "scope".parse().unwrap());
        res
    }
    async fn resource(req: Request, next: Next) -> Response {
        let mut res = next.run(req).await;
        res.headers_mut()
            .append("x-order", "resource".parse().unwrap());
        res
    }
    async fn method(req: Request, next: Next) -> Response {
        let mut res = next.run(req).await;
        res.headers_mut()
            .append("x-order", "method".parse().unwrap());
        res
    }
    let app: Router = Router::new()
        .service(
            web::scope("/api")
                .service(
                    web::scope("/v1").service(
                        web::resource("/users/{id}")
                            .route(
                                web::get()
                                    .to(|Path(id): Path<u64>| async move { id.to_string() })
                                    .route_layer(middleware::from_fn(method)),
                            )
                            .route_layer(middleware::from_fn(resource)),
                    ),
                )
                .route_layer(middleware::from_fn(scope)),
        )
        .route("/health", routing::get(|| async { "OK" }))
        .layer(middleware::from_fn(global));
    let res = request(&app, Method::GET, "/api/v1/users/7").await;
    let order: Vec<_> = res
        .headers()
        .get_all("x-order")
        .iter()
        .map(|v| v.to_str().unwrap())
        .collect();
    assert_eq!(order, ["method", "resource", "scope", "global"]);
    assert_eq!(body(res).await, "7");
    let health = request(&app, Method::GET, "/health").await;
    assert_eq!(health.headers().get_all("x-order").iter().count(), 1);
    assert_eq!(
        request(&app, Method::GET, "/api/v1/missing").await.status(),
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn layers_do_not_retroactively_apply_to_new_methods_or_routes() {
    let resource = web::resource("/users")
        .route(web::get().to(|| async { "private" }))
        .route_layer(middleware::from_fn(deny))
        .route(web::post().to(|| async { "public" }));
    let app: Router = Router::new()
        .service(resource)
        .route_layer(middleware::from_fn(deny))
        .route("/late", routing::get(|| async { "public" }));
    assert_eq!(
        request(&app, Method::GET, "/users").await.status(),
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        request(&app, Method::GET, "/late").await.status(),
        StatusCode::OK
    );
    let only_resource: Router = Router::new().service(
        web::resource("/users")
            .route(web::get().to(|| async { "private" }))
            .route_layer(middleware::from_fn(deny))
            .route(web::post().to(|| async { "public" })),
    );
    assert_eq!(
        request(&only_resource, Method::POST, "/users")
            .await
            .status(),
        StatusCode::OK
    );
}

#[tokio::test]
async fn tower_http_body_limit() {
    let app: Router = Router::new().service(
        web::resource("/upload")
            .route(web::post().to(|data: String| async move { data }))
            .layer(RequestBodyLimitLayer::new(4)),
    );
    let res = app
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/upload")
                .header(header::CONTENT_LENGTH, "5")
                .body(Body::from("12345"))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::PAYLOAD_TOO_LARGE);
}

#[tokio::test]
async fn configure_and_native_merge() {
    let native: Router = Router::new().route("/native", routing::get(|| async { "native" }));
    let app: Router = Router::new()
        .service(native)
        .configure(|r| {
            r.service(
                web::scope("/api")
                    .configure_router(|r| r.route("/hello", routing::get(|| async { "hello" }))),
            )
        })
        .fallback(|| async { (StatusCode::NOT_FOUND, "custom") });
    assert_eq!(
        body(request(&app, Method::GET, "/api/hello").await).await,
        "hello"
    );
    assert_eq!(
        body(request(&app, Method::GET, "/missing").await).await,
        "custom"
    );
}

#[test]
#[should_panic]
fn duplicate_methods_panic_like_axum() {
    let _: Router = Router::new().service(
        web::resource("/users")
            .route(web::get().to(|| async {}))
            .route(web::get().to(|| async {})),
    );
}

#[tokio::test]
async fn existing_tower_service_and_method_fallback() {
    let svc = tower::service_fn(|_: Request| async {
        Ok::<_, std::convert::Infallible>((StatusCode::OK, "tower service"))
    });
    let app: Router = Router::new().service(
        web::resource("/service")
            .route(web::get().to_service(svc))
            .fallback(|| async { (StatusCode::METHOD_NOT_ALLOWED, "custom method fallback") }),
    );
    assert_eq!(
        body(request(&app, Method::GET, "/service").await).await,
        "tower service"
    );
    assert_eq!(
        body(request(&app, Method::POST, "/service").await).await,
        "custom method fallback"
    );
}
