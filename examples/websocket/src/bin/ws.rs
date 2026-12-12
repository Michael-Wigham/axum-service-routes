#[tokio::main]
async fn main() -> std::io::Result<()> {
    tracing_subscriber::fmt::init();

    let addr = std::net::SocketAddr::from(([0, 0, 0, 0], 8080));
    let listener = tokio::net::TcpListener::bind(addr).await?;

    println!("HTTP: http://localhost:8080/\nWS: ws://localhost:8080/ws/echo");

    axum::serve(listener, websocket_consumer::app()).await
}
