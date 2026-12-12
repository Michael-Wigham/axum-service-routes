use axum_server::tls_rustls::RustlsConfig;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt::init();
    let mut args = std::env::args_os().skip(1);
    let cert = args
        .next()
        .ok_or("usage: wss <certificate.pem> <private-key.pem>")?;

    let key = args.next().ok_or("missing private key")?;
    let config = RustlsConfig::from_pem_file(
        std::path::PathBuf::from(cert),
        std::path::PathBuf::from(key),
    )
    .await?;

    println!("HTTPS: https://localhost:8443/\nWSS: wss://localhost:8443/ws/echo");

    let addr = std::net::SocketAddr::from(([0, 0, 0, 0], 8443));
    let mut server = axum_server::bind_rustls(addr, config);
    server.http_builder().http2().enable_connect_protocol();
    server
        .serve(websocket_consumer::app().into_make_service())
        .await?;
    Ok(())
}
