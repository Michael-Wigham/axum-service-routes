# OpenAPI

One shared configuration for all three modes. Run from the repository root.

```sh
# API only, without Utoipa or Swagger UI
cargo run --manifest-path examples/openapi/Cargo.toml --bin openapi-consumer
# Export only (no server)
cargo run --manifest-path examples/openapi/Cargo.toml --bin export-openapi --features openapi
# Serve API and documentation
cargo run --manifest-path examples/openapi/Cargo.toml --bin openapi-consumer --features swagger-ui
```

Export writes `openapi.json` in the working directory (or a path passed after
`--`). The server listens on 127.0.0.1:8080. GET /health returns OK;
GET and POST /status return OK; GET /api/v1/users lists users. Swagger UI mode
adds `/docs/` and `/openapi.json`; other modes do not publish those endpoints.

```sh
cargo test --manifest-path examples/openapi/Cargo.toml
cargo test --manifest-path examples/openapi/Cargo.toml --features openapi
cargo test --manifest-path examples/openapi/Cargo.toml --features swagger-ui
```

Utoipa 6 and Swagger UI 10 must resolve the same Utoipa version. See Rustdoc's
OpenAPI module for architecture and API usage.
