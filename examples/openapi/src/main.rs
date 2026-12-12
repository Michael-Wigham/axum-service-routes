#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:8080").await?;
    println!("API: http://127.0.0.1:8080");

    #[cfg(feature = "swagger-ui")]
    println!("Swagger UI: http://127.0.0.1:8080/docs/");

    axum::serve(listener, openapi_consumer::app()).await?;
    Ok(())
}
