//! Construction-time stateful middleware and shared runtime/document configuration.

use crate::{Route, ServiceRouter};
use axum::Router;
use std::marker::PhantomData;

/// A service that needs an application state value during registration.
/// Unlike `Route`, this cannot be registered without that value.
pub trait StatefulRoute<S>: Sized {
    /// Register using the supplied state (e.g. native `from_fn_with_state`).
    fn register_with_state(self, router: Router<S>, state: &S) -> Router<S>;

    /// Documentation without executing the route factory.
    #[cfg(feature = "openapi")]
    fn documentation(&self) -> Option<utoipa::openapi::OpenApi> {
        None
    }

    /// Bind construction state for use with an ordinary router or scope.
    fn bind(self, state: &S) -> BoundRoute<'_, S, Self> {
        BoundRoute { route: self, state }
    }
}

/// A stateful route bound to a borrowed construction-time state value.
#[must_use]
pub struct BoundRoute<'a, S, R> {
    route: R,
    state: &'a S,
}

impl<S, R: StatefulRoute<S>> Route<S> for BoundRoute<'_, S, R> {
    fn register(self, router: Router<S>) -> Router<S> {
        self.route.register_with_state(router, self.state)
    }

    #[cfg(feature = "openapi")]
    fn documentation(&self) -> Option<utoipa::openapi::OpenApi> {
        self.route.documentation()
    }
}

/// A deferred route factory with optional independent documentation.
#[must_use]
pub struct Factory<S, F, R> {
    build: F,
    marker: PhantomData<fn(&S) -> R>,
    #[cfg(feature = "openapi")]
    document: Option<fn() -> utoipa::openapi::OpenApi>,
}

/// Defer construction of an ordinary service until state is available.
pub fn factory<S, F, R>(build: F) -> Factory<S, F, R>
where
    F: FnOnce(&S) -> R,
    R: Route<S>,
{
    Factory {
        build,
        marker: PhantomData,
        #[cfg(feature = "openapi")]
        document: None,
    }
}

impl<S, F, R> Factory<S, F, R> {
    /// Supply a state-independent document producer. The factory is not called
    /// by a documentation-only builder, so its documentation must be supplied here.
    #[cfg(feature = "openapi")]
    pub fn documented(mut self, document: fn() -> utoipa::openapi::OpenApi) -> Self {
        self.document = Some(document);
        self
    }
}

impl<S, F, R> StatefulRoute<S> for Factory<S, F, R>
where
    F: FnOnce(&S) -> R,
    R: Route<S>,
{
    fn register_with_state(self, router: Router<S>, state: &S) -> Router<S> {
        (self.build)(state).register(router)
    }

    #[cfg(feature = "openapi")]
    fn documentation(&self) -> Option<utoipa::openapi::OpenApi> {
        self.document.map(|document| document())
    }
}

/// Type-inference helper for generated middleware factory calls.
#[doc(hidden)]
pub fn layer_from_state<S, L>(state: &S, factory: impl FnOnce(&S) -> L) -> L {
    factory(state)
}

/// Shared configuration for stateful runtime builders and documentation-only builders.
/// Ordinary services still use `ServiceRouter::service`.
pub trait StatefulServiceRouter<S>: ServiceRouter<S> {
    /// Register a deferred service, or collect its independent documentation.
    fn service_with_state<R: StatefulRoute<S>>(self, route: R) -> Self;

    /// Configure an isolated child router and nest it under a prefix.
    /// Native middleware applied within the callback only affects that subtree.
    fn scope(self, prefix: &str, configure: impl FnOnce(Self) -> Self) -> Self;

    /// Transform the native router with construction state. Documentation-only
    /// builders skip this callback; routes added in it are not documented.
    fn configure_router_with_state(
        self,
        configure: impl FnOnce(Router<S>, &S) -> Router<S>,
    ) -> Self;
}

/// A temporary router builder borrowing the application state at construction.
/// Call `into_router` or `split`, then supply handler state with `Router::with_state`.
#[must_use]
pub struct StatefulRouter<'a, S> {
    state: &'a S,
    router: Router<S>,
    #[cfg(feature = "openapi")]
    specification: utoipa::openapi::OpenApi,
}

impl<'a, S: Clone + Send + Sync + 'static> StatefulRouter<'a, S> {
    /// Begin with an empty native router.
    pub fn new(state: &'a S) -> Self {
        Self {
            state,
            router: Router::new(),
            #[cfg(feature = "openapi")]
            specification: crate::openapi::empty(),
        }
    }

    /// Begin with an application-level OpenAPI document.
    #[cfg(feature = "openapi")]
    pub fn with_openapi(state: &'a S, specification: utoipa::openapi::OpenApi) -> Self {
        Self {
            state,
            router: Router::new(),
            specification,
        }
    }

    /// Finish construction and return the native router, still missing handler state.
    pub fn into_router(self) -> Router<S> {
        self.router
    }

    /// Return the native router and collected documentation.
    #[cfg(feature = "openapi")]
    pub fn split(self) -> (Router<S>, utoipa::openapi::OpenApi) {
        (self.router, self.specification)
    }
}

impl<S: Clone + Send + Sync + 'static> ServiceRouter<S> for StatefulRouter<'_, S> {
    fn service<R: Route<S>>(mut self, route: R) -> Self {
        #[cfg(feature = "openapi")]
        if let Some(document) = route.documentation() {
            crate::openapi::merge(&mut self.specification, document);
        }
        self.router = route.register(self.router);
        self
    }
}

impl<S: Clone + Send + Sync + 'static> StatefulServiceRouter<S> for StatefulRouter<'_, S> {
    fn service_with_state<R: StatefulRoute<S>>(mut self, route: R) -> Self {
        #[cfg(feature = "openapi")]
        if let Some(document) = route.documentation() {
            crate::openapi::merge(&mut self.specification, document);
        }
        self.router = route.register_with_state(self.router, self.state);
        self
    }

    fn scope(mut self, prefix: &str, configure: impl FnOnce(Self) -> Self) -> Self {
        let child = configure(Self::new(self.state));
        self.router = self.router.nest(prefix, child.router);
        #[cfg(feature = "openapi")]
        crate::openapi::merge(
            &mut self.specification,
            crate::openapi::prefix(prefix, child.specification),
        );
        self
    }

    fn configure_router_with_state(
        mut self,
        configure: impl FnOnce(Router<S>, &S) -> Router<S>,
    ) -> Self {
        self.router = configure(self.router, self.state);
        self
    }
}

/// A documentation-only builder for shared stateful configuration functions.
/// Does not create an Axum router or call deferred registration/customization.
/// Ordinary services passed to `service` may already have been constructed by
/// their caller; use deferred factories to avoid construction side effects.
#[cfg(feature = "openapi")]
#[must_use]
pub struct OpenApiCollector<S> {
    specification: utoipa::openapi::OpenApi,
    marker: PhantomData<fn() -> S>,
}

#[cfg(feature = "openapi")]
impl<S> OpenApiCollector<S> {
    /// Start from application-level documentation metadata.
    pub fn new(specification: utoipa::openapi::OpenApi) -> Self {
        Self {
            specification,
            marker: PhantomData,
        }
    }

    /// Return the collected specification without constructing a router.
    pub fn into_openapi(self) -> utoipa::openapi::OpenApi {
        self.specification
    }
}

#[cfg(feature = "openapi")]
impl<S> ServiceRouter<S> for OpenApiCollector<S> {
    fn service<R: Route<S>>(mut self, route: R) -> Self {
        if let Some(document) = route.documentation() {
            crate::openapi::merge(&mut self.specification, document);
        }
        self
    }
}

#[cfg(feature = "openapi")]
impl<S> StatefulServiceRouter<S> for OpenApiCollector<S> {
    fn service_with_state<R: StatefulRoute<S>>(mut self, route: R) -> Self {
        if let Some(document) = route.documentation() {
            crate::openapi::merge(&mut self.specification, document);
        }
        self
    }

    fn scope(mut self, prefix: &str, configure: impl FnOnce(Self) -> Self) -> Self {
        let child = configure(Self::new(crate::openapi::empty()));
        crate::openapi::merge(
            &mut self.specification,
            crate::openapi::prefix(prefix, child.specification),
        );
        self
    }

    fn configure_router_with_state(
        self,
        _configure: impl FnOnce(Router<S>, &S) -> Router<S>,
    ) -> Self {
        self
    }
}
