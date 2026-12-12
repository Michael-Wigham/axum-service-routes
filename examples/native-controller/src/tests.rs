use super::*;
use axum::{
    body::{Body, to_bytes},
    http::Request,
};
use tower::ServiceExt;

async fn request(path: &str, authenticated: bool) -> (StatusCode, String) {
    let mut builder = Request::builder().uri(path);
    if authenticated {
        builder = builder.header("x-test-auth", "1");
    }
    let res = app()
        .oneshot(builder.body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = res.status();
    let body = to_bytes(res.into_body(), 4096).await.unwrap();
    (status, String::from_utf8(body.to_vec()).unwrap())
}

#[tokio::test]
async fn native_routes_state_and_parent_middleware() {
    for (path, expected) in [
        ("/chat", "Chat service"),
        ("/chat/rooms", "Rooms on Chat server"),
        ("/chat/messages", "Messages on Chat server"),
        ("/chat/messages/history", "History"),
        ("/chat/inline", "Chat server"),
    ] {
        assert_eq!(request(path, true).await, (StatusCode::OK, expected.into()));
        assert_eq!(request(path, false).await.0, StatusCode::UNAUTHORIZED);
    }
    assert_eq!(
        request("/chat/disabled", true).await.0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(chat::PREFIX, "/chat");
    assert_eq!(chat::routes().len(), 4);
}

#[tokio::test]
async fn original_source_locations_and_relative_asset() {
    let (status, body) = request("/chat/source", true).await;
    assert_eq!(status, StatusCode::OK);
    // rsplit allows absolute Windows paths containing a drive colon.
    let mut parts = body.rsplitn(3, ':');
    assert_eq!(parts.next(), Some("native relative asset"));
    let actual: usize = parts.next().unwrap().parse().unwrap();
    let expected = include_str!("chat.rs")
        .lines()
        .position(|line| line.contains("file!(), line!(), include_str!"))
        .unwrap()
        + 1;
    assert_eq!(actual, expected);
    assert!(
        parts
            .next()
            .unwrap()
            .replace('\\', "/")
            .ends_with("src/chat.rs"),
        "{body}"
    );
}

#[cfg(feature = "openapi")]
#[test]
fn native_openapi_collection() {
    use axum_service_routes::openapi::{self, OpenApiRouter};
    use utoipa::openapi::path::HttpMethod;
    let direct = chat::openapi();
    let collected = OpenApiRouter::<AppState>::new(openapi::empty())
        .service(chat::controller())
        .into_openapi();
    for doc in [&direct, &collected] {
        for (path, tag) in [
            ("/chat", "Chat"),
            ("/chat/rooms", "Chat"),
            ("/chat/inline", "Chat"),
            ("/chat/messages", "Messages"),
            ("/chat/messages/history", "Messages"),
        ] {
            let op = doc.paths.get_path_operation(path, HttpMethod::Get).unwrap();
            assert_eq!(op.tags.as_deref().unwrap(), &[tag.to_string()]);
        }
        assert!(!doc.paths.paths.contains_key("/chat/disabled"));
        for method in [HttpMethod::Get, HttpMethod::Post] {
            assert!(
                doc.paths
                    .get_path_operation("/chat/status", method)
                    .is_some()
            );
        }
    }
}

// Native Rust owns both conventional directory modules and literal path overrides.
#[path = "test_layouts/custom.rs"]
mod custom;
#[path = "test_layouts/directory/mod.rs"]
mod directory;

#[tokio::test]
async fn native_module_layouts_and_combined_methods() {
    let router: Router = Router::new()
        .service(custom::controller())
        .service(directory::controller());
    for (path, expected) in [
        ("/custom", "custom"),
        ("/directory", "directory"),
        ("/directory/child", "child"),
    ] {
        let response = router
            .clone()
            .oneshot(Request::builder().uri(path).body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(
            to_bytes(response.into_body(), 4096).await.unwrap().as_ref(),
            expected.as_bytes()
        );
    }
    for method in ["GET", "POST"] {
        let response = app()
            .oneshot(
                Request::builder()
                    .method(method)
                    .uri("/chat/status")
                    .header("x-test-auth", "1")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(
            to_bytes(response.into_body(), 4096).await.unwrap().as_ref(),
            b"OK"
        );
    }
}
