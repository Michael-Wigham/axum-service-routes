use crate::AppState;
use axum_service_routes::controller_module;

controller_module! {
    ("/history", state = AppState, openapi(tag = "Messages"));

    #[get("/", openapi(responses((status = 200, description = "History"))))]
    async fn index() -> &'static str { "History" }
}
