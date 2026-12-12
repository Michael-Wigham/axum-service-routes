//! Native stateful controller middleware. Set APP_TOKEN before running.
use axum::{
    Router,
    extract::{Request, State},
    http::StatusCode,
    middleware::{self, Next},
    response::Response,
};
use axum_service_routes::{ServiceRouter, StatefulRouter, StatefulServiceRouter, controller};

#[derive(Clone)]
struct AppState {
    token: String,
    instance: String,
}

async fn authenticate(
    State(state): State<AppState>,
    request: Request,
    next: Next,
) -> Result<Response, StatusCode> {
    let expected = format!("Bearer {}", state.token);
    if request
        .headers()
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        != Some(expected.as_str())
    {
        return Err(StatusCode::UNAUTHORIZED);
    }
    Ok(next.run(request).await)
}

#[controller("/canteen", state = AppState,
    middleware_with_state(|state| middleware::from_fn_with_state(state.clone(), authenticate)),
    openapi(tag = "Canteen"))]
mod canteen {
    use super::*;
    #[get("/", openapi(responses((status = 200, description = "Instance name"))))]
    async fn index(State(state): State<AppState>) -> String {
        state.instance
    }
}

fn configure<R: StatefulServiceRouter<AppState>>(router: R) -> R {
    router.service_with_state(canteen::controller_factory())
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Export without loading any runtime configuration or creating a listener.
    #[cfg(feature = "openapi")]
    if std::env::args().any(|arg| arg == "--export-openapi") {
        use axum_service_routes::{openapi, stateful::OpenApiCollector};
        let document = OpenApiCollector::<AppState>::new(openapi::empty())
            .configure(configure)
            .into_openapi();
        println!("{}", document.to_pretty_json()?);
        return Ok(());
    }
    let token = std::env::var("APP_TOKEN")?;
    if token.is_empty() {
        return Err("APP_TOKEN must not be empty".into());
    }
    let state = AppState {
        token,
        instance: "canteen-demo".into(),
    };
    let app: Router = StatefulRouter::new(&state)
        .configure(configure)
        .into_router()
        .with_state(state);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:8080").await?;
    axum::serve(listener, app).await?;
    Ok(())
}
