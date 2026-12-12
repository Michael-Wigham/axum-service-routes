//! Native chat module. Imports, documentation and child modules are normal Rust.
use self::helpers::format_rooms;
use crate::AppState;
use axum::extract::State;
use axum_service_routes::controller_module;

mod helpers;
mod messages;

controller_module! {
    ("/chat", state = AppState, middleware(axum::middleware::from_fn(crate::authenticate)),
        openapi(tag = "Chat"), mounts(messages));

    #[get("/", openapi(responses((status = 200, description = "Chat"))))]
    async fn index() -> &'static str { "Chat service" }

    #[get("/rooms", openapi(responses((status = 200, description = "Rooms"))))]
    async fn rooms(State(state): State<AppState>) -> String {
        format_rooms(&state.server_name)
    }

    #[route("/status", methods(GET, POST), openapi(responses((status = 200, description = "Status"))))]
    async fn status() -> &'static str { "OK" }

    #[get("/source")]
    async fn source() -> String {
        format!("{}:{}:{}", file!(), line!(), include_str!("chat/asset.txt").trim())
    }

    #[cfg(any())]
    #[get("/disabled")]
    async fn disabled() -> &'static str { "disabled" }

    // Inline children still inherit state and tags automatically.
    #[controller("/inline")]
    mod inline {
        use axum::extract::State;
        use crate::AppState;
        #[get("/", openapi(responses((status = 200, description = "Inline"))))]
        async fn index(State(state): State<AppState>) -> String { state.server_name }
    }
}
