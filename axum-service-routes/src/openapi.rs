//! Optional construction-time document collection. No request-time tracking.
//!
//! Register services once with [`OpenApiRouter`]. Use `split` for both native
//! objects or `into_openapi` for CI export. No documentation endpoint is mounted
//! automatically. The consumer may choose Swagger UI, a static file or neither.
//!
//! ```
//! use axum_service_routes::{get, web, openapi::{self, OpenApiRouter}};
//! #[get("/health", openapi(responses((status = 200, description = "Healthy"))))]
//! async fn health() -> &'static str { "OK" }
//! let doc = OpenApiRouter::<()>::new(openapi::empty())
//!     .service(web::scope("/api").service(health)).into_openapi();
//! assert!(doc.paths.paths.contains_key("/api/health"));
//! ```
//!
//! Export calls still construct the router and execute middleware constructors
//! and customizers. Ordinary routes do not bind a listener or require a state instance.
//! Stateful configuration can use `stateful::OpenApiCollector` instead to export
//! without constructing a router or evaluating deferred middleware factories.
//! Native routes, resource closures, and routes added via `configure_router`
//! are not automatically documented. Explicit annotations are required; schemas,
//! security and extractor parameters are not inferred. CONNECT and wildcard paths
//! are unsupported by these documentation annotations. Implicit HEAD is omitted.
use utoipa::openapi::{OpenApi, OpenApiBuilder};

pub use crate::stateful::OpenApiCollector;

/// Create an empty OpenAPI document. Applications may supply their own base instead.
pub fn empty() -> OpenApi {
    OpenApiBuilder::new().build()
}

/// Merge document fragments, including different HTTP methods on the same path.
/// Component conflicts follow Utoipa's merge semantics. Use globally unique
/// schema names and operation IDs. The base document's info is retained.
pub fn merge(base: &mut OpenApi, mut fragment: OpenApi) {
    base.paths.merge(std::mem::take(&mut fragment.paths));
    base.merge(fragment);
}

/// Mount a document under an Axum-style nesting prefix. A child `/` maps to
/// the prefix itself, not a trailing slash. Pass the same prefix as `nest`/`scope`.
/// Trailing slashes follow Axum nesting semantics.
pub fn prefix(prefix: &str, mut document: OpenApi) -> OpenApi {
    assert!(prefix.starts_with('/'), "invalid OpenAPI mount prefix");
    if prefix == "/" {
        return document;
    }
    document.paths.paths = std::mem::take(&mut document.paths.paths)
        .into_iter()
        .map(|(path, item)| {
            let full = if path == "/" {
                prefix.to_owned()
            } else {
                format!("{}{}", prefix.strip_suffix('/').unwrap_or(prefix), path)
            };
            (full, item)
        })
        .collect();
    document
}

use crate::{Route, ServiceRouter};
use axum::Router;

/// Temporary builder that collects documentation as services are registered.
/// Does not serve HTTP or expose any documentation endpoints.
#[must_use]
pub struct OpenApiRouter<S = ()> {
    router: Router<S>,
    specification: OpenApi,
}

impl<S: Clone + Send + Sync + 'static> OpenApiRouter<S> {
    /// Begin with application-level documentation metadata.
    pub fn new(specification: OpenApi) -> Self {
        Self {
            router: Router::new(),
            specification,
        }
    }

    /// Register a service once, collecting its optional documentation.
    pub fn service<R: Route<S>>(mut self, route: R) -> Self {
        if let Some(fragment) = route.documentation() {
            merge(&mut self.specification, fragment);
        }
        self.router = route.register(self.router);
        self
    }

    /// Native router escape hatch. Routes added here are not documented automatically.
    pub fn configure_router(mut self, f: impl FnOnce(Router<S>) -> Router<S>) -> Self {
        self.router = f(self.router);
        self
    }

    /// Return the native router and document without publishing anything.
    pub fn split(self) -> (Router<S>, OpenApi) {
        (self.router, self.specification)
    }

    /// Discard the document.
    pub fn into_router(self) -> Router<S> {
        self.router
    }

    /// Discard the router; no server or state instance is needed.
    pub fn into_openapi(self) -> OpenApi {
        self.specification
    }

    /// Consume both outputs using an application-defined callback.
    pub fn finish<T>(self, f: impl FnOnce(Router<S>, OpenApi) -> T) -> T {
        f(self.router, self.specification)
    }
}

impl<S: Clone + Send + Sync + 'static> ServiceRouter<S> for OpenApiRouter<S> {
    fn service<R: Route<S>>(self, route: R) -> Self {
        OpenApiRouter::service(self, route)
    }
}
