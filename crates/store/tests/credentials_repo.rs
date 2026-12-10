//! Pazaryeri kimlik bilgileri deposu entegrasyon testleri.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use sellerpilot_domain::{DomainError, Marketplace, TenantId};
use sellerpilot_store::credentials::{CredentialsRepo, MarketplaceCredentials};
use sqlx::PgPool;

fn credentials(tenant: TenantId) -> MarketplaceCredentials {
    MarketplaceCredentials::new(tenant, Marketplace::Trendyol, 123, "k-123", "s-456").unwrap()
}

#[sqlx::test(migrations = "../../migrations")]
async fn upsert_and_get_roundtrip(pool: PgPool) {
    let repo = CredentialsRepo::new(pool);
    let tenant = TenantId::generate();
    repo.upsert(&credentials(tenant)).await.unwrap();

    let found = repo
        .get(&tenant, Marketplace::Trendyol)
        .await
        .unwrap()
        .expect("kayıt var");
    assert_eq!(found.seller_id, 123);
    assert_eq!(found.api_key, "k-123");

    // Güncelleme: unique kayıt korunur, alanlar değişir.
    let updated =
        MarketplaceCredentials::new(tenant, Marketplace::Trendyol, 456, "k-789", "s-012").unwrap();
    repo.upsert(&updated).await.unwrap();
    let found = repo
        .get(&tenant, Marketplace::Trendyol)
        .await
        .unwrap()
        .expect("kayıt var");
    assert_eq!(found.seller_id, 456);
    assert_eq!(found.api_key, "k-789");
}

#[sqlx::test(migrations = "../../migrations")]
async fn tenant_isolation(pool: PgPool) {
    let repo = CredentialsRepo::new(pool);
    let tenant_a = TenantId::generate();
    let tenant_b = TenantId::generate();
    repo.upsert(&credentials(tenant_a)).await.unwrap();

    assert!(
        repo.get(&tenant_b, Marketplace::Trendyol)
            .await
            .unwrap()
            .is_none()
    );
    assert!(!repo.delete(&tenant_b, Marketplace::Trendyol).await.unwrap());
    assert!(
        repo.get(&tenant_a, Marketplace::Trendyol)
            .await
            .unwrap()
            .is_some()
    );
}

#[sqlx::test(migrations = "../../migrations")]
async fn delete_removes_record(pool: PgPool) {
    let repo = CredentialsRepo::new(pool);
    let tenant = TenantId::generate();
    repo.upsert(&credentials(tenant)).await.unwrap();

    assert!(repo.delete(&tenant, Marketplace::Trendyol).await.unwrap());
    assert!(
        repo.get(&tenant, Marketplace::Trendyol)
            .await
            .unwrap()
            .is_none()
    );
    assert!(!repo.delete(&tenant, Marketplace::Trendyol).await.unwrap());
}

#[test]
fn debug_masks_secrets_and_validation_rejects_garbage() {
    let credentials = credentials(TenantId::generate());
    let debug = format!("{credentials:?}");
    assert!(!debug.contains("k-123"));
    assert!(!debug.contains("s-456"));

    assert!(matches!(
        MarketplaceCredentials::new(TenantId::generate(), Marketplace::Trendyol, 0, "k", "s"),
        Err(DomainError::InvariantViolated(_))
    ));
    assert!(matches!(
        MarketplaceCredentials::new(TenantId::generate(), Marketplace::Trendyol, 1, "", "s"),
        Err(DomainError::InvariantViolated(_))
    ));
}

#[sqlx::test(migrations = "../../migrations")]
async fn lists_metadata_without_secrets(pool: PgPool) {
    let repo = CredentialsRepo::new(pool);
    let tenant = TenantId::generate();
    repo.upsert(&credentials(tenant)).await.unwrap();

    let infos = repo.list_info(&tenant).await.unwrap();

    assert_eq!(infos.len(), 1);
    let info = infos.first().expect("kayıt var");
    assert_eq!(info.marketplace, Marketplace::Trendyol);
    assert_eq!(info.seller_id, 123);
}
