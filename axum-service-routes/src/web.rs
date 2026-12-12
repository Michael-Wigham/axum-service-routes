//! Resource and scope builders backed by native Axum routing.
//!
//! A resource groups methods at one path; a scope nests a router under a prefix.
//! Neither introduces a request-time wrapper. Middleware is applied immediately
//! to already registered routes, just as in Axum.
//!
//! ```
//! use axum::Router;
//! use axum_service_routes::{ServiceRouter, web};
//! let app: Router = Router::new().service(web::scope("/api").service(
//!     web::resource("/users")
//!         .route(web::get().to(|| async { "list" }))
//!         .route(web::post().to(|| async { "create" })),
//! ));
//! ```
use axum::{
    Router,
    body::Body,
    handler::Handler,
    http::Request,
    response::IntoResponse,
    routing::{MethodFilter, MethodRouter, Route as AxumRoute},
};
use std::convert::Infallible;
use tower::{Layer, Service};

use crate::{Route, ServiceRouter};

// Forward exactly the native infallible middleware boundary, without boxing layers.
// Error-producing layers can be adapted with Axum's HandleErrorLayer.
macro_rules! forward_layer {
    ($method:ident, $field:ident, $doc:literal) => {
        #[doc = $doc]
        pub fn $method<L>(mut self, layer: L) -> Self
        where
            L: Layer<AxumRoute> + Clone + Send + Sync + 'static,
            L::Service: Service<Request<Body>, Error = Infallible> + Clone + Send + Sync + 'static,
            <L::Service as Service<Request<Body>>>::Response: IntoResponse + 'static,
            <L::Service as Service<Request<Body>>>::Future: Send + 'static,
        {
            self.$field = self.$field.$method(layer);
            self
        }
    };
}

/// A method selector. `to` returns a native Axum MethodRouter.
#[derive(Clone, Copy, Debug)]
pub struct Method(MethodFilter);

impl Method {
    /// Select an Axum method filter, including unions of filters.
    pub fn new(filter: MethodFilter) -> Self {
        Self(filter)
    }

    /// Convert a native Axum handler into a method router.
    pub fn to<H, T, S>(self, handler: H) -> MethodRouter<S>
    where
        H: Handler<T, S>,
        T: 'static,
        S: Clone + Send + Sync + 'static,
    {
        axum::routing::on(self.0, handler)
    }

    /// Register an existing infallible Tower service for this method.
    pub fn to_service<T, S>(self, service: T) -> MethodRouter<S>
    where
        S: Clone + Send + Sync + 'static,
        T: Service<Request<Body>, Error = Infallible> + Clone + Send + Sync + 'static,
        T::Response: IntoResponse + 'static,
        T::Future: Send + 'static,
    {
        axum::routing::on_service(self.0, service)
    }
}

macro_rules! methods {
    ($($name:ident => $filter:ident),+ $(,)?) => {
        $(#[doc = concat!("Select HTTP ", stringify!($filter), " for a resource.")]
        pub fn $name() -> Method { Method::new(MethodFilter::$filter) })+
    };
}
methods! {
    get => GET, post => POST, put => PUT, patch => PATCH,
    delete => DELETE, head => HEAD, options => OPTIONS, trace => TRACE, connect => CONNECT,
}

/// A single path with one or more native method routers.
#[must_use]
pub struct Resource<S = ()> {
    path: String,
    methods: MethodRouter<S>,
}

/// Create a resource at an Axum path. Invalid paths are rejected on registration.
pub fn resource<S: Clone + Send + Sync + 'static>(path: impl Into<String>) -> Resource<S> {
    Resource {
        path: path.into(),
        methods: MethodRouter::new(),
    }
}

impl<S: Clone + Send + Sync + 'static> Resource<S> {
    /// Merge non-overlapping methods. Duplicate methods panic, as in Axum.
    pub fn route(mut self, method: MethodRouter<S>) -> Self {
        self.methods = self.methods.merge(method);
        self
    }

    /// Native MethodRouter escape hatch (e.g. fallback, custom services).
    pub fn configure(mut self, f: impl FnOnce(MethodRouter<S>) -> MethodRouter<S>) -> Self {
        self.methods = f(self.methods);
        self
    }

    /// Set a fallback handler using native Axum fallback semantics.
    pub fn fallback<H, T>(self, handler: H) -> Self
    where
        H: Handler<T, S>,
        T: 'static,
    {
        self.configure(|methods| methods.fallback(handler))
    }

    forward_layer!(
        layer,
        methods,
        "Apply a Tower layer to already registered methods and the fallback. Later registrations are not covered."
    );
    forward_layer!(
        route_layer,
        methods,
        "Apply a Tower layer to matched methods only. Panics if no methods are registered. Later registrations are not covered."
    );

    /// Convert to a native router, retaining the registered path or prefix.
    pub fn into_router(self) -> Router<S> {
        self.register(Router::new())
    }
}

impl<S: Clone + Send + Sync + 'static> Route<S> for Resource<S> {
    fn register(self, router: Router<S>) -> Router<S> {
        router.route(&self.path, self.methods)
    }
}

/// A native nested router at a path prefix.
#[must_use]
pub struct Scope<S = ()> {
    prefix: String,
    router: Router<S>,
    #[cfg(feature = "openapi")]
    specification: Option<utoipa::openapi::OpenApi>,
}

/// Create a scope at an Axum nesting prefix. Invalid prefixes are rejected on registration.
pub fn scope<S: Clone + Send + Sync + 'static>(prefix: impl Into<String>) -> Scope<S> {
    Scope {
        prefix: prefix.into(),
        router: Router::new(),
        #[cfg(feature = "openapi")]
        specification: None,
    }
}

impl<S: Clone + Send + Sync + 'static> Scope<S> {
    /// Register a child service and collect its documentation when enabled.
    pub fn service<R: Route<S>>(mut self, route: R) -> Self {
        #[cfg(feature = "openapi")]
        if let Some(fragment) = route.documentation() {
            crate::openapi::merge(
                self.specification.get_or_insert_with(crate::openapi::empty),
                fragment,
            );
        }
        self.router = route.register(self.router);
        self
    }

    /// Bind a deferred child service to construction state, then register it.
    pub fn service_with_state<R: crate::StatefulRoute<S>>(self, route: R, state: &S) -> Self {
        self.service(route.bind(state))
    }

    /// Modify the native nested router. Routes added here are not automatically documented.
    pub fn configure_router(mut self, f: impl FnOnce(Router<S>) -> Router<S>) -> Self {
        self.router = f(self.router);
        self
    }

    /// Register a native method router relative to this scope; not automatically documented.
    pub fn route(self, path: &str, methods: MethodRouter<S>) -> Self {
        self.configure_router(|router| router.route(path, methods))
    }

    /// Set a fallback handler using native Axum fallback semantics.
    pub fn fallback<H, T>(self, handler: H) -> Self
    where
        H: Handler<T, S>,
        T: 'static,
    {
        self.configure_router(|router| router.fallback(handler))
    }

    forward_layer!(
        layer,
        router,
        "Apply a Tower layer to already registered routes and fallback. Later registrations are not covered."
    );
    forward_layer!(
        route_layer,
        router,
        "Apply a Tower layer to already registered path routes, not the router fallback. Panics on an empty router. A method mismatch on a matched path may still execute this layer."
    );

    /// Return a router with the scope prefix retained.
    pub fn into_router(self) -> Router<S> {
        self.register(Router::new())
    }
}

impl<S: Clone + Send + Sync + 'static> Route<S> for Scope<S> {
    #[cfg(feature = "openapi")]
    fn documentation(&self) -> Option<utoipa::openapi::OpenApi> {
        self.specification
            .clone()
            .map(|doc| crate::openapi::prefix(&self.prefix, doc))
    }

    fn register(self, router: Router<S>) -> Router<S> {
        router.nest(&self.prefix, self.router)
    }
}

impl<S: Clone + Send + Sync + 'static> ServiceRouter<S> for Scope<S> {
    fn service<R: Route<S>>(self, route: R) -> Self {
        Scope::service(self, route)
    }
}
