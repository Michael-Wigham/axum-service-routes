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
| `middleware_with_state(...)` | Ordered layer factories receiving `&AppState` at construction |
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

Controllers collect directly attributed functions and child controllers from inline tokens.
For separate files, prefer the native module API described below.
They generate `controller()`, `PREFIX`, `routes()` and, when enabled,
`openapi()`. Register the controller explicitly. The prefix is relative to its
parent scope. Nested modules and arbitrarily aliased attributes are not discovered.
Use direct `cfg`, not `cfg_attr` on controller functions.

```rust
# #[cfg(feature = "macros")]
# mod example {
use axum::{Router, extract::State};
use axum_service_routes::{controller, ServiceRouter};

#[derive(Clone)]
struct AppState {
    name: String,
}

#[controller("/users", state = AppState)]
mod users {
    use super::*;

    #[get("/")]
    async fn list(State(state): State<AppState>) -> String {
        state.name
    }
}

# pub fn run() {
let _: Router = Router::<AppState>::new()
    .service(users::controller())
    .with_state(AppState {
        name: "users".into(),
    });
# }
# }
# fn main() {
#     #[cfg(feature = "macros")]
#     example::run();
# }
```

### Nested controllers

Register the parent once to mount all its descendants. Child prefixes compose
using native Axum nesting; a child root handler maps to the child's mount path.
Children inherit the enclosing router state and OpenAPI tag unless overridden.
Explicit child state must be compatible with the parent (use `FromRef` for
substates). If a child needs explicit state, declare it on the parent too.
Parent middleware wraps the entire registered subtree, including child
middleware. Customizers still run after registration and before layers.
A controller may contain only child controllers, without direct handlers.

```rust
# #[cfg(feature = "macros")]
# {
use axum::Router;
use axum_service_routes::{controller, ServiceRouter};
#[controller("/chat")]
mod chat {
    #[controller("/rooms")]
    mod rooms {
        #[get("/")]
        async fn index() -> &'static str { "Rooms" }
    }
}
let _: Router = Router::new().service(chat::controller());
// GET /chat/rooms
assert!(chat::routes().is_empty());
# }
```

`routes()` intentionally remains direct-only declaration metadata; the
child's `routes()` and `PREFIX` are relative to that child. `openapi()` and
automatic OpenAPI collection include descendants with composed paths.
Direct `cfg` is propagated to registration and documentation. As with
ordinary scopes, applying route middleware to an entirely empty router panics.

### Native controllers in separate files

The `controller_module!` macro keeps native Rust
module declarations outside procedural expansion. This is the supported
architecture for applications split into source files, particularly when
source locations and IDE navigation matter. It consumes source tokens, never
reads controller files from disk, and emits the same controller API directly
into the surrounding module. The library does not need to implement Rust's
module resolver or recover filesystem paths from macro spans.

In `src/main.rs`:

```text
mod chat;
// ... application state and server setup ...
let app = Router::<AppState>::new()
    .service(chat::controller())
    .with_state(state);
```

In `src/chat.rs`:

```text
use axum_service_routes::controller_module;
use axum::extract::State;
use crate::AppState;
mod rooms;

controller_module! {
    ("/chat", state = AppState, openapi(tag = "Chat"), mounts(rooms));

    #[get("/")]
    async fn index() -> &'static str { "Chat service" }

    #[get("/status")]
    async fn status(State(state): State<AppState>) -> String {
        state.server_name.clone()
    }
}
```

In `src/chat/rooms.rs`:

```text
use axum_service_routes::controller_module;
use crate::AppState;
controller_module! {
    ("/rooms", state = AppState, openapi(tag = "Chat"));
    #[get("/")]
    async fn index() -> &'static str { "Chat rooms" }
}
```

The first parenthesized argument group has the same options as the inline
`controller` attribute, followed by a semicolon and the local items.
`mounts(child, other::child)` explicitly registers independently compiled
child controllers. It also accepts `#[cfg(...)] child`, guarding both
registration and OpenAPI generation. Declare all external module items,
file-level documentation (`//!`), imports and ordinary helper items outside
the macro for normal Rust module semantics. Inline child controllers may
remain inside the macro and inherit state and OpenAPI tags automatically.

Local route discovery is automatic within the macro body; arbitrary items
outside it cannot be inspected by a procedural macro. Native children declare
their own compatible router state and OpenAPI tag. Enclosing middleware still
wraps all mounted descendants; direct child registration bypasses that
middleware. Explicit mounts are registered after local routes and inline
children, before the controller customizer and middleware. Do not mount the
same child twice. `routes()` lists direct local handlers; `openapi()` collects
all documented descendants, including explicitly mounted native children.

This API works on the library's Rust 1.88 MSRV because it uses a stable
function-like macro and native module declarations. No extra Cargo feature is required.

The Rust compiler and rust-analyzer load `chat.rs` and `rooms.rs` normally.
Original handler tokens are passed through the ordinary inline expansion,
so diagnostics and `file!()`, `line!()`, and relative includes are expected
to use their original source spans. Macro-generated items still have generated
spans, and IDE semantic features inside expansions depend on rust-analyzer.
The supplied regression tests check these properties; full IDE compatibility
is not claimed until those tests pass on a real toolchain.

Run the example and validation from the workspace root:

```sh
cargo run --manifest-path examples/native-controller/Cargo.toml
cargo test --manifest-path examples/native-controller/Cargo.toml --all-features
python3 examples/native-controller/check_diagnostics.py
python3 examples/native-controller/check_navigation.py
```

The navigation test requires a compatible rust-analyzer executable. It uses
actual LSP go-to-definition requests without disabling macros.
The `#[controller]` attribute is for inline modules only. For separate source
files, use ordinary `mod` declarations and `controller_module!` as above.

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
With the feature disabled annotations are ignored; consumer schema derives
must also be conditionally enabled. No documentation endpoint is implicit.
Combined methods share documentation options; explicit operation IDs are
rejected for combined routes. Security and schemas are not inferred from
middleware or extractors. Native routes and resource closures are not discovered.
CONNECT and wildcard paths cannot be annotated. Schema conflicts follow Utoipa
merge rules; use globally unique schema names and operation IDs.
