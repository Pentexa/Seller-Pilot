//! API giriş noktası: yapılandırma, havuz ve sunucu.

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use sellerpilot_ai::{OpenAiCompatClient, OpenAiCompatConfig, TokenPrice};
use sellerpilot_api::{AppState, build_router, state::LlmRuntime};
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

    let mut state = AppState::new(pool)?;
    state.llm = llm_runtime()?;
    let app = build_router(state);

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

/// LLM ortam değişkenleri tanımlıysa AI çalışma zamanını kurar.
///
/// `SELLERPILOT_LLM_BASE_URL` ve `SELLERPILOT_LLM_API_KEY` verilmezse AI ucu
/// devre dışı kalır (503 döner).
fn llm_runtime() -> Result<Option<LlmRuntime>, Box<dyn std::error::Error>> {
    let (Ok(base_url), Ok(api_key)) = (
        std::env::var("SELLERPILOT_LLM_BASE_URL"),
        std::env::var("SELLERPILOT_LLM_API_KEY"),
    ) else {
        return Ok(None);
    };

    let model = std::env::var("SELLERPILOT_LLM_MODEL")?;
    let price = TokenPrice {
        input_micros_per_token: std::env::var("SELLERPILOT_LLM_INPUT_MICROS_PER_TOKEN")?.parse()?,
        output_micros_per_token: std::env::var("SELLERPILOT_LLM_OUTPUT_MICROS_PER_TOKEN")?
            .parse()?,
    };
    let config = OpenAiCompatConfig::new(base_url, api_key, Duration::from_secs(30))?;
    let client = OpenAiCompatClient::new(config)?;

    Ok(Some(LlmRuntime {
        client: Arc::new(client),
        model,
        price,
    }))
}
