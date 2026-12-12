//! Route declaration macros. All generated routing delegates to Axum.
//!
//! Use the re-exports in `axum-service-routes`, not this implementation crate
//! directly. The runtime crate owns the `macros` and `openapi` feature switches.
//! See the runtime crate documentation for architecture, state, middleware,
//! and complete executable examples.
#![forbid(unsafe_code)]
#![warn(missing_docs)]
#![deny(rustdoc::broken_intra_doc_links)]

use proc_macro::TokenStream;
use proc_macro_crate::{FoundCrate, crate_name};
use proc_macro2::{Span, TokenStream as Tokens};
use quote::{format_ident, quote};
use syn::{
    Error, Expr, Ident, Item, ItemFn, ItemMod, LitStr, Result, Token, Type,
    parse::{Parse, ParseStream},
    punctuated::Punctuated,
};

enum Middleware {
    Layer(Expr),
    Factory(Expr),
}

fn needs_middleware_state(layers: &[Middleware]) -> bool {
    layers
        .iter()
        .any(|layer| matches!(layer, Middleware::Factory(_)))
}

fn middleware_layers(layers: &[Middleware], runtime: &Tokens) -> Vec<Tokens> {
    layers
        .iter()
        .rev()
        .map(|layer| match layer {
            Middleware::Layer(expr) => quote!(#expr),
            Middleware::Factory(expr) => {
                quote!(#runtime::stateful::layer_from_state(__asr_state, #expr))
            }
        })
        .collect()
}

struct Args {
    path: LitStr,
    state: Option<Type>,
    methods: Vec<Ident>,
    customize: Option<Expr>,
    middleware: Vec<Middleware>,
    name: Option<LitStr>,
    openapi: Option<Vec<syn::Meta>>,
    mounts: Vec<ControllerMount>,
    mounts_with_state: Vec<ControllerMount>,
}

impl Parse for Args {
    fn parse(input: ParseStream<'_>) -> Result<Self> {
        let mut args = Self {
            path: input.parse()?,
            state: None,
            methods: Vec::new(),
            customize: None,
            middleware: Vec::new(),
            name: None,
            openapi: None,
            mounts: Vec::new(),
            mounts_with_state: Vec::new(),
        };
        while !input.is_empty() {
            input.parse::<Token![,]>()?;
            if input.is_empty() {
                break;
            }
            let key: Ident = input.parse()?;
            match key.to_string().as_str() {
                "state" if args.state.is_none() => {
                    input.parse::<Token![=]>()?;
                    args.state = Some(input.parse()?);
                }
                "customize" if args.customize.is_none() => {
                    input.parse::<Token![=]>()?;
                    args.customize = Some(input.parse()?);
                }
                "name" if args.name.is_none() => {
                    input.parse::<Token![=]>()?;
                    let name: LitStr = input.parse()?;
                    if name.value().trim().is_empty() {
                        return Err(Error::new(name.span(), "route name cannot be empty"));
                    }
                    args.name = Some(name);
                }
                "middleware"
                    if !args
                        .middleware
                        .iter()
                        .any(|m| matches!(m, Middleware::Layer(_))) =>
                {
                    let content;
                    syn::parenthesized!(content in input);
                    let layers = Punctuated::<Expr, Token![,]>::parse_terminated(&content)?;
                    if layers.is_empty() {
                        return Err(Error::new(key.span(), "middleware(...) cannot be empty"));
                    }
                    args.middleware
                        .extend(layers.into_iter().map(Middleware::Layer));
                }
                "middleware_with_state" if !needs_middleware_state(&args.middleware) => {
                    let content;
                    syn::parenthesized!(content in input);
                    let layers = Punctuated::<Expr, Token![,]>::parse_terminated(&content)?;
                    if layers.is_empty() {
                        return Err(Error::new(
                            key.span(),
                            "middleware_with_state(...) cannot be empty",
                        ));
                    }
                    args.middleware
                        .extend(layers.into_iter().map(Middleware::Factory));
                }
                "openapi" if args.openapi.is_none() => {
                    let content;
                    syn::parenthesized!(content in input);
                    let options = Punctuated::<syn::Meta, Token![,]>::parse_terminated(&content)?;
                    args.openapi = Some(options.into_iter().collect());
                }
                "mounts" if args.mounts.is_empty() => {
                    let content;
                    syn::parenthesized!(content in input);
                    args.mounts =
                        Punctuated::<ControllerMount, Token![,]>::parse_terminated(&content)?
                            .into_iter()
                            .collect();
                    if args.mounts.is_empty() {
                        return Err(Error::new(key.span(), "mounts(...) cannot be empty"));
                    }
                }
                "mounts_with_state" if args.mounts_with_state.is_empty() => {
                    let content;
                    syn::parenthesized!(content in input);
                    args.mounts_with_state =
                        Punctuated::<ControllerMount, Token![,]>::parse_terminated(&content)?
                            .into_iter()
                            .collect();
                    if args.mounts_with_state.is_empty() {
                        return Err(Error::new(
                            key.span(),
                            "mounts_with_state(...) cannot be empty",
                        ));
                    }
                }
                "methods" if args.methods.is_empty() => {
                    let content;
                    syn::parenthesized!(content in input);
                    args.methods = Punctuated::<Ident, Token![,]>::parse_terminated(&content)?
                        .into_iter()
                        .collect();
                    if args.methods.is_empty() {
                        return Err(Error::new(key.span(), "methods(...) cannot be empty"));
                    }
                }
                _ => {
                    return Err(Error::new(
                        key.span(),
                        "unknown or duplicate route option; expected state, methods, customize, middleware, name, openapi, or mounts_with_state",
                    ));
                }
            }
        }
        Ok(args)
    }
}

fn is_method(method: &str) -> bool {
    matches!(
        method,
        "GET" | "POST" | "PUT" | "PATCH" | "DELETE" | "HEAD" | "OPTIONS" | "TRACE" | "CONNECT"
    )
}

fn runtime_path() -> Result<Tokens> {
    match crate_name("axum-service-routes") {
        // The absolute path also works in this package's examples and integration tests.
        Ok(FoundCrate::Itself) => Ok(quote!(::axum_service_routes)),
        Ok(FoundCrate::Name(name)) => {
            let ident = format_ident!("{}", name);
            Ok(quote!(::#ident))
        }
        Err(e) => Err(Error::new(Span::call_site(), e.to_string())),
    }
}

fn expand(args: Args, mut function: ItemFn, fixed: Option<&str>) -> Result<Tokens> {
    let runtime = runtime_path()?;
    let Args {
        path,
        state,
        methods,
        customize,
        middleware,
        name: route_name,
        openapi,
        mounts,
        mounts_with_state: _,
    } = args;
    if !mounts.is_empty() {
        return Err(Error::new(
            path.span(),
            "mounts and mounts_with_state are only supported by controllers",
        ));
    }
    let raw_path = path.value();
    if !raw_path.starts_with('/') {
        return Err(Error::new(path.span(), "route path must start with '/'"));
    }
    if raw_path
        .split('/')
        .any(|s| s.starts_with(':') || s.starts_with('*'))
    {
        return Err(Error::new(
            path.span(),
            "use Axum 0.8 path syntax: {id} or {*rest}",
        ));
    }
    let sig = &function.sig;
    if sig.asyncness.is_none()
        || sig.constness.is_some()
        || sig.unsafety.is_some()
        || sig.abi.is_some()
        || !sig.generics.params.is_empty()
        || sig.generics.where_clause.is_some()
        || sig
            .inputs
            .iter()
            .any(|arg| matches!(arg, syn::FnArg::Receiver(_)))
    {
        return Err(Error::new_spanned(
            sig,
            "route requires a non-generic, safe async free function",
        ));
    }
    let methods = match fixed {
        Some(method) if methods.is_empty() => vec![Ident::new(method, Span::call_site())],
        Some(_) => {
            return Err(Error::new(
                path.span(),
                "methods(...) is only supported by #[route]",
            ));
        }
        None if methods.is_empty() => {
            return Err(Error::new(
                path.span(),
                "#[route] requires methods(GET, POST, ...)",
            ));
        }
        None => methods,
    };
    let methods: Vec<_> = methods
        .into_iter()
        .map(|m| Ident::new(&m.to_string().to_ascii_uppercase(), m.span()))
        .collect();
    let mut seen = std::collections::HashSet::new();
    for method in &methods {
        let name = method.to_string();
        if !matches!(
            name.as_str(),
            "GET" | "POST" | "PUT" | "PATCH" | "DELETE" | "HEAD" | "OPTIONS" | "TRACE" | "CONNECT"
        ) {
            return Err(Error::new(method.span(), "unsupported HTTP method"));
        }
        if !seen.insert(name) {
            return Err(Error::new(method.span(), "duplicate HTTP method"));
        }
    }
    // Apply direct cfg attributes to every generated item; copy documentation
    // to the service struct and retain other attributes on the handler.
    let cfg: Vec<_> = function
        .attrs
        .iter()
        .filter(|a| a.path().is_ident("cfg"))
        .cloned()
        .collect();
    let docs: Vec<_> = function
        .attrs
        .iter()
        .filter(|a| a.path().is_ident("doc"))
        .cloned()
        .collect();
    if let Some(attr) = function
        .attrs
        .iter()
        .find(|a| a.path().is_ident("cfg_attr"))
    {
        return Err(Error::new_spanned(
            attr,
            "place cfg_attr on an enclosing module or before the route attribute",
        ));
    }
    function.attrs.retain(|a| !a.path().is_ident("cfg"));
    let name = function.sig.ident.clone();
    let visibility = function.vis.clone();
    function.sig.ident = Ident::new("handler", name.span());
    let stateful = needs_middleware_state(&middleware);
    if stateful && state.is_none() {
        return Err(Error::new(
            path.span(),
            "middleware_with_state requires explicit or inherited router state",
        ));
    }
    let (impl_generics, state_type, bounds) = match state {
        Some(state) => (quote!(), quote!(#state), quote!()),
        None => (
            quote!(<__AxumRouteState>),
            quote!(__AxumRouteState),
            quote!(where __AxumRouteState: Clone + Send + Sync + 'static),
        ),
    };
    let axum = quote!(#runtime::__private::axum);
    // `on` accepts a union of method filters. Build the union using the
    // native `or` method (not a separate runtime dispatch table).
    let first = &methods[0];
    let remaining = &methods[1..];
    let filter = quote!(#axum::routing::MethodFilter::#first #(.or(#axum::routing::MethodFilter::#remaining))*);
    let customize = customize.map(|expr| quote!(let method_router = (#expr)(method_router);));
    let route_name = route_name.unwrap_or_else(|| LitStr::new(&name.to_string(), name.span()));
    let method_names: Vec<_> = methods
        .iter()
        .map(|m| LitStr::new(&m.to_string(), m.span()))
        .collect();
    let layers = middleware_layers(&middleware, &runtime);
    let (api_items, api_method) = expand_openapi(
        openapi.as_deref(),
        &name,
        &path,
        &methods,
        &cfg,
        &docs,
        &runtime,
    )?;
    let documentation = if cfg!(feature = "openapi") && openapi.is_some() {
        quote! { fn documentation(&self) -> Option<#runtime::__private::utoipa::openapi::OpenApi> { Some(Self::openapi()) } }
    } else {
        quote!()
    };
    let (route_trait, register) = if stateful {
        (
            quote!(#runtime::StatefulRoute),
            quote!(fn register_with_state(self, router: #axum::Router<#state_type>, __asr_state: &#state_type) -> #axum::Router<#state_type>),
        )
    } else {
        (
            quote!(#runtime::Route),
            quote!(fn register(self, router: #axum::Router<#state_type>) -> #axum::Router<#state_type>),
        )
    };
    Ok(quote! {
        #api_items
        #(#cfg)*
        #(#docs)*
        #[allow(non_camel_case_types)]
        #visibility struct #name;

        #(#cfg)*
        impl #name {
            /// Declared route metadata (relative to any containing scope).
            pub const METADATA: #runtime::RouteMetadata = #runtime::RouteMetadata {
                name: #route_name, path: #path, methods: &[#(#method_names),*],
            };
            #function
            #api_method
        }

        #(#cfg)*
        impl #impl_generics #route_trait<#state_type> for #name #bounds {
            #documentation
            #register {
                let method_router: #axum::routing::MethodRouter<#state_type> =
                    #axum::routing::on(#filter, Self::handler);
                #customize
                #(let method_router = method_router.route_layer(#layers);)*
                router.route(#path, method_router)
            }
        }
    })
}

// Documentation-only helper functions are never called. Keeping Utoipa's
// generated path items at module scope avoids applying its macro to methods.
fn expand_openapi(
    options: Option<&[syn::Meta]>,
    name: &Ident,
    path: &LitStr,
    methods: &[Ident],
    cfg: &[syn::Attribute],
    docs: &[syn::Attribute],
    runtime: &Tokens,
) -> Result<(Tokens, Tokens)> {
    let Some(options) = options else {
        return Ok((quote!(), quote!()));
    };
    // Accept the annotation even when the feature is disabled, allowing the
    // same routing source to build without any documentation dependencies.
    if !cfg!(feature = "openapi") {
        return Ok((quote!(), quote!()));
    }
    for option in options {
        let key = option.path();
        if key.is_ident("path")
            || key.is_ident("context_path")
            || key.is_ident("method")
            || key.is_ident("impl_for")
            || key
                .get_ident()
                .is_some_and(|i| is_method(&i.to_string().to_ascii_uppercase()))
        {
            return Err(Error::new_spanned(
                option,
                "OpenAPI path and HTTP methods are supplied by the routing attribute",
            ));
        }
        if methods.len() > 1 && key.is_ident("operation_id") {
            return Err(Error::new_spanned(
                option,
                "combined routes generate distinct operation IDs; omit operation_id",
            ));
        }
    }
    if methods.iter().any(|m| m == "CONNECT") || path.value().contains("{*") {
        return Err(Error::new(
            path.span(),
            "OpenAPI does not represent CONNECT or Axum wildcard paths; omit openapi(...) for this route",
        ));
    }
    let helpers: Vec<_> = methods
        .iter()
        .map(|m| format_ident!("__asr_doc_{}_{}", name, m.to_string().to_ascii_lowercase()))
        .collect();
    let verbs: Vec<_> = methods
        .iter()
        .map(|m| Ident::new(&m.to_string().to_ascii_lowercase(), m.span()))
        .collect();
    let ids: Vec<_> = verbs
        .iter()
        .map(|m| LitStr::new(&format!("{}_{m}", name), name.span()))
        .collect();
    let explicit_id = options.iter().any(|m| m.path().is_ident("operation_id"));
    let items = helpers
        .iter()
        .zip(verbs.iter())
        .zip(ids.iter())
        .map(|((helper, verb), id)| {
            let id = if explicit_id {
                quote!()
            } else {
                quote!(operation_id = concat!(module_path!(), "::", #id),)
            };
            quote! {
                #(#cfg)*
                #(#docs)*
                #[::utoipa::path(#verb, path = #path, #id #(#options),*)]
                #[allow(dead_code)]
                fn #helper() {}
            }
        });
    Ok((
        quote!(#(#items)*),
        quote! {
            /// Generate an OpenAPI fragment for this handler (relative path).
            pub fn openapi() -> #runtime::__private::utoipa::openapi::OpenApi {
                #[allow(unused_mut)]
                let mut spec = #runtime::openapi::empty();
                #({
                    #[derive(::utoipa::OpenApi)]
                    #[openapi(paths(#helpers))]
                    struct __AsrDoc;
                    #runtime::openapi::merge(&mut spec, <__AsrDoc as #runtime::__private::utoipa::OpenApi>::openapi());
                })*
                spec
            }
        },
    ))
}

fn dispatch(attr: TokenStream, item: TokenStream, method: Option<&str>) -> TokenStream {
    let result = syn::parse::<Args>(attr).and_then(|args| {
        syn::parse::<ItemFn>(item).and_then(|function| expand(args, function, method))
    });
    result.unwrap_or_else(Error::into_compile_error).into()
}

macro_rules! method_macros {
    ($($name:ident => $method:literal),+ $(,)?) => {
        $(#[doc = concat!("Register an async handler for HTTP ", $method, ". See `route` for common options (omit `methods(...)`).")]
        #[proc_macro_attribute]
        pub fn $name(attr: TokenStream, item: TokenStream) -> TokenStream {
            dispatch(attr, item, Some($method))
        })+
    };
}
method_macros! {
    get => "GET", post => "POST", put => "PUT", patch => "PATCH",
    delete => "DELETE", head => "HEAD", options => "OPTIONS", trace => "TRACE", connect => "CONNECT",
}

/// Register one async handler for multiple HTTP methods.
///
/// Syntax: `#[route("/path", methods(GET, POST), ...)]`.
/// The methods list is mandatory here and forbidden on single-method attributes.
/// Supported verbs: GET, POST, PUT, PATCH, DELETE, HEAD, OPTIONS, TRACE, CONNECT.
/// Bare method identifiers and duplicate methods are rejected.
///
/// Common options (also valid for single-method attributes):
///
/// - `state = AppState`: concrete missing router state, supporting native FromRef.
/// - `name = "name"`: declaration metadata name, not a uniqueness guarantee.
/// - `customize = function`: native MethodRouter -> MethodRouter transformation.
/// - `middleware(layer1, layer2)`: native Tower layers in request execution order,
///   applied after customization using route_layer.
/// - `middleware_with_state(|state| layer, ...)`: native layer factories receiving
///   the concrete router state by reference. Requires explicit or inherited state.
///   Generates a `StatefulRoute` instead of `Route`; bind it with `StatefulRoute::bind`
///   or register it through `StatefulServiceRouter::service_with_state`.
///   Both middleware lists retain their written relative order.
/// - `openapi(...)`: Utoipa options, ignored when the feature is disabled.
///   Path and methods are supplied by the macro; use explicit responses, params,
///   request_body and tags. Multi-method routes share options and generated IDs;
///   explicit operation_id is rejected for multi-method routes.
///
/// The original function becomes a unit service struct. Its associated `handler`
/// retains the original visibility, `METADATA` describes the declaration, and
/// `openapi()` is generated for documented routes when enabled.
/// Use a non-generic safe async free function, Axum 0.8 path syntax, and put
/// conditional attributes before the route attribute or on an enclosing module.
#[proc_macro_attribute]
pub fn route(attr: TokenStream, item: TokenStream) -> TokenStream {
    dispatch(attr, item, None)
}

// A native child is an already compiled Rust module. No file discovery is
// required. Direct cfg attributes guard both registration and documentation.
struct ControllerMount {
    cfg: Vec<syn::Attribute>,
    path: syn::Path,
}
impl Parse for ControllerMount {
    fn parse(input: ParseStream<'_>) -> Result<Self> {
        let cfg = input.call(syn::Attribute::parse_outer)?;
        if let Some(attr) = cfg.iter().find(|attr| !attr.path().is_ident("cfg")) {
            return Err(Error::new_spanned(
                attr,
                "mounts supports only direct cfg attributes",
            ));
        }
        let path = syn::Path::parse_mod_style(input)?;
        Ok(Self { cfg, path })
    }
}

struct ControllerArgs {
    prefix: LitStr,
    state: Option<Type>,
    customize: Option<Expr>,
    middleware: Vec<Middleware>,
    tag: Option<syn::Meta>,
    mounts: Vec<ControllerMount>,
    mounts_with_state: Vec<ControllerMount>,
}

impl Parse for ControllerArgs {
    fn parse(input: ParseStream<'_>) -> Result<Self> {
        let args: Args = input.parse()?;
        if !args.methods.is_empty() || args.name.is_some() {
            return Err(Error::new(
                args.path.span(),
                "controller does not accept methods or name",
            ));
        }
        let mut tag = None;
        if let Some(options) = args.openapi {
            for option in options {
                if option.path().is_ident("tag")
                    && matches!(&option, syn::Meta::NameValue(_))
                    && tag.is_none()
                {
                    tag = Some(option);
                } else {
                    return Err(Error::new_spanned(
                        option,
                        "controller openapi(...) accepts only tag = ...",
                    ));
                }
            }
        }
        Ok(Self {
            prefix: args.path,
            state: args.state,
            customize: args.customize,
            middleware: args.middleware,
            tag,
            mounts: args.mounts,
            mounts_with_state: args.mounts_with_state,
        })
    }
}

// Deliberately recognize only bare route markers or paths qualified with our
// actual dependency name. No attempt to resolve arbitrary imported aliases.
fn route_marker(attr: &syn::Attribute, qualifier: &str) -> Option<Option<&'static str>> {
    let path = attr.path();
    let segments: Vec<_> = path.segments.iter().collect();
    if segments.len() != 1 && !(segments.len() == 2 && segments[0].ident == qualifier) {
        return None;
    }
    Some(Some(match segments.last()?.ident.to_string().as_str() {
        "get" => "GET",
        "post" => "POST",
        "put" => "PUT",
        "patch" => "PATCH",
        "delete" => "DELETE",
        "head" => "HEAD",
        "options" => "OPTIONS",
        "trace" => "TRACE",
        "connect" => "CONNECT",
        "route" => return Some(None),
        _ => return None,
    }))
}

// Controllers consume compiler-provided tokens only.
fn expand_controller(args: ControllerArgs, module: ItemMod) -> Result<Tokens> {
    expand_controller_inner(args, module).map(|(tokens, _)| tokens)
}

// Return whether the constructor needs state, including any inline descendants.
fn expand_controller_inner(args: ControllerArgs, mut module: ItemMod) -> Result<(Tokens, bool)> {
    if module.content.is_none() {
        return Err(Error::new_spanned(
            &module.ident,
            "#[controller] requires an inline module; use a plain mod declaration and controller_module! in its source file",
        ));
    }
    let runtime = runtime_path()?;
    let qualifier = match crate_name("axum-service-routes") {
        Ok(FoundCrate::Name(name)) => name,
        _ => "axum_service_routes".to_owned(),
    };
    let ControllerArgs {
        prefix,
        state,
        customize,
        middleware,
        tag,
        mounts,
        mounts_with_state,
    } = args;
    let mut stateful = needs_middleware_state(&middleware) || !mounts_with_state.is_empty();
    let raw = prefix.value();
    if !raw.starts_with('/')
        || raw == "/"
        || raw.ends_with('/')
        || raw
            .split('/')
            .any(|s| s.starts_with(':') || s.starts_with('*') || s.contains("{*"))
    {
        return Err(Error::new(
            prefix.span(),
            "controller prefix must start with '/', be non-root, have no trailing slash or wildcard, and use Axum 0.8 path syntax",
        ));
    }
    let Some((_, items)) = &mut module.content else {
        return Err(Error::new_spanned(
            &module.ident,
            "controller requires an inline module",
        ));
    };
    let mut registrations = Vec::new();
    let mut metadata = Vec::new();
    let mut api_fragments = Vec::new();
    let mut output = Vec::new();
    // Resolve inherited types in the parent's lexical context, not the child's.
    let mut needs_state_alias = false;
    for item in std::mem::take(items) {
        if let Item::Fn(mut function) = item {
            let markers: Vec<_> = function
                .attrs
                .iter()
                .enumerate()
                .filter_map(|(i, a)| route_marker(a, &qualifier).map(|m| (i, m)))
                .collect();
            if function.attrs.iter().any(|a| a.path().is_ident("cfg_attr")) {
                return Err(Error::new_spanned(
                    &function.sig,
                    "cfg_attr on controller functions is unsupported; use direct cfg or an enclosing module",
                ));
            }
            if markers.is_empty() {
                output.push(Item::Fn(function));
                continue;
            }
            if markers.len() != 1 {
                return Err(Error::new_spanned(
                    &function.sig,
                    "use one route attribute per controller handler; use #[route] for multiple methods",
                ));
            }
            let (index, fixed) = markers[0];
            let attr = function.attrs.remove(index);
            let mut route: Args = attr.parse_args()?;
            if let Some(inherited) = &state {
                if route.state.is_some() {
                    return Err(Error::new_spanned(
                        attr,
                        "controller handlers inherit state; omit the handler-level state option",
                    ));
                }
                route.state = Some(inherited.clone());
            }
            if state.is_none() && route.state.is_some() {
                return Err(Error::new_spanned(
                    attr,
                    "declare the router state on the controller, not on its handlers",
                ));
            }
            let name = function.sig.ident.clone();
            if matches!(
                name.to_string().as_str(),
                "controller" | "controller_factory" | "routes" | "PREFIX" | "openapi"
            ) {
                return Err(Error::new_spanned(
                    name,
                    "name is reserved by the controller macro",
                ));
            }
            let cfg: Vec<_> = function
                .attrs
                .iter()
                .filter(|a| a.path().is_ident("cfg"))
                .cloned()
                .collect();
            if needs_middleware_state(&route.middleware) {
                stateful = true;
                registrations.push(quote! { #(#cfg)* { __asr_scope = __asr_scope.service_with_state(self::#name, __asr_state); } });
            } else {
                registrations
                    .push(quote! { #(#cfg)* { __asr_scope = __asr_scope.service(self::#name); } });
            }
            metadata.push(quote! { #(#cfg)* { __asr_routes.push(self::#name::METADATA); } });
            if let Some(options) = &mut route.openapi {
                if let Some(tag) = &tag
                    && !options
                        .iter()
                        .any(|m| m.path().is_ident("tag") || m.path().is_ident("tags"))
                {
                    options.push(tag.clone());
                }
                api_fragments.push(quote! { #(#cfg)* { #runtime::openapi::merge(&mut spec, self::#name::openapi()); } });
            }
            let expanded = expand(route, function, fixed)?;
            output.extend(syn::parse2::<syn::File>(expanded)?.items);
        } else if let Item::Mod(mut child) = item {
            let markers: Vec<_> = child
                .attrs
                .iter()
                .enumerate()
                .filter(|(_, attr)| {
                    let path = attr.path();
                    let segments: Vec<_> = path.segments.iter().collect();
                    (segments.len() == 1 || (segments.len() == 2 && segments[0].ident == qualifier))
                        && segments.last().is_some_and(|s| s.ident == "controller")
                })
                .map(|(i, _)| i)
                .collect();
            if markers.is_empty() {
                output.push(Item::Mod(child));
                continue;
            }
            if markers.len() != 1 || child.attrs.iter().any(|a| a.path().is_ident("cfg_attr")) {
                return Err(Error::new_spanned(
                    &child.ident,
                    "use one controller attribute and direct cfg on child controllers",
                ));
            }
            let attr = child.attrs.remove(markers[0]);
            let mut child_args: ControllerArgs = attr.parse_args()?;
            if state.is_none() && child_args.state.is_some() {
                return Err(Error::new_spanned(
                    &child.ident,
                    "a child with explicit router state requires explicit state on its parent controller",
                ));
            }
            if child_args.state.is_none() && state.is_some() {
                needs_state_alias = true;
                child_args.state = Some(syn::parse_quote!(super::__AsrControllerState));
            }
            if child_args.tag.is_none() {
                child_args.tag = tag.clone();
            }
            let name = child.ident.clone();
            if child.attrs.iter().any(|a| a.path().is_ident("cfg_attr")) {
                return Err(Error::new_spanned(
                    &child.ident,
                    "cfg_attr on child controller modules is unsupported",
                ));
            }
            let cfg: Vec<_> = child
                .attrs
                .iter()
                .filter(|a| a.path().is_ident("cfg"))
                .map(|a| {
                    let mut a = a.clone();
                    a.style = syn::AttrStyle::Outer;
                    a
                })
                .collect();
            let (expanded, child_stateful) = expand_controller_inner(child_args, child)?;
            if child_stateful {
                stateful = true;
                registrations.push(quote! { #(#cfg)* { __asr_scope = __asr_scope.service(self::#name::controller(__asr_state)); } });
            } else {
                registrations.push(quote! { #(#cfg)* { __asr_scope = __asr_scope.service(self::#name::controller()); } });
            }
            api_fragments.push(quote! { #(#cfg)* { #runtime::openapi::merge(&mut spec, self::#name::openapi()); } });
            output.extend(syn::parse2::<syn::File>(expanded)?.items);
        } else {
            output.push(item);
        }
    }
    if needs_state_alias {
        let inherited = state.as_ref().expect("explicit parent state");
        output.push(syn::parse2(
            quote!(#[allow(dead_code)] type __AsrControllerState = #inherited;),
        )?);
    }
    // Native modules are compiled independently; their own controller function
    // supplies their state and documentation. Preserve the same scope ordering.
    for ControllerMount { cfg, path } in mounts {
        registrations
            .push(quote! { #(#cfg)* { __asr_scope = __asr_scope.service(#path::controller()); } });
        api_fragments
            .push(quote! { #(#cfg)* { #runtime::openapi::merge(&mut spec, #path::openapi()); } });
    }
    for ControllerMount { cfg, path } in mounts_with_state {
        registrations
            .push(quote! { #(#cfg)* { __asr_scope = __asr_scope.service(#path::controller(__asr_state)); } });
        api_fragments
            .push(quote! { #(#cfg)* { #runtime::openapi::merge(&mut spec, #path::openapi()); } });
    }
    if stateful && state.is_none() {
        return Err(Error::new(
            prefix.span(),
            "stateful controllers require explicit or inherited router state",
        ));
    }
    if registrations.is_empty() {
        return Err(Error::new(
            prefix.span(),
            "controller must contain at least one attributed route or child controller",
        ));
    }
    let (generics, state_type, bounds) = match state {
        Some(state) => (quote!(), quote!(#state), quote!()),
        None => (
            quote!(<__AxumControllerState>),
            quote!(__AxumControllerState),
            quote!(where __AxumControllerState: Clone + Send + Sync + 'static),
        ),
    };
    let customize =
        customize.map(|expr| quote!(__asr_scope = __asr_scope.configure_router(#expr);));
    let layers = middleware_layers(&middleware, &runtime);
    let api = if cfg!(feature = "openapi") {
        quote! {
            /// Generate a document for explicitly documented routes in this controller.
            pub fn openapi() -> #runtime::__private::utoipa::openapi::OpenApi {
                #[allow(unused_mut)]
                let mut spec = #runtime::openapi::empty();
                #(#api_fragments)*
                #runtime::openapi::prefix(PREFIX, spec)
            }
        }
    } else {
        quote!()
    };
    let state_parameter = if stateful {
        quote!(__asr_state: &#state_type)
    } else {
        quote!()
    };
    let factory_build = if stateful {
        quote!(#runtime::stateful::factory::<#state_type, _, _>(controller))
    } else {
        quote!(#runtime::stateful::factory::<#state_type, _, _>(|_| controller()))
    };
    let factory_document = if cfg!(feature = "openapi") {
        quote!(.documented(openapi))
    } else {
        quote!()
    };
    let generated = quote! {
        #api
        /// The declared mount prefix (relative to any enclosing scope).
        pub const PREFIX: &str = #prefix;
        /// Build the controller using native Axum routing. All declared routes
        /// are registered before controller middleware is applied.
        pub fn controller #generics (#state_parameter) -> #runtime::web::Scope<#state_type> #bounds {
            #[allow(unused_mut)]
            let mut __asr_scope = #runtime::web::scope::<#state_type>(PREFIX);
            #(#registrations)*
            #customize
            #(__asr_scope = __asr_scope.route_layer(#layers);)*
            __asr_scope
        }
        /// Defer controller construction for shared runtime and documentation-only configuration.
        pub fn controller_factory #generics () -> impl #runtime::StatefulRoute<#state_type> #bounds {
            #factory_build #factory_document
        }
        /// Metadata for directly declared, enabled routes (not an Axum router inventory).
        pub fn routes() -> ::std::vec::Vec<#runtime::RouteMetadata> {
            #[allow(unused_mut)]
            let mut __asr_routes = ::std::vec::Vec::new();
            #(#metadata)*
            __asr_routes
        }
    };
    output.extend(syn::parse2::<syn::File>(generated)?.items);
    *items = output;
    Ok((quote!(#module), stateful))
}

/// Register attributed functions and child controllers in a module as a native scope.
/// This attribute accepts inline modules only. For separate files, use a plain
/// Rust module declaration and `controller_module!` inside the source file.
///
/// Syntax: `#[controller("/prefix", state = AppState, middleware(...),
/// customize = configure, openapi(tag = "Users"))]` (all options except prefix
/// are optional). State belongs on the controller, not its handlers. The
/// customizer transforms the native Router after registration and before layers.
/// Middleware executes in listed order. Registering a handler independently
/// bypasses controller middleware; do not do so for protected endpoints.
///
/// `mounts(module, ...)` registers independently defined child controllers.
/// Use `middleware_with_state(|state| layer, ...)` for construction-time state.
/// Stateful handlers, inline children or `mounts_with_state(module, ...)` also
/// require the parent constructor to take `&AppState`. Native child mounts
/// explicitly distinguish ordinary `mounts` from `mounts_with_state`.
/// Generates `controller()` (or `controller(&state)`), `controller_factory()`,
/// `PREFIX`, `routes()` and, with OpenAPI enabled,
/// `openapi()`. Directly attributed child controllers are recursively registered;
/// ordinary modules and arbitrary aliases are not automatically discovered.
/// Direct cfg is supported but cfg_attr on handlers or child controllers is not.
/// Child controllers inherit state and OpenAPI tags unless overridden. Explicit
/// child state must be compatible with the enclosing Axum router state.
/// `routes()` continues to describe only directly declared routes.
/// Controller tags are inherited by explicitly documented handlers unless
/// overridden. Prefixes follow native Axum nesting.
#[proc_macro_attribute]
pub fn controller(attr: TokenStream, item: TokenStream) -> TokenStream {
    let args = match syn::parse::<ControllerArgs>(attr) {
        Ok(args) => args,
        Err(error) => return error.into_compile_error().into(),
    };
    let module = match syn::parse::<ItemMod>(item) {
        Ok(module) => module,
        Err(error) => return error.into_compile_error().into(),
    };
    expand_controller(args, module)
        .unwrap_or_else(Error::into_compile_error)
        .into()
}

// Keep this input entirely token-based: rustc/rust-analyzer own the surrounding
// native module, including imports and out-of-line module declarations.
struct NativeControllerInput {
    args: ControllerArgs,
    items: Vec<Item>,
}
impl Parse for NativeControllerInput {
    fn parse(input: ParseStream<'_>) -> Result<Self> {
        let options;
        syn::parenthesized!(options in input);
        let args = options.parse()?;
        input.parse::<Token![;]>()?;
        let mut items = Vec::new();
        while !input.is_empty() {
            items.push(input.parse()?);
        }
        Ok(Self { args, items })
    }
}

fn expand_native_controller(input: NativeControllerInput) -> Result<Tokens> {
    let NativeControllerInput { args, items } = input;
    if contains_outline(&items) {
        return Err(Error::new(
            args.prefix.span(),
            "declare external modules outside controller_module! and mount child controllers with mounts(...)",
        ));
    }
    // Reuse inline controller expansion without emitting its temporary wrapper.
    // Original input tokens keep their compiler spans; no source is read from disk.
    let module: ItemMod = syn::parse2(quote!(mod __asr_native_controller { #(#items)* }))?;
    let expanded = expand_controller(args, module)?;
    let module: ItemMod = syn::parse2(expanded)?;
    let (_, items) = module.content.expect("inline controller expansion");
    Ok(quote!(#(#items)*))
}

/// Declare a controller directly inside an ordinary Rust source module.
///
/// Keep `mod chat;`, module imports, inner documentation and external child
/// declarations outside the macro. The compiler and IDE own those declarations.
/// Put local attributed handlers inside the macro; they retain their input spans
/// and are discovered automatically. No filesystem discovery is performed.
///
/// ```text
/// // chat.rs (loaded by a plain `mod chat;`)
/// use axum_service_routes::controller_module;
/// use axum::extract::State;
/// use crate::AppState;
/// mod rooms;
/// controller_module! {
///     ("/chat", state = AppState, mounts(rooms));
///     #[get("/")]
///     async fn index(State(_): State<AppState>) -> &'static str { "Chat" }
/// }
/// ```
///
/// The parent registers `chat::controller()` normally. Child source modules
/// define their own controller with a compatible state. `mounts(rooms, other)`
/// explicitly registers child controllers after local handlers and inline children;
/// a mount may carry a direct `#[cfg(...)]`. Use `mounts_with_state` for native
/// children whose constructor requires state. `middleware_with_state` accepts
/// layer factories receiving `&AppState`. Both options require explicit state
/// (or state inherited within inline controllers). Middleware covers the whole
/// subtree. `controller_factory()` defers construction for shared configuration.
/// A conditionally disabled stateful child still conservatively requires state.
/// State and OpenAPI tags inherit within the supplied inline tokens, not across
/// independently compiled native modules. Declare them in each native child.
/// `routes()` lists local handlers; `openapi()` also includes mounted children.
#[proc_macro]
pub fn controller_module(input: TokenStream) -> TokenStream {
    let input = match syn::parse::<NativeControllerInput>(input) {
        Ok(input) => input,
        Err(error) => return error.into_compile_error().into(),
    };
    expand_native_controller(input)
        .unwrap_or_else(Error::into_compile_error)
        .into()
}

// Native out-of-line declarations belong outside the function-like macro.
fn contains_outline(items: &[Item]) -> bool {
    items.iter().any(|item| match item {
        Item::Mod(m) => m
            .content
            .as_ref()
            .is_none_or(|(_, items)| contains_outline(items)),
        _ => false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn native_controller_input_and_mounts() {
        let input: NativeControllerInput = syn::parse_str(
            r#"
            ("/chat", state = crate::AppState, mounts(rooms, #[cfg(any())] absent));
            #[get("/")] async fn index() -> &'static str { "OK" }
        "#,
        )
        .unwrap();
        assert_eq!(input.args.mounts.len(), 2);
        assert_eq!(input.args.mounts[1].cfg.len(), 1);
        assert_eq!(input.items.len(), 1);
        assert!(syn::parse_str::<NativeControllerInput>(r#"("/chat", mounts());"#).is_err());
    }
    #[test]
    fn outlined_module_requires_native_controller() {
        let args: ControllerArgs = syn::parse_str(r#""/chat""#).unwrap();
        let module: ItemMod = syn::parse_quote!(
            mod chat;
        );
        let error = expand_controller(args, module).unwrap_err();
        assert!(error.to_string().contains("controller_module!"));
    }

    #[test]
    fn parse_options() {
        let args: Args = syn::parse_str(
            r#""/users/{id}", state = crate::AppState, methods(GET, POST), customize = add_layer,"#,
        )
        .unwrap();
        assert_eq!(args.path.value(), "/users/{id}");
        assert_eq!(args.methods.len(), 2);
        assert!(args.state.is_some() && args.customize.is_some());
    }
    #[test]
    fn parse_controller_options() {
        let args: ControllerArgs = syn::parse_str(
            r#""/api", state = AppState, middleware(first(), second()), customize = configure"#,
        )
        .unwrap();
        assert_eq!(args.prefix.value(), "/api");
        assert_eq!(args.middleware.len(), 2);
        assert!(args.state.is_some() && args.customize.is_some());
        assert!(syn::parse_str::<ControllerArgs>(r#""/api", methods(GET)"#).is_err());
        assert!(syn::parse_str::<ControllerArgs>(r#""/api", name = "api""#).is_err());
    }
    #[test]
    fn parse_route_metadata_and_middleware() {
        let args: Args =
            syn::parse_str(r#""/", name = "health", middleware(first(), second())"#).unwrap();
        assert_eq!(args.name.unwrap().value(), "health");
        assert_eq!(args.middleware.len(), 2);
        for invalid in [
            r#""/", name = """#,
            r#""/", middleware()"#,
            r#""/", middleware(a), middleware(b)"#,
        ] {
            assert!(syn::parse_str::<Args>(invalid).is_err());
        }
    }
    #[test]
    fn stateful_middleware_options_preserve_order() {
        let args: Args = syn::parse_str(
            r#""/", state = AppState, middleware_with_state(|s| make(s)), middleware(outer())"#,
        )
        .unwrap();
        assert!(matches!(&args.middleware[0], Middleware::Factory(_)));
        assert!(matches!(&args.middleware[1], Middleware::Layer(_)));
        assert!(needs_middleware_state(&args.middleware));
        for invalid in [
            r#""/", middleware_with_state()"#,
            r#""/", middleware_with_state(a), middleware_with_state(b)"#,
            r#""/", mounts_with_state()"#,
        ] {
            assert!(syn::parse_str::<Args>(invalid).is_err());
        }
        let args: ControllerArgs =
            syn::parse_str(r#""/api", state = AppState, mounts_with_state(child)"#).unwrap();
        assert_eq!(args.mounts_with_state.len(), 1);
    }
    #[test]
    fn reject_invalid_options() {
        for text in [
            r#""/", get, post"#,
            r#""/", methods(GET), post"#,
            r#""/", methods()"#,
            r#""/", bogus = Foo"#,
            r#""/", state = A, state = B"#,
        ] {
            assert!(syn::parse_str::<Args>(text).is_err());
        }
    }
}
