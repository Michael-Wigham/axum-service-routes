# Runnable examples

Run these commands from the repository root. Stop each server before starting
another on the same port. Rustdoc is the authoritative developer documentation.

| Example | Command |
| --- | --- |
| Basic routes, resources and native Axum | `cargo run -p axum-service-routes --example basic` |
| Stateful resources and middleware | `cargo run -p axum-service-routes --example state_and_middleware` |
| Controllers, metadata and state | `cargo run -p axum-service-routes --example controllers` |
| [Native file controllers](native-controller/README.md) | `cargo run --manifest-path examples/native-controller/Cargo.toml` |
| [OpenAPI](openapi/README.md) | `cargo run --manifest-path examples/openapi/Cargo.toml --bin openapi-consumer` |
| [WebSockets](websocket/README.md) | `cargo run --manifest-path examples/websocket/Cargo.toml --bin ws` |

The first three use standard Cargo example targets in the runtime crate;
standalone projects have their own manifests so TLS and Swagger UI dependencies
are not part of the main workspace. Example dependencies may require a newer
compiler than the library MSRV.
