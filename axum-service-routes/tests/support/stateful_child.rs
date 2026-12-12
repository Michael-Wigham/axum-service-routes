use super::{AppState, State, authenticate, controller_module, middleware};

controller_module! {
    ("/child", state = AppState,
        middleware_with_state(|state| middleware::from_fn_with_state(state.clone(), authenticate)));
    #[get("/", openapi(responses((status = 200, description = "OK"))))]
    async fn index(State(state): State<AppState>) -> String { state.token }
}
