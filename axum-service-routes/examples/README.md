# Cargo examples

- `cargo run -p axum-service-routes --example basic`: GET /health, GET /users, POST /users, GET /users/42, GET /native.
- `cargo run -p axum-service-routes --example state_and_middleware`: GET /health, GET /api/v1/info, GET /api/v1/users, GET /api/v1/users/42, POST /api/v1/users.
- `cargo run -p axum-service-routes --example controllers`: GET /health, GET /api/v1/users, GET /api/v1/users/42, POST /api/v1/users.

For the last two, POST requires the demo credential and a JSON body:

```sh
curl -i -X POST http://127.0.0.1:8080/api/v1/users \
  -H 'Authorization: Bearer demo-admin' \
  -H 'Content-Type: application/json' -d '{"name":"Alice"}'
```

Expect 201 with the credential and 401 without it.


## Stateful controller middleware

```sh
APP_TOKEN=demo-token cargo run -p axum-service-routes --example stateful_middleware
curl -i http://127.0.0.1:8080/canteen
curl -i -H 'Authorization: Bearer demo-token' http://127.0.0.1:8080/canteen
```

Expect 401 without the demonstration credential and 200 with it. The example
uses native `from_fn_with_state`, not request extensions. Use real authentication
in production. Export its document without setting `APP_TOKEN` or binding a port:

```sh
cargo run -p axum-service-routes --example stateful_middleware --features openapi -- --export-openapi > openapi.json
```
