# axum-service-routes

Declarative, Actix-web inspired routing for native Axum. Define a route's path and
method next to its handler, compose resources and controllers, and reuse the
same routing configuration for a production server or optional OpenAPI export.

This is a routing extension, not another HTTP framework.

## Quick start

Rust 1.88.0 (edition 2024), Axum 0.8, Tower 0.5.

```toml
[dependencies]
axum = "0.8"
axum-service-routes = { path = "../axum-service-routes/axum-service-routes" }
tokio = { version = "1", features = ["macros", "rt-multi-thread", "net"] }
```

```rust
use axum::Router;
use axum_service_routes::{get, ServiceRouter, web};

#[get("/health")]
async fn health() -> &'static str { "OK" }

#[tokio::main]
async fn main() -> std::io::Result<()> {
    let app = Router::new().service(health).service(
        web::resource("/users").route(web::get().to(|| async { "Users" }))
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:8080").await?;
    axum::serve(listener, app).await
}
```

## Features

- HTTP attributes, combined `methods(GET, POST)` routes, scopes and resources.
- Inline controllers, native state and middleware, reusable `ServiceRouter` configuration.
- Optional OpenAPI collection, export and independent Swagger UI publication.
- `macros` enabled by default; `openapi` opt-in (Utoipa 6).

## Documentation and examples

Rustdoc is the authoritative developer documentation, including architecture,
macro grammar, middleware semantics, transport compatibility and limitations.

```sh
cargo doc --workspace --all-features --no-deps --open
cargo test --workspace --doc --all-features
cargo run -p axum-service-routes --example basic
```

See [examples](examples/README.md) for runnable applications. The runtime crate
also provides ordinary Cargo example targets. The only fixture is an external
renamed-dependency regression test.
