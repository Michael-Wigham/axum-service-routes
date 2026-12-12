use crate::AppState;
use axum::extract::State;
use axum_service_routes::controller_module;

mod history;

controller_module! {
    ("/messages", state = AppState, openapi(tag = "Messages"), mounts(history));

    #[get("/", openapi(responses((status = 200, description = "Messages"))))]
    async fn index(State(state): State<AppState>) -> String {
        format!("Messages on {}", state.server_name)
    }
}
