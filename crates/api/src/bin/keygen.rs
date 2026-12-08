//! Operasyon aracı: bir tenant için API anahtarı üretir.
//!
//! Anahtar yalnızca bir kez yazdırılır; veritabanında SHA-256 özeti saklanır.
//!
//! Kullanım:
//! `TENANT_ID=<uuid> DATABASE_URL=... cargo run -p sellerpilot-api --bin sellerpilot-keygen`

use sellerpilot_domain::TenantId;
use sellerpilot_store::ApiKeyRepo;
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

    let tenant = TenantId::from_uuid(uuid::Uuid::parse_str(&std::env::var("TENANT_ID")?)?);
    let repo = ApiKeyRepo::new(pool);
    let created = repo.create(&tenant, "keygen").await?;

    println!("tenant:  {}", created.tenant.as_uuid());
    println!("api_key: {}", created.plaintext);
    Ok(())
}
