//! Operasyon aracı: bir mağaza (tenant) için API anahtarı üretir.
//!
//! Mağaza adı yoksa oluşturulur. Anahtar yalnızca bir kez yazdırılır;
//! veritabanında SHA-256 özeti saklanır.
//!
//! Kullanım:
//! `TENANT_NAME=demo DATABASE_URL=... cargo run -p sellerpilot-api --bin sellerpilot-keygen`

use sellerpilot_store::{ApiKeyRepo, TenantRepo};
use sqlx::postgres::PgPoolOptions;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    if dotenvy::dotenv().is_err() {
        eprintln!(".env bulunamadı; ortam değişkenleri kullanılacak");
    }

    let database_url = std::env::var("DATABASE_URL")?;
    let pool = PgPoolOptions::new()
        .max_connections(2)
        .connect(&database_url)
        .await?;

    let tenant = TenantRepo::new(pool.clone())
        .get_or_create(&std::env::var("TENANT_NAME")?)
        .await?;
    let created = ApiKeyRepo::new(pool).create(&tenant.id, "keygen").await?;

    println!("tenant:  {} ({})", tenant.id.as_uuid(), tenant.name);
    println!("api_key: {}", created.plaintext);
    Ok(())
}
