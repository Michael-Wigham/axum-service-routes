use axum_service_routes::controller_module;

controller_module! {
    ("/child");
    #[get("/")]
    async fn index() -> &'static str { "child" }
}
