//! Worker süreci: outbox'taki onaylı eylemleri pazaryerine taşır.
//!
//! MVP tek tenant modunda çalışır (`TENANT_ID`); çok kiracılı dağıtım için
//! tenant döngüsü sonra eklenecek.

use std::num::NonZeroU32;
use std::time::Duration;

use sellerpilot_connectors::trendyol::{TrendyolConfig, TrendyolHttpClient};
use sellerpilot_domain::TenantId;
use sellerpilot_executor::{ExecutorConfig, spawn_executor};
use sellerpilot_store::{DeadLetterRepo, ListingRepo, OrderRepo, OutboxRepo};
use sellerpilot_worker::{
    TrendyolMarketplaceClient, TrendyolOrderSync, TrendyolProductSync, dispatch_once,
};
use sqlx::postgres::PgPoolOptions;
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    if dotenvy::dotenv().is_err() {
        eprintln!(".env bulunamadı; ortam değişkenleri kullanılacak");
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

    let tenant = TenantId::from_uuid(uuid::Uuid::parse_str(&std::env::var("TENANT_ID")?)?);

    let trendyol_config = TrendyolConfig::new(
        std::env::var("TRENDYOL_BASE_URL")
            .unwrap_or_else(|_| "https://apigw.trendyol.com".to_owned()),
        std::env::var("TRENDYOL_API_KEY")?,
        std::env::var("TRENDYOL_API_SECRET")?,
        std::env::var("TRENDYOL_SELLER_ID")?.parse()?,
        Duration::from_secs(10),
    )?;
    let http = TrendyolHttpClient::new(trendyol_config)?;

    let executor_config = ExecutorConfig::new(
        1024,
        env_non_zero("EXECUTOR_MAX_ATTEMPTS", 5)?,
        env_non_zero("EXECUTOR_RATE_PER_SECOND", 10)?,
        env_non_zero("EXECUTOR_BREAKER_THRESHOLD", 5)?,
        Duration::from_secs(30),
        Duration::from_millis(200),
        Duration::from_secs(30),
    )?;

    let outbox = OutboxRepo::new(pool.clone());
    let orders = OrderRepo::new(pool.clone());
    let listings = ListingRepo::new(pool.clone());
    let client = TrendyolMarketplaceClient::new(listings.clone(), http.clone());
    let (handle, mut dead_letters, _executor_join) = spawn_executor(client, executor_config);

    let dead_letter_repo = DeadLetterRepo::new(pool.clone());
    tokio::spawn(async move {
        while let Some(letter) = dead_letters.recv().await {
            tracing::error!(
                attempts = letter.attempts,
                error = %letter.last_error,
                "eylem DLQ'ya düştü"
            );
            if let Err(error) = dead_letter_repo
                .record(
                    &letter.proposal.tenant(),
                    letter.proposal.id(),
                    letter.attempts,
                    &letter.last_error,
                )
                .await
            {
                tracing::error!(%error, "DLQ kaydı yazılamadı");
            }
        }
    });

    // Periyodik ürün senkronu: pazaryeri ilanlarını yerel tabloya çeker.
    let sync = TrendyolProductSync::new(tenant, http.clone(), listings.clone());
    let sync_interval = Duration::from_secs(300);
    tokio::spawn(async move {
        loop {
            match sync.sync_page(0, 200).await {
                Ok(written) => tracing::info!(written, "ürün senkronu tamamlandı"),
                Err(error) => tracing::error!(%error, "ürün senkronu başarısız"),
            }
            tokio::time::sleep(sync_interval).await;
        }
    });

    // Periyodik sipariş senkronu.
    let order_sync = TrendyolOrderSync::new(tenant, http.clone(), orders);
    tokio::spawn(async move {
        loop {
            match order_sync.sync_page(0, 200).await {
                Ok(written) => tracing::info!(written, "sipariş senkronu tamamlandı"),
                Err(error) => tracing::error!(%error, "sipariş senkronu başarısız"),
            }
            tokio::time::sleep(sync_interval).await;
        }
    });

    tracing::info!(tenant = %tenant.as_uuid(), "worker başladı");
    let poll_interval = Duration::from_secs(5);

    loop {
        // Tur başına 50 kayıt; kayıt başına en fazla 5 sahiplenme (sonsuz retry yok).
        match dispatch_once(&outbox, &tenant, &handle, 50, 5).await {
            Ok(report) if report.dispatched > 0 || report.failed > 0 => {
                tracing::info!(?report, "tur tamamlandı");
            }
            Ok(_) => {}
            Err(error) => tracing::error!(%error, "dispatch turu başarısız"),
        }

        tokio::select! {
            () = tokio::time::sleep(poll_interval) => {}
            result = tokio::signal::ctrl_c() => {
                result?;
                tracing::info!("kapanıyor");
                break;
            }
        }
    }

    Ok(())
}

fn env_non_zero(name: &str, default: u32) -> Result<NonZeroU32, Box<dyn std::error::Error>> {
    let raw = std::env::var(name).unwrap_or_else(|_| default.to_string());
    Ok(raw.parse()?)
}
