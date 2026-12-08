//! Şema migrasyonlarını uygular (dağıtım öncesi init job).
//!
//! Migrasyonlar ikiliye gömülüdür; ayrıca dosya kopyalamak gerekmez.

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

    sqlx::migrate!("../../migrations").run(&pool).await?;
    println!("migrasyonlar uygulandı");
    Ok(())
}
