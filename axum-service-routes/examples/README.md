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
