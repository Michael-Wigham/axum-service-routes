use axum_service_routes::controller_module;
mod child;

controller_module! {
    ("/directory", mounts(child));
    #[get("/")]
    async fn index() -> &'static str { "directory" }
}
