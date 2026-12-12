use axum::{
    Router,
    body::{Body, to_bytes},
    http::Request,
    routing,
};
use axum_service_routes::{ServiceRouter, get, web};
use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use std::hint::black_box;
use tower::ServiceExt;

#[get("/health")]
async fn health() -> &'static str {
    "OK"
}

fn native() -> Router {
    Router::new().route("/health", routing::get(health::handler))
}
fn attribute() -> Router {
    Router::new().service(health)
}
fn resource() -> Router {
    Router::new().service(web::resource("/health").route(web::get().to(health::handler)))
}

fn benchmarks(c: &mut Criterion) {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let variants: [(&str, fn() -> Router); 3] = [
        ("native", native),
        ("attribute", attribute),
        ("resource", resource),
    ];
    let mut construction = c.benchmark_group("construction");
    for (name, build) in variants {
        construction.bench_function(name, |b| b.iter(|| black_box(build())));
    }
    construction.finish();
    let mut requests = c.benchmark_group("in_process_request");
    for (name, build) in variants {
        let app = build();
        requests.bench_function(name, |b| {
            b.to_async(&rt).iter(|| async {
                let response = app
                    .clone()
                    .oneshot(
                        Request::builder()
                            .uri("/health")
                            .body(Body::empty())
                            .unwrap(),
                    )
                    .await
                    .unwrap();
                assert_eq!(response.status(), 200);
                black_box(to_bytes(response.into_body(), 1024).await.unwrap());
            })
        });
    }
    requests.finish();
    let mut scaling = c.benchmark_group("construction_scaling");
    for count in [10, 100, 1000] {
        let paths: Vec<_> = (0..count).map(|i| format!("/route/{i}")).collect();
        for style in ["native", "resource"] {
            scaling.bench_with_input(BenchmarkId::new(style, count), &paths, |b, paths| {
                b.iter(|| {
                    let mut app: Router = Router::new();
                    for path in paths {
                        app = if style == "native" {
                            app.route(path, routing::get(health::handler))
                        } else {
                            app.service(
                                web::resource(path.as_str()).route(web::get().to(health::handler)),
                            )
                        };
                    }
                    black_box(app)
                });
            });
        }
    }
    scaling.finish();
}
criterion_group!(benches, benchmarks, controller_benchmarks);
criterion_main!(benches);

// Compare the same nesting and handler to isolate controller registration.
#[axum_service_routes::controller("/api")]
mod controller_bench {
    #[get("/health")]
    pub async fn health() -> &'static str {
        "OK"
    }
}

fn native_nested() -> Router {
    Router::new().nest(
        "/api",
        Router::new().route("/health", routing::get(controller_bench::health::handler)),
    )
}
fn controller_nested() -> Router {
    Router::new().service(controller_bench::controller())
}

fn controller_benchmarks(c: &mut Criterion) {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let variants: [(&str, fn() -> Router); 2] = [
        ("native_nested", native_nested),
        ("controller", controller_nested),
    ];
    let mut construction = c.benchmark_group("controller_construction");
    for (name, build) in variants {
        construction.bench_function(name, |b| b.iter(|| black_box(build())));
    }
    construction.finish();
    let mut requests = c.benchmark_group("controller_request");
    for (name, build) in variants {
        let app = build();
        requests.bench_function(name, |b| {
            b.to_async(&rt).iter(|| async {
                let response = app
                    .clone()
                    .oneshot(
                        Request::builder()
                            .uri("/api/health")
                            .body(Body::empty())
                            .unwrap(),
                    )
                    .await
                    .unwrap();
                assert_eq!(response.status(), 200);
                black_box(to_bytes(response.into_body(), 1024).await.unwrap());
            })
        });
    }
    requests.finish();
}
