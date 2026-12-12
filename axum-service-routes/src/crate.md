# Declarative routing for Axum

Actix-web inspired routing syntax for Axum.
Register services explicitly, group methods into resources, nested scope,
and optionally collect OpenAPI documentation from the same registration hierarchy.

## Getting started

With Rust 1.88.0 or later (edition 2024), add Axum 0.8 and this library as
normal dependencies; add Tokio and Tower HTTP as needed by your application.
The runtime and macro crates are currently unpublished; use local path dependencies.

```
use axum::Router;
use axum_service_routes::{ServiceRouter, web};
let app: Router = Router::new().service(
    web::resource("/users").route(web::get().to(|| async { "Users" })),
);
```

The default `macros` feature also enables attribute routing. This complete
server uses native Axum for serving and middleware:

```rust
# #[cfg(feature = "macros")]
# {
use axum::Router;
use axum_service_routes::{get, ServiceRouter};
use tower_http::trace::TraceLayer;
#[get("/health")]
async fn health() -> &'static str { "OK" }
#[tokio::main]
async fn main() -> std::io::Result<()> {
    let app = Router::new().service(health).layer(TraceLayer::new_for_http());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:8080").await?;
    axum::serve(listener, app).await
}
# }
```

## Routing attributes

Single-method attributes: `get`, `post`, `put`, `patch`, `delete`, `head`,
`options`, `trace`, `connect`. For multiple methods use only
`#[route("/path", methods(GET, POST))]`. Identifiers inside `methods` are
case-insensitive. Use Axum 0.8 paths (`/{id}`, `/{*rest}`), not legacy `/:id`.
The handler must be a safe, non-generic async free function.

| Option | Meaning |
| --- | --- |
| path | Required literal path |
| `methods(...)` | Required on `route`; forbidden on fixed-method attributes |
| `state = AppState` | Concrete missing state type |
| `name = "users.find"` | Metadata name; defaults to handler identifier |
| `customize = function` | Transform native MethodRouter before layers |
| `middleware(...)` | Ordered Tower layers, first listed receives request first |
| `openapi(...)` | Explicit Utoipa options, optional feature |

```rust
# #[cfg(feature = "macros")]
# {
use axum::Router;
use axum_service_routes::{route, ServiceRouter};
#[route("/status", methods(GET, POST), name = "status")]
async fn status() -> &'static str { "OK" }
assert_eq!(status::METADATA.methods, &["GET", "POST"]);
let _: Router = Router::new().service(status);
# }
```

The name becomes a unit service struct; call `status::handler()` for direct
handler tests, or use it with native Axum. The original function visibility is
retained. Direct `cfg` propagates to generated items; put `cfg_attr` before
the route attribute or on an enclosing module. Stacked route attributes are
not the supported way to combine methods. Other procedural macros may depend on
free-function placement; interoperability is not universal.

## Resources, scopes and reusable configuration

See [`web`] for method builders, resources and scopes. Native `MethodRouter`
values can be mixed with resource builders. Native routers can also be
registered as services (merged). A scope uses native nesting, including its
path and trailing-slash semantics. Do not assume `/foo` and `/foo/` are equal.

```
use axum::Router;
use axum_service_routes::{ServiceRouter, web};
fn configure<R: ServiceRouter<()>>(router: R) -> R {
    router.service(web::resource("/health").route(web::get().to(|| async { "OK" })))
}
let _: Router = Router::new().service(web::scope("/api").configure(configure));
```

`configure` receives the current builder; `configure_router` on scopes and
OpenAPI builders receives a native Axum router. Resource `configure` receives a
native method router. Native routes added through escape hatches are not
tracked by the documentation collector.

## Controllers and application state

Controllers collect directly attributed functions in an inline module.
They generate `controller()`, `PREFIX`, `routes()` and, when enabled,
`openapi()`. Register the controller explicitly. The prefix is relative to its
parent scope. Nested modules and arbitrarily aliased attributes are not discovered.
Use direct `cfg`, not `cfg_attr` on controller functions.

```rust
# #[cfg(feature = "macros")]
# {
use axum::{Router, extract::State};
use axum_service_routes::{controller, ServiceRouter};
#[derive(Clone)]
struct AppState { name: String }
#[controller("/users", state = AppState)]
mod users {
    use super::*;
    #[get("/")]
    async fn list(State(state): State<AppState>) -> String { state.name }
}
let _: Router = Router::<AppState>::new().service(users::controller())
    .with_state(AppState { name: "users".into() });
# }
```

`Router<S>` denotes a router missing state `S`; supply it with `with_state`
before serving. State must satisfy Axum's bounds. Explicitly declare the router
state on a stateful route or its controller; substates use native `FromRef`.
Stateless handlers can register with arbitrary compatible state. `routes()`
and [`RouteMetadata`] describe declarations, not the entire live routing table.
Implicit HEAD, native/customized routes and enclosing scope prefixes are not
part of per-handler metadata.

## Middleware and security

Use native Tower `Layer` and `Service`, including Tower HTTP. Attribute layers
are applied after route customization; controller layers are applied after all
controller registrations and customization. Lists execute in written order.
Native builder layers apply only to services already registered. Register every
protected route before attaching authentication. A handler registered outside
its controller does not inherit controller authentication.

```
use axum::{Router, middleware::{self, Next}, extract::Request,
    http::StatusCode};
use axum_service_routes::{ServiceRouter, web};
async fn deny(_: Request, _: Next) -> StatusCode { StatusCode::UNAUTHORIZED }
let _: Router = Router::new().service(web::scope("/private")
    .service(web::resource("/users").route(web::get().to(|| async { "users" })))
    .route_layer(middleware::from_fn(deny)));
```

Method-level `route_layer` covers matched methods; router-level `route_layer`
can still execute on a method mismatch at a matched path. `layer` includes
fallbacks. Empty `route_layer` targets panic. Use native error handling such as
`HandleErrorLayer` for fallible Tower services. Arrange CORS preflight before
restrictive authentication where appropriate. Middleware that must execute
before routing belongs outside the native router.

## Optional OpenAPI

With `openapi`, annotate handlers with `openapi(responses(...), tag = "Users")`.
The path and methods come from routing declarations. Controller
`openapi(tag = "Users")` provides a default tag for explicitly documented
handlers. Use `openapi::OpenApiRouter` with the same `ServiceRouter` configuration;
nested scope and controller prefixes are collected automatically. `split`,
`finish`, `into_router` and `into_openapi` allow separate publication decisions.
See the OpenAPI module when enabled for executable examples.

Utoipa 6 must be a direct compatible dependency in a documented consumer.
Swagger UI 10 is optional and belongs to the consumer. For CI/CD, export the
native document with `to_pretty_json()` and `std::fs::write`; no server or state
instance is needed, but router construction and customizers still execute.
