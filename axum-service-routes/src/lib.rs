#![doc = include_str!("crate.md")]
#![warn(missing_docs)]
#![deny(rustdoc::broken_intra_doc_links)]
#![forbid(unsafe_code)]

extern crate self as axum_service_routes;

use axum::Router;

pub mod stateful;
pub mod web;

pub use stateful::{StatefulRoute, StatefulRouter, StatefulServiceRouter};

#[cfg(feature = "openapi")]
pub mod openapi;

#[cfg(feature = "macros")]
pub use axum_service_routes_macros::{
    connect, controller, controller_module, delete, get, head, options, patch, post, put, route,
    trace,
};

/// Static declaration metadata, not a runtime registry. Paths are relative to
/// the enclosing scope; GET's implicit HEAD and customized routes are omitted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RouteMetadata {
    /// Explicit `name` option or the Rust handler identifier.
    pub name: &'static str,
    /// Declared Axum path, relative to its enclosing scope.
    pub path: &'static str,
    /// Explicitly declared HTTP methods (uppercase).
    pub methods: &'static [&'static str],
}

/// Registers a route or group of routes during router construction.
/// This is not a Tower `Service` and is never called per request.
pub trait Route<S> {
    /// Register this service into the supplied router, preserving its missing state type.
    fn register(self, router: Router<S>) -> Router<S>;

    /// Documentation relative to the enclosing router, if supplied.
    #[cfg(feature = "openapi")]
    fn documentation(&self) -> Option<utoipa::openapi::OpenApi> {
        None
    }
}

/// Shared service registration for native routers, scopes and documentation builders.
pub trait ServiceRouter<S>: Sized {
    /// Register a service. OpenAPI-aware builders also collect its documentation.
    fn service<R: Route<S>>(self, route: R) -> Self;

    /// Apply a reusable configuration function to this builder.
    fn configure<F: FnOnce(Self) -> Self>(self, configure: F) -> Self {
        configure(self)
    }
}

impl<S: Clone + Send + Sync + 'static> ServiceRouter<S> for Router<S> {
    fn service<R: Route<S>>(self, route: R) -> Self {
        route.register(self)
    }
}

/// Merge a native router with the same missing state type.
impl<S: Clone + Send + Sync + 'static> Route<S> for Router<S> {
    fn register(self, router: Router<S>) -> Router<S> {
        router.merge(self)
    }
}

#[doc(hidden)]
pub mod __private {
    pub use axum;
    #[cfg(feature = "openapi")]
    pub use utoipa;
}

/// Compile-time contracts for attribute-based routes.
///
/// Invalid method declarations are rejected:
/// ```compile_fail
/// use axum_service_routes::route;
/// #[route("/", methods(GET, GET))]
/// async fn duplicate() {}
/// ```
/// Invalid legacy Axum path syntax is rejected:
/// ```compile_fail
/// use axum_service_routes::get;
/// #[get("/users/:id")]
/// async fn legacy() {}
/// ```
/// Handler functions must be asynchronous:
/// ```compile_fail
/// use axum_service_routes::get;
/// #[get("/")]
/// fn sync_handler() {}
/// ```
/// Missing state cannot be supplied by an unrelated router:
/// ```compile_fail
/// use axum::{Router, extract::State};
/// use axum_service_routes::{ServiceRouter, get};
/// #[derive(Clone)]
/// struct AppState;
/// #[get("/", state = AppState)]
/// async fn stateful(_: State<AppState>) {}
/// let _: Router<()> = Router::new().service(stateful);
/// ```
/// Successful expansion (a positive control for the compile-fail tests):
/// ```
/// use axum::{Router, extract::State};
/// use axum_service_routes::{ServiceRouter, get};
/// #[derive(Clone)]
/// struct AppState;
/// #[get("/", state = AppState)]
/// async fn stateful(_: State<AppState>) -> &'static str { "OK" }
/// let _: Router = Router::<AppState>::new().service(stateful).with_state(AppState);
/// ```
#[cfg(feature = "macros")]
#[doc(hidden)]
pub mod macro_contracts {}

/// Compile-time contracts for controller declarations.
///
/// Controllers require attributed handlers or child controllers. Use the attribute on
/// inline modules only; separate files use `controller_module!`.
/// ```compile_fail
/// use axum_service_routes::controller;
/// #[controller("/api")]
/// mod empty { fn helper() {} }
/// ```
/// Prefixes cannot contain wildcards or legacy colon parameters.
/// ```compile_fail
/// use axum_service_routes::controller;
/// #[controller("/api/{*rest}")]
/// mod api { #[get("/")] async fn index() {} }
/// ```
/// State belongs on the controller, not individual handlers.
/// ```compile_fail
/// use axum_service_routes::controller;
/// #[controller("/api", state = ())]
/// mod api { #[get("/", state = ())] async fn index() {} }
/// ```
/// Multiple attributes cannot register the same handler; use `methods(...)`.
/// ```compile_fail
/// use axum_service_routes::controller;
/// #[controller("/api")]
/// mod api { #[get("/")] #[post("/")] async fn index() {} }
/// ```
/// Middleware lists cannot be empty.
/// ```compile_fail
/// use axum_service_routes::get;
/// #[get("/", middleware())]
/// async fn index() {}
/// ```
/// Names cannot be empty.
/// ```compile_fail
/// use axum_service_routes::get;
/// #[get("/", name = "")]
/// async fn index() {}
/// ```
/// Positive control:
/// ```
/// use axum::Router;
/// use axum_service_routes::{controller, ServiceRouter};
/// #[controller("/api")]
/// mod api { #[get("/")] async fn index() -> &'static str { "OK" } }
/// let _: Router = Router::new().service(api::controller());
/// assert_eq!(api::routes()[0].path, "/");
/// ```
#[cfg(feature = "macros")]
#[doc(hidden)]
pub mod controller_contracts {}

/// Compile-time contracts for token-based native controllers.
///
/// The macro emits the controller API directly into the surrounding module.
/// ```
/// use axum::{Router, extract::State};
/// use axum_service_routes::{controller_module, ServiceRouter};
/// #[derive(Clone)]
/// struct AppState;
/// mod chat {
///     use super::{AppState, State, controller_module};
///     mod rooms {
///         use super::{AppState, controller_module};
///         controller_module! {
///             ("/rooms", state = AppState);
///             #[get("/")]
///             async fn index() -> &'static str { "Rooms" }
///         }
///     }
///     controller_module! {
///         ("/chat", state = AppState, mounts(rooms));
///         #[get("/")]
///         async fn index(_: State<AppState>) -> &'static str { "Chat" }
///     }
/// }
/// fn main() {
///     let _: Router = Router::<AppState>::new().service(chat::controller()).with_state(AppState);
///     assert_eq!(chat::routes().len(), 1);
/// }
/// ```
/// An out-of-line module must be declared outside the macro body.
/// ```compile_fail
/// use axum_service_routes::controller_module;
/// controller_module! { ("/chat"); mod rooms; }
/// ```
#[cfg(feature = "macros")]
#[doc(hidden)]
pub mod native_controller_contracts {}

/// Compile-time contracts for construction-time stateful middleware.
///
/// A stateful service must not implement the ordinary registration path:
/// ```compile_fail
/// use axum::{Router, extract::State, middleware::{self, Next}, extract::Request, response::Response};
/// use axum_service_routes::{get, ServiceRouter};
/// #[derive(Clone)] struct AppState;
/// async fn auth(State(_): State<AppState>, req: Request, next: Next) -> Response { next.run(req).await }
/// #[get("/", state = AppState, middleware_with_state(|s| middleware::from_fn_with_state(s.clone(), auth)))]
/// async fn protected() {}
/// fn main() { let _ = Router::<AppState>::new().service(protected); }
/// ```
/// A stateful controller requires a state argument:
/// ```compile_fail
/// use axum::{extract::{State, Request}, middleware::{self, Next}, response::Response};
/// use axum_service_routes::controller;
/// #[derive(Clone)] struct AppState;
/// async fn auth(State(_): State<AppState>, req: Request, next: Next) -> Response { next.run(req).await }
/// #[controller("/api", state = AppState, middleware_with_state(|s| middleware::from_fn_with_state(s.clone(), auth)))]
/// mod api { use super::*; #[get("/")] async fn index() {} }
/// fn main() { let _ = api::controller(); }
/// ```
#[cfg(feature = "macros")]
#[doc(hidden)]
pub mod stateful_middleware_contracts {}
