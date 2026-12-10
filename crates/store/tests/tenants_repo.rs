//! Tenant kayıt defteri entegrasyon testleri.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use sellerpilot_domain::DomainError;
use sellerpilot_store::TenantRepo;
use sqlx::PgPool;

#[sqlx::test(migrations = "../../migrations")]
async fn get_or_create_is_idempotent(pool: PgPool) {
    let repo = TenantRepo::new(pool);

    let first = repo.get_or_create("demo").await.unwrap();
    let second = repo.get_or_create("demo").await.unwrap();

    assert_eq!(first.id, second.id, "aynı ad aynı tenant'ı döner");
    assert_eq!(
        repo.find_by_name("demo").await.unwrap().expect("var").id,
        first.id
    );
}

#[sqlx::test(migrations = "../../migrations")]
async fn names_must_be_unique_and_non_empty(pool: PgPool) {
    let repo = TenantRepo::new(pool);

    assert!(matches!(
        repo.get_or_create("  ").await,
        Err(DomainError::InvariantViolated(_))
    ));

    let first = repo.get_or_create("a").await.unwrap();
    let second = repo.get_or_create("b").await.unwrap();
    assert_ne!(first.id, second.id);
}

#[sqlx::test(migrations = "../../migrations")]
async fn deactivated_tenants_are_not_listed(pool: PgPool) {
    let repo = TenantRepo::new(pool);

    let active = repo.get_or_create("active").await.unwrap();
    let gone = repo.get_or_create("gone").await.unwrap();
    repo.deactivate(&gone.id).await.unwrap();

    let listed = repo.list_active(100).await.unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed.first().expect("tenant").id, active.id);
    // Kayıt silinmedi:
    assert!(repo.find_by_name("gone").await.unwrap().is_some());
}
