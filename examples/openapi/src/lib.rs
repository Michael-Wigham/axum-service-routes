//! Direct routing-macro documentation; no duplicated method or path declarations.
#![forbid(unsafe_code)]
use axum::{Json, Router, extract::Path, http::StatusCode};
#[cfg(feature = "openapi")]
use axum_service_routes::openapi::OpenApiRouter;
use axum_service_routes::{ServiceRouter, controller, get, route, web};
use serde::Serialize;
#[cfg(feature = "openapi")]
use utoipa::{OpenApi, ToSchema};
#[cfg(feature = "swagger-ui")]
use utoipa_swagger_ui::SwaggerUi;

#[derive(Serialize)]
#[cfg_attr(feature = "openapi", derive(ToSchema))]
struct User {
    id: u64,
    name: String,
}

#[get("/health", openapi(responses((status = 200, description = "Healthy")), tag = "System"))]
async fn health() -> &'static str {
    "OK"
}

#[route("/status", methods(GET, POST), openapi(responses((status = 200, description = "Status")), tag = "System"))]
async fn status() -> &'static str {
    "OK"
}

#[controller("/users", openapi(tag = "Users"))]
mod users {
    use super::*;

    #[get("/", openapi(responses((status = 200, body = Vec<User>))))]
    async fn list() -> Json<Vec<User>> {
        Json(vec![User {
            id: 1,
            name: "Alice".into(),
        }])
    }

    #[post("/", openapi(responses((status = 201, description = "Created"))))]
    async fn create() -> StatusCode {
        StatusCode::CREATED
    }

    #[get("/{id}", openapi(
        params(("id" = u64, Path, description = "User ID")),
        responses((status = 200, body = User), (status = 404, description = "User not found"))
    ))]
    async fn find(Path(id): Path<u64>) -> Result<Json<User>, StatusCode> {
        if id != 1 {
            return Err(StatusCode::NOT_FOUND);
        }
        Ok(Json(User {
            id,
            name: "Alice".into(),
        }))
    }

    #[route("/status", methods(GET, POST), openapi(responses((status = 200, description = "Status"))))]
    async fn status() -> &'static str {
        "OK"
    }

    #[cfg(any())]
    #[get("/disabled", openapi(responses((status = 200, description = "Disabled"))))]
    async fn disabled() -> &'static str {
        "disabled"
    }

    #[get("/undocumented")]
    async fn undocumented() -> &'static str {
        "hidden from docs"
    }
}

#[cfg(feature = "openapi")]
#[derive(OpenApi)]
#[openapi(info(title = "Users API", version = "1.0.0"))]
struct ApiDoc;

fn configure_v1<R: ServiceRouter<()>>(router: R) -> R {
    router.service(users::controller())
}

/// One registration function for every build mode.
pub fn configure_api<R: ServiceRouter<()>>(router: R) -> R {
    router
        .service(health)
        .service(status)
        .service(web::scope("/api").service(web::scope("/v1").configure(configure_v1)))
}

#[cfg(feature = "openapi")]
pub fn build_api() -> OpenApiRouter {
    OpenApiRouter::new(ApiDoc::openapi()).configure(configure_api)
}

#[cfg(feature = "openapi")]
pub fn specification() -> utoipa::openapi::OpenApi {
    build_api().into_openapi()
}

pub fn app() -> Router {
    #[cfg(feature = "swagger-ui")]
    {
        build_api()
            .finish(|router, spec| router.merge(SwaggerUi::new("/docs").url("/openapi.json", spec)))
    }
    #[cfg(not(feature = "swagger-ui"))]
    {
        Router::new().configure(configure_api)
    }
}

#[cfg(feature = "openapi")]
pub fn export_openapi(path: impl AsRef<std::path::Path>) -> Result<(), Box<dyn std::error::Error>> {
    std::fs::write(path, specification().to_pretty_json()?)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{body::Body, http::Request};
    use tower::ServiceExt;

    #[cfg(feature = "openapi")]
    #[test]
    fn specification_has_methods_schemas_and_prefixes() {
        let json: serde_json::Value =
            serde_json::from_str(&specification().to_json().unwrap()).unwrap();
        let paths = &json["paths"];
        for path in ["/status", "/api/v1/users", "/api/v1/users/status"] {
            assert!(paths[path]["get"].is_object(), "missing GET {path}");
            assert!(paths[path]["post"].is_object(), "missing POST {path}");
            assert_ne!(
                paths[path]["get"]["operationId"],
                paths[path]["post"]["operationId"]
            );
        }
        let find = &paths["/api/v1/users/{id}"]["get"];
        assert_eq!(find["tags"][0], "Users");
        assert_eq!(find["parameters"][0]["name"], "id");
        assert_eq!(find["parameters"][0]["required"], true);
        assert!(find["responses"]["404"].is_object());
        assert!(json["components"]["schemas"]["User"].is_object());
        assert!(paths["/api/v1/users/disabled"].is_null());
        assert!(paths["/api/v1/users/undocumented"].is_null());
        assert!(paths["/api/v1/users/"].is_null());
    }

    #[tokio::test]
    async fn router_and_document_agree() {
        for (method, uri, expected) in [
            ("GET", "/api/v1/users", 200),
            ("POST", "/api/v1/users", 201),
            ("GET", "/api/v1/users/1", 200),
            ("GET", "/api/v1/users/42", 404),
            ("GET", "/status", 200),
            ("POST", "/status", 200),
            ("GET", "/api/v1/users/status", 200),
            ("POST", "/api/v1/users/status", 200),
            ("GET", "/health", 200),
        ] {
            let response = app()
                .oneshot(
                    Request::builder()
                        .method(method)
                        .uri(uri)
                        .body(Body::empty())
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(response.status(), expected, "{method} {uri}");
        }
        #[cfg(feature = "swagger-ui")]
        {
            let response = app()
                .oneshot(
                    Request::builder()
                        .uri("/docs/")
                        .body(Body::empty())
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(response.status(), 200);
            let response = app()
                .oneshot(
                    Request::builder()
                        .uri("/openapi.json")
                        .body(Body::empty())
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(response.status(), 200);
            let body = axum::body::to_bytes(response.into_body(), 1024 * 1024)
                .await
                .unwrap();
            let served: serde_json::Value = serde_json::from_slice(&body).unwrap();
            let expected: serde_json::Value =
                serde_json::from_str(&specification().to_json().unwrap()).unwrap();
            assert_eq!(served, expected);
        }
        #[cfg(not(feature = "swagger-ui"))]
        for path in ["/docs/", "/openapi.json"] {
            let response = app()
                .oneshot(Request::builder().uri(path).body(Body::empty()).unwrap())
                .await
                .unwrap();
            assert_eq!(response.status(), 404);
        }
    }

    #[cfg(feature = "openapi")]
    #[test]
    fn export_writes_valid_json() {
        let path = std::env::temp_dir().join(format!("asr-openapi-{}.json", std::process::id()));
        export_openapi(&path).unwrap();
        let json: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        std::fs::remove_file(path).unwrap();
        assert!(json["paths"]["/status"]["post"].is_object());
    }
}
