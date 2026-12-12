# WebSockets and TLS

Local echo demonstration.

```sh
cargo run --manifest-path examples/websocket/Cargo.toml --bin ws
```

Open http://localhost:8080/ for the browser client, or connect to
ws://localhost:8080/ws/echo. GET /health returns OK.

```sh
openssl req -x509 -newkey ec -pkeyopt ec_paramgen_curve:secp384r1 \
  -keyout key.pem -out cert.pem -sha384 -days 365 -nodes \
  -subj "/CN=localhost" -addext "subjectAltName=DNS:localhost,IP:127.0.0.1,IP:0.0.0.0"
chmod 600 key.pem
cargo run --manifest-path examples/websocket/Cargo.toml --features tls --bin wss -- cert.pem key.pem
```

HTTPS at https://localhost:8443/; WSS at wss://localhost:8443/ws/echo.
The server enables extended CONNECT for HTTP/2 WebSockets,
and the echo route accepts GET and CONNECT. HTTP/2 uses ALPN over TLS.

```sh
curl --http1.1 --cacert cert.pem https://localhost:8443/health
curl --http2 --cacert cert.pem -w '\nHTTP version: %{http_version}\n' https://localhost:8443/health
cargo test --manifest-path examples/websocket/Cargo.toml
cargo check --manifest-path examples/websocket/Cargo.toml --all-targets --features tls
```

The HTTP/2 curl probe requires an HTTP/2 capable curl and should report version
2; it tests HTTP, not extended CONNECT. The browser can negotiate HTTP/1.1 for
WebSockets even if the page uses HTTP/2. The automated test covers HTTP/1.1 WS;
TLS and HTTP/2 WebSocket handshakes are not yet automated.
