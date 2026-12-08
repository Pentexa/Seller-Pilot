//! API anahtarı deposu entegrasyon testleri.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use sellerpilot_domain::TenantId;
use sellerpilot_store::ApiKeyRepo;
use sqlx::PgPool;

#[sqlx::test(migrations = "../../migrations")]
async fn created_key_resolves_to_tenant(pool: PgPool) {
    let repo = ApiKeyRepo::new(pool);
    let tenant = TenantId::generate();

    let created = repo.create(&tenant, "panel").await.unwrap();

    assert_eq!(
        repo.tenant_for_key(&created.plaintext).await.unwrap(),
        Some(tenant)
    );
    // Yanlış anahtar hiçbir tenant'a çözülmez:
    assert_eq!(repo.tenant_for_key("sp_yanlis").await.unwrap(), None);
}

#[sqlx::test(migrations = "../../migrations")]
async fn plaintext_is_not_stored(pool: PgPool) {
    let repo = ApiKeyRepo::new(pool.clone());
    let tenant = TenantId::generate();
    let created = repo.create(&tenant, "panel").await.unwrap();

    let stored = sqlx::query_scalar!("SELECT key_hash FROM api_keys WHERE id = $1", created.id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_ne!(stored, created.plaintext);
    assert_eq!(stored.len(), 64, "SHA-256 hex özeti");
}

#[sqlx::test(migrations = "../../migrations")]
async fn revoked_key_stops_working(pool: PgPool) {
    let repo = ApiKeyRepo::new(pool);
    let tenant = TenantId::generate();
    let created = repo.create(&tenant, "panel").await.unwrap();

    repo.revoke(&tenant, created.id).await.unwrap();

    assert_eq!(repo.tenant_for_key(&created.plaintext).await.unwrap(), None);
}

#[sqlx::test(migrations = "../../migrations")]
async fn other_tenant_cannot_revoke(pool: PgPool) {
    let repo = ApiKeyRepo::new(pool);
    let tenant_a = TenantId::generate();
    let tenant_b = TenantId::generate();
    let created = repo.create(&tenant_a, "panel").await.unwrap();

    repo.revoke(&tenant_b, created.id).await.unwrap();

    // B'nin iptal çağrısı A'nın anahtarını etkilemez:
    assert_eq!(
        repo.tenant_for_key(&created.plaintext).await.unwrap(),
        Some(tenant_a)
    );
}

#[sqlx::test(migrations = "../../migrations")]
async fn each_key_is_unique(pool: PgPool) {
    let repo = ApiKeyRepo::new(pool);
    let tenant = TenantId::generate();

    let first = repo.create(&tenant, "a").await.unwrap();
    let second = repo.create(&tenant, "b").await.unwrap();

    assert_ne!(first.plaintext, second.plaintext);
    assert_eq!(
        repo.tenant_for_key(&second.plaintext).await.unwrap(),
        Some(tenant)
    );
}
