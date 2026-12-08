//! API giriş noktası: yapılandırma, havuz ve sunucu.

use std::net::SocketAddr;
use std::time::Duration;

use sellerpilot_api::{AppState, build_router};
use sqlx::postgres::PgPoolOptions;
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    // .env yoksa ortam değişkenleri kullanılır.
    if dotenvy::dotenv().is_err() {
        tracing::debug!(".env bulunamadı, ortam değişkenleri kullanılacak");
    }

    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    let database_url = std::env::var("DATABASE_URL")?;
    let pool = PgPoolOptions::new()
        .max_connections(10)
        .acquire_timeout(Duration::from_secs(5))
        .connect(&database_url)
        .await?;

    let app = build_router(AppState::new(pool)?);

    // Geliştirmede localhost; konteynerde SELLERPILOT_BIND=0.0.0.0:8080 verilir.
    let bind = std::env::var("SELLERPILOT_BIND").unwrap_or_else(|_| "127.0.0.1:8080".to_owned());
    let address: SocketAddr = bind.parse()?;
    let listener = tokio::net::TcpListener::bind(address).await?;
    tracing::info!(%address, "SellerPilot API başladı");

    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await?;
    Ok(())
}

async fn shutdown_signal() {
    if tokio::signal::ctrl_c().await.is_err() {
        tracing::warn!("kapanma sinyali dinlenemedi");
    }
}
