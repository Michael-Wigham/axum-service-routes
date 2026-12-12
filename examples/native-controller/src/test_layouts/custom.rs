use axum_service_routes::controller_module;

controller_module! {
    ("/custom");
    #[get("/")]
    async fn index() -> &'static str { "custom" }
}
