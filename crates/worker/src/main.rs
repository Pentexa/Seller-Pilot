//! Worker süreci: outbox sevki, pazaryeri senkronu ve yürütme.
//!
//! Tenant'lar kayıt defterinden okunur; pazaryeri kimlik bilgileri tenant başına
//! veritabanında tutulur. Bu yüzden `TENANT_ID` ortam değişkeni gerekmez.

use std::num::NonZeroU32;
use std::time::{Duration, Instant};

use sellerpilot_connectors::trendyol::{TrendyolConfig, TrendyolHttpClient};
use sellerpilot_domain::{Marketplace, TenantId};
use sellerpilot_executor::{ExecutorConfig, spawn_executor};
use sellerpilot_store::{
    CredentialsRepo, DeadLetterRepo, ListingRepo, MarketplaceCredentials, OrderRepo, OutboxRepo,
    TenantRepo,
};
use sellerpilot_worker::{
    TrendyolMarketplaceClient, TrendyolOrderSync, TrendyolProductSync, dispatch_once,
};
use sqlx::postgres::PgPoolOptions;
use tracing_subscriber::EnvFilter;

/// Tur başına işlenecek tenant sayısı.
const TENANT_BATCH: i64 = 100;
/// Outbox'tan tur başına sahiplenilecek kayıt.
const DISPATCH_BATCH: i64 = 50;
/// Outbox kaydı başına azami sahiplenme.
const MAX_ATTEMPTS: i32 = 5;
/// Sevk döngüsü aralığı.
const POLL_INTERVAL: Duration = Duration::from_secs(5);
/// Pazaryeri senkronu aralığı.
const SYNC_INTERVAL: Duration = Duration::from_secs(300);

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

    let executor_config = ExecutorConfig::new(
        1024,
        env_non_zero("EXECUTOR_MAX_ATTEMPTS", 5)?,
        env_non_zero("EXECUTOR_RATE_PER_SECOND", 10)?,
        env_non_zero("EXECUTOR_BREAKER_THRESHOLD", 5)?,
        Duration::from_secs(30),
        Duration::from_millis(200),
        Duration::from_secs(30),
    )?;

    let base_url = std::env::var("TRENDYOL_BASE_URL")
        .unwrap_or_else(|_| "https://apigw.trendyol.com".to_owned());

    let listings = ListingRepo::new(pool.clone());
    let credentials = CredentialsRepo::new(pool.clone());
    let client = TrendyolMarketplaceClient::new(
        listings.clone(),
        credentials.clone(),
        base_url.clone(),
        Duration::from_secs(10),
    );
    let (handle, mut dead_letters, _executor_join) = spawn_executor(client, executor_config);

    // DLQ kalıcılığı: ölü mektuplar loglanır ve veritabanına yazılır.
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

    let tenants = TenantRepo::new(pool.clone());
    let orders = OrderRepo::new(pool.clone());
    let outbox = OutboxRepo::new(pool);

    tracing::info!("worker başladı (çok kiracılı)");
    let mut last_sync: Option<Instant> = None;

    loop {
        match tenants.list_active(TENANT_BATCH).await {
            Ok(active) => {
                for tenant in &active {
                    if let Err(error) =
                        dispatch_once(&outbox, &tenant.id, &handle, DISPATCH_BATCH, MAX_ATTEMPTS)
                            .await
                    {
                        tracing::error!(
                            %error,
                            tenant = %tenant.id.as_uuid(),
                            "sevk turu başarısız"
                        );
                    }
                }

                let due = last_sync.is_none_or(|last| last.elapsed() >= SYNC_INTERVAL);
                if due {
                    for tenant in &active {
                        sync_tenant(&credentials, &listings, &orders, &base_url, tenant.id).await;
                    }
                    last_sync = Some(Instant::now());
                }
            }
            Err(error) => tracing::error!(%error, "tenant listesi okunamadı"),
        }

        tokio::select! {
            () = tokio::time::sleep(POLL_INTERVAL) => {}
            result = tokio::signal::ctrl_c() => {
                result?;
                tracing::info!("kapanıyor");
                break;
            }
        }
    }

    Ok(())
}

/// Bir tenant'ın pazaryeri verilerini senkronlar (kimlik bilgisi varsa).
async fn sync_tenant(
    credentials: &CredentialsRepo,
    listings: &ListingRepo,
    orders: &OrderRepo,
    base_url: &str,
    tenant: TenantId,
) {
    let credentials = match credentials.get(&tenant, Marketplace::Trendyol).await {
        Ok(Some(credentials)) => credentials,
        Ok(None) => return,
        Err(error) => {
            tracing::error!(%error, tenant = %tenant.as_uuid(), "kimlik bilgisi okunamadı");
            return;
        }
    };

    let Some(config) = trendyol_config(&credentials, base_url) else {
        return;
    };
    let http = match TrendyolHttpClient::new(config) {
        Ok(http) => http,
        Err(error) => {
            tracing::error!(%error, tenant = %tenant.as_uuid(), "Trendyol istemcisi kurulamadı");
            return;
        }
    };

    if let Err(error) = TrendyolProductSync::new(tenant, http.clone(), listings.clone())
        .sync_page(0, 200)
        .await
    {
        tracing::error!(%error, tenant = %tenant.as_uuid(), "ürün senkronu başarısız");
    }
    if let Err(error) = TrendyolOrderSync::new(tenant, http, orders.clone())
        .sync_page(0, 200)
        .await
    {
        tracing::error!(%error, tenant = %tenant.as_uuid(), "sipariş senkronu başarısız");
    }
}

fn trendyol_config(credentials: &MarketplaceCredentials, base_url: &str) -> Option<TrendyolConfig> {
    let seller_id = match u64::try_from(credentials.seller_id) {
        Ok(seller_id) => seller_id,
        Err(_) => {
            tracing::error!("seller_id pozitif olmalı");
            return None;
        }
    };
    match TrendyolConfig::new(
        base_url,
        &credentials.api_key,
        &credentials.api_secret,
        seller_id,
        Duration::from_secs(10),
    ) {
        Ok(config) => Some(config),
        Err(error) => {
            tracing::error!(%error, "Trendyol yapılandırması geçersiz");
            None
        }
    }
}

fn env_non_zero(name: &str, default: u32) -> Result<NonZeroU32, Box<dyn std::error::Error>> {
    let raw = std::env::var(name).unwrap_or_else(|_| default.to_string());
    Ok(raw.parse()?)
}
