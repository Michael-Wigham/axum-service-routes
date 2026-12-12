fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = std::env::args_os()
        .nth(1)
        .unwrap_or_else(|| "openapi.json".into());
    openapi_consumer::export_openapi(&path)?;
    println!("Generated {}", std::path::Path::new(&path).display());
    Ok(())
}
